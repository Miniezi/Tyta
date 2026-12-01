from pathlib import Path
import sqlite3,sys
source,target=map(Path,sys.argv[1:])
if target.exists():raise SystemExit('Backup exists')
with sqlite3.connect(source.resolve().as_uri()+'?mode=ro',uri=True) as a,sqlite3.connect(target) as b:
    a.backup(b,pages=256)
    if b.execute('pragma integrity_check').fetchone()!=('ok',) or b.execute('pragma foreign_key_check').fetchone():raise SystemExit('Backup validation failed')
