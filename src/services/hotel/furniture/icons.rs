use base64::{Engine, engine::general_purpose::STANDARD};
use rustix::fs::{Mode, OFlags, open, openat};
use serde_json::Value;
use std::fs::File;
use std::io::Read;
use std::os::fd::OwnedFd;
use std::path::Path;

use super::{HabboAssets, Result, blocking, valid_name};

const CDN: &str = "https://cdn.habboassets.com/images.habbo.com/dcr/hof_furni";
const MAX_ICON: u64 = 32 * 1024;

pub struct Icons(Option<OwnedFd>);

pub async fn load<T: Send + 'static>(
    provider: &HabboAssets,
    apply: impl FnOnce(Icons) -> T + Send + 'static,
) -> Result<T> {
    let root = provider.config().hotel_files.clone();
    blocking(move || Ok(apply(Icons(root.as_deref().and_then(directory))))).await
}

fn directory(root: &str) -> Option<OwnedFd> {
    let path = Path::new(root);
    if !path.is_absolute() {
        return None;
    }
    let flags = OFlags::RDONLY | OFlags::DIRECTORY | OFlags::NOFOLLOW | OFlags::CLOEXEC;
    let mut dir = open(path, flags, Mode::empty()).ok()?;
    for name in ["c_images", "hof_furni", "icons"] {
        dir = openat(dir, name, flags, Mode::empty()).ok()?;
    }
    Some(dir)
}

impl Icons {
    pub fn get(&self, class: &str, revision: i32) -> Option<String> {
        let name = class.replace('*', "_");
        if !valid_name(&name) {
            return None;
        }
        self.local(&name).or_else(|| cdn_icon(&name, revision))
    }

    fn local(&self, name: &str) -> Option<String> {
        let flags = OFlags::RDONLY | OFlags::NOFOLLOW | OFlags::NONBLOCK | OFlags::CLOEXEC;
        let fd = openat(self.0.as_ref()?, format!("{name}_icon.png"), flags, Mode::empty()).ok()?;
        let file = File::from(fd);
        let info = file.metadata().ok()?;
        if !info.is_file() || info.len() > MAX_ICON {
            return None;
        }
        let mut bytes = Vec::new();
        file.take(MAX_ICON + 1).read_to_end(&mut bytes).ok()?;
        if !bytes.starts_with(b"\x89PNG\r\n\x1a\n") || bytes.len() as u64 > MAX_ICON {
            return None;
        }
        Some(format!("data:image/png;base64,{}", STANDARD.encode(bytes)))
    }
}

fn cdn_icon(name: &str, revision: i32) -> Option<String> {
    (revision > 0).then(|| format!("{CDN}/{revision}/{name}_icon.png"))
}

pub fn remote(row: &Value, name: &str) -> Option<String> {
    for field in ["image", "icon"] {
        if let Some(url) = row[field].as_str()
            && url.starts_with("https://cdn.habboassets.com/")
            && url.ends_with(".png")
            && !url.contains("..")
        {
            return Some(url.to_owned());
        }
    }
    let revision = row["data"].get("revision").unwrap_or(&row["revision"]);
    let number = match revision {
        Value::String(value) => value.parse().ok()?,
        _ => i32::try_from(revision.as_i64()?).ok()?,
    };
    cdn_icon(name, number)
}
