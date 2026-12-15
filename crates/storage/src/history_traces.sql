INSERT INTO history_activity
SELECT day-((day+3)%days),days,package_id,kind,count(*)
FROM (
    SELECT cast(json_extract(t.data,'$.atMs')/86400000 AS INTEGER) AS day,
           CASE WHEN json_extract(t.data,'$.atMs') < ?1*1000 THEN 7 ELSE 1 END AS days,
           json_extract(c.data,'$.packageId') AS package_id,
           'trace:'||json_extract(t.data,'$.kind') AS kind
    FROM conversation_traces t JOIN conversation_generations g ON g.id=t.generation_id
    JOIN conversations c ON c.id=g.conversation_id WHERE g.id IN history_generations
)
GROUP BY 1,2,3,4
ON CONFLICT DO UPDATE SET quantity=quantity+excluded.quantity
