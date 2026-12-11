# Орбита — передача проекта Codex

Работать только в ветке orbita-android-client. Не менять Minecraft и старый сайт chatgpt.site.

## Структура
- orbita-android/ — Java TWA, Custom Tabs, нативная панель звонков.
- .github/workflows/orbita-android.yml — APK CI с постоянной подписью.
- orbita-core/ — каталог для импорта актуальных исходников Rust + React, включая web/, schema-reference/, deploy/, tests/. Пока исходники сервера не загружены: использовать подготовленный пакет импорта.
- docs/orbita-handoff.md — этот краткий контекст.

## Состояние
Рабочий VPS: https://orbita-chat.duckdns.org/; Ubuntu 24.04, 1 vCPU, 2 GiB RAM, 2 GiB swap. Rust/Axum/Tokio/SQLite, React/Vite, WebRTC/Opus/RNNoise, Coturn, Nginx HTTPS. Подтверждена установка 0.8 и Google OAuth; 0.8.1 подготовлена, полная сборка и развёртывание не подтверждены. Владелец Graph.
Android applicationId site.orbita.client, API 26+, Java 17. Основной домен уже изменён. CI требует ORBITA_KEYSTORE_B64 и ORBITA_KEYSTORE_PASSWORD, PKCS12 alias orbita; наличие секретов и успешный подписанный выпуск не подтверждены. Не менять ключ, если существует.

## Задача
1. Сверить push API, web/lib/push-client.ts, web/app/push-settings.tsx, notification-worker.js, SQLite. Реализовать фактическую доставку сообщений, личных сообщений, упоминаний, входящих звонков через Web Push/VAPID и TWA; если необходим FCM, обосновать. Авторизация регистрации устройств, удаление подписок, обработка ошибок, открытие нужного чата.
2. Обновление веб-клиента через VPS без нового APK, корректная стратегия кеша. Нативные изменения — только подписанный APK.
3. Google OAuth с отменой и возвратом, DAL с постоянным SHA-256, сохранить панель звонков.
4. Собрать APK, проверить lint и серверные тесты, предоставить выпуск и список проверок на реальном телефоне. Не обещать фоновые звонки и push без тестов.

## VPS
/opt/orbita-core/orbita-core; /opt/orbita-core/web/dist; /opt/orbita-core/data/orbita.sqlite; /opt/orbita-core/data/files; /etc/orbita-google.env; /etc/orbita-turn.env; /etc/nginx/conf.d/orbita-domain.conf. Backend 127.0.0.1:8793. systemd orbita-core, nginx, coturn.
Не публиковать секреты, ключи подписи, БД или вложения. Не менять рабочий VPS без резервной копии и проверенного отката. Не удалять Graph и данные. Короткие команды для Termux.
