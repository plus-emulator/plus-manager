# Hotel maintenance and backups

## Connect Cloudflare R2

Open **Server > R2 backups** to see archives uploaded by Linux or Windows hotels. Manager 0.9.0 and later can use the private bucket key from installer 2.13.0 on the same server. The installer asks before linking the panel. The key can read all saved passwords in backups, write objects and delete unlocked backups. Choose **yes** only if you trust the Manager service. This page works even if local maintenance is off. Choose **Recovery steps** to copy a backup to the hotel server. You need the `backups.restore` permission. Retrieving the files does not replace the live database. On a hotel with local maintenance, choose **Restore** instead. See [Restore an R2 backup](#restore-an-r2-backup).

### Connect a separate Manager host

1. If your hotel already uploads to R2, use the bucket named in the installer's output or the first line of its private `r2.conf` file. Otherwise run `sudo plusemu-update --setup-backups` on Linux or `plusemu-update -SetupBackups` in Administrator PowerShell. Choose **yes** and paste the temporary Cloudflare setup token. The installer creates the bucket and locks backups for seven days.
2. Keep the installer’s bucket token active. For a manually configured bucket, [set a seven-day bucket lock](https://developers.cloudflare.com/r2/buckets/bucket-locks/) on `plusemu/` to protect objects outside Manager too.
3. On the Manager host, install [rclone](https://developers.cloudflare.com/r2/examples/rclone/) on the service's search path. Create separate keys for the same bucket. Use **Object Read only** for listing or **Object Read & Write** to allow deletion. Give only the Manager account access to its configuration file. Keep the installer's keys private.
4. Save the following in `/etc/plus-manager/r2.conf` with mode `0600`. Replace the three placeholders.

   ```ini
   [r2]
   type = s3
   provider = Cloudflare
   endpoint = https://ACCOUNT_ID.r2.cloudflarestorage.com
   region = auto
   no_check_bucket = true
   access_key_id = ACCESS_KEY_ID
   secret_access_key = SECRET_ACCESS_KEY
   ```

5. Set `R2_CONFIG=/etc/plus-manager/r2.conf` and `R2_BUCKET=your-bucket-name` in Manager's environment. Restart Manager. Grant `maintenance.view` to list backups and `backups.delete` to trusted staff who may also delete them.

Manager lists timestamped installer archives under `plusemu/`. It checks the upload time from storage again before deleting a backup. A backup must be at least 168 hours old. Deletion affects only the R2 copy and appears in the audit log. Use the command shown in Manager on the original installer host. On a custom server, use your own rclone paths. Set `R2_RCLONE` if rclone is outside the service search path. Set `R2_NIGHTLY=true` only for older hosts that also store three separate files in each `nightly/<time>/` folder and provide the `plusemu-recover` command. These older folders are read only.

## Enable local maintenance

Use **Server > Maintenance** on a dedicated Linux hotel installed with the PlusEMU installer. The helper needs systemd, Python 3.9 or newer, sudo, MariaDB, and the installer's standard paths. It runs one job at a time. The job continues after you leave the page or restart Manager.

## Connect the installer

Use a separate Linux account for Manager. Replace `plus-manager` below with its account name. Keep the helper, installer commands, backup directory and sudo rules under root ownership. Never give the panel access to a shell, unrestricted sudo, or the database backup files.

1. Check the Python version and file permissions.

   - Root must own the installer commands, `/etc/plusemu/hotel.env`, and their parent directories. This also applies to `/etc/plusemu/versions.env` if it exists. Only root may write to these paths. Make sure the group cannot write to `/usr/local`.
   - Root must own `/var/backups/plusemu`, its `nightly` folder, and each backup folder. Use mode `0700` for these folders.

   ```sh
   /usr/bin/python3 --version
   sudo ls -ld /usr/local /usr/local/sbin /etc/plusemu
   sudo ls -l /usr/local/sbin/plusemu-update /usr/local/sbin/plusemu-backup
   sudo ls -l /etc/plusemu
   sudo find /var/backups/plusemu -maxdepth 2 -type d -printf '%u %m %p\n'
   ```

2. From the Manager source directory or the unpacked release package, install the helper. Each release package has `scripts/maintenance.py`.

   ```sh
   sudo install -o root -g root -m 0700 scripts/maintenance.py /usr/local/sbin/plus-manager-maintenance
   sudo visudo -f /etc/sudoers.d/plus-manager-maintenance
   ```

3. Allow only these two commands. The helper checks each action and backup ID. The worker runs under systemd.

   ```text
   plus-manager ALL=(root) NOPASSWD: /usr/local/sbin/plus-manager-maintenance status, /usr/local/sbin/plus-manager-maintenance start *
   ```

4. Verify access. This command prints a list of backups and the latest job.

   ```sh
   sudo -u plus-manager sudo -n /usr/local/sbin/plus-manager-maintenance status
   ```

5. Set `MAINTENANCE_ENABLED=true` in the panel environment and restart Manager.
6. Grant `maintenance.view` to see the page. Grant `updates.manage` to check for and install updates. Grant `backups.create` to make backups. Reserve `backups.restore` for trusted owners.

Before an update, a backup that includes files, or a restore, the helper waits up to three seconds for exclusive access to `/var/www/hotel/hotel-files`. If another job still holds the folder lock, the operation fails. Wait for that job to finish before you retry.

## Make a backup

Choose **Back up now**. Select what to save, then confirm. Each choice applies once.

- **All** saves the database and files together. This is the default.
- **Database only** saves the hotel database in `database.sql.gz`.
- **Files only** saves hotel files, settings and `manager-assets.zip`. Keep these archives private. Settings can contain passwords.

Manager shows the backup type and offers only the restore actions that apply. **Restore assets** restores the ZIP. Restore other files on the server. With R2 enabled, the installer uploads your selection immediately. If the upload fails, Manager reports that the local copy is still available. Partial R2 archives end in `-database.tar` or `-files.tar`.

The installer still runs every six hours and keeps at least seven days of backups under `/var/backups/plusemu/nightly`. It always keeps the latest seven copies. Manual and automatic backups share this policy. Scheduled backups omit the ZIP.

On an existing Linux installation, refresh both commands. Run `sudo bash install.sh --setup-backups` from the updated installer directory and choose **keep** for your existing bucket. From the updated Manager directory, run `sudo install -o root -g root -m 0700 scripts/maintenance.py /usr/local/sbin/plus-manager-maintenance`. Older commands keep the ZIP only on the server.

The ZIP includes these files under `/var/www/hotel`.

- Clothing and furniture bundles with the `.hab` extension in `hotel-files/assets/figure` and `hotel-files/assets/furniture`
- Furniture icons with the `.png` extension in `hotel-files/c_images/hof_furni/icons` if the folder exists
- `FigureData.json`, `FigureMap.json`, and `FurnitureData.json` in `hotel-files/gamedata`
- `emulator/Config/figuredata.xml`

Back up the Manager database and application key separately.

## Update the hotel

Use **Check for updates** first. The installer fetches its current script from GitHub. Schedule downtime and stop other changes to the hotel before you proceed. Choose **Install updates** and enter the confirmation word. Manager makes a backup before the update starts.

Manager disables rollback because the installer ignores `PLUSEMU_ROLLBACK_SNAPSHOT`. It could restore a different snapshot and replace player data. Database and asset backups remain available for recovery. They do not restore the previous emulator version.

Updates may replace game data for custom items. Check custom clothing and furniture after each update.

## Recover a backup

Choose a backup by its UTC time. Pause writes to the hotel first, including website registrations, remote database connections and changes in Manager. Manager pauses the running emulator and Atom Rust services and makes a safety backup before recovery.

- **Restore database** replaces the `plus` database, including players, rooms and the catalogue. Choose a backup compatible with your current emulator.
- **Restore assets** replaces matching files and restores saved clothing and furniture data. It keeps files that are missing from the archive. Use a matching database backup if item IDs have changed.

Database recovery uses the installer's local `hotel` account. It recreates the six standard recycler triggers under that account. Manager checks both backups for unsupported explicit owners before replacing the database. If you have custom triggers, views or routines with a `DEFINER`, plan a manual recovery with your database administrator.

Before you restore assets, check that each folder in the archive exists on the server, including the icons folder if the backup contains icons. Manager keeps the owner, group, and read and write permissions of existing files. It drops execute and special permission bits. New files inherit the folder's owner and group and use mode `0644`.

Manager tries to recover the previous state if the import fails. If recovery and the fallback both fail, the services stay stopped. If a job fails or stops unexpectedly, inspect the backups and the hotel before starting another job. Check the service log with `sudo journalctl -u plus-manager-maintenance.service`. The installer records updates in `/var/log/plusemu-update.log`.

## Restore an R2 backup

Open **Server > R2 backups** and choose **Restore** next to an archive. Manager shows this button when all of these are true.

- Local maintenance is enabled on the hotel server.
- The installer connected R2 on that server. Both `/etc/plusemu/r2.conf` and `/usr/local/lib/plusemu/rclone` exist.
- Manager lists the same bucket that the first line of `/etc/plusemu/r2.conf` names.
- The maintenance helper comes from this Manager version. To refresh it, run `sudo install -o root -g root -m 0700 scripts/maintenance.py /usr/local/sbin/plus-manager-maintenance` from the updated Manager directory.
- You have the `backups.restore` permission.

Manager also refuses a restore request when one of these is not true.

Choose what to restore, then type `RESTORE`.

- **Database** replaces the `plus` database with `database.sql.gz` from the archive.
- **Assets** replaces the files saved in `manager-assets.zip`.

A full backup lets you choose one part or both. An archive that ends in `-database.tar` or `-files.tar` offers only its own part. Scheduled backups hold no ZIP. If the archive does not hold a part you chose, Manager changes nothing and reports this under **Server > Maintenance**.

The helper works in this order.

1. It checks the free disk space. The download needs twice the archive size plus 2 GB. The safety backup in step 4 needs its own space on top. An asset restore also needs room for the files that grow, plus the largest file, plus 2 GB.
2. It downloads the archive with the installer's root R2 key into a private folder under `/var/backups/plusemu`.
3. It accepts only an installer archive that holds plain files named `database.sql.gz`, `hotel.tar.gz`, `settings.tar.gz` or `manager-assets.zip`. It unpacks only the parts you chose and checks them.
4. It pauses the hotel services, makes a safety backup and replaces the chosen data. The rules in [Recover a backup](#recover-a-backup) apply.
5. If a step fails, it puts the safety copy back and starts the services again. Asset files that exist only in the archive stay on the server. The safety copy cannot remove them.

Follow the job under **Server > Maintenance**. You can leave the page while it runs. Manager does not restore `hotel.tar.gz` or `settings.tar.gz`. Restore those files on the server. Windows archives and the older three-file nightly folders still show **Recovery steps**.

A restore loads data from the bucket. Anyone who can write to the bucket and start a restore can replace the hotel database. Keep the bucket keys private and reserve `backups.restore` for trusted owners.

## Windows

On Windows, Manager runs maintenance through the system helper. See the Windows Server section in the README for the setup. The helper offers these actions:

- **Check for updates** runs `plusemu-update.ps1 -Check`.
- **Install updates** runs `plusemu-update.ps1 -Yes`. The installer saves its own snapshot first.
- **Back up now** runs `plusemu-backup.ps1`, the same backup as the scheduled task.

The page lists the backups in `C:\ProgramData\PlusEMU\backups\nightly`. The panel cannot restore them on Windows. To undo an update, run `plusemu-update -Rollback` in PowerShell as Administrator.
