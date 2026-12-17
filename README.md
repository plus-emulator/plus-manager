# Plus Manager

Plus Manager is a web panel for PlusEMU hotels. Manage hotel settings, furniture, catalogue offers, clothing, services, plugins, themes, assets, nginx and firewall rules. Manager stores admin accounts, roles and the audit log in its own SQLite database.

## Run the isolated demo

[Try Plus Manager](https://manager-demo.plusemu.dev/) with a separate sample hotel in each browser tab. Visitors can edit hotel settings, import items, add catalogue offers, manage sample staff and try server controls. Furniture and clothing previews use a fixed selection of icons and renders from [HabboAssets](https://www.habboassets.com/).

Open **Catalogue** and select **Furni** to move pages between sections. In **Featured**, select two furniture offers with Ctrl-click or Cmd-click and choose **Bundle**.

In **Database**, choose **Browse** next to `furniture`. Use **Structure** to see editable fields. In **Data**, edit the first row's `name`, review the change and save it. Open **Furniture** to see the new name. The demo uses sample rows and runs a limited `SELECT` in the tab.

In **Account**, require two-factor authentication and save. Choose the sample code, then log out and back in to try a recovery code. The demo never needs your real password or an authenticator app.

To try recovery, open **Maintenance**, choose **Back up now** and change a hotel setting. Choose **Restore database** on that backup and enter `RESTORE`. To recover a deleted sample file, choose **Restore assets** instead. The demo keeps the latest seven backups in the tab. Refresh the tab or choose **Reset demo** to start again.

Use Node.js 24 and run these commands from the project root.

```sh
npm ci
npm run build:demo
```

Serve only `dist/demo/` on a separate static site that accepts GET and HEAD requests. For a local preview, run `python3 -m http.server 4185 --bind 127.0.0.1 --directory dist/demo` on Linux or `py -m http.server 4185 --bind 127.0.0.1 --directory dist/demo` on Windows. Open [the demo](http://127.0.0.1:4185/).

The demo has no upload endpoints. It needs no hotel, database, API key or Manager server. Keep the demo separate from your live panel and never publish your project directory.

Maintainers can publish the built demo to `manager-demo.plusemu.dev` with `npx wrangler@4.151.2 deploy --config wrangler.demo.jsonc` after signing in to the PlusEMU Cloudflare account.

## Windows Server

On a Windows hotel set up with the [PlusEMU installer](https://github.com/plus-emulator/plusemu-installer), open PowerShell as Administrator and run `plusemu-update -InstallManager`. The Windows package includes the web interface and the x64 executable. The installer uses a separate Windows service and keeps the panel database outside the website.

Manager starts, stops and restarts Windows services with PowerShell. The account that runs Manager needs the right to start and stop each service in `SERVICES`. The installer grants this right for the emulator service only. Service logs are not available on Windows.

The Manager account is not an administrator. On Windows, the Web server, Firewall and Maintenance pages use a small system helper instead. The helper is the same `plus-manager.exe` with the `system-helper` command. It runs as a separate Windows service under LocalSystem and listens on a named pipe that only the Manager account and administrators can open. It accepts only these requests:

- **Web server.** List, add and remove IIS reverse-proxy sites that send a domain to `127.0.0.1:<port>`. The helper touches only sites named `Plus Manager <domain>`. It saves an IIS config backup and checks the new site before it keeps it. The raw config editor and the config restore page are Linux only.
- **Firewall.** List, add and remove inbound allow and block rules in the Windows Firewall group `Plus Manager`. Other rules stay untouched. Windows has no reject or limit rules. Plus Manager can switch Windows Firewall on, but it never switches it off.
- **Maintenance.** Check for updates, update the hotel and make a backup with the installer's `plusemu-update.ps1` and `plusemu-backup.ps1`. The page lists the installer's backups. To restore one, or to undo an update, run `plusemu-update -Rollback` on the server.

Run the helper as a service, for example with the installer's shawl wrapper:

```powershell
shawl add --name PlusManagerSystem --cwd C:\ProgramData\PlusEMU\manager -- C:\ProgramData\PlusEMU\manager\plus-manager.exe system-helper --allow <SID of NT SERVICE\PlusManager>
```

Then set `SYSTEM_HELPER_PIPE='\\.\pipe\plus-manager-system'` (with the single quotes, because `.env` refuses a bare backslash) and `MAINTENANCE_ENABLED=true` in Manager's `.env` and restart Manager. Set `FIREWALL_PROTECTED_PORTS` to your remote desktop port, usually `3389`. Keep a separate backup of Manager's `.env` and `storage` folder.

## Connect your hotel

- [Set up HabboAssets and import furniture](docs/habboassets.md). Connect the hotel database, get a free API token for archive searches, and put an item on sale.
- [Set up the database browser](docs/database.md). Browse hotel tables, run SELECT queries and review single-row changes from SQL or a form.
- [Manage hotel roles](docs/hotel-roles.md). Add roles and choose what players with each role can do.
- [Manage clothing](docs/clothing.md). Import libraries and choose who can wear each set.
- [Connect Cloudflare R2](docs/maintenance.md#connect-cloudflare-r2) to list and delete backups from Linux or Windows hotels, and to restore a backup on a Linux hotel.
- [Set up local updates, backups and recovery](docs/maintenance.md). These actions require the Linux installer helper. Maintenance is off by default.

After you connect the hotel database, open **Settings** to change one gameplay setting at a time. Open **Database** to check supported tables or refresh MariaDB statistics. Use **Roles** to grant staff only the pages and actions they need. Check **Audit log** for saved changes.

## Require two-factor authentication

After an upgrade, run `./plus-manager migrate --force` from the installation directory as the Manager service user before starting the new version. Back up the Manager database and keep a separate secure copy of the original `APP_KEY`. Manager needs this key to decrypt authenticator secrets.

A super admin can open **Account > Panel security**, enable **Require two-factor authentication for all admins**, confirm their password and save. This setting starts off. It applies to the whole panel, including existing sessions and the super admin who enables it.

Each admin scans a QR code with an authenticator app or enters the setup key. Enter the current password and the six-digit code. Save the eight single-use recovery codes somewhere private. Manager shows them once. At the next login, use a fresh authenticator code or an unused recovery code. Each account has a limit of five failed attempts per minute and 20 per day. A successful verification clears both counters.

Turning off the requirement allows accounts without an authenticator to continue. Enrolled accounts still need their second factor.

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
| `SERVICE_CONTROL_COMMAND` | Leave empty for systemd on Linux and PowerShell on Windows. A custom command receives the action and service name. Support start, stop, restart, logs and status. Return exit code zero when the service is running. |
| `NGINX_CONFIG` | Path to the file the panel may edit. The service needs permission to replace it in its directory. |
| `SYSTEM_HELPER_PIPE` | Windows only. The named pipe of the system helper, usually `\\.\pipe\plus-manager-system`. When set, the Web server, Firewall and Maintenance pages use IIS, Windows Firewall and the installer through the helper. |
| `NGINX_CONTROL_COMMAND` | A custom command receives `test` or `reload`. The defaults are `nginx -t` and `nginx -s reload`. |
| `FIREWALL_PROTECTED_PORTS` | List management ports separated by commas. Include the port you use for remote access. Invalid entries disable firewall commands. |
| `ASSET_ROOTS` | List comma-separated folders such as `Badges=/srv/badges,Audio=/srv/audio`. |
| `CLIENT_PATH` | Volt directory containing `themes/` and `plugins/`. |
| `CLIENT_UI_CONFIG` | Defaults to `ui-config.json` in the Volt directory. |
| `EMULATOR_PLUGINS_PATH` | Emulator plugin directory. Leave empty to disable server plugin uploads and deletions. |
| `NGINX_BACKUPS` and `PACKAGE_BACKUPS` | Private directories outside the web root and asset folders. The latter includes client settings backups. |

Grant plugin installation and web server management only to trusted administrators. Uploaded plugins can run code. Check the package limits in `.env.example`. The upload form accepts up to 256 MB including form data. The unpacked size and individual file limits apply separately.

## Publish a release

1. Set the new version in `Cargo.toml`.
2. Push a tag, for example `git tag v0.13.0 && git push origin v0.13.0`.

The **Release** workflow builds the Linux (x86_64 and aarch64) and Windows packages, starts each one and checks the login page. It then publishes the packages with a `SHA256SUMS` file on the GitHub release. Hotels get the new version with `sudo plusemu-update --update-manager` on Linux or `plusemu-update -UpdateManager` on Windows. No installer change is necessary.

To add packages to a release that already exists, run the **Release** workflow by hand and enter its tag.

## Development

Read [the project conventions](AGENTS.md) for framework guidance and verification commands. This application uses [Laravel for Rust](https://laravel.com/rust/docs) and the [MIT license](LICENSE.md).
