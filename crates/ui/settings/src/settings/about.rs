use std::collections::HashMap;

use app_base::release_feed;
use gpui_kit::base::Disableable as _;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::{h_flex, v_flex};
use gpui_kit::*;

use crate::app_update::{self, Stage};
use crate::i18n::{tr, tr_args};
use crate::views::settings_rows::{caption, control_row, text_button};
use crate::{format, updater};

fn version_text(build_id: &str) -> String {
    match app_base::version::release_tag() {
        Some(tag) => {
            let short_hash = build_id.split('-').next().unwrap_or(build_id);
            format!("{tag} ({short_hash})")
        }
        None => format::short_version(build_id, env!("CARGO_PKG_VERSION")),
    }
}

fn current_label() -> String {
    app_base::version::release_tag()
        .map(str::to_owned)
        .unwrap_or_else(|| concat!("v", env!("CARGO_PKG_VERSION")).to_owned())
}

fn args(name: &str, value: impl Into<String>) -> HashMap<String, String> {
    HashMap::from([(name.to_owned(), value.into())])
}

fn updates_row(cx: &App) -> Div {
    let (detail, control): (String, AnyElement) = match app_update::stage(cx) {
        Stage::Idle => (
            format!("{} ({})", current_label(), release_feed::releases_repo()),
            text_button("settings-about-check-updates", tr("install.check_now"))
                .on_click(|_, _, cx| app_update::check_for_updates(cx))
                .into_any_element(),
        ),
        Stage::Checking => (
            tr("install.update_checking"),
            Button::new("settings-about-checking")
                .outline()
                .disabled(true)
                .label(tr("install.check_now"))
                .into_any_element(),
        ),
        Stage::UpToDate { latest_tag } => {
            let detail = match latest_tag {
                Some(tag) => format!("{} ({tag})", tr("install.up_to_date")),
                None => tr("install.up_to_date"),
            };
            (
                detail,
                text_button("settings-about-check-updates", tr("install.check_now"))
                    .on_click(|_, _, cx| app_update::check_for_updates(cx))
                    .into_any_element(),
            )
        }
        Stage::Available {
            update,
            can_install,
        } => {
            let mut text_args = args("version", update.tag.clone());
            text_args.insert("current".to_owned(), current_label());
            let size_mb = update.asset.size as f64 / (1024. * 1024.);
            let detail = format!(
                "{} ({size_mb:.1} MB)",
                tr_args("install.update_available_body", &text_args)
            );
            let open_tag = update.tag.clone();
            let controls = h_flex().gap(px(8.)).items_center();
            let controls = if can_install {
                controls.child(
                    Button::new("settings-about-update-now")
                        .primary()
                        .label(tr("install.update_now"))
                        .on_click(move |_, _, cx| app_update::start_update(update.clone(), cx)),
                )
            } else {
                controls
            };
            let controls = controls.child(
                text_button("settings-about-open-release", tr("install.open_release")).on_click(
                    move |_, _, cx| app_update::open_release(&open_tag, cx),
                ),
            );
            (detail, controls.into_any_element())
        }
        Stage::Downloading {
            tag,
            progress,
            total,
        } => {
            let mut text_args = args("version", tag);
            text_args.insert(
                "percent".to_owned(),
                app_update::percent(&progress, total).to_string(),
            );
            (
                tr_args("install.update_downloading", &text_args),
                div().into_any_element(),
            )
        }
        Stage::Preparing { tag } => (
            format!("Verifying {tag}..."),
            div().into_any_element(),
        ),
        Stage::ReadyToRestart { tag, .. } => (
            tr_args("install.update_ready_body", &args("version", tag)),
            Button::new("settings-about-restart-now")
                .primary()
                .label(tr("install.restart_now"))
                .on_click(|_, _, cx| app_update::restart_to_apply(cx))
                .into_any_element(),
        ),
        Stage::Failed {
            detail,
            fallback_tag,
        } => {
            let controls = h_flex().gap(px(8.)).items_center().child(
                text_button("settings-about-check-updates", tr("install.check_now"))
                    .on_click(|_, _, cx| app_update::check_for_updates(cx)),
            );
            let controls = match fallback_tag {
                Some(tag) => controls.child(
                    text_button("settings-about-open-release", tr("install.open_release"))
                        .on_click(move |_, _, cx| app_update::open_release(&tag, cx)),
                ),
                None => controls,
            };
            (
                tr_args("install.update_failed", &args("detail", detail)),
                controls.into_any_element(),
            )
        }
    };

    control_row(tr("install.updates_title"), detail, control)
}

pub fn render(cx: &App) -> Div {
    let build_id = updater::running_version();
    let copied = build_id.to_owned();
    v_flex()
        .w_full()
        .child(caption("RUSTY TEAMS"))
        .child(control_row(
            tr("settings.help.version"),
            version_text(build_id),
            div(),
        ))
        .child(control_row(
            tr("settings.about.build"),
            build_id.to_owned(),
            text_button("settings-copy-build", tr("common.copy")).on_click(move |_, _, cx| {
                cx.write_to_clipboard(ClipboardItem::new_string(copied.clone()))
            }),
        ))
        .child(updates_row(cx))
}
