"""Publish the public Android #10 statement and verify HTTPS without redirects."""
import argparse, json, os, pathlib, shutil, subprocess, tempfile, time

HOST = "orbita-chat.duckdns.org"
REL = ".well-known/assetlinks.json"
DIST = pathlib.Path("/opt/orbita-core/web/dist")
# Exact release object, also shipped by Vite. Public signing certificate only.
EXPECTED = json.loads(r'''[
  {
    "relation": [
      "delegate_permission/common.handle_all_urls",
      "delegate_permission/common.use_as_origin"
    ],
    "target": {
      "namespace": "android_app",
      "package_name": "site.orbita.client",
      "sha256_cert_fingerprints": [
        "88:2A:2C:01:DF:E0:82:8F:38:D9:B9:41:53:99:5E:76:B2:FB:E5:C2:7D:F5:F5:08:C4:20:06:4C:80:8A:06:2C"
      ]
    }
  }
]''')[0]

def valid(data):
    expected = EXPECTED["target"]
    for row in data if isinstance(data, list) else []:
        if not isinstance(row, dict) or not isinstance(row.get("target"),dict):
            continue
        target = row["target"]
        keys = target.get("sha256_cert_fingerprints")
        relations = row.get("relation")
        if (all(target.get(k)==expected[k] for k in ("namespace","package_name"))
            and isinstance(keys,list) and expected["sha256_cert_fingerprints"][0] in keys
            and isinstance(relations,list) and all(r in relations for r in EXPECTED["relation"])):
            return True
    return False

def verify(status, mime, body):
    if status != '200' or mime.split(';')[0].strip().lower() != 'application/json':
        raise ValueError(f"HTTP {status}, Content-Type {mime!r}")
    if not valid(json.loads(body)):
        raise ValueError("Нет ожидаемой подписи или отношений Android #10")

def check(local):
    with tempfile.TemporaryDirectory() as tmp:
        path = pathlib.Path(tmp)/"body"
        cmd = ["curl","-q","-sS","--max-time","12","--max-filesize","1048576",
               "--noproxy","*","-o",str(path),"-w","%{http_code}:%{content_type}"]
        if local:
            cmd += ["--resolve",f"{HOST}:443:127.0.0.1"]
        result = subprocess.check_output(cmd+[f"https://{HOST}/{REL}"],text=True)
        status,mime=result.split(':',1)
        verify(status,mime,path.read_bytes())
        print("Digital Asset Links OK — HTTPS 200, site.orbita.client, SHA-256 #10")

def install(root):
    path = root/REL
    if not (root/"index.html").is_file() or path.parent.is_symlink() or path.is_symlink():
        raise ValueError(f"Проверьте каталог {root}")
    if not path.parent.exists():
        path.parent.mkdir()
        path.parent.chmod(0o755)
    data = json.loads(path.read_bytes()) if path.exists() else []
    if not isinstance(data,list):
        raise ValueError("Неверный формат прежнего файла")
    if valid(data):
        return
    if path.exists():
        backup=path.with_name(f"assetlinks-{time.time_ns()}.bak")
        shutil.copy2(path,backup)
        print("Копия", backup)
    data.append(EXPECTED)
    with tempfile.NamedTemporaryFile(dir=path.parent,delete=False) as out:
        out.write(json.dumps(data,indent=2).encode())
        os.fchmod(out.fileno(),0o644)
    os.replace(out.name,path)

if __name__=="__main__":
    parser=argparse.ArgumentParser()
    parser.add_argument("action",choices=["install","check","public","stage"])
    parser.add_argument("directory",type=pathlib.Path,nargs="?")
    args=parser.parse_args()
    if args.action=="stage":
        if not args.directory: parser.error("stage needs dist path")
        install(args.directory)
    else:
        if args.action=="install": install(DIST)
        check(args.action!="public")
