-- Subtasks are ordinary tasks nested under another task. They keep their own
-- due date, priority, completion and project column while inheriting the
-- parent's project. Deleting a parent deletes its subtree.
ALTER TABLE tasks
    ADD COLUMN parent_task_id UUID REFERENCES tasks(id) ON DELETE CASCADE;

CREATE INDEX tasks_parent_idx ON tasks(parent_task_id);
