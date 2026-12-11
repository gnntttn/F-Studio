// SPDX-License-Identifier: AGPL-3.0-or-later

//! Preview an AI-generated image before adding it to the current project.

use std::{cell::RefCell, io::Cursor, path::PathBuf, sync::Arc};

use concat_doc::{commands::Command, model::MediaId};
use concat_host::{ai, media};
use slint::{ComponentHandle, SharedPixelBuffer};

use crate::{
    host::{self, Shell},
    i18n::{t, tf},
    ui::{AiImage, App},
};

thread_local! {
    static PREVIEW: RefCell<Option<(u64, Arc<image::RgbaImage>)>> = const { RefCell::new(None) };
}

fn decode(bytes: Vec<u8>) -> Result<image::RgbaImage, ai::Error> {
    let mut reader = image::ImageReader::new(Cursor::new(bytes))
        .with_guessed_format()
        .map_err(|_| ai::Error::Response)?;
    if !matches!(
        reader.format(),
        Some(image::ImageFormat::Png | image::ImageFormat::Jpeg | image::ImageFormat::WebP)
    ) {
        return Err(ai::Error::Response);
    }
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(4096);
    limits.max_image_height = Some(4096);
    limits.max_alloc = Some(96 * 1024 * 1024);
    reader.limits(limits);
    Ok(reader
        .decode()
        .map_err(|_| ai::Error::Response)?
        .into_rgba8())
}

fn message(error: ai::Error) -> String {
    match error {
        ai::Error::Network => t("ai.network"),
        ai::Error::Status(code) => tf("ai.providerError", &[&code]),
        ai::Error::Invalid | ai::Error::Response => t("aiImage.failed"),
    }
}

pub(crate) fn bind(app: &App) {
    let ui = app.global::<AiImage>();
    ui.on_generate(|key, model, prompt, ratio| {
        Shell::with(|shell, app| {
            let ui = app.global::<AiImage>();
            if ui.get_working() || shell.studio.borrow().session.is_none() {
                return;
            }
            let Some(ratio) = ["1:1", "9:16", "16:9"].get(ratio as usize).copied() else {
                return;
            };
            let epoch = host::project_epoch();
            let key = key.trim().to_owned();
            let model = model.trim().to_owned();
            let prompt = prompt.trim().to_owned();
            PREVIEW.with(|preview| preview.replace(None));
            ui.set_ready(false);
            ui.set_preview(slint::Image::default());
            ui.set_working(true);
            ui.set_message("".into());
            host::spawn_long(
                move || ai::generate_image(&key, &model, &prompt, ratio).and_then(decode),
                move |_, app, _, result| {
                    let ui = app.global::<AiImage>();
                    ui.set_working(false);
                    if host::project_epoch() != epoch {
                        return;
                    }
                    match result {
                        Ok(image) => {
                            let scale = (640.0 / f64::from(image.width()))
                                .min(480.0 / f64::from(image.height()))
                                .min(1.0);
                            let width = (f64::from(image.width()) * scale).round().max(1.0) as u32;
                            let height =
                                (f64::from(image.height()) * scale).round().max(1.0) as u32;
                            let small = image::imageops::thumbnail(&image, width, height);
                            let buffer = SharedPixelBuffer::clone_from_slice(
                                small.as_raw(),
                                small.width(),
                                small.height(),
                            );
                            PREVIEW.with(|preview| preview.replace(Some((epoch, Arc::new(image)))));
                            ui.set_preview(slint::Image::from_rgba8(buffer));
                            ui.set_ready(true);
                        }
                        Err(error) => ui.set_message(message(error).into()),
                    }
                },
            );
        });
    });

    ui.on_add(|| {
        Shell::with(|shell, app| {
            let ui = app.global::<AiImage>();
            if ui.get_working() {
                return;
            }
            let epoch = host::project_epoch();
            let image = PREVIEW.with(|preview| {
                preview
                    .borrow()
                    .as_ref()
                    .filter(|(opened, _)| *opened == epoch)
                    .map(|(_, image)| Arc::clone(image))
            });
            let Some(image) = image else {
                ui.set_ready(false);
                ui.set_message(t("ai.stale").into());
                return;
            };
            let studio = shell.studio.borrow();
            let Some(session) = studio.session.as_ref() else {
                return;
            };
            let Ok(id) = concat_server::mint_token() else {
                ui.set_message(t("aiImage.failed").into());
                return;
            };
            let file = PathBuf::from(session.path())
                .join("media")
                .join("ai-images")
                .join(format!("{id}.png"));
            let timeline = session.showing();
            let start = crate::doc_view::tick(f64::from(studio.playhead.max(0.0)));
            ui.set_working(true);
            ui.set_message("".into());
            host::spawn_long(
                move || {
                    let imported = (|| {
                        std::fs::create_dir_all(file.parent()?).ok()?;
                        image.save(&file).ok()?;
                        media::probe(&file.to_string_lossy()).ok()
                    })();
                    if imported.is_none() {
                        let _ = std::fs::remove_file(file);
                    }
                    imported
                },
                move |studio, app, _, result| {
                    let ui = app.global::<AiImage>();
                    ui.set_working(false);
                    let Some(summary) = result else {
                        ui.set_message(t("aiImage.failed").into());
                        return;
                    };
                    if host::project_epoch() != epoch
                        || studio
                            .session
                            .as_ref()
                            .and_then(|session| session.showing())
                            != timeline
                    {
                        let _ = std::fs::remove_file(summary.path);
                        ui.set_message(t("ai.stale").into());
                        return;
                    }
                    let mut media = summary.to_new_media();
                    media.name = t("aiImage.image");
                    if let Some(id) = studio
                        .apply(Command::AddMedia { media })
                        .and_then(|id| id.typed::<MediaId>())
                    {
                        studio.close_source();
                        studio.apply(Command::AddClipAtFirstFree { media: id, start });
                    } else {
                        let _ = std::fs::remove_file(summary.path);
                    }
                },
            );
        });
    });
}
