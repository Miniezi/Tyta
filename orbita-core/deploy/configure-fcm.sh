#!/usr/bin/env bash
set -euo pipefail
umask 077
[[ $EUID == 0 && $# == 2 ]] || { echo 'sudo bash deploy/configure-fcm.sh google-services.json account.json'; exit 1; }
dir=/etc/orbita-fcm
drop=/etc/systemd/system/orbita-core.service.d
file=$drop/55-orbita-fcm.conf
[[ ! -e "$dir" && ! -e "$file" ]] || { echo 'Конфигурация уже существует'; exit 1; }
getent group orbita-core >/dev/null
python3 - "$1" "$2" <<'PY'
import json,sys,subprocess,re
try:
    c,a=[json.load(open(p)) for p in sys.argv[1:]]
    p=c['project_info']
    x=next(x for x in c['client'] if x['client_info']['android_client_info']['package_name']=='site.orbita.client')
    if not (p['project_id']==a['project_id'] and re.fullmatch('[a-z0-9-]+',a['project_id']) and
            p['project_number'].isdigit() and x['client_info']['mobilesdk_app_id'].startswith('1:'+p['project_number']+':android:') and
            x['api_key'][0]['current_key'] and a['type']=='service_account' and a['client_email']):
        raise ValueError()
    subprocess.run(['openssl','rsa','-check','-noout','-passin','pass:'],input=a['private_key'].encode(),capture_output=True,check=True)
except Exception:
    sys.exit('Проверьте проект Firebase, пакет site.orbita.client, ключ и OpenSSL')
PY
mkdir -p -m 755 "$drop"
mkdir "$dir"
chgrp orbita-core "$dir"
chmod 750 "$dir"
install -m 640 -g orbita-core -- "$1" "$dir/client.json"
install -m 640 -g orbita-core -- "$2" "$dir/account.json"
set -C
printf '[Service]\nEnvironment=ORBITA_FIREBASE_CLIENT=%s/client.json\nEnvironment=ORBITA_FCM_ACCOUNT=%s/account.json\n' "$dir" "$dir" > "$file"
systemctl daemon-reload
echo 'FCM подключится при следующем запуске Core. Проверьте доставку на телефоне.'
