#!/usr/bin/env bash
set -euo pipefail
host=orbita-chat.duckdns.org
fetch(){ curl --resolve "$host:443:127.0.0.1" -fsS --max-time 8 "https://$host/$1"; }
fetch health | python3 -c 'import json,sys;assert json.load(sys.stdin)["version"]=="0.8.2"'
fetch ready | python3 -c 'import json,sys;assert json.load(sys.stdin)["ready"] is True'
build=$(fetch version.json | python3 -c 'import json,sys,uuid;print(uuid.UUID(json.load(sys.stdin)["build"]))')
fetch '' | grep -F "content=\"$build\"" >/dev/null
fetch notification-worker.js | grep -F '/api/push/inbox' >/dev/null
fetch api/push/config | python3 -c 'import json,sys;p=json.load(sys.stdin);assert p["enabled"] and len(p["publicKey"])==87,"Нет VAPID"'
echo "Core 0.8.2, веб-сборка $build и VAPID доступны. Проверьте доставку на телефоне."
python3 "$(dirname "$0")/assetlinks.py" check
