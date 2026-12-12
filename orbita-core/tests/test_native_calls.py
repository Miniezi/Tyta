"""Loopback integration with two independent sessions and no real push provider."""
import http.cookiejar,json,os,socket,subprocess,tempfile,time,unittest,urllib.request,urllib.error
from pathlib import Path
BIN=Path(__file__).resolve().parents[1]/'target/release/orbita-core'
@unittest.skipUnless(BIN.is_file(),'release required')
class NativeCalls(unittest.TestCase):
 def test_invite_ownership_decline_stale_and_signals(self):
  with tempfile.TemporaryDirectory() as work:
   with socket.socket() as sock:
    sock.bind(('127.0.0.1',0));port=sock.getsockname()[1]
   origin='http://127.0.0.1:8793'
   env=dict(os.environ,ORBITA_DB=work+'/db',ORBITA_STOP_FILE=work+'/stop',ORBITA_LOCAL_PORT=str(port),ORBITA_TEST_ORIGIN=origin,ORBITA_ALLOW_TEST_WRITES='YES')
   for k in ['ORBITA_FIREBASE_CLIENT','ORBITA_FCM_ACCOUNT','ORBITA_VAPID_PRIVATE']:env.pop(k,None)
   proc=subprocess.Popen([BIN],env=env,cwd=work)
   try:
    a,b=[urllib.request.build_opener(urllib.request.HTTPCookieProcessor(http.cookiejar.CookieJar())) for _ in range(2)]
    def api(c,path,data=None):
     req=urllib.request.Request(f'http://127.0.0.1:{port}/api/'+path,data=json.dumps(data).encode() if data is not None else None,headers={'Origin':origin,'Content-Type':'application/json'})
     with c.open(req,timeout=5) as r:return json.load(r)
    for i in range(100):
     try:api(a,'push/config');break
     except OSError:time.sleep(.05)
    for c,user in [(a,'caller'),(b,'receiver')]:api(c,'auth/register',dict(terms='2026-12-12',login=user,name=user,password='test-1234567'))
    x,y=[api(c,'state')['me']['id'] for c in (a,b)]
    api(a,'friends/request',dict(target=y));api(b,'friends/respond',dict(target=x,accept=True))
    for group in range(2):
     room=api(a,'dm/create',dict(users=[y]))['id']
     sid=api(a,'voice/join',dict(room=room))['session']
     items=api(b,'alerts?after=0')['items']
     invite=max(i['id'] for i in items if i['kind']=='call')
     def reject(c,path,body):
      with self.assertRaises(urllib.error.HTTPError) as err:api(c,path,body)
      self.assertEqual(err.exception.code,409)
     reject(a,'voice/decline',dict(invite=invite))
     if group==0:
      peer=api(b,'voice/join',dict(room=room,invite=invite))['session']
      api(a,'voice/signal',dict(session=sid,target=y,targetSession=peer,signal=dict(candidate=dict(candidate='fixture'))))
      self.assertEqual(api(b,'voice/poll?session='+peer)['signals'][0]['senderSession'],sid)
      api(b,'voice/leave',dict(session=peer))
     else:
      api(b,'voice/decline',dict(invite=invite))
     reject(b,'voice/join',dict(room=room,invite=invite))
     api(a,'voice/leave',dict(session=sid))
     if group==0:
      # Move the first event outside the one-minute ring suppression window.
      import sqlite3
      with sqlite3.connect(work+'/db') as db:db.execute('update alerts set created=created-90000')
   finally:
    Path(work+'/stop').touch();proc.wait(timeout=10)
