SELECT id, created_at, request_id
FROM public.usage
-- Give the mixed-direction index a range start. Only the cursor timestamp needs the id filter.
WHERE created_at <= $1 AND (created_at < $1 OR id > $2)
ORDER BY created_at DESC, id ASC
LIMIT $3
