from pathlib import Path
import sqlite3
import unittest

class GoogleMigration(unittest.TestCase):
    def test_owner_preserved_and_binding_restored(self):
        db=sqlite3.connect(':memory:');db.execute('pragma foreign_keys=on')
        scripts=sorted((Path(__file__).resolve().parents[1]/'schema-reference').glob('*.sql'))
        for p in scripts[:-1]:db.executescript(p.read_text())
        db.executescript("""insert into users(id,login,name,password,admin,created,seen) values('owner','graph','Graph','existing',1,1,1);
        update service_config set owner='owner';
        insert into users(id,login,name,google,created,seen) values('member','member','Graph','verified-sub',1,1);""")
        before=list(db.execute('select * from users order by id'))
        db.executescript('begin immediate;'+scripts[-1].read_text()+'commit;')
        self.assertEqual(before,list(db.execute('select * from users order by id')))
        self.assertEqual(('owner',),db.execute('select owner from service_config').fetchone())
        self.assertEqual([('google','verified-sub','member')],list(db.execute('select provider,subject,user from external_accounts')))
        self.assertFalse(list(db.execute('pragma foreign_key_check')))
