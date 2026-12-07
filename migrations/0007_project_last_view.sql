-- Remember the project view the user actually used last, independently of the
-- view selected at creation. Null means no view has been chosen yet.
ALTER TABLE projects ADD COLUMN last_view TEXT;
