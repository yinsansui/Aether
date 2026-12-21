-- RELEASE 2 ONLY. After 1-3 days, verify zero old traffic, reconcile wallets and
-- restore-test an off-volume backup. Run in a dedicated approved session with
-- SET aether.allow_usage_retire = 'on'; Never include in db prepare.
BEGIN;
SET LOCAL lock_timeout = '2s';
LOCK TABLE public.usage_settlement_snapshots, public.usage IN ACCESS EXCLUSIVE MODE NOWAIT;
DO $$
BEGIN
    IF current_setting('aether.allow_usage_retire',true) IS DISTINCT FROM 'on'
       OR NOT EXISTS (SELECT FROM public.usage_storage_migration_state
                      WHERE migration_key='stage_d' AND (status='ready' OR
                            (status='fresh' AND NOT EXISTS (SELECT FROM public.usage)
                             AND NOT EXISTS (SELECT FROM public.usage_settlement_snapshots))))
    THEN RAISE EXCEPTION 'Usage retirement is not approved or cutover incomplete'; END IF;
    IF EXISTS (
        SELECT FROM unnest(ARRAY[20260422110000,20260422120000,20260504120000,
            20260505120000,20260517012000,20260716010000,20260722140744,
            20260929000100,20260929120000]::bigint[]) required(version)
        LEFT JOIN public.schema_backfills b USING(version) WHERE b.success IS NOT TRUE
    ) THEN RAISE EXCEPTION 'Run db prepare to complete historical backfills before retirement'; END IF;
END $$;
DROP TABLE public.usage_settlement_snapshots, public.usage RESTRICT;
DROP FUNCTION public.invalidate_stats_hourly_user_totals_from_settlement() RESTRICT;
UPDATE public.usage_storage_migration_state SET status='retired',updated_at=now()
WHERE migration_key='stage_d';
COMMIT;
