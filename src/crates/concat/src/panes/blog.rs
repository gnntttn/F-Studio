// SPDX-License-Identifier: AGPL-3.0-or-later
//! Read-only news cards. Only local artwork can be selected by the feed.
use crate::{
    host, i18n,
    ui::{App, Blog, BlogPost},
};
use slint::{ComponentHandle, ModelRc, VecModel};
use std::{io::Read, rc::Rc, time::Duration};

const STARTER: &str = include_str!("../../blog.json");
const FEED: &str =
    "https://raw.githubusercontent.com/gnntttn/F-Studio/main/src/crates/concat/blog.json";
const LIMIT: u64 = 256 * 1024;

fn fetch() -> Option<String> {
    let timeout = Duration::from_secs(5);
    let response = concat_host::net::get(
        FEED,
        timeout,
        timeout,
        concat_host::net::Trust::Shipped,
        &|r| r,
    )
    .ok()?;
    let mut body = String::new();
    response
        .into_reader()
        .take(LIMIT + 1)
        .read_to_string(&mut body)
        .ok()?;
    (body.len() <= LIMIT as usize).then_some(body)
}

fn posts(json: &str, lang: &str) -> Vec<BlogPost> {
    let Ok(items) = serde_json::from_str::<Vec<serde_json::Value>>(json) else {
        return vec![];
    };
    items
        .iter()
        .take(40)
        .filter_map(|row| {
            let text = row.get("text")?;
            let pair = text.get(lang).or_else(|| text.get("en"))?.as_array()?;
            let title = pair.first()?.as_str()?.trim();
            let body = pair.get(1)?.as_str()?.trim();
            let date = row.get("date")?.as_str()?;
            if title.is_empty()
                || body.is_empty()
                || title.len() > 400
                || body.len() > 12000
                || date.len() > 32
            {
                return None;
            }
            Some(BlogPost {
                title: title.into(),
                body: body.into(),
                date: date.into(),
                diamond: row["cover"] == "diamond",
            })
        })
        .collect()
}

fn show(app: &App, data: &str) {
    let rows = posts(data, &i18n::current());
    if !rows.is_empty() {
        app.global::<Blog>()
            .set_posts(ModelRc::from(Rc::new(VecModel::from(rows))));
    }
}

pub(crate) fn bind(app: &App) {
    let weak = app.as_weak();
    app.global::<Blog>().on_refresh(move || {
        let Some(app) = weak.upgrade() else { return };
        let blog = app.global::<Blog>();
        if blog.get_loading() {
            return;
        }
        show(&app, STARTER);
        blog.set_loading(true);
        host::spawn_long(fetch, |_, app, _, result| {
            if let Some(data) = result {
                show(app, &data);
            }
            app.global::<Blog>().set_loading(false);
        });
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn news_localizes_and_skips_broken_entries() {
        let example =
            r#"[{"date":"2026-12-14","text":{"ar":["خبر","تفاصيل"],"en":["News","Details"]}}]"#;
        assert_eq!(posts(example, "ar")[0].title.as_str(), "خبر");
        assert_eq!(posts(example, "unknown")[0].title.as_str(), "News");
        assert!(!posts(STARTER, "en").is_empty());
        assert!(posts("[{},null]", "en").is_empty());
    }
}
