// Only upgrade tests seed the historical tables. Exercise the same JSON conversion
// as a legacy restore, including the settlement override and precise partition key.
async fn project_legacy_usage_fixtures(pool: &sqlx::PgPool) {
    let rows: Vec<(serde_json::Value, serde_json::Value)> = sqlx::query_as(
        "SELECT to_jsonb(u),COALESCE(to_jsonb(s),'{}'::jsonb)
         FROM public.usage u LEFT JOIN public.usage_settlement_snapshots s USING(request_id)",
    )
    .fetch_all(pool)
    .await
    .unwrap();
    for (usage, snapshot) in rows {
        let fact: serde_json::Value = sqlx::query_scalar(include_str!(
            "../runtime/src/lifecycle/export/import_legacy_usage.sql"
        ))
        .bind(usage)
        .bind(snapshot)
        .fetch_one(pool)
        .await
        .unwrap();
        sqlx::query("SELECT public.ensure_usage_partition_for_timestamp(($1::jsonb->>'created_at')::timestamptz)")
            .bind(&fact).execute(pool).await.unwrap();
        let pre_d: bool =
            sqlx::query_scalar("SELECT to_regclass('public.usage_request_keys') IS NULL")
                .fetch_one(pool)
                .await
                .unwrap();
        if !pre_d {
            sqlx::query("INSERT INTO public.usage_request_keys(request_id,id,created_at)
                SELECT $1::jsonb->>'request_id',$1::jsonb->>'id',($1::jsonb->>'created_at')::timestamptz
                ON CONFLICT DO NOTHING").bind(&fact).execute(pool).await.unwrap();
        }
        sqlx::query("WITH a AS (
            INSERT INTO public.usage_audit_payloads SELECT * FROM jsonb_populate_record(NULL::public.usage_audit_payloads,$1::jsonb->'__audit')
            ON CONFLICT DO NOTHING
        )
        INSERT INTO public.usage_facts SELECT * FROM jsonb_populate_record(NULL::public.usage_facts,$1::jsonb)
        ON CONFLICT DO NOTHING").bind(&fact).execute(pool).await.unwrap();
    }
}
