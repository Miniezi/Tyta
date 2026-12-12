import json,os,socket,subprocess,sys,time,urllib.request
from pathlib import Path
binary,db,web=map(Path,sys.argv[1:])
with socket.socket() as sock:
    sock.bind(('127.0.0.1',0));port=sock.getsockname()[1]
base=f'http://127.0.0.1:{port}';stop=db.parent/f'stop-probe-{os.getpid()}'
for name in ("ORBITA_VAPID_PRIVATE","ORBITA_FIREBASE_CLIENT","ORBITA_FCM_ACCOUNT"):os.environ.pop(name,None)
proc=subprocess.Popen([str(binary)],env={**os.environ,'ORBITA_DB':str(db),'ORBITA_ALLOW_TEST_WRITES':'YES','ORBITA_TEST_ORIGIN':base,'ORBITA_LOCAL_PORT':str(port),'ORBITA_WEB_ROOT':str(web),'ORBITA_STOP_FILE':str(stop)})
try:
    for _ in range(100):
        if proc.poll() is not None:raise SystemExit('Candidate exited')
        try:
            with urllib.request.urlopen(base+'/ready',timeout=1) as r:
                if json.load(r)['ready']:break
        except OSError:time.sleep(.1)
    else:raise SystemExit('Candidate unavailable')
    with urllib.request.urlopen(base+'/health') as r:assert json.load(r)['version']=='0.9.0'
    with urllib.request.urlopen(base+'/api/auth/config') as r:assert isinstance(json.load(r)['google'],bool)
    with urllib.request.urlopen(base+'/') as r:assert b'<html' in r.read(65536)
    print(next(l for l in Path(f'/proc/{proc.pid}/status').read_text().splitlines() if l.startswith('VmRSS:')))
finally:
    stop.touch()
    try:proc.wait(timeout=15)
    except subprocess.TimeoutExpired:proc.terminate();proc.wait(timeout=5)
