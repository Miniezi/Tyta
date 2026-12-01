from pathlib import Path
import sqlite3
import sys

source, dest = map(Path, sys.argv[1:])
with sqlite3.connect(source.resolve().as_uri()+'?mode=ro',uri=True) as src, sqlite3.connect(dest/'orbita.sqlite') as out:
    src.backup(out)
    if out.execute('PRAGMA integrity_check').fetchone()!=('ok',) or out.execute('PRAGMA foreign_key_check').fetchone():
        raise SystemExit('Backup validation failed')
