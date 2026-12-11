# Обновление через Termux
Сначала проверьте новую версию на отдельной копии. Для VPS нужны обычный SSH-пользователь с sudo, Rust, Node и pnpm, Python, rsync, pkg-config, libcurl4-openssl-dev и libssl-dev. Замените user на свой SSH-логин.
1. Сохраните ZIP в Download и откройте Termux.
```sh
termux-setup-storage
scp ~/storage/downloads/orbita-core-0.8.zip user@31.77.222.238:
ssh user@31.77.222.238
unzip orbita-core-0.8.zip
cd orbita-core-0.8
```
2. Замените раскрытый ранее секрет в Google Cloud. Откройте отдельный файл среды на сервере и заполните пустое поле секрета.
```sh
sudo bash deploy/configure-google.sh
sudoedit /etc/orbita-google.env
```
3. Проверьте конфигурацию callback Nginx по deploy/nginx-google.example. Запуск обновления:
```sh
bash deploy/update.sh
```
4. Сохраните путь резервной копии, проверьте версию и Google-конфигурацию, затем вход на отдельной тестовой учётной записи.
```sh
curl -fs https://orbita-chat.duckdns.org/health
curl -fs https://orbita-chat.duckdns.org/ready
curl -fs https://orbita-chat.duckdns.org/api/auth/config
```
