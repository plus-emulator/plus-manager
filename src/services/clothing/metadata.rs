use std::collections::HashSet;

use roxmltree::{Document, Node, ParsingOptions};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

const INVALID: &str = "Check the library name, revision, figure map and wearable sets in the clothing metadata.";

#[derive(Clone, Debug, Eq, Hash, PartialEq, Serialize, Deserialize)]
pub struct Part {
    #[serde(rename = "type")]
    pub kind: String,
    pub id: u32,
}

pub struct Wearable {
    pub kind: String,
    pub palette: u32,
    pub id: u32,
    pub data: Value,
    pub xml: String,
}

pub struct Library {
    pub name: String,
    pub revision: String,
    pub parts: Vec<Part>,
    pub sets: Vec<Wearable>,
}

pub fn valid_name(name: &str) -> bool {
    name.len() <= 64 && crate::services::habbo_assets::valid_name(name)
}

pub const UNVERSIONED: &str = "%%REVISION%%";

pub fn valid_revision(revision: &str) -> bool {
    revision == UNVERSIONED || (1..=12).contains(&revision.len()) && revision.bytes().all(|c| c.is_ascii_digit())
}

impl Library {
    pub fn parse(info: &Value, keep_pending: bool) -> Result<Self, String> {
        let name = info["library"].as_str().filter(|v| valid_name(v)).ok_or(INVALID)?;
        let revision = info["latest"].as_str().filter(|v| valid_revision(v)).ok_or(INVALID)?;
        if revision == UNVERSIONED && !(keep_pending && info["figuremap"].is_null()) {
            return Err(INVALID.into());
        }
        let parts = if keep_pending && info["figuremap"].is_null() {
            Vec::new()
        } else {
            Self::parts(info, name, revision)?
        };
        let mut sets = Vec::new();
        if keep_pending && (parts.is_empty() || info["figuredata"].as_array().is_some_and(Vec::is_empty)) {
            return Ok(Self {
                name: name.into(),
                revision: revision.into(),
                parts,
                sets,
            });
        }
        let mapped: HashSet<_> = parts.iter().cloned().collect();
        let entries = info["figuredata"]
            .as_array()
            .filter(|v| (1..=32).contains(&v.len()))
            .ok_or("This library has no supported wearable sets.")?;
        for entry in entries {
            let doc = parse_xml(&entry["xml"])?;
            let group = doc.root_element();
            if !group.has_tag_name("settype") {
                return Err(INVALID.into());
            }
            let kind = code(group, "type")?;
            let palette = number(group, "paletteid")?;
            for set in group.children().filter(Node::is_element) {
                if !set.has_tag_name("set") || sets.len() >= 32 {
                    return Err(INVALID.into());
                }
                sets.push(Wearable::parse(set, kind, palette, &mapped)?);
            }
        }
        if sets.is_empty() {
            return Err(INVALID.into());
        }
        Ok(Self {
            name: name.into(),
            revision: revision.into(),
            parts,
            sets,
        })
    }

    fn parts(info: &Value, name: &str, revision: &str) -> Result<Vec<Part>, String> {
        let map = parse_xml(&info["figuremap"])?;
        let library = map.root_element();
        if !library.has_tag_name("lib")
            || library.attribute("id") != Some(name)
            || library.attribute("revision") != Some(revision)
        {
            return Err(INVALID.into());
        }
        let parts = library
            .children()
            .filter(Node::is_element)
            .map(Part::parse)
            .collect::<Result<Vec<_>, _>>()?;
        let mapped: HashSet<_> = parts.iter().cloned().collect();
        if !(1..=256).contains(&parts.len()) || parts.len() != mapped.len() {
            return Err(INVALID.into());
        }
        Ok(parts)
    }
}

impl Wearable {
    fn parse(node: Node<'_, '_>, kind: &str, palette: u32, mapped: &HashSet<Part>) -> Result<Self, String> {
        let id = number(node, "id")?;
        let gender = node
            .attribute("gender")
            .filter(|v| matches!(*v, "U" | "M" | "F"))
            .ok_or(INVALID)?;
        let club = number(node, "club")?;
        if id == 0 || (kind == "hd" && id == 99999) || club > 2 {
            return Err(INVALID.into());
        }
        let colorable = flag(node, "colorable")?;
        let selectable = flag(node, "selectable")?;
        let preselectable = flag(node, "preselectable")?;
        let sellable = node
            .attribute("sellable")
            .map(|_| flag(node, "sellable"))
            .transpose()?
            .unwrap_or(false);
        let mut xml = format!(
            r#"<set id="{id}" gender="{gender}" club="{club}" colorable="{}" selectable="{}" preselectable="{}" sellable="{}">"#,
            u8::from(colorable),
            u8::from(selectable),
            u8::from(preselectable),
            u8::from(sellable)
        );
        let mut parts = Vec::new();
        let mut seen = HashSet::new();
        let mut hidden = Vec::new();
        for child in node.children().filter(Node::is_element) {
            if child.has_tag_name("hiddenlayers") {
                xml.push_str("<hiddenlayers>");
                for layer in child.children().filter(Node::is_element) {
                    if !layer.has_tag_name("layer") || hidden.len() >= 64 {
                        return Err(INVALID.into());
                    }
                    let layer = code(layer, "parttype")?;
                    hidden.push(json!({"partType":layer}));
                    xml.push_str(&format!(r#"<layer parttype="{layer}"/>"#));
                }
                xml.push_str("</hiddenlayers>");
                continue;
            }
            let part = Part::parse(child)?;
            if !seen.insert(part.clone()) {
                return Err("Each set part must occur once and belong to this library.".into());
            }
            let colorable = flag(child, "colorable")?;
            let index = number(child, "index")?;
            let colorindex = number(child, "colorindex")?;
            if index > 255 || colorindex > 16 {
                return Err(INVALID.into());
            }
            parts.push(json!({
                "id": part.id,
                "type": part.kind,
                "colorable": colorable,
                "index": index,
                "colorindex": colorindex,
            }));
            xml.push_str(&format!(
                r#"<part id="{}" type="{}" colorable="{}" index="{index}" colorindex="{colorindex}"/>"#,
                part.id,
                part.kind,
                u8::from(colorable)
            ));
        }
        if parts.is_empty() {
            return Err(INVALID.into());
        }
        let groups: HashSet<_> = seen.intersection(mapped).map(|p| p.id).collect();
        let layers: HashSet<_> = seen.intersection(mapped).map(|p| &p.kind).collect();
        for part in seen.difference(mapped) {
            if !groups.contains(&part.id) || !layers.contains(&part.kind) {
                return Err("Each set layer must match a mapped part group and type in this library.".into());
            }
        }
        xml.push_str("</set>");
        let data = json!({
            "id": id,
            "gender": gender,
            "club": club,
            "colorable": colorable,
            "selectable": selectable,
            "preselectable": preselectable,
            "sellable": sellable,
            "parts": parts,
            "hiddenLayers": hidden,
        });
        Ok(Self {
            kind: kind.into(),
            palette,
            id,
            data,
            xml,
        })
    }
}

impl Part {
    fn parse(node: Node<'_, '_>) -> Result<Self, String> {
        if !node.has_tag_name("part") {
            return Err(INVALID.into());
        }
        let id = number(node, "id")?;
        if id == 0 {
            return Err(INVALID.into());
        }
        Ok(Self {
            kind: code(node, "type")?.into(),
            id,
        })
    }

    pub fn from_json(value: &Value) -> Option<Self> {
        Some(Self {
            kind: value["type"].as_str()?.into(),
            id: u32::try_from(value["id"].as_u64()?).ok()?,
        })
    }
}

fn parse_xml(value: &Value) -> Result<Document<'_>, String> {
    let xml = value.as_str().filter(|v| v.len() <= 64 * 1024).ok_or(INVALID)?;
    Document::parse_with_options(
        xml,
        ParsingOptions {
            nodes_limit: 2048,
            ..Default::default()
        },
    )
    .map_err(|_| INVALID.into())
}

fn code<'a>(node: Node<'a, '_>, key: &str) -> Result<&'a str, &'static str> {
    node.attribute(key)
        .filter(|v| (1..=12).contains(&v.len()) && v.bytes().all(|c| c.is_ascii_lowercase()))
        .ok_or(INVALID)
}

fn number(node: Node<'_, '_>, key: &str) -> Result<u32, &'static str> {
    node.attribute(key)
        .and_then(|v| v.parse::<u32>().ok())
        .filter(|v| i32::try_from(*v).is_ok())
        .ok_or(INVALID)
}

fn flag(node: Node<'_, '_>, key: &str) -> Result<bool, &'static str> {
    match node.attribute(key) {
        Some("0") => Ok(false),
        Some("1") => Ok(true),
        _ => Err(INVALID),
    }
}
