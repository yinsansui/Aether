-- psql -X -v day=2026-12-13 -f tools/repair-daily-usage-costs.sql
-- One UTC day per invocation. Add -v apply=on to commit the previewed update.
\set ON_ERROR_STOP on
\if :{?apply}
\else
  \set apply off
\endif
BEGIN;
SET LOCAL TIME ZONE 'UTC';
SET LOCAL lock_timeout = '3s';
CREATE TEMP TABLE daily_cost_repair ON COMMIT DROP AS
WITH requests AS (
    SELECT f.total_cost_usd, a.settlement_snapshot->'cost_breakdown' AS costs
    FROM public.usage_facts f
    LEFT JOIN public.usage_audit_payloads a USING (created_at, request_id)
    WHERE f.created_at >= :'day'::date AND f.created_at < :'day'::date + 1
      AND f.status NOT IN ('pending', 'streaming')
      AND f.provider_name NOT IN ('unknown', 'pending')
), totals AS (
    SELECT count(*) AS requests, sum(total_cost_usd) AS total_cost,
           count(*) FILTER (WHERE total_cost_usd > 0 AND (
               jsonb_typeof(costs->'input_cost') IS DISTINCT FROM 'number' OR
               jsonb_typeof(costs->'output_cost') IS DISTINCT FROM 'number'
           )) AS missing_costs,
           sum(CASE WHEN jsonb_typeof(costs->'input_cost') = 'number'
               THEN (costs->>'input_cost')::numeric ELSE 0 END) AS input_cost,
           sum(CASE WHEN jsonb_typeof(costs->'output_cost') = 'number'
               THEN (costs->>'output_cost')::numeric ELSE 0 END) AS output_cost
    FROM requests
)
SELECT d.date, t.*,
       d.is_complete AND d.total_requests = t.requests AND d.total_cost = t.total_cost
       AND d.input_cost = 0 AND d.output_cost = 0 AND t.missing_costs = 0
       AND t.input_cost + t.output_cost > 0 AS eligible
FROM public.stats_daily d CROSS JOIN totals t WHERE d.date = :'day'::date;
TABLE daily_cost_repair;
\if :apply
UPDATE public.stats_daily d
SET input_cost = r.input_cost, output_cost = r.output_cost
FROM daily_cost_repair r
WHERE r.eligible AND d.date = r.date AND d.is_complete
  AND d.total_requests = r.requests AND d.total_cost = r.total_cost
  AND d.input_cost = 0 AND d.output_cost = 0
RETURNING d.date, d.input_cost, d.output_cost;
COMMIT;
\else
ROLLBACK;
\endif
