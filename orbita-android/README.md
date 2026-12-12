# Орбита Android — тестовый клиент

Android 8+ (API 26), официальный Android Browser Helper 2.7.3, Java 17.
Версия 2.0 preview предлагает встроенный WebView и прежний режим Trusted Web Activity,
не копирует пароли в нативный код и не запускает постоянный опрос в фоне.
Уведомления: Web Push браузера + DelegationService приложения. Разрешить
уведомления Android и отдельно подключить устройство в настройках сайта.
Для TWA нужен актуальный совместимый браузер. При неподтверждённом домене
возможен fallback с адресной строкой. Это не нативный движок голосового чата;
фоновые звонки/экран зависят от браузера и Android. Старый оверлей не включён.

## Сборка

`gradle :app:assembleRelease :app:lintRelease` с Gradle 8.13 и JDK 17.
SDK platforms;android-36 и build-tools;35.0.0.
GitHub Actions собирает APK и публикует его как артефакт `orbita-android`.
CI выпускает release APK с постоянной подписью. Необходимы GitHub Actions secrets ORBITA_KEYSTORE_B64 (PKCS12 в base64) и ORBITA_KEYSTORE_PASSWORD. Alias: orbita; пароль ключа равен паролю хранилища. Без секретов публикация прекращается. Ключ никогда не включается в артефакт или исходники. VersionCode CI = 1000 + github.run_number; не сбрасывайте счетчик и не меняйте ключ. Храните зашифрованную резервную копию ключа отдельно.

Существующие файлы репозитория не изменяются. Minecraft не используется.

## 1.1: call notification
Four expanded notification controls: microphone, playback, both, leave. States update only after a confirmed TWA response. Commands are call-session scoped, explicit target states, deduplicated and accepted only on a verified same-origin postMessage channel. Requires compatible browser with TWA postMessage (Chrome 115+), notification permission and use_as_origin DAL relation. No extra microphone permission or WebView is used.

This is an ongoing notification, NOT an Android Telecom call. Android 14+ may allow dismissing it. Browser suspension or Android killing the host process can interrupt controls; there is no native foreground media service. Reopen the client to reconnect. It does not guarantee background microphone operation.

Device acceptance: join, expand notification, test all four actions with a second participant; verify mute/playback states match the page, notification disappears on leaving, old notification cannot control a different session. Repeat locked/unlocked, Bluetooth, notification permission denied, browser back navigation.

## 1.3: Orbita Core 0.8

Основной адрес: https://orbita-chat.duckdns.org/. Старый кеш адреса chatgpt.site сбрасывается. Для TWA и канала звонков разместите assetlinks.json именно от устанавливаемого APK по HTTPS на новом домене в /.well-known/assetlinks.json. Google OAuth выполняется в браузерном контексте; вход, возврат, сессия и панель звонков требуют проверки на устройстве. Web Push пока не гарантирован сервером. При переходе со старого debug APK потребуется однократная переустановка, если его подпись отличается. Затем обновления с постоянной подписью устанавливаются поверх приложения.
