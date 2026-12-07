-- Remove the empty folders every account used to receive with the old daily
-- note/template setup. Non-empty folders and user-created child folders stay.
DELETE FROM folders f
WHERE f.parent_id IS NULL
  AND lower(f.name) IN ('daily', 'templates')
  AND NOT EXISTS (SELECT 1 FROM notes n WHERE n.folder_id = f.id)
  AND NOT EXISTS (SELECT 1 FROM folders c WHERE c.parent_id = f.id);
