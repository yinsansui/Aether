-- Run with psql -X -v ON_ERROR_STOP=1 after stopping every writer and running R1 db prepare.
-- Rehearse key/index builds, temp space and WAL on a restored copy. Keep all writers
-- stopped until COMMIT and verification. Unexpected repair volume fails before key loading.
-- Never replay against a live R1 database. Reruns before the first R1 write are safe.
BEGIN;
SET LOCAL lock_timeout = '2s';
LOCK TABLE public.usage, public.usage_settlement_snapshots IN SHARE MODE NOWAIT;
LOCK TABLE public.usage_request_keys, public.usage_facts, public.usage_audit_payloads
  IN SHARE ROW EXCLUSIVE MODE NOWAIT;
DO $$
BEGIN
    IF EXISTS (SELECT FROM public.usage WHERE request_body IS NOT NULL OR response_body IS NOT NULL
        OR provider_request_body IS NOT NULL OR client_response_body IS NOT NULL
        OR request_body_compressed IS NOT NULL OR response_body_compressed IS NOT NULL
        OR provider_request_body_compressed IS NOT NULL OR client_response_body_compressed IS NOT NULL
        OR request_headers IS NOT NULL OR response_headers IS NOT NULL
        OR provider_request_headers IS NOT NULL OR client_response_headers IS NOT NULL)
    THEN RAISE EXCEPTION 'Legacy inline bodies or headers require separate migration'; END IF;
    IF EXISTS (
        SELECT FROM public.usage AS u FULL JOIN public.usage_facts AS f USING (created_at,id,request_id)
        LEFT JOIN public.usage_settlement_snapshots AS s ON s.request_id = u.request_id
        WHERE u.id IS NULL OR f.id IS NULL OR
          ROW(f.billing_status,f.finalized_at,f.wallet_id,f.total_cost_usd,f.actual_total_cost_usd)
          IS DISTINCT FROM ROW(COALESCE(s.billing_status,u.billing_status),
              COALESCE(s.finalized_at,u.finalized_at),COALESCE(s.wallet_id,u.wallet_id),
              COALESCE(s.billing_total_cost_usd,u.total_cost_usd,0),
              COALESCE(s.billing_actual_total_cost_usd,u.actual_total_cost_usd,0))
    ) THEN RAISE EXCEPTION 'Complete Stage B and reconcile billing before cutover'; END IF;
END $$;

-- Never lock or rewrite equivalent v4 audits to preserve an older v3 snapshot.
-- Compare JSON numbers at the legacy numeric(20,8) scale. Missing and quoted prices never match.
CREATE TEMP TABLE stage_d_repairs ON COMMIT DROP AS
SELECT u.created_at,u.request_id,a.request_id IS NULL AS missing
FROM public.usage u
LEFT JOIN public.usage_settlement_snapshots s USING(request_id)
LEFT JOIN public.usage_audit_payloads a ON a.created_at=u.created_at AND a.request_id=u.request_id
WHERE a.request_id IS NULL
       OR (COALESCE(s.cache_creation_price_per_1m,u.cache_creation_price_per_1m) IS NOT NULL AND
           CASE WHEN a.cache_creation_price_per_1m IS NOT NULL
                THEN a.cache_creation_price_per_1m IS DISTINCT FROM COALESCE(s.cache_creation_price_per_1m,u.cache_creation_price_per_1m)
                WHEN jsonb_typeof(a.settlement_snapshot #> '{resolved_variables,cache_creation_price_per_1m}') = 'number'
                THEN COALESCE(s.cache_creation_price_per_1m,u.cache_creation_price_per_1m) IS DISTINCT FROM
                     round((a.settlement_snapshot #>> '{resolved_variables,cache_creation_price_per_1m}')::numeric, 8)
                ELSE true END)
       OR (COALESCE(s.cache_read_price_per_1m,u.cache_read_price_per_1m) IS NOT NULL AND
           CASE WHEN a.cache_read_price_per_1m IS NOT NULL
                THEN a.cache_read_price_per_1m IS DISTINCT FROM COALESCE(s.cache_read_price_per_1m,u.cache_read_price_per_1m)
                WHEN jsonb_typeof(a.settlement_snapshot #> '{resolved_variables,cache_read_price_per_1m}') = 'number'
                THEN COALESCE(s.cache_read_price_per_1m,u.cache_read_price_per_1m) IS DISTINCT FROM
                     round((a.settlement_snapshot #>> '{resolved_variables,cache_read_price_per_1m}')::numeric, 8)
                ELSE true END)
       OR (COALESCE(s.price_per_request,u.price_per_request) IS NOT NULL AND
           CASE WHEN a.price_per_request IS NOT NULL
                THEN a.price_per_request IS DISTINCT FROM COALESCE(s.price_per_request,u.price_per_request)
                WHEN jsonb_typeof(a.settlement_snapshot #> '{resolved_variables,price_per_request}') = 'number'
                THEN COALESCE(s.price_per_request,u.price_per_request) IS DISTINCT FROM
                     round((a.settlement_snapshot #>> '{resolved_variables,price_per_request}')::numeric, 8)
                ELSE true END)
       OR CASE WHEN NULLIF(a.settlement_snapshot,'null') IS NULL
               THEN NULLIF((regexp_replace(u.request_metadata::text,$re$(?<!\\)((?:\\\\)*)\\u0000$re$,$re$\1$re$,'g')::jsonb)->'billing_snapshot','null') IS NOT NULL
               ELSE false END
LIMIT 10001;
DO $$
BEGIN
    IF (SELECT count(*) FROM stage_d_repairs)>10000 THEN
        RAISE EXCEPTION 'More than 10000 audit repairs. Reconcile outliers offline before cutover';
    END IF;
END $$;
ANALYZE stage_d_repairs;

INSERT INTO public.usage_request_keys (request_id,id,created_at)
SELECT request_id,id,created_at FROM public.usage_facts
ON CONFLICT (request_id) DO NOTHING;

DO $$
BEGIN
    IF EXISTS (SELECT FROM public.usage_request_keys k FULL JOIN public.usage_facts f
               USING (created_at,id,request_id) WHERE k.id IS NULL OR f.id IS NULL)
    THEN RAISE EXCEPTION 'Duplicate or inconsistent usage identity'; END IF;
END $$;

WITH source AS (
    SELECT r.created_at AS fact_time,r.request_id AS fact_request,s.*,
           regexp_replace(u.request_metadata::text,$re$(?<!\\)((?:\\\\)*)\\u0000$re$,$re$\1$re$,'g')::jsonb AS meta,
           u.wallet_balance_before AS old_wallet_balance_before,
           u.wallet_balance_after AS old_wallet_balance_after,
           u.wallet_recharge_balance_before AS old_wallet_recharge_balance_before,
           u.wallet_recharge_balance_after AS old_wallet_recharge_balance_after,
           u.wallet_gift_balance_before AS old_wallet_gift_balance_before,
           u.wallet_gift_balance_after AS old_wallet_gift_balance_after,
           u.rate_multiplier AS old_rate_multiplier,
           u.cache_creation_price_per_1m AS old_creation,
           u.cache_read_price_per_1m AS old_read,u.price_per_request AS old_request
    FROM stage_d_repairs r JOIN public.usage u USING(request_id,created_at)
    LEFT JOIN public.usage_settlement_snapshots s USING(request_id)
    WHERE r.missing
)
INSERT INTO public.usage_audit_payloads AS a (
    created_at,request_id,request_metadata_ext,settlement_snapshot_schema_version,
    settlement_snapshot,billing_dimensions,wallet_balance_before,wallet_balance_after,
    wallet_recharge_balance_before,wallet_recharge_balance_after,wallet_gift_balance_before,
    wallet_gift_balance_after,provider_monthly_used_usd,billing_snapshot_schema_version,
    billing_snapshot_status,rate_multiplier,is_free_tier,billing_pricing_source,billing_rule_id,
    billing_rule_version,cache_creation_price_per_1m,cache_read_price_per_1m,price_per_request,updated_at
)
SELECT fact_time,fact_request,
    CASE WHEN jsonb_typeof(meta)='object'
         THEN NULLIF(meta - ARRAY['settlement_snapshot','billing_dimensions'],'{}'::jsonb)
         ELSE meta END,
    COALESCE(settlement_snapshot_schema_version,left(meta->'settlement_snapshot'->>'schema_version',20)),
    COALESCE(NULLIF(settlement_snapshot,'null'),NULLIF(meta->'settlement_snapshot','null'),NULLIF(meta->'billing_snapshot','null')),
    COALESCE(NULLIF(billing_dimensions,'null'),NULLIF(meta->'billing_dimensions','null')),
    COALESCE(wallet_balance_before,old_wallet_balance_before),COALESCE(wallet_balance_after,old_wallet_balance_after),COALESCE(wallet_recharge_balance_before,old_wallet_recharge_balance_before),COALESCE(wallet_recharge_balance_after,old_wallet_recharge_balance_after),
    COALESCE(wallet_gift_balance_before,old_wallet_gift_balance_before),COALESCE(wallet_gift_balance_after,old_wallet_gift_balance_after),provider_monthly_used_usd,billing_snapshot_schema_version,
    billing_snapshot_status,COALESCE(rate_multiplier,old_rate_multiplier),is_free_tier,billing_pricing_source,billing_rule_id,
    billing_rule_version,COALESCE(cache_creation_price_per_1m,old_creation),
    COALESCE(cache_read_price_per_1m,old_read),COALESCE(price_per_request,old_request),now()
FROM source;

UPDATE public.usage_audit_payloads a SET
    cache_creation_price_per_1m=COALESCE(s.cache_creation_price_per_1m,u.cache_creation_price_per_1m,a.cache_creation_price_per_1m),
    cache_read_price_per_1m=COALESCE(s.cache_read_price_per_1m,u.cache_read_price_per_1m,a.cache_read_price_per_1m),
    price_per_request=COALESCE(s.price_per_request,u.price_per_request,a.price_per_request),
    settlement_snapshot=COALESCE(NULLIF(a.settlement_snapshot,'null'),
        NULLIF((regexp_replace(u.request_metadata::text,$re$(?<!\\)((?:\\\\)*)\\u0000$re$,$re$\1$re$,'g')::jsonb)->'billing_snapshot','null'))
FROM stage_d_repairs r JOIN public.usage u USING(request_id,created_at)
LEFT JOIN public.usage_settlement_snapshots s USING(request_id)
WHERE NOT r.missing AND a.request_id=r.request_id AND a.created_at=r.created_at;

-- FK removal and the ready marker must roll back together on failure.
ALTER TABLE public.usage_body_blobs
    DROP CONSTRAINT IF EXISTS usage_body_blobs_request_id_fkey;
ALTER TABLE public.usage_http_audits
    DROP CONSTRAINT IF EXISTS usage_http_audits_request_id_fkey;
ALTER TABLE public.usage_routing_snapshots
    DROP CONSTRAINT IF EXISTS usage_routing_snapshots_request_id_fkey;

INSERT INTO public.usage_storage_migration_state(migration_key,status)
VALUES ('stage_d','ready')
ON CONFLICT (migration_key) DO UPDATE SET status='ready',updated_at=now();
COMMIT;
