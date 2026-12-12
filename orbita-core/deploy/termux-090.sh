#!/usr/bin/env bash
# Append the base64-encoded release archive after the marker for distribution.
set -Eeuo pipefail
umask 077
export PYTHONOPTIMIZE=0
if [[ ${1:-} != --server && ${1:-} != --verify ]]; then
  read -rp 'Адрес VPS (IP или домен без https://): ' host
  [[ $host =~ ^[a-zA-Z0-9][a-zA-Z0-9.-]*$ ]] || exit 2
  read -rp 'SSH-порт [22]: ' port
  [[ ${port:=22} =~ ^[0-9]+$ ]] || exit 2
  echo 'Будет обновлён Core 0.8.x на этом сервере. Активные звонки прервутся.'
  read -rp 'Для установки введите 090: ' yes
  [[ $yes == 090 ]] || exit 1
  digest=$(sha256sum < "$0" | cut -d' ' -f1)
  [[ $digest =~ ^[a-f0-9]{64}$ ]]
  ssh -p "$port" "root@$host" "set -eu; umask 077; d=\$(mktemp -d /var/tmp/orbita-XXXXXXXX); cd \"\$d\"; cat > update.sh; echo '$digest  update.sh' | sha256sum -c -; systemd-run --wait --collect --unit=orbita-upgrade-090 --working-directory=\"\$d\" /bin/bash \"\$d/update.sh\" --server || { journalctl -u orbita-upgrade-090 -n 25 --no-pager; exit 1; }; journalctl -u orbita-upgrade-090 -n 15 --no-pager" < "$0"
  exit 0
fi
work=$(mktemp -d)
trap 'rm -rf -- "$work"' EXIT
sed '1,/^# PAYLOAD$/d' "$0" | base64 -d > "$work/core.tgz"
cd "$work"
echo '6f11e5f834d65fc3de54f1458ad2d2e9d90fe43fbf5108afce491a29ea87f9bb  core.tgz' | sha256sum -c -
tar xzf core.tgz
cd orbita-core-0.9.0
sha256sum --quiet -c SHA256SUMS
# Check the actual served build while the API is still held.
python3 - <<'PY'
from pathlib import Path
p=Path('deploy/install-prepared.sh')
s=p.read_text()
marker='rm "$guard";trap - ERR INT TERM'
assert s.count(marker)==1
checks=Path('deploy/check-release.sh').read_text().split('fetch api/push/config')[0]
checks+='test "$build" = "$(python3 -c \'import json;print(json.load(open("web/dist/version.json"))["build"])\')"\n'
s=s.replace('systemctl start "$unit"\nfor i in', 'if [[ $enable_fcm == yes ]]; then bash deploy/configure-fcm.sh /root/private/google-services.json /root/private/account.json; fi\nsystemctl start "$unit"\nfor i in')
Path("deploy/upgrade.sh").write_text(s.replace(marker,checks+marker).replace('trap recover ERR INT TERM','trap recover ERR INT TERM HUP'))
PY
for script in deploy/*.sh; do bash -n "$script"; done
if [[ $1 == --verify ]]; then
  grep -q 'if .*enable_fcm' deploy/upgrade.sh
  sha256sum --quiet -c SHA256SUMS
  echo 'Архив и сценарии проверены'
  exit 0
fi
[[ $EUID == 0 && $(uname -m) == x86_64 ]]
for tool in rsync runuser curl flock systemctl; do command -v "$tool" >/dev/null || { echo "Не установлен $tool"; exit 1; }; done
python3 deploy/assetlinks.py check
# Refuse partial credentials and never replace an existing configuration.
export enable_fcm=no
client=/root/private/google-services.json
account=/root/private/account.json
if [[ -e $client || -e $account ]] && [[ ! -e /etc/orbita-fcm && ! -e /etc/systemd/system/orbita-core.service.d/55-orbita-fcm.conf ]]; then
  [[ -s $client && -s $account ]] || { echo 'Нужны оба файла Firebase в /root/private'; exit 1; }
  enable_fcm=yes
fi
bash deploy/upgrade.sh
echo 'Запись открыта. Итоговая проверка без отката данных.'
bash deploy/check-release.sh
exit 0
# PAYLOAD
