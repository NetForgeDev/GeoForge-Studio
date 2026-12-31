use std::time::{Duration, Instant};

use async_trait::async_trait;
use geo_core::{
    GeoError, GeoProvider, GeoRecord, ProviderCapabilities, ProviderKind, ProviderMeta,
};
use reqwest::{Client, RequestBuilder};
use serde_json::Value;

use crate::config::{ApiAuth, ApiProviderConfig, BatchRequestStyle, HttpMethod};
use crate::mapper::{encode_base64, extract_path, map_json_to_record};

/// Universal configurable HTTP GeoIP provider driven purely by `ApiProviderConfig`.
pub struct HttpGeoProvider {
    config: ApiProviderConfig,
    client: Client,
}

impl HttpGeoProvider {
    pub fn new(config: ApiProviderConfig) -> Result<Self, GeoError> {
        let mut builder = Client::builder()
            .timeout(Duration::from_millis(config.timeout_ms.max(500)))
            .user_agent(concat!("GeoForge-Studio/", env!("CARGO_PKG_VERSION")));

        if let Some(ref proxy_url) = config.proxy {
            let trimmed = proxy_url.trim();
            if !trimmed.is_empty() {
                let proxy = reqwest::Proxy::all(trimmed)
                    .map_err(|e| GeoError::Provider(format!("invalid proxy URL: {e}")))?;
                builder = builder.proxy(proxy);
            }
        }

        let client = builder
            .build()
            .map_err(|e| GeoError::Provider(format!("failed to initialize HTTP client: {e}")))?;
        Ok(Self { config, client })
    }

    pub fn config(&self) -> &ApiProviderConfig {
        &self.config
    }

    fn apply_auth_and_headers(&self, mut req: RequestBuilder) -> RequestBuilder {
        match &self.config.auth {
            ApiAuth::None | ApiAuth::PathToken { .. } => {}
            ApiAuth::QueryParam { key, token } => {
                if !key.is_empty() && !token.is_empty() {
                    req = req.query(&[(key, token)]);
                }
            }
            ApiAuth::Header { name, value } => {
                if !name.is_empty() {
                    req = req.header(name, value);
                }
            }
            ApiAuth::Bearer { token } => {
                if !token.is_empty() {
                    req = req.bearer_auth(token);
                }
            }
            ApiAuth::Basic { username, password } => {
                let encoded = encode_base64(format!("{username}:{password}").as_bytes());
                req = req.header("Authorization", format!("Basic {encoded}"));
            }
        }

        for (k, v) in &self.config.headers {
            req = req.header(k, v);
        }
        req.header("Accept", "application/json")
    }

    fn interpolate_url(&self, template: &str, ip: &str) -> String {
        let token = match &self.config.auth {
            ApiAuth::PathToken { token }
            | ApiAuth::QueryParam { token, .. }
            | ApiAuth::Bearer { token } => token.as_str(),
            ApiAuth::Header { value, .. } => value.as_str(),
            ApiAuth::Basic { password, .. } => password.as_str(),
            ApiAuth::None => "",
        };

        let mut url = template.replace("{ip}", ip.trim());
        if token.is_empty() {
            url = url.replace("/{token}/", "/").replace("{token}", "");
        } else {
            url = url.replace("{token}", token.trim());
        }
        url
    }
}

#[async_trait]
impl GeoProvider for HttpGeoProvider {
    fn id(&self) -> &str {
        &self.config.id
    }

    fn metadata(&self) -> ProviderMeta {
        ProviderMeta {
            id: self.config.id.clone(),
            name: self.config.name.clone(),
            kind: ProviderKind::HttpApi,
            capabilities: ProviderCapabilities {
                ipv4: true,
                ipv6: true,
                country: self.config.mapping.country_code.is_some()
                    || self.config.mapping.country.is_some(),
                asn: self.config.mapping.asn.is_some() || self.config.mapping.isp.is_some(),
                state: self.config.mapping.region.is_some(),
                city: self.config.mapping.city.is_some(),
                reverse: false,
                batch: self.config.batch.is_some(),
            },
            version: Some("HTTP API".into()),
            location: Some(self.config.url_template.clone()),
        }
    }

    async fn lookup(&self, query: &str) -> Result<GeoRecord, GeoError> {
        let started = Instant::now();
        let url = self.interpolate_url(&self.config.url_template, query);
        let mut req = match self.config.method {
            HttpMethod::Get => self.client.get(&url),
            HttpMethod::Post => {
                let mut r = self.client.post(&url);
                if let Some(ref tmpl) = self.config.body_template {
                    let body = self.interpolate_url(tmpl, query);
                    r = r
                        .header("Content-Type", "application/json")
                        .body(body);
                }
                r
            }
        };
        req = self.apply_auth_and_headers(req);

        let resp = req
            .send()
            .await
            .map_err(|e| GeoError::Provider(e.to_string()))?;
        let status = resp.status();
        let text = resp
            .text()
            .await
            .map_err(|e| GeoError::Provider(e.to_string()))?;
        let latency_us = started.elapsed().as_micros() as u64;

        let json: Value = serde_json::from_str(&text).map_err(|_| {
            GeoError::Provider(format!("HTTP {} (non-JSON response)", status.as_u16()))
        })?;

        if !status.is_success() {
            let msg = self
                .config
                .mapping
                .error_message_path
                .as_deref()
                .and_then(|p| extract_path(&json, p))
                .and_then(Value::as_str)
                .map(ToString::to_string)
                .unwrap_or_else(|| format!("HTTP {}", status.as_u16()));
            let mut fail =
                GeoRecord::failure(&self.config.id, None, query.to_string(), None, msg);
            fail.latency_us = Some(latency_us);
            return Ok(fail);
        }

        Ok(map_json_to_record(
            &self.config.id,
            query,
            &json,
            &self.config.mapping,
            latency_us,
        ))
    }

    async fn lookup_batch(&self, queries: &[String]) -> Vec<Result<GeoRecord, GeoError>> {
        let Some(ref batch) = self.config.batch else {
            let mut out = Vec::with_capacity(queries.len());
            for q in queries {
                out.push(self.lookup(q).await);
            }
            return out;
        };

        let chunk_size = batch.max_items.max(1);
        let mut results = Vec::with_capacity(queries.len());

        for chunk in queries.chunks(chunk_size) {
            let started = Instant::now();
            let url = self.interpolate_url(&batch.url_template, "");
            let payload = match batch.style {
                BatchRequestStyle::ObjectField => {
                    let mut map = serde_json::Map::new();
                    map.insert(batch.body_key.clone(), serde_json::json!(chunk));
                    Value::Object(map)
                }
                BatchRequestStyle::RawArray => serde_json::json!(chunk),
            };

            let req = self.apply_auth_and_headers(self.client.post(&url).json(&payload));
            let resp = match req.send().await {
                Ok(r) => r,
                Err(e) => {
                    for _ in chunk {
                        results.push(Err(GeoError::Provider(e.to_string())));
                    }
                    continue;
                }
            };

            let status = resp.status();
            let text = match resp.text().await {
                Ok(t) => t,
                Err(e) => {
                    for _ in chunk {
                        results.push(Err(GeoError::Provider(e.to_string())));
                    }
                    continue;
                }
            };
            let latency_us = started.elapsed().as_micros() as u64;

            let json: Value = match serde_json::from_str(&text) {
                Ok(v) => v,
                Err(_) => {
                    let msg = format!("HTTP {} (non-JSON batch response)", status.as_u16());
                    for _ in chunk {
                        results.push(Err(GeoError::Provider(msg.clone())));
                    }
                    continue;
                }
            };

            if !status.is_success() {
                let msg = self
                    .config
                    .mapping
                    .error_message_path
                    .as_deref()
                    .and_then(|p| extract_path(&json, p))
                    .and_then(Value::as_str)
                    .map(ToString::to_string)
                    .unwrap_or_else(|| format!("HTTP {}", status.as_u16()));
                for q in chunk {
                    let mut fail =
                        GeoRecord::failure(&self.config.id, None, q.clone(), None, msg.clone());
                    fail.latency_us = Some(latency_us);
                    results.push(Ok(fail));
                }
                continue;
            }

            let items = batch
                .response_items_path
                .as_deref()
                .and_then(|p| extract_path(&json, p))
                .unwrap_or(&json)
                .as_array();

            match items {
                Some(arr) => {
                    for (idx, q) in chunk.iter().enumerate() {
                        if let Some(item) = arr.get(idx) {
                            results.push(Ok(map_json_to_record(
                                &self.config.id,
                                q,
                                item,
                                &self.config.mapping,
                                latency_us,
                            )));
                        } else {
                            results.push(Err(GeoError::Provider(
                                "batch response shorter than request".into(),
                            )));
                        }
                    }
                }
                None => {
                    for _ in chunk {
                        results.push(Err(GeoError::Provider(
                            "batch endpoint did not return a JSON array".into(),
                        )));
                    }
                }
            }
        }
        results
    }
}