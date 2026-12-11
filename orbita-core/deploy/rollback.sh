#!/usr/bin/env bash
set -Eeuo pipefail
[[ $EUID == 0 ]]
backup=$(realpath -e "${1:?укажите резервную копию}")
[[ $(dirname "$backup") == /var/backups/orbita-core && -f "$backup/complete" ]]
root=/opt/orbita-core;data=$root/data;guard=$data/.orbita08-hold;unit=orbita-core.service
for f in binary dist/index.html database.sqlite;do test -s "$backup/$f";done;test -d "$backup/files"
case "${2:-}" in
 --held) test -f "$guard";;
 --restore-snapshot) exec 8>/run/lock/orbita-update.lock;flock -n 8;;
 *) echo 'После открытия записи откат возвращает данные к снимку. Для явного восстановления используйте --restore-snapshot';exit 2;;
esac
saved=$(mktemp -d "$root/.rollback-XXXXXXXX")
cp -a --reflink=auto "$backup/files" "$saved/files";cp -a "$backup/dist" "$saved/dist"
install -o orbita-core -g orbita-core -m 0600 "$backup/database.sqlite" "$saved/db"
systemctl stop "$unit"
for f in orbita.sqlite orbita.sqlite-wal orbita.sqlite-shm;do if [[ -e "$data/$f" ]];then mv "$data/$f" "$saved/$f";fi;done
mv "$saved/db" "$data/orbita.sqlite";mv "$data/files" "$saved/replaced-files";mv "$saved/files" "$data/files"
if [[ -d "$root/web/dist" ]];then mv "$root/web/dist" "$saved/replaced-dist";fi;mv "$saved/dist" "$root/web/dist"
cp -a "$root/orbita-core" "$saved/replaced-binary";install -m 0755 "$backup/binary" "$root/orbita-core.next";mv -f "$root/orbita-core.next" "$root/orbita-core"
rm -f "$guard";systemctl start "$unit"
for i in {1..30};do if curl -fsS --max-time 2 http://127.0.0.1:8793/ready|python3 -c 'import json,sys;assert json.load(sys.stdin)["ready"]';then echo "Откат выполнен. Сохранено: $saved";exit 0;fi;sleep 1;done
exit 1
