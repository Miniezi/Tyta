#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")"
[[ $EUID == 0 ]]
if [[ ! -e /etc/orbita-google.env ]]; then install -o root -g root -m 0600 google.env.example /etc/orbita-google.env;fi
chmod 0600 /etc/orbita-google.env
install -d -m 0755 /etc/systemd/system/orbita-core.service.d
out=/etc/systemd/system/orbita-core.service.d/80-google.conf
if [[ -f "$out" ]];then cmp google.conf "$out";else install -m 0644 google.conf "$out";fi
systemctl daemon-reload
