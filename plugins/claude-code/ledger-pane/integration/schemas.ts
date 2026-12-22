/**
 * Databases as older versions of the plugin wrote them, for the tests that
 * upgrade one: each is a script a new database is given.
 */
import { LATER, NOW, ROOT } from './harness.ts'

/**
 * The first schema, as the plugin wrote it before the tiers, holding two
 * Claude Code sessions' items: the database a migration starts from. Like
 * every database that schema opened, it is in WAL mode.
 */
export const FIRST_SCHEMA = `
PRAGMA journal_mode = WAL;
CREATE TABLE projects (root TEXT PRIMARY KEY, remote TEXT, first_seen TEXT NOT NULL);
CREATE TABLE items (
  project TEXT NOT NULL REFERENCES projects(root), id TEXT NOT NULL,
  kind TEXT NOT NULL CHECK (kind IN ('decision', 'bead')), title TEXT NOT NULL, status TEXT NOT NULL,
  options TEXT NOT NULL DEFAULT '[]', resolution TEXT, source TEXT NOT NULL, promoted_to TEXT,
  session_id TEXT NOT NULL, created_at TEXT NOT NULL, updated_at TEXT NOT NULL, settled_at TEXT,
  PRIMARY KEY (project, id)
);
CREATE TABLE events (
  seq INTEGER PRIMARY KEY, project TEXT NOT NULL, item_id TEXT NOT NULL, title TEXT NOT NULL,
  session_id TEXT NOT NULL, at TEXT NOT NULL, actor TEXT NOT NULL CHECK (actor IN ('agent', 'person', 'bd')),
  action TEXT NOT NULL, detail TEXT, delivered INTEGER NOT NULL DEFAULT 0
);
CREATE INDEX events_waiting ON events (session_id, delivered);
INSERT INTO projects VALUES ('${ROOT}', NULL, '${NOW}');
INSERT INTO items (project, id, kind, title, status, source, session_id, created_at, updated_at)
VALUES ('${ROOT}', 'D-AAAA', 'decision', 'Old', 'open', 'tool', 'old-1', '${NOW}', '${NOW}'),
  ('${ROOT}', 'ws-a1', 'bead', 'Old bead', 'open', 'shell', 'old-1', '${LATER}', '${LATER}'),
  ('${ROOT}', 'D-BBBB', 'decision', 'Other', 'open', 'tool', 'old-2', '${LATER}', '${LATER}');
PRAGMA user_version = 1;
`

/**
 * The third schema, as the plugin wrote it before beads became tickets,
 * holding what its migration must carry over: beads open and closed, one of
 * them closed with no settled time; an open decision answered from the pane
 * and one promoted; and events, with gaps in their `seq` as pruning leaves,
 * by each actor, on an item, on a ledger session, on a bead since untracked,
 * and one waiting to be told to Claude.
 */
export const THIRD_SCHEMA = `
PRAGMA journal_mode = WAL;
CREATE TABLE projects (
  root TEXT PRIMARY KEY,
  remote TEXT,
  first_seen TEXT NOT NULL
);
CREATE TABLE topics (
  project TEXT NOT NULL REFERENCES projects(root),
  id TEXT NOT NULL,
  name TEXT NOT NULL,
  archived_at TEXT,
  created_at TEXT NOT NULL,
  updated_at TEXT NOT NULL,
  PRIMARY KEY (project, id)
);
CREATE UNIQUE INDEX topics_name ON topics (project, name COLLATE NOCASE);
CREATE TABLE sessions (
  project TEXT NOT NULL REFERENCES projects(root),
  id TEXT NOT NULL,
  topic TEXT,
  name TEXT NOT NULL,
  name_source TEXT NOT NULL CHECK (name_source IN ('date', 'prompt', 'person')),
  topic_asked_at TEXT,
  first_prompt TEXT,
  created_at TEXT NOT NULL,
  updated_at TEXT NOT NULL,
  PRIMARY KEY (project, id),
  FOREIGN KEY (project, topic) REFERENCES topics(project, id)
);
CREATE TABLE session_links (
  claude_session TEXT NOT NULL,
  project TEXT NOT NULL,
  ledger_session TEXT NOT NULL,
  linked_at TEXT NOT NULL,
  PRIMARY KEY (claude_session, project),
  FOREIGN KEY (project, ledger_session) REFERENCES sessions(project, id)
);
CREATE TABLE items (
  project TEXT NOT NULL REFERENCES projects(root),
  id TEXT NOT NULL,
  ledger_session TEXT NOT NULL,
  kind TEXT NOT NULL CHECK (kind IN ('decision', 'bead')),
  title TEXT NOT NULL,
  status TEXT NOT NULL,
  options TEXT NOT NULL DEFAULT '[]',
  resolution TEXT,
  source TEXT NOT NULL,
  promoted_to TEXT,
  session_id TEXT NOT NULL,
  created_at TEXT NOT NULL,
  updated_at TEXT NOT NULL,
  settled_at TEXT,
  PRIMARY KEY (project, id),
  FOREIGN KEY (project, ledger_session) REFERENCES sessions(project, id)
);
CREATE TABLE events (
  seq INTEGER PRIMARY KEY,
  project TEXT NOT NULL,
  item_id TEXT NOT NULL,
  title TEXT NOT NULL,
  session_id TEXT NOT NULL,
  at TEXT NOT NULL,
  actor TEXT NOT NULL CHECK (actor IN ('agent', 'person', 'bd')),
  action TEXT NOT NULL,
  detail TEXT,
  delivered INTEGER NOT NULL DEFAULT 0
);
CREATE INDEX events_waiting ON events (session_id, delivered);
INSERT INTO projects VALUES ('${ROOT}', NULL, '${NOW}');
INSERT INTO sessions VALUES ('${ROOT}', 'S-0001', NULL, 'Oct 22', 'date', '${NOW}', 'the first prompt', '${NOW}', '${NOW}');
INSERT INTO session_links VALUES ('s1', '${ROOT}', 'S-0001', '${NOW}');
INSERT INTO items (project, id, ledger_session, kind, title, status, options, resolution, source, promoted_to, session_id,
  created_at, updated_at, settled_at)
VALUES
  ('${ROOT}', 'ws-a1', 'S-0001', 'bead', 'Open bead', 'in_progress', '[]', NULL, 'shell', NULL, 's1', '${NOW}', '${LATER}', NULL),
  ('${ROOT}', 'ws-b2', 'S-0001', 'bead', 'Closed bead', 'closed', '[]', NULL, 'shell', NULL, 's1', '${NOW}', '${LATER}', '${NOW}'),
  ('${ROOT}', 'ws-c3', 'S-0001', 'bead', 'Closed, unsettled', 'closed', '[]', NULL, 'shell', NULL, 's1', '${NOW}', '${LATER}', NULL),
  ('${ROOT}', 'D-AAAA', 'S-0001', 'decision', 'Which store?', 'open', '["SQLite","JSON"]', NULL, 'tool', NULL, 's1', '${NOW}', '${NOW}', NULL),
  ('${ROOT}', 'D-BBBB', 'S-0001', 'decision', 'Which key?', 'resolved', '[]', 'the ID', 'tool', 'ws-a1', 's1', '${NOW}', '${NOW}', '${NOW}');
INSERT INTO events (seq, project, item_id, title, session_id, at, actor, action, detail, delivered)
VALUES
  (3, '${ROOT}', 'ws-a1', 'Open bead', 's1', '${NOW}', 'bd', 'tracked', NULL, 0),
  (5, '${ROOT}', 'D-AAAA', 'Which store?', 's1', '${NOW}', 'agent', 'opened', NULL, 0),
  (6, '${ROOT}', 'D-AAAA', 'Which store?', 's1', '${NOW}', 'person', 'answered', 'SQLite', 1),
  (8, '${ROOT}', 'S-0001', 'Oct 22', 's1', '${NOW}', 'person', 'renamed', NULL, 1),
  (9, '${ROOT}', 'ws-d4', 'Untracked bead', 's1', '${NOW}', 'person', 'untracked', NULL, 1),
  (12, '${ROOT}', 'D-BBBB', 'Which key?', 's1', '${NOW}', 'person', 'promoted', 'ws-a1', 0);
PRAGMA user_version = 3;
`
