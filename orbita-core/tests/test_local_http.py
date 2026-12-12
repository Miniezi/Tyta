"""Run after building the release binary, with the local development server stopped."""
import http.cookiejar
import json
import os
from pathlib import Path
import socket
import subprocess
import tempfile
import time
import unittest
import urllib.error
import urllib.request

ROOT=Path(__file__).resolve().parents[1]
BIN=ROOT/'target'/'release'/('orbita-core.exe' if os.name=='nt' else 'orbita-core')
ORIGIN='http://127.0.0.1:8793'

@unittest.skipUnless(BIN.is_file(),'Rust release binary required')
class LocalHTTP(unittest.TestCase):
    def test_permissions_and_persistence(self):
        with tempfile.TemporaryDirectory() as work:
            # Refuse to attach to an existing service, even on this machine.
            with socket.socket() as probe:
                probe.bind(('127.0.0.1',0))
                port=probe.getsockname()[1]
            origin=f'http://127.0.0.1:{port}'
            stop=Path(work)/'stop'
            env={**os.environ,'ORBITA_DB':str(Path(work)/'temp.sqlite'),'ORBITA_FILES':str(Path(work)/'files'),
                 'ORBITA_ALLOW_TEST_WRITES':'YES','ORBITA_LOCAL_PORT':str(port),'ORBITA_TEST_ORIGIN':ORIGIN,'ORBITA_STOP_FILE':str(stop)}
            proc=subprocess.Popen([str(BIN)],env=env,cwd=work)
            try:
                for _ in range(100):
                    if proc.poll() is not None:self.fail('Temporary server exited')
                    try:
                        with urllib.request.urlopen(origin+'/ready',timeout=.5) as r:
                            if json.load(r)['ready']:break
                    except OSError:time.sleep(.05)
                else:self.fail('Temporary server not ready')
                def client():return urllib.request.build_opener(urllib.request.HTTPCookieProcessor(http.cookiejar.CookieJar()))
                def api(c,path,data=None):
                    request=urllib.request.Request(origin+'/api/'+path,data=None if data is None else json.dumps(data).encode(),
                        headers={'Origin':ORIGIN,'Content-Type':'application/json'})
                    with c.open(request,timeout=6) as r:return json.load(r)
                admin,ordinary=client(),client()
                with self.assertRaises(urllib.error.HTTPError) as missing:
                    api(ordinary,'auth/register',dict(login='regular',password='temporary-test-pass'))
                self.assertEqual(missing.exception.code,400)
                for c,login in [(admin,'testadmin'),(ordinary,'regular')]:
                    api(c,'auth/register',{'terms':'2026-12-12','login':login,'password':'temporary-test-pass','name':login})
                for c in [admin,ordinary]:
                    with self.assertRaises(urllib.error.HTTPError) as error:api(c,'admin/visibility',{'key':'enabled','value':True,'admin':True})
                    self.assertEqual(error.exception.code,403)
                subprocess.run([str(BIN),'bootstrap-owner','testadmin'],env=env,cwd=work,check=True)
                self.assertIsNone(api(admin,'state')['me'])
                api(admin,'auth/login',{'login':'testadmin','password':'temporary-test-pass'})
                self.assertTrue(api(admin,'state')['me']['owner'])
                import sqlite3, concurrent.futures
                with sqlite3.connect(env['ORBITA_DB']) as db:
                    self.assertEqual(db.execute("SELECT count(*) FROM audit WHERE action='terms_accepted' AND detail='2026-12-12'").fetchone()[0],2)
                self.assertEqual(api(admin,'admin/overview')['devices']['total'],0)
                self.assertEqual([u['login'] for u in api(admin,'admin/list?kind=users&filter=admins')['items']],['testadmin'])
                self.assertEqual(api(admin,'admin/list?kind=users&filter=banned')['items'],[])
                with self.assertRaises(urllib.error.HTTPError) as denied:
                    api(ordinary,'admin/overview')
                self.assertEqual(denied.exception.code,403)
                with concurrent.futures.ThreadPoolExecutor(6) as pool:
                    jobs=[pool.submit(api,ordinary,'preferences',{'patch':True,'previews':True}) if i%2 else pool.submit(api,ordinary,'preferences') for i in range(40)]
                    for job in jobs:job.result()
                self.assertTrue(api(ordinary,'preferences')['previews'])
                api(admin,'admin/visibility',{'key':'enabled','value':True})
                self.assertTrue(api(admin,'admin/settings',{})['enabled'])
                self.assertFalse(api(ordinary,'state')['me']['owner'])
                target=api(ordinary,'state')['me']['id']
                owner_id=api(admin,'state')['me']['id']
                with self.assertRaises(urllib.error.HTTPError) as error:
                    api(ordinary,'admin/user/delete',{'user':owner_id,'login':'testadmin','confirm':True})
                self.assertEqual(error.exception.code,403)
                with self.assertRaises(urllib.error.HTTPError) as error:
                    api(admin,'admin/user/delete',{'user':target,'login':'regular','confirm':False})
                self.assertEqual(error.exception.code,400)
                self.assertTrue(api(ordinary,'auth/google/cancel',{})['ok'])
                self.assertTrue(api(admin,'admin/user/delete',{'user':target,'login':'regular','confirm':True})['ok'])
                self.assertIsNone(api(ordinary,'state')['me'])
                self.assertTrue(api(admin,'state')['me']['owner'])
                with self.assertRaises(urllib.error.HTTPError) as error:
                    api(ordinary,'auth/login',{'login':'regular','password':'temporary-test-pass'})
                self.assertEqual(error.exception.code,401)
            finally:
                stop.touch()
                try:proc.wait(timeout=30)
                except subprocess.TimeoutExpired:proc.terminate();proc.wait(timeout=5)
