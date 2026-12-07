-- Journal replaces the separate daily-note surface. Keep existing daily
-- notes as ordinary vault notes so no writing is lost, then the UI can stop
-- offering the second daily system.
UPDATE notes
SET kind = 'note', daily_date = NULL
WHERE kind = 'daily';
