// SPDX-License-Identifier: AGPL-3.0-or-later

//! Local, declarative timeline recipes shared by desktop and Android.

use std::{
    fs,
    io::{Read, Write},
    num::NonZeroU32,
    path::Path,
};

use concat_doc::{
    Tick, TickDur, TickLen,
    commands::{Command, KeyProperty, MIN_LEN},
    model::{
        Color, Content, Ease, ItemId, ShapeKind, ShapeStyle, Speed, SpeedPoint, TimeMap, Title,
    },
};
use serde::{Deserialize, Serialize};

use crate::session::Session;

const MAX_MANIFEST: u64 = 64 * 1024;
const BUILTIN: &str = r##"{"version":1,"id":"builtin-vertical","name":"Vertical intro","steps":[{"type":"frame","width":1080,"height":1920},{"type":"title","text":"Your story starts here","seconds":3,"color":"#ffffff","size":0.065}]}"##;
const QUICK_CUT: &str =
    r#"{"version":1,"id":"builtin-quick-cut","name":"Cut at playhead","steps":[{"type":"split"}]}"#;

const DESIGN: &str = r##"{"version":1,"id":"builtin-title-card","name":"Title card","steps":[{"type":"shape","kind":"rectangle","seconds":3,"color":"#202136","width":0.55,"height":0.20},{"type":"title","text":"Chapter one","seconds":3,"color":"#ffffff","size":0.065}]}"##;

/// A published recipe. Only the declared operations below can run.
#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Skill {
    version: u32,
    /// Stable package identifier.
    pub id: String,
    /// Name to display in the library.
    pub name: String,
    /// The steps shown before applying.
    pub steps: Vec<Step>,
}

/// An editing operation supported by format version one.
#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(tag = "type", rename_all = "camelCase", deny_unknown_fields)]
pub enum Step {
    /// Set frame size while retaining color space and frame rate.
    Frame {
        /// Output width in pixels.
        width: u32,
        /// Output height in pixels.
        height: u32,
    },
    /// Add a styled title at the playhead.
    Title {
        /// Words displayed on the timeline.
        text: String,
        /// Duration of the overlay in seconds.
        seconds: f64,
        /// Fill colour in #RRGGBB format.
        color: String,
        /// Font size as a fraction of frame height.
        size: f64,
    },
    /// Add a colored shape at the playhead.
    Shape {
        /// Figure to draw.
        kind: Figure,
        /// Duration of the overlay in seconds.
        seconds: f64,
        /// Fill colour in #RRGGBB format.
        color: String,
        /// Width relative to frame height.
        width: f64,
        /// Height relative to frame height.
        height: f64,
    },
    /// Animate scale over the visible clip from its current value.
    PushIn {
        /// Final scale relative to the starting scale.
        factor: f64,
    },
    /// Slow the middle while compensating at the ends.
    SpeedDip {
        /// Playback speed at the middle of the clip.
        minimum: f64,
    },
    /// Split the chosen clip at the playhead.
    Split,
    /// Remove an interior range relative to the chosen clip's start.
    Cut {
        /// Start in seconds from the beginning of the clip.
        from: f64,
        /// End in seconds from the beginning of the clip.
        to: f64,
        #[serde(default)]
        /// Close the gap after removing this range.
        ripple: bool,
    },
}

/// Shapes supported by a version-one recipe.
#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Figure {
    /// A rounded rectangle.
    Rectangle,
    /// An ellipse.
    Circle,
    /// A triangle.
    Triangle,
    /// A star.
    Star,
}

pub(crate) fn colour(value: &str) -> Option<Color> {
    let hex = value.strip_prefix('#')?;
    if hex.len() != 6 || !hex.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    let byte = |at| u8::from_str_radix(&hex[at..at + 2], 16).ok();
    Some(Color {
        r: byte(0)?,
        g: byte(2)?,
        b: byte(4)?,
        a: 255,
    })
}

fn decode(bytes: &[u8]) -> Result<Skill, String> {
    let s: Skill = serde_json::from_slice(bytes).map_err(|error| error.to_string())?;
    if s.version != 1
        || s.id.is_empty()
        || s.id.len() > 64
        || !s
            .id
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
        || s.name.trim().is_empty()
        || s.name.len() > 160
        || s.steps.is_empty()
        || s.steps.len() > 16
    {
        return Err("Invalid skill manifest".into());
    }
    let mut cuts = 0;
    for step in &s.steps {
        match step {
            Step::Frame { width, height }
                if [width, height]
                    .into_iter()
                    .all(|v| (16..=7680).contains(v) && v % 2 == 0) => {}
            Step::Title {
                text,
                seconds,
                color,
                size,
            } if !text.trim().is_empty()
                && text.len() <= 1000
                && (0.25..=60.0).contains(seconds)
                && colour(color).is_some()
                && (0.01..=0.25).contains(size) => {}
            Step::Shape {
                seconds,
                color,
                width,
                height,
                ..
            } if (0.25..=60.0).contains(seconds)
                && colour(color).is_some()
                && (0.01..=3.0).contains(width)
                && (0.01..=3.0).contains(height) => {}
            Step::PushIn { factor } if (1.01..=2.0).contains(factor) => {}
            Step::SpeedDip { minimum } if (0.25..=0.95).contains(minimum) => {}
            Step::Split => cuts += 1,
            Step::Cut { from, to, .. } if (0.0..*to).contains(from) && *to <= 86_400.0 => cuts += 1,
            _ => return Err("Invalid skill step".into()),
        }
    }
    if cuts > 1 {
        return Err("A skill may contain one cut or split".into());
    }
    Ok(s)
}

/// Reads the stock and locally installed recipes.
pub fn list(config: &Path) -> Vec<Skill> {
    let mut skills = vec![
        decode(BUILTIN.as_bytes()).expect("stock vertical recipe"),
        decode(QUICK_CUT.as_bytes()).expect("stock cut recipe"),
        decode(DESIGN.as_bytes()).expect("stock title card"),
    ];
    skills.push(decode(br#"{"version":1,"id":"builtin-push-in","name":"Smooth push-in","steps":[{"type":"pushIn","factor":1.2}]}"#).expect("stock push-in"));
    skills.push(decode(br#"{"version":1,"id":"builtin-speed-dip","name":"Speed dip","steps":[{"type":"speedDip","minimum":0.5}]}"#).expect("stock speed dip"));
    let mut installed = Vec::new();
    if let Ok(files) = fs::read_dir(config.join("skills")) {
        for entry in files.flatten() {
            if entry.path().extension().is_none_or(|ext| ext != "json") {
                continue;
            }
            if let Ok(bytes) = read_manifest(&entry.path())
                && let Ok(skill) = decode(&bytes)
                && !skill.id.starts_with("builtin-")
            {
                installed.push(skill);
            }
        }
    }
    installed.sort_by(|a, b| a.name.cmp(&b.name).then(a.id.cmp(&b.id)));
    skills.extend(installed);
    skills
}

fn read_manifest(path: &Path) -> Result<Vec<u8>, std::io::Error> {
    let mut bytes = Vec::new();
    fs::File::open(path)?
        .take(MAX_MANIFEST + 1)
        .read_to_end(&mut bytes)?;
    if bytes.len() as u64 > MAX_MANIFEST {
        return Err(std::io::Error::other("Skill manifest is too large"));
    }
    Ok(bytes)
}

/// Installs a version-one ZIP recipe. Nothing is extracted to its supplied paths.
pub fn install(config: &Path, path: &Path) -> Result<Skill, String> {
    let file = fs::File::open(path).map_err(|e| e.to_string())?;
    if file.metadata().map_err(|e| e.to_string())?.len() > 1024 * 1024 {
        return Err("Skill ZIP is too large".into());
    }
    let mut archive = zip::ZipArchive::new(file).map_err(|e| e.to_string())?;
    if archive.len() != 1 {
        return Err("The ZIP must contain one skill.json file".into());
    }
    let entry = archive.by_name("skill.json").map_err(|e| e.to_string())?;
    if entry.size() > MAX_MANIFEST {
        return Err("Skill manifest is too large".into());
    }
    let mut bytes = Vec::new();
    entry
        .take(MAX_MANIFEST + 1)
        .read_to_end(&mut bytes)
        .map_err(|e| e.to_string())?;
    if bytes.len() as u64 > MAX_MANIFEST {
        return Err("Skill manifest is too large".into());
    }
    let skill = decode(&bytes)?;
    if skill.id.starts_with("builtin-") {
        return Err("This skill name is reserved".into());
    }
    let dir = config.join("skills");
    fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let file = dir.join(format!("{}.json", skill.id));
    let mut output = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&file)
        .map_err(|e| e.to_string())?;
    if let Err(error) = output.write_all(&bytes) {
        drop(output);
        let _ = fs::remove_file(file);
        return Err(error.to_string());
    }
    Ok(skill)
}

/// Builds a batch for the current timeline. A failed operation leaves the edit unchanged.
pub fn plan(
    session: &Session,
    skill: &Skill,
    seconds: f64,
    selected: Option<ItemId>,
) -> Result<Command, String> {
    let sequence = session.showing().ok_or("Open a timeline first")?;
    let at = Tick::from_display_seconds(seconds.max(0.0)).ok_or("Invalid playhead")?;
    let doc = session.document();
    let mut frame = session.frame();
    let clip = || {
        doc.lanes
            .index()
            .of(sequence)
            .flat_map(|(lane, _)| doc.items.index().on_lane(lane))
            .filter_map(|(id, _, _)| doc.items.get(id).map(|item| (id, item)))
            .find(|(id, item)| {
                matches!(&item.content, Content::Media(_))
                    && selected.map_or(item.start <= at && at < item.start + item.len, |selected| {
                        *id == selected
                    })
            })
            .ok_or("Select a media clip or move the playhead onto one")
    };
    let mut commands = Vec::new();
    for step in &skill.steps {
        commands.push(match step {
            Step::Frame { width, height } => {
                frame.width = NonZeroU32::new(*width).ok_or("Invalid width")?;
                frame.height = NonZeroU32::new(*height).ok_or("Invalid height")?;
                Command::SetTimelineVideo {
                    sequence,
                    frame: frame.clone(),
                }
            }
            Step::Title {
                text,
                seconds,
                color,
                size,
            } => Command::AddTextClip {
                start: at,
                len: TickDur::from_display_seconds(*seconds)
                    .and_then(|d| TickLen::try_from(d).ok()),
                lane: None,
                above: true,
                offset_y: None,
                title: Some(Title {
                    content: text.clone(),
                    color: colour(color).ok_or("Invalid title colour")?,
                    font_size: *size,
                    ..Title::default()
                }),
            },
            Step::Shape {
                kind,
                seconds,
                color,
                width,
                height,
            } => Command::AddShapeClip {
                start: at,
                len: TickDur::from_display_seconds(*seconds)
                    .and_then(|d| TickLen::try_from(d).ok()),
                name: skill.name.clone(),
                style: Some(ShapeStyle {
                    kind: match kind {
                        Figure::Rectangle => ShapeKind::Square,
                        Figure::Circle => ShapeKind::Circle,
                        Figure::Triangle => ShapeKind::Triangle,
                        Figure::Star => ShapeKind::Star,
                    },
                    width: *width,
                    height: *height,
                    fill: colour(color),
                    corner_radius: 0.15,
                    ..ShapeStyle::default()
                }),
                lane: None,
                above: true,
            },
            Step::PushIn { factor } => {
                let (item, clip) = clip()?;
                let scale = &clip.picture.scale;
                if scale.is_keyed() || scale.value * factor > 8.0 {
                    return Err("Choose a clip without scale keys and with room to zoom".into());
                }
                let key = |at, value| Command::SetClipKey {
                    item,
                    property: KeyProperty::Scale,
                    at,
                    value,
                    ease: Ease::Bezier {
                        x1: 0.42,
                        y1: 0.0,
                        x2: 0.58,
                        y2: 1.0,
                    },
                };
                Command::Batch {
                    commands: vec![
                        key(clip.offset, scale.value),
                        key(clip.offset + clip.len, scale.value * factor),
                    ],
                }
            }
            Step::SpeedDip { minimum } => {
                let (item, clip) = clip()?;
                let Content::Media(media) = &clip.content else {
                    unreachable!()
                };
                if !matches!(&media.time, TimeMap::Linear {speed,..} if *speed == Speed::NORMAL) {
                    return Err("Choose a normal speed clip without a speed curve".into());
                }
                Command::SetClipSpeedCurve {
                    item,
                    ripple: false,
                    curve: Some(dip(*minimum)),
                }
            }
            Step::Split => {
                let (item, clip) = clip()?;
                if at < clip.start + MIN_LEN || at > clip.start + clip.len - MIN_LEN {
                    return Err("Move the playhead away from the clip edges".into());
                }
                Command::SplitClips {
                    items: vec![item],
                    at,
                }
            }
            Step::Cut { from, to, ripple } => {
                let (item, clip) = clip()?;
                let start =
                    clip.start + TickDur::from_display_seconds(*from).ok_or("Invalid cut start")?;
                let end =
                    clip.start + TickDur::from_display_seconds(*to).ok_or("Invalid cut end")?;
                if start < clip.start + MIN_LEN
                    || end > clip.start + clip.len - MIN_LEN
                    || end <= start
                {
                    return Err("The cut must fit inside the clip".into());
                }
                Command::CutClipRange {
                    item,
                    start,
                    end,
                    ripple: *ripple,
                }
            }
        });
    }
    Ok(Command::Batch { commands })
}

// The two symmetric cubic segments average 1x, preserving clip duration.
fn dip(minimum: f64) -> Vec<SpeedPoint> {
    [(0.0, 2.0 - minimum), (0.5, minimum), (1.0, 2.0 - minimum)]
        .into_iter()
        .map(|(at, speed)| SpeedPoint {
            at,
            speed,
            slope: Some(0.0),
        })
        .collect()
}

impl Skill {
    /// Compact preview of the values that the recipe will use.
    pub fn summary(&self) -> String {
        self.steps
            .iter()
            .map(|step| match step {
                Step::Frame { width, height } => format!("{width} × {height}"),
                Step::Title {
                    text,
                    seconds,
                    color,
                    size,
                } => format!("“{text}” · {seconds}s · {color} · {}%", size * 100.0),
                Step::Shape {
                    kind,
                    seconds,
                    color,
                    ..
                } => {
                    let icon = match kind {
                        Figure::Rectangle => "▰",
                        Figure::Circle => "●",
                        Figure::Triangle => "▲",
                        Figure::Star => "★",
                    };
                    format!("{icon} · {seconds}s · {color}")
                }
                Step::PushIn { factor } => format!("100% → {:.0}%", factor * 100.0),
                Step::SpeedDip { minimum } => {
                    format!("{:.2}× → {minimum}× → {:.2}×", 2.0 - minimum, 2.0 - minimum)
                }
                Step::Split => "✂ ↕".into(),
                Step::Cut { from, to, ripple } => {
                    format!("✂ {from}–{to}s{}", if *ripple { " ↤" } else { "" })
                }
            })
            .collect::<Vec<_>>()
            .join("\n")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use zip::{ZipWriter, write::SimpleFileOptions};

    #[test]
    fn rejects_invalid_motion_and_limits_the_speed_dip() {
        for step in [
            r#"{"type":"pushIn","factor":3}"#,
            r#"{"type":"speedDip","minimum":0}"#,
        ] {
            assert!(decode(QUICK_CUT.replace(r#"{"type":"split"}"#, step).as_bytes()).is_err());
        }
        let points = dip(0.5);
        assert_eq!(points[0].speed + points[1].speed, 2.0);
        assert_eq!(points[2].speed, points[0].speed);
    }

    fn package(path: &Path, entries: &[(&str, &str)]) {
        let mut zip = ZipWriter::new(fs::File::create(path).unwrap());
        for (name, contents) in entries {
            zip.start_file(*name, SimpleFileOptions::default()).unwrap();
            zip.write_all(contents.as_bytes()).unwrap();
        }
        zip.finish().unwrap();
    }

    #[test]
    fn imports_recipe_without_overwriting_an_existing_id() {
        let temp = tempfile::tempdir().unwrap();
        let zip = temp.path().join("recipe.zip");
        let manifest = BUILTIN.replace("builtin-vertical", "creator-vertical");
        package(&zip, &[("skill.json", &manifest)]);
        let before = list(temp.path()).len();
        let installed = install(temp.path(), &zip).unwrap();
        assert_eq!(installed.id, "creator-vertical");
        assert_eq!(list(temp.path()).len(), before + 1);
        assert!(install(temp.path(), &zip).is_err());
    }

    #[test]
    fn rejects_path_components_and_unexpected_entries() {
        let temp = tempfile::tempdir().unwrap();
        let zip = temp.path().join("recipe.zip");
        let manifest = BUILTIN.replace("builtin-vertical", "../outside");
        package(&zip, &[("skill.json", &manifest)]);
        assert!(install(temp.path(), &zip).is_err());
        let manifest = BUILTIN.replace("builtin-vertical", "creator-vertical");
        package(&zip, &[("skill.json", &manifest), ("../outside", "extra")]);
        assert!(install(temp.path(), &zip).is_err());
        assert!(!temp.path().join("skills").exists());
    }
}
