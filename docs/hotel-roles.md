# Hotel roles

Open **Hotel roles** to decide what players can do in the hotel. This page changes the roles of the emulator, not the roles of panel admins. Panel admins are on the **Roles** page.

## What you can do

- Add a role with a slug, a name, a weight and a security level from 1 to 7. A higher weight ranks higher. The slug cannot change later, because catalogue pages and navigator searches use it.
- Change the name, description, weight, security level, badge code and the staff and hidden marks of a role.
- Give or remove permissions. The list shows every permission the emulator knows, grouped by category, with a search.
- Set numbers, for example how many respects a player can give each day. A player gets the highest number of all their roles. Leave a field empty to use the hotel default.
- Delete a role. Players with the role lose it.

Every player holds the `default` role. A permission on `default` works for every player. You cannot delete `default`.

Manager refuses to delete a role when a catalogue page, a navigator category or a room model needs it. Choose another role for them first.

## Safety rules

- Every change asks for your current password. The audit log records each change with the added and removed permissions and the changed numbers.
- Manager gives only permissions that the emulator lists in `acl_permissions`. The emulator writes this list when it starts and when the ranks reload.
- A pattern such as `*` or `room.*` gives every matching permission, also permissions that plugins add later. Only a super admin can add or remove a pattern.
- Some roles hold keys that the emulator does not use anymore, for example from a removed plugin. Manager keeps them until you remove them.
- If someone else changed the same role in the meantime, Manager refuses the save. Refresh the page and try again.

Players get the changes when the ranks reload. Manager reloads them for you if you have the `emulator.reload` permission. Otherwise, reload **Ranks and permissions** on the **Emulator** page.

## Permissions in the panel

- `hotel_roles.view` shows the page.
- `hotel_roles.manage` lets an admin add, change and delete roles. A role can give players staff powers in the hotel, so give this permission only to trusted admins.

## Database grants

The Manager database account needs these grants. Replace `'manager'@'127.0.0.1'` with the account in `HOTEL_DATABASE_URL`.

```sql
GRANT SELECT, INSERT, UPDATE (name, description, weight, security_level, badge_code, is_staff, is_hidden), DELETE ON plus.roles TO 'manager'@'127.0.0.1';
GRANT SELECT, INSERT, DELETE ON plus.role_permissions TO 'manager'@'127.0.0.1';
GRANT SELECT, INSERT, UPDATE (value), DELETE ON plus.role_limits TO 'manager'@'127.0.0.1';
GRANT SELECT ON plus.acl_permissions TO 'manager'@'127.0.0.1';
GRANT SELECT (role_id) ON plus.user_roles TO 'manager'@'127.0.0.1';
GRANT SELECT (required_permission) ON plus.catalog_pages TO 'manager'@'127.0.0.1';
GRANT SELECT (required_permission) ON plus.navigator_categories TO 'manager'@'127.0.0.1';
GRANT SELECT (required_permission) ON plus.room_models TO 'manager'@'127.0.0.1';
```

Deleting a role also removes its rows in `role_permissions`, `role_limits` and `user_roles` through the foreign keys of the emulator schema. That needs no extra grant.
