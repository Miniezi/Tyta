from pathlib import Path
import re
import sqlite3
import unittest

ROOT=Path(__file__).resolve().parents[1]

class Schema(unittest.TestCase):
    def setUp(self):
        self.db=sqlite3.connect(':memory:')
        self.db.execute('pragma foreign_keys=on')
        for f in sorted((ROOT/'schema-reference').glob('*.sql')):
            self.db.executescript(f.read_text())

    def test_first_user_and_singleton(self):
        self.db.execute("insert into users(id,name,login,created,seen) values('x','user','user',1,1)")
        self.assertEqual((None,0),self.db.execute('select owner,admin from service_config,users').fetchone())
        with self.assertRaises(sqlite3.IntegrityError):
            self.db.execute("insert into service_config(slot,owner) values(2,'x')")

    def test_cleanup_queue(self):
        self.db.execute("insert into users(id,name,login,created,seen) values('x','user','user',1,1)")
        self.db.execute("insert into files(id,user,name,type,size,created) values('key','x','test','test',1,1)")
        self.db.execute('savepoint before_delete')
        self.db.execute('delete from files')
        self.assertEqual(('key',),self.db.execute('select id from pending_file_deletions').fetchone())
        self.db.execute('rollback to before_delete')
        self.assertIsNone(self.db.execute('select id from pending_file_deletions').fetchone())

    def test_sql_statements_compile(self):
        for file in ['src/chat/files.rs','src/chat/admin.rs','src/chat/visibility.rs','src/chat/events.rs','src/runtime.rs']:
            for sql in re.findall(r'"((?:SELECT|UPDATE|INSERT|DELETE) [^"\n]+)"',(ROOT/file).read_text()):
                if any(c in sql for c in [';','\\','{','}']):continue
                with self.subTest(file=file,sql=sql):
                    try:self.db.execute('EXPLAIN '+sql)
                    except sqlite3.ProgrammingError as e:
                        match=re.search(r'uses (\d+)',str(e))
                        if not match: raise
                        self.db.execute('EXPLAIN '+sql,[None]*int(match[1]))
