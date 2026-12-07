-- Project sections become the project board columns.
-- Give every existing project a starting set of columns and map legacy
-- board_status values onto those columns so no task disappears from the board.
INSERT INTO project_sections (project_id, name, sort_order)
SELECT p.id, v.name, v.ord
FROM projects p
CROSS JOIN (
    VALUES
        ('Ideas', 0),
        ('Drafting', 1),
        ('Ready', 2),
        ('Published', 3)
) AS v(name, ord)
WHERE NOT EXISTS (
    SELECT 1 FROM project_sections s WHERE s.project_id = p.id
);

UPDATE tasks t
SET section_id = s.id
FROM project_sections s
WHERE t.project_id = s.project_id
  AND t.section_id IS NULL
  AND lower(s.name) = lower(t.board_status);

UPDATE tasks t
SET section_id = (
    SELECT s.id
    FROM project_sections s
    WHERE s.project_id = t.project_id
    ORDER BY s.sort_order, lower(s.name)
    LIMIT 1
)
WHERE t.project_id IS NOT NULL
  AND t.section_id IS NULL;

CREATE INDEX IF NOT EXISTS books_cover_idx ON books(cover_media_id);
CREATE INDEX IF NOT EXISTS sections_project_order_idx ON project_sections(project_id, sort_order, name);
