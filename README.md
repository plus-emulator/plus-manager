# Plus Manager

Plus Manager controls hotel services, emulator plugins, themes, assets, nginx and firewall rules. It stores manager accounts, roles and the audit log in its own SQLite database.

## First local run

Use Rust 1.99 or later and Node.js 24 on Linux. Run these commands from the project root on a new installation. Keep the existing application key when updating an installation.

```sh
cp -n .env.example .env
npm ci
npm run build
cargo build
target/debug/plus-manager key:generate
target/debug/plus-manager migrate
target/debug/plus-manager manager:install
target/debug/plus-manager serve --host 127.0.0.1 --port 8000
```

Open [the login page](http://127.0.0.1:8000/login). Save the first admin password when the installer displays it. The installer only creates an account if the database has no users.

## Production settings

Set `APP_ENV=production`, `APP_DEBUG=false`, `SESSION_ENCRYPT=true` and `APP_URL` to the public HTTPS address. The framework enables secure cookies for HTTPS URLs. If a reverse proxy handles HTTPS, set `TRUSTED_PROXIES` to its addresses or networks, separated by commas. Check that the audit log records the client address. Apply the site's HTTPS policy at the proxy.

| Setting | Purpose |
| --- | --- |
| `EMULATOR_SERVICE` | Use the same service name here and in the server list. |
| `SERVICES` | List comma-separated pairs such as `plusemu=Emulator,web=Web server`. |
| `SERVICES_KEEP_RUNNING` | List services the panel must never stop, including its web server. Restart stays available. |
| `SERVICE_CONTROL_COMMAND` | Leave empty for systemd. A custom command receives the action and service name. Support start, stop, restart, logs and status. Return exit code zero when the service is running. |
| `NGINX_CONFIG` | Path to the file the panel may edit. The service needs permission to replace it in its directory. |
| `NGINX_CONTROL_COMMAND` | A custom command receives `test` or `reload`. The defaults are `nginx -t` and `nginx -s reload`. |
| `FIREWALL_PROTECTED_PORTS` | List management ports separated by commas. Include the port you use for remote access. Invalid entries disable firewall commands. |
| `ASSET_ROOTS` | List comma-separated folders such as `Badges=/srv/badges,Audio=/srv/audio`. |
| `CLIENT_PATH` | Volt directory containing `themes/` and `plugins/`. |
| `CLIENT_UI_CONFIG` | Defaults to `ui-config.json` in the Volt directory. |
| `EMULATOR_PLUGINS_PATH` | Emulator plugin directory. Leave empty to disable server plugin uploads and deletions. |
| `NGINX_BACKUPS` and `PACKAGE_BACKUPS` | Private directories outside the web root and asset folders. The latter includes client settings backups. |

Grant plugin installation and web server management only to trusted administrators. Uploaded plugins can run code. Check the package limits in `.env.example`. The upload form accepts up to 256 MB including form data. The unpacked size and individual file limits apply separately.

## Development

Read [the project conventions](AGENTS.md) for framework guidance and verification commands. This application uses [Laravel for Rust](https://laravel.com/rust/docs) and the [MIT license](LICENSE.md).
