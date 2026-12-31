use async_trait::async_trait;

use crate::{GeoError, GeoRecord, ProviderMeta, ReverseQuery, ReverseResult};

#[async_trait]
pub trait GeoProvider: Send + Sync {
    fn id(&self) -> &str;
    fn metadata(&self) -> ProviderMeta;

    async fn lookup(&self, query: &str) -> Result<GeoRecord, GeoError>;

    async fn lookup_batch(&self, queries: &[String]) -> Vec<Result<GeoRecord, GeoError>> {
        let mut results = Vec::with_capacity(queries.len());
        for q in queries {
            results.push(self.lookup(q).await);
        }
        results
    }
}

pub trait ReverseGeoProvider: Send + Sync {
    fn reverse_lookup(&self, query: &ReverseQuery) -> Result<ReverseResult, GeoError>;
}
