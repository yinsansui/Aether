use aether_data_contracts::repository::usage::{
    UsageCleanupExecutionMode, UsageCleanupPreviewCounts, UsageCleanupSummary, UsageCleanupTargets,
    UsageCleanupWindow,
};
use chrono::{DateTime, Utc};
use futures_util::TryStreamExt;
use sqlx::Row;
use tracing::warn;

use super::SqlxUsageReadRepository;
use crate::{error::postgres_error, DataLayerError, PostgresPool};

const SELECT_EXPIRED_ACTIVE_API_KEYS_SQL: &str = r#"
SELECT id, auto_delete_on_expiry
FROM api_keys
WHERE expires_at <= NOW()
  AND is_active IS TRUE
ORDER BY expires_at ASC NULLS FIRST, id ASC
"#;
const DISABLE_EXPIRED_API_KEY_WALLET_SQL: &str = r#"
UPDATE wallets
SET status = 'disabled',
    updated_at = NOW()
WHERE api_key_id = $1
  AND status <> 'disabled'
"#;
const DELETE_EXPIRED_API_KEY_SQL: &str = r#"
DELETE FROM api_keys
WHERE id = $1
"#;
const DISABLE_EXPIRED_API_KEY_SQL: &str = r#"
UPDATE api_keys
SET is_active = FALSE,
    updated_at = $2
WHERE id = $1
  AND is_active IS TRUE
"#;
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct ExpiredApiKeyRow<'a> {
    id: &'a str,
    auto_delete_on_expiry: Option<bool>,
}

#[derive(Clone, Copy)]
enum Target {
    Record,
    Headers,
    Bodies,
}

impl Target {
    fn predicate(self) -> &'static str {
        match self {
            Self::Record => "TRUE",
            Self::Headers => {
                "EXISTS (SELECT FROM public.usage_http_audits h WHERE h.request_id=f.request_id
                AND (h.request_headers IS NOT NULL OR h.provider_request_headers IS NOT NULL
                  OR h.response_headers IS NOT NULL OR h.client_response_headers IS NOT NULL))"
            }
            Self::Bodies => {
                "(EXISTS (SELECT FROM public.usage_body_blobs b WHERE b.request_id=f.request_id)
                OR EXISTS (SELECT FROM public.usage_http_audits h WHERE h.request_id=f.request_id
                AND (h.request_body_ref IS NOT NULL OR h.provider_request_body_ref IS NOT NULL
                  OR h.response_body_ref IS NOT NULL OR h.client_response_body_ref IS NOT NULL
                  OR h.request_body_state IS NOT NULL OR h.provider_request_body_state IS NOT NULL
                  OR h.response_body_state IS NOT NULL OR h.client_response_body_state IS NOT NULL
                  OR h.body_capture_mode <> 'none')))"
            }
        }
    }
    fn selection(self) -> String {
        format!(
            "FROM public.usage_facts f WHERE f.created_at < $1
             AND ($2::timestamptz IS NULL OR f.created_at >= $2)
             AND f.status NOT IN ('pending','streaming') AND f.billing_status <> 'pending' AND {}",
            self.predicate()
        )
    }
    async fn count(
        self,
        pool: &PostgresPool,
        cutoff: DateTime<Utc>,
        floor: Option<DateTime<Utc>>,
    ) -> Result<u64, DataLayerError> {
        let count: i64 = sqlx::query_scalar(&format!("SELECT COUNT(*) {}", self.selection()))
            .bind(cutoff)
            .bind(floor)
            .fetch_one(pool)
            .await
            .map_err(postgres_error)?;
        Ok(count as u64)
    }

    // Advance by the last candidate, including requests skipped due to contention.
    async fn locked_batch(
        self,
        tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
        cutoff: DateTime<Utc>,
        floor: Option<DateTime<Utc>>,
        size: usize,
        cursor: &mut Option<(DateTime<Utc>, String)>,
    ) -> Result<Option<Vec<(DateTime<Utc>, String)>>, DataLayerError> {
        let select = format!(
            "WITH candidates AS MATERIALIZED (
                SELECT f.created_at,f.id,f.request_id {}
                  AND ($4::timestamptz IS NULL OR (f.created_at,f.id)>($4,$5))
                  ORDER BY f.created_at,f.id LIMIT $3
             )
             SELECT created_at,id,request_id,pg_try_advisory_xact_lock(hashtext(request_id)::bigint)
             FROM candidates ORDER BY created_at,id",
            self.selection()
        );
        let batch: Vec<(DateTime<Utc>, String, String, bool)> = sqlx::query_as(&select)
            .bind(cutoff)
            .bind(floor)
            .bind(i64::try_from(size).unwrap_or(i64::MAX))
            .bind(cursor.as_ref().map(|v| v.0))
            .bind(cursor.as_ref().map(|v| &v.1))
            .fetch_all(&mut **tx)
            .await
            .map_err(postgres_error)?;
        let Some((time, id, ..)) = batch.last() else {
            return Ok(None);
        };
        *cursor = Some((*time, id.clone()));
        let mut times = Vec::new();
        let mut ids = Vec::new();
        let mut requests = Vec::new();
        for (time, id, request, locked) in batch {
            if locked {
                times.push(time);
                ids.push(id);
                requests.push(request);
            }
        }
        if times.is_empty() {
            return Ok(Some(Vec::new()));
        }
        // A fresh snapshot under the request locks protects against delete + ID reuse.
        let recheck=format!(
            "WITH locked_keys AS MATERIALIZED (
               SELECT k.* FROM public.usage_request_keys k
               JOIN unnest($3::timestamptz[],$4::text[],$5::text[]) b(created_at,id,request_id)
               USING(created_at,id,request_id) FOR UPDATE OF k
             )
             SELECT f.created_at,f.request_id {}
               AND f.created_at BETWEEN $6 AND $7
               AND (f.created_at,f.id,f.request_id) IN (SELECT created_at,id,request_id FROM locked_keys)
             FOR UPDATE OF f", self.selection());
        sqlx::query_as(&recheck)
            .bind(cutoff)
            .bind(floor)
            .bind(&times)
            .bind(&ids)
            .bind(&requests)
            .bind(times.iter().min())
            .bind(times.iter().max())
            .fetch_all(&mut **tx)
            .await
            .map(Some)
            .map_err(postgres_error)
    }

    async fn clean(
        self,
        pool: &PostgresPool,
        cutoff: DateTime<Utc>,
        floor: Option<DateTime<Utc>>,
        size: usize,
    ) -> Result<usize, DataLayerError> {
        let mut total = 0;
        let mut cursor = None;
        loop {
            let mut tx = pool.begin().await.map_err(postgres_error)?;
            let Some(locked) = self
                .locked_batch(&mut tx, cutoff, floor, size, &mut cursor)
                .await?
            else {
                break;
            };
            let (times, requests): (Vec<_>, Vec<_>) = locked.into_iter().unzip();
            if requests.is_empty() {
                continue;
            }
            let statements: &[&str] = match self {
                Self::Record => &[
                    "DELETE FROM public.usage_body_blobs WHERE request_id=ANY($1)",
                    "DELETE FROM public.usage_http_audits WHERE request_id=ANY($1)",
                    "DELETE FROM public.usage_routing_snapshots WHERE request_id=ANY($1)",
                    "DELETE FROM public.usage_request_keys WHERE request_id=ANY($1)",
                ],
                Self::Headers => &[CLEAR_USAGE_HTTP_AUDIT_HEADERS_SQL],
                Self::Bodies => {
                    clear_bodies(&mut tx, &requests).await?;
                    &[]
                }
            };
            for statement in statements {
                sqlx::query(statement)
                    .bind(&requests)
                    .execute(&mut *tx)
                    .await
                    .map_err(postgres_error)?;
            }
            if matches!(self, Self::Record) {
                for table in ["usage_audit_payloads", "usage_facts"] {
                    sqlx::query(&format!(
                        "DELETE FROM public.{table} t
                        USING unnest($1::timestamptz[],$2::text[]) AS b(created_at,request_id)
                        WHERE t.created_at=b.created_at AND t.request_id=b.request_id
                          AND t.created_at BETWEEN $3 AND $4"
                    ))
                    .bind(&times)
                    .bind(&requests)
                    .bind(times.iter().min())
                    .bind(times.iter().max())
                    .execute(&mut *tx)
                    .await
                    .map_err(postgres_error)?;
                }
            } else {
                sqlx::query(DELETE_EMPTY_USAGE_HTTP_AUDITS_SQL)
                    .bind(&requests)
                    .execute(&mut *tx)
                    .await
                    .map_err(postgres_error)?;
            }
            tx.commit().await.map_err(postgres_error)?;
            total += requests.len();
        }
        Ok(total)
    }
}

async fn clear_bodies(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    requests: &[String],
) -> Result<(u64, u64), DataLayerError> {
    let blobs = sqlx::query(DELETE_USAGE_BODY_BLOBS_SQL)
        .bind(requests)
        .execute(&mut **tx)
        .await
        .map_err(postgres_error)?
        .rows_affected();
    let refs = sqlx::query(CLEAR_USAGE_HTTP_AUDIT_BODY_REFS_SQL)
        .bind(requests)
        .execute(&mut **tx)
        .await
        .map_err(postgres_error)?
        .rows_affected();
    Ok((blobs, refs))
}

pub async fn purge_request_bodies_batch(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    size: usize,
) -> Result<(u64, u64), DataLayerError> {
    let mut cursor = None;
    let cutoff = Utc::now();
    while let Some(rows) = Target::Bodies
        .locked_batch(tx, cutoff, None, size, &mut cursor)
        .await?
    {
        if !rows.is_empty() {
            let requests = rows.into_iter().map(|(_, id)| id).collect::<Vec<_>>();
            return clear_bodies(tx, &requests).await;
        }
    }
    Ok((0, 0))
}

const CLEAR_USAGE_HTTP_AUDIT_HEADERS_SQL: &str = r#"
UPDATE usage_http_audits
SET request_headers = NULL,
    response_headers = NULL,
    provider_request_headers = NULL,
    client_response_headers = NULL,
    updated_at = NOW()
WHERE request_id = ANY($1)
"#;
const DELETE_EMPTY_USAGE_HTTP_AUDITS_SQL: &str = r#"
DELETE FROM usage_http_audits
WHERE request_id = ANY($1)
  AND request_headers IS NULL
  AND response_headers IS NULL
  AND provider_request_headers IS NULL
  AND client_response_headers IS NULL
  AND request_body_ref IS NULL
  AND provider_request_body_ref IS NULL
  AND response_body_ref IS NULL
  AND client_response_body_ref IS NULL
  AND request_body_state IS NULL AND provider_request_body_state IS NULL
  AND response_body_state IS NULL AND client_response_body_state IS NULL AND body_capture_mode='none'
"#;
const DELETE_USAGE_BODY_BLOBS_SQL: &str = r#"
DELETE FROM usage_body_blobs
WHERE request_id = ANY($1)
"#;
const CLEAR_USAGE_HTTP_AUDIT_BODY_REFS_SQL: &str = r#"
UPDATE usage_http_audits
SET request_body_ref = NULL,
    provider_request_body_ref = NULL,
    response_body_ref = NULL,
    client_response_body_ref = NULL,
    request_body_state=NULL,provider_request_body_state=NULL,
    response_body_state=NULL,client_response_body_state=NULL,
    body_capture_mode = 'none',
    updated_at = NOW()
WHERE request_id = ANY($1)
"#;

impl SqlxUsageReadRepository {
    pub async fn cleanup_usage(
        &self,
        window: &UsageCleanupWindow,
        batch_size: usize,
        auto_delete_expired_keys: bool,
        targets: UsageCleanupTargets,
        mode: UsageCleanupExecutionMode,
    ) -> Result<UsageCleanupSummary, DataLayerError> {
        if batch_size == 0 || !targets.any_selected() {
            return Ok(UsageCleanupSummary::default());
        }
        let body_only = mode == UsageCleanupExecutionMode::BeforeNowBodyFields;
        let records = targets.records && !body_only;
        let floor = records.then_some(window.log_cutoff);
        let mut result = UsageCleanupSummary::default();
        if records {
            result.records_deleted = Target::Record
                .clean(&self.pool, window.log_cutoff, None, batch_size)
                .await?;
        }
        if targets.headers && !body_only {
            result.header_cleaned = Target::Headers
                .clean(&self.pool, window.header_cutoff, floor, batch_size)
                .await?;
        }
        // All captured bodies are already externalized. Only the compressed cutoff
        // may remove blobs; the shorter detail window must not shorten retention.
        if targets.compressed_body {
            result.body_cleaned = Target::Bodies
                .clean(&self.pool, window.compressed_cutoff, floor, batch_size)
                .await?;
        }
        if targets.expired_keys && !body_only {
            match cleanup_expired_api_keys(&self.pool, auto_delete_expired_keys).await {
                Ok(count) => result.keys_cleaned = count,
                Err(err) => warn!(error=%err,"usage cleanup expired api key sweep failed"),
            }
        }
        Ok(result)
    }
}

pub async fn preview_usage_cleanup_impl(
    pool: &PostgresPool,
    window: &UsageCleanupWindow,
    targets: UsageCleanupTargets,
    mode: UsageCleanupExecutionMode,
) -> Result<UsageCleanupPreviewCounts, DataLayerError> {
    let body_only = mode == UsageCleanupExecutionMode::BeforeNowBodyFields;
    let records = targets.records && !body_only;
    let floor = records.then_some(window.log_cutoff);
    Ok(UsageCleanupPreviewCounts {
        detail: 0,
        compressed: if targets.compressed_body {
            Target::Bodies
                .count(pool, window.compressed_cutoff, floor)
                .await?
        } else {
            0
        },
        header: if targets.headers && !body_only {
            Target::Headers
                .count(pool, window.header_cutoff, floor)
                .await?
        } else {
            0
        },
        log: if records {
            Target::Record.count(pool, window.log_cutoff, None).await?
        } else {
            0
        },
    })
}

async fn cleanup_expired_api_keys(
    pool: &PostgresPool,
    auto_delete_expired_keys: bool,
) -> Result<usize, DataLayerError> {
    let mut expired_keys = sqlx::query(SELECT_EXPIRED_ACTIVE_API_KEYS_SQL).fetch(pool);
    let mut cleaned = 0usize;
    while let Some(row) = expired_keys.try_next().await.map_err(postgres_error)? {
        let api_key_id = row.try_get::<String, _>("id").map_err(postgres_error)?;
        let key = ExpiredApiKeyRow {
            id: api_key_id.as_str(),
            auto_delete_on_expiry: row
                .try_get::<Option<bool>, _>("auto_delete_on_expiry")
                .map_err(postgres_error)?,
        };
        let should_delete = key
            .auto_delete_on_expiry
            .unwrap_or(auto_delete_expired_keys);
        if should_delete {
            sqlx::query(DISABLE_EXPIRED_API_KEY_WALLET_SQL)
                .bind(key.id)
                .execute(pool)
                .await
                .map_err(postgres_error)?;
            let deleted = sqlx::query(DELETE_EXPIRED_API_KEY_SQL)
                .bind(key.id)
                .execute(pool)
                .await
                .map_err(postgres_error)?
                .rows_affected();
            if deleted > 0 {
                cleaned += 1;
            }
        } else {
            let updated = sqlx::query(DISABLE_EXPIRED_API_KEY_SQL)
                .bind(key.id)
                .bind(Utc::now())
                .execute(pool)
                .await
                .map_err(postgres_error)?
                .rows_affected();
            if updated > 0 {
                cleaned += 1;
            }
        }
    }
    Ok(cleaned)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[tokio::test]
    #[ignore = "requires an isolated PostgreSQL database in AETHER_TEST_DATABASE_URL"]
    async fn live_record_retention_deletes_matching_usage_projections() {
        let pool = sqlx::PgPool::connect(&std::env::var("AETHER_TEST_DATABASE_URL").unwrap())
            .await
            .unwrap();
        crate::run_migrations(&pool).await.unwrap();
        let repo = SqlxUsageReadRepository::new(pool.clone());
        let now = Utc::now();
        let cutoff = DateTime::from_timestamp(now.timestamp() - 86400, 0).unwrap();
        let id = uuid::Uuid::new_v4().to_string();
        let keep = uuid::Uuid::new_v4().to_string();
        for (request, t) in [(&id, cutoff.timestamp() - 1), (&keep, cutoff.timestamp())] {
            let mut event = super::super::tests::fast_clear_usage_record(
                request,
                "test",
                t as u64,
                false,
                aether_data_contracts::repository::usage::UsageBodyCaptureState::Inline,
                None,
            );
            event.status = "completed".into();
            event.billing_status = "settled".into();
            event.request_body = Some(serde_json::json!({"a":1}));
            event.request_headers = Some(serde_json::json!({"x":"1"}));
            event.candidate_id = Some("candidate".into());
            repo.upsert(event).await.unwrap();
        }
        assert_eq!(Target::Headers.count(&pool, cutoff, None).await.unwrap(), 1);
        assert_eq!(
            Target::Headers.clean(&pool, cutoff, None, 1).await.unwrap(),
            1
        );
        assert_eq!(Target::Bodies.count(&pool, cutoff, None).await.unwrap(), 1);
        assert_eq!(
            Target::Bodies.clean(&pool, cutoff, None, 1).await.unwrap(),
            1
        );
        assert_eq!(
            Target::Record.clean(&pool, cutoff, None, 1).await.unwrap(),
            1
        );
        for table in [
            "usage_request_keys",
            "usage_facts",
            "usage_audit_payloads",
            "usage_http_audits",
            "usage_body_blobs",
            "usage_routing_snapshots",
        ] {
            let ids: Vec<String> = sqlx::query_scalar(&format!(
                "SELECT DISTINCT request_id FROM public.{table} WHERE request_id=ANY($1)"
            ))
            .bind([id.clone(), keep.clone()].as_slice())
            .fetch_all(&pool)
            .await
            .unwrap();
            assert_eq!(ids, [keep.clone()], "{table}");
        }
    }

    #[tokio::test]
    #[ignore = "requires an isolated migrated PostgreSQL database in AETHER_TEST_DATABASE_URL"]
    async fn live_stage_d_retention_locks_keys_and_skips_busy_or_unsettled() {
        use aether_data_contracts::repository::usage::UsageBodyCaptureState;
        let pool = sqlx::PgPool::connect(&std::env::var("AETHER_TEST_DATABASE_URL").unwrap())
            .await
            .unwrap();
        let repo = SqlxUsageReadRepository::new(pool.clone());
        let cutoff = DateTime::from_timestamp(978307300, 0).unwrap();
        for (i, (id, status, billing)) in [
            ("busy", "completed", "settled"),
            ("pending", "pending", "pending"),
            ("stream", "streaming", "pending"),
            ("waiting", "completed", "pending"),
            ("eligible", "completed", "settled"),
        ]
        .into_iter()
        .enumerate()
        {
            let mut event = super::super::tests::fast_clear_usage_record(
                id,
                "test",
                978307200 + i as u64,
                false,
                UsageBodyCaptureState::Inline,
                None,
            );
            event.status = status.into();
            event.billing_status = billing.into();
            repo.upsert(event).await.unwrap();
        }
        assert_eq!(Target::Record.count(&pool, cutoff, None).await.unwrap(), 2);
        let mut guard = pool.begin().await.unwrap();
        super::super::lock_usage_request_id_in_tx(&mut guard, "busy")
            .await
            .unwrap();
        assert_eq!(
            Target::Record.clean(&pool, cutoff, None, 1).await.unwrap(),
            1
        );
        guard.rollback().await.unwrap();
        let mut tx = pool.begin().await.unwrap();
        let rows = Target::Record
            .locked_batch(&mut tx, cutoff, None, 1, &mut None)
            .await
            .unwrap()
            .unwrap();
        assert_eq!(rows[0].1, "busy");
        let mut purge = pool.begin().await.unwrap();
        let err = sqlx::query("LOCK TABLE public.usage_request_keys IN EXCLUSIVE MODE NOWAIT")
            .execute(&mut *purge)
            .await
            .unwrap_err();
        assert_eq!(
            err.as_database_error().unwrap().code().as_deref(),
            Some("55P03")
        );
        purge.rollback().await.unwrap();
        tx.rollback().await.unwrap();
        assert_eq!(
            Target::Record.clean(&pool, cutoff, None, 1).await.unwrap(),
            1
        );
        let remaining: Vec<String> =
            sqlx::query_scalar("SELECT request_id FROM usage_facts ORDER BY request_id")
                .fetch_all(&pool)
                .await
                .unwrap();
        assert_eq!(remaining, ["pending", "stream", "waiting"]);
    }
}
