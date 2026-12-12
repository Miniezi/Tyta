#!/usr/bin/env bash
# Install only after successful deploy/prepare.sh as an unprivileged user.
set -Eeuo pipefail
[[ $EUID == 0 ]] || { echo "Запустите установку от root после сборки без root"; exit 1; }
src=$(cd "$(dirname "$0")/.." && pwd -P);root=/opt/orbita-core;db=$root/data/orbita.sqlite;guard=$root/data/.orbita08-hold;unit=orbita-core.service
[[ "$src" != "$root" ]]
command -v rsync >/dev/null
test -x /usr/bin/curl
if [[ -f "$src/SHA256SUMS" ]]; then
 (cd "$src" && sha256sum -c SHA256SUMS)
 [[ "$(uname -m)" == x86_64 ]]
fi
test -s "$src/web/dist/version.json"
test -x "$src/target/release/orbita-core";test -s "$src/web/dist/index.html"
test -s "$db";test -x "$root/orbita-core";test -d "$root/data/files"
systemctl is-active --quiet "$unit"
install -d -m 0700 /var/backups/orbita-core
size=$(du -sk "$root/data" | awk '{print $1}')
vault_free=$(df -Pk /var/backups/orbita-core | awk 'END{print $4}')
[[ $vault_free -gt $((size*2+262144)) ]]
free=$(df -Pk "$root" | awk 'END{print $4}')
[[ "$free" -gt $((size*3+262144)) ]] || { echo "Недостаточно места для резервной копии"; exit 1; }
exec 8>/run/lock/orbita-update.lock;flock -n 8
curl -fsS --max-time 5 http://127.0.0.1:8793/health|python3 -c 'import json,sys;assert json.load(sys.stdin)["version"] in ("0.8.0","0.8.1","0.8.2","0.9.0")'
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
python3 "$src/deploy/assetlinks.py" stage "$staged/dist"
# Keep ownership of any WAL sidecars with the service, including after stop.
install -m 0644 "$src/deploy/backup-db.py" "$staged/backup-db.py"
install -m 0644 "$src/deploy/check-db.py" "$staged/check-db.py"
runuser -u orbita-core -- python3 "$staged/check-db.py" "$db"
snapshot(){
 local dir
 dir=$(mktemp -d "$staged/snapshot-XXXXXXXX")
 chown orbita-core:orbita-core "$dir"
 runuser -u orbita-core -- python3 "$staged/backup-db.py" "$db" "$dir/db"
 install -m 0600 "$dir/db" "$1"
 rm "$dir/db"
 rmdir "$dir"
}
snapshot "$backup/rehearsal.sqlite"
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
snapshot "$backup/database.sqlite"
rsync -a --delete "$root/data/files/" "$backup/files/"
touch "$backup/complete";phase=switched
mv "$root/web/dist" "$staged/previous-dist";mv "$staged/dist" "$root/web/dist"
install -m 0755 "$staged/core" "$root/orbita-core.next";mv -f "$root/orbita-core.next" "$root/orbita-core"
runuser -u orbita-core -- env ORBITA_DB="$db" "$root/orbita-core" migrate
systemctl start "$unit"
for i in {1..30};do curl -fsS --max-time 2 http://127.0.0.1:8793/ready >/dev/null && break;sleep 1;done
for base in http://127.0.0.1:8793 https://orbita-chat.duckdns.org;do
 curl_args=(--resolve orbita-chat.duckdns.org:443:127.0.0.1)
 curl "${curl_args[@]}" -fsS --max-time 8 "$base/health"|python3 -c 'import json,sys;assert json.load(sys.stdin)["version"]=="0.9.1"'
 curl "${curl_args[@]}" -fsS --max-time 8 "$base/ready"|python3 -c 'import json,sys;assert json.load(sys.stdin)["ready"] is True'
done
python3 "$src/deploy/assetlinks.py" check
curl "${curl_args[@]}" -fsS --max-time 8 "$base/version.json" | python3 -c 'import json,sys;assert json.load(sys.stdin)["build"]==json.load(open(sys.argv[1]))["build"]' "$src/web/dist/version.json"
rm "$guard";trap - ERR INT TERM
echo "Готово. Копия: $backup"
