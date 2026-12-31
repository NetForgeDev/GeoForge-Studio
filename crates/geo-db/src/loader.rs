use std::path::Path;

use async_trait::async_trait;
use geo_core::{
    GeoError, GeoProvider, GeoRecord, ProviderMeta, ReverseGeoProvider, ReverseQuery, ReverseResult,
};

use crate::{CsvDb, CsvSchema, GeoForgeV3Db, Ip2LocationDb, MmdbReader};

/// Unified handle over any supported offline GeoIP database format.
pub enum OfflineDb {
    GeoForgeV3(Box<GeoForgeV3Db>),
    Mmdb(MmdbReader),
    Ip2Location(Ip2LocationDb),
    Csv(CsvDb),
}

impl OfflineDb {
    /// Automatically detects format from directory structure or file extension.
    pub fn open_auto(
        id: impl Into<String>,
        name: impl Into<String>,
        path: impl AsRef<Path>,
    ) -> Result<Self, GeoError> {
        let path = path.as_ref();
        if path.is_dir() {
            return Ok(Self::GeoForgeV3(Box::new(GeoForgeV3Db::open(
                id, name, path,
            )?)));
        }
        let ext = path
            .extension()
            .and_then(|e| e.to_str())
            .map(|e| e.to_ascii_lowercase())
            .unwrap_or_default();

        match ext.as_str() {
            "mmdb" => Ok(Self::Mmdb(MmdbReader::open(id, name, path)?)),
            "bin" => Ok(Self::Ip2Location(Ip2LocationDb::open(id, name, path)?)),
            "csv" | "tsv" | "txt" => Ok(Self::Csv(CsvDb::open(id, name, path, None)?)),
            other => Err(GeoError::InvalidDatabase {
                path: path.display().to_string(),
                reason: format!("unrecognized database extension '.{other}'"),
            }),
        }
    }

    pub fn open_csv(
        id: impl Into<String>,
        name: impl Into<String>,
        path: impl AsRef<Path>,
        schema: CsvSchema,
    ) -> Result<Self, GeoError> {
        Ok(Self::Csv(CsvDb::open(id, name, path, Some(schema))?))
    }

    pub fn lookup_sync(&self, query: &str) -> Result<GeoRecord, GeoError> {
        match self {
            Self::GeoForgeV3(db) => db.lookup_sync(query),
            Self::Mmdb(db) => db.lookup_sync(query),
            Self::Ip2Location(db) => db.lookup_sync(query),
            Self::Csv(db) => db.lookup_sync(query),
        }
    }
}

#[async_trait]
impl GeoProvider for OfflineDb {
    fn id(&self) -> &str {
        match self {
            Self::GeoForgeV3(db) => db.id(),
            Self::Mmdb(db) => db.id(),
            Self::Ip2Location(db) => db.id(),
            Self::Csv(db) => db.id(),
        }
    }

    fn metadata(&self) -> ProviderMeta {
        match self {
            Self::GeoForgeV3(db) => db.metadata(),
            Self::Mmdb(db) => db.metadata(),
            Self::Ip2Location(db) => db.metadata(),
            Self::Csv(db) => db.metadata(),
        }
    }

    async fn lookup(&self, query: &str) -> Result<GeoRecord, GeoError> {
        match self {
            Self::GeoForgeV3(db) => db.lookup(query).await,
            Self::Mmdb(db) => db.lookup(query).await,
            Self::Ip2Location(db) => db.lookup(query).await,
            Self::Csv(db) => db.lookup(query).await,
        }
    }
}

impl ReverseGeoProvider for OfflineDb {
    fn reverse_lookup(&self, query: &ReverseQuery) -> Result<ReverseResult, GeoError> {
        match self {
            Self::GeoForgeV3(db) => db.reverse_lookup(query),
            Self::Csv(db) => db.reverse_lookup(query),
            Self::Mmdb(_) | Self::Ip2Location(_) => Err(GeoError::Unsupported(
                "reverse lookup is supported on GeoForge V3 and CSV databases".into(),
            )),
        }
    }
}
