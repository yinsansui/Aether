UPDATE public.usage_storage_migration_state
SET status = $2,
    oldest_migrated_created_at = $3,
    oldest_migrated_id = $4,
    updated_at = clock_timestamp()
WHERE migration_key = $1
  AND status <> 'paused'
  AND status = $5
  AND oldest_migrated_created_at IS NOT DISTINCT FROM $6
  AND oldest_migrated_id IS NOT DISTINCT FROM $7
  AND updated_at = $8
