-- Hollowmark mailbox and public mirror (Cloudflare D1).
CREATE TABLE IF NOT EXISTS blobs (key TEXT PRIMARY KEY, value TEXT NOT NULL, updated INTEGER NOT NULL);
CREATE TABLE IF NOT EXISTS events (idx INTEGER PRIMARY KEY, line TEXT NOT NULL);
-- A code is an account (Dec 2 2026): its name (shown where players speak), its state (NULL open, 'waiting' for
-- the keeper's yes, 'refused') and the hashed address it was made from. Added with:
-- ALTER TABLE codes ADD COLUMN name TEXT; ALTER TABLE codes ADD COLUMN state TEXT; ALTER TABLE codes ADD COLUMN place TEXT;
CREATE TABLE IF NOT EXISTS codes (code TEXT PRIMARY KEY, note TEXT, created INTEGER NOT NULL, name TEXT, state TEXT, place TEXT);
CREATE UNIQUE INDEX IF NOT EXISTS codes_name ON codes (name COLLATE NOCASE);
CREATE TABLE IF NOT EXISTS groups (
  code TEXT PRIMARY KEY, body TEXT NOT NULL, status TEXT NOT NULL,
  reason TEXT, ids TEXT, submitted INTEGER NOT NULL, updated INTEGER NOT NULL
);
-- Whispers to a player's own characters and world event proposals, by invite code.
CREATE TABLE IF NOT EXISTS messages (
  id INTEGER PRIMARY KEY AUTOINCREMENT, kind TEXT NOT NULL, code TEXT NOT NULL,
  target TEXT, text TEXT NOT NULL, created INTEGER NOT NULL, taken INTEGER NOT NULL DEFAULT 0
);
-- Character portraits as base64 images, by character id; "pending:<code>:<i>"
-- holds one sent with a group until it is taken in (mime "auto": paint it then).
CREATE TABLE IF NOT EXISTS portraits (id TEXT PRIMARY KEY, mime TEXT NOT NULL, data TEXT NOT NULL, updated INTEGER NOT NULL);
-- A character a player adds to their group already in the world, taken in between sessions.
CREATE TABLE IF NOT EXISTS additions (
  id INTEGER PRIMARY KEY AUTOINCREMENT, code TEXT NOT NULL, body TEXT NOT NULL, status TEXT NOT NULL,
  reason TEXT, cid TEXT, submitted INTEGER NOT NULL, updated INTEGER NOT NULL
);
-- The event log, 500 lines a row (a row a line cost ~95,000 row writes a day). The old
-- one-row-a-line table "events" is no longer used; dropping it would cost a write a row.
CREATE TABLE IF NOT EXISTS event_pages (page INTEGER PRIMARY KEY, lines TEXT NOT NULL);
-- Questions players with a code ask Logos on the site, answered one at a time on the world's host.
CREATE TABLE IF NOT EXISTS chats (
  id INTEGER PRIMARY KEY AUTOINCREMENT, code TEXT NOT NULL, question TEXT NOT NULL,
  answer TEXT, status TEXT NOT NULL, created INTEGER NOT NULL, answered INTEGER,
  -- What Logos noted for its next wake while answering, and what came of each: [{id, note, outcome, session}].
  notes TEXT,
  -- Asked with @Logos in the tavern: the line's id (talk.id); the answer goes to the tavern.
  room INTEGER
);
-- Feedback anyone sends from the site to the people who run the world (a code is kept if the sender has one).
CREATE TABLE IF NOT EXISTS feedback (
  id INTEGER PRIMARY KEY AUTOINCREMENT, code TEXT, name TEXT, text TEXT NOT NULL, created INTEGER NOT NULL
);
-- The tavern: one room where players with a code talk to each other. "reply" is the chats.id
-- a Logos line answers (code NULL). Not part of the game: no character hears it. "room" is a people's
-- hall (its faction id), read only by codes with someone in it; NULL the tavern.
-- Two faction ids joined by "+" (sorted) are the letters between two peoples, read by the players of both.
-- Added Oct 29 2026: ALTER TABLE talk ADD COLUMN room TEXT;
CREATE TABLE IF NOT EXISTS talk (
  id INTEGER PRIMARY KEY AUTOINCREMENT, code TEXT, name TEXT NOT NULL, grp TEXT, text TEXT NOT NULL,
  created INTEGER NOT NULL, reply INTEGER, room TEXT
);
-- How often each group's agent calls each MCP tool, by UTC day: what agents use (the chronicle tool
-- was dropped on Oct 29 2026 with no way to tell whether any agent read it).
CREATE TABLE IF NOT EXISTS tool_calls (
  day TEXT NOT NULL, grp TEXT NOT NULL, tool TEXT NOT NULL, n INTEGER NOT NULL, PRIMARY KEY (day, grp, tool)
);
-- A player speaking with one of their own characters (Nov 20 2026): what the player said, the character's
-- answer (written by `hollowmark site voice`, scripts/voice.sh, as the character), pending until then.
CREATE TABLE IF NOT EXISTS speech (
  id INTEGER PRIMARY KEY AUTOINCREMENT, code TEXT NOT NULL, target TEXT NOT NULL, said TEXT NOT NULL,
  reply TEXT, status TEXT NOT NULL, created INTEGER NOT NULL, answered INTEGER
);
