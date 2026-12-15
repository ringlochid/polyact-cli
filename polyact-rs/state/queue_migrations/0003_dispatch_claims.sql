-- Independent of queue revisions. An idle check that declines a submission
-- must not trigger another idle check by updating the payload row.
CREATE TABLE queued_dispatch_claims (
    item_id TEXT PRIMARY KEY NOT NULL,
    ticket TEXT NOT NULL
);
CREATE TRIGGER queued_dispatch_cleanup AFTER DELETE ON queued_items
BEGIN
    DELETE FROM queued_dispatch_claims WHERE item_id = OLD.id;
END;
