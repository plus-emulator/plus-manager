# Browse the hotel database

Open **Database** and choose **Browse** next to a table. **SQL query** accepts a single read-only query on one table. This example finds catalogue pages whose names start with Furni.

```sql
SELECT id, caption FROM catalog_pages WHERE caption LIKE 'Furni%' ORDER BY id LIMIT 20
```

- Select named columns or use `*` for all approved columns. Protected tables show their size and estimated row count only.
- Filter with up to eight conditions joined by `AND`. Use `=`, `!=`, `<`, `<=`, `>`, `>=`, `LIKE`, `IS NULL` or `IS NOT NULL`. Put text in single quotes. Use two single quotes for an apostrophe.
- Sort by one column with `ORDER BY` and optional `ASC` or `DESC`. `LIMIT` sets the page size from 1 to 50. Omit the final semicolon.
- The server builds a new statement and binds the filter values. It rejects joins, functions, subqueries, comments, multiple statements and writes. The browser allows 60 requests per minute and 1,000 per day per admin.

## Edit one display value

Include the primary key in the result. Choose the pencil next to a value, review the row key and both values, type the table and column name, and enter your current Manager password. Five failed confirmations block further attempts for 15 minutes.

Only fields marked with `+` in [the column list](../database/browser-columns.txt) can change. Edits require a complete numeric primary key, the original value and a matching database grant. Nulls, truncated values, occupied rooms and online users are protected. Tables with update triggers, automatic timestamp updates or cascading updates are read-only. The browser has no action to add, delete or bulk edit rows. Existing hotel editors and backup tools have their own permissions.

Manager checks the saved value before committing. A pending audit entry identifies the admin, field and row key. A second entry confirms the change. If only the pending entry appears, check the row before trying again. The audit log leaves out passwords, query text and cell values. Keep backups for recovery. A running emulator may cache data until you reload it.

## Set up the browser account

The existing `HOTEL_DATABASE_URL` controls hotel editors and table checks. Its limited grants can leave only six tables visible. Use a separate MariaDB account for the browser. The following steps assume a local hotel database named `plus`, one hotel per server and a fresh account. Run them from the Manager source directory as an administrator with full visibility of triggers and foreign keys.

1. Back up the database and Manager configuration. Confirm that `plus_browser` and the separate `plus_manager_guard` schema are unused.
2. Generate and review the grants. The script reads table and column names only. Check each update grant against the hotel schema.

```sh
umask 077
mariadb plus -NBe 'SELECT TABLE_NAME,COLUMN_NAME FROM information_schema.COLUMNS WHERE TABLE_SCHEMA=DATABASE()' |
  python3 scripts/browser-grants.py plus > browser.sql
less browser.sql
```

3. Create the local account with a new random password and apply the reviewed grants. Keep the password private.

```sh
password=$(openssl rand -hex 32)
printf "CREATE USER 'plus_browser'@'localhost' IDENTIFIED BY '%s' WITH MAX_USER_CONNECTIONS 3 MAX_STATEMENT_TIME 3;\n" "$password" | mariadb
mariadb < browser.sql
printf '\nBROWSER_DATABASE_URL=mysql://plus_browser:%s@127.0.0.1:3306/plus\n' "$password" >> .env
unset password
```

4. Keep a single `BROWSER_DATABASE_URL` entry in the service's private `.env`. Match the host, port and database in `HOTEL_DATABASE_URL`. Restart Manager and open **Database**. The account receives table metadata access through `REFERENCES`, column grants and read access to a guard view. The view checks for side effects without granting Manager trigger administration.
5. Give trusted staff `database.view` for the table list, add `database.browse` for queries, then add `database.edit` only for staff allowed to change values. `database.manage` still covers checks and statistics only.

For a read-only installation, remove the column-level `UPDATE` clauses before applying the grants. To disable the browser, remove its URL and restart Manager. Lock the dedicated account in MariaDB. Review and reconcile grants when the schema or the column list changes. New tables appear in the list but stay protected until reviewed.
