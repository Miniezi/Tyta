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
sudo bash deploy/install-prepared.sh
