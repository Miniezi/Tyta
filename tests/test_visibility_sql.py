"""Exercise the policy queries used by the Rust handlers against the shipped migrations."""
import json
from pathlib import Path
import re
import sqlite3
import unittest

ROOT = Path(__file__).resolve().parents[1]
OWNER = 'local-owner'


class VisibilityPolicy(unittest.TestCase):
    def setUp(self):
        self.db = sqlite3.connect(':memory:')
        for path in sorted((ROOT / 'schema-reference').glob('*.sql')):
            self.db.executescript(path.read_text())
        self.db.executemany('INSERT INTO users(id,login,name,admin,created,seen) VALUES(?,?,?,?,1,1)',
                            [(name, name, name, admin) for name, admin in [(OWNER,1),('admin',1),('user',0)]])
        self.db.execute("UPDATE service_config SET owner=?",[OWNER])
        self.db.execute("INSERT INTO rooms(id,name,kind,owner,created) VALUES('r','Room','dm','user',1)")
        self.db.executemany("INSERT INTO room_members(room,user) VALUES('r',?)",[('user',),('admin',)])

    def policy(self, user):
        return json.loads(self.db.execute('SELECT policy FROM presence_policy WHERE id=?',(user,)).fetchone()[0])

    def test_privilege_and_revocation(self):
        for user in [OWNER,'admin','user']:
            self.assertEqual(self.policy(user),{})
            self.db.execute('INSERT INTO visibility VALUES(?,0,?)',(user,'{"enabled":true,"typing":true}'))
        self.assertTrue(self.policy(OWNER)['typing'])
        self.assertEqual(self.policy('admin'),{})
        self.db.execute('UPDATE visibility SET allowed=1')
        self.assertEqual(self.policy('user'),{})
        self.assertTrue(self.policy('admin')['typing'])
        self.db.execute("UPDATE users SET admin=0 WHERE id='admin'")
        self.db.execute("UPDATE users SET admin=1 WHERE id='admin'")
        self.assertEqual(self.policy('admin'),{})

    def test_independent_public_signals(self):
        self.db.execute("INSERT INTO room_activity VALUES('r','admin',100,100,100,90,100)")
        sql = re.search(r'"(SELECT u.id,u.name,CASE WHEN NOT coalesce.+?)"',(ROOT/'src/chat.rs').read_text()).group(1)
        for index,flag in enumerate(['entry','typing','reads','active']):
            with self.subTest(flag=flag):
                self.db.execute('INSERT OR REPLACE INTO visibility VALUES(?,1,?)',('admin',json.dumps({'enabled':True,flag:True})))
                signals=list(self.db.execute(sql,('r','user',80,95)).fetchone()[2:])
                expected=[1,1,90,1]
                expected[index]=0
                self.assertEqual(signals,expected)

    def test_append_only(self):
        self.db.execute("INSERT INTO audit(actor,action,target,created) VALUES('owner','visibility','admin',1)")
        for sql in ['DELETE FROM audit','UPDATE audit SET actor=target']:
            with self.assertRaises(sqlite3.IntegrityError):
                self.db.execute(sql)


if __name__=='__main__':
    unittest.main()
