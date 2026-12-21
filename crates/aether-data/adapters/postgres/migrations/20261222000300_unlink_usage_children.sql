-- All writers and cleanup jobs must be stopped before the cutover.
SET LOCAL lock_timeout = '2s';
-- Auto-prepare may run on application startup. Only a clean install can serve
-- immediately. Existing installations need the offline identity and price copy.
INSERT INTO public.usage_storage_migration_state (migration_key, status)
SELECT 'stage_d', CASE WHEN EXISTS (SELECT FROM public.usage)
                         OR EXISTS (SELECT FROM public.usage_facts)
                       THEN 'pending' ELSE 'fresh' END
ON CONFLICT (migration_key) DO NOTHING;

DO $$
BEGIN
    IF EXISTS (SELECT FROM public.usage_storage_migration_state
               WHERE migration_key='stage_d' AND status='fresh') THEN
        ALTER TABLE public.usage_body_blobs
            DROP CONSTRAINT IF EXISTS usage_body_blobs_request_id_fkey;
        ALTER TABLE public.usage_http_audits
            DROP CONSTRAINT IF EXISTS usage_http_audits_request_id_fkey;
        ALTER TABLE public.usage_routing_snapshots
            DROP CONSTRAINT IF EXISTS usage_routing_snapshots_request_id_fkey;
    END IF;
END $$;
