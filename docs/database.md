# Browse the hotel database

Open **Database** and choose **Browse** next to a table. Use **Data** to browse rows and **Structure** to search the columns in the result. Structure shows the MariaDB type, primary key, nullability, access, choices and limits. Manager reads the schema again when you load rows and when you save. It shows every column the browser account can read, except the login tickets `auth_ticket` and `auth_ticket_session` in `users`. Anyone who knows a login ticket can sign in to the hotel as that player, so Manager never shows, filters, sorts or changes them. A new table or column appears as soon as it exists.

Choose a column name in the table header to sort by that column. Choose it again to reverse the order. An arrow marks the sorted column. Sorting covers the whole table, and the page changes keep it.

If you have query access, choose a filter column, comparison and value, then choose **Apply**. Use **Reset** to clear the filter and the sorting. Choose **Edit SQL** for more conditions.

**SQL query** accepts one statement on one table. This example finds catalogue pages whose names start with Furni.

```sql
SELECT id, caption FROM catalog_pages WHERE caption LIKE 'Furni%' ORDER BY id LIMIT 20
```

- Select named columns or use `*` for every column. A table the browser account cannot read shows its size and estimated row count only.
- Filter with up to eight conditions joined by `AND`. Use `=`, `!=`, `<`, `<=`, `>`, `>=`, `LIKE`, `IS NULL` or `IS NOT NULL`. Put text in single quotes. Use two single quotes for an apostrophe.
- Sort by one column with `ORDER BY` and optional `ASC` or `DESC`. `LIMIT` sets the page size from 1 to 50. A final semicolon is optional.
- The server builds a new statement and binds the filter values. It rejects joins, functions, subqueries, comments, multiple statements and bulk changes. The browser allows 60 requests per minute and 1,000 per day per admin.

## Review a change from SQL

You need query access and the matching create, edit or delete permission. **Run query** opens the same review you use for row actions. Manager reads the current values and asks for your password before saving. It never sends your SQL text to MariaDB.

- For `INSERT`, list the columns shown in **Create row** and provide one set of values.
- For `UPDATE`, assign literal values to editable columns. Use `NULL` only for a column that MariaDB allows to be NULL.
- For `UPDATE` and `DELETE`, use `WHERE` with every primary key column exactly once. Join comparisons with `AND`. Check **Structure** for the key names. For example, `catalog_offer_products` uses both `offer_id` and `position`.

```sql
UPDATE catalog_offer_products SET amount = 2 WHERE offer_id = 5 AND position = 0
```

**Row actions** lists the tables that support creation and deletion. When reviewing a `DELETE`, choose **Do not show again on this browser** to skip the first warning for your account. You still need to review the row, type the confirmation and give your password.

## Edit a row

1. Choose **Browse**, or include the full primary key in your query.
2. Choose **Edit row**, or double-click a value to open the form at that field. Manager loads the complete row. This includes long values and the columns your query left out. Use **Find a field** on wide tables. Changing the search keeps your edits.
3. Edit the values. The form lists every column, including the primary key. Choose from the listed options for an enum. Check the character count or number range as you type. Use the undo arrow to reset one field. Use **Set NULL** on a column that MariaDB allows to be NULL. This clears the stored value. Typing `NULL` saves four letters. Enter binary values as hex digits, two for each byte.
4. Choose **Review changes**. Check the row key and each before and after value. Choose **Back** to make corrections.
5. Enter your current Manager password once and choose **Save row**. Five failed password confirmations block further attempts for 15 minutes.

Manager saves the changed fields together. If a changed field no longer matches the original value or MariaDB rejects a new value, Manager saves none of the changes and shows the reason from MariaDB. Reload the row before retrying a conflict. Fields you left alone keep their latest values.

Manager follows the MariaDB grants of the browser account. You can edit a column when the account has `UPDATE` on it. Only two kinds of column are read-only in the form. MariaDB computes generated columns itself. Manager cannot write `bit`, `vector` and geometry types.

Text can contain any characters, including HTML, line breaks and spaces at either end. Manager stores the text exactly as you enter it. Each line keeps the line ending it had before your edit. MariaDB still applies its own rules. These include unique indexes, foreign keys, triggers and automatic timestamps.

Edits need the complete primary key and the original value. A key can be a number, text, a date or binary data. Manager matches key values exactly, so `1` and `001` are different rows. You can change a key value. Check the tables that refer to it first, because Manager does not update them. The form loads values of up to 65,535 characters. Change longer values with a database client.

For `users`, staff with `database.edit` can change offline players' usernames, ranks, password hashes and every other field. This includes changing a player's staff access. Give this permission only to trusted staff. Online rows show **Online** instead of **Edit row**. Manager checks the player's status again when saving. If the player logs in, wait for them to log out and refresh the table.

Occupied rooms and online users are protected, because the emulator keeps their data in memory. Manager refuses a change to a row while the player in its `user_id` column is online or the room in its `room_id` column has players in it. The same rule applies when you move a row to another player, room, item or bot. It also covers rows that belong to an item or a bot, such as wired settings, presents and bot speech. Other tables have no such check. The browser never accepts bulk changes.

Some keys are linked to other tables with `ON UPDATE CASCADE`, for example `catalog_offers.id`. When you change such a key, MariaDB also changes the linked rows. The editor names the linked columns before you save. Manager applies the player and room check to the linked rows too, and the audit log records how many linked rows changed. Existing hotel editors and backup tools have their own permissions.

Manager checks all saved values before committing. A pending audit entry identifies the admin, fields and row key. A second entry confirms the change. If only the pending entry appears, check the row before trying again. The audit log records the previous and new values for integer edits. It leaves out passwords, query text and text values. It names the row by its key. A text key is cut to its first 16 characters. Keep backups for recovery. A running emulator may cache data until you reload it.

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

Staff with `database.browse` can read every column. This includes password hashes, email addresses and IP addresses in `users`. Login tickets stay hidden. Staff with `database.edit` can change them. To hide a table or column from all staff, grant the browser account narrower MariaDB rights.

| Permission | Action | Also requires |
| --- | --- | --- |
| `database.view` | List tables and sizes | None |
| `database.browse` | Read every column of every table | View |
| `database.query` | Run SELECT and preview permitted row changes | View and browse |
| `database.create` | Add one row to a table with row actions | View and browse |
| `database.edit` | Change any field in one row, including keys, password hashes, prices and balances | View and browse |
| `database.delete` | Permanently delete one row from a table with row actions | View and browse |
| `database.manage` | Check supported tables | View |
| `database.analyze` | Refresh statistics | View |

When upgrading from `v0.2.0`, assign `database.query` and `database.analyze` explicitly to staff who still need those actions. Existing staff roles receive no new permissions automatically.

## Set up the browser account

The existing `HOTEL_DATABASE_URL` controls hotel editors and table checks. Its limited grants can leave only six tables visible. Use a separate MariaDB account for the browser. The following steps assume a local hotel database named `plus`, one hotel per server and a fresh account. Run them from the Manager source directory or the unpacked release package as an administrator with full visibility of triggers and foreign keys.

1. Back up the database and Manager configuration. Confirm that `plus_browser` and the separate `plus_manager_guard` schema are unused.
2. Generate and review the grants. The script reads table and column names only. It lets the account read and update every table in the hotel database.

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

4. Keep a single `BROWSER_DATABASE_URL` entry in the service's private `.env`. Match the host, port and database in `HOTEL_DATABASE_URL`. Restart Manager and open **Database**. The account can read and update rows. It cannot insert or delete rows, and it cannot change the schema. It can also read a guard view. The view tells Manager which tables are safe for row creation and deletion. Manager gives this check up to 30 seconds, so it also works on slow servers. Page loads reuse the answer for up to one minute. Creating or deleting a row always checks again.
5. Assign the permissions above. Keep the browser account separate from the hotel editor account.

For a read-only installation, change `GRANT SELECT, UPDATE` to `GRANT SELECT` before applying the grants. To hide a table or column, replace the database-wide grant with table or column grants. Manager shows and edits only what the account can reach. To disable the browser, remove its URL and restart Manager. Lock the dedicated account in MariaDB.

## Enable row creation and deletion

For a new installation, finish the base setup first. On an existing `v0.2.0` installation, keep the same account and run only this additional step. Back up the hotel first. Run the following commands once as a database administrator who can see all triggers and foreign keys.

```sh
umask 077
mariadb plus -NBe 'SELECT TABLE_NAME,COLUMN_NAME FROM information_schema.COLUMNS WHERE TABLE_SCHEMA=DATABASE()' |
  python3 scripts/browser-grants.py plus --row-actions > rows.sql
less rows.sql
```

Check the output before applying it. This grants the browser account permission to insert and delete rows on the listed tables. It does not change which columns the account can read or update. Remove the entire grant line for any table you want to exclude. Database grants cover the whole account, while Manager checks each admin's role.

```sh
mariadb < rows.sql
```

Open **Database** and choose **Row actions**. Check the available controls under **Browse**. To turn off creation and deletion for one table, revoke its added insert and delete privileges and remove the corresponding staff permissions as needed.

## Upgrade an account with column grants

Earlier versions gave the browser account a reviewed list of columns. Manager then showed and edited only those columns. To open every column, back up both databases and run this statement as a database administrator. Replace the database name and the account host as needed.

```sql
GRANT SELECT, UPDATE ON `plus`.* TO 'plus_browser'@'localhost';
```

Review who has `database.browse` and `database.edit` first. These permissions now cover every column of every table. The old column grants stay in place and do no harm. Manager no longer uses the view `plus_manager_guard.editable_tables`. You can drop it.

## Edit catalogue products

Open **Database**, browse `catalog_offer_products` and choose **Edit row**. The stock schema has 11 fields, including `extra_param`. Changing `product_type` clears the other references. Enter the matching value and check the changes before saving. For example, changing furniture to an effect clears `furniture_id` and needs an `effect_id`. Builders Club products use no reference. Manager checks database references. Check pet types and effect IDs against the client assets.

Disable the affected offers before changing `offer_id` or `position`. Pick an existing offer and an unused position. Keep at least one product in each offer. A bundle needs furniture and can also include badges. Manager blocks changes to limited products. Reload the catalogue after saving.
