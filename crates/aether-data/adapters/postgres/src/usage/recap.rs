use aether_data_contracts::repository::usage::recap::{
    AdminStats, CompanyRows, Day, ModelUsage, Night, PersonalRows, Provider, RecapReader,
    RecentSample,
};
use async_trait::async_trait;
use chrono::{DateTime, Duration, TimeZone, Utc};
use sqlx::PgPool;

use super::{DataLayerError, SqlxResultExt, SqlxUsageReadRepository};

fn bounds(year: i32) -> Result<(DateTime<Utc>, DateTime<Utc>), DataLayerError> {
    if !(2024..=2030).contains(&year) {
        return Err(DataLayerError::UnexpectedValue("invalid recap year".into()));
    }
    let jan = |y| Utc.with_ymd_and_hms(y, 1, 1, 0, 0, 0).unwrap();
    Ok((jan(year), jan(year + 1)))
}

// Match dashboard totals, including pre-enrichment rows without effective input.
const USER_TOKENS: &str = "CASE WHEN effective_input_tokens = 0 AND total_input_context = 0
    THEN input_tokens ELSE effective_input_tokens END
    + output_tokens + cache_creation_tokens + cache_read_tokens";

async fn models(
    pool: &PgPool,
    start: DateTime<Utc>,
    end: DateTime<Utc>,
    user: Option<&str>,
) -> Result<Vec<ModelUsage>, DataLayerError> {
    let (table, tokens, scope) = if user.is_some() {
        (
            "stats_user_daily_model",
            "s.total_tokens",
            "AND s.user_id = $3",
        )
    } else {
        (
            "stats_daily_model",
            "s.input_tokens + s.output_tokens + s.cache_creation_tokens + s.cache_read_tokens",
            "",
        )
    };
    let sql = format!(
        "SELECT (s.date AT TIME ZONE 'UTC')::date, s.model, s.total_requests::bigint,
        {tokens}, s.input_tokens, s.output_tokens, s.cache_creation_tokens, s.cache_read_tokens,
        s.actual_total_cost::float8, gm.default_tiered_pricing->'tiers'->0
        FROM {table} s LEFT JOIN global_models gm ON gm.name = s.model
        WHERE s.date >= $1 AND s.date < $2 AND s.total_requests > 0 {scope}
        ORDER BY s.date, s.model"
    );
    let mut query = sqlx::query_as(&sql).bind(start).bind(end);
    if let Some(id) = user {
        query = query.bind(id);
    }
    Ok(query
        .fetch_all(pool)
        .await
        .map_postgres_err()?
        .into_iter()
        .map(
            |(
                date,
                model,
                requests,
                tokens,
                input,
                output,
                cache_creation,
                cache_read,
                paid,
                first_tier,
            )| {
                ModelUsage {
                    date,
                    model,
                    requests,
                    tokens,
                    input,
                    output,
                    cache_creation,
                    cache_read,
                    paid,
                    first_tier,
                }
            },
        )
        .collect())
}

#[async_trait]
impl RecapReader for SqlxUsageReadRepository {
    async fn personal(&self, user_id: &str, year: i32) -> Result<PersonalRows, DataLayerError> {
        let (start, end) = bounds(year)?;
        let sql = format!(
            "SELECT (date AT TIME ZONE 'UTC')::date, total_requests::bigint,
            success_requests::bigint, input_tokens, output_tokens, cache_creation_tokens,
            cache_read_tokens, {USER_TOKENS}
            FROM stats_user_daily WHERE user_id = $1 AND date >= $2 AND date < $3
            AND total_requests > 0 ORDER BY date"
        );
        let days: Vec<_> = sqlx::query_as(&sql)
            .bind(user_id)
            .bind(start)
            .bind(end)
            .fetch_all(&self.pool)
            .await
            .map_postgres_err()?
            .into_iter()
            .map(
                |(date, requests, success, input, output, cache_creation, cache_read, tokens)| {
                    Day {
                        date,
                        requests,
                        success,
                        input,
                        output,
                        cache_creation,
                        cache_read,
                        tokens,
                    }
                },
            )
            .collect();
        if days.is_empty() {
            return Ok(PersonalRows::default());
        }
        let models = models(&self.pool, start, end, Some(user_id)).await?;
        let (requests, hour, companions) = sqlx::query_as(
            "WITH night AS (
                SELECT SUM(total_requests)::bigint AS requests, MAX(hour_utc) AS last_hour
                FROM stats_hourly_user
                WHERE user_id = $1 AND hour_utc >= $2 AND hour_utc < $3 AND total_requests > 0
                  AND EXTRACT(hour FROM hour_utc AT TIME ZONE 'Asia/Shanghai') < 5
            )
            SELECT COALESCE(requests, 0), last_hour,
              CASE WHEN last_hour IS NOT NULL THEN
                (SELECT COUNT(DISTINCT user_id) FROM stats_hourly_user
                 WHERE hour_utc = last_hour AND user_id <> $1 AND total_requests > 0)
              END
            FROM night",
        )
        .bind(user_id)
        .bind(start - Duration::hours(8))
        .bind(end - Duration::hours(8))
        .fetch_one(&self.pool)
        .await
        .map_postgres_err()?;
        Ok(PersonalRows {
            days,
            models,
            night: Night {
                requests,
                hour,
                companions,
            },
        })
    }

    async fn company(&self, year: i32) -> Result<CompanyRows, DataLayerError> {
        let (start, end) = bounds(year)?;
        let models = models(&self.pool, start, end, None).await?;
        let sql = format!(
            "SELECT user_id, SUM({USER_TOKENS})::bigint FROM stats_user_daily
            WHERE date >= $1 AND date < $2 AND user_id IS NOT NULL AND total_requests > 0
            GROUP BY user_id"
        );
        let user_tokens = sqlx::query_as::<_, (String, i64)>(&sql)
            .bind(start)
            .bind(end)
            .fetch_all(&self.pool)
            .await
            .map_postgres_err()?
            .into_iter()
            .collect();
        Ok(CompanyRows {
            models,
            user_tokens,
        })
    }

    async fn admin(&self, year: i32) -> Result<AdminStats, DataLayerError> {
        let (start, end) = bounds(year)?;
        let providers = sqlx::query_as(
            "SELECT provider_name, SUM(total_requests)::bigint AS requests,
             SUM(input_tokens + output_tokens + cache_creation_tokens + cache_read_tokens)::bigint,
             SUM(actual_total_cost)::float8 FROM stats_daily_provider
             WHERE date >= $1 AND date < $2 GROUP BY provider_name
             ORDER BY requests DESC, provider_name LIMIT 8",
        )
        .bind(start)
        .bind(end)
        .fetch_all(&self.pool)
        .await
        .map_postgres_err()?
        .into_iter()
        .map(|(provider_name, requests, tokens, actual_cost)| Provider {
            provider_name,
            requests,
            tokens,
            actual_cost,
        })
        .collect();
        let fallback_count = sqlx::query_scalar(
            "SELECT COALESCE(SUM(fallback_count),0)::bigint FROM stats_daily WHERE date >= $1 AND date < $2"
        )
        .bind(start)
        .bind(end)
        .fetch_one(&self.pool)
        .await
        .map_postgres_err()?;
        Ok(AdminStats {
            fallback_count,
            providers,
        })
    }

    async fn recent_sample(
        &self,
        user_id: &str,
        year: i32,
    ) -> Result<Option<RecentSample>, DataLayerError> {
        let range = sample_range(year, Utc::now())?;
        if range.is_empty() {
            return Ok(None);
        }
        let mut tx = self.pool.begin().await.map_postgres_err()?;
        sqlx::query("SET LOCAL statement_timeout = '150ms'")
            .execute(&mut *tx)
            .await
            .map_postgres_err()?;
        let (context, deep, efforts): (Option<i64>, i64, i64) = sqlx::query_as(
            "SELECT MAX(total_input_context),
                COUNT(*) FILTER (WHERE requested_reasoning_effort IN ('high','xhigh')),
                COUNT(NULLIF(requested_reasoning_effort, ''))
             FROM (
                SELECT total_input_context, requested_reasoning_effort
                FROM usage_facts
                WHERE user_id = $1 AND created_at >= $2 AND created_at < $3
                  AND status NOT IN ('pending','streaming') AND provider_name NOT IN ('unknown','pending')
                ORDER BY created_at DESC, id ASC LIMIT 500
             ) AS recent",
        )
        .bind(user_id)
        .bind(range.start)
        .bind(range.end)
        .fetch_one(&mut *tx)
        .await
        .map_postgres_err()?;
        tx.commit().await.map_postgres_err()?;
        Ok(context.map(|max_context| RecentSample {
            max_context,
            deep,
            efforts,
        }))
    }
}

fn sample_range(
    year: i32,
    now: DateTime<Utc>,
) -> Result<std::ops::Range<DateTime<Utc>>, DataLayerError> {
    let (start, end) = bounds(year)?;
    Ok(start.max(now - Duration::days(14))..end.min(now))
}

#[test]
fn recap_sample_intersects_last_14_days_with_requested_year() {
    let now = Utc.with_ymd_and_hms(2026, 12, 29, 12, 0, 0).unwrap();
    assert_eq!(
        sample_range(2026, now).unwrap(),
        now - Duration::days(14)..now
    );
    assert!(sample_range(2025, now).unwrap().is_empty());
    assert!(sample_range(2027, now).unwrap().is_empty());
    let jan = Utc.with_ymd_and_hms(2027, 1, 1, 0, 0, 0).unwrap();
    let now = jan + Duration::days(2);
    assert_eq!(
        sample_range(2026, now).unwrap(),
        now - Duration::days(14)..jan
    );
    assert_eq!(sample_range(2027, now).unwrap(), jan..now);
}
