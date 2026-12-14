# Manage clothing

Open **Clothing**. To browse sets, grant `clothing.view`. To edit sets or import new ones, grant both `clothing.view` and `clothing.manage`.

## Connect the hotel

Use absolute paths in Manager's environment. Adjust these examples to your installation and restart Manager.

```dotenv
HOTEL_FILES_PATH=/var/www/hotel/hotel-files
FIGURE_XML_PATH=/var/www/hotel/emulator/Config/figuredata.xml
HAB_CONVERTER=/usr/local/bin/hab-converter
```

Manager needs access to the emulator's XML, the Volt files `gamedata/FigureData.json` and `gamedata/FigureMap.json`, and the `assets/figure` folder. Use regular files and directories. The account running Manager must be able to create and replace files in those directories and preserve existing file ownership. Keep the backup folder outside the web root.

Use single JSON files with Volt's `setTypes` and `libraries` arrays. Split manifests are unsupported. Install [hab-converter](https://github.com/plus-emulator/hab-converter) for HabboAssets imports and custom `.nitro` uploads. A `.hab` upload works without the converter.

## Add a clothing line

1. Open **HabboAssets**. Search by library name or a shared part of the name. The panel loads preview images from `cdn.habboassets.com`.
2. Select up to 12 libraries on the page. Only import content you have permission to use.
3. Choose **Review sync** and check the names and revisions. Select **Sync clothing**. The batch can contain up to 32 MB of converted bundles. A conflicting name, part or set ID stops the batch.
4. Under **Installed**, check the access rules. If players need to own a set, they need the matching clothing unlock. Importing the set does not create its catalogue offer.
5. Restart the emulator when players can disconnect. Reload the client to see the changes.

## Add clothing without a published set

**File only** means the artwork is available but the source lacks the data players need to wear it. Sync the file, then open **Installed > Awaiting set data**. Saving artwork alone leaves both client and emulator settings unchanged.

- Choose **Create set** to make a custom item. Manager uses the mapped parts and can read missing part IDs from the artwork. Pick an unused set ID, category and fit. Review the layers, colours and access rules. Select **Show in the outfit editor** to make it visible.
- Choose **Add set data** to upload matching JSON for multiple sets or hidden layers. You can also sync again when the provider publishes a set for the same revision.
- A file without a valid revision can only be saved. If no parts can be identified, upload the same bundle with its full map and set data. Manager checks the saved file before activation and refuses conflicts with existing sets and parts.

Include `gamedata/ClothingPending.json` and `assets/figure` in backups. Restart the emulator and reload the client after activating a set.

## Upload custom clothing

Choose **Upload**. Provide a `.hab` or `.nitro` bundle of up to 16 MB and a matching JSON file of up to 256 KB. For example, the following metadata describes `hat_night.hab`. Replace the IDs, palette and parts with the ones for your artwork. Use an existing set type and its palette. Each part must belong to this library.

```json
{
    "library": "hat_night",
    "latest": "1",
    "figuremap": "<lib id='hat_night' revision='1'><part id='8101' type='ha'/></lib>",
    "figuredata": [
        {
            "xml": "<settype type='ha' paletteid='3'><set id='8100' gender='U' club='0' colorable='1' selectable='1' preselectable='0' sellable='0'><part id='8101' type='ha' colorable='1' index='0' colorindex='1'/></set></settype>"
        }
    ]
}
```

The format follows the [HabboAssets clothing information endpoint](https://www.habboassets.com/api). Use a library name with 1 to 64 letters, digits, underscores or hyphens, and a numeric revision. The bundle filename must match the library name.

## Change existing clothing

Search **Installed** by library name or set ID. Choose **Edit** to set the minimum club level, outfit editor visibility and ownership requirement. Hiding a set removes it from the picker. It can still appear in saved looks. To restrict who can wear it, use the club and ownership settings.

Manager records each change in the audit log. It saves the previous versions of changed data files under `PACKAGE_BACKUPS/clothing` and keeps the latest ten snapshots. It stages each batch before replacing any file and attempts to restore the previous files if the write fails. A power loss can interrupt a multi-file change. Keep a separate hotel backup including the bundles before updating or restoring the server.
