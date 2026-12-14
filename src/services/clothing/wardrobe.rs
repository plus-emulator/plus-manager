use std::collections::{BTreeSet, HashMap, HashSet};
use std::ops::Range;

use roxmltree::{Document, Node, ParsingOptions};
use serde::Serialize;
use serde_json::{Value, json};

use super::{Import, Pending, Rules, metadata::Part, storage::Files};

const BAD_DATA: &str = "Check that FigureData.json and FigureMap.json contain the Volt set types and libraries.";
const BAD_XML: &str = "The emulator figuredata.xml does not match the client. Check the figure data before continuing.";
const REQUIRED_TYPES: [&str; 3] = ["hd", "ch", "lg"];

#[derive(Serialize)]
pub struct InstalledSet {
    id: u64,
    kind: String,
    gender: String,
    club: u64,
    selectable: bool,
    sellable: bool,
    libraries: BTreeSet<String>,
}

pub struct Wardrobe {
    data: Value,
    map: Value,
    files: Files,
}

impl Wardrobe {
    pub fn load(files: Files) -> Result<Self, String> {
        let parse =
            |text: &str| serde_json::from_str::<Value>(text.trim_start_matches('\u{feff}')).map_err(|_| BAD_DATA);
        let data = parse(&files.data)?;
        let map = parse(&files.map)?;
        if !data["setTypes"].is_array() || !map["libraries"].is_array() {
            return Err(BAD_DATA.into());
        }
        Ok(Self { data, map, files })
    }

    pub fn set_types(&self) -> Result<Vec<Value>, String> {
        self.data["setTypes"]
            .as_array()
            .ok_or(BAD_DATA)?
            .iter()
            .map(|group| {
                let kind = group["type"].as_str().ok_or(BAD_DATA)?;
                let palette = group["paletteId"].as_u64().ok_or(BAD_DATA)?;
                Ok(json!({"type":kind,"paletteId":palette}))
            })
            .collect()
    }

    pub fn waiting(&self) -> Result<Vec<Pending>, String> {
        self.files.waiting()
    }

    pub fn names(&self) -> HashSet<String> {
        self.map["libraries"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|lib| Some(lib["id"].as_str()?.to_ascii_lowercase()))
            .collect()
    }

    pub fn installed(&self, search: &str) -> Result<Vec<InstalledSet>, String> {
        let mut libraries = HashMap::<Part, Vec<&str>>::new();
        for lib in self.map["libraries"].as_array().ok_or(BAD_DATA)? {
            for part in lib["parts"].as_array().into_iter().flatten() {
                if let Some(key) = Part::from_json(part) {
                    libraries
                        .entry(key)
                        .or_default()
                        .push(lib["id"].as_str().ok_or(BAD_DATA)?);
                }
            }
        }
        let query = search.to_ascii_lowercase();
        let mut entries = Vec::new();
        for group in self.data["setTypes"].as_array().ok_or(BAD_DATA)? {
            let kind = group["type"].as_str().ok_or(BAD_DATA)?;
            for item in group["sets"].as_array().ok_or(BAD_DATA)? {
                let id = item["id"].as_u64().ok_or(BAD_DATA)?;
                let names: BTreeSet<_> = item["parts"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter_map(Part::from_json)
                    .filter_map(|part| libraries.get(&part))
                    .flatten()
                    .map(|name| name.to_string())
                    .collect();
                if !query.is_empty()
                    && !format!("{kind}-{id}").contains(&query)
                    && !names.iter().any(|name| name.to_ascii_lowercase().contains(&query))
                {
                    continue;
                }
                entries.push(InstalledSet {
                    id,
                    kind: kind.into(),
                    libraries: names,
                    gender: item["gender"].as_str().unwrap_or("U").into(),
                    club: item["club"].as_u64().unwrap_or_default(),
                    selectable: item["selectable"] == true,
                    sellable: item["sellable"] == true,
                });
            }
        }
        entries.sort_by_key(|set| std::cmp::Reverse(set.id));
        Ok(entries)
    }

    pub fn edit(mut self, kind: &str, id: u32, rules: Rules) -> Result<(), String> {
        let group = self.data["setTypes"]
            .as_array_mut()
            .and_then(|groups| groups.iter_mut().find(|g| g["type"] == kind))
            .ok_or(BAD_DATA)?;
        let sets = group["sets"].as_array_mut().ok_or(BAD_DATA)?;
        let item = sets
            .iter_mut()
            .find(|s| s["id"] == id)
            .ok_or("That set no longer exists.")?;
        item["club"] = json!(rules.club);
        item["selectable"] = json!(rules.selectable);
        item["sellable"] = json!(rules.sellable);
        if REQUIRED_TYPES.contains(&kind)
            && ["M", "F"].iter().any(|gender| {
                !sets.iter().any(|s| {
                    (s["gender"] == "U" || s["gender"] == *gender)
                        && s["club"] == 0
                        && s["selectable"] == true
                        && s["sellable"] != true
                })
            })
        {
            return Err("Keep at least one free selectable basic set for each gender.".into());
        }
        let doc = emulator(&self.files.xml)?;
        let group = category(&doc, kind)?;
        let selected = group
            .children()
            .find(|n| n.has_tag_name("set") && attribute_id(*n, "id") == Some(id))
            .ok_or(BAD_XML)?;
        let mut patches = Vec::new();
        for (attr, value) in [
            ("club", rules.club),
            ("selectable", u8::from(rules.selectable)),
            ("sellable", u8::from(rules.sellable)),
        ] {
            if let Some(attribute) = selected.attribute_node(attr) {
                patches.push((attribute.range_value(), value.to_string()));
            } else {
                let start = selected.attribute_node("id").ok_or(BAD_XML)?.range().start;
                patches.push((start..start, format!(r#"{attr}="{value}" "#)));
            }
        }
        let xml = apply(&self.files.xml, patches);
        emulator(&xml)?;
        self.files
            .publish(Some(&self.data.to_string()), None, Some(&xml), None, Vec::new())
    }

    pub fn add(mut self, mut imports: Vec<Import>) -> Result<(), String> {
        let mut waiting = self.files.waiting()?;
        let mut pending_changed = false;
        let doc = emulator(&self.files.xml)?;
        let mut names = self.names();
        let libraries = self.map["libraries"].as_array_mut().ok_or(BAD_DATA)?;
        let mut parts: HashSet<_> = libraries
            .iter()
            .flat_map(|lib| lib["parts"].as_array().into_iter().flatten())
            .filter_map(Part::from_json)
            .collect();
        let groups = self.data["setTypes"].as_array_mut().ok_or(BAD_DATA)?;
        let mut used: HashSet<_> = doc
            .descendants()
            .filter(|n| n.has_tag_name("set"))
            .filter_map(|n| attribute_id(n, "id"))
            .collect();
        for group in &*groups {
            for set in group["sets"].as_array().ok_or(BAD_DATA)? {
                used.insert(
                    set["id"]
                        .as_u64()
                        .and_then(|id| u32::try_from(id).ok())
                        .ok_or(BAD_DATA)?,
                );
            }
        }
        let mut patches = Vec::new();
        for import in &mut imports {
            let library = &import.library;
            let previous = waiting
                .iter()
                .position(|item| item.name.eq_ignore_ascii_case(&library.name));
            if import.pending() {
                if previous.is_some() || !names.insert(library.name.to_ascii_lowercase()) {
                    return Err(format!("{} is already installed or awaiting set data.", library.name));
                }
                waiting.push(Pending::from_import(import)?);
                pending_changed = true;
                continue;
            }
            if let Some(index) = previous {
                waiting[index].verify(&self.files, import)?;
                waiting.remove(index);
                pending_changed = true;
                import.bundle = None;
            } else if import.bundle.is_none() {
                return Err("The selected library is no longer waiting for set data.".into());
            }
            let mut required: HashSet<_> = library.parts.iter().cloned().collect();
            for set in &library.sets {
                required.extend(
                    set.data["parts"]
                        .as_array()
                        .ok_or(BAD_DATA)?
                        .iter()
                        .filter_map(Part::from_json),
                );
            }
            if !names.insert(library.name.to_ascii_lowercase()) || required.into_iter().any(|p| !parts.insert(p)) {
                return Err(format!(
                    "{} conflicts with a library or part already in this hotel.",
                    library.name
                ));
            }
            libraries.push(json!({
                "id": library.name,
                "revision": library.revision,
                "parts": library.parts,
            }));
            for set in &library.sets {
                if !used.insert(set.id) {
                    return Err(format!("Clothing set {} already exists. No sets changed.", set.id));
                }
                let group = groups
                    .iter_mut()
                    .find(|g| g["type"] == set.kind && g["paletteId"] == set.palette)
                    .ok_or("This clothing needs a type or palette that the client does not have.")?;
                group["sets"].as_array_mut().ok_or(BAD_DATA)?.push(set.data.clone());
                let category = category(&doc, &set.kind)?;
                if attribute_id(category, "paletteid") != Some(set.palette) {
                    return Err(BAD_XML.into());
                }
                let range = category.range();
                let closing = self.files.xml[range.clone()].rfind("</settype").ok_or(BAD_XML)? + range.start;
                patches.push((closing..closing, set.xml.clone()));
            }
        }
        let pending = if pending_changed {
            Some(serde_json::to_string(&waiting).map_err(|_| BAD_DATA)?)
        } else {
            None
        };
        if patches.is_empty() {
            return self.files.publish(None, None, None, pending.as_deref(), imports);
        }
        let xml = apply(&self.files.xml, patches);
        emulator(&xml)?;
        self.files.publish(
            Some(&self.data.to_string()),
            Some(&self.map.to_string()),
            Some(&xml),
            pending.as_deref(),
            imports,
        )
    }
}

fn emulator(xml: &str) -> Result<Document<'_>, String> {
    Document::parse_with_options(
        xml,
        ParsingOptions {
            nodes_limit: 500_000,
            ..Default::default()
        },
    )
    .map_err(|_| BAD_XML.into())
}

fn attribute_id(node: Node<'_, '_>, key: &str) -> Option<u32> {
    node.attribute(key)?.parse().ok()
}

fn category<'a>(doc: &'a Document<'_>, kind: &str) -> Result<Node<'a, 'a>, String> {
    doc.root_element()
        .children()
        .find(|n| n.has_tag_name("sets"))
        .and_then(|sets| {
            sets.children()
                .find(|n| n.has_tag_name("settype") && n.attribute("type") == Some(kind))
        })
        .ok_or_else(|| BAD_XML.into())
}

fn apply(xml: &str, mut patches: Vec<(Range<usize>, String)>) -> String {
    patches.sort_by_key(|(range, _)| range.start);
    let mut result = String::with_capacity(xml.len());
    let mut cursor = 0;
    for (range, replacement) in patches {
        result.push_str(&xml[cursor..range.start]);
        result.push_str(&replacement);
        cursor = range.end;
    }
    result.push_str(&xml[cursor..]);
    result
}
