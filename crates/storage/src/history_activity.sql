-- Counts of discarded projections, not evidence. A session may span packages;
-- session and receipt counts have no inferred language attribution.
INSERT INTO history_activity
SELECT day-((day+3)%days),days,package_id,kind,sum(n)
FROM (
    SELECT closed/86400 AS day, CASE WHEN closed < ?1 THEN 7 ELSE 1 END AS days,
           package_id,kind,n
    FROM history_sessions JOIN (
        SELECT id AS session_id,'' AS package_id,'session' AS kind,1 AS n FROM history_batch
        UNION ALL SELECT session_id,'','receipt',count(*) FROM review_receipts
            WHERE session_id IN history_batch GROUP BY session_id
        UNION ALL SELECT session_id,json_extract(admission,'$.packageId'),'work',count(*)
            FROM review_work WHERE session_id IN history_batch GROUP BY 1,2
        UNION ALL SELECT session_id,json_extract(projection,'$.packageId'),'encounter',count(*)
            FROM review_encounters WHERE session_id IN history_batch GROUP BY 1,2
        UNION ALL SELECT e.session_id,d.package_id,
            json_array('disclosure',d.kind,d.target_id,d.capability),count(*)
            FROM review_encounters e JOIN review_disclosures d ON d.encounter_id=e.id
            WHERE e.session_id IN history_batch GROUP BY 1,2,3
    ) ON session_id=history_sessions.id
)
GROUP BY 1,2,3,4
ON CONFLICT DO UPDATE SET quantity=quantity+excluded.quantity
