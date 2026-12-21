use super::{DataLayerError, Postgres, SqlxResultExt, UpsertUsageRecord, Uuid};

// Call after taking the sorted request locks. A conflict must never move the first
// timestamp: the next statement joins on the exact timestamptz, without a round trip
// through the public API's historically second-valued created_at_unix_ms.
pub(super) async fn claim<'a>(
    tx: &mut sqlx::Transaction<'_, Postgres>,
    usages: impl IntoIterator<Item = &'a UpsertUsageRecord>,
) -> Result<(), DataLayerError> {
    let mut requests = Vec::new();
    let mut ids = Vec::new();
    let mut seconds = Vec::new();
    for usage in usages {
        requests.push(usage.request_id.as_str());
        ids.push(Uuid::new_v4().to_string());
        seconds.push(usage.created_at_unix_ms.map(|s| s as f64));
    }
    sqlx::query(
        "INSERT INTO public.usage_request_keys (request_id,id,created_at)
         SELECT request_id,id,COALESCE(to_timestamp(seconds),now())
         FROM unnest($1::text[], $2::text[], $3::float8[]) AS incoming(request_id,id,seconds)
         ON CONFLICT (request_id) DO NOTHING",
    )
    .bind(requests)
    .bind(ids)
    .bind(seconds)
    .execute(&mut **tx)
    .await
    .map_postgres_err()?;
    Ok(())
}
