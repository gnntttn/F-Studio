// SPDX-License-Identifier: AGPL-3.0-or-later

use std::collections::HashSet;
use std::num::NonZeroU32;

use concat_doc::commands::{self, CaptionEdit, ClipMove, Command, Edge, ItemPatch, MIN_LEN};
use concat_doc::document::{Document, Origin};
use concat_doc::model::{ItemId, LaneId, MediaId, Model, Title};
use concat_host::ai::{self, Error, Provider};
use serde::Deserialize;
use serde_json::{Value, json};

use crate::doc_view as view;
use crate::host::spawn_long;
use crate::i18n::{t, tf};
use crate::panes::{Msg, settings::SettingsMsg};
use crate::studio::Studio;

#[derive(Clone)]
pub struct Request {
    pub provider: i32,
    pub model: String,
    pub key: String,
    pub prompt: String,
}

impl std::fmt::Debug for Request {
    fn fmt(&self, out: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        out.write_str("AI edit request")
    }
}

#[derive(Clone)]
pub struct Reply {
    snapshot: Document<Model>,
    clips: Vec<ItemId>,
    gifs: Vec<MediaId>,
    plan: Result<Plan, Error>,
}

impl std::fmt::Debug for Reply {
    fn fmt(&self, out: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        out.write_str("AI edit reply")
    }
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Plan {
    edits: Vec<Edit>,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(tag = "op", rename_all = "snake_case", deny_unknown_fields)]
enum Edit {
    Split {
        clip: usize,
        at: f64,
    },
    CutRange {
        clip: usize,
        start: f64,
        end: f64,
    },
    OverlayText {
        text: String,
        at: f64,
        duration: f64,
    },
    Effect {
        clip: usize,
        effect: PictureEffect,
    },
    Gif {
        asset: usize,
        at: f64,
    },
    Remove {
        clip: usize,
    },
    Move {
        clip: usize,
        at: f64,
    },
    TrimStart {
        clip: usize,
        duration: f64,
    },
    TrimEnd {
        clip: usize,
        duration: f64,
    },
    Caption {
        clip: usize,
        text: String,
    },
    Resize {
        width: u32,
        height: u32,
    },
}

#[derive(Clone, Copy, Debug, Deserialize)]
#[serde(rename_all = "snake_case")]
enum PictureEffect {
    Noir,
    Vintage,
    Vignette,
}

impl PictureEffect {
    fn package(self) -> &'static str {
        match self {
            Self::Noir => "concat.noir",
            Self::Vintage => "concat.vintage",
            Self::Vignette => "concat.vignette",
        }
    }

    fn label(self) -> &'static str {
        match self {
            Self::Noir => "Noir",
            Self::Vintage => "Vintage",
            Self::Vignette => "Vignette",
        }
    }
}

#[derive(Default)]
pub struct Assistant {
    pub busy: bool,
    state: State,
}

#[derive(Default)]
enum State {
    #[default]
    Idle,
    Invalid,
    Error(Error),
    Stale,
    Empty,
    Applied,
    Preview {
        reply: Reply,
        rows: Vec<Edit>,
    },
}

impl Assistant {
    pub fn can_apply(&self) -> bool {
        matches!(self.state, State::Preview { .. })
    }

    pub fn status(&self) -> String {
        if self.busy {
            return t("ai.working");
        }
        match &self.state {
            State::Idle => String::new(),
            State::Invalid | State::Error(Error::Invalid) => t("ai.invalid"),
            State::Error(Error::Response) => t("ai.invalidPlan"),
            State::Error(Error::Network) => t("ai.network"),
            State::Error(Error::Status(code)) => tf("ai.providerError", &[code]),
            State::Stale => t("ai.stale"),
            State::Empty => t("ai.noEdits"),
            State::Applied => t("ai.applied"),
            State::Preview { rows, reply } => rows
                .iter()
                .map(|edit| edit.describe(reply))
                .collect::<Vec<_>>()
                .join("\n"),
        }
    }

    pub fn request(&mut self, studio: &mut Studio, request: Request) {
        if self.busy {
            return;
        }
        let provider = match request.provider {
            0 => Provider::OpenRouter,
            1 => Provider::OpenAi,
            2 => Provider::Gemini,
            3 => Provider::Claude,
            _ => return,
        };
        let prompt = request.prompt.trim();
        if studio.session.is_none() || prompt.is_empty() || prompt.len() > 8000 {
            self.state = State::Invalid;
            return;
        }
        studio.flush_commit();
        let snapshot = studio.document_snapshot();
        let Some(sequence) = view::sequence(&snapshot) else {
            self.state = State::Invalid;
            return;
        };
        let mut items = view::items(&snapshot);
        items.sort_by_key(|(_, item)| {
            (item.start, std::cmp::Reverse(studio.row_of_lane(item.lane)))
        });
        if items.len() > 500 {
            self.state = State::Invalid;
            return;
        }
        let mut clips = Vec::with_capacity(items.len());
        let timeline: Vec<Value> = items.iter().enumerate().map(|(index, (id, item))| {
            clips.push(*id);
            let caption = view::lane(&snapshot, item.lane)
                .filter(|lane| lane.captions.is_some())
                .and_then(|_| view::title(item));
            json!({
                "clip": index + 1,
                "lane": studio.row_of_lane(item.lane) + 1,
                "kind": format!("{:?}", view::kind(&snapshot, item)),
                "start": view::secs(item.start),
                "end": view::secs(view::end(item)),
                "locked": studio.lane_locked(item.lane),
                "caption": caption.map(|title| title.content.chars().take(500).collect::<String>()),
            })
        }).collect();

        let gifs = gif_ids(&snapshot);
        let gif_assets: Vec<_> = gifs
            .iter()
            .enumerate()
            .map(|(index, id)| {
                json!({"asset": index + 1, "seconds": view::media(&snapshot, *id)
                .and_then(|media| media.length).map(view::len_secs)})
            })
            .collect();

        let input = json!({
            "request":prompt, "width":sequence.frame.width.get(), "height":sequence.frame.height.get(),
            "playhead":studio.playhead, "timeline":timeline, "gif_assets":gif_assets
        });
        self.state = State::Idle;
        self.busy = true;
        spawn_long(
            move || {
                let plan = ai::propose(provider, &request.model, &request.key, &input)
                    .and_then(|value| serde_json::from_value(value).map_err(|_| Error::Response));
                Reply {
                    snapshot,
                    clips,
                    gifs,
                    plan,
                }
            },
            |studio, _, _, reply| studio.handle(Msg::Settings(SettingsMsg::AiReply(reply))),
        );
    }

    pub fn reply(&mut self, studio: &Studio, reply: Reply) {
        self.busy = false;
        self.state = match &reply.plan {
            Err(error) => State::Error(*error),
            Ok(_) if !Document::ptr_eq(&studio.document_snapshot(), &reply.snapshot) => {
                State::Stale
            }
            Ok(plan) if plan.edits.is_empty() => State::Empty,
            Ok(plan)
                if plan
                    .compile(&reply, |lane| studio.lane_locked(lane))
                    .is_some() =>
            {
                State::Preview {
                    rows: plan.edits.clone(),
                    reply,
                }
            }
            Ok(_) => State::Error(Error::Response),
        };
    }

    pub fn apply(&mut self, studio: &mut Studio) -> bool {
        let State::Preview { reply, .. } = std::mem::take(&mut self.state) else {
            return false;
        };
        studio.flush_commit();
        if !Document::ptr_eq(&studio.document_snapshot(), &reply.snapshot) {
            self.state = State::Stale;
            return false;
        }
        let Some(command) = reply
            .plan
            .as_ref()
            .ok()
            .and_then(|plan| plan.compile(&reply, |lane| studio.lane_locked(lane)))
        else {
            self.state = State::Error(Error::Response);
            return false;
        };
        studio.apply(command);
        if Document::ptr_eq(&studio.document_snapshot(), &reply.snapshot) {
            self.state = State::Error(Error::Response);
            return false;
        }
        self.state = State::Applied;
        true
    }
}

impl Plan {
    fn compile(&self, reply: &Reply, lane_locked: impl Fn(LaneId) -> bool) -> Option<Command> {
        if self.edits.is_empty() || self.edits.len() > 20 {
            return None;
        }
        let doc = &reply.snapshot;
        let mut commands = Vec::new();
        let mut touched = HashSet::new();
        let mut moves = Vec::new();
        let mut resized = false;
        let mut splits: Vec<(ItemId, f64)> = Vec::new();
        let mut seen_effects = HashSet::new();
        for edit in &self.edits {
            let clip = match edit {
                Edit::OverlayText { text, at, duration }
                    if valid_text(text) && valid_time(*at) && (0.1..=600.0).contains(duration) =>
                {
                    commands.push(Command::AddTextClip {
                        start: view::tick(*at),
                        len: Some(view::len(*duration)),
                        lane: None,
                        above: true,
                        offset_y: None,
                        title: Some(Title {
                            content: text.clone(),
                            ..Title::default()
                        }),
                    });
                    continue;
                }
                Edit::Gif { asset, at } if valid_time(*at) => {
                    let media = *reply.gifs.get(asset.checked_sub(1)?)?;
                    let lane = *view::lanes(doc).last()?;
                    commands.push(Command::AddClip {
                        media,
                        lane,
                        start: view::tick(*at),
                        ripple: false,
                    });
                    continue;
                }
                Edit::OverlayText { .. } | Edit::Gif { .. } => return None,
                Edit::Resize { width, height } => {
                    if resized
                        || !(16..=7680).contains(width)
                        || !(16..=7680).contains(height)
                        || width % 2 != 0
                        || height % 2 != 0
                    {
                        return None;
                    }
                    resized = true;
                    let sequence = view::showing(doc)?;
                    let mut frame = view::sequence(doc)?.frame.clone();
                    frame.width = NonZeroU32::new(*width)?;
                    frame.height = NonZeroU32::new(*height)?;
                    commands.push(Command::SetTimelineVideo { sequence, frame });
                    continue;
                }
                Edit::Split { clip, .. }
                | Edit::CutRange { clip, .. }
                | Edit::Effect { clip, .. }
                | Edit::Remove { clip }
                | Edit::Move { clip, .. }
                | Edit::TrimStart { clip, .. }
                | Edit::TrimEnd { clip, .. }
                | Edit::Caption { clip, .. } => *clip,
            };
            let id = *reply.clips.get(clip.checked_sub(1)?)?;
            let item = view::item(doc, id)?;
            if lane_locked(item.lane) {
                return None;
            }
            if let Edit::Effect { effect, .. } = edit {
                if !matches!(
                    view::kind(doc, item),
                    view::Kind::Video | view::Kind::Image | view::Kind::Text
                ) || !seen_effects.insert(id)
                    || item.effects.iter().any(|entry| {
                        entry
                            .known()
                            .is_some_and(|fx| fx.package == effect.package())
                    })
                {
                    return None;
                }
                let mut effects: Vec<_> = item
                    .effects
                    .iter()
                    .map(|entry| entry.known().cloned())
                    .collect::<Option<_>>()?;
                effects.push(view::new_effect(effect.package()));
                commands.insert(
                    0,
                    Command::UpdateClip {
                        item: id,
                        patch: ItemPatch {
                            effects: Some(effects),
                            ..ItemPatch::default()
                        },
                    },
                );
                continue;
            }
            if !matches!(edit, Edit::Split { .. }) && !touched.insert(id) {
                return None;
            }
            let start = view::secs(item.start);
            let end = view::secs(view::end(item));
            let minimum = view::len_secs(MIN_LEN);
            commands.push(match edit {
                Edit::Split { at, .. } if *at > start + minimum && *at < end - minimum => {
                    splits.push((id, *at));
                    continue;
                }
                Edit::CutRange {
                    start: from,
                    end: until,
                    ..
                } if *from > start + minimum
                    && *until < end - minimum
                    && *until - *from > minimum =>
                {
                    Command::CutClipRange {
                        item: id,
                        start: view::tick(*from),
                        end: view::tick(*until),
                    }
                }
                Edit::Remove { .. } => Command::RemoveClips {
                    items: vec![id],
                    ripple: false,
                },
                Edit::Move { at, .. } if (0.0..=86_400.0).contains(at) => {
                    moves.push(ClipMove {
                        item: id,
                        start: view::tick(*at),
                        lane: None,
                    });
                    continue;
                }
                Edit::TrimStart { duration, .. } | Edit::TrimEnd { duration, .. }
                    if *duration > 0.0 && *duration < end - start - minimum =>
                {
                    let head = matches!(edit, Edit::TrimStart { .. });
                    Command::TrimClip {
                        item: id,
                        edge: if head { Edge::Head } else { Edge::Tail },
                        delta: view::dur(if head { *duration } else { -*duration }),
                        ripple: false,
                    }
                }
                Edit::Caption { text, .. } if valid_text(text) => Command::EditCaptions {
                    edits: vec![CaptionEdit::SetText {
                        item: id,
                        text: text.clone(),
                    }],
                },
                _ => return None,
            });
        }
        splits.sort_by(|(left_id, left), (right_id, right)| {
            left_id.cmp(right_id).then_with(|| right.total_cmp(left))
        });
        if splits.iter().any(|(id, _)| touched.contains(id))
            || splits.windows(2).any(|pair| {
                pair[0].0 == pair[1].0 && pair[0].1 - pair[1].1 <= view::len_secs(MIN_LEN)
            })
        {
            return None;
        }
        commands.extend(splits.iter().map(|(id, at)| Command::SplitClips {
            items: vec![*id],
            at: view::tick(*at),
        }));
        if !moves.is_empty() {
            commands.push(Command::MoveClips { moves });
        }
        let command = Command::Batch { commands };
        let commit = commands::run(doc, &command, Origin(0)).ok()?.commit?;
        let after = commit.document();
        for (id, item) in view::items(doc) {
            if lane_locked(item.lane) && view::item(after, id) != Some(item) {
                return None;
            }
        }
        for (id, item) in view::items(after) {
            if lane_locked(item.lane) && view::item(doc, id) != Some(item) {
                return None;
            }
        }
        // Overlaps can relocate a moved clip to another lane. The editor can
        // also clamp a trim. Reject plans whose results differ from the preview.
        for edit in &self.edits {
            let (clip, requested_start, requested_end) = match edit {
                Edit::Move { clip, at } => (*clip, Some(*at), None),
                Edit::Split { clip, at } => {
                    let id = *reply.clips.get(*clip - 1)?;
                    let lane = view::item(doc, id)?.lane;
                    if !view::on_lane(after, lane).any(|(other, item)| {
                        view::item(doc, other).is_none() && item.start == view::tick(*at)
                    }) {
                        return None;
                    }
                    continue;
                }
                Edit::TrimStart { clip, .. } | Edit::TrimEnd { clip, .. } => {
                    let id = *reply.clips.get(*clip - 1)?;
                    let item = view::item(doc, id)?;
                    match edit {
                        Edit::TrimStart { duration, .. } => {
                            (*clip, Some(view::secs(item.start) + duration), None)
                        }
                        Edit::TrimEnd { duration, .. } => {
                            (*clip, None, Some(view::secs(view::end(item)) - duration))
                        }
                        _ => unreachable!(),
                    }
                }
                _ => continue,
            };
            let id = *reply.clips.get(clip - 1)?;
            let item = view::item(after, id)?;
            if item.lane != view::item(doc, id)?.lane
                || requested_start.is_some_and(|at| (at - view::secs(item.start)).abs() > 0.0001)
                || requested_end.is_some_and(|at| (at - view::secs(view::end(item))).abs() > 0.0001)
            {
                return None;
            }
        }
        Some(command)
    }
}

fn gif_ids(doc: &Model) -> Vec<MediaId> {
    view::bin(doc)
        .filter(|(_, media)| {
            std::path::Path::new(&media.path)
                .extension()
                .is_some_and(|ext| ext.eq_ignore_ascii_case("gif"))
        })
        .take(100)
        .map(|(id, _)| id)
        .collect()
}

pub(super) fn gif_labels(doc: &Model) -> String {
    gif_ids(doc)
        .into_iter()
        .enumerate()
        .filter_map(|(index, id)| {
            let name = &view::media(doc, id)?.name;
            Some(format!(
                "GIF {} · {}",
                index + 1,
                name.chars().take(80).collect::<String>().escape_debug()
            ))
        })
        .collect::<Vec<_>>()
        .join("\n")
}

fn valid_time(time: f64) -> bool {
    (0.0..=86_400.0).contains(&time)
}

fn valid_text(text: &str) -> bool {
    !text.trim().is_empty()
        && text.chars().count() <= 500
        && !text.chars().any(|c| c.is_control() && c != '\n')
}

impl Edit {
    fn describe(&self, reply: &Reply) -> String {
        let label = |clip: &usize| {
            let item = clip
                .checked_sub(1)
                .and_then(|index| reply.clips.get(index))
                .and_then(|id| view::item(&reply.snapshot, *id));
            match item {
                Some(item) if !item.name.is_empty() => format!(
                    "{clip} ({})",
                    item.name
                        .chars()
                        .take(80)
                        .collect::<String>()
                        .escape_debug()
                ),
                _ => clip.to_string(),
            }
        };
        match self {
            Self::Split { clip, at } => tf("ai.split", &[&label(clip), &format!("{at:.3}")]),
            Self::CutRange { clip, start, end } => tf(
                "ai.cutRange",
                &[&label(clip), &format!("{start:.3}"), &format!("{end:.3}")],
            ),
            Self::OverlayText { text, at, duration } => format!(
                "{} · {at:.3} → {:.3} · {}",
                t("phonePanels.addText"),
                at + duration,
                text.escape_debug()
            ),
            Self::Effect { clip, effect } => format!(
                "{} · {} · {}",
                t("common.effects"),
                label(clip),
                effect.label()
            ),
            Self::Gif { asset, at } => {
                format!("{} · GIF {asset} · {at:.3}", t("phoneTimeline.addMedia"))
            }
            Self::Remove { clip } => tf("ai.remove", &[&label(clip)]),
            Self::Move { clip, at } => tf("ai.move", &[&label(clip), &format!("{at:.3}")]),
            Self::TrimStart { clip, duration } => {
                tf("ai.trimStart", &[&label(clip), &format!("{duration:.3}")])
            }
            Self::TrimEnd { clip, duration } => {
                tf("ai.trimEnd", &[&label(clip), &format!("{duration:.3}")])
            }
            Self::Caption { clip, text } => tf(
                "ai.caption",
                &[&label(clip), &text.escape_debug().to_string()],
            ),
            Self::Resize { width, height } => tf("ai.resize", &[width, height]),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn moves_keep_their_lane_and_cannot_edit_locked_clips() {
        use crate::doc_view::bench::Bench;
        use concat_doc::model::MediaKind;

        let mut bench = Bench::new();
        let lane = bench.main_lane();
        let file = bench.add_media("test.mp4", MediaKind::Video, 5.0);
        let first = bench.add_clip(file, lane, 0.0);
        let second = bench.add_clip(file, lane, 5.0);
        let reply = Reply {
            snapshot: bench.document,
            clips: vec![first, second],
            gifs: vec![],
            plan: Err(Error::Response),
        };

        let moves = |at| Plan {
            edits: vec![Edit::Move { clip: 1, at }],
        };
        assert!(moves(10.0).compile(&reply, |_| false).is_some());
        assert!(moves(0.0).compile(&reply, |_| false).is_none());
        assert!(moves(5.0).compile(&reply, |_| false).is_none());
        assert!(moves(10.0).compile(&reply, |id| id == lane).is_none());
    }

    #[test]
    fn one_clip_can_be_split_at_several_requested_times() {
        use crate::doc_view::bench::Bench;
        use concat_doc::model::MediaKind;

        let mut bench = Bench::new();
        let lane = bench.main_lane();
        let file = bench.add_media("test.mp4", MediaKind::Video, 10.0);
        let clip = bench.add_clip(file, lane, 0.0);
        let reply = Reply {
            snapshot: bench.document,
            clips: vec![clip],
            gifs: vec![],
            plan: Err(Error::Response),
        };

        let plan = Plan {
            edits: vec![
                Edit::Split { clip: 1, at: 2.0 },
                Edit::Split { clip: 1, at: 6.0 },
            ],
        };
        let command = plan.compile(&reply, |_| false).expect("two cuts");
        let (after, _) = commands::made(&reply.snapshot, &command).unwrap();
        let spans: Vec<_> = view::on_lane(&after, lane)
            .map(|(_, item)| (view::secs(item.start), view::secs(view::end(item))))
            .collect();
        assert_eq!(spans, [(0.0, 2.0), (2.0, 6.0), (6.0, 10.0)]);
    }

    #[test]
    fn a_range_cut_and_effect_preserve_the_remaining_footage() {
        use crate::doc_view::bench::Bench;
        use concat_doc::model::MediaKind;

        let mut bench = Bench::new();
        let lane = bench.main_lane();
        let file = bench.add_media("test.mp4", MediaKind::Video, 10.0);
        let clip = bench.add_clip(file, lane, 0.0);
        let gif = bench.add_media("animation.gif", MediaKind::Video, 2.0);
        let reply = Reply {
            snapshot: bench.document,
            clips: vec![clip],
            gifs: vec![gif],
            plan: Err(Error::Response),
        };
        let plan = Plan {
            edits: vec![
                Edit::CutRange {
                    clip: 1,
                    start: 2.0,
                    end: 6.0,
                },
                Edit::Effect {
                    clip: 1,
                    effect: PictureEffect::Noir,
                },
                Edit::OverlayText {
                    text: "Hello".into(),
                    at: 1.0,
                    duration: 1.0,
                },
                Edit::Gif { asset: 1, at: 2.0 },
            ],
        };
        let command = plan.compile(&reply, |_| false).expect("combined edits");
        let (after, _) = commands::made(&reply.snapshot, &command).unwrap();
        let spans: Vec<_> = view::on_lane(&after, lane)
            .map(|(_, item)| {
                assert_eq!(item.effects[0].known().unwrap().package, "concat.noir");
                (
                    view::secs(item.start),
                    view::secs(view::end(item)),
                    view::secs(item.offset),
                )
            })
            .collect();
        assert_eq!(spans, [(0.0, 2.0, 0.0), (6.0, 10.0, 6.0)]);
        assert!(
            view::items(&after)
                .iter()
                .any(|(_, item)| view::title(item).is_some_and(|title| title.content == "Hello"))
        );
        assert!(
            view::items(&after)
                .iter()
                .any(|(_, item)| view::media_id(item) == Some(gif))
        );
    }

    #[test]
    fn only_known_operations_and_fields_are_accepted() {
        for edits in [
            json!([{"op":"run", "clip":1}]),
            json!([{"op":"move", "clip":1, "at":"5"}]),
            json!([{"op":"remove", "clip":1, "ripple":true}]),
        ] {
            assert!(serde_json::from_value::<Plan>(json!({"edits":edits})).is_err());
        }
        assert!(
            serde_json::from_value::<Plan>(json!({"edits":[{"op":"split","clip":1,"at":5.5}]}))
                .is_ok()
        );
    }
}
