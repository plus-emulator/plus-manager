//! Reads and edits the four theme and plugin keys of the hotel's `ui-config.json`. Every other key keeps its
//! place and its exact text, because untouched values are carried as raw JSON.

use std::fmt;
use std::fs::{self, OpenOptions, Permissions};
use std::io::{self, Write};
use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
use std::path::{Path, PathBuf};

use serde::Serialize;
use serde::de::{Deserialize, Deserializer, MapAccess, Visitor};
use serde_json::Value;
use serde_json::ser::{PrettyFormatter, Serializer};
use serde_json::value::RawValue;

use super::disk;

pub const UNREADABLE: &str = "The client settings file could not be read";

const KEEP_BACKUPS: usize = 30;
const THEME_ACTIVE: &str = "theme.active";
const THEME_CHOICES: &str = "theme.choices";
const THEME_STANDARD: &str = "theme.standard";
const PLUGINS_ENABLED: &str = "plugins.enabled";

pub struct UiConfig {
    path: PathBuf,
    text: String,
    entries: Vec<(String, Box<RawValue>)>,
    changed: bool,
}

impl UiConfig {
    /// Reads the file. The error is the reason, for the admin.
    pub fn read(path: &Path) -> Result<Self, String> {
        let text = fs::read_to_string(path).map_err(|error| format!("{}: {error}", path.display()))?;
        let Entries(entries) = serde_json::from_str(&text).map_err(|error| format!("{}: {error}", path.display()))?;
        let config = Self {
            path: path.to_path_buf(),
            text,
            entries,
            changed: false,
        };

        config.text_value(THEME_ACTIVE)?;
        config.ids(THEME_CHOICES)?;
        config.ids(PLUGINS_ENABLED)?;
        config.flag(THEME_STANDARD)?;

        Ok(config)
    }

    /// The full message for a file that cannot be read.
    pub fn problem(reason: &str) -> String {
        format!("{UNREADABLE}: {reason}")
    }

    pub fn theme_active(&self) -> String {
        self.text_value(THEME_ACTIVE).ok().flatten().unwrap_or_default()
    }

    pub fn theme_choices(&self) -> Vec<String> {
        self.ids(THEME_CHOICES).ok().flatten().unwrap_or_default()
    }

    pub fn theme_standard(&self) -> bool {
        self.flag(THEME_STANDARD).ok().flatten().unwrap_or(true)
    }

    pub fn enabled_plugins(&self) -> Vec<String> {
        self.ids(PLUGINS_ENABLED).ok().flatten().unwrap_or_default()
    }

    pub fn set_theme(&mut self, active: &str, choices: &[String], standard: bool) {
        self.set(THEME_ACTIVE, &active);
        self.set(THEME_CHOICES, &choices);
        self.set(THEME_STANDARD, &standard);
    }

    /// Takes a deleted theme out of the choices and clears it when it is the active one.
    pub fn forget_theme(&mut self, id: &str) {
        let choices: Vec<String> = self.theme_choices().into_iter().filter(|choice| choice != id).collect();
        self.set(THEME_CHOICES, &choices);
        if self.theme_active() == id {
            self.set(THEME_ACTIVE, &"");
        }
    }

    pub fn set_plugin(&mut self, id: &str, enabled: bool) {
        let mut ids = self.enabled_plugins();
        if ids.iter().any(|other| other == id) == enabled {
            return;
        }
        if enabled {
            ids.push(id.to_owned());
        } else {
            ids.retain(|other| other != id);
        }
        self.set(PLUGINS_ENABLED, &ids);
    }

    pub fn changed(&self) -> bool {
        self.changed
    }

    /// Keeps a copy of the old file, then writes the new text to a temporary file next to the real file and
    /// renames it over, so the hotel never reads half a file. The old file mode stays.
    pub fn save(&self, backups: &Path) -> io::Result<()> {
        let target = fs::canonicalize(&self.path)?;
        let mode = fs::metadata(&target)?.permissions().mode() & 0o7777;
        let folder = backups.join("ui-config");
        fs::create_dir_all(&folder)?;
        let stamp = disk::stamp();
        let mut backup = OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(folder.join(format!("ui-config-{stamp}.json")))?;
        backup.write_all(self.text.as_bytes())?;
        disk::prune(&folder, KEEP_BACKUPS, |name| {
            name.strip_prefix("ui-config-")
                .and_then(|rest| rest.strip_suffix(".json"))
                .map(str::to_owned)
        });

        let parent = target.parent().unwrap_or(Path::new("/"));
        let file_name = target
            .file_name()
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_default();
        let temporary = parent.join(format!(".{file_name}.{}.tmp", disk::random_name()));
        let written = (|| {
            let mut file = OpenOptions::new()
                .write(true)
                .create_new(true)
                .mode(mode)
                .open(&temporary)?;
            file.set_permissions(Permissions::from_mode(mode))?;
            file.write_all(self.render().as_bytes())?;
            file.sync_all()?;
            fs::rename(&temporary, &target)
        })();
        if written.is_err() {
            let _ = fs::remove_file(&temporary);
        }

        written
    }

    fn render(&self) -> String {
        if self.entries.is_empty() {
            return "{}\n".to_owned();
        }

        let lines: Vec<String> = self
            .entries
            .iter()
            .map(|(key, value)| {
                let key = serde_json::to_string(key).unwrap_or_default();
                format!("    {key}: {}", value.get())
            })
            .collect();

        format!("{{\n{}\n}}\n", lines.join(",\n"))
    }

    fn value(&self, key: &str) -> Option<Value> {
        self.entries
            .iter()
            .rev()
            .find(|(other, _)| other == key)
            .and_then(|(_, raw)| serde_json::from_str(raw.get()).ok())
    }

    fn text_value(&self, key: &str) -> Result<Option<String>, String> {
        match self.value(key) {
            None => Ok(None),
            Some(Value::String(text)) => Ok(Some(text)),
            Some(_) => Err(format!("\"{key}\" must be text.")),
        }
    }

    fn ids(&self, key: &str) -> Result<Option<Vec<String>>, String> {
        match self.value(key) {
            None => Ok(None),
            Some(value) => serde_json::from_value(value)
                .map(Some)
                .map_err(|_| format!("\"{key}\" must be a list of ids.")),
        }
    }

    fn flag(&self, key: &str) -> Result<Option<bool>, String> {
        match self.value(key) {
            None => Ok(None),
            Some(Value::Bool(flag)) => Ok(Some(flag)),
            Some(_) => Err(format!("\"{key}\" must be true or false.")),
        }
    }

    /// Replaces the value only when it differs, so an unchanged key keeps its exact text. A missing key goes
    /// at the end.
    fn set(&mut self, key: &str, value: &impl Serialize) {
        let Ok(new) = serde_json::to_value(value) else {
            return;
        };
        if self.value(key).as_ref() == Some(&new) {
            return;
        }
        let Some(raw) = pretty(&new) else {
            return;
        };

        let mut found = false;
        for (other, old) in &mut self.entries {
            if other == key {
                *old = raw.clone();
                found = true;
            }
        }
        if !found {
            self.entries.push((key.to_owned(), raw));
        }
        self.changed = true;
    }
}

/// The value with 4 spaces of indent, as it sits one level inside the top object.
fn pretty(value: &Value) -> Option<Box<RawValue>> {
    let mut bytes = Vec::new();
    let mut serializer = Serializer::with_formatter(&mut bytes, PrettyFormatter::with_indent(b"    "));
    value.serialize(&mut serializer).ok()?;
    let text = String::from_utf8(bytes).ok()?.replace('\n', "\n    ");

    RawValue::from_string(text).ok()
}

/// The top-level object as ordered pairs of key and raw value text.
struct Entries(Vec<(String, Box<RawValue>)>);

impl<'de> Deserialize<'de> for Entries {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct ObjectVisitor;

        impl<'de> Visitor<'de> for ObjectVisitor {
            type Value = Entries;

            fn expecting(&self, formatter: &mut fmt::Formatter) -> fmt::Result {
                formatter.write_str("a JSON object")
            }

            fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Entries, A::Error> {
                let mut entries = Vec::new();
                while let Some(entry) = map.next_entry::<String, Box<RawValue>>()? {
                    entries.push(entry);
                }

                Ok(Entries(entries))
            }
        }

        deserializer.deserialize_map(ObjectVisitor)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn config(text: &str) -> UiConfig {
        let Entries(entries) = serde_json::from_str(text).unwrap();
        UiConfig {
            path: PathBuf::new(),
            text: text.to_owned(),
            entries,
            changed: false,
        }
    }

    #[test]
    fn untouched_values_keep_their_exact_text() {
        let text = "{\n    \"big\": 123456789012345678901234567890,\n    \"float\": 1.50,\n    \"exp\": 1E3,\n    \"text\": \"caf\\u00e9\",\n    \"theme.active\": \"ocean\"\n}\n";
        let mut config = config(text);

        config.set(THEME_ACTIVE, &"lagoon");

        assert_eq!(config.render(), text.replace("\"ocean\"", "\"lagoon\""));
    }

    #[test]
    fn an_unchanged_value_is_not_rewritten_and_a_missing_key_goes_last() {
        let text = "{\n    \"theme.choices\": [ \"ocean\" ],\n    \"theme.standard\": true\n}\n";
        let mut config = config(text);

        config.set_theme("", &["ocean".to_owned()], true);

        assert!(config.changed());
        assert_eq!(
            config.render(),
            "{\n    \"theme.choices\": [ \"ocean\" ],\n    \"theme.standard\": true,\n    \"theme.active\": \"\"\n}\n"
        );
    }
}
