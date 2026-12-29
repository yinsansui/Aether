use std::{cmp::Reverse, collections::BTreeMap, sync::Arc, time::Duration};

use aether_data_contracts::repository::usage::recap::{
    AdminStats, CompanyRows, Day, ModelUsage, PersonalRows, RecapReader, RecentSample,
};
use chrono::{DateTime, FixedOffset, NaiveDate, Utc};
use serde::Serialize;

use crate::cache::ValueCache;

const FAMILIES: [&str; 4] = ["GPT", "DeepSeek", "Claude", "Gemini"];

fn family(model: &str) -> &'static str {
    let name = model.to_ascii_lowercase();
    if name.starts_with("gpt") || name.contains("codex") {
        "GPT"
    } else if name.contains("deepseek") {
        "DeepSeek"
    } else if name.contains("claude") {
        "Claude"
    } else if name.contains("gemini") {
        "Gemini"
    } else {
        "Other"
    }
}

fn pct(n: i64, total: i64) -> f64 {
    if total > 0 {
        100.0 * n as f64 / total as f64
    } else {
        0.0
    }
}

#[derive(Debug, Serialize, Default)]
struct Costs {
    official_with_cache: f64,
    official_no_cache: f64,
    actual_paid: f64,
    net_saved: f64,
    discount_ratio: Option<f64>,
}

impl Costs {
    fn add(&mut self, row: &ModelUsage) -> f64 {
        let unit = |key: &str| {
            row.first_tier
                .as_ref()
                .and_then(|tier| tier.get(key))
                .and_then(|v| v.as_f64().or_else(|| v.as_str()?.parse().ok()))
                .filter(|p| p.is_finite() && *p >= 0.0)
        };
        let input = unit("input_price_per_1m").unwrap_or_default();
        let output = row.output as f64 * unit("output_price_per_1m").unwrap_or_default();
        let creation = row.cache_creation as f64;
        let read = row.cache_read as f64;
        let price = (row.input as f64 * input
            + output
            + creation * unit("cache_creation_price_per_1m").unwrap_or(input)
            + read * unit("cache_read_price_per_1m").unwrap_or_default())
            / 1e6;
        let full = ((row.input as f64 + creation + read) * input + output) / 1e6;
        let (price, full) = if (self.official_with_cache + price).is_finite()
            && (self.official_no_cache + full).is_finite()
        {
            (price, full)
        } else {
            (0.0, 0.0)
        };
        self.official_with_cache += price;
        self.official_no_cache += full;
        self.actual_paid += row.paid;
        price
    }

    fn finish(mut self) -> Self {
        self.net_saved = (self.official_with_cache - self.actual_paid).max(0.0);
        self.discount_ratio = (self.official_with_cache > 0.0
            && self.actual_paid <= self.official_with_cache)
            .then(|| self.actual_paid / self.official_with_cache)
            .filter(|v| v.is_finite());
        self
    }
}

#[derive(Debug, Default, Serialize)]
struct Volume {
    requests: i64,
    tokens: i64,
}

impl Volume {
    fn add(&mut self, row: &ModelUsage) {
        self.requests += row.requests;
        self.tokens += row.tokens;
    }
}

#[derive(Debug, Serialize)]
struct Model {
    model: String,
    #[serde(flatten)]
    volume: Volume,
}

#[derive(Debug, Default, Serialize)]
struct Bill {
    #[serde(flatten)]
    volume: Volume,
    model: String,
    actual_paid: f64,
    official_price: f64,
}

#[derive(Debug, Serialize)]
struct Billing {
    #[serde(flatten)]
    costs: Costs,
    model_bills: Vec<Bill>,
}

#[derive(Debug, Serialize)]
struct Month {
    ym: String,
    total_requests: i64,
    total_tokens: i64,
    lead_model: Option<String>,
    lead_family: Option<&'static str>,
    lead_share_pct: f64,
    models: Vec<Model>,
}

#[derive(Default)]
struct Group {
    total: Volume,
    by_name: BTreeMap<String, Volume>,
}

impl Group {
    fn add(&mut self, name: &str, row: &ModelUsage) {
        self.total.add(row);
        self.by_name.entry(name.to_owned()).or_default().add(row);
    }

    fn leader(&self) -> Option<(&str, i64)> {
        self.by_name
            .iter()
            .filter(|(name, _)| family(name) != "Other")
            .min_by_key(|(_, v)| Reverse(v.requests))
            .map(|(name, v)| (name.as_str(), v.requests))
    }

    fn month(self, ym: String) -> Month {
        let lead = self.leader();
        let lead_model = lead.map(|(m, _)| m.to_owned());
        let lead_family = lead.map(|(m, _)| family(m));
        let lead_share_pct = pct(lead.map_or(0, |(_, n)| n), self.total.requests);
        let mut models: Vec<_> = self
            .by_name
            .into_iter()
            .filter(|(m, _)| family(m) != "Other")
            .map(|(model, volume)| Model { model, volume })
            .collect();
        models.sort_by_key(|m| Reverse(m.volume.requests));
        Month {
            ym,
            total_requests: self.total.requests,
            total_tokens: self.total.tokens,
            lead_model,
            lead_family,
            lead_share_pct,
            models,
        }
    }
}

#[derive(Debug, Default, Serialize)]
struct Streak {
    len: usize,
    start_date: Option<NaiveDate>,
    end_date: Option<NaiveDate>,
}

fn streak(days: &[Day]) -> Streak {
    let mut best = Streak::default();
    let mut start = 0;
    for (i, day) in days.iter().enumerate() {
        if i > 0 && days[i - 1].date.succ_opt() != Some(day.date) {
            start = i;
        }
        if i + 1 - start > best.len {
            best = Streak {
                len: i + 1 - start,
                start_date: Some(days[start].date),
                end_date: Some(day.date),
            };
        }
    }
    best
}

#[derive(Debug, Serialize)]
struct Summary {
    first_date: Option<NaiveDate>,
    last_date: Option<NaiveDate>,
    active_days: usize,
    total_requests: i64,
    success_requests: i64,
    input_tokens: i64,
    output_tokens: i64,
    cache_read_tokens: i64,
    total_tokens: i64,
    cache_hit_rate: f64,
}

#[derive(Debug, Serialize)]
struct Peak {
    date: NaiveDate,
    requests: i64,
    total_tokens: i64,
    output_tokens: i64,
    top_model: Option<String>,
    top_model_requests: i64,
}

#[derive(Debug, Serialize)]
struct Point {
    date: NaiveDate,
    requests: i64,
    tokens: i64,
}

#[derive(Debug, Serialize)]
struct Highlights {
    late_night_reqs: i64,
    latest_late_night_hour: Option<DateTime<FixedOffset>>,
    late_night_companions: Option<i64>,
    max_context: Option<i64>,
    ws_reqs: Option<i64>,
    deep_thinking_pct: Option<f64>,
    deep_thinking_samples: i64,
}

#[derive(Debug, Serialize)]
struct Personal {
    summary: Summary,
    top_family: Option<&'static str>,
    top_model: Option<String>,
    streak: Streak,
    peak_day: Option<Peak>,
    monthly_models: Vec<Month>,
    billing: Billing,
    daily_curve: Vec<Point>,
    highlights: Highlights,
}

fn personal(rows: PersonalRows, sample: Option<RecentSample>) -> Personal {
    let PersonalRows {
        days,
        models,
        night,
    } = rows;
    let input_tokens: i64 = days.iter().map(|d| d.input).sum();
    let cache_creation_tokens: i64 = days.iter().map(|d| d.cache_creation).sum();
    let cache_read_tokens: i64 = days.iter().map(|d| d.cache_read).sum();
    let total_input = input_tokens + cache_creation_tokens + cache_read_tokens;
    let summary = Summary {
        first_date: days.first().map(|d| d.date),
        last_date: days.last().map(|d| d.date),
        active_days: days.len(),
        total_requests: days.iter().map(|d| d.requests).sum(),
        success_requests: days.iter().map(|d| d.success).sum(),
        input_tokens,
        output_tokens: days.iter().map(|d| d.output).sum(),
        cache_read_tokens,
        total_tokens: days.iter().map(|d| d.tokens).sum(),
        cache_hit_rate: pct(cache_read_tokens, total_input) / 100.0,
    };
    let peak = days.iter().min_by_key(|d| Reverse(d.requests));
    let mut peak_models = Group::default();
    let mut families = Group::default();
    let mut months = BTreeMap::<String, Group>::new();
    let mut bills = BTreeMap::<String, Bill>::new();
    let mut costs = Costs::default();
    for row in &models {
        families.add(family(&row.model), row);
        months
            .entry(row.date.format("%Y-%m").to_string())
            .or_default()
            .add(&row.model, row);
        if peak.is_some_and(|d| d.date == row.date) {
            peak_models.add(&row.model, row);
        }
        let bill = bills.entry(row.model.clone()).or_insert_with(|| Bill {
            model: row.model.clone(),
            ..Default::default()
        });
        bill.volume.add(row);
        bill.actual_paid += row.paid;
        bill.official_price += costs.add(row);
    }
    let mut model_bills: Vec<_> = bills.into_values().collect();
    let top_model = model_bills
        .iter()
        .filter(|b| family(&b.model) != "Other")
        .min_by_key(|b| Reverse(b.volume.requests))
        .map(|b| b.model.clone());
    model_bills.sort_by(|a, b| b.actual_paid.total_cmp(&a.actual_paid));
    let peak_day = peak.map(|d| {
        let lead = peak_models.leader();
        Peak {
            date: d.date,
            requests: d.requests,
            total_tokens: d.tokens,
            output_tokens: d.output,
            top_model: lead.map(|(m, _)| m.to_owned()),
            top_model_requests: lead.map_or(0, |(_, n)| n),
        }
    });
    let sample = sample.as_ref();
    Personal {
        summary,
        top_family: families.leader().map(|(m, _)| family(m)),
        top_model,
        streak: streak(&days),
        peak_day,
        monthly_models: months.into_iter().map(|(ym, g)| g.month(ym)).collect(),
        billing: Billing {
            costs: costs.finish(),
            model_bills,
        },
        daily_curve: days
            .iter()
            .map(|d| Point {
                date: d.date,
                requests: d.requests,
                tokens: d.tokens,
            })
            .collect(),
        highlights: Highlights {
            late_night_reqs: night.requests,
            latest_late_night_hour: night
                .hour
                .map(|t| t.with_timezone(&FixedOffset::east_opt(8 * 3600).unwrap())),
            late_night_companions: night.companions,
            max_context: sample.map(|s| s.max_context),
            // The bounded sample cannot supply an annual WebSocket count.
            ws_reqs: None,
            deep_thinking_pct: sample
                .filter(|s| s.efforts > 0)
                .map(|s| pct(s.deep, s.efforts)),
            deep_thinking_samples: sample.map_or(0, |s| s.efforts),
        },
    }
}

#[derive(Debug, Serialize)]
struct FamilyTotal {
    family: &'static str,
    requests: i64,
    tokens: i64,
    share_pct: f64,
}

#[derive(Debug, Serialize)]
struct Shares {
    ym: String,
    gpt_pct: f64,
    deepseek_pct: f64,
    claude_pct: f64,
    gemini_pct: f64,
}

#[derive(Debug, Serialize)]
struct Company {
    first_date: Option<NaiveDate>,
    last_date: Option<NaiveDate>,
    active_users: usize,
    total_requests: i64,
    total_tokens: i64,
    #[serde(flatten)]
    costs: Costs,
    family_totals: Vec<FamilyTotal>,
    monthly_family_shares: Vec<Shares>,
    #[serde(skip)]
    user_tokens: BTreeMap<String, i64>,
}

fn company(rows: CompanyRows) -> Company {
    let mut annual = Group::default();
    let mut months = BTreeMap::<String, Group>::new();
    let mut costs = Costs::default();
    for row in &rows.models {
        let name = family(&row.model);
        annual.add(name, row);
        months
            .entry(row.date.format("%Y-%m").to_string())
            .or_default()
            .add(name, row);
        costs.add(row);
    }
    // The postcard compares annual token share and monthly request share.
    let family_totals = FAMILIES
        .into_iter()
        .map(|family| {
            let v = annual.by_name.get(family);
            let tokens = v.map_or(0, |v| v.tokens);
            FamilyTotal {
                family,
                requests: v.map_or(0, |v| v.requests),
                tokens,
                share_pct: pct(tokens, annual.total.tokens),
            }
        })
        .collect();
    let monthly_family_shares = months
        .into_iter()
        .map(|(ym, g)| {
            let share = |name: &str| {
                pct(
                    g.by_name.get(name).map_or(0, |v| v.requests),
                    g.total.requests,
                )
            };
            Shares {
                ym,
                gpt_pct: share("GPT"),
                deepseek_pct: share("DeepSeek"),
                claude_pct: share("Claude"),
                gemini_pct: share("Gemini"),
            }
        })
        .collect();
    Company {
        first_date: rows.models.first().map(|r| r.date),
        last_date: rows.models.last().map(|r| r.date),
        active_users: rows.user_tokens.len(),
        total_requests: annual.total.requests,
        total_tokens: annual.total.tokens,
        costs: costs.finish(),
        family_totals,
        monthly_family_shares,
        user_tokens: rows.user_tokens,
    }
}

#[derive(Debug, Serialize)]
struct Rank {
    total_users: i64,
    beat_users: i64,
    exact_rank: Option<i64>,
    percentile: f64,
}

fn rank(user_id: Option<&str>, users: &BTreeMap<String, i64>) -> Rank {
    let total_users = users.len() as i64;
    let mut beat_users = 0;
    let mut exact_rank = None;
    // Compare against the caller's total from the same cache generation as the cohort.
    if let Some(&tokens) = user_id.and_then(|id| users.get(id)) {
        let position = 1 + users.values().filter(|&&n| n > tokens).count() as i64;
        beat_users = users.values().filter(|&&n| n < tokens).count() as i64;
        exact_rank = (position <= 20).then_some(position);
    }
    Rank {
        total_users,
        beat_users,
        exact_rank,
        percentile: pct(beat_users, total_users),
    }
}

#[derive(Debug, Default)]
pub(crate) struct RecapCache {
    personal: ValueCache<(String, i32), Arc<(DateTime<Utc>, Personal)>>,
    company: ValueCache<i32, Arc<Company>>,
    admin: ValueCache<i32, Arc<AdminStats>>,
}

#[derive(Serialize)]
struct RankedPersonal<'a> {
    #[serde(flatten)]
    data: &'a Personal,
    rank: Rank,
}

#[derive(Serialize)]
struct Recap<'a> {
    year: i32,
    computed_at: DateTime<Utc>,
    has_data: bool,
    identity: Identity<'a>,
    personal: RankedPersonal<'a>,
    company: &'a Company,
    #[serde(skip_serializing_if = "Option::is_none")]
    admin_only: Option<&'a AdminStats>,
}

#[derive(Serialize)]
struct Identity<'a> {
    user_id: &'a str,
    username: &'a str,
    display_name: Option<&'a str>,
    is_admin: bool,
}

const RECAP_TTL: Duration = Duration::from_secs(1800);
static SAMPLE_SLOTS: tokio::sync::Semaphore = tokio::sync::Semaphore::const_new(2);

impl RecapCache {
    pub(crate) async fn response(
        &self,
        reader: &dyn RecapReader,
        year: i32,
        user: &aether_data_contracts::repository::users::StoredUserAuthRecord,
    ) -> Result<axum::response::Response, String> {
        use axum::response::IntoResponse;
        let is_admin = crate::roles::is_full_admin_role(&user.role);
        let shared = self
            .company
            .get_or_load(year, RECAP_TTL, || async {
                reader
                    .company(year)
                    .await
                    .map(|rows| Some(Arc::new(company(rows))))
                    .map_err(|e| e.to_string())
            })
            .await?
            .ok_or("missing company data")?;
        let cached = self
            .personal
            .get_or_load((user.id.clone(), year), RECAP_TTL, || async {
                let rows = reader
                    .personal(&user.id, year)
                    .await
                    .map_err(|e| e.to_string())?;
                let sample = if rows.days.is_empty() {
                    None
                } else if let Ok(_slot) = SAMPLE_SLOTS.try_acquire() {
                    match tokio::time::timeout(
                        Duration::from_millis(350),
                        reader.recent_sample(&user.id, year),
                    )
                    .await
                    {
                        Ok(Ok(sample)) => sample,
                        _ => {
                            tracing::debug!("annual recap sample unavailable");
                            None
                        }
                    }
                } else {
                    None
                };
                Ok::<_, String>(Some(Arc::new((Utc::now(), personal(rows, sample)))))
            })
            .await?
            .ok_or("missing personal data")?;
        let admin = if is_admin {
            self.admin
                .get_or_load(year, RECAP_TTL, || async {
                    reader
                        .admin(year)
                        .await
                        .map(|rows| Some(Arc::new(rows)))
                        .map_err(|e| e.to_string())
                })
                .await?
        } else {
            None
        };
        let data = &cached.1;
        let has_data = data.summary.total_requests > 0;
        Ok(axum::Json(Recap {
            year,
            computed_at: cached.0,
            has_data,
            identity: Identity {
                user_id: &user.id,
                username: &user.username,
                display_name: user.display_name.as_deref(),
                is_admin,
            },
            personal: RankedPersonal {
                data,
                rank: rank(has_data.then_some(user.id.as_str()), &shared.user_tokens),
            },
            company: &shared,
            admin_only: admin.as_deref(),
        })
        .into_response())
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use aether_data_contracts::{repository::users::StoredUserAuthRecord, DataLayerError};
    use serde_json::{json, Value};

    #[test]
    fn first_tier_prices_read_tokens_separately_and_never_divides_by_zero() {
        let mut row = ModelUsage {
            input: 1_000_000,
            output: 500_000,
            cache_read: 2_000_000,
            paid: 2.0,
            first_tier: Some(
                json!({"input_price_per_1m": 2, "output_price_per_1m": 4, "cache_read_price_per_1m": 0.5}),
            ),
            ..Default::default()
        };
        let mut costs = Costs::default();
        assert_eq!(costs.add(&row), 5.0);
        let costs = costs.finish();
        assert_eq!(costs.official_no_cache, 8.0);
        assert_eq!(costs.net_saved, 3.0);
        assert_eq!(costs.discount_ratio, Some(0.4));
        for tier in [
            None,
            Some(json!({"input_price_per_1m":0})),
            Some(json!({"input_price_per_1m":"Infinity"})),
        ] {
            row.first_tier = tier;
            let mut costs = Costs::default();
            costs.add(&row);
            let costs = costs.finish();
            assert_eq!(costs.net_saved, 0.0);
            assert_eq!(costs.discount_ratio, None);
            assert_eq!(costs.actual_paid, 2.0);
        }
    }

    #[test]
    fn cache_writes_count_toward_input_and_use_their_own_price_when_set() {
        for (write_price, expected, discount) in [
            (Some(4), 0.001, Some(1.0)),
            (None, 0.0008, None),
            (Some(0), 0.0006, None),
        ] {
            let mut tier = json!({"input_price_per_1m": 2, "cache_read_price_per_1m": 0.5});
            if let Some(price) = write_price {
                tier["cache_creation_price_per_1m"] = json!(price);
            }
            let d = Day {
                input: 100,
                cache_creation: 100,
                cache_read: 800,
                ..day(1)
            };
            let row = ModelUsage {
                date: d.date,
                input: d.input,
                cache_creation: d.cache_creation,
                cache_read: d.cache_read,
                paid: 0.001,
                first_tier: Some(tier),
                ..Default::default()
            };
            let p = personal(
                PersonalRows {
                    days: vec![d],
                    models: vec![row],
                    ..Default::default()
                },
                None,
            );
            assert_eq!(p.summary.cache_hit_rate, 0.8);
            assert_eq!(p.billing.costs.official_with_cache, expected);
            assert_eq!(p.billing.costs.official_no_cache, 0.002);
            assert_eq!(p.billing.costs.discount_ratio, discount);
        }
    }

    #[test]
    fn rank_is_private_outside_top_twenty_and_ties_do_not_beat_each_other() {
        let users = (1..=30).map(|n| (n.to_string(), n)).collect();
        assert_eq!(rank(Some("28"), &users).exact_rank, Some(3));
        assert_eq!(rank(Some("11"), &users).exact_rank, Some(20));
        assert_eq!(rank(Some("10"), &users).exact_rank, None);
        let r = rank(Some("6"), &users);
        assert_eq!(r.exact_rank, None);
        assert_eq!(r.beat_users, 5);
        assert_eq!(r.total_users, 30);
        let tied = [1, 2, 2, 3]
            .into_iter()
            .enumerate()
            .map(|(i, n)| (i.to_string(), n))
            .collect();
        assert_eq!(rank(Some("1"), &tied).percentile, 25.0);
        assert_eq!(rank(None, &users).exact_rank, None);
    }

    fn day(n: u32) -> Day {
        Day {
            date: NaiveDate::from_ymd_opt(2026, 12, n).unwrap(),
            requests: 1,
            ..Default::default()
        }
    }

    #[test]
    fn streak_restarts_after_gaps_and_keeps_first_tie() {
        let days = [day(1), day(3), day(4), day(7), day(8)];
        let s = streak(&days);
        assert_eq!(s.len, 2);
        assert_eq!(s.start_date, Some(day(3).date));
        assert_eq!(s.end_date, Some(day(4).date));
    }

    fn models() -> Vec<ModelUsage> {
        [
            ("gpt-test", 2, 3.0),
            ("other", 6, 4.0),
            ("my-codex", 1, 1.0),
            ("X-DeepSeek", 1, 2.0),
        ]
        .into_iter()
        .map(|(model, requests, paid)| ModelUsage {
            model: model.into(),
            requests,
            paid,
            tokens: 10,
            date: day(1).date,
            ..Default::default()
        })
        .collect()
    }

    #[test]
    fn other_is_billed_and_in_denominators_but_never_featured() {
        let c = company(CompanyRows {
            models: models(),
            ..Default::default()
        });
        assert_eq!(
            c.family_totals.iter().map(|v| v.family).collect::<Vec<_>>(),
            FAMILIES
        );
        assert_eq!(c.family_totals[0].share_pct, 50.0);
        assert_eq!(c.monthly_family_shares[0].gpt_pct, 30.0);
        let p = personal(
            PersonalRows {
                days: vec![day(1)],
                models: models(),
                ..Default::default()
            },
            Some(RecentSample {
                efforts: 4,
                deep: 3,
                max_context: 200,
            }),
        );
        assert_eq!(p.top_family, Some("GPT"));
        assert_eq!(p.top_model.as_deref(), Some("gpt-test"));
        assert_eq!(p.monthly_models[0].lead_share_pct, 20.0);
        assert_eq!(p.billing.model_bills[0].model, "other");
        assert_eq!(p.billing.costs.actual_paid, 10.0);
        assert_eq!(p.highlights.max_context, Some(200));
        assert_eq!(p.highlights.deep_thinking_pct, Some(75.0));
        assert_eq!(p.highlights.deep_thinking_samples, 4);
        assert_eq!(
            serde_json::to_value(&p.highlights).unwrap().get("ws_reqs"),
            Some(&Value::Null)
        );
        assert_eq!(p.peak_day.unwrap().top_model_requests, 2);
    }

    pub(crate) struct Reader;

    #[async_trait::async_trait]
    impl RecapReader for Reader {
        async fn personal(&self, id: &str, _: i32) -> Result<PersonalRows, DataLayerError> {
            Ok(PersonalRows {
                days: if id == "empty" { vec![] } else { vec![day(1)] },
                ..Default::default()
            })
        }
        async fn company(&self, _: i32) -> Result<CompanyRows, DataLayerError> {
            Ok(CompanyRows {
                models: models(),
                user_tokens: BTreeMap::from([("active".into(), 0), ("another".into(), 1)]),
            })
        }
        async fn admin(&self, _: i32) -> Result<AdminStats, DataLayerError> {
            Ok(AdminStats {
                fallback_count: 2,
                ..Default::default()
            })
        }
        async fn recent_sample(
            &self,
            id: &str,
            _: i32,
        ) -> Result<Option<RecentSample>, DataLayerError> {
            assert_ne!(id, "empty");
            std::future::pending().await
        }
    }

    pub(crate) fn user(id: &str, role: &str) -> StoredUserAuthRecord {
        StoredUserAuthRecord::new(
            id.into(),
            None,
            false,
            "user".into(),
            None,
            role.into(),
            "local".into(),
            None,
            None,
            None,
            true,
            false,
            None,
            None,
        )
        .unwrap()
    }

    async fn read(cache: &RecapCache, id: &str, role: &str) -> Value {
        let user = user(id, role);
        let response = cache.response(&Reader, 2026, &user).await.unwrap();
        assert_eq!(response.status(), 200);
        let body = axum::body::to_bytes(response.into_body(), 65536)
            .await
            .unwrap();
        serde_json::from_slice(&body).unwrap()
    }

    #[tokio::test]
    async fn cached_admin_stats_never_leak_and_empty_users_keep_company() {
        let cache = RecapCache::default();
        let admin = read(&cache, "empty", "admin").await;
        assert_eq!(admin["admin_only"]["fallback_count"], 2);
        for role in ["user", "audit_admin"] {
            let v = read(&cache, "empty", role).await;
            assert!(v.get("admin_only").is_none());
            assert_eq!(v["identity"]["is_admin"], false);
            assert_eq!(v["has_data"], false);
            assert_eq!(v["personal"]["summary"]["cache_hit_rate"], 0.0);
            assert_eq!(v["personal"]["streak"]["len"], 0);
            assert!(v["personal"]["peak_day"].is_null());
            assert!(v["personal"]["rank"]["exact_rank"].is_null());
            assert_eq!(v["company"]["total_requests"], 10);
            assert!(v["company"].get("user_tokens").is_none());
        }
        let active = read(&cache, "active", "user").await;
        assert_eq!(active["has_data"], true);
        let highlights = &active["personal"]["highlights"];
        for key in ["max_context", "ws_reqs", "deep_thinking_pct"] {
            assert_eq!(highlights.get(key), Some(&Value::Null));
        }
        assert_eq!(highlights["deep_thinking_samples"], 0);
    }
}
