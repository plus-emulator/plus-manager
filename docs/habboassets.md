# Import furniture from HabboAssets

Use **Furniture > HabboAssets** to browse recent items. You can try the public feed without a key. To search the full furniture archive, create a free API token. [Clothing](clothing.md) uses public endpoints and separate files.

Back up the hotel database and asset folders together before importing. Only use assets you have permission to publish.

## Connect Manager to PlusEMU

1. Set these values in Manager's private `.env` file. Replace the sample database credentials, database name and paths. Keep `DATABASE_URL` pointed at Manager's SQLite database.

   ```dotenv
   HOTEL_DATABASE_URL=mysql://manager:REPLACE_ME@127.0.0.1:3306/plus
   HOTEL_FILES_PATH=/var/www/hotel/hotel-files
   HAB_CONVERTER=/usr/local/bin/hab-converter
   ```

   For catalogue previews, set `Catalogue images` and `Furniture` in `ASSET_ROOTS`. Manager reads page icons and headers from the first folder and furniture icons from the `icons` subfolder of the second. You can add `Catalogue icons=/srv/manager/catalogue-icons` for missing files. Keep the extra PNG icons and GIF headers directly in that folder.

   Add `Badges=/srv/hotel-files/c_images/album1584` to `ASSET_ROOTS` using your badge folder. Manager looks for the exact badge code with a `.gif` or `.png` extension. For missing artwork, put a copy in the `badges` subfolder under `Catalogue icons`, such as `/srv/manager/catalogue-icons/badges/WP010.gif`. A badge without artwork still shows its code. Catalogue search accepts badge codes.

2. Use a dedicated account for the PlusEMU database. Encode special characters in the connection URL. For a remote server, use a hostname that matches its trusted TLS certificate. Grant only the permissions you need.

   | Feature | MariaDB permissions |
   | --- | --- |
   | Furniture | `SELECT` on `furniture` to browse, `INSERT` to import and `UPDATE` to edit |
   | Browse the catalogue | `SELECT` on `furniture`, `catalog_pages`, `catalog_page_images`, `catalog_page_texts`, `catalog_offers`, `catalog_page_offers` and `catalog_offer_products` |
   | Create catalogue pages, offers and bundles | `INSERT` on `catalog_pages`, `catalog_offers`, `catalog_page_offers` and `catalog_offer_products` |
   | Edit or move pages and offers | `UPDATE` on `catalog_pages` and `catalog_offers`, plus `UPDATE` on the `page_id` and `position` columns of `catalog_page_offers` |
   | Set catalogue page access | `UPDATE (required_permission)` on `catalog_pages`, `SELECT (id, slug, name, weight)` on `roles` and `SELECT (role_id, permission_key)` on `role_permissions` |
   | Edit page artwork and availability | `UPDATE` on `catalog_pages.icon` and `catalog_pages.enabled`, plus `INSERT`, `UPDATE (image)` and `DELETE` on `catalog_page_images` |
   | Remove offers from a page or delete empty pages | `DELETE` on `catalog_page_offers` and `catalog_pages` |
   | Hotel settings | `SELECT` on `server_settings` to read and `UPDATE` to edit |
   | Database checks | `SELECT` for `CHECK TABLE QUICK`. Add `INSERT` for `ANALYZE TABLE`. These checks cover `catalog_pages`, `catalog_offers`, `furniture` and `server_settings`. |

3. Check that the Manager service account can write to `assets/furniture` and `c_images/hof_furni/icons` under `HOTEL_FILES_PATH`. Use real directories. Manager refuses to overwrite an existing bundle or icon.
4. Download the Linux build for your processor from the [hab-converter releases](https://github.com/plus-emulator/hab-converter/releases). Check the file against the release's `SHA256SUMS`. For Linux on x86-64, run the following in the download directory.

   ```sh
   sha256sum --check --ignore-missing SHA256SUMS
   sudo install -o root -g root -m 0755 hab-converter-linux-amd64 /usr/local/bin/hab-converter
   ```

   Only install the executable if its checksum passed. Manager uses it for HabboAssets and manual `.nitro` uploads. You can upload a matching `.hab` bundle without it.

5. Restart Manager. Under **Roles**, grant `furniture.view` to browse and `furniture.manage` to import or edit. Give catalogue editors both `catalogue.view` and `catalogue.manage`.

## Preview an asset

Select an icon in **Furniture**, **Clothing** or **Assets**. Choose **1×** for the original size, **2×** or **4×** for a closer look, or **Fit** for a large image. Opening a preview leaves your import selection unchanged.

Manager uses local furniture icons when available. Your browser can request missing icons, clothing previews and full renders from HabboAssets using the item class, library name or set ID. These requests use no API token. The artwork comes from HabboAssets and can differ from a custom bundle. If the full render is missing, Manager keeps the available thumbnail.

In **Assets**, images open directly from the hotel. To preview `.hab` and `.nitro` bundles there, include the folders you want staff to browse in `ASSET_ROOTS`. For example, with the hotel path above, use the following setting.

```dotenv
ASSET_ROOTS="Furniture=/var/www/hotel/hotel-files/assets/furniture,Icons=/var/www/hotel/hotel-files/c_images/hof_furni/icons,Clothing=/var/www/hotel/hotel-files/assets/figure"
```

Only include folders that staff with `assets.view` should be able to download from. Staff with `assets.manage` can also change files in these folders.

## Get an API key

1. [Sign in to HabboAssets](https://www.habboassets.com/login) or choose **Create an account**.
2. Open **API tokens** in your account and create a token for Plus Manager. Copy the token into Manager's private `.env` file.

   ```dotenv
   HABBOASSETS_TOKEN=REPLACE_WITH_YOUR_TOKEN
   ```

3. Save the token alone. Manager adds the `Bearer` prefix. Keep the token out of Git, browser code, screenshots and logs. Restart Manager after changing it.
4. Open **Furniture > HabboAssets** and search for a known class outside the recent feed. If the search box says **Filter this feed**, check that the running service loaded the token. If access is denied, check the token in your account and replace it if needed.

See the [HabboAssets API v2 reference](https://www.habboassets.com/api) for authentication and request limits. If the service asks you to slow down, wait a minute before trying again.

## Import and sell an item

1. Select up to 25 new items that share the same placement. Choose **Sync selected**, review the class names, choose **Floor** or **Wall**, then choose **Import**. Try a smaller batch if the download exceeds the size limit.
2. Go to **Installed** and search by class. Choose **Edit** to set a display name, description, trading and gifting. New items start with trading and gifting off. The import assigns new sprite IDs and standard behaviour. It does not install custom interaction logic.
3. Copy the furniture ID shown beside the name. The sprite ID is a different number.
4. In **Catalogue**, select a page and choose **Add offer**. Enter the furniture ID, quantity and price. Set **Available to buy** to **Yes** when ready. Save and check the offer. If an offer appears on several pages, editing its price affects all of them.
5. Follow the saved message. If Manager could not reload the emulator, ask someone with `emulator.reload` to reload **Furniture** and **Catalog** from **Emulator**. Check **Audit log** and confirm the item appears in the game client.

## Check a development installation

Use MariaDB 11.8 with the [PlusEMU starter schema](https://github.com/plus-emulator/PlusEMU/blob/cfae8f8e2dc8a689ffaaf3163767a9ec389f1564/Database/FreshInstall.sql). Manager sets MariaDB session timeouts. Its SQLite migrations only prepare the panel database.

To run the database checks locally, import the starter schema into a **disposable** database. The tests change settings, edit furniture and create offers. Never point them at a running hotel. Replace the sample connection details with those of your test database.

```sh
export TEST_HOTEL_DATABASE_URL='mysql://manager:REPLACE_ME@127.0.0.1:3306/hotel_test'
cargo test --locked --test hotel -- --include-ignored
```

The tests prepare and clean up their rows with `TEST_HOTEL_DATABASE_URL`, so that account needs full rights on the test database. To check Manager with a narrower account, such as the one the installer creates, also set `TEST_MANAGER_DATABASE_URL`. Manager then connects with that account. [tests/installer_grants.sql](../tests/installer_grants.sql) holds the installer's grants.

PlusEMU builds client furniture data from the database at `/api/gamedata/furnidata`. Make sure the client uses that endpoint. If an item is missing after an import, reload **Furniture** and then **Catalog**. Reconnect the client to load the updated data.
