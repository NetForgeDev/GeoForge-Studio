use geo_core::{GeoRecord, ReverseOutput, ReverseResult};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "format", rename_all = "snake_case")]
pub enum FirewallExportFormat {
    PlainList,
    Json,
    Csv,
    MikroTik { list_name: String },
    Nginx { action: String },
    Iptables { chain: String, target: String },
    Nftables { table: String, set_name: String },
    SingBox,
}

/// Exports reverse lookup results into plain lists, JSON/CSV, or ready-to-paste firewall rules.
pub fn export_reverse(result: &ReverseResult, format: &FirewallExportFormat) -> String {
    let v4 = flatten_output(&result.ipv4);
    let v6 = flatten_output(&result.ipv6);

    match format {
        FirewallExportFormat::PlainList => v4.into_iter().chain(v6).collect::<Vec<_>>().join("\n"),
        FirewallExportFormat::Json => {
            serde_json::to_string_pretty(result).unwrap_or_else(|_| "{}".into())
        }
        FirewallExportFormat::Csv => {
            let mut out = String::from("version,entry\n");
            for item in &v4 {
                out.push_str(&format!("IPv4,{item}\n"));
            }
            for item in &v6 {
                out.push_str(&format!("IPv6,{item}\n"));
            }
            out
        }
        FirewallExportFormat::MikroTik { list_name } => {
            let mut out = String::new();
            if !v4.is_empty() {
                out.push_str("/ip firewall address-list\n");
                for item in &v4 {
                    out.push_str(&format!("add list=\"{list_name}\" address={item}\n"));
                }
            }
            if !v6.is_empty() {
                out.push_str("/ipv6 firewall address-list\n");
                for item in &v6 {
                    out.push_str(&format!("add list=\"{list_name}\" address={item}\n"));
                }
            }
            out
        }
        FirewallExportFormat::Nginx { action } => {
            let act = if action.trim().is_empty() { "allow" } else { action.trim() };
            v4.into_iter()
                .chain(v6)
                .map(|item| format!("{act} {item};"))
                .collect::<Vec<_>>()
                .join("\n")
        }
        FirewallExportFormat::Iptables { chain, target } => {
            let ch = if chain.trim().is_empty() { "INPUT" } else { chain.trim() };
            let tg = if target.trim().is_empty() { "ACCEPT" } else { target.trim() };
            let mut lines = Vec::with_capacity(v4.len() + v6.len());
            for item in &v4 {
                lines.push(format!("iptables -A {ch} -s {item} -j {tg}"));
            }
            for item in &v6 {
                lines.push(format!("ip6tables -A {ch} -s {item} -j {tg}"));
            }
            lines.join("\n")
        }
        FirewallExportFormat::Nftables { table, set_name } => {
            let mut out = String::new();
            if !v4.is_empty() {
                out.push_str(&format!(
                    "add element {table} {set_name}_v4 {{ {} }}\n",
                    v4.join(", ")
                ));
            }
            if !v6.is_empty() {
                out.push_str(&format!(
                    "add element {table} {set_name}_v6 {{ {} }}\n",
                    v6.join(", ")
                ));
            }
            out
        }
        FirewallExportFormat::SingBox => {
            let cidrs: Vec<String> = v4.into_iter().chain(v6).collect();
            let doc = serde_json::json!({
                "version": 2,
                "rules": [{ "ip_cidr": cidrs }]
            });
            serde_json::to_string_pretty(&doc).unwrap_or_else(|_| "{}".into())
        }
    }
}

/// Exports single or batch lookup records to CSV.
pub fn export_records_csv(records: &[GeoRecord]) -> String {
    let mut out = String::from(
        "query,ip,type,source_id,success,country_code,country,region,city,latitude,longitude,timezone,asn,isp,is_datacenter,latency_us,message\n",
    );
    for r in records {
        let fields = [
            csv_escape(&r.query),
            csv_escape(r.ip.as_deref().unwrap_or("")),
            r.ip_type.map(|t| format!("{t:?}")).unwrap_or_default(),
            csv_escape(&r.source_id),
            r.success.to_string(),
            csv_escape(r.country_code.as_deref().unwrap_or("")),
            csv_escape(r.country.as_deref().unwrap_or("")),
            csv_escape(r.region.as_deref().unwrap_or("")),
            csv_escape(r.city.as_deref().unwrap_or("")),
            r.latitude.map(|v| v.to_string()).unwrap_or_default(),
            r.longitude.map(|v| v.to_string()).unwrap_or_default(),
            csv_escape(r.timezone.as_deref().unwrap_or("")),
            csv_escape(r.asn.as_deref().unwrap_or("")),
            csv_escape(r.isp.as_deref().unwrap_or("")),
            r.is_datacenter.map(|v| v.to_string()).unwrap_or_default(),
            r.latency_us.map(|v| v.to_string()).unwrap_or_default(),
            csv_escape(r.message.as_deref().unwrap_or("")),
        ];
        out.push_str(&fields.join(","));
        out.push('\n');
    }
    out
}

fn flatten_output(output: &ReverseOutput) -> Vec<String> {
    match output {
        ReverseOutput::Cidrs(v) => v.clone(),
        ReverseOutput::Ranges(v) => v.iter().map(|r| format!("{}-{}", r.start, r.end)).collect(),
    }
}

fn csv_escape(s: &str) -> String {
    if s.contains(',') || s.contains('"') || s.contains('\n') {
        format!("\"{}\"", s.replace('"', "\"\""))
    } else {
        s.to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use geo_core::ReverseField;

    #[test]
    fn exports_mikrotik_and_singbox() {
        let res = ReverseResult {
            success: true,
            source_id: "gf".into(),
            field: ReverseField::Country,
            query: "IR".into(),
            ipv4_count: 1,
            ipv6_count: 1,
            ipv4: ReverseOutput::Cidrs(vec!["5.200.0.0/16".into()]),
            ipv6: ReverseOutput::Cidrs(vec!["2a00:1450::/32".into()]),
            latency_us: 12,
        };

        let mt = export_reverse(
            &res,
            &FirewallExportFormat::MikroTik {
                list_name: "iran_ips".into(),
            },
        );
        assert!(mt.contains("/ip firewall address-list"));
        assert!(mt.contains("add list=\"iran_ips\" address=5.200.0.0/16"));
        assert!(mt.contains("/ipv6 firewall address-list"));

        let sb = export_reverse(&res, &FirewallExportFormat::SingBox);
        assert!(sb.contains("\"ip_cidr\""));
        assert!(sb.contains("2a00:1450::/32"));
    }
}