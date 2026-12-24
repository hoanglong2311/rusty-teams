mod chat_run;
pub mod demo;
pub mod errors;
#[cfg(any(test, feature = "test-support"))]
pub mod fixtures;
pub mod kills;
pub mod lanes;
pub mod mcp_bridge;
pub mod message_context;
pub mod runs;
pub mod session_options;
pub mod settings_problems;
pub mod store;

use std::path::PathBuf;
use std::time::Duration;

use agents::{AgentAction, AgentProfile, AgentSettings, Environment};
use app_base::ui_locale::{tr, tr_with};
pub use app_ui_kit::{settings_controls, spinner};
use gpui_kit::*;

pub use runs::{
    AgentRun, AgentRuns, AgentRunsEvent, AgentRunsHandle, HeldRevision, RunState, StartOptions,
    StartRequest, needs_dialog,
};

use crate::app_state::{AppHandle, AppState};

pub fn install(app: Entity<AppState>, cx: &mut App) {
    let runs = cx.new(|cx| AgentRuns::new(app, cx));
    cx.set_global(AgentRunsHandle(runs));
}

const MCP_POLL_INTERVAL: Duration = Duration::from_millis(100);
const MCP_WAIT_LIMIT: Duration = Duration::from_secs(5);
const MCP_CONFIG_FOLDER: &str = "agent-mcp";

fn mcp_config_directory() -> Option<PathBuf> {
    ::store::account::process()
        .data_local_dir()
        .map(|folder| folder.join(MCP_CONFIG_FOLDER))
}

pub fn runs_handle(cx: &App) -> Option<Entity<AgentRuns>> {
    cx.try_global::<AgentRunsHandle>()
        .map(|handle| handle.0.clone())
}

/// Chat profile for «Write with», or `None` when Microsoft Copilot is selected.
pub fn local_writer(cx: &App) -> Option<AgentProfile> {
    runs_handle(cx)?
        .read(cx)
        .settings()
        .write_with_profile()
        .cloned()
}

pub fn agents_enabled(cx: &App) -> bool {
    runs_handle(cx).is_some_and(|runs| !runs.read(cx).settings().actions.is_empty())
}

pub fn raise_notice(text: String, cx: &mut App) {
    let Some(handle) = cx.try_global::<AppHandle>() else {
        return;
    };
    handle
        .0
        .clone()
        .update(cx, |state, cx| state.raise_notice(text, None, cx));
}

pub fn start_run(
    action_id: &str,
    conversation_id: &str,
    message_id: &str,
    extra: &str,
    options: StartOptions,
    cx: &mut App,
) {
    let Some(runs) = runs_handle(cx) else {
        return;
    };
    let started = runs.update(cx, |runs, cx| {
        runs.start_with(action_id, conversation_id, message_id, extra, options, cx)
    });
    if let Err(error) = started {
        raise_notice(
            tr_with("agent_run.could_not_start", &[("error", error.as_str())]),
            cx,
        );
    }
}

pub fn start_run_when_mcp_ready(
    action_id: String,
    conversation_id: String,
    message_id: String,
    extra: String,
    options: StartOptions,
    cx: &mut App,
) {
    cx.spawn(async move |cx| {
        let mut waited = Duration::ZERO;
        while waited < MCP_WAIT_LIMIT && !cx.update(|cx| mcp_bridge::endpoint(cx).is_some()) {
            cx.background_executor().timer(MCP_POLL_INTERVAL).await;
            waited += MCP_POLL_INTERVAL;
        }
        cx.update(|cx| {
            if mcp_bridge::endpoint(cx).is_none() {
                raise_notice(tr("agent_run.mcp_unavailable"), cx);
            }
            start_run(
                &action_id,
                &conversation_id,
                &message_id,
                &extra,
                options,
                cx,
            );
        });
    })
    .detach();
}

pub fn retry_run(run_id: u64, cx: &mut App) {
    let Some(runs) = runs_handle(cx) else {
        return;
    };
    let retried = runs.update(cx, |runs, cx| runs.retry(run_id, cx));
    if let Err(error) = retried {
        raise_notice(
            tr_with("agent_run.could_not_start", &[("error", error.as_str())]),
            cx,
        );
    }
}

pub fn delegate(request: StartRequest, cx: &mut App) {
    let Some(runs) = runs_handle(cx) else {
        return;
    };
    let action = runs
        .read(cx)
        .settings()
        .actions
        .iter()
        .find(|action| action.id == request.action_id)
        .cloned();
    let Some(action) = action else {
        return;
    };
    let allowed = mcp_bridge::chat_allowed(&request.conversation_id, cx);
    if needs_dialog(&action, allowed) {
        runs.update(cx, |_, cx| cx.emit(AgentRunsEvent::StartRequested(request)));
    } else {
        start_run(
            &request.action_id,
            &request.conversation_id,
            &request.message_id,
            "",
            StartOptions::default(),
            cx,
        );
    }
}

pub fn open_settings(cx: &mut App) {
    if let Some(runs) = runs_handle(cx) {
        runs.update(cx, |_, cx| cx.emit(AgentRunsEvent::OpenSettings));
    }
}

/// True when "Open session" can do something: the run is known and its agent still
/// exists with an open session command. Codex, Cursor and Antigravity have none.
pub fn can_open_session(session_id: &str, cx: &App) -> bool {
    !session_id.is_empty()
        && runs_handle(cx).is_some_and(|runs| {
            let runs = runs.read(cx);
            runs.by_session(session_id)
                .is_some_and(|run| can_open_agent_session(runs.settings(), &run.agent_id))
        })
}

pub fn open_session(session_id: &str, cx: &mut App) {
    let found = runs_handle(cx).and_then(|runs| {
        let runs = runs.read(cx);
        runs.by_session(session_id)
            .map(|run| (run.clone(), runs.settings().clone()))
    });
    match found {
        Some((run, settings)) => open_run_session(&run, &settings, cx),
        None => raise_notice(tr("agent_run.not_from_app"), cx),
    }
}

/// Reports whether the app can open a terminal session for `agent_id` on this platform.
/// On macOS, host agents that support `--resume` can open in Terminal.app even when no custom
/// `open_session_command` is configured.
pub fn can_open_agent_session(settings: &AgentSettings, agent_id: &str) -> bool {
    if settings.can_open_session(agent_id) {
        return true;
    }
    #[cfg(target_os = "macos")]
    {
        settings
            .agents
            .iter()
            .find(|agent| agent.id == agent_id)
            .is_some_and(|agent| {
                agent.environment == Environment::Host && agents::supports_resume(agent)
            })
    }
    #[cfg(not(target_os = "macos"))]
    {
        false
    }
}

#[cfg(target_os = "macos")]
fn first_command_token(command: &str) -> Option<String> {
    let trimmed = command.trim_start();
    if trimmed.is_empty() {
        return None;
    }
    let mut chars = trimmed.chars();
    let first = chars.next()?;
    if first == '"' || first == '\'' {
        let rest = chars.as_str();
        let end = rest.find(first)?;
        let token = &rest[..end];
        (!token.is_empty()).then(|| token.to_owned())
    } else {
        trimmed
            .split_whitespace()
            .next()
            .filter(|token| !token.is_empty())
            .map(str::to_owned)
    }
}

#[cfg(target_os = "macos")]
fn expand_home_dir(path: &str) -> String {
    let trimmed = path.trim();
    let home = std::env::var("HOME").unwrap_or_else(|_| ".".to_owned());
    if trimmed.is_empty() || trimmed == "~" {
        home
    } else if let Some(rest) = trimmed.strip_prefix("~/") {
        format!("{home}/{rest}")
    } else {
        trimmed.to_owned()
    }
}

#[cfg(target_os = "macos")]
fn macos_terminal_open_invocation(
    profile: &agents::AgentProfile,
    working_dir: &str,
    session_id: &str,
) -> Result<agents::Invocation, String> {
    if session_id.trim().is_empty()
        || !session_id
            .chars()
            .all(|ch| ch.is_ascii_alphanumeric() || matches!(ch, '-' | '_' | '.'))
    {
        return Err(tr("errors.invocation.invalid_session_id"));
    }
    let cli = first_command_token(&profile.command)
        .ok_or_else(|| tr("errors.invocation.empty_command"))?;
    let cwd = expand_home_dir(working_dir);
    const SCRIPT: &str = concat!(
        "on run argv\n",
        "  set cwd to item 1 of argv\n",
        "  set cli to item 2 of argv\n",
        "  set sid to item 3 of argv\n",
        "  tell application \"Terminal\"\n",
        "    activate\n",
        "    do script \"cd -- \" & quoted form of cwd & \" && \" & quoted form of cli & \" --resume \" & quoted form of sid\n",
        "  end tell\n",
        "end run",
    );
    Ok(agents::Invocation {
        program: "/usr/bin/osascript".to_owned(),
        args: vec![
            "-e".to_owned(),
            SCRIPT.to_owned(),
            "--".to_owned(),
            cwd,
            cli,
            session_id.to_owned(),
        ],
        cwd: None,
        stdin: None,
        env: Vec::new(),
    })
}

/// `settings` are the ones `AgentRuns` holds, as `can_open_session` reads them, so the button
/// and the click agree. They are passed in: `AgentRuns` may be updating when this runs.
fn open_run_session(run: &AgentRun, settings: &AgentSettings, cx: &mut App) {
    let Some(profile) = settings
        .agents
        .iter()
        .find(|profile| profile.id == run.agent_id)
    else {
        raise_notice(tr("agent_run.agent_gone"), cx);
        return;
    };
    let action = AgentAction {
        working_dir: run.working_dir.clone(),
        ..AgentAction::default()
    };
    let invocation = if profile.open_session_command.trim().is_empty()
        && profile.environment == Environment::Host
        && agents::supports_resume(profile)
    {
        #[cfg(target_os = "macos")]
        {
            macos_terminal_open_invocation(profile, &run.working_dir, &run.session_id)
        }
        #[cfg(not(target_os = "macos"))]
        {
            agents::open_session_invocation(profile, &action, &run.session_id)
                .map_err(|error| errors::describe_invocation(&error))
        }
    } else {
        agents::open_session_invocation(profile, &action, &run.session_id)
            .map_err(|error| errors::describe_invocation(&error))
    };
    let spawned = invocation.and_then(|invocation| {
        let mut command = std::process::Command::new(&invocation.program);
        command
            .args(&invocation.args)
            .envs(invocation.env.iter().map(|(key, value)| (key, value)));
        #[cfg(target_os = "linux")]
        app_base::linux_gpu::keep_from(&mut command);
        #[cfg(target_os = "linux")]
        app_base::linux_fonts::keep_from(&mut command);
        command.spawn().map(drop).map_err(|error| error.to_string())
    });
    if let Err(error) = spawned {
        raise_notice(
            tr_with("agent_run.could_not_open", &[("error", error.as_str())]),
            cx,
        );
    }
}

/// The two actions every new install starts with are stored under their English labels; while the
/// user has not renamed them they are shown in the UI language.
pub fn display_action_label(label: &str) -> String {
    match label {
        "Answer this" => tr("agent_run.action_answer"),
        "Build this" => tr("agent_run.action_build"),
        other => other.to_owned(),
    }
}

pub fn environment_label(environment: &Environment) -> String {
    match environment {
        Environment::Host => {
            if cfg!(windows) {
                "Windows".to_owned()
            } else {
                tr("agents.settings.host")
            }
        }
        Environment::Wsl { distro: None } => "WSL".to_owned(),
        Environment::Wsl {
            distro: Some(distro),
        } => tr_with("agent_run.wsl_distro", &[("distro", distro.as_str())]),
    }
}
