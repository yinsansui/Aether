SELECT u.request_id
FROM public.usage AS u
JOIN unnest($1::varchar[], $2::timestamptz[], $3::varchar[]) AS batch(id, created_at, request_id)
    USING (id, created_at, request_id)
ORDER BY u.id
FOR SHARE OF u
