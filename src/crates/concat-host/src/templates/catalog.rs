// SPDX-License-Identifier: AGPL-3.0-or-later
//! Original Cutzi edits. Catalog data can only pick bundled transitions,
//! timings and camera paths. No downloaded code, paths, fonts or media.
use super::{SlotFill, SlotInfo, TemplateInfo};
use crate::{media::FileKind, projects};
use concat_doc::{
    Document, Tick, TickDur, TickLen,
    commands::{self, Command, Edge, KeyProperty},
    model::{Background, Ease, Frame, ItemId, Model},
};
use serde::Deserialize;
use std::{io::Read, path::Path, sync::RwLock, time::Duration};

const URL: &str = "https://raw.githubusercontent.com/gnntttn/F-Studio/main/src/crates/concat-host/src/templates/collection.json";
const STOCK: &str = include_str!("collection.json");
const TRANSITIONS: &[&str] = &[
    "dissolve",
    "diamond-wave",
    "page-curl",
    "slide",
    "linear-wipe",
    "blur-dissolve",
    "fade-black",
    "zoom-transition",
    "rgb-split-wipe",
    "clock-wipe",
    "shape-wipe",
    "vertical-streak",
    "horizontal-streak",
    "dot-reveal",
    "fade-white",
    "luma-wipe",
    "zoom-blur-transition",
];
static EXTRA: RwLock<Vec<Recipe>> = RwLock::new(Vec::new());

#[derive(Clone, Deserialize, serde::Serialize, PartialEq)]
#[serde(deny_unknown_fields)]
struct Recipe {
    id: String,
    name: String,
    format: String,
    beats: Vec<u32>,
    transition: String,
    blend: u32,
    motion: String,
    zoom: u32,
}

impl Recipe {
    fn path(&self) -> String {
        format!("cutzi:{}:{}", self.transition, self.id)
    }
    fn size(&self) -> (u32, u32) {
        match self.format.as_str() {
            "wide" => (1920, 1080),
            "square" => (1080, 1080),
            _ => (1080, 1920),
        }
    }
    fn valid(&self) -> bool {
        (1..=48).contains(&self.id.len())
            && self
                .id
                .bytes()
                .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == b'-')
            && (1..=50).contains(&self.name.len())
            && self
                .name
                .chars()
                .all(|c| c.is_alphanumeric() || " -".contains(c))
            && matches!(self.format.as_str(), "wide" | "square" | "reel")
            && matches!(
                self.motion.as_str(),
                "push" | "pull" | "drift" | "alternate" | "pulse"
            )
            && TRANSITIONS.contains(&self.transition.as_str())
            && (2..=20).contains(&self.beats.len())
            && (100..=1000).contains(&self.blend)
            && self
                .beats
                .iter()
                .all(|b| (500..=15000).contains(b) && *b >= self.blend * 2)
            && (102..=150).contains(&self.zoom)
    }
    fn card(&self) -> TemplateInfo {
        let (width, height) = self.size();
        TemplateInfo {
            path: self.path(),
            name: self.name.clone(),
            width,
            height,
            rate_num: 30,
            rate_den: 1,
            has_poster: false,
            slots: self
                .beats
                .iter()
                .enumerate()
                .map(|(i, ms)| SlotInfo {
                    media_id: format!("m{}", i + 1),
                    name: format!("{} · {}/{}", self.name, i + 1, self.beats.len()),
                    kind: FileKind::Image,
                    seconds: f64::from(*ms) / 1000.0,
                })
                .collect(),
        }
    }
}

fn parse(data: &str) -> Vec<Recipe> {
    let mut ids = std::collections::BTreeSet::new();
    serde_json::from_str::<Vec<Recipe>>(data)
        .unwrap_or_default()
        .into_iter()
        .take(100)
        .filter(|r| r.valid() && ids.insert(r.id.clone()))
        .collect()
}

fn recipes() -> Vec<Recipe> {
    let mut stock = parse(STOCK);
    if let Ok(extra) = EXTRA.read() {
        stock.extend(extra.iter().cloned());
    }
    stock
}

fn portable(bytes: &[u8]) -> Result<Recipe, String> {
    if bytes.len() <= 8192
        && let Ok(recipe) = serde_json::from_slice::<Recipe>(bytes)
        && recipe.valid()
    {
        return Ok(recipe);
    }
    Err("Invalid .cutzi-template".into())
}

fn local_card(recipe: &Recipe) -> Result<TemplateInfo, String> {
    let mut card = recipe.card();
    let data = serde_json::to_string(recipe).map_err(|e| e.to_string())?;
    card.path = format!("cutzi:{}:local:{data}", recipe.transition);
    Ok(card)
}

fn find(path: &str) -> Result<Recipe, String> {
    if let Some((_, data)) = path.split_once(":local:") {
        let recipe = portable(data.as_bytes())?;
        if local_card(&recipe)?.path == path {
            return Ok(recipe);
        }
    }
    recipes()
        .into_iter()
        .find(|r| r.path() == path)
        .ok_or_else(|| "Unknown template".into())
}

/// Only the recipe travels. No paths, user content or executable steps.
pub fn export_recipe(path: &str) -> Result<String, String> {
    serde_json::to_string_pretty(&find(path)?).map_err(|e| e.to_string())
}

/// Keep user recipes in a separate directory. A collision never replaces an edit.
pub fn import_recipe(config: &Path, bytes: &[u8]) -> Result<(), String> {
    use std::{fs, io::Write};
    let recipe = portable(bytes)?;
    let dir = config.join("cutzi-recipes");
    fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let path = dir.join(format!("recipe-{}.json", recipe.id));
    let mut file = fs::OpenOptions::new()
        .create_new(true)
        .write(true)
        .open(&path)
        .map_err(|e| e.to_string())?;
    if let Err(e) = file.write_all(bytes) {
        drop(file);
        let _ = fs::remove_file(path);
        return Err(e.to_string());
    }
    Ok(())
}

pub(super) fn cards(config: &Path) -> Vec<TemplateInfo> {
    let mut list = Vec::new();
    if let Ok(entries) = std::fs::read_dir(config.join("cutzi-recipes")) {
        for entry in entries.flatten().take(200) {
            let mut data = Vec::new();
            if entry.file_type().is_ok_and(|ty| ty.is_file())
                && let Ok(file) = std::fs::File::open(entry.path())
                && file.take(8193).read_to_end(&mut data).is_ok()
                && let Ok(recipe) = portable(&data)
                && let Ok(mut card) = local_card(&recipe)
            {
                card.name = format!("{} · ↓", card.name);
                list.push(card);
            }
        }
    }
    list.sort_by(|a, b| a.name.cmp(&b.name));
    list.extend(recipes().iter().map(Recipe::card));
    list
}

/// Fetch additional recipes on a worker. Existing cards never change under
/// a picker. The stock collection remains available without the network.
pub fn refresh() {
    let Ok(response) = crate::net::get_private(URL, Duration::from_secs(5)) else {
        return;
    };
    let mut body = String::new();
    if response
        .into_reader()
        .take(131073)
        .read_to_string(&mut body)
        .is_err()
        || body.len() > 131072
    {
        return;
    }
    let remote = parse(&body);
    let stock = parse(STOCK);
    if let Ok(mut extra) = EXTRA.write() {
        for recipe in remote {
            if extra.len() < 100 && !stock.iter().chain(extra.iter()).any(|r| r.id == recipe.id) {
                extra.push(recipe);
            }
        }
    }
}

fn apply(doc: &mut Document<Model>, command: Command) -> Result<commands::Applied, String> {
    let (next, result) = commands::made(doc, &command).map_err(|e| e.to_string())?;
    *doc = next;
    Ok(result)
}

fn duration(ms: u32) -> Result<TickDur, String> {
    TickDur::from_display_seconds(f64::from(ms) / 1000.0).ok_or_else(|| "Invalid duration".into())
}

fn build(recipe: &Recipe, mut fills: Vec<SlotFill>) -> Result<Document<Model>, String> {
    let card = recipe.card();
    if fills.len() != card.slots.len() {
        return Err("Choose one photo or video per slot".into());
    }
    let mut doc = Document::new();
    apply(&mut doc, Command::AddTimeline)?;
    let sequence = doc.view.showing.ok_or("Missing timeline")?;
    let frame = Frame {
        width: card.width.try_into().map_err(|_| "Invalid width")?,
        height: card.height.try_into().map_err(|_| "Invalid height")?,
        ..Frame::hd()
    };
    apply(&mut doc, Command::SetTimelineVideo { sequence, frame })?;
    apply(
        &mut doc,
        Command::SetTimelineBackground {
            sequence,
            background: Background::Blur { amount: 0.6 },
        },
    )?;
    let mut at = Tick::ZERO;
    let mut cuts = Vec::new();
    for (i, slot) in card.slots.iter().enumerate() {
        let index = fills
            .iter()
            .position(|f| f.media_id.to_string() == slot.media_id)
            .ok_or("Missing template slot")?;
        let media = fills.swap_remove(index).item;
        if media.kind.has_picture() != Some(true) || media.placeholder || media.path.is_empty() {
            return Err("Choose photos or videos".into());
        }
        let media = apply(&mut doc, Command::AddMedia { media })?
            .created
            .and_then(|id| id.typed())
            .ok_or("Missing media")?;
        let item: ItemId = apply(&mut doc, Command::AddClipAtFirstFree { media, start: at })?
            .created
            .and_then(|id| id.typed())
            .ok_or("Missing clip")?;
        let original = doc.items.get(item).ok_or("Clip unavailable")?.len.dur();
        let wanted = duration(recipe.beats[i])?;
        if original != wanted {
            apply(
                &mut doc,
                Command::TrimClip {
                    item,
                    edge: Edge::Tail,
                    delta: wanted - original,
                    ripple: false,
                },
            )?;
        }
        let length = doc.items.get(item).ok_or("Clip unavailable")?.len.dur();
        if length < duration(200)? {
            return Err(format!("{}: minimum 0.2 s", slot.name));
        }
        let zoom = f64::from(recipe.zoom) / 100.0;
        let key = |property, at, value| Command::SetClipKey {
            item,
            property,
            at,
            value,
            ease: Ease::Bezier {
                x1: 0.42,
                y1: 0.0,
                x2: 0.58,
                y2: 1.0,
            },
        };
        let mut keys = Vec::new();
        let (from, to) = match recipe.motion.as_str() {
            "drift" => {
                let x = if i % 2 == 0 { 0.025 } else { -0.025 };
                keys.push(key(KeyProperty::OffsetX, Tick::ZERO, x));
                keys.push(key(KeyProperty::OffsetX, Tick::ZERO + length, -x));
                (zoom, zoom)
            }
            "pulse" => {
                keys.push(key(
                    KeyProperty::Scale,
                    Tick::ZERO + TickDur::new(length.get() / 2),
                    zoom,
                ));
                (1.0, 1.0)
            }
            "pull" => (zoom, 1.0),
            "alternate" if i % 2 == 1 => (zoom, 1.0),
            _ => (1.0, zoom),
        };
        keys.push(key(KeyProperty::Scale, Tick::ZERO, from));
        keys.push(key(KeyProperty::Scale, Tick::ZERO + length, to));
        apply(&mut doc, Command::Batch { commands: keys })?;
        cuts.push((at, length));
        at += length;
    }
    for pair in cuts.windows(2) {
        let span = duration(recipe.blend)?.min(pair[0].1).min(pair[1].1);
        let len = TickLen::try_from(span).map_err(|_| "Invalid transition")?;
        apply(
            &mut doc,
            Command::AddTransitionClip {
                start: pair[1].0 - TickDur::new(span.get() / 2),
                len: Some(len),
                package: format!("concat.{}", recipe.transition),
                name: recipe.transition.clone(),
                lane: None,
            },
        )?;
    }
    Ok(doc)
}

pub(super) fn instantiate(
    path: &str,
    location: &str,
    name: &str,
    fills: Vec<SlotFill>,
) -> Result<projects::ProjectInfo, String> {
    let recipe = find(path)?;
    let doc = build(&recipe, fills)?;
    let (w, h) = recipe.size();
    let mut unique = name.to_owned();
    for i in 2..=10000 {
        if !Path::new(location)
            .join(projects::folder_name(&unique))
            .exists()
        {
            break;
        }
        unique = format!("{name} {i}");
    }
    let project = projects::create(location, &unique, w, h, 30, 1, [0, 0, 0, 255])?;
    concat_doc::save::save_document(
        &crate::session::document_path(Path::new(&project.path)),
        &doc,
    )
    .map_err(|e| e.to_string())?;
    Ok(project)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_doc::video;
    use concat_doc::model::{Content, MediaKind};
    #[test]
    fn every_edit_has_media_under_each_cut() {
        let recipes = parse(STOCK);
        assert!(recipes.len() >= 20);
        assert_eq!(
            recipes.len(),
            serde_json::from_str::<Vec<Recipe>>(STOCK).unwrap().len()
        );
        for r in recipes {
            let fills = r
                .card()
                .slots
                .iter()
                .enumerate()
                .map(|(i, s)| {
                    let mut item = video(&format!("shot{i}.mp4"), if i == 1 { 0.4 } else { 10.0 });
                    if i % 2 == 0 {
                        item.kind = MediaKind::Image;
                        item.length = None;
                        item.rate = None;
                        item.has_sound = false;
                    }
                    SlotFill {
                        media_id: s.media_id.parse().unwrap(),
                        item,
                    }
                })
                .rev()
                .collect();
            let doc = build(&r, fills).unwrap_or_else(|e| panic!("{}: {e}", r.id));
            assert_eq!(
                doc.items
                    .iter()
                    .filter(|(_, c)| matches!(c.content, Content::Transition(_)))
                    .count(),
                r.beats.len() - 1
            );
            assert_eq!(
                doc.items
                    .iter()
                    .filter(|(_, c)| matches!(c.content, Content::Media(_))
                        && c.picture.scale.is_keyed())
                    .count(),
                r.beats.len()
            );
        }
    }

    #[test]
    fn using_one_template_twice_preserves_both_documents() {
        let home = tempfile::tempdir().unwrap();
        let card = parse(STOCK)[0].card();
        let create = || {
            let fills = card
                .slots
                .iter()
                .enumerate()
                .map(|(i, slot)| SlotFill {
                    media_id: slot.media_id.parse().unwrap(),
                    item: video(&format!("scene-{i}.mp4"), 9.0),
                })
                .collect();
            instantiate(&card.path, &home.path().to_string_lossy(), "Test", fills).unwrap()
        };
        let first = create();
        let second = create();
        assert_ne!(first.path, second.path);
        for project in [first, second] {
            let doc = crate::session::read_document(Path::new(&project.path))
                .unwrap()
                .unwrap();
            assert_eq!(doc.media.iter().count(), card.slots.len());
            assert_eq!(doc.items.iter().count(), card.slots.len() * 2 - 1);
        }
    }

    #[test]
    fn portable_templates_round_trip_without_overwriting() {
        let home = tempfile::tempdir().unwrap();
        let card = parse(STOCK)[0].card();
        let file = export_recipe(&card.path).unwrap();
        import_recipe(home.path(), file.as_bytes()).unwrap();
        assert!(import_recipe(home.path(), file.as_bytes()).is_err());
        let installed = cards(home.path());
        assert_eq!(export_recipe(&installed[0].path).unwrap(), file);
        assert!(
            import_recipe(
                home.path(),
                file.replace("cinematic-memories", "../invalid").as_bytes()
            )
            .is_err()
        );
        assert!(import_recipe(home.path(), &[0; 8193]).is_err());
    }

    #[test]
    fn invalid_downloads_and_incomplete_inputs_are_rejected() {
        assert!(parse("bad").is_empty());
        let mut r = parse(STOCK).remove(0);
        assert!(build(&r, vec![]).is_err());
        r.transition = "../other".into();
        assert!(!r.valid());
    }
}
