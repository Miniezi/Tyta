"""Append a # Payload line and a base64 tar.gz of web/dist commented with #."""
import base64, ctypes, fcntl, hashlib, io, json, os, shutil, subprocess, sys, tarfile, tempfile
from pathlib import Path

def swap(a,b):
    if ctypes.CDLL(None,use_errno=True).renameat2(-100,os.fsencode(a),-100,os.fsencode(b),2):
        raise OSError(ctypes.get_errno(),"renameat2")

def get(path):
    host="orbita-chat.duckdns.org"
    return subprocess.check_output(["curl","-qfsS","--max-time","8","--resolve",host+":443:127.0.0.1","https://"+host+"/"+path])

def update(root,verify=False):
    live=root/"dist"
    if live.is_symlink() or not (live/"index.html").is_file(): raise SystemExit("Нет каталога Orbita")
    if not verify and json.loads(get("health"))["version"]!="0.9.0": raise SystemExit("Нужен Core 0.9.0")
    payload=Path(__file__).read_bytes().split(b"\n# Payload\n",1)[1]
    raw=base64.b64decode(payload.replace(b"#",b""))
    if hashlib.sha256(raw).hexdigest()!=SHA: raise SystemExit("Ошибка контрольной суммы")
    backup=Path(tempfile.mkdtemp(dir=root,prefix=".previous-"))
    stage=backup/"dist"
    shutil.copytree(live,stage,symlinks=True)
    with tarfile.open(fileobj=io.BytesIO(raw)) as archive:
        for item in archive:
            if not item.isfile(): continue
            dst=stage/item.name
            if dst.is_absolute() and stage in dst.parents and '..' not in dst.parts and dst.resolve()==dst:
                dst.parent.mkdir(exist_ok=True,parents=True)
                dst.write_bytes(archive.extractfile(item).read())
                dst.chmod(0o644)
            else: raise SystemExit("Недопустимый путь")
    version=json.loads((stage/"version.json").read_bytes())["build"]
    if version not in (stage/"index.html").read_text(): raise SystemExit("Ошибка сборки")
    swap(stage,live)
    try:
        if not verify:
            if json.loads(get("version.json"))["build"]!=version or version.encode() not in get(""):
                raise RuntimeError("Неверная версия веб-интерфейса")
            for asset in (live/"assets").glob("index-*"):
                if asset.name in (live/"index.html").read_text() and get("assets/"+asset.name)!=asset.read_bytes():
                    raise RuntimeError("Ошибка раздачи файлов")
    except BaseException:
        swap(stage,live)
        raise
    print("Интерфейс обновлён",version,"Копия",stage)

if __name__=="__main__":
    if sys.argv[1:]==["--verify"]:
        with tempfile.TemporaryDirectory() as d:
            root=Path(d)
            (root/"dist").mkdir()
            (root/"dist/index.html").write_text("old")
            update(root,True)
            assert next(root.glob(".previous-*/dist/index.html")).read_text()=="old"
    elif os.geteuid()==0 and sys.argv[1:]==["--install"]:
        with open("/run/lock/orbita-update.lock","a") as lock:
            fcntl.flock(lock,fcntl.LOCK_EX|fcntl.LOCK_NB)
            update(Path("/opt/orbita-core/web"))
    else: raise SystemExit("Используйте --verify или --install")
