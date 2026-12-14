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
