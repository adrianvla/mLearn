-- The caller freezes a terminal cohort in temp.history_batch. Boundaries are
-- UTC days; older cohorts use Monday-start weeks. Keep distributions, not means.
INSERT INTO history_review
SELECT day-((day+3)%days), days, package_id,revision,material,direction,contract,
       probe,purpose,conditions,outcomes,count(*),min(sequence)
FROM (
    SELECT l.*,created_at/86400 AS day,
           CASE WHEN created_at < ?1 THEN 7 ELSE 1 END AS days
    FROM history_live l WHERE active=1 AND session_id IN history_batch
)
GROUP BY 1,2,3,4,5,6,7,8,9,10,11
ON CONFLICT DO UPDATE SET attempts=attempts+excluded.attempts
