"""Temporary, local-only release smoke test. Never sends a provider request."""
import base64, http.cookiejar, json, os, secrets, socket, subprocess, tempfile, time
from pathlib import Path
import unittest, urllib.request, urllib.error

ROOT = Path(__file__).resolve().parents[1]
BIN = ROOT / 'target/release/orbita-core'

@unittest.skipUnless(BIN.is_file(), 'build the release first')
class PushHTTP(unittest.TestCase):
    def test_device_and_cache(self):
        with tempfile.TemporaryDirectory() as work:
            with socket.socket() as sock:
                sock.bind(('127.0.0.1', 0))
                port = sock.getsockname()[1]
            base = f'http://127.0.0.1:{port}'
            key = base64.urlsafe_b64encode(secrets.token_bytes(32)).decode().rstrip('=')
            env = dict(os.environ, ORBITA_DB=work+'/db', ORBITA_STOP_FILE=work+'/stop',
                       ORBITA_ALLOW_TEST_WRITES='YES', ORBITA_TEST_ORIGIN='http://127.0.0.1:8793',
                       ORBITA_WEB_ROOT=str(ROOT/'web/dist'), ORBITA_LOCAL_PORT=str(port),
                       ORBITA_VAPID_PRIVATE=key)
            c = urllib.request.build_opener(urllib.request.HTTPCookieProcessor(http.cookiejar.CookieJar()))
            def api(route, data=None, bearer=None):
                headers = {'Origin':env['ORBITA_TEST_ORIGIN'],'Content-Type':'application/json'}
                if bearer:
                    headers['Authorization']='Bearer '+bearer
                req=urllib.request.Request(base+'/api/'+route, None if data is None else json.dumps(data).encode(),headers)
                with (urllib.request.urlopen if bearer else c.open)(req,timeout=5) as r:
                    return json.load(r)
            proc=subprocess.Popen([BIN],env=env,cwd=work)
            try:
                for _ in range(100):
                    try:
                        cfg=api('push/config')
                        break
                    except OSError:
                        time.sleep(.05)
                else:
                    self.fail('startup')
                self.assertTrue(cfg['enabled'])
                self.assertEqual(len(cfg['publicKey']),87)
                endpoint={'endpoint':'https://fcm.googleapis.com/fcm/send/mock'}
                with self.assertRaises(urllib.error.HTTPError) as err:
                    api('push/subscribe',endpoint)
                self.assertEqual(err.exception.code,401)
                api('auth/register',dict(terms='2026-12-12',login='orbtest',password='temporary-test-pass',name='Test'))
                sub=api('push/subscribe',endpoint)
                self.assertTrue(api('push/status',{**endpoint,**sub})['active'])
                data=api('push/inbox',bearer=sub['token'])
                self.assertEqual(data['items'],[])
                api('push/ack',data,sub['token'])
                api('auth/logout',{})
                with self.assertRaises(urllib.error.HTTPError) as err:
                    api('push/inbox',bearer=sub['token'])
                self.assertEqual(err.exception.code,401)
                if (ROOT/'web/dist/version.json').exists():
                    def read(path):
                        with c.open(base+path) as response:
                            self.assertEqual(response.headers['Cache-Control'],'no-store')
                            return response.read().decode()
                    self.assertIn(json.loads(read('/version.json'))['build'],read('/'))
                    self.assertIn('/api/push/inbox',read('/notification-worker.js'))
                    from deploy import assetlinks
                    with c.open(base+'/'+assetlinks.REL) as r:
                        self.assertEqual(r.geturl(),base+'/'+assetlinks.REL)
                        assetlinks.verify(str(r.status),r.headers.get('Content-Type'),r.read())
            finally:
                Path(work+'/stop').touch()
                proc.wait(timeout=10)
