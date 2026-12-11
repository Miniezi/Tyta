#!/usr/bin/env bash
# Run only on first installation. Leave service restart to the operator.
set -euo pipefail
[[ $EUID == 0 ]]
file=/etc/orbita-push.env
drop=/etc/systemd/system/orbita-core.service.d
[[ -x /usr/bin/curl ]]
if [[ -e "$file" || -e "$drop/50-orbita-push.conf" ]] || systemctl cat orbita-core.service | grep -q 'ORBITA_VAPID_PRIVATE'; then
 echo "Проверьте прежний ключ VAPID. Файлы не изменены."; exit 1
fi
umask 077
python3 - "$file" <<'PY'
import secrets,base64,sys
order=int('FFFFFFFF00000000FFFFFFFFFFFFFFFFBCE6FAADA7179E84F3B9CAC2FC632551',16)
key=(secrets.randbelow(order-1)+1).to_bytes(32,'big')
with open(sys.argv[1],'x') as out:
    out.write('ORBITA_VAPID_PRIVATE='+base64.urlsafe_b64encode(key).decode().rstrip('=')+'\n')
PY
mkdir -p "$drop"
set -C
printf '[Service]\nEnvironmentFile=%s\n' "$file" > "$drop/50-orbita-push.conf"
systemctl daemon-reload
echo 'Сохраните защищённую резервную копию /etc/orbita-push.env. Ключ будет подключён при следующем запуске.'
