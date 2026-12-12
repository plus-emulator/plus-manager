# Enable hotel maintenance

Use **Server > Maintenance** on a dedicated Linux hotel installed with the PlusEMU installer. The helper needs systemd, Python 3, sudo, MariaDB and the installer's standard paths. It runs one job at a time. The job continues after you leave the page or restart Manager.

## Connect the installer

Use a separate Linux account for Manager. Replace `plus-manager` below with its account name. Keep the helper, installer commands, backup directory and sudo rules under root ownership. Never give the panel access to a shell, unrestricted sudo, or the database backup files.

1. Check that the installer commands exist and only root can change them.

   ```sh
   sudo ls -l /usr/local/sbin/plusemu-update /usr/local/sbin/plusemu-backup
   ```

2. From the Manager project directory, install the helper.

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
6. Grant `maintenance.view` to see the page. Grant `updates.manage` to check, install or roll back updates. Grant `backups.create` to make backups. Reserve `backups.restore` for trusted owners.

## Make a backup

Choose **Back up now**. Wait for **Completed** and check that the new entry says **Database and assets**. The installer stores the latest seven backups under `/var/backups/plusemu/nightly`. Manual and automatic backups share this limit. Copy important backups off the server.

Manager runs `plusemu-backup` and adds `manager-assets.zip` to that backup. The archive includes the `.hab` files in `hotel-files/assets/figure` and `hotel-files/assets/furniture`, the game data files `FigureData.json`, `FigureMap.json`, `FurnitureData.json`, and `emulator/Config/figuredata.xml`. Scheduled backups keep the installer's usual contents. Back up the Manager database and application key separately.

## Update the hotel

Use **Check for updates** first. The installer fetches its current script from GitHub. Schedule downtime and stop other changes to the hotel before you proceed. Manager makes a backup before **Install updates** or **Roll back**. Each action needs a confirmation word.

Updates may replace game data for custom items. Check custom clothing and furniture after each update. **Roll back** uses the latest installer snapshot and replaces the database. Players lose progress since that snapshot.

## Recover a backup

Choose a backup by its UTC time. Pause writes to the hotel first, including website registrations, remote database connections and changes in Manager. Manager pauses the running emulator and Atom Rust services and makes a safety backup before recovery.

- **Restore database** replaces the `plus` database, including players, rooms and the catalogue. Choose a backup compatible with your current emulator.
- **Restore assets** replaces matching files and restores saved clothing and furniture data. It leaves newer files on disk. Use a matching database backup if item IDs have changed.

Manager tries to recover the previous state if the import fails. If recovery and the fallback both fail, the services stay stopped. If a job fails or stops unexpectedly, inspect the backups and the hotel before starting another job. Check the service log with `sudo journalctl -u plus-manager-maintenance.service`. The installer records updates in `/var/log/plusemu-update.log`.
