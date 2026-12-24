PRAGMA foreign_keys=OFF;
BEGIN TRANSACTION;
CREATE TABLE uncaptured_edits (id INTEGER PRIMARY KEY CHECK(id = 1));
CREATE TABLE sync_visit_boundary (id INTEGER PRIMARY KEY CHECK(id = 1), ordinal INTEGER NOT NULL);
CREATE TABLE profile_deletion_revision (id INTEGER PRIMARY KEY CHECK(id = 1), revision INTEGER NOT NULL);
CREATE TABLE records (
    kind TEXT NOT NULL,
    id TEXT NOT NULL,
    body TEXT NOT NULL,
    PRIMARY KEY (kind, id)
) WITHOUT ROWID;
INSERT INTO records VALUES('history_profile','2e3e3486b9d93ae87cf5dca24e1420dd','"Default"');
INSERT INTO records VALUES('history_profile','arc-tab','"Default"');
INSERT INTO records VALUES('history_purge','631cd0c0ed491a8e45f2ecda99f205d4','["Default","2e3e3486b9d93ae87cf5dca24e1420dd",1798049231441]');
INSERT INTO records VALUES('history_purge','a30d385367fb18c7a762e69128a998ea','["Default","arc-tab",1798049231443]');
INSERT INTO records VALUES('item','2e3e3486b9d93ae87cf5dca24e1420dd','{"id":"2e3e3486b9d93ae87cf5dca24e1420dd","profile_id":[197,230,165,102,172,178,19,96,119,106,116,79,127,230,91,60],"membership":{"parent":"home:today","order":"V","hlc":{"millis":0,"counter":0,"node":""},"previous_parent":null},"title":"Kept 1","kind":{"Tab":{"url":"https://kept-1.example.com/","saved_title":null}},"lifecycle":"Archived","lifecycle_changed_at":1798049231441,"archive":{"profile":"Default","source":"tabs","group":null,"source_today":"home:today"}}');
INSERT INTO records VALUES('item','5954cd2ad517c9870f4be175dff930ea','{"id":"5954cd2ad517c9870f4be175dff930ea","profile_id":[197,230,165,102,172,178,19,96,119,106,116,79,127,230,91,60],"membership":{"parent":"home:today","order":"V","hlc":{"millis":0,"counter":0,"node":""},"previous_parent":null},"title":"Kept 2","kind":{"Tab":{"url":"https://kept-2.example.com/","saved_title":null}},"lifecycle":"Open","lifecycle_changed_at":1798049231442,"archive":null}');
INSERT INTO records VALUES('item','arc-one','{"id":"arc-one","profile_id":[57,161,249,114,201,132,216,218,24,193,93,116,127,224,79,14],"membership":{"parent":"arc-two","order":"V","hlc":{"millis":0,"counter":0,"node":""},"previous_parent":null},"title":"arc-one","kind":"Folder","lifecycle":"Open","lifecycle_changed_at":0,"archive":null}');
INSERT INTO records VALUES('item','arc-tab','{"id":"arc-tab","profile_id":[57,161,249,114,201,132,216,218,24,193,93,116,127,224,79,14],"membership":{"parent":"arc-two","order":"V","hlc":{"millis":0,"counter":0,"node":""},"previous_parent":null},"title":"arc-tab","kind":{"Tab":{"url":"https://arc-tab.example.com/","saved_title":"arc-tab"}},"lifecycle":"Archived","lifecycle_changed_at":1798049231443,"archive":{"profile":{"Named":"Profile 1"},"source":"tabs","group":null,"source_today":"day-x"}}');
INSERT INTO records VALUES('item','arc-two','{"id":"arc-two","profile_id":[57,161,249,114,201,132,216,218,24,193,93,116,127,224,79,14],"membership":{"parent":"arc-one","order":"V","hlc":{"millis":0,"counter":0,"node":""},"previous_parent":null},"title":"arc-two","kind":"Folder","lifecycle":"Archived","lifecycle_changed_at":1798049231443,"archive":{"profile":{"Named":"Profile 1"},"source":"tabs","group":null,"source_today":"day-x"}}');
INSERT INTO records VALUES('item','day-x','{"id":"day-x","profile_id":[57,161,249,114,201,132,216,218,24,193,93,116,127,224,79,14],"membership":{"parent":null,"order":"V","hlc":{"millis":0,"counter":0,"node":""},"previous_parent":null},"title":null,"kind":"Container","lifecycle":"Open","lifecycle_changed_at":0,"archive":null}');
INSERT INTO records VALUES('item','edcf5d925e364c15ee65e3bbe5184c38','{"id":"edcf5d925e364c15ee65e3bbe5184c38","profile_id":[197,230,165,102,172,178,19,96,119,106,116,79,127,230,91,60],"membership":{"parent":"notes","order":"V","hlc":{"millis":0,"counter":0,"node":""},"previous_parent":"home:today"},"title":"Kept 0","kind":{"Tab":{"url":"https://kept-0.example.com/","saved_title":null}},"lifecycle":"Open","lifecycle_changed_at":1798049231438,"archive":null}');
INSERT INTO records VALUES('item','home:favorites','{"id":"home:favorites","profile_id":[197,230,165,102,172,178,19,96,119,106,116,79,127,230,91,60],"membership":{"parent":null,"order":"V","hlc":{"millis":0,"counter":0,"node":""},"previous_parent":null},"title":null,"kind":"Container","lifecycle":"Open","lifecycle_changed_at":1798049231436,"archive":null}');
INSERT INTO records VALUES('item','home:pinned','{"id":"home:pinned","profile_id":[197,230,165,102,172,178,19,96,119,106,116,79,127,230,91,60],"membership":{"parent":null,"order":"V","hlc":{"millis":0,"counter":0,"node":""},"previous_parent":null},"title":null,"kind":"Container","lifecycle":"Open","lifecycle_changed_at":1798049231436,"archive":null}');
INSERT INTO records VALUES('item','home:today','{"id":"home:today","profile_id":[197,230,165,102,172,178,19,96,119,106,116,79,127,230,91,60],"membership":{"parent":null,"order":"V","hlc":{"millis":0,"counter":0,"node":""},"previous_parent":null},"title":null,"kind":"Container","lifecycle":"Open","lifecycle_changed_at":1798049231436,"archive":null}');
INSERT INTO records VALUES('item','notes','{"id":"notes","profile_id":[197,230,165,102,172,178,19,96,119,106,116,79,127,230,91,60],"membership":{"parent":"home:pinned","order":"V","hlc":{"millis":0,"counter":0,"node":""},"previous_parent":"home:pinned"},"title":"Notes","kind":"Folder","lifecycle":"Open","lifecycle_changed_at":1798049231437,"archive":null}');
INSERT INTO records VALUES('item','pin-x','{"id":"pin-x","profile_id":[57,161,249,114,201,132,216,218,24,193,93,116,127,224,79,14],"membership":{"parent":null,"order":"V","hlc":{"millis":0,"counter":0,"node":""},"previous_parent":null},"title":null,"kind":"Container","lifecycle":"Open","lifecycle_changed_at":0,"archive":null}');
INSERT INTO records VALUES('item','space-x:favorites','{"id":"space-x:favorites","profile_id":[57,161,249,114,201,132,216,218,24,193,93,116,127,224,79,14],"membership":{"parent":null,"order":"V","hlc":{"millis":0,"counter":0,"node":""},"previous_parent":null},"title":null,"kind":"Container","lifecycle":"Open","lifecycle_changed_at":0,"archive":null}');
INSERT INTO records VALUES('last_selected','2e3e3486b9d93ae87cf5dca24e1420dd','1798049231440');
INSERT INTO records VALUES('last_selected','5954cd2ad517c9870f4be175dff930ea','1798049231442');
INSERT INTO records VALUES('last_selected','arc-tab','1798049231439');
INSERT INTO records VALUES('last_selected','edcf5d925e364c15ee65e3bbe5184c38','1798049231442');
INSERT INTO records VALUES('profile_binding','Default','[197,230,165,102,172,178,19,96,119,106,116,79,127,230,91,60]');
INSERT INTO records VALUES('profile_binding','Profile 1','[57,161,249,114,201,132,216,218,24,193,93,116,127,224,79,14]');
INSERT INTO records VALUES('profile_name','Default','{"name":"Default","user_renamed":false}');
INSERT INTO records VALUES('profile_name','Profile 1','{"name":"Profile 1","user_renamed":false}');
INSERT INTO records VALUES('space','home','{"id":"home","order":"V","title":"Home","profile":"Default","icon":null,"look":null,"pinned":"home:pinned","today":"home:today","favorites":"home:favorites"}');
INSERT INTO records VALUES('space','space-x','{"id":"space-x","order":"V","title":"X","profile":{"Named":"Profile 1"},"icon":null,"look":null,"pinned":"pin-x","today":"day-x","favorites":"space-x:favorites"}');
INSERT INTO records VALUES('window','w','{"id":"w","shown_space":"home","selected":"5954cd2ad517c9870f4be175dff930ea","history":["5954cd2ad517c9870f4be175dff930ea","edcf5d925e364c15ee65e3bbe5184c38"],"space_history":["home"],"departure_selections":{},"changed_at":1798049231442,"frame":null,"sidebar_width":null,"sidebar_hidden":false}');
CREATE TABLE journal (
    seq INTEGER PRIMARY KEY AUTOINCREMENT,
    kind TEXT NOT NULL,
    id TEXT NOT NULL,
    body TEXT
);
INSERT INTO journal VALUES(1,'profile_name','Default','{"name":"Default","user_renamed":false}');
INSERT INTO journal VALUES(2,'space','home','{"id":"home","order":"V","title":"Home","profile":"Default","icon":null,"look":null,"pinned":"home:pinned","today":"home:today","favorites":"home:favorites"}');
INSERT INTO journal VALUES(3,'item','home:pinned','{"id":"home:pinned","profile_id":[197,230,165,102,172,178,19,96,119,106,116,79,127,230,91,60],"membership":{"parent":null,"order":"V","hlc":{"millis":0,"counter":0,"node":""},"previous_parent":null},"title":null,"kind":"Container","lifecycle":"Open","lifecycle_changed_at":1798049231436,"archive":null}');
INSERT INTO journal VALUES(4,'item','home:today','{"id":"home:today","profile_id":[197,230,165,102,172,178,19,96,119,106,116,79,127,230,91,60],"membership":{"parent":null,"order":"V","hlc":{"millis":0,"counter":0,"node":""},"previous_parent":null},"title":null,"kind":"Container","lifecycle":"Open","lifecycle_changed_at":1798049231436,"archive":null}');
INSERT INTO journal VALUES(5,'item','home:favorites','{"id":"home:favorites","profile_id":[197,230,165,102,172,178,19,96,119,106,116,79,127,230,91,60],"membership":{"parent":null,"order":"V","hlc":{"millis":0,"counter":0,"node":""},"previous_parent":null},"title":null,"kind":"Container","lifecycle":"Open","lifecycle_changed_at":1798049231436,"archive":null}');
INSERT INTO journal VALUES(6,'profile_name','Profile 1','{"name":"Profile 1","user_renamed":false}');
INSERT INTO journal VALUES(7,'item','notes','{"id":"notes","profile_id":[197,230,165,102,172,178,19,96,119,106,116,79,127,230,91,60],"membership":{"parent":"home:pinned","order":"V","hlc":{"millis":0,"counter":0,"node":""},"previous_parent":"home:pinned"},"title":"Notes","kind":"Folder","lifecycle":"Open","lifecycle_changed_at":1798049231437,"archive":null}');
INSERT INTO journal VALUES(8,'item','edcf5d925e364c15ee65e3bbe5184c38','{"id":"edcf5d925e364c15ee65e3bbe5184c38","profile_id":[197,230,165,102,172,178,19,96,119,106,116,79,127,230,91,60],"membership":{"parent":"home:today","order":"V","hlc":{"millis":0,"counter":0,"node":""},"previous_parent":null},"title":null,"kind":{"Tab":{"url":"https://kept-0.example.com/","saved_title":null}},"lifecycle":"Open","lifecycle_changed_at":1798049231438,"archive":null}');
INSERT INTO journal VALUES(9,'item','edcf5d925e364c15ee65e3bbe5184c38','{"id":"edcf5d925e364c15ee65e3bbe5184c38","profile_id":[197,230,165,102,172,178,19,96,119,106,116,79,127,230,91,60],"membership":{"parent":"home:today","order":"V","hlc":{"millis":0,"counter":0,"node":""},"previous_parent":null},"title":"Kept 0","kind":{"Tab":{"url":"https://kept-0.example.com/","saved_title":null}},"lifecycle":"Open","lifecycle_changed_at":1798049231438,"archive":null}');
INSERT INTO journal VALUES(10,'item','edcf5d925e364c15ee65e3bbe5184c38','{"id":"edcf5d925e364c15ee65e3bbe5184c38","profile_id":[197,230,165,102,172,178,19,96,119,106,116,79,127,230,91,60],"membership":{"parent":"notes","order":"V","hlc":{"millis":0,"counter":0,"node":""},"previous_parent":"home:today"},"title":"Kept 0","kind":{"Tab":{"url":"https://kept-0.example.com/","saved_title":null}},"lifecycle":"Open","lifecycle_changed_at":1798049231438,"archive":null}');
INSERT INTO journal VALUES(11,'item','2e3e3486b9d93ae87cf5dca24e1420dd','{"id":"2e3e3486b9d93ae87cf5dca24e1420dd","profile_id":[197,230,165,102,172,178,19,96,119,106,116,79,127,230,91,60],"membership":{"parent":"home:today","order":"V","hlc":{"millis":0,"counter":0,"node":""},"previous_parent":null},"title":null,"kind":{"Tab":{"url":"https://kept-1.example.com/","saved_title":null}},"lifecycle":"Open","lifecycle_changed_at":1798049231440,"archive":null}');
INSERT INTO journal VALUES(12,'item','2e3e3486b9d93ae87cf5dca24e1420dd','{"id":"2e3e3486b9d93ae87cf5dca24e1420dd","profile_id":[197,230,165,102,172,178,19,96,119,106,116,79,127,230,91,60],"membership":{"parent":"home:today","order":"V","hlc":{"millis":0,"counter":0,"node":""},"previous_parent":null},"title":"Kept 1","kind":{"Tab":{"url":"https://kept-1.example.com/","saved_title":null}},"lifecycle":"Open","lifecycle_changed_at":1798049231440,"archive":null}');
INSERT INTO journal VALUES(13,'item','2e3e3486b9d93ae87cf5dca24e1420dd','{"id":"2e3e3486b9d93ae87cf5dca24e1420dd","profile_id":[197,230,165,102,172,178,19,96,119,106,116,79,127,230,91,60],"membership":{"parent":"home:today","order":"V","hlc":{"millis":0,"counter":0,"node":""},"previous_parent":null},"title":"Kept 1","kind":{"Tab":{"url":"https://kept-1.example.com/","saved_title":null}},"lifecycle":"Archived","lifecycle_changed_at":1798049231441,"archive":{"profile":"Default","source":"tabs","group":null,"source_today":"home:today"}}');
INSERT INTO journal VALUES(14,'item','5954cd2ad517c9870f4be175dff930ea','{"id":"5954cd2ad517c9870f4be175dff930ea","profile_id":[197,230,165,102,172,178,19,96,119,106,116,79,127,230,91,60],"membership":{"parent":"home:today","order":"V","hlc":{"millis":0,"counter":0,"node":""},"previous_parent":null},"title":null,"kind":{"Tab":{"url":"https://kept-2.example.com/","saved_title":null}},"lifecycle":"Open","lifecycle_changed_at":1798049231442,"archive":null}');
INSERT INTO journal VALUES(15,'item','5954cd2ad517c9870f4be175dff930ea','{"id":"5954cd2ad517c9870f4be175dff930ea","profile_id":[197,230,165,102,172,178,19,96,119,106,116,79,127,230,91,60],"membership":{"parent":"home:today","order":"V","hlc":{"millis":0,"counter":0,"node":""},"previous_parent":null},"title":"Kept 2","kind":{"Tab":{"url":"https://kept-2.example.com/","saved_title":null}},"lifecycle":"Open","lifecycle_changed_at":1798049231442,"archive":null}');
INSERT INTO journal VALUES(16,'space','space-x','{"id":"space-x","order":"V","title":"X","profile":"Default","icon":null,"look":null,"pinned":"pin-x","today":"day-x","favorites":"space-x:favorites"}');
INSERT INTO journal VALUES(17,'item','pin-x','{"id":"pin-x","profile_id":[197,230,165,102,172,178,19,96,119,106,116,79,127,230,91,60],"membership":{"parent":null,"order":"V","hlc":{"millis":0,"counter":0,"node":""},"previous_parent":null},"title":null,"kind":"Container","lifecycle":"Open","lifecycle_changed_at":0,"archive":null}');
INSERT INTO journal VALUES(18,'item','arc-tab','{"id":"arc-tab","profile_id":[197,230,165,102,172,178,19,96,119,106,116,79,127,230,91,60],"membership":{"parent":"arc-two","order":"V","hlc":{"millis":0,"counter":0,"node":""},"previous_parent":null},"title":"arc-tab","kind":{"Tab":{"url":"https://arc-tab.example.com/","saved_title":"arc-tab"}},"lifecycle":"Unloaded","lifecycle_changed_at":0,"archive":null}');
INSERT INTO journal VALUES(19,'item','day-x','{"id":"day-x","profile_id":[197,230,165,102,172,178,19,96,119,106,116,79,127,230,91,60],"membership":{"parent":null,"order":"V","hlc":{"millis":0,"counter":0,"node":""},"previous_parent":null},"title":null,"kind":"Container","lifecycle":"Open","lifecycle_changed_at":0,"archive":null}');
INSERT INTO journal VALUES(20,'item','space-x:favorites','{"id":"space-x:favorites","profile_id":[197,230,165,102,172,178,19,96,119,106,116,79,127,230,91,60],"membership":{"parent":null,"order":"V","hlc":{"millis":0,"counter":0,"node":""},"previous_parent":null},"title":null,"kind":"Container","lifecycle":"Open","lifecycle_changed_at":0,"archive":null}');
INSERT INTO journal VALUES(21,'item','arc-two','{"id":"arc-two","profile_id":[197,230,165,102,172,178,19,96,119,106,116,79,127,230,91,60],"membership":{"parent":"arc-one","order":"V","hlc":{"millis":0,"counter":0,"node":""},"previous_parent":null},"title":"arc-two","kind":"Folder","lifecycle":"Open","lifecycle_changed_at":0,"archive":null}');
INSERT INTO journal VALUES(22,'item','arc-one','{"id":"arc-one","profile_id":[197,230,165,102,172,178,19,96,119,106,116,79,127,230,91,60],"membership":{"parent":"pin-x","order":"V","hlc":{"millis":0,"counter":0,"node":""},"previous_parent":null},"title":"arc-one","kind":"Folder","lifecycle":"Open","lifecycle_changed_at":0,"archive":null}');
INSERT INTO journal VALUES(23,'item','arc-one','{"id":"arc-one","profile_id":[197,230,165,102,172,178,19,96,119,106,116,79,127,230,91,60],"membership":{"parent":"pin-x","order":"V","hlc":{"millis":0,"counter":0,"node":""},"previous_parent":null},"title":"arc-one","kind":"Folder","lifecycle":"Archived","lifecycle_changed_at":1798049231443,"archive":{"profile":"Default","source":"tabs","group":null,"source_today":"day-x"}}');
INSERT INTO journal VALUES(24,'item','arc-tab','{"id":"arc-tab","profile_id":[197,230,165,102,172,178,19,96,119,106,116,79,127,230,91,60],"membership":{"parent":"arc-two","order":"V","hlc":{"millis":0,"counter":0,"node":""},"previous_parent":null},"title":"arc-tab","kind":{"Tab":{"url":"https://arc-tab.example.com/","saved_title":"arc-tab"}},"lifecycle":"Archived","lifecycle_changed_at":1798049231443,"archive":{"profile":"Default","source":"tabs","group":null,"source_today":"day-x"}}');
INSERT INTO journal VALUES(25,'item','arc-two','{"id":"arc-two","profile_id":[197,230,165,102,172,178,19,96,119,106,116,79,127,230,91,60],"membership":{"parent":"arc-one","order":"V","hlc":{"millis":0,"counter":0,"node":""},"previous_parent":null},"title":"arc-two","kind":"Folder","lifecycle":"Archived","lifecycle_changed_at":1798049231443,"archive":{"profile":"Default","source":"tabs","group":null,"source_today":"day-x"}}');
INSERT INTO journal VALUES(26,'space','space-x',NULL);
INSERT INTO journal VALUES(27,'space','space-x','{"id":"space-x","order":"V","title":"X","profile":"Default","icon":null,"look":null,"pinned":"pin-x","today":"day-x","favorites":"space-x:favorites"}');
INSERT INTO journal VALUES(28,'item','space-x:favorites','{"id":"space-x:favorites","profile_id":[197,230,165,102,172,178,19,96,119,106,116,79,127,230,91,60],"membership":{"parent":null,"order":"V","hlc":{"millis":0,"counter":0,"node":""},"previous_parent":null},"title":null,"kind":"Container","lifecycle":"Open","lifecycle_changed_at":0,"archive":null}');
INSERT INTO journal VALUES(29,'item','day-x','{"id":"day-x","profile_id":[197,230,165,102,172,178,19,96,119,106,116,79,127,230,91,60],"membership":{"parent":null,"order":"V","hlc":{"millis":0,"counter":0,"node":""},"previous_parent":null},"title":null,"kind":"Container","lifecycle":"Open","lifecycle_changed_at":0,"archive":null}');
INSERT INTO journal VALUES(30,'item','pin-x','{"id":"pin-x","profile_id":[197,230,165,102,172,178,19,96,119,106,116,79,127,230,91,60],"membership":{"parent":null,"order":"V","hlc":{"millis":0,"counter":0,"node":""},"previous_parent":null},"title":null,"kind":"Container","lifecycle":"Open","lifecycle_changed_at":0,"archive":null}');
INSERT INTO journal VALUES(31,'item','arc-one','{"id":"arc-one","profile_id":[197,230,165,102,172,178,19,96,119,106,116,79,127,230,91,60],"membership":{"parent":"pin-x","order":"V","hlc":{"millis":0,"counter":0,"node":""},"previous_parent":null},"title":"arc-one","kind":"Folder","lifecycle":"Open","lifecycle_changed_at":0,"archive":null}');
INSERT INTO journal VALUES(32,'space','space-x','{"id":"space-x","order":"V","title":"X","profile":{"Named":"Profile 1"},"icon":null,"look":null,"pinned":"pin-x","today":"day-x","favorites":"space-x:favorites"}');
INSERT INTO journal VALUES(33,'item','day-x','{"id":"day-x","profile_id":[57,161,249,114,201,132,216,218,24,193,93,116,127,224,79,14],"membership":{"parent":null,"order":"V","hlc":{"millis":0,"counter":0,"node":""},"previous_parent":null},"title":null,"kind":"Container","lifecycle":"Open","lifecycle_changed_at":0,"archive":null}');
INSERT INTO journal VALUES(34,'item','space-x:favorites','{"id":"space-x:favorites","profile_id":[57,161,249,114,201,132,216,218,24,193,93,116,127,224,79,14],"membership":{"parent":null,"order":"V","hlc":{"millis":0,"counter":0,"node":""},"previous_parent":null},"title":null,"kind":"Container","lifecycle":"Open","lifecycle_changed_at":0,"archive":null}');
INSERT INTO journal VALUES(35,'item','arc-two','{"id":"arc-two","profile_id":[57,161,249,114,201,132,216,218,24,193,93,116,127,224,79,14],"membership":{"parent":"arc-one","order":"V","hlc":{"millis":0,"counter":0,"node":""},"previous_parent":null},"title":"arc-two","kind":"Folder","lifecycle":"Archived","lifecycle_changed_at":1798049231443,"archive":{"profile":{"Named":"Profile 1"},"source":"tabs","group":null,"source_today":"day-x"}}');
INSERT INTO journal VALUES(36,'item','pin-x','{"id":"pin-x","profile_id":[57,161,249,114,201,132,216,218,24,193,93,116,127,224,79,14],"membership":{"parent":null,"order":"V","hlc":{"millis":0,"counter":0,"node":""},"previous_parent":null},"title":null,"kind":"Container","lifecycle":"Open","lifecycle_changed_at":0,"archive":null}');
INSERT INTO journal VALUES(37,'item','arc-tab','{"id":"arc-tab","profile_id":[57,161,249,114,201,132,216,218,24,193,93,116,127,224,79,14],"membership":{"parent":"arc-two","order":"V","hlc":{"millis":0,"counter":0,"node":""},"previous_parent":null},"title":"arc-tab","kind":{"Tab":{"url":"https://arc-tab.example.com/","saved_title":"arc-tab"}},"lifecycle":"Archived","lifecycle_changed_at":1798049231443,"archive":{"profile":{"Named":"Profile 1"},"source":"tabs","group":null,"source_today":"day-x"}}');
INSERT INTO journal VALUES(38,'item','arc-one','{"id":"arc-one","profile_id":[57,161,249,114,201,132,216,218,24,193,93,116,127,224,79,14],"membership":{"parent":"arc-two","order":"V","hlc":{"millis":0,"counter":0,"node":""},"previous_parent":null},"title":"arc-one","kind":"Folder","lifecycle":"Open","lifecycle_changed_at":0,"archive":null}');
CREATE TABLE sync_configuration (
    only_row INTEGER PRIMARY KEY CHECK (only_row = 1),
    scope TEXT NOT NULL,
    clock TEXT NOT NULL,
    paused TEXT
);
CREATE TABLE sync_outbox (
    ordinal INTEGER PRIMARY KEY AUTOINCREMENT,
    intent BLOB NOT NULL,
    status TEXT NOT NULL DEFAULT 'queued',
    name BLOB,
    blob BLOB,
    CHECK ((name IS NULL) = (blob IS NULL))
);
CREATE TABLE sync_log (
    coordinate BLOB PRIMARY KEY,
    digest BLOB NOT NULL,
    payload BLOB NOT NULL,
    raw BLOB NOT NULL
) WITHOUT ROWID;
CREATE TABLE sync_anchor (
    only_row INTEGER PRIMARY KEY CHECK (only_row = 1),
    pins BLOB NOT NULL
);
CREATE TABLE sync_download (
    scope BLOB NOT NULL,
    path TEXT PRIMARY KEY,
    body BLOB NOT NULL
) WITHOUT ROWID;
CREATE TABLE sync_retired_checkpoint (
    only_row INTEGER PRIMARY KEY CHECK (only_row = 1),
    hash BLOB NOT NULL
);
CREATE TABLE sync_checkpoint_release (
    only_row INTEGER PRIMARY KEY CHECK (only_row = 1),
    lease BLOB NOT NULL
);
CREATE TABLE sync_checkpoint_retry (
    only_row INTEGER PRIMARY KEY CHECK (only_row = 1),
    checkpoint BLOB NOT NULL,
    retry_at INTEGER NOT NULL
);
CREATE TABLE sync_checkpoint_upload (
    only_row INTEGER PRIMARY KEY CHECK (only_row = 1),
    target BLOB NOT NULL,
    manifest BLOB NOT NULL,
    chunks BLOB NOT NULL
);
CREATE TABLE sync_checkpoint_progress (
    only_row INTEGER PRIMARY KEY CHECK (only_row = 1),
    stage BLOB NOT NULL,
    uploaded INTEGER NOT NULL DEFAULT 0
);
CREATE TABLE sync_checkpoint (
    only_row INTEGER PRIMARY KEY CHECK (only_row = 1),
    checkpoint BLOB NOT NULL
);
CREATE TABLE sync_fence (
    only_row INTEGER PRIMARY KEY CHECK (only_row = 1),
    reason TEXT NOT NULL
);
CREATE TABLE sync_removed (
    only_row INTEGER PRIMARY KEY CHECK (only_row = 1)
);
CREATE TABLE sync_time (
    only_row INTEGER PRIMARY KEY CHECK (only_row = 1),
    sample BLOB NOT NULL
);
CREATE TABLE sync_clear (
    ordinal INTEGER PRIMARY KEY,
    item TEXT NOT NULL UNIQUE
);
CREATE TABLE sync_clear_cursor (
    only_row INTEGER PRIMARY KEY CHECK (only_row = 1),
    verified INTEGER NOT NULL,
    staged INTEGER NOT NULL
);
CREATE TABLE sync_selected (
    former TEXT PRIMARY KEY,
    page BLOB NOT NULL
) WITHOUT ROWID;
CREATE TABLE sync_previous_local (
    revision BLOB PRIMARY KEY,
    records BLOB NOT NULL,
    intents BLOB NOT NULL
) WITHOUT ROWID;
CREATE TABLE sync_pair_anchor (
    rendezvous BLOB PRIMARY KEY,
    device BLOB NOT NULL,
    target BLOB NOT NULL
) WITHOUT ROWID;
CREATE TABLE sync_initial_publish (
    only_row INTEGER PRIMARY KEY CHECK (only_row = 1),
    body BLOB NOT NULL
);
CREATE TABLE sync_initial_edit (
    ordinal INTEGER PRIMARY KEY,
    body BLOB NOT NULL
);
CREATE TABLE sync_local_key (
    kind TEXT NOT NULL,
    id TEXT NOT NULL,
    PRIMARY KEY (kind, id)
) WITHOUT ROWID;
PRAGMA writable_schema=ON;
CREATE TABLE IF NOT EXISTS sqlite_sequence(name,seq);
DELETE FROM sqlite_sequence;
INSERT INTO sqlite_sequence VALUES('journal',38);
CREATE TRIGGER sync_clear_removal AFTER DELETE ON sync_fence
BEGIN DELETE FROM sync_removed; END;
CREATE UNIQUE INDEX profile_binding_id ON records(body) WHERE kind = 'profile_binding';
PRAGMA writable_schema=OFF;
COMMIT;
PRAGMA user_version = 9;
