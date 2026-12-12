"""Run as the service user. No account data, SQL values or tokens in output."""
import os, shutil, sqlite3, sys
from pathlib import Path

db=Path(sys.argv[1] if len(sys.argv)>1 else '/opt/orbita-core/data/orbita.sqlite').resolve()
print('Free MiB',shutil.disk_usage(db.parent).free//1048576)
bad=False
for path in [db.parent,db,Path(str(db)+'-wal'),Path(str(db)+'-shm')]:
    if not path.exists():continue
    ok=os.access(path,os.R_OK|os.W_OK)
    print(path.name,'rw' if ok else 'NO WRITE',oct(path.stat().st_mode & 0o777))
    bad |= not ok
try:
    c=sqlite3.connect(db.as_uri()+'?mode=rw',uri=True,timeout=5)
    print('Journal',c.execute('pragma journal_mode').fetchone()[0])
    for key,query in [
        ('quick_check','pragma quick_check(1)'),
        ('foreign_keys','select count(*) from pragma_foreign_key_check'),
        ('invalid_preferences',"select count(*) from preferences where case when json_valid(data) then json_type(data)<>'object' else 1 end"),
        ('invalid_visibility',"select count(*) from visibility where not json_valid(settings)")]:
        n=c.execute(query).fetchone()[0]
        good=n=='ok' if key=='quick_check' else n==0
        print(key,'OK' if good else 'FAIL')
        bad |= not good
    c.execute('begin immediate')
    try:
        c.execute('insert into attempts(key,count,until) values(?,1,0)',('probe-'+os.urandom(16).hex(),))
        c.execute('update preferences set data=data where 0')
    finally:
        c.rollback()
    print('Write and rollback OK')
except sqlite3.Error as err:
    print('SQLite',getattr(err,'sqlite_errorname',type(err).__name__))
    bad=True
sys.exit(int(bad))
