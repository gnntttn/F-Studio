// SPDX-License-Identifier: AGPL-3.0-or-later

//! The online catalogue in the editor's GIF pane.

use std::{io::Cursor, path::PathBuf, rc::Rc};

use concat_doc::{
    commands::Command,
    model::{LaneId, MediaId},
};
use concat_host::online_gifs::{self, Error};
use slint::{ComponentHandle, Model, ModelRc, SharedPixelBuffer, VecModel};

use crate::{
    host::{self, Shell},
    i18n::t,
    panes::{Msg, settings::SettingsMsg},
    studio::Studio,
    ui::{App, GifLibrary, OnlineGif},
};

pub(crate) fn bind(app: &App, configured: bool) {
    let ui = app.global::<GifLibrary>();
    ui.set_configured(configured);
    ui.on_save_key(|key| {
        Shell::with(|shell, app| {
            let ui = app.global::<GifLibrary>();
            let mut studio = shell.studio.borrow_mut();
            let raw = key.as_str();
            let key = raw.trim();
            if !raw.is_empty() && !online_gifs::valid_key(key) {
                ui.set_feedback(t("gifLibrary.badKey").into());
                return;
            }
            let customer = if studio.prefs.klipy_customer.is_none() && !key.is_empty() {
                match concat_server::mint_token() {
                    Ok(value) => Some(value),
                    Err(_) => {
                        ui.set_feedback(t("gifLibrary.failed").into());
                        return;
                    }
                }
            } else {
                studio.prefs.klipy_customer.clone()
            };
            let dirs = studio.host.dirs.clone();
            if !studio
                .prefs
                .save_klipy(&dirs, (!key.is_empty()).then(|| key.to_owned()), customer)
            {
                ui.set_feedback(t("gifLibrary.failed").into());
                return;
            }
            ui.set_configured(!key.is_empty());
            ui.set_feedback(if key.is_empty() {
                "".into()
            } else {
                t("gifLibrary.saved").into()
            });
            ui.set_items(ModelRc::default());
            ui.set_generation(ui.get_generation().wrapping_add(1));
            ui.set_page(0);
            ui.set_more(false);
            ui.set_busy(false);
            ui.set_message("".into());
            ui.set_query("".into());
            ui.set_stickers(false);
            if !key.is_empty() && studio.session.is_some() {
                browse(&app, &studio, String::new(), false, 1);
            }
        })
    });
    ui.on_open_settings(|| {
        Shell::with(|shell, app| {
            let mut studio = shell.studio.borrow_mut();
            studio.handle(Msg::Settings(SettingsMsg::Open));
            studio.handle(Msg::Settings(SettingsMsg::PageChanged(9)));
            studio.publish(&app, &shell.models);
        })
    });
    ui.on_search(|query, stickers, page| {
        Shell::with(|shell, app| {
            browse(
                &app,
                &shell.studio.borrow(),
                query.trim().chars().take(100).collect(),
                stickers,
                page,
            );
        })
    });
    ui.on_add(|url, title| {
        Shell::with(|shell, app| {
            let ui = app.global::<GifLibrary>();
            if ui.get_importing() {
                return;
            }
            let studio = shell.studio.borrow();
            let Some(session) = studio.session.as_ref() else {
                return;
            };
            let Ok(id) = concat_server::mint_token() else {
                ui.set_message(t("gifLibrary.failed").into());
                return;
            };
            let file = PathBuf::from(session.path())
                .join("media")
                .join("klipy")
                .join(format!("{id}.gif"));
            let start = crate::doc_view::tick(f64::from(studio.playhead.max(0.0)));
            let epoch = host::project_epoch();
            let timeline = session.showing();
            let title = title.to_string();
            let url = url.to_string();
            ui.set_message("".into());
            ui.set_importing(true);
            host::spawn_long(
                move || online_gifs::download(&url, &file),
                move |studio, app, _, result| {
                    let ui = app.global::<GifLibrary>();
                    ui.set_importing(false);
                    if epoch != host::project_epoch()
                        || studio
                            .session
                            .as_ref()
                            .and_then(|session| session.showing())
                            != timeline
                    {
                        if let Ok(summary) = result {
                            let _ = std::fs::remove_file(summary.path);
                        }
                        return;
                    }
                    match result {
                        Ok(summary) => {
                            let mut media = summary.to_new_media();
                            media.name = if title.is_empty() {
                                "GIF".to_owned()
                            } else {
                                title
                            };
                            if let Some(id) = studio
                                .apply(Command::AddMedia { media })
                                .and_then(|id| id.typed::<MediaId>())
                            {
                                studio.close_source();
                                if let Some(lane) = studio
                                    .apply(Command::AddTrack { bottom: false })
                                    .and_then(|lane| lane.typed::<LaneId>())
                                {
                                    studio.apply(Command::AddClip {
                                        media: id,
                                        lane,
                                        start,
                                        ripple: false,
                                    });
                                }
                            }
                        }
                        Err(error) => ui.set_message(error_text(error).into()),
                    }
                },
            );
        })
    });
}

fn error_text(error: Error) -> String {
    match error {
        Error::Key => t("gifLibrary.badKey"),
        Error::Limit => t("gifLibrary.limit"),
        Error::Unavailable => t("gifLibrary.failed"),
    }
}

fn browse(app: &App, studio: &Studio, query: String, stickers: bool, page: i32) {
    let ui = app.global::<GifLibrary>();
    if ui.get_busy() || page < 1 {
        return;
    }
    let (Some(key), Some(customer)) = (
        studio.prefs.klipy_key.clone(),
        studio.prefs.klipy_customer.clone(),
    ) else {
        return;
    };
    let generation = ui.get_generation().wrapping_add(1);
    ui.set_generation(generation);
    ui.set_busy(true);
    ui.set_message("".into());
    let locale = crate::i18n::current();
    let requested = query.clone();
    host::spawn_long(
        move || online_gifs::browse(&key, &customer, &locale, &requested, stickers, page as u32),
        move |_, app, _, result| {
            let ui = app.global::<GifLibrary>();
            if ui.get_generation() != generation {
                return;
            }
            ui.set_busy(false);
            match result {
                Ok(result) => {
                    let items = Rc::new(VecModel::from(
                        result
                            .items
                            .iter()
                            .map(|item| OnlineGif {
                                title: item.title.as_str().into(),
                                url: item.gif.as_str().into(),
                                poster: Default::default(),
                            })
                            .collect::<Vec<_>>(),
                    ));
                    ui.set_items(ModelRc::from(items));
                    ui.set_page(page);
                    ui.set_more(result.more);
                    ui.set_query(query.into());
                    ui.set_stickers(stickers);
                    if result.items.is_empty() {
                        ui.set_message(t("gifLibrary.empty").into());
                    }
                    for (index, item) in result.items.into_iter().enumerate() {
                        load_poster(generation, index, item.poster, item.gif);
                    }
                }
                Err(error) => ui.set_message(error_text(error).into()),
            }
        },
    );
}

fn decode_poster(url: &str) -> Option<image::RgbaImage> {
    let bytes = online_gifs::poster(url)?;
    let mut reader = image::ImageReader::new(Cursor::new(bytes))
        .with_guessed_format()
        .ok()?;
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(1024);
    limits.max_image_height = Some(1024);
    limits.max_alloc = Some(16 * 1024 * 1024);
    reader.limits(limits);
    Some(reader.decode().ok()?.thumbnail(192, 144).into_rgba8())
}

fn load_poster(generation: i32, index: usize, poster: Option<String>, gif: String) {
    host::spawn_long(
        move || {
            poster.as_deref().and_then(decode_poster).or_else(|| {
                (poster.as_deref() != Some(gif.as_str()))
                    .then(|| decode_poster(&gif))
                    .flatten()
            })
        },
        move |_, app, _, pixels| {
            let ui = app.global::<GifLibrary>();
            if ui.get_generation() != generation {
                return;
            }
            let Some(pixels) = pixels else { return };
            let model = ui.get_items();
            if let Some(mut item) = model.row_data(index) {
                let buffer = SharedPixelBuffer::clone_from_slice(
                    pixels.as_raw(),
                    pixels.width(),
                    pixels.height(),
                );
                item.poster = slint::Image::from_rgba8(buffer);
                model.set_row_data(index, item);
            }
        },
    );
}
