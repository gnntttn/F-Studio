// SPDX-License-Identifier: AGPL-3.0-or-later

use std::collections::HashSet;
use std::num::NonZeroU32;

use concat_doc::commands::{self, CaptionEdit, ClipMove, Command, Edge, MIN_LEN};
use concat_doc::document::{Document, Origin};
use concat_doc::model::{ItemId, LaneId, Model};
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
    Split { clip: usize, at: f64 },
    Remove { clip: usize },
    Move { clip: usize, at: f64 },
    TrimStart { clip: usize, duration: f64 },
    TrimEnd { clip: usize, duration: f64 },
    Caption { clip: usize, text: String },
    Resize { width: u32, height: u32 },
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
        let items = view::items(&snapshot);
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

        let input = json!({
            "request":prompt, "width":sequence.frame.width.get(), "height":sequence.frame.height.get(),
            "playhead":studio.playhead, "timeline":timeline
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
        for edit in &self.edits {
            let clip = match edit {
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
                | Edit::Remove { clip }
                | Edit::Move { clip, .. }
                | Edit::TrimStart { clip, .. }
                | Edit::TrimEnd { clip, .. }
                | Edit::Caption { clip, .. } => *clip,
            };
            let id = *reply.clips.get(clip.checked_sub(1)?)?;
            let item = view::item(doc, id)?;
            if lane_locked(item.lane) || !touched.insert(id) {
                return None;
            }
            let start = view::secs(item.start);
            let end = view::secs(view::end(item));
            let minimum = view::len_secs(MIN_LEN);
            commands.push(match edit {
                Edit::Split { at, .. } if *at > start + minimum && *at < end - minimum => {
                    Command::SplitClips {
                        items: vec![id],
                        at: view::tick(*at),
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
                Edit::Caption { text, .. }
                    if !text.trim().is_empty()
                        && text.chars().count() <= 500
                        && !text.chars().any(|c| c.is_control() && c != '\n') =>
                {
                    Command::EditCaptions {
                        edits: vec![CaptionEdit::SetText {
                            item: id,
                            text: text.clone(),
                        }],
                    }
                }
                _ => return None,
            });
        }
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
        // Overlaps can relocate a moved clip to another lane. The editor can
        // also clamp a trim. Reject plans whose results differ from the preview.
        for edit in &self.edits {
            let (clip, requested_start, requested_end) = match edit {
                Edit::Move { clip, at } => (*clip, Some(*at), None),
                Edit::Split { clip, at } => (*clip, None, Some(*at)),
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
