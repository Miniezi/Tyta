#!/usr/bin/env bash
set -Eeuo pipefail
cd "$(dirname "$0")/.."
root=/opt/orbita-core;db=$root/data/orbita.sqlite;vault=/var/backups/orbita-core
[[ $EUID != 0 && "$(pwd -P)" != "$root" ]]
sudo test -s "$db";sudo test -x "$root/orbita-core";sudo test -s "$root/web/dist/index.html";sudo test -d "$root/data/files"
sudo systemctl is-active --quiet orbita-core.service
sudo install -d -m 0700 "$vault"
size=$(sudo du -sk "$root/data"|awk '{print $1}')
free(){ df -Pk "$1"|awk 'END{print $4}'; }
[[ $(free .) -gt 2097152 && $(free "$vault") -gt $((size*3+262144)) && $(free "$root") -gt $((size+131072)) ]]
command -v rsync >/dev/null
bash deploy/prepare.sh
sudo bash -s -- "$(pwd -P)" <<'ROOT'
set -Eeuo pipefail
src=$1;root=/opt/orbita-core;db=$root/data/orbita.sqlite;guard=$root/data/.orbita08-hold;unit=orbita-core.service
exec 8>/run/lock/orbita-update.lock;flock -n 8
curl -fsS --max-time 5 http://127.0.0.1:8793/health|python3 -c 'import json,sys;assert json.load(sys.stdin)["version"] in ("0.8.0","0.8.1")'
test ! -e "$guard";umask 077
backup=$(mktemp -d /var/backups/orbita-core/upgrade-XXXXXXXX);echo "Резервная копия: $backup"
cp -a "$root/orbita-core" "$backup/binary";cp -a "$root/web/dist" "$backup/dist";cp "$src/deploy/rollback.sh" "$backup/rollback.sh"
staged=$(mktemp -d "$root/.release-XXXXXXXX");chmod 0755 "$staged"
install -m 0755 "$src/target/release/orbita-core" "$staged/core";cp -r "$src/web/dist" "$staged/dist";chmod -R a+rX "$staged/dist"
if [[ -f "$root/web/dist/.well-known/assetlinks.json" ]]; then
 install -D -m 0644 "$root/web/dist/.well-known/assetlinks.json" "$staged/dist/.well-known/assetlinks.json"
fi
if [[ -d "$root/web/dist/assets" && -d "$staged/dist/assets" ]]; then
 rsync -a --ignore-existing "$root/web/dist/assets/" "$staged/dist/assets/"
 chmod -R a+rX "$staged/dist/assets"
fi
python3 "$src/deploy/backup-db.py" "$db" "$backup/rehearsal.sqlite"
check=$(mktemp -d "$staged/check-XXXXXXXX");chown orbita-core:orbita-core "$check"
install -o orbita-core -g orbita-core -m 0600 "$backup/rehearsal.sqlite" "$check/orbita.sqlite"
runuser -u orbita-core -- env ORBITA_DB="$check/orbita.sqlite" "$staged/core" migrate
install -m 0644 "$src/deploy/probe.py" "$staged/probe.py"
runuser -u orbita-core -- python3 "$staged/probe.py" "$staged/core" "$check/orbita.sqlite" "$staged/dist"
rsync -a "$root/data/files/" "$backup/files/" || { rc=$?;[[ $rc == 24 ]] || exit "$rc"; }
phase=stopped
recover(){ rc=$?;trap - ERR INT TERM;set +e
 if [[ $phase == switched ]];then bash "$backup/rollback.sh" "$backup" --held;else rm -f "$guard";systemctl start "$unit";fi
 echo "Проверьте сервис и $backup" >&2;exit "${rc:-1}"
}
trap recover ERR INT TERM
systemctl stop "$unit";touch "$guard";chmod 0644 "$guard"
python3 "$src/deploy/backup-db.py" "$db" "$backup/database.sqlite"
rsync -a --delete "$root/data/files/" "$backup/files/"
touch "$backup/complete";phase=switched
mv "$root/web/dist" "$staged/previous-dist";mv "$staged/dist" "$root/web/dist"
install -m 0755 "$staged/core" "$root/orbita-core.next";mv -f "$root/orbita-core.next" "$root/orbita-core"
runuser -u orbita-core -- env ORBITA_DB="$db" "$root/orbita-core" migrate
systemctl start "$unit"
for i in {1..30};do curl -fsS --max-time 2 http://127.0.0.1:8793/ready >/dev/null && break;sleep 1;done
for base in http://127.0.0.1:8793 https://orbita-chat.duckdns.org;do
 curl_args=(--resolve orbita-chat.duckdns.org:443:127.0.0.1)
 curl "${curl_args[@]}" -fsS --max-time 8 "$base/health"|python3 -c 'import json,sys;assert json.load(sys.stdin)["version"]=="0.8.2"'
 curl "${curl_args[@]}" -fsS --max-time 8 "$base/ready"|python3 -c 'import json,sys;assert json.load(sys.stdin)["ready"] is True'
done
rm "$guard";trap - ERR INT TERM
echo "Готово. Копия: $backup"
ROOT
