"""Exercise the exact SQL sequence in delete_account on a real SQLite schema.
The Rust unit/HTTP tests separately cover authorization and transaction boundaries.
"""
from pathlib import Path
import re
import sqlite3
import unittest

ROOT=Path(__file__).resolve().parents[1]
class AccountDeletionSQL(unittest.TestCase):
    def test_related_rows_and_other_participant(self):
        db=sqlite3.connect(':memory:')
        db.execute('pragma foreign_keys=on')
        for p in sorted((ROOT/'schema-reference').glob('*.sql')):
            db.executescript(p.read_text())
        db.executescript('''
        INSERT INTO users(id,login,name,admin,created,seen) VALUES
         ('o','graph','Graph',1,1,1),('u','member','Member',0,1,1),('v','visitor','Visitor',0,1,1);
        UPDATE service_config SET owner='o';
        INSERT INTO rooms(id,name,kind,owner,created,directKey) VALUES('r','DM','dm','u',1,'u:v');
        INSERT INTO room_members VALUES('r','u'),('r','v');
        INSERT INTO files(id,room,user,name,type,size,created) VALUES('f','r','u','test','text/plain',1,1);
        INSERT INTO messages(id,room,user,body,file,created) VALUES('m','r','u','remove','f',1);
        INSERT INTO messages(id,room,user,body,reply,created) VALUES('n','r','v','keep','m',2);
        INSERT INTO sessions VALUES('session','u',9999999999999);
        INSERT INTO google_proofs VALUES('session',9999999999999);
        INSERT INTO google_requests VALUES('s','browser','nonce','verify','session',9999999999999);
        INSERT INTO external_accounts(provider,subject,user) VALUES('google','sub','u');
        INSERT INTO calls(user,room,session,expires) VALUES('u','r','call',9999999999999),('v','r','other',9999999999999);
        INSERT INTO reactions VALUES('m','v','like'),('n','u','like');
        INSERT INTO alerts(user,actor,kind,room,message,created) VALUES('v','u','message','r','m',1);
        INSERT INTO friends VALUES('u','v','accepted',1);
        INSERT INTO blocks VALUES('u','v');
        INSERT INTO preferences VALUES('u','{}');
        INSERT INTO visibility(user) VALUES('u');
        INSERT INTO room_activity(room,user) VALUES('r','u');
        ''')
        src=(ROOT/'src/chat/admin.rs').read_text().split('fn delete_account(',1)[1].split('#[cfg(test)]',1)[0]
        # Execute the exact unconditional cleanup statements from the implementation.
        first=src.split('// A remaining participant',1)[1].split('for q in [',1)[0]
        prefix=re.findall(r'exec\(db,"([^"]+)"',first)
        queries=re.findall(r'"([^"]+)"',src.split('for q in [',1)[1].split(']{exec(db,q,[target])?;}',1)[0])
        self.assertEqual(len(prefix),3)
        self.assertGreater(len(queries),15)
        with db:
            # Same ownership transfer chosen by Rust for this fixture.
            db.execute("UPDATE rooms SET owner='v' WHERE id='r'")
            for sql in prefix+queries:db.execute(sql,('u',))
            db.execute('DELETE FROM users WHERE id=?',('u',))
        self.assertEqual([('o',),('v',)],db.execute('SELECT id FROM users ORDER BY id').fetchall())
        self.assertEqual([('n','keep',None)],db.execute('SELECT id,body,reply FROM messages').fetchall())
        self.assertEqual([('f',)],db.execute('SELECT id FROM pending_file_deletions').fetchall())
        self.assertEqual([('v',None)],db.execute('SELECT owner,directKey FROM rooms').fetchall())
        for table in ('sessions','google_proofs','google_requests','external_accounts','calls','friends','alerts','reactions'):
            self.assertEqual(0,db.execute(f'SELECT count(*) FROM {table}').fetchone()[0],table)
        self.assertFalse(db.execute('PRAGMA foreign_key_check').fetchall())
        self.assertEqual(('o',),db.execute('SELECT owner FROM service_config').fetchone())
