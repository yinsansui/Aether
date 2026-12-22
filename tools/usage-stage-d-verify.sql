-- After R1 db prepare, before/after cutover and again during observation.
-- A nonzero identity gap is expected before cutover only. Compare old/new billing
-- only while stopped. After restart use settled wallet/day totals and application logs.
BEGIN TRANSACTION ISOLATION LEVEL REPEATABLE READ READ ONLY;
SELECT * FROM public.usage_storage_migration_state;
-- Each check returns a name and a count for automated cutover verification.
-- After restart facts_only includes new traffic, legacy_only can include retention.
SELECT 'identity_gaps' AS check_name,count(*) AS failures FROM public.usage_facts f
FULL JOIN public.usage_request_keys k USING (created_at,id,request_id)
WHERE k.id IS NULL OR f.id IS NULL
UNION ALL SELECT 'legacy_only',count(*) FROM public.usage u
LEFT JOIN public.usage_facts f USING(created_at,id,request_id) WHERE f.id IS NULL
UNION ALL SELECT 'facts_only',count(*) FROM public.usage_facts f
LEFT JOIN public.usage u USING(created_at,id,request_id) WHERE u.id IS NULL
UNION ALL SELECT 'missing_audits',count(*) FROM public.usage_facts f
LEFT JOIN public.usage_audit_payloads a USING (created_at,request_id) WHERE a.request_id IS NULL
UNION ALL SELECT 'orphan_audits',count(*) FROM public.usage_audit_payloads a
LEFT JOIN public.usage_facts f USING (created_at,request_id) WHERE f.request_id IS NULL
UNION ALL SELECT 'orphan_usage_body_blobs',count(*) FROM public.usage_body_blobs b
LEFT JOIN public.usage_request_keys k USING(request_id) WHERE k.id IS NULL
UNION ALL SELECT 'orphan_usage_http_audits',count(*) FROM public.usage_http_audits b
LEFT JOIN public.usage_request_keys k USING(request_id) WHERE k.id IS NULL
UNION ALL SELECT 'orphan_usage_routing_snapshots',count(*) FROM public.usage_routing_snapshots b
LEFT JOIN public.usage_request_keys k USING(request_id) WHERE k.id IS NULL
UNION ALL SELECT 'mismatched_billing',count(*) FROM public.usage u
JOIN public.usage_facts f USING (created_at,id,request_id)
LEFT JOIN public.usage_settlement_snapshots s ON s.request_id=u.request_id
LEFT JOIN public.usage_audit_payloads a ON a.created_at=f.created_at AND a.request_id=f.request_id
WHERE ROW(f.billing_status,f.wallet_id,f.actual_total_cost_usd,f.total_cost_usd,f.finalized_at)
IS DISTINCT FROM ROW(COALESCE(s.billing_status,u.billing_status),COALESCE(s.wallet_id,u.wallet_id),
    COALESCE(s.billing_actual_total_cost_usd,u.actual_total_cost_usd,0),
    COALESCE(s.billing_total_cost_usd,u.total_cost_usd,0),COALESCE(s.finalized_at,u.finalized_at))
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
UNION ALL SELECT 'missing_balance_pairs',count(*) FROM public.usage_facts f
LEFT JOIN public.usage_audit_payloads a USING(created_at,request_id)
WHERE f.billing_status='settled'
  AND (a.wallet_balance_before IS NULL OR a.wallet_balance_after IS NULL)
UNION ALL SELECT 'duplicate_settlements',count(*) FROM (
    SELECT request_id FROM public.usage_facts WHERE billing_status='settled'
    GROUP BY request_id HAVING count(*)>1
) d;
-- Reconcile with wallet records. One row per request alone cannot prove no external double charge.
SELECT date_trunc('day',finalized_at,'UTC') AS day,wallet_id,count(*),sum(actual_total_cost_usd),
       sum(a.wallet_balance_before-a.wallet_balance_after) AS balance_debit
FROM public.usage_facts f JOIN public.usage_audit_payloads a USING (created_at,request_id)
WHERE f.billing_status='settled' AND f.finalized_at >= current_date-3
GROUP BY 1,2 ORDER BY 1,2;
-- Compare two samples after subtracting these checks and admin reads. Confirm with
-- pg_stat_statements/application logs and stats_reset. A single sample cannot prove inactivity.
SELECT stats_reset FROM pg_stat_database WHERE datname=current_database();
SELECT relname,seq_scan,idx_scan,n_tup_ins,n_tup_upd,n_tup_del
FROM pg_stat_user_tables WHERE schemaname='public' AND relname IN ('usage','usage_settlement_snapshots');
SELECT pid,application_name,state FROM pg_stat_activity
WHERE datname=current_database() AND pid<>pg_backend_pid() AND state='active'
  AND query ~* '\m(from|join|update|into|table|analyze|truncate)\s+("?public"?\.)?"?(usage|usage_settlement_snapshots)"?(\s|[,;()]|$)';
COMMIT;
