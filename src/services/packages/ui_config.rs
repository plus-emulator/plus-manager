use std::fmt;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use serde::Serialize;
use serde::de::{Deserialize, Deserializer, MapAccess, Visitor};
use serde_json::Value;
use serde_json::ser::{PrettyFormatter, Serializer};
use serde_json::value::RawValue;

use super::{PackageError, disk};
use crate::services::config_file;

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

    pub fn forget_theme(&mut self, id: &str) -> Result<(), PackageError> {
        let mut choices = self.theme_choices();
        if !self.theme_standard() && !choices.is_empty() && choices.iter().all(|choice| choice == id) {
            return Err(PackageError::Refused(
                "Pick another theme or turn on the standard look before deleting this theme.".to_owned(),
            ));
        }

        choices.retain(|choice| choice != id);
        self.set(THEME_CHOICES, &choices);
        if self.theme_active() == id {
            self.set(THEME_ACTIVE, &"");
        }

        Ok(())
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

    pub fn save(&self, backups: &Path) -> io::Result<()> {
        let folder = backups.join("ui-config");
        let name = format!("ui-config-{}.json", disk::stamp());
        config_file::backup(&folder, &name, &self.text)?;
        disk::prune(&folder, KEEP_BACKUPS, |name| {
            name.strip_prefix("ui-config-")
                .and_then(|rest| rest.strip_suffix(".json"))
                .map(str::to_owned)
        });

        config_file::replace(&self.path, &self.render())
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

fn pretty(value: &Value) -> Option<Box<RawValue>> {
    let mut bytes = Vec::new();
    let mut serializer = Serializer::with_formatter(&mut bytes, PrettyFormatter::with_indent(b"    "));
    value.serialize(&mut serializer).ok()?;
    let text = String::from_utf8(bytes).ok()?.replace('\n', "\n    ");

    RawValue::from_string(text).ok()
}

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
