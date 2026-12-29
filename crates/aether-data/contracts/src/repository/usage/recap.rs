use async_trait::async_trait;
use chrono::{DateTime, NaiveDate, Utc};
use serde::Serialize;

use crate::DataLayerError;

#[derive(Debug, Clone, Serialize)]
pub struct RecapBlessing {
    pub id: String,
    pub year: i16,
    user_id: Option<String>,
    author_name: String,
    avatar_char: char,
    is_anonymous: bool,
    pub content: String,
    pub created_at: DateTime<Utc>,
}

impl RecapBlessing {
    /// Mask the identity before the record can reach JSON or the broadcast channel.
    pub fn from_record(
        id: String,
        year: i16,
        user_id: String,
        author_name: String,
        is_anonymous: bool,
        content: String,
        created_at: DateTime<Utc>,
    ) -> Self {
        let (user_id, author_name) = if is_anonymous {
            (None, "匿名".to_owned())
        } else {
            (Some(user_id), author_name)
        };
        let avatar_char = author_name
            .trim_start()
            .chars()
            .next()
            .unwrap_or('?')
            .to_ascii_uppercase();
        Self {
            id,
            year,
            user_id,
            author_name,
            avatar_char,
            is_anonymous,
            content,
            created_at,
        }
    }
}

#[test]
fn recap_blessing_masks_identity_and_uses_one_avatar_character() {
    for (name, anonymous, avatar) in [
        ("尹啸扬", false, "尹"),
        ("  yang", false, "Y"),
        ("éclair", false, "é"),
        ("真实姓名", true, "匿"),
    ] {
        let item = RecapBlessing::from_record(
            "id".into(),
            2026,
            "private-id".into(),
            name.into(),
            anonymous,
            "hello".into(),
            Utc::now(),
        );
        let value = serde_json::to_value(item).unwrap();
        assert_eq!(value["avatar_char"], avatar);
        assert_eq!(value["is_anonymous"], anonymous);
        if anonymous {
            assert_eq!(value.get("user_id"), Some(&serde_json::Value::Null));
            assert_eq!(value["author_name"], "匿名");
        } else {
            assert_eq!(value["user_id"], "private-id");
            assert_eq!(value["author_name"], name);
        }
    }
}

pub enum BlessingResult {
    Created(RecapBlessing),
    TooFrequent,
    YearlyLimit,
}

#[async_trait]
pub trait RecapBlessingRepository: Send + Sync {
    async fn latest(&self, year: i16) -> Result<Vec<RecapBlessing>, DataLayerError>;
    async fn create(
        &self,
        year: i16,
        user_id: uuid::Uuid,
        author_name: String,
        is_anonymous: bool,
        content: String,
    ) -> Result<BlessingResult, DataLayerError>;
}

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
