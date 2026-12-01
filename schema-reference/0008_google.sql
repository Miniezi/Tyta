CREATE TABLE external_accounts(
 provider TEXT NOT NULL CHECK(provider='google'),subject TEXT NOT NULL,
 user TEXT NOT NULL REFERENCES users(id) ON DELETE CASCADE,
 picture TEXT, needs_login INTEGER NOT NULL DEFAULT 0,
 PRIMARY KEY(provider,subject), UNIQUE(user,provider)
);
INSERT INTO external_accounts(provider,subject,user)
 SELECT 'google',google,id FROM users WHERE google IS NOT NULL AND google<>'';
CREATE TABLE google_requests(
 state TEXT PRIMARY KEY,browser TEXT NOT NULL,nonce TEXT NOT NULL,verifier TEXT NOT NULL,
 session TEXT REFERENCES sessions(hash) ON DELETE CASCADE,expires INTEGER NOT NULL
);
CREATE INDEX google_requests_expiry ON google_requests(expires);
CREATE TABLE google_used_codes(code TEXT PRIMARY KEY, expires INTEGER NOT NULL);
CREATE TABLE google_proofs(session TEXT PRIMARY KEY REFERENCES sessions(hash) ON DELETE CASCADE,expires INTEGER NOT NULL);
