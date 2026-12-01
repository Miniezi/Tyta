import ctypes,http.server,json,os,shutil,ssl,subprocess,tempfile,threading,unittest
from pathlib import Path

@unittest.skipUnless(os.name=='posix' and shutil.which('cc') and shutil.which('openssl'),'Native build tools required')
class GoogleNative(unittest.TestCase):
    def test_tls_and_signature(self):
        with tempfile.TemporaryDirectory() as work:
            w=Path(work)
            subprocess.run(['openssl','req','-x509','-newkey','rsa:2048','-nodes','-sha256','-keyout','key','-out','cert','-subj','/CN=localhost','-addext','subjectAltName=DNS:localhost','-days','1'],check=True,cwd=w,capture_output=True)
            signed=b'header.payload'
            signature=subprocess.run(['openssl','dgst','-sha256','-sign','key'],input=signed,cwd=w,capture_output=True,check=True).stdout
            cert=(w/'cert').read_bytes()
            class Endpoint(http.server.BaseHTTPRequestHandler):
                def log_message(self,*args):pass
                def send(self,data):
                    b=json.dumps(data).encode();self.send_response(200);self.send_header('Content-Length',str(len(b)));self.end_headers();self.wfile.write(b)
                def do_POST(self):
                    if self.path!='/token' or self.rfile.read(int(self.headers['content-length']))!=b'code=fixture&code_verifier=proof':self.send_error(400);return
                    self.send({'id_token':'fixture'})
                def do_GET(self):self.send({'kid':cert.decode()})
            server=http.server.HTTPServer(('127.0.0.1',0),Endpoint)
            ctx=ssl.SSLContext(ssl.PROTOCOL_TLS_SERVER);ctx.load_cert_chain(w/'cert',w/'key');server.socket=ctx.wrap_socket(server.socket,server_side=True)
            thread=threading.Thread(target=server.serve_forever,daemon=True);thread.start()
            try:
                src=(Path(__file__).resolve().parents[1]/'native/google.c').read_text();origin=f'https://localhost:{server.server_port}'
                src=src.replace('https://oauth2.googleapis.com/token',origin+'/token').replace('https://www.googleapis.com/oauth2/v1/certs',origin+'/certs')
                src=src.replace('curl_easy_reset(client);','curl_easy_reset(client);curl_easy_setopt(client,CURLOPT_NOPROXY,"localhost");curl_easy_setopt(client,CURLOPT_CAINFO,"'+str(w/'cert')+'");')
                (w/'adapter.c').write_text(src);subprocess.run(['cc','-shared','-fPIC','-Wall','-Werror','adapter.c','-lcurl','-lcrypto','-o','adapter.so'],cwd=w,check=True)
                lib=ctypes.CDLL(str(w/'adapter.so'));verify=lib.orbita_verify
                verify.argtypes=[ctypes.c_char_p,ctypes.c_int,ctypes.c_char_p,ctypes.c_size_t,ctypes.c_char_p,ctypes.c_size_t]
                self.assertEqual(verify(cert,len(cert),signed,len(signed),signature,len(signature)),1)
                self.assertEqual(verify(cert,len(cert),b'wrong',5,signature,len(signature)),0)
                send=lib.orbita_https;send.argtypes=[ctypes.c_int,ctypes.c_char_p,ctypes.c_void_p,ctypes.c_size_t,ctypes.POINTER(ctypes.c_size_t)]
                for token,body,field in [(1,b'code=fixture&code_verifier=proof','id_token'),(0,b'','kid')]:
                    buf=ctypes.create_string_buffer(65536);n=ctypes.c_size_t();self.assertEqual(send(token,body,buf,len(buf),ctypes.byref(n)),1);self.assertIn(field,json.loads(buf.raw[:n.value]))
            finally:server.shutdown();server.server_close();thread.join()
