#!/usr/bin/env bash
set -euo pipefail
host=orbita-chat.duckdns.org
fetch(){ curl --resolve "$host:443:127.0.0.1" -fsS --max-time 8 "https://$host/$1"; }
fetch health | python3 -c 'import json,sys;assert json.load(sys.stdin)["version"]=="0.9.1"'
fetch ready | python3 -c 'import json,sys;assert json.load(sys.stdin)["ready"] is True'
build=$(fetch version.json | python3 -c 'import json,sys,uuid;print(uuid.UUID(json.load(sys.stdin)["build"]))')
fetch '' | grep -F "content=\"$build\"" >/dev/null
fetch notification-worker.js | grep -F '/api/push/inbox' >/dev/null
fetch api/push/config | python3 -c '
import json,sys
p=json.load(sys.stdin)
if p["enabled"] and len(p["publicKey"])!=87: sys.exit("Ошибка VAPID")
print("Web Push",bool(p["enabled"]), "Android FCM",bool(p.get("android")))
if not (p["enabled"] or p.get("android")): print("Внимание! Обе службы доставки отключены.")'
echo "Core 0.9.1, веб-сборка $build доступны. Проверьте доставку на телефоне."
python3 "$(dirname "$0")/assetlinks.py" check
