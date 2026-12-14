# Browse the hotel database

Open **Database** and choose **Browse** next to a table. Use **Data** to browse rows and **Structure** to search the columns in the result. Structure shows the MariaDB type, primary key, nullability, access, choices and limits. Manager reads the schema again when you load rows and when you save. A new column stays hidden until its access has been reviewed.

If you have query access, choose a filter column, comparison and value. Select a sort column and direction, then choose **Apply**. Use **Reset** to clear the filter and sorting. Choose **Edit SQL** for more conditions.

**SQL query** accepts one statement on one table. This example finds catalogue pages whose names start with Furni.

```sql
SELECT id, caption FROM catalog_pages WHERE caption LIKE 'Furni%' ORDER BY id LIMIT 20
```

- Select named columns or use `*` for all approved columns. Protected tables show their size and estimated row count only.
- Filter with up to eight conditions joined by `AND`. Use `=`, `!=`, `<`, `<=`, `>`, `>=`, `LIKE`, `IS NULL` or `IS NOT NULL`. Put text in single quotes. Use two single quotes for an apostrophe.
- Sort by one column with `ORDER BY` and optional `ASC` or `DESC`. `LIMIT` sets the page size from 1 to 50. A final semicolon is optional.
- The server builds a new statement and binds the filter values. It rejects joins, functions, subqueries, comments, multiple statements and bulk changes. The browser allows 60 requests per minute and 1,000 per day per admin.

## Review a change from SQL

You need query access and the matching create, edit or delete permission. **Run query** opens the same review you use for row actions. Manager reads the current values and asks for your password before saving. It never sends your SQL text to MariaDB.

- For `INSERT`, list the columns shown in **Create row** and provide one set of values.
- For `UPDATE`, assign literal values to editable columns. Use `NULL` only where **Structure** allows it.
- For `UPDATE` and `DELETE`, use `WHERE` with every primary key column exactly once. Join comparisons with `AND`. Check **Structure** for the key names. For example, `catalog_offer_products` uses both `offer_id` and `position`.

```sql
UPDATE catalog_offer_products SET amount = 2 WHERE offer_id = 5 AND position = 0
```

**Row actions** lists the tables that support creation and deletion. When reviewing a `DELETE`, choose **Do not show again on this browser** to skip the first warning for your account. You still need to review the row, type the confirmation and give your password.

## Edit a row

1. Choose **Browse** for all approved columns, or include the full primary key in your query.
2. Choose **Edit row**. A pencil opens the same form at that field. Use **Find a field** on wide tables. Changing the search keeps your edits.
3. Edit the values. Choose from the listed options for an enum. Check the character count or number range as you type. Use the undo arrow to reset one field. You can use **Set NULL** on eligible optional text fields and product references. This clears the stored value. Typing `NULL` saves four letters.
4. Choose **Review changes**. Check the row key and each before and after value. Choose **Back** to make corrections.
5. Enter your current Manager password once and choose **Save row**. Five failed password confirmations block further attempts for 15 minutes.

Manager saves the changed fields together. If a changed field no longer matches the original value or any new value fails validation, Manager saves none of the changes. Reload the row before retrying a conflict. Fields you left alone keep their latest values.

The `+` marks in [the column list](../database/browser-columns.txt) set the default MariaDB update grants. Manager uses the actual update grants for the displayed columns. A unique index does not prevent editing. MariaDB still requires unique values.

For `users`, staff with `database.edit` can change offline players' usernames, ranks and other profile fields. This includes changing a player's staff access. Give this permission only to trusted staff. Online rows show **Online** instead of **Edit row**. Manager checks the player's status again when saving. If the player logs in, wait for them to log out and refresh the table.

Edits require a complete numeric primary key, the original value and a matching database grant. Manager restricts changes to or from `NULL` even when MariaDB permits it. Check **Structure** for each field. Truncated values, occupied rooms and online users are protected. Wait until a player is offline and the room is empty before editing related records, including balances, items and bots. Tables with update triggers, automatic timestamp updates or cascading updates on mutable keys are read-only. The browser never accepts bulk changes. Existing hotel editors and backup tools have their own permissions.

Manager checks all saved values before committing. A pending audit entry identifies the admin, fields and row key. A second entry confirms the change. If only the pending entry appears, check the row before trying again. The audit log records the previous and new values for integer edits. It leaves out passwords, query text and text values. Keep backups for recovery. A running emulator may cache data until you reload it.

## Create or delete a row

Use **Row actions** to find supported tables. Open **Browse** and choose **Create row** or the delete button on one row. Review the values. Type the exact confirmation shown and enter your current Manager password.

Deletion is permanent. The confirmation includes the table and every primary key value. Manager checks every column against the reviewed row inside the transaction. If a value changed, reload and review the row again. A partial result, a truncated value or a table with incoming foreign keys or triggers cannot be used for deletion.

Only these tables have a [row policy](../database/browser-rows.json). Database grants and the schema must also match.

- `bots_speech`
- `catalog_page_images`
- `catalog_page_texts`
- `items_youtube`
- `website_ads`
- `website_rules`

## Assign staff permissions

Start with `database.view`. Add only the actions each person needs. Super admins have all permissions.

| Permission | Action | Also requires |
| --- | --- | --- |
| `database.view` | List tables and sizes | None |
| `database.browse` | Browse approved rows | View |
| `database.query` | Run SELECT and preview permitted row changes | View and browse |
| `database.create` | Add one approved row | View and browse |
| `database.edit` | Change approved fields in one row, including prices and balances | View and browse |
| `database.delete` | Permanently delete one approved row | View and browse |
| `database.manage` | Check supported tables | View |
| `database.analyze` | Refresh statistics | View |

When upgrading from `v0.2.0`, assign `database.query` and `database.analyze` explicitly to staff who still need those actions. Existing staff roles receive no new permissions automatically.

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
5. Assign the permissions above. Keep the browser account separate from the hotel editor account.

For a read-only installation, remove the column-level `UPDATE` clauses before applying the grants. To disable the browser, remove its URL and restart Manager. Lock the dedicated account in MariaDB. Review and reconcile grants when the schema or the column list changes. New tables appear in the list but stay protected until reviewed.

## Enable row creation and deletion

For a new installation, finish the base setup first. On an existing `v0.2.0` installation, keep the same account and run only this additional step. Back up the hotel first. Run the following commands once as a database administrator who can see all triggers and foreign keys.

```sh
umask 077
mariadb plus -NBe 'SELECT TABLE_NAME,COLUMN_NAME FROM information_schema.COLUMNS WHERE TABLE_SCHEMA=DATABASE()' |
  python3 scripts/browser-grants.py plus --row-actions > rows.sql
less rows.sql
```

Check the output before applying it. This adds a guard view and grants the browser account permission to insert and delete rows on the listed tables. It also enables reading and editing the listed content fields. Remove the entire grant line for any table you want to exclude. Database grants cover the whole account, while Manager checks each admin's role.

```sh
mariadb < rows.sql
```

Open **Database** and choose **Row actions**. Check the available controls under **Browse**. To turn off creation and deletion for one table, revoke its added insert and delete privileges and remove the corresponding staff permissions as needed.

## Upgrade edit access from version 0.3

Back up both databases. Review who has `database.edit` before applying these grants. This permission now covers gameplay values, balances and catalogue prices. Restrict it to trusted administrators. The editor checks the stored format and the database constraints. Check game-specific limits before saving.

For an existing local browser account, generate the additional grants and the updated guard view. Replace `plus` with the hotel database name.

```sh
umask 077
mariadb plus -NBe 'SELECT TABLE_NAME,COLUMN_NAME FROM information_schema.COLUMNS WHERE TABLE_SCHEMA=DATABASE()' |
  python3 scripts/browser-grants.py plus --upgrade-edits > edits.sql
less edits.sql
```

Check each column and the target account. Run `mariadb < edits.sql` as a database administrator after review. This adds update grants and keeps existing permissions. It does not enable row creation or deletion.

The editor needs the complete numeric primary key. Use **Browse** to include all available fields. The editor skips generated values, protected nulls, truncated values and primary keys. The two keys in `catalog_offer_products` are the exception.

## Edit catalogue products

Open **Database**, browse `catalog_offer_products` and choose **Edit row**. The stock schema has 11 fields, including `extra_param`. Changing `product_type` clears the other references. Enter the matching value and check the changes before saving. For example, changing furniture to an effect clears `furniture_id` and needs an `effect_id`. Builders Club products use no reference. Manager checks database references. Check pet types and effect IDs against the client assets.

Disable the affected offers before changing `offer_id` or `position`. Pick an existing offer and an unused position. Keep at least one product in each offer. A bundle needs furniture and can also include badges. Manager blocks changes to limited products and blocks moves if another table references the product or it has triggers. Reload the catalogue after saving.

For an existing browser account with both guard views, you can grant only the extra product permissions. Replace the database name and account host as needed. If `plus_manager_guard.row_tables` is missing, use the upgrade steps above instead.

```sql
GRANT SELECT (extra_param), UPDATE (offer_id, position, product_type, extra_param)
ON plus.catalog_offer_products TO 'plus_browser'@'localhost';
```
