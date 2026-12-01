CREATE TABLE IF NOT EXISTS service_config(
 slot INTEGER PRIMARY KEY CHECK(slot=1), owner TEXT UNIQUE REFERENCES users(id),
 android_origin TEXT
);
INSERT OR IGNORE INTO service_config(slot) VALUES(1);
DROP VIEW IF EXISTS presence_policy;
CREATE VIEW presence_policy AS
 SELECT u.id, CASE WHEN u.admin=1 AND u.banned=0 AND
 (v.allowed=1 OR u.id=(SELECT owner FROM service_config WHERE slot=1))
 AND json_extract(v.settings,'$.enabled')=1 THEN v.settings ELSE '{}' END AS policy
 FROM users u LEFT JOIN visibility v ON v.user=u.id;
CREATE INDEX IF NOT EXISTS calls_expiry ON calls(expires);
CREATE INDEX IF NOT EXISTS activity_recent ON room_activity(room,visited);
CREATE INDEX IF NOT EXISTS sessions_expiry ON sessions(expires);
CREATE INDEX IF NOT EXISTS signals_expiry ON signals(created);
CREATE TABLE IF NOT EXISTS pending_file_deletions(id TEXT PRIMARY KEY);
CREATE TRIGGER IF NOT EXISTS file_deleted AFTER DELETE ON files BEGIN
 INSERT OR IGNORE INTO pending_file_deletions VALUES(OLD.id);
END;
