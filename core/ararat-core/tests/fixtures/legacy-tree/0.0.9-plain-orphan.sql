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
INSERT INTO records VALUES('history_profile','844e07af550b27e36763ab53e643be63','"Default"');
INSERT INTO records VALUES('history_profile','arc-tab','"Default"');
INSERT INTO records VALUES('history_purge','db28cf1d0a5e9caad65d905254570e1d','["Default","844e07af550b27e36763ab53e643be63",1798049229166]');
INSERT INTO records VALUES('history_purge','f411fd6a7126f9ff406fae787dc4ecd7','["Default","arc-tab",1798049229168]');
INSERT INTO records VALUES('item','6d7b1b1ac33020e9c3156c4047dd7b20','{"id":"6d7b1b1ac33020e9c3156c4047dd7b20","profile_id":[226,139,218,106,214,79,179,78,17,7,145,109,82,104,202,192],"membership":{"parent":"home:today","order":"V","hlc":{"millis":0,"counter":0,"node":""},"previous_parent":null},"title":"Kept 2","kind":{"Tab":{"url":"https://kept-2.example.com/","saved_title":null}},"lifecycle":"Open","lifecycle_changed_at":1798049229167,"archive":null}');
INSERT INTO records VALUES('item','844e07af550b27e36763ab53e643be63','{"id":"844e07af550b27e36763ab53e643be63","profile_id":[226,139,218,106,214,79,179,78,17,7,145,109,82,104,202,192],"membership":{"parent":"home:today","order":"V","hlc":{"millis":0,"counter":0,"node":""},"previous_parent":null},"title":"Kept 1","kind":{"Tab":{"url":"https://kept-1.example.com/","saved_title":null}},"lifecycle":"Archived","lifecycle_changed_at":1798049229166,"archive":{"profile":"Default","source":"tabs","group":null,"source_today":"home:today"}}');
INSERT INTO records VALUES('item','arc-new','{"id":"arc-new","profile_id":[135,71,85,29,121,88,10,146,246,95,88,55,130,241,250,219],"membership":{"parent":null,"order":"l","hlc":{"millis":0,"counter":0,"node":""},"previous_parent":"arc-inner"},"title":"arc-new","kind":{"Tab":{"url":"https://arc-new.example.com/","saved_title":"arc-new"}},"lifecycle":"Unloaded","lifecycle_changed_at":0,"archive":null}');
INSERT INTO records VALUES('item','arc-tab','{"id":"arc-tab","profile_id":[135,71,85,29,121,88,10,146,246,95,88,55,130,241,250,219],"membership":{"parent":null,"order":"V","hlc":{"millis":0,"counter":0,"node":""},"previous_parent":"arc-inner"},"title":"arc-tab","kind":{"Tab":{"url":"https://arc-tab.example.com/","saved_title":"arc-tab"}},"lifecycle":"Archived","lifecycle_changed_at":1798049229168,"archive":{"profile":{"Named":"Profile 1"},"source":"tabs","group":null,"source_today":"day-x"}}');
INSERT INTO records VALUES('item','cac216f399de9fabf97f87ede0aeec0a','{"id":"cac216f399de9fabf97f87ede0aeec0a","profile_id":[226,139,218,106,214,79,179,78,17,7,145,109,82,104,202,192],"membership":{"parent":"notes","order":"V","hlc":{"millis":0,"counter":0,"node":""},"previous_parent":"home:today"},"title":"Kept 0","kind":{"Tab":{"url":"https://kept-0.example.com/","saved_title":null}},"lifecycle":"Open","lifecycle_changed_at":1798049229163,"archive":null}');
INSERT INTO records VALUES('item','day-x','{"id":"day-x","profile_id":[135,71,85,29,121,88,10,146,246,95,88,55,130,241,250,219],"membership":{"parent":null,"order":"V","hlc":{"millis":0,"counter":0,"node":""},"previous_parent":null},"title":null,"kind":"Container","lifecycle":"Open","lifecycle_changed_at":0,"archive":null}');
INSERT INTO records VALUES('item','home:favorites','{"id":"home:favorites","profile_id":[226,139,218,106,214,79,179,78,17,7,145,109,82,104,202,192],"membership":{"parent":null,"order":"V","hlc":{"millis":0,"counter":0,"node":""},"previous_parent":null},"title":null,"kind":"Container","lifecycle":"Open","lifecycle_changed_at":1798049229161,"archive":null}');
INSERT INTO records VALUES('item','home:pinned','{"id":"home:pinned","profile_id":[226,139,218,106,214,79,179,78,17,7,145,109,82,104,202,192],"membership":{"parent":null,"order":"V","hlc":{"millis":0,"counter":0,"node":""},"previous_parent":null},"title":null,"kind":"Container","lifecycle":"Open","lifecycle_changed_at":1798049229161,"archive":null}');
INSERT INTO records VALUES('item','home:today','{"id":"home:today","profile_id":[226,139,218,106,214,79,179,78,17,7,145,109,82,104,202,192],"membership":{"parent":null,"order":"V","hlc":{"millis":0,"counter":0,"node":""},"previous_parent":null},"title":null,"kind":"Container","lifecycle":"Open","lifecycle_changed_at":1798049229161,"archive":null}');
INSERT INTO records VALUES('item','notes','{"id":"notes","profile_id":[226,139,218,106,214,79,179,78,17,7,145,109,82,104,202,192],"membership":{"parent":"home:pinned","order":"V","hlc":{"millis":0,"counter":0,"node":""},"previous_parent":"home:pinned"},"title":"Notes","kind":"Folder","lifecycle":"Open","lifecycle_changed_at":1798049229162,"archive":null}');
INSERT INTO records VALUES('item','pin-x','{"id":"pin-x","profile_id":[135,71,85,29,121,88,10,146,246,95,88,55,130,241,250,219],"membership":{"parent":null,"order":"V","hlc":{"millis":0,"counter":0,"node":""},"previous_parent":null},"title":null,"kind":"Container","lifecycle":"Open","lifecycle_changed_at":0,"archive":null}');
INSERT INTO records VALUES('item','space-x:favorites','{"id":"space-x:favorites","profile_id":[135,71,85,29,121,88,10,146,246,95,88,55,130,241,250,219],"membership":{"parent":null,"order":"V","hlc":{"millis":0,"counter":0,"node":""},"previous_parent":null},"title":null,"kind":"Container","lifecycle":"Open","lifecycle_changed_at":0,"archive":null}');
INSERT INTO records VALUES('last_selected','6d7b1b1ac33020e9c3156c4047dd7b20','1798049229167');
INSERT INTO records VALUES('last_selected','844e07af550b27e36763ab53e643be63','1798049229165');
INSERT INTO records VALUES('last_selected','arc-new','1798049229164');
INSERT INTO records VALUES('last_selected','arc-tab','1798049229164');
INSERT INTO records VALUES('last_selected','cac216f399de9fabf97f87ede0aeec0a','1798049229167');
INSERT INTO records VALUES('profile_binding','Default','[226,139,218,106,214,79,179,78,17,7,145,109,82,104,202,192]');
INSERT INTO records VALUES('profile_binding','Profile 1','[135,71,85,29,121,88,10,146,246,95,88,55,130,241,250,219]');
INSERT INTO records VALUES('profile_name','Default','{"name":"Default","user_renamed":false}');
INSERT INTO records VALUES('profile_name','Profile 1','{"name":"Profile 1","user_renamed":false}');
INSERT INTO records VALUES('space','home','{"id":"home","order":"V","title":"Home","profile":"Default","icon":null,"look":null,"pinned":"home:pinned","today":"home:today","favorites":"home:favorites"}');
INSERT INTO records VALUES('space','space-x','{"id":"space-x","order":"V","title":"X","profile":{"Named":"Profile 1"},"icon":null,"look":null,"pinned":"pin-x","today":"day-x","favorites":"space-x:favorites"}');
INSERT INTO records VALUES('window','w','{"id":"w","shown_space":"home","selected":"6d7b1b1ac33020e9c3156c4047dd7b20","history":["6d7b1b1ac33020e9c3156c4047dd7b20","cac216f399de9fabf97f87ede0aeec0a"],"space_history":["home"],"departure_selections":{},"changed_at":1798049229167,"frame":null,"sidebar_width":null,"sidebar_hidden":false}');
CREATE TABLE journal (
    seq INTEGER PRIMARY KEY AUTOINCREMENT,
    kind TEXT NOT NULL,
    id TEXT NOT NULL,
    body TEXT
);
INSERT INTO journal VALUES(1,'profile_name','Default','{"name":"Default","user_renamed":false}');
INSERT INTO journal VALUES(2,'space','home','{"id":"home","order":"V","title":"Home","profile":"Default","icon":null,"look":null,"pinned":"home:pinned","today":"home:today","favorites":"home:favorites"}');
INSERT INTO journal VALUES(3,'item','home:pinned','{"id":"home:pinned","profile_id":[226,139,218,106,214,79,179,78,17,7,145,109,82,104,202,192],"membership":{"parent":null,"order":"V","hlc":{"millis":0,"counter":0,"node":""},"previous_parent":null},"title":null,"kind":"Container","lifecycle":"Open","lifecycle_changed_at":1798049229161,"archive":null}');
INSERT INTO journal VALUES(4,'item','home:today','{"id":"home:today","profile_id":[226,139,218,106,214,79,179,78,17,7,145,109,82,104,202,192],"membership":{"parent":null,"order":"V","hlc":{"millis":0,"counter":0,"node":""},"previous_parent":null},"title":null,"kind":"Container","lifecycle":"Open","lifecycle_changed_at":1798049229161,"archive":null}');
INSERT INTO journal VALUES(5,'item','home:favorites','{"id":"home:favorites","profile_id":[226,139,218,106,214,79,179,78,17,7,145,109,82,104,202,192],"membership":{"parent":null,"order":"V","hlc":{"millis":0,"counter":0,"node":""},"previous_parent":null},"title":null,"kind":"Container","lifecycle":"Open","lifecycle_changed_at":1798049229161,"archive":null}');
INSERT INTO journal VALUES(6,'profile_name','Profile 1','{"name":"Profile 1","user_renamed":false}');
INSERT INTO journal VALUES(7,'item','notes','{"id":"notes","profile_id":[226,139,218,106,214,79,179,78,17,7,145,109,82,104,202,192],"membership":{"parent":"home:pinned","order":"V","hlc":{"millis":0,"counter":0,"node":""},"previous_parent":"home:pinned"},"title":"Notes","kind":"Folder","lifecycle":"Open","lifecycle_changed_at":1798049229162,"archive":null}');
INSERT INTO journal VALUES(8,'item','cac216f399de9fabf97f87ede0aeec0a','{"id":"cac216f399de9fabf97f87ede0aeec0a","profile_id":[226,139,218,106,214,79,179,78,17,7,145,109,82,104,202,192],"membership":{"parent":"home:today","order":"V","hlc":{"millis":0,"counter":0,"node":""},"previous_parent":null},"title":null,"kind":{"Tab":{"url":"https://kept-0.example.com/","saved_title":null}},"lifecycle":"Open","lifecycle_changed_at":1798049229163,"archive":null}');
INSERT INTO journal VALUES(9,'item','cac216f399de9fabf97f87ede0aeec0a','{"id":"cac216f399de9fabf97f87ede0aeec0a","profile_id":[226,139,218,106,214,79,179,78,17,7,145,109,82,104,202,192],"membership":{"parent":"home:today","order":"V","hlc":{"millis":0,"counter":0,"node":""},"previous_parent":null},"title":"Kept 0","kind":{"Tab":{"url":"https://kept-0.example.com/","saved_title":null}},"lifecycle":"Open","lifecycle_changed_at":1798049229163,"archive":null}');
INSERT INTO journal VALUES(10,'item','cac216f399de9fabf97f87ede0aeec0a','{"id":"cac216f399de9fabf97f87ede0aeec0a","profile_id":[226,139,218,106,214,79,179,78,17,7,145,109,82,104,202,192],"membership":{"parent":"notes","order":"V","hlc":{"millis":0,"counter":0,"node":""},"previous_parent":"home:today"},"title":"Kept 0","kind":{"Tab":{"url":"https://kept-0.example.com/","saved_title":null}},"lifecycle":"Open","lifecycle_changed_at":1798049229163,"archive":null}');
INSERT INTO journal VALUES(11,'item','844e07af550b27e36763ab53e643be63','{"id":"844e07af550b27e36763ab53e643be63","profile_id":[226,139,218,106,214,79,179,78,17,7,145,109,82,104,202,192],"membership":{"parent":"home:today","order":"V","hlc":{"millis":0,"counter":0,"node":""},"previous_parent":null},"title":null,"kind":{"Tab":{"url":"https://kept-1.example.com/","saved_title":null}},"lifecycle":"Open","lifecycle_changed_at":1798049229165,"archive":null}');
INSERT INTO journal VALUES(12,'item','844e07af550b27e36763ab53e643be63','{"id":"844e07af550b27e36763ab53e643be63","profile_id":[226,139,218,106,214,79,179,78,17,7,145,109,82,104,202,192],"membership":{"parent":"home:today","order":"V","hlc":{"millis":0,"counter":0,"node":""},"previous_parent":null},"title":"Kept 1","kind":{"Tab":{"url":"https://kept-1.example.com/","saved_title":null}},"lifecycle":"Open","lifecycle_changed_at":1798049229165,"archive":null}');
INSERT INTO journal VALUES(13,'item','844e07af550b27e36763ab53e643be63','{"id":"844e07af550b27e36763ab53e643be63","profile_id":[226,139,218,106,214,79,179,78,17,7,145,109,82,104,202,192],"membership":{"parent":"home:today","order":"V","hlc":{"millis":0,"counter":0,"node":""},"previous_parent":null},"title":"Kept 1","kind":{"Tab":{"url":"https://kept-1.example.com/","saved_title":null}},"lifecycle":"Archived","lifecycle_changed_at":1798049229166,"archive":{"profile":"Default","source":"tabs","group":null,"source_today":"home:today"}}');
INSERT INTO journal VALUES(14,'item','6d7b1b1ac33020e9c3156c4047dd7b20','{"id":"6d7b1b1ac33020e9c3156c4047dd7b20","profile_id":[226,139,218,106,214,79,179,78,17,7,145,109,82,104,202,192],"membership":{"parent":"home:today","order":"V","hlc":{"millis":0,"counter":0,"node":""},"previous_parent":null},"title":null,"kind":{"Tab":{"url":"https://kept-2.example.com/","saved_title":null}},"lifecycle":"Open","lifecycle_changed_at":1798049229167,"archive":null}');
INSERT INTO journal VALUES(15,'item','6d7b1b1ac33020e9c3156c4047dd7b20','{"id":"6d7b1b1ac33020e9c3156c4047dd7b20","profile_id":[226,139,218,106,214,79,179,78,17,7,145,109,82,104,202,192],"membership":{"parent":"home:today","order":"V","hlc":{"millis":0,"counter":0,"node":""},"previous_parent":null},"title":"Kept 2","kind":{"Tab":{"url":"https://kept-2.example.com/","saved_title":null}},"lifecycle":"Open","lifecycle_changed_at":1798049229167,"archive":null}');
INSERT INTO journal VALUES(16,'space','space-x','{"id":"space-x","order":"V","title":"X","profile":"Default","icon":null,"look":null,"pinned":"pin-x","today":"day-x","favorites":"space-x:favorites"}');
INSERT INTO journal VALUES(17,'item','day-x','{"id":"day-x","profile_id":[226,139,218,106,214,79,179,78,17,7,145,109,82,104,202,192],"membership":{"parent":null,"order":"V","hlc":{"millis":0,"counter":0,"node":""},"previous_parent":null},"title":null,"kind":"Container","lifecycle":"Open","lifecycle_changed_at":0,"archive":null}');
INSERT INTO journal VALUES(18,'item','space-x:favorites','{"id":"space-x:favorites","profile_id":[226,139,218,106,214,79,179,78,17,7,145,109,82,104,202,192],"membership":{"parent":null,"order":"V","hlc":{"millis":0,"counter":0,"node":""},"previous_parent":null},"title":null,"kind":"Container","lifecycle":"Open","lifecycle_changed_at":0,"archive":null}');
INSERT INTO journal VALUES(19,'item','arc-tab','{"id":"arc-tab","profile_id":[226,139,218,106,214,79,179,78,17,7,145,109,82,104,202,192],"membership":{"parent":"arc-inner","order":"V","hlc":{"millis":0,"counter":0,"node":""},"previous_parent":null},"title":"arc-tab","kind":{"Tab":{"url":"https://arc-tab.example.com/","saved_title":"arc-tab"}},"lifecycle":"Unloaded","lifecycle_changed_at":0,"archive":null}');
INSERT INTO journal VALUES(20,'item','pin-x','{"id":"pin-x","profile_id":[226,139,218,106,214,79,179,78,17,7,145,109,82,104,202,192],"membership":{"parent":null,"order":"V","hlc":{"millis":0,"counter":0,"node":""},"previous_parent":null},"title":null,"kind":"Container","lifecycle":"Open","lifecycle_changed_at":0,"archive":null}');
INSERT INTO journal VALUES(21,'item','arc-outer','{"id":"arc-outer","profile_id":[226,139,218,106,214,79,179,78,17,7,145,109,82,104,202,192],"membership":{"parent":"pin-x","order":"V","hlc":{"millis":0,"counter":0,"node":""},"previous_parent":null},"title":"arc-outer","kind":"Folder","lifecycle":"Open","lifecycle_changed_at":0,"archive":null}');
INSERT INTO journal VALUES(22,'item','arc-inner','{"id":"arc-inner","profile_id":[226,139,218,106,214,79,179,78,17,7,145,109,82,104,202,192],"membership":{"parent":"arc-outer","order":"V","hlc":{"millis":0,"counter":0,"node":""},"previous_parent":null},"title":"arc-inner","kind":"Folder","lifecycle":"Open","lifecycle_changed_at":0,"archive":null}');
INSERT INTO journal VALUES(23,'item','arc-inner','{"id":"arc-inner","profile_id":[226,139,218,106,214,79,179,78,17,7,145,109,82,104,202,192],"membership":{"parent":"arc-outer","order":"V","hlc":{"millis":0,"counter":0,"node":""},"previous_parent":null},"title":"arc-inner","kind":"Folder","lifecycle":"Archived","lifecycle_changed_at":1798049229168,"archive":{"profile":"Default","source":"tabs","group":null,"source_today":"day-x"}}');
INSERT INTO journal VALUES(24,'item','arc-outer','{"id":"arc-outer","profile_id":[226,139,218,106,214,79,179,78,17,7,145,109,82,104,202,192],"membership":{"parent":"pin-x","order":"V","hlc":{"millis":0,"counter":0,"node":""},"previous_parent":null},"title":"arc-outer","kind":"Folder","lifecycle":"Archived","lifecycle_changed_at":1798049229168,"archive":{"profile":"Default","source":"tabs","group":null,"source_today":"day-x"}}');
INSERT INTO journal VALUES(25,'item','arc-tab','{"id":"arc-tab","profile_id":[226,139,218,106,214,79,179,78,17,7,145,109,82,104,202,192],"membership":{"parent":"arc-inner","order":"V","hlc":{"millis":0,"counter":0,"node":""},"previous_parent":null},"title":"arc-tab","kind":{"Tab":{"url":"https://arc-tab.example.com/","saved_title":"arc-tab"}},"lifecycle":"Archived","lifecycle_changed_at":1798049229168,"archive":{"profile":"Default","source":"tabs","group":null,"source_today":"day-x"}}');
INSERT INTO journal VALUES(26,'space','space-x',NULL);
INSERT INTO journal VALUES(27,'space','space-x','{"id":"space-x","order":"V","title":"X","profile":"Default","icon":null,"look":null,"pinned":"pin-x","today":"day-x","favorites":"space-x:favorites"}');
INSERT INTO journal VALUES(28,'item','day-x','{"id":"day-x","profile_id":[226,139,218,106,214,79,179,78,17,7,145,109,82,104,202,192],"membership":{"parent":null,"order":"V","hlc":{"millis":0,"counter":0,"node":""},"previous_parent":null},"title":null,"kind":"Container","lifecycle":"Open","lifecycle_changed_at":0,"archive":null}');
INSERT INTO journal VALUES(29,'item','space-x:favorites','{"id":"space-x:favorites","profile_id":[226,139,218,106,214,79,179,78,17,7,145,109,82,104,202,192],"membership":{"parent":null,"order":"V","hlc":{"millis":0,"counter":0,"node":""},"previous_parent":null},"title":null,"kind":"Container","lifecycle":"Open","lifecycle_changed_at":0,"archive":null}');
INSERT INTO journal VALUES(30,'item','pin-x','{"id":"pin-x","profile_id":[226,139,218,106,214,79,179,78,17,7,145,109,82,104,202,192],"membership":{"parent":null,"order":"V","hlc":{"millis":0,"counter":0,"node":""},"previous_parent":null},"title":null,"kind":"Container","lifecycle":"Open","lifecycle_changed_at":0,"archive":null}');
INSERT INTO journal VALUES(31,'item','arc-outer','{"id":"arc-outer","profile_id":[226,139,218,106,214,79,179,78,17,7,145,109,82,104,202,192],"membership":{"parent":"pin-x","order":"V","hlc":{"millis":0,"counter":0,"node":""},"previous_parent":null},"title":"arc-outer","kind":"Folder","lifecycle":"Open","lifecycle_changed_at":0,"archive":null}');
INSERT INTO journal VALUES(32,'space','space-x','{"id":"space-x","order":"V","title":"X","profile":{"Named":"Profile 1"},"icon":null,"look":null,"pinned":"pin-x","today":"day-x","favorites":"space-x:favorites"}');
INSERT INTO journal VALUES(33,'item','pin-x','{"id":"pin-x","profile_id":[135,71,85,29,121,88,10,146,246,95,88,55,130,241,250,219],"membership":{"parent":null,"order":"V","hlc":{"millis":0,"counter":0,"node":""},"previous_parent":null},"title":null,"kind":"Container","lifecycle":"Open","lifecycle_changed_at":0,"archive":null}');
INSERT INTO journal VALUES(34,'item','space-x:favorites','{"id":"space-x:favorites","profile_id":[135,71,85,29,121,88,10,146,246,95,88,55,130,241,250,219],"membership":{"parent":null,"order":"V","hlc":{"millis":0,"counter":0,"node":""},"previous_parent":null},"title":null,"kind":"Container","lifecycle":"Open","lifecycle_changed_at":0,"archive":null}');
INSERT INTO journal VALUES(35,'item','arc-new','{"id":"arc-new","profile_id":[135,71,85,29,121,88,10,146,246,95,88,55,130,241,250,219],"membership":{"parent":"arc-inner","order":"l","hlc":{"millis":0,"counter":0,"node":""},"previous_parent":null},"title":"arc-new","kind":{"Tab":{"url":"https://arc-new.example.com/","saved_title":"arc-new"}},"lifecycle":"Unloaded","lifecycle_changed_at":0,"archive":null}');
INSERT INTO journal VALUES(36,'item','arc-tab','{"id":"arc-tab","profile_id":[135,71,85,29,121,88,10,146,246,95,88,55,130,241,250,219],"membership":{"parent":"arc-inner","order":"V","hlc":{"millis":0,"counter":0,"node":""},"previous_parent":null},"title":"arc-tab","kind":{"Tab":{"url":"https://arc-tab.example.com/","saved_title":"arc-tab"}},"lifecycle":"Archived","lifecycle_changed_at":1798049229168,"archive":{"profile":{"Named":"Profile 1"},"source":"tabs","group":null,"source_today":"day-x"}}');
INSERT INTO journal VALUES(37,'item','arc-inner','{"id":"arc-inner","profile_id":[135,71,85,29,121,88,10,146,246,95,88,55,130,241,250,219],"membership":{"parent":"arc-outer","order":"V","hlc":{"millis":0,"counter":0,"node":""},"previous_parent":null},"title":"arc-inner","kind":"Folder","lifecycle":"Archived","lifecycle_changed_at":1798049229168,"archive":{"profile":{"Named":"Profile 1"},"source":"tabs","group":null,"source_today":"day-x"}}');
INSERT INTO journal VALUES(38,'item','day-x','{"id":"day-x","profile_id":[135,71,85,29,121,88,10,146,246,95,88,55,130,241,250,219],"membership":{"parent":null,"order":"V","hlc":{"millis":0,"counter":0,"node":""},"previous_parent":null},"title":null,"kind":"Container","lifecycle":"Open","lifecycle_changed_at":0,"archive":null}');
INSERT INTO journal VALUES(39,'item','arc-outer','{"id":"arc-outer","profile_id":[135,71,85,29,121,88,10,146,246,95,88,55,130,241,250,219],"membership":{"parent":"pin-x","order":"V","hlc":{"millis":0,"counter":0,"node":""},"previous_parent":null},"title":"arc-outer","kind":"Folder","lifecycle":"Open","lifecycle_changed_at":0,"archive":null}');
INSERT INTO journal VALUES(40,'item','arc-tab','{"id":"arc-tab","profile_id":[135,71,85,29,121,88,10,146,246,95,88,55,130,241,250,219],"membership":{"parent":null,"order":"V","hlc":{"millis":0,"counter":0,"node":""},"previous_parent":"arc-inner"},"title":"arc-tab","kind":{"Tab":{"url":"https://arc-tab.example.com/","saved_title":"arc-tab"}},"lifecycle":"Archived","lifecycle_changed_at":1798049229168,"archive":{"profile":{"Named":"Profile 1"},"source":"tabs","group":null,"source_today":"day-x"}}');
INSERT INTO journal VALUES(41,'item','arc-new','{"id":"arc-new","profile_id":[135,71,85,29,121,88,10,146,246,95,88,55,130,241,250,219],"membership":{"parent":null,"order":"l","hlc":{"millis":0,"counter":0,"node":""},"previous_parent":"arc-inner"},"title":"arc-new","kind":{"Tab":{"url":"https://arc-new.example.com/","saved_title":"arc-new"}},"lifecycle":"Unloaded","lifecycle_changed_at":0,"archive":null}');
INSERT INTO journal VALUES(42,'item','arc-inner',NULL);
INSERT INTO journal VALUES(43,'item','arc-outer',NULL);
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
INSERT INTO sqlite_sequence VALUES('journal',43);
CREATE TRIGGER sync_clear_removal AFTER DELETE ON sync_fence
BEGIN DELETE FROM sync_removed; END;
CREATE UNIQUE INDEX profile_binding_id ON records(body) WHERE kind = 'profile_binding';
PRAGMA writable_schema=OFF;
COMMIT;
PRAGMA user_version = 9;
