#![allow(dead_code)]

use std::collections::BTreeMap;
use std::collections::hash_map::DefaultHasher;
use std::fs;
use std::hash::{Hash, Hasher};
use std::io::{Cursor, Write};
use std::os::unix::fs::symlink;
use std::path::{Path, PathBuf};

use app::config::server::PackagesConfig;
use app::models::{Role, User};
use app::services::packages::Packages;
use app::services::rcon::Rcon;
use app::support::permissions::Permission;
use laravel::http::client::Attachment;
use laravel::testing::TestResponse;
use laravel::testing::prelude::*;
use tempfile::TempDir;
use zip::ZipWriter;
use zip::write::SimpleFileOptions;

pub const PNG: &[u8] = b"\x89PNG\r\n\x1a\nfake image";
pub const DLL: &[u8] = b"MZ\x90\x00\x03\x00 a server plugin";
pub const OLD_DLL: &[u8] = b"MZ\x90\x00\x03\x00 an older server plugin";
pub const CSS: &[u8] = b"body { color: teal; }\n";
pub const JS: &[u8] = b"export default {};\n";

pub const UI_CONFIG: &str = r#"{
    "socket.url": "wss://hotel.example/ws",
    "theme.active": "ocean",
    "hotel.name": "Hotel café",
    "plugins.enabled": [
        "petshop"
    ],
    "theme.choices": [
        "ocean"
    ],
    "camera": {
        "enabled": true,
        "url": null
    },
    "theme.standard": true,
    "empty.list": [],
    "zz.last": 7
}
"#;

pub const UNREADABLE: &str = "The client settings file could not be read";
pub const ALREADY_INSTALLED: &str = "is already installed. Tick 'Replace' to update it.";
pub const THEME_HAS_CODE: &str =
    "This theme has code or SVG files. Only an admin who can upload plugins can upload it.";

pub async fn admin_with(permissions: &[Permission]) -> laravel::Result<User> {
    let role = Role::factory().with_permissions(permissions).create().await?;

    User::factory().with_roles(&[role]).create().await
}

/// A hotel on disk: the Volt client folder, the emulator plugins folder, the backups folder and a folder
/// outside all of them that links may point to.
pub struct Hotel {
    pub dir: TempDir,
}

impl Hotel {
    pub fn root(&self) -> &Path {
        self.dir.path()
    }

    pub fn client(&self) -> PathBuf {
        self.root().join("client")
    }

    pub fn themes(&self) -> PathBuf {
        self.client().join("themes")
    }

    pub fn client_plugins(&self) -> PathBuf {
        self.client().join("plugins")
    }

    pub fn ui_config(&self) -> PathBuf {
        self.client().join("ui-config.json")
    }

    pub fn emulator_plugins(&self) -> PathBuf {
        self.root().join("emulator").join("plugins")
    }

    pub fn backups(&self) -> PathBuf {
        self.root().join("backups")
    }

    pub fn outside(&self) -> PathBuf {
        self.root().join("outside")
    }

    pub fn config(&self) -> PackagesConfig {
        PackagesConfig {
            client_path: Some(text(&self.client())),
            client_ui_config: None,
            emulator_plugins_path: Some(text(&self.emulator_plugins())),
            max_upload_mb: 32,
            backups: text(&self.backups()),
            max_unpacked_mb: 256,
            max_file_mb: 64,
        }
    }

    pub fn read_ui_config(&self) -> String {
        fs::read_to_string(self.ui_config()).expect("ui-config.json is readable")
    }

    /// The names in `<backups>/<kind>`, sorted.
    pub fn backups_of(&self, kind: &str) -> Vec<String> {
        let mut names: Vec<String> = match fs::read_dir(self.backups().join(kind)) {
            Ok(entries) => entries
                .map(|entry| entry.expect("entry").file_name().to_string_lossy().into_owned())
                .collect(),
            Err(_) => Vec::new(),
        };
        names.sort();
        names
    }

    /// True when a backup of `id` in `<backups>/<kind>` holds a file `name` with `bytes`, at any depth.
    pub fn backup_holds(&self, kind: &str, id: &str, name: &str, bytes: &[u8]) -> bool {
        self.backups_of(kind)
            .iter()
            .filter(|backup| backup.starts_with(&format!("{id}-")))
            .any(|backup| holds(&self.backups().join(kind).join(backup), name, bytes))
    }

    /// Every path under the hotel with what it is, so a test can prove that nothing changed.
    pub fn snapshot(&self) -> BTreeMap<String, String> {
        let mut found = BTreeMap::new();
        walk(self.root(), self.root(), &mut found);
        found
    }
}

fn holds(path: &Path, name: &str, bytes: &[u8]) -> bool {
    let Ok(metadata) = fs::symlink_metadata(path) else {
        return false;
    };
    if metadata.is_file() {
        return path.file_name().is_some_and(|file| file == name) && fs::read(path).is_ok_and(|read| read == bytes);
    }
    if !metadata.is_dir() {
        return false;
    }

    fs::read_dir(path)
        .expect("backup folder")
        .any(|entry| holds(&entry.expect("entry").path(), name, bytes))
}

fn walk(root: &Path, dir: &Path, found: &mut BTreeMap<String, String>) {
    for entry in fs::read_dir(dir).expect("readable folder") {
        let path = entry.expect("entry").path();
        let relative = path
            .strip_prefix(root)
            .expect("inside the root")
            .to_string_lossy()
            .into_owned();
        let metadata = fs::symlink_metadata(&path).expect("metadata");
        if metadata.file_type().is_symlink() {
            found.insert(
                relative,
                format!("link to {}", fs::read_link(&path).expect("link").display()),
            );
        } else if metadata.is_dir() {
            found.insert(relative, "folder".to_owned());
            walk(root, &path, found);
        } else {
            let bytes = fs::read(&path).expect("file");
            let mut hasher = DefaultHasher::new();
            bytes.hash(&mut hasher);
            found.insert(
                relative,
                format!("file of {} bytes, {:x}", bytes.len(), hasher.finish()),
            );
        }
    }
}

pub fn text(path: &Path) -> String {
    path.to_str().expect("utf-8 path").to_owned()
}

pub fn write(path: &Path, bytes: &[u8]) {
    fs::create_dir_all(path.parent().expect("parent")).expect("folders");
    fs::write(path, bytes).expect("file");
}

pub fn theme_json(id: &str, name: &str, version: &str) -> Vec<u8> {
    json!({
        "id": id,
        "contract": "1.1",
        "name": name,
        "version": version,
        "authors": ["Mia"],
        "styles": ["styles/main.css"],
    })
    .to_string()
    .into_bytes()
}

pub fn plugin_json(id: &str, name: &str, version: &str) -> Vec<u8> {
    json!({
        "id": id,
        "api": "1.3",
        "name": name,
        "version": version,
        "authors": ["Noah"],
        "entry": "index.js",
        "styles": ["style.css"],
        "texts": { "en": "texts/en.json" },
    })
    .to_string()
    .into_bytes()
}

/// The fixed hotel the package tests start from, swapped into the app.
///
/// Themes `ocean` (active and a choice), `lagoon` (with code) and `broken` (no manifest).
/// Client plugins `petshop` (enabled) and `wired` (off). Server plugins `wired/` and a loose `lotto.dll`,
/// next to `.data`, `.staging` and `state.json` of the emulator.
pub fn hotel(app: &Application) -> Hotel {
    hotel_with(app, |_| {})
}

pub fn hotel_with(app: &Application, change: impl FnOnce(&mut PackagesConfig)) -> Hotel {
    let hotel = Hotel {
        dir: TempDir::new().expect("temp dir"),
    };

    let ocean = hotel.themes().join("ocean");
    write(&ocean.join("theme.json"), &theme_json("ocean", "Ocean", "1.0.0"));
    write(&ocean.join("styles").join("main.css"), CSS);
    write(&ocean.join("img").join("button.png"), PNG);
    write(&ocean.join("old-only.css"), CSS);

    let lagoon = hotel.themes().join("lagoon");
    write(
        &lagoon.join("theme.json"),
        json!({ "id": "lagoon", "contract": "1.1", "name": "Lagoon", "version": "2.0.0", "entry": "theme.js" })
            .to_string()
            .as_bytes(),
    );
    write(&lagoon.join("theme.js"), JS);

    write(&hotel.themes().join("broken").join("style.css"), CSS);

    let petshop = hotel.client_plugins().join("petshop");
    write(
        &petshop.join("plugin.json"),
        &plugin_json("petshop", "Pet shop", "1.0.0"),
    );
    write(&petshop.join("index.js"), JS);
    write(&petshop.join("style.css"), CSS);
    write(&petshop.join("texts").join("en.json"), b"{}");

    let wired = hotel.client_plugins().join("wired");
    write(
        &wired.join("plugin.json"),
        json!({ "id": "wired", "api": "1.3", "name": "Wired", "version": "0.1.0", "entry": "index.js" })
            .to_string()
            .as_bytes(),
    );
    write(&wired.join("index.js"), JS);

    write(&hotel.ui_config(), UI_CONFIG.as_bytes());

    let plugins = hotel.emulator_plugins();
    write(&plugins.join(".data").join("petshop").join("db.json"), b"{\"pets\":3}");
    write(&plugins.join(".staging").join("petshop.dll"), DLL);
    write(&plugins.join("state.json"), b"{\"disabled\":[]}");
    write(&plugins.join("wired").join("wired.dll"), OLD_DLL);
    write(&plugins.join("wired").join("Wired.Helper.dll"), OLD_DLL);
    write(&plugins.join("lotto.dll"), OLD_DLL);

    write(
        &hotel.outside().join("evil").join("theme.json"),
        &theme_json("evil", "Evil", "1.0.0"),
    );
    write(
        &hotel.outside().join("evil").join("plugin.json"),
        &plugin_json("evil", "Evil", "1.0.0"),
    );
    write(&hotel.outside().join("evil.dll"), DLL);

    let mut config = hotel.config();
    change(&mut config);
    app.swap(Packages::new(config));

    hotel
}

/// Puts links and a plain file where an id from a route could point, for the 404 tests.
pub fn add_traps(hotel: &Hotel) {
    for parent in [hotel.themes(), hotel.client_plugins(), hotel.emulator_plugins()] {
        symlink(hotel.outside().join("evil"), parent.join("linked")).expect("symlink");
        write(&parent.join("notes"), b"not a folder");
    }
    symlink(
        hotel.outside().join("evil.dll"),
        hotel.emulator_plugins().join("linkdll.dll"),
    )
    .expect("symlink");
}

pub fn options() -> SimpleFileOptions {
    SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated)
}

/// A zip with the entries exactly as named, so a test can also write names such as `../evil.css`.
pub fn zip(files: &[(&str, &[u8])]) -> Vec<u8> {
    zip_with(|zip| {
        for (name, bytes) in files {
            zip.start_file(*name, options()).expect("entry");
            zip.write_all(bytes).expect("bytes");
        }
    })
}

pub fn zip_with(build: impl FnOnce(&mut ZipWriter<Cursor<Vec<u8>>>)) -> Vec<u8> {
    let mut zip = ZipWriter::new(Cursor::new(Vec::new()));
    build(&mut zip);

    zip.finish().expect("zip").into_inner()
}

/// A zip with the files and one symbolic link entry (unix mode 0o120777).
pub fn zip_with_symlink(files: &[(&str, &[u8])], link: &str, target: &str) -> Vec<u8> {
    zip_with(|zip| {
        for (name, bytes) in files {
            zip.start_file(*name, options()).expect("entry");
            zip.write_all(bytes).expect("bytes");
        }
        zip.add_symlink(link, target, options()).expect("symlink entry");
    })
}

/// Sets the unix mode of an entry in the central directory, for example a FIFO.
pub fn with_unix_mode(mut bytes: Vec<u8>, name: &str, mode: u32) -> Vec<u8> {
    let central = central_record(&bytes, name);
    bytes[central + 38..central + 42].copy_from_slice(&(mode << 16).to_le_bytes());
    bytes
}

/// Marks an entry as encrypted in its local header and in the central directory.
pub fn with_encrypted_flag(mut bytes: Vec<u8>, name: &str) -> Vec<u8> {
    let central = central_record(&bytes, name);
    let local = u32::from_le_bytes(bytes[central + 42..central + 46].try_into().unwrap()) as usize;
    bytes[central + 8] |= 1;
    bytes[local + 6] |= 1;
    bytes
}

/// Writes a false uncompressed size for an entry, so only the bytes really read show its size.
pub fn with_declared_size(mut bytes: Vec<u8>, name: &str, size: u32) -> Vec<u8> {
    let central = central_record(&bytes, name);
    let local = u32::from_le_bytes(bytes[central + 42..central + 46].try_into().unwrap()) as usize;
    bytes[central + 24..central + 28].copy_from_slice(&size.to_le_bytes());
    bytes[local + 22..local + 26].copy_from_slice(&size.to_le_bytes());
    bytes
}

fn central_record(bytes: &[u8], name: &str) -> usize {
    let signature = [0x50, 0x4b, 0x01, 0x02];
    let mut at = 0;
    while at + 46 <= bytes.len() {
        if bytes[at..at + 4] == signature {
            let length = u16::from_le_bytes([bytes[at + 28], bytes[at + 29]]) as usize;
            if &bytes[at + 46..at + 46 + length] == name.as_bytes() {
                return at;
            }
        }
        at += 1;
    }

    panic!("no central directory record for {name}");
}

/// A theme package with `theme.json`, a style and an image.
pub fn theme_zip(id: &str, name: &str, version: &str) -> Vec<u8> {
    let manifest = theme_json(id, name, version);
    zip(&[
        ("theme.json", &manifest),
        ("styles/main.css", CSS),
        ("img/button.png", PNG),
    ])
}

/// A client plugin package with `plugin.json`, its entry, a style and a text file.
pub fn plugin_zip(id: &str, name: &str, version: &str) -> Vec<u8> {
    let manifest = plugin_json(id, name, version);
    zip(&[
        ("plugin.json", &manifest),
        ("index.js", JS),
        ("style.css", CSS),
        ("texts/en.json", b"{\"hello\":\"Hello\"}"),
    ])
}

/// Sends `package` and `replace` to an upload route, as the upload dialog does.
pub async fn upload(
    app: &Application,
    url: &str,
    page: &str,
    user: &User,
    bytes: Vec<u8>,
    file_name: &str,
    replace: bool,
) -> TestResponse {
    app.post(url)
        .acting_as(user)
        .from(page)
        .attach("package", Attachment::from_data(bytes, file_name))
        .form([("replace", if replace { "1" } else { "0" })])
        .await
}

/// Uploads a package that must be refused: a validation error on `package` that contains `message`,
/// nothing changed on disk (also no `.incoming-*` folder), and no audit row.
#[allow(clippy::too_many_arguments)]
pub async fn assert_refused(
    app: &Application,
    hotel: &Hotel,
    user: &User,
    (url, page): (&str, &str),
    case: &str,
    bytes: Vec<u8>,
    file_name: &str,
    message: &str,
) {
    let before = hotel.snapshot();

    let response = upload(app, url, page, user, bytes, file_name, true).await;
    println!("case: {case}");
    response
        .assert_redirect_to(page)
        .assert_invalid(&["package"])
        .assert_invalid_messages(&[("package", message)])
        .assert_session_missing("status");

    assert_eq!(hotel.snapshot(), before, "{case}: nothing changes on disk");
    app.assert_database_empty("audit_logs").await;
}

pub const THEMES: (&str, &str) = ("/themes", "/themes");
pub const CLIENT_PLUGINS: (&str, &str) = ("/client-plugins", "/plugins");
pub const SERVER_PLUGINS: (&str, &str) = ("/plugins", "/plugins");

/// True when a `plugins` command with `word` and `id` among its parameters was sent.
pub fn sent_plugins_command(rcon: &Rcon, word: &str, id: &str) -> bool {
    rcon.sent().iter().any(|sent| {
        sent.command == "plugins"
            && sent.parameters.iter().any(|parameter| parameter == word)
            && sent.parameters.iter().any(|parameter| parameter == id)
    })
}

/// The total bytes of the files in a folder, at any depth.
pub fn folder_size(path: &Path) -> u64 {
    fs::read_dir(path)
        .expect("folder")
        .map(|entry| {
            let path = entry.expect("entry").path();
            let metadata = fs::symlink_metadata(&path).expect("metadata");
            if metadata.is_dir() {
                folder_size(&path)
            } else {
                metadata.len()
            }
        })
        .sum()
}

pub fn mode(path: &Path) -> u32 {
    use std::os::unix::fs::PermissionsExt;

    fs::symlink_metadata(path).expect("metadata").permissions().mode() & 0o777
}
