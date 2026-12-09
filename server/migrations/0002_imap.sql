-- IMAP access: folders per inbox, a stable UID per message and the IMAP system flags.

-- A folder of an inbox. `INBOX` holds the captured mail; other folders (Drafts, Sent, …) only
-- receive what an IMAP client stores in them.
CREATE TABLE imap_folders (
    inbox_id        TEXT NOT NULL REFERENCES inboxes (id) ON DELETE CASCADE,
    name            TEXT NOT NULL,
    uid_validity    INTEGER NOT NULL,
    uid_next        INTEGER NOT NULL DEFAULT 1,
    created_at      INTEGER NOT NULL,
    PRIMARY KEY (inbox_id, name)
);

ALTER TABLE messages ADD COLUMN folder TEXT NOT NULL DEFAULT 'INBOX';
ALTER TABLE messages ADD COLUMN uid INTEGER NOT NULL DEFAULT 0;
ALTER TABLE messages ADD COLUMN is_answered INTEGER NOT NULL DEFAULT 0;
ALTER TABLE messages ADD COLUMN is_draft INTEGER NOT NULL DEFAULT 0;
-- Marked `\Deleted` over IMAP; the message is removed by the next EXPUNGE.
ALTER TABLE messages ADD COLUMN is_deleted INTEGER NOT NULL DEFAULT 0;

-- Existing messages get their UID in arrival order, per inbox.
UPDATE messages SET uid = ranked.n
FROM (SELECT id, ROW_NUMBER() OVER (PARTITION BY inbox_id ORDER BY received_at, id) AS n FROM messages) AS ranked
WHERE ranked.id = messages.id;

INSERT INTO imap_folders (inbox_id, name, uid_validity, uid_next, created_at)
SELECT i.id, 'INBOX', 1, COALESCE((SELECT MAX(m.uid) FROM messages m WHERE m.inbox_id = i.id), 0) + 1, i.created_at
FROM inboxes i;

CREATE UNIQUE INDEX messages_folder_uid ON messages (inbox_id, folder, uid);
