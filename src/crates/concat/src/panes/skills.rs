// SPDX-License-Identifier: AGPL-3.0-or-later

use std::{path::Path, rc::Rc};

use concat_host::skills;
use slint::{ComponentHandle, ModelRc, SharedString, VecModel};

use crate::{
    host::{self, Shell},
    i18n::t,
    ui::{App, SkillRow, Skills},
};

fn refresh(app: &App, config: &Path) {
    let mut list = skills::list(config);
    for skill in &mut list {
        skill.name = crate::i18n::effect_name(&skill.id, &skill.name);
    }
    let names = list
        .iter()
        .map(|skill| SharedString::from(skill.name.as_str()))
        .collect::<Vec<_>>();
    let rows = list
        .into_iter()
        .map(|skill| SkillRow {
            summary: skill.summary().into(),
            id: skill.id.into(),
            name: skill.name.into(),
        })
        .collect::<Vec<_>>();
    let ui = app.global::<Skills>();
    ui.set_names(ModelRc::from(Rc::new(VecModel::from(names))));
    ui.set_items(ModelRc::from(Rc::new(VecModel::from(rows))));
}

pub(crate) fn bind(app: &App, config: &Path) {
    refresh(app, config);
    bind_director(app);
    let ui = app.global::<Skills>();
    ui.on_install(|| {
        host::pick_files_then(
            t("lib.importMedia"),
            Some(("ZIP".to_owned(), &["zip"])),
            |studio, app, _, paths| {
                let ui = app.global::<Skills>();
                if ui.get_busy() || paths.is_empty() {
                    return;
                }
                ui.set_busy(true);
                ui.set_message("".into());
                let config = studio.host.dirs.config.clone();
                host::spawn_long(
                    move || {
                        let failures = paths
                            .into_iter()
                            .filter_map(|path| skills::install(&config, &path).err())
                            .collect::<Vec<_>>();
                        (config, failures)
                    },
                    |_, app, _, (config, failures)| {
                        refresh(app, &config);
                        let ui = app.global::<Skills>();
                        ui.set_busy(false);
                        ui.set_message(failures.join("\n").into());
                    },
                );
            },
        )
    });
    ui.on_apply(|id| {
        Shell::with(|shell, app| {
            let mut studio = shell.studio.borrow_mut();
            studio.flush_commit();
            let Some(session) = studio.session.as_ref() else {
                return;
            };
            let Some(skill) = skills::list(&studio.host.dirs.config)
                .into_iter()
                .find(|skill| skill.id == id.as_str())
            else {
                return;
            };
            let selection = studio.selection.first().and_then(|id| id.parse().ok());
            let ui = app.global::<Skills>();
            ui.set_message("".into());
            match skills::plan(session, &skill, f64::from(studio.playhead), selection) {
                Ok(command) => {
                    studio.apply(command);
                    studio.publish(&app, &shell.models);
                }
                Err(error) => ui.set_message(error.into()),
            }
        });
    });
}

use concat_host::{ai::Error, director};
use std::cell::{Cell, RefCell};

thread_local! {
    static TICKET: Cell<u64> = const { Cell::new(0) };
    static PLAN: RefCell<Option<director::Preview>> = const {RefCell::new(None)};
}

fn bind_director(app: &App) {
    let ui = app.global::<Skills>();
    ui.on_reset_director(|| {
        Shell::with(|_, app| {
            TICKET.set(TICKET.get().wrapping_add(1));
            PLAN.take();
            let ui = app.global::<Skills>();
            ui.set_plan("".into());
            ui.set_ready(false);
            ui.set_planning(false);
        })
    });
    ui.on_direct(|provider, model, key, prompt| {
        Shell::with(|shell, app| {
            let ui = app.global::<Skills>();
            if ui.get_planning() {
                return;
            }
            let mut studio = shell.studio.borrow_mut();
            studio.flush_commit();
            let Some(session) = studio.session.as_ref() else {
                return;
            };
            PLAN.take();
            ui.set_ready(false);
            ui.set_plan("".into());
            let Ok(request) = director::Request::new(session, prompt.as_str()) else {
                ui.set_plan(t("ai.invalid").into());
                return;
            };
            let ticket = TICKET.get();
            let (model, key) = (model.to_string(), key.to_string());
            ui.set_planning(true);
            host::spawn_long(
                move || request.generate(provider, &model, &key),
                move |studio, app, _, reply| {
                    if TICKET.get() != ticket {
                        return;
                    }
                    let ui = app.global::<Skills>();
                    ui.set_planning(false);
                    let message = match reply {
                        Ok(plan) => {
                            if !studio.session.as_ref().is_some_and(|session| {
                                plan.command(session, |lane| studio.lane_locked(lane))
                                    .is_some()
                            }) {
                                t("ai.rejected")
                            } else {
                                let summary = plan.summary.clone();
                                PLAN.replace(Some(plan));
                                ui.set_ready(true);
                                summary
                            }
                        }
                        Err(Error::Status(code)) => crate::i18n::tf("ai.providerError", &[&code]),
                        Err(Error::Network) => t("ai.network"),
                        Err(Error::Invalid) => t("ai.invalid"),
                        Err(Error::Response) => t("ai.invalidPlan"),
                    };
                    ui.set_plan(message.into());
                },
            );
        })
    });
    ui.on_execute(|| {
        Shell::with(|shell, app| {
            let ui = app.global::<Skills>();
            ui.set_ready(false);
            let Some(plan) = PLAN.take() else { return };
            let mut studio = shell.studio.borrow_mut();
            studio.flush_commit();
            let Some(cmd) = studio
                .session
                .as_ref()
                .and_then(|session| plan.command(session, |lane| studio.lane_locked(lane)))
            else {
                ui.set_plan(t("ai.stale").into());
                return;
            };
            let before = studio.document_snapshot();
            studio.apply(cmd);
            let message = if concat_doc::Document::ptr_eq(&before, &studio.document_snapshot()) {
                "ai.rejected"
            } else {
                "ai.applied"
            };
            ui.set_plan(t(message).into());
            studio.publish(&app, &shell.models);
        })
    });
}
