SELECT id, created_at, request_id
FROM public.usage
ORDER BY created_at DESC, id ASC
LIMIT $1
