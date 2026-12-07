-- Each project gets one terminal "done" column. Completing a task from Today,
-- Tasks, Inbox or a project moves it there while remembering the column it
-- came from, so reopening restores the previous workflow position.
ALTER TABLE project_sections ADD COLUMN is_done BOOLEAN NOT NULL DEFAULT FALSE;
ALTER TABLE tasks
    ADD COLUMN pre_completion_section_id UUID REFERENCES project_sections(id) ON DELETE SET NULL;

UPDATE project_sections
SET is_done = TRUE
WHERE lower(name) IN ('done', 'complete', 'completed', 'published', 'shipped', 'closed');

-- Keep only the first terminal-looking column per project before adding the
-- uniqueness guarantee.
WITH ranked AS (
    SELECT id, row_number() OVER (
        PARTITION BY project_id ORDER BY sort_order, lower(name), id
    ) AS position
    FROM project_sections
    WHERE is_done
)
UPDATE project_sections s
SET is_done = FALSE
FROM ranked r
WHERE s.id = r.id AND r.position > 1;

INSERT INTO project_sections (project_id, name, sort_order, is_done)
SELECT p.id, 'Done', COALESCE((
    SELECT max(s.sort_order) + 1 FROM project_sections s WHERE s.project_id = p.id
), 0), TRUE
FROM projects p
WHERE NOT EXISTS (
    SELECT 1 FROM project_sections s WHERE s.project_id = p.id AND s.is_done
);

CREATE UNIQUE INDEX project_sections_one_done_idx
    ON project_sections(project_id)
    WHERE is_done;

WITH done AS (
    SELECT DISTINCT ON (project_id) project_id, id AS done_id
    FROM project_sections
    WHERE is_done
    ORDER BY project_id, sort_order, lower(name)
)
UPDATE tasks t
SET pre_completion_section_id = t.section_id,
    section_id = d.done_id
FROM done d
WHERE t.project_id = d.project_id
  AND t.completed
  AND t.section_id IS DISTINCT FROM d.done_id;
