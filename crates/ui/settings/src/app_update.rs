use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

use app_base::macos_update::{self, StagedApp};
use app_base::release_feed::{self, AvailableUpdate, UpdateCheckResult};
use gpui_kit::*;

const PROGRESS_REDRAW: Duration = Duration::from_millis(250);

#[derive(Clone)]
pub enum Stage {
    Idle,
    Checking,
    UpToDate {
        latest_tag: Option<String>,
    },
    Available {
        update: AvailableUpdate,
        can_install: bool,
    },
    Downloading {
        tag: String,
        progress: Arc<AtomicU64>,
        total: u64,
    },
    Preparing {
        tag: String,
    },
    ReadyToRestart {
        tag: String,
        staged: StagedApp,
        target_app: PathBuf,
    },
    Failed {
        detail: String,
        fallback_tag: Option<String>,
    },
}

struct AppUpdates {
    stage: Stage,
}

impl Global for AppUpdates {}

fn set_stage(stage: Stage, cx: &mut App) {
    if !cx.has_global::<AppUpdates>() {
        cx.set_global(AppUpdates { stage });
    } else {
        cx.global_mut::<AppUpdates>().stage = stage;
    }
    cx.refresh_windows();
}

pub fn stage(cx: &App) -> Stage {
    cx.try_global::<AppUpdates>()
        .map(|updates| updates.stage.clone())
        .unwrap_or(Stage::Idle)
}

pub fn percent(progress: &AtomicU64, total: u64) -> u64 {
    (progress.load(Ordering::Relaxed) * 100)
        .checked_div(total)
        .unwrap_or(0)
        .min(100)
}

pub fn check_for_updates(cx: &mut App) {
    check_with_options(true, None, cx);
}

/// Checks for updates without clobbering a tag dismissed with "Not now" during background polls.
pub fn check_in_background(manual: bool, declined_tag: Option<String>, cx: &mut App) {
    check_with_options(manual, declined_tag, cx);
}

fn check_with_options(manual: bool, declined_tag: Option<String>, cx: &mut App) {
    if matches!(
        stage(cx),
        Stage::Checking | Stage::Downloading { .. } | Stage::Preparing { .. } | Stage::ReadyToRestart { .. }
    ) {
        return;
    }
    if manual {
        set_stage(Stage::Checking, cx);
    }
    let find = release_feed::check_app_update(
        app_base::version::release_tag(),
        env!("CARGO_PKG_VERSION"),
        cx,
    );
    cx.spawn(async move |cx| {
        let found = find.await;
        cx.update(|cx| match found {
            Ok(UpdateCheckResult::UpToDate { latest_tag }) => {
                if manual {
                    set_stage(Stage::UpToDate { latest_tag }, cx);
                }
            }
            Ok(UpdateCheckResult::Available(update)) => {
                if !manual && declined_tag.as_deref() == Some(update.tag.as_str()) {
                    return;
                }
                let can_install = macos_update::current_app_bundle()
                    .is_some_and(|bundle| macos_update::can_replace_bundle(&bundle));
                set_stage(
                    Stage::Available {
                        update,
                        can_install,
                    },
                    cx,
                );
            }
            Err(detail) => {
                if manual {
                    set_stage(
                        Stage::Failed {
                            detail,
                            fallback_tag: None,
                        },
                        cx,
                    );
                } else {
                    log::warn!("update check failed: {detail}");
                }
            }
        });
    })
    .detach();
}

pub fn start_update(update: AvailableUpdate, cx: &mut App) {
    let Some(target_app) = macos_update::current_app_bundle() else {
        set_stage(
            Stage::Failed {
                detail: "Self-update is only supported when running from an installed .app bundle"
                    .to_owned(),
                fallback_tag: Some(update.tag),
            },
            cx,
        );
        return;
    };

    let tag = update.tag.clone();
    let total = update.asset.size;
    let progress = Arc::new(AtomicU64::new(0));
    set_stage(
        Stage::Downloading {
            tag: tag.clone(),
            progress: progress.clone(),
            total,
        },
        cx,
    );

    let download = release_feed::download_asset_bytes(update, progress, cx);
    cx.spawn(async move |cx| {
        let redraw = cx.spawn(async move |cx| {
            loop {
                cx.background_executor().timer(PROGRESS_REDRAW).await;
                cx.update(|cx| cx.refresh_windows());
            }
        });
        let downloaded = download.await;
        drop(redraw);

        let bytes = match downloaded {
            Ok(bytes) => bytes,
            Err(detail) => {
                cx.update(|cx| {
                    set_stage(
                        Stage::Failed {
                            detail,
                            fallback_tag: Some(tag),
                        },
                        cx,
                    );
                });
                return;
            }
        };

        let prepare_tag = tag.clone();
        let prepare = cx.update(|cx| {
            set_stage(Stage::Preparing { tag: tag.clone() }, cx);
            cx.background_executor()
                .spawn(async move { macos_update::prepare_staged_app(&bytes, &prepare_tag) })
        });
        let staged = prepare.await;

        cx.update(|cx| match staged {
            Ok(staged) => {
                set_stage(
                    Stage::ReadyToRestart {
                        tag,
                        staged,
                        target_app,
                    },
                    cx,
                );
            }
            Err(detail) => {
                set_stage(
                    Stage::Failed {
                        detail,
                        fallback_tag: Some(tag),
                    },
                    cx,
                );
            }
        });
    })
    .detach();
}

pub fn restart_to_apply(cx: &mut App) {
    let Stage::ReadyToRestart {
        tag,
        staged,
        target_app,
    } = stage(cx)
    else {
        return;
    };

    match macos_update::apply_and_relaunch(&staged, &target_app) {
        Ok(()) => cx.quit(),
        Err(detail) => {
            set_stage(
                Stage::Failed {
                    detail,
                    fallback_tag: Some(tag),
                },
                cx,
            );
        }
    }
}

pub fn open_release(tag: &str, cx: &mut App) {
    let url = release_feed::release_page_url(tag);
    app_base::open_link::open_url(cx, &url);
}

pub fn dismiss_available(cx: &mut App) {
    if matches!(stage(cx), Stage::Available { .. }) {
        set_stage(Stage::Idle, cx);
    }
}
