use async_trait::async_trait;
use chrono::{DateTime, NaiveDate, Utc};
use serde::Serialize;

use crate::DataLayerError;

#[derive(Debug, Default)]
pub struct Day {
    pub date: NaiveDate,
    pub requests: i64,
    pub success: i64,
    pub input: i64,
    pub output: i64,
    pub cache_creation: i64,
    pub cache_read: i64,
    pub tokens: i64,
}

#[derive(Debug, Default)]
pub struct ModelUsage {
    pub date: NaiveDate,
    pub model: String,
    pub requests: i64,
    pub tokens: i64,
    pub input: i64,
    pub output: i64,
    pub cache_creation: i64,
    pub cache_read: i64,
    pub paid: f64,
    pub first_tier: Option<serde_json::Value>,
}

#[derive(Debug, Default)]
pub struct Night {
    pub requests: i64,
    pub hour: Option<DateTime<Utc>>,
    pub companions: Option<i64>,
}

#[derive(Debug, Default)]
pub struct PersonalRows {
    pub days: Vec<Day>,
    pub models: Vec<ModelUsage>,
    pub night: Night,
}

#[derive(Debug, Default)]
pub struct CompanyRows {
    pub models: Vec<ModelUsage>,
    /// Internal ranking cohort. Never serialize other users' identities or totals.
    pub user_tokens: std::collections::BTreeMap<String, i64>,
}

#[derive(Debug, Default)]
pub struct RecentSample {
    pub max_context: i64,
    pub deep: i64,
    pub efforts: i64,
}

#[derive(Debug, Serialize)]
pub struct Provider {
    pub provider_name: String,
    pub requests: i64,
    pub tokens: i64,
    pub actual_cost: f64,
}

#[derive(Debug, Default, Serialize)]
pub struct AdminStats {
    pub fallback_count: i64,
    pub providers: Vec<Provider>,
}

#[async_trait]
pub trait RecapReader: Send + Sync {
    async fn personal(&self, user_id: &str, year: i32) -> Result<PersonalRows, DataLayerError>;
    async fn company(&self, year: i32) -> Result<CompanyRows, DataLayerError>;
    async fn admin(&self, year: i32) -> Result<AdminStats, DataLayerError>;
    async fn recent_sample(
        &self,
        user_id: &str,
        year: i32,
    ) -> Result<Option<RecentSample>, DataLayerError>;
}
