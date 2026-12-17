// SPDX-License-Identifier: AGPL-3.0-or-later
//! Text-only Motion Graphics skill. Provider replies never contain executable editor commands.
use crate::{
    Session,
    ai::{self, Error, Provider},
    skills::colour,
};
use concat_doc::{
    Document, Origin, Tick, TickDur, TickLen,
    commands::{self, Command, KeyProperty, MIN_LEN},
    model::{Content, Ease, ItemId, LaneId, MediaKind, Model, Motion, Move, Title},
};
use serde::Deserialize;
use serde_json::json;

/// Frozen inputs taken before handing work to the network thread.
pub struct Request {
    doc: Document<Model>,
    path: String,
    clips: Vec<ItemId>,
    data: serde_json::Value,
    end: f64,
}

/// A dry-run edit for one specific project revision.
pub struct Preview {
    doc: Document<Model>,
    path: String,
    lanes: Vec<LaneId>,
    command: Command,
    /// Complete, human-readable list of operations, without provider commentary.
    pub summary: String,
}

impl Preview {
    /// Recheck the target and current locks just before committing.
    pub fn command(&self, session: &Session, locked: impl Fn(LaneId) -> bool) -> Option<Command> {
        (session.path() == self.path
            && Document::ptr_eq(&self.doc, &session.document())
            && !self.lanes.iter().copied().any(locked))
        .then(|| self.command.clone())
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Plan {
    edits: Vec<Edit>,
}
#[derive(Deserialize)]
#[serde(tag = "op", rename_all = "snake_case", deny_unknown_fields)]
enum Edit {
    Title {
        at: f64,
        duration: f64,
        text: String,
        motion: String,
        color: String,
        position: String,
    },
    Zoom {
        clip: usize,
        factor: f64,
    },
    Split {
        clip: usize,
        at: f64,
    },
    Cut {
        clip: usize,
        start: f64,
        end: f64,
    },
}

impl Request {
    /// Only timings, media types and title/caption text go into the provider payload.
    pub fn new(session: &Session, prompt: &str) -> Result<Self, Error> {
        if prompt.trim().is_empty() || prompt.chars().count() > 2000 {
            return Err(Error::Invalid);
        }
        let seq = session.showing().ok_or(Error::Invalid)?;
        let doc = session.document();
        let mut clips = Vec::new();
        let mut rows = Vec::new();
        let mut end = 0f64;
        for (lane, _) in doc.lanes.index().of(seq) {
            for (id, _, _) in doc.items.index().on_lane(lane) {
                let item = doc.items.get(id).ok_or(Error::Invalid)?;
                let start = item.start.display_seconds();
                let stop = (item.start + item.len).display_seconds();
                let mut row = json!({"start":start,"end":stop});
                match &item.content {
                    Content::Media(cut) => {
                        let Some(media) = doc.media.get(cut.media) else {
                            continue;
                        };
                        row["type"] = json!(match media.kind {
                            MediaKind::Audio => "audio",
                            MediaKind::Video => "video",
                            MediaKind::Image => "image",
                            _ => continue,
                        });
                        clips.push(id);
                        row["clip"] = json!(clips.len());
                        end = end.max(stop);
                    }
                    Content::Title(title) => {
                        row["caption"] = json!(title.content.chars().take(240).collect::<String>());
                    }
                    _ => continue,
                }
                rows.push(row);
                if rows.len() > 500 {
                    return Err(Error::Invalid);
                }
            }
        }
        if clips.is_empty() {
            return Err(Error::Invalid);
        }
        rows.sort_by(|a, b| {
            a["start"]
                .as_f64()
                .partial_cmp(&b["start"].as_f64())
                .unwrap_or(std::cmp::Ordering::Equal)
        });
        Ok(Self {
            doc,
            path: session.path().into(),
            clips,
            end,
            data: json!({"request":prompt,"timeline":rows}),
        })
    }

    /// Blocking call. Neither credentials nor raw replies are retained in the preview.
    pub fn generate(self, provider: i32, model: &str, key: &str) -> Result<Preview, Error> {
        let provider = match provider {
            0 => Provider::OpenRouter,
            1 => Provider::OpenAi,
            2 => Provider::Gemini,
            3 => Provider::Claude,
            _ => return Err(Error::Invalid),
        };
        let response = ai::propose(provider, model, key, &self.data)?;
        self.compile(serde_json::from_value(response).map_err(|_| Error::Response)?)
            .ok_or(Error::Response)
    }

    fn compile(self, plan: Plan) -> Option<Preview> {
        if !(1..=16).contains(&plan.edits.len()) {
            return None;
        }
        let mut commands = Vec::new();
        let mut summary = Vec::new();
        let mut lanes = Vec::new();
        let mut used = Vec::new();
        let mut spans: Vec<(f64, f64)> = Vec::new();
        for edit in plan.edits {
            let number = match &edit {
                Edit::Title {
                    at,
                    duration,
                    text,
                    motion,
                    color,
                    position,
                } => {
                    let end = at + duration;
                    if *at < 0.
                        || end > self.end + 0.00001
                        || !(0.6..=10.).contains(duration)
                        || text.trim().is_empty()
                        || text.chars().count() > 96
                        || text.chars().any(char::is_control)
                        || !matches!(motion.as_str(), "pop" | "slide-left" | "fade")
                        || spans.iter().any(|&(a, b)| *at < b && end > a)
                    {
                        return None;
                    }
                    spans.push((*at, end));
                    let y = match position.as_str() {
                        "center" => 0.,
                        "lower" => 0.26,
                        _ => return None,
                    };
                    let len = |s| TickLen::try_from(TickDur::from_display_seconds(s)?).ok();
                    commands.push(Command::AnimatedTitle {
                        start: Tick::from_display_seconds(*at)?,
                        len: len(*duration)?,
                        y,
                        title: Box::new(Title {
                            content: text.clone(),
                            font_size: 0.06,
                            max_width: 0.82,
                            color: colour(color)?,
                            plate: Some(colour("#141624")?),
                            plate_padding_x: 0.018,
                            plate_padding_y: 0.01,
                            plate_radius: 0.012,
                            ..Default::default()
                        }),
                        motion: Motion {
                            enter: Some(Move {
                                name: motion.clone(),
                                len: len(0.24)?,
                            }),
                            exit: Some(Move {
                                name: "fade".into(),
                                len: len(0.16)?,
                            }),
                            repeat: None,
                        },
                    });
                    summary.push(format!(
                        "T {at:.2}–{end:.2}s · {motion} · {position} · {color} · {text}"
                    ));
                    continue;
                }
                Edit::Zoom { clip, .. } | Edit::Split { clip, .. } | Edit::Cut { clip, .. } => {
                    *clip
                }
            };
            let id = *self.clips.get(number.checked_sub(1)?)?;
            let item = self.doc.items.get(id)?;
            if used.contains(&id) || item.link.is_some() {
                return None;
            }
            used.push(id);

            let inside = |s| {
                let t = Tick::from_display_seconds(s)?;
                (t >= item.start + MIN_LEN && t <= item.start + item.len - MIN_LEN).then_some(t)
            };
            match edit {
                Edit::Zoom { factor, .. } => {
                    let Content::Media(cut) = &item.content else {
                        return None;
                    };
                    let scale = &item.picture.scale;
                    if self.doc.media.get(cut.media)?.kind == MediaKind::Audio
                        || !(1.01..=1.5).contains(&factor)
                        || scale.is_keyed()
                        || scale.value * factor > 8.
                    {
                        return None;
                    }
                    for (at, value) in [
                        (item.offset, scale.value),
                        (item.offset + item.len, scale.value * factor),
                    ] {
                        commands.push(Command::SetClipKey {
                            item: id,
                            property: KeyProperty::Scale,
                            at,
                            value,
                            ease: Ease::Bezier {
                                x1: 0.42,
                                y1: 0.,
                                x2: 0.58,
                                y2: 1.,
                            },
                        });
                    }
                    summary.push(format!(
                        "#{number} · {:.2}s · 🔍 ×{factor:.2}",
                        item.start.display_seconds()
                    ));
                }
                Edit::Split { at, .. } => {
                    commands.push(Command::SplitClips {
                        items: vec![id],
                        at: inside(at)?,
                    });
                    summary.push(format!("#{number} · ✂ {at:.2}s"));
                }
                Edit::Cut { start, end, .. } if start < end => {
                    commands.push(Command::CutClipRange {
                        item: id,
                        start: inside(start)?,
                        end: inside(end)?,
                        ripple: false,
                    });
                    summary.push(format!("#{number} · ✂ − {start:.2}–{end:.2}s"));
                }
                _ => return None,
            }
        }
        let command = Command::Batch { commands };
        let commit = commands::run(&self.doc, &command, Origin(0)).ok()?.commit?;
        // Include generated title lanes and dependent caption changes in the lock check.
        for id in commit.changes().items.ids() {
            for doc in [&self.doc, commit.document()] {
                if let Some(item) = doc.items.get(id) {
                    lanes.push(item.lane);
                }
            }
        }
        Some(Preview {
            doc: self.doc,
            path: self.path,
            lanes,
            command,
            summary: summary.join("\n"),
        })
    }
}

#[test]
fn rejects_unlisted_operations_and_fields() {
    for bad in [
        r#"{"edits":[{"op":"run"}]}"#,
        r#"{"edits":[{"op":"split","clip":1,"at":1,"path":"x"}]}"#,
    ] {
        assert!(serde_json::from_str::<Plan>(bad).is_err());
    }
}

#[test]
fn preview_is_private_atomic_and_bound_to_the_source_revision() {
    use crate::{
        projects,
        test_doc::{at, video},
    };
    let dir = tempfile::tempdir().unwrap();
    let info = projects::create(
        &dir.path().to_string_lossy(),
        "Test",
        1280,
        720,
        30,
        1,
        [0, 0, 0, 255],
    )
    .unwrap();
    let mut session = Session::open_info(&info).unwrap();
    session
        .apply(&Command::AddMedia {
            media: video("/private/secret.mp4", 8.0),
        })
        .unwrap();
    let media = session.document().media.ids().next().unwrap();
    session
        .apply(&Command::AddClipAtFirstFree {
            media,
            start: at(0.0),
        })
        .unwrap();
    let before = session.document();
    let request = || Request::new(&session, "أضف عنوانًا").unwrap();
    let title = json!({"op":"title","at":1.0,"duration":2.5,"text":"البداية","motion":"pop","color":"#CEFF40","position":"lower"});
    assert!(!request().data.to_string().contains("secret"));
    let bad = json!({"edits":[title,{"op":"split","clip":1,"at":90.0}]});
    assert!(
        request()
            .compile(serde_json::from_value(bad).unwrap())
            .is_none()
    );
    let good = json!({"edits":[title,{"op":"zoom","clip":1,"factor":1.2}]});
    let preview = request()
        .compile(serde_json::from_value(good).unwrap())
        .unwrap();
    assert!(preview.command(&session, |_| true).is_none());
    assert!(Document::ptr_eq(&before, &session.document()));
    let command = preview.command(&session, |_| false).unwrap();
    session.apply(&command).unwrap();
    assert!(preview.command(&session, |_| false).is_none());
    let after = session.document();
    assert!(after.items.ids().any(|id| {
        let item = after.items.get(id).unwrap();
        matches!(&item.content,Content::Title(t) if t.content=="البداية")
            && item
                .picture
                .motion
                .enter
                .as_ref()
                .is_some_and(|m| m.name == "pop")
    }));
    session.undo().unwrap();
    assert!(before.same_content(&session.document()));
}
