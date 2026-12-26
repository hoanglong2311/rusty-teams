# AGENTS.md

Rusty Teams: a native Microsoft Teams client in Rust (GPUI). It must behave like the Teams web client.

## Read first

- `GUARDRAILS.md`: where the app must match Teams and where it may differ. It wins over everything else.
- `CONTRIBUTING.md` before you start: scope, when to open an issue first, PR rules.

## Commands

| Task | Command |
|---|---|
| Run with demo data | `cargo run -p app -- --demo` |
| Format | `cargo fmt`, never `cargo fmt --all` |
| Test | `cargo t <filter>`: alias for `cargo test --workspace`, the filter picks the changed module's tests (`cargo t engine::`, `cargo t presence_link`). Never `cargo test -p <package>`: each package resolves its own feature set and rebuilds GPUI, libwebrtc and more in another variant, minutes and gigabytes every time you switch. Never run `cargo t` without a filter locally: that is all tests. |
| UI check | `cargo t layout_guard`, then `cargo build -p app && scripts/headless-shot.sh "$(mktemp --suffix=.png)"`. Linux only, needs Xvfb, xdotool and ImageMagick. The script header lists the input options. |

Code under `cfg(windows)` is not compiled by tests on Linux or macOS. CI builds it on Windows. If you change it and cannot build it, say so in the PR.

On a pull request the macOS check runs only when a changed file looks like macOS code (`.github/scripts/code_changed.py`); main checks every code change. If you change something that only macOS code uses elsewhere, run the Test workflow by hand on your branch (`workflow_dispatch` checks every platform) or say so in the PR.

## Rules

- No data from a real Teams account in code, tests, logs or screenshots. Use `--demo`.
- Testing on a real account follows the table in `GUARDRAILS.md`: nothing to other people without the account owner's yes, clean up afterwards.
- Teams behaviour you copy needs a source. `docs/research/` is local and may be missing. Name the source in the PR (Teams docs, a screenshot, the web client). If you have none, ask in the issue.
- `vendor/` holds our patched forks. Change it only when the fix belongs there, and say so in the commit body. `cargo fmt --all` would rewrite it.

## Where a change lives

Open these files first.

| Change | Files |
|---|---|
| Chat list, folders, pins | `crates/ui/sidebar/src/views/sidebar.rs`, state in `crates/ui/state/src/sidebar_model.rs` |
| Messages, reactions, save and pin | `crates/ui/conversation/src/views/conversation.rs`, rows in `crates/ui/state/src/rows.rs`, reaction toolbar in `crates/ui/conversation/src/views/message_actions.rs`, save/pin/forward in `crates/ui/state/src/message_actions.rs`. Reaction requests are `set_reaction` in `crates/core/src/actions.rs` |
| Composer, formatting, drafts | `crates/ui/composer/src/views/composer.rs`, model `crates/core/src/draft.rs`, saved text `crates/store/src/drafts.rs`. The send request is `send_message` in `crates/core/src/actions.rs` |
| Sync, paging, hide, unread | `crates/core/src/engine.rs`, tests `crates/core/tests/engine.rs`, transport `crates/core/src/remote.rs` and `crates/chatsvc/` |
| Call window and media | `crates/ui/call/src/views/call_view.rs` and the other `call_*.rs` files, state in `crates/ui/call-model/`, actions in `crates/ui/state/src/call/actions.rs`, media loop `drive` in `crates/calling/src/call/mod.rs` |
| Image, video and text viewer | `crates/ui/viewers/src/views/`, player in `crates/ui/viewers/src/video_player/` |
| Adaptive cards | `crates/ui/cards/src/views/adaptive_card.rs` and `card_*.rs` |
| Avatar, title bar, shortcuts | `crates/ui/widgets/src/views/` |
| Demo data | Chats in `crates/ui/state/src/demo.rs`. Call scenes in `crates/ui/call-model/src/demo.rs` and `demo_scene.rs` |
| Main window, start, quit, loaded orgs | `crates/app/src/views/shell.rs`, `main.rs`, `quit.rs`, `loaded_orgs.rs` |
| Settings | `crates/ui/settings/src/settings/` |
| Notifications | `crates/ui/notify/src/notify/center.rs` |
| Calendar | Views in `crates/ui/calendar/src/views/`, state in `crates/ui/calendar-state/src/`: grid `week.rs`, changes to events `events.rs`, accounts `accounts.rs`. Agenda and reminders in `crates/ui/state/src/call/calendar.rs` and `reminder.rs` |
| Profile card, switcher, new chat, chat menu | `crates/ui/people/src/views/` |
| Layout overlap rules | `crates/app/src/layout_guard.rs` |

## Crate layers

The app crates live in `crates/ui/`: the crate `app-call` is the folder `crates/ui/call`. The program itself is `crates/app`; everything else directly in `crates/` has no UI.

Every feature has its own crate, so an edit rebuilds that crate, the crates above it and `app`, not the whole UI. `scripts/time-rebuild.sh <file>` measures it.

| Layer | Crates |
|---|---|
| Binary | `app` |
| Features | `app-agents`, `app-calendar`, `app-calendar-state`, `app-call`, `app-cards`, `app-composer`, `app-conversation`, `app-notify`, `app-people`, `app-settings`, `app-sidebar`, `app-viewers` |
| Shared state | `app-agents-state` (agent runs, MCP server, proposals, activity center), `app-state` (`AppState`), `app-call-model` |
| Shared views | `app-widgets` (reads the app state), `app-ui-kit` (does not: theme, emoji, plain widgets) |
| Foundation | `app-desktop` (tray, badge, toasts, sounds), `app-demo` (sample content), `app-base` (no Teams, no agents) |

- A feature crate uses another feature crate only when `crates/app/src/crate_layers.rs` lists it. A test checks that.
- Every crate names what it takes from the crates below in its `lib.rs` and `views/mod.rs`. No glob import of a whole crate.
- What only one feature uses lives in that feature.
- Call actions stay in `app-state`: almost every one changes a call together with other state. Pure call state belongs in `app-call-model`.
- Code that two features need goes to `app-widgets`, or to `app-ui-kit` when it does not read `AppState`.
- A feature reaches the shell (main window, quit, sign out, pop out) through `crates/ui/widgets/src/views/app_hooks.rs`.
- A feature with much state keeps it in an entity of its own above `AppState`, as `app-calendar-state` does. It updates `AppState` through methods; `AppState` answers with events only, because an update from both sides at once panics. Only the crates that show the state depend on it.
- A test that needs the whole shell stays in `app`. A helper for tests in other crates is `#[cfg(any(test, feature = "test-support"))]`.
- A new app crate goes to `crates/ui/<name>`, is called `app-<name>`, and needs `opt-level = 1` under `[profile.release.package.<name>]` in the root `Cargo.toml`, and `-p <name>` in the macOS check in `.github/workflows/test.yml`.

## Before you open the PR

Do this without being asked, before you open the PR. Then open it ready for review, not as a draft: the PR gate checks it when it opens and turns it back into a draft with a comment if something is missing. A draft that nobody marks ready is never reviewed. The PR template's HTML comments do not count: a section that is only a comment is empty. The PR gate check enforces the same list (CONTRIBUTING.md, "When a PR is ready for review"). `gate: no visual` and `gate: skip` are for maintainers only.

The body follows the PR template: `## Summary` shown first (a few sentences, a Before/After table, the screenshot), then `## Review`, `## Tests`, `## Problem` (when item 2 applies) and `## AI model`, collapsed as `<details><summary>Tests</summary>` blocks. A plain `##` heading counts the same.

1. Commit, run `git fetch origin`, and get at least two independent reviews of `git diff origin/main...HEAD`. A reviewer must not have written the change: a fresh agent session, a subagent, or a review command such as `/code-review` or `/review` (on Copilot, a Copilot code review on the open PR counts as one; add it to `## Review` afterwards). Fix or answer every valid finding. In `## Review`, write one line per review (what ran it), then one line per finding: fixed, or not fixed and why.
2. No link to an issue on this repo (`#n` or its URL, with or without `Closes`): write `## Problem` (at least 80 characters). Say what is wrong or missing, when a user hits it (steps or when/then), and what should happen instead. Link only an issue that exists. Write `Closes #123` only when the PR finishes that issue, `Part of #123` otherwise.
3. A `feat` PR links an issue labelled `status: accepted` (any link, `Closes` is not needed). A maintainer sets that label. Do not add it yourself. Without it, open the PR as a draft, say so in the description, and mark it ready for review once the issue is accepted.
4. A change under `views/`, `settings/` or `agents/` of `app` or a feature crate, the toast and call card files in `notify/`, `crates/ui/ui-kit/src/`, or `locales/` needs a screenshot in the body, taken with `cargo run -p app -- --demo` or `scripts/headless-shot.sh`. No visible change: tick `- [x] No visible change` and say why. Never a real account.
5. In `## Tests`, say what ran and what did not. A change under `crates/` or `vendor/` names the app version and the OS where you tested (`Tested: 0.6.1 on Linux`). If the diff touches Windows-only code, say whether you built it on Windows. A bug report names the same version and OS where it happens.
6. Scope: no planning folders in the diff (`openspec/`, `.specify/`, `.kiro/`). A `vendor/` change says why in the summary.
7. At most 5 open PRs, drafts included.
8. Title: `type(scope): message`. Type is one of `feat fix perf refactor docs test chore ci build`, the scope is lowercase, no emoji. Write it from the user's view. It becomes the release note line.
9. After opening, check the PR gate's comment, or run `python3 .github/scripts/pr_gate.py --dry-run <PR number>`. If it lists anything, add it; if the PR is a draft, mark it ready for review again.

## Fork upstream sync gate

When merging upstream `main` into this fork (`hoanglong2311/rusty-teams`), complete all four checks before opening or merging the sync PR:

1. **Pre-sync security audit**: review `fork/main...origin/main` in a read-only pass (secrets, injection, auth/TLS changes, CI workflows, scripts, dependencies) before pulling upstream commits into `main`.
2. **Audit every fork-specific PR hunk-by-hunk**:
   - List merged fork PRs (`git log --first-parent --merges --oneline origin/main..fork/main` or `gh pr list --state merged`) and inspect `git diff <merge-commit>^1..<merge-commit>` for every file they touched.
   - Do **not** blindly run `git checkout --theirs` or `--ours` on files modified by the fork and patch only one piece back in.
   - When upstream moves or splits crates (for example `crates/app-*` into `crates/ui/*`), verify every fork hunk in core, state, shared UI, and views is ported to its new path.
3. **Run full test targets for touched areas, not single filtered test names**: run complete integration test files for any area customized by the fork or involved in conflicts (for example `CARGO_INCREMENTAL=0 cargo test --workspace --test adaptive_card --test markdown`, plus `toolbar_placement`, `settings_dialog`, `channel_delta`, `load_channel_records`, `bot_mention`, `ui_locale`, `release_feed`, and `crate_layers`).
4. **Smoke-test & merge strategy**:
   - Verify Adaptive Cards (nested-bracket Markdown links, `****bold****`, mentions, colors, wrapping columns, auto-sized images), hover reaction toolbar width on wide channel post/reply rows (not only short bubbles), and dialog z-order (opening Settings while a `@mention` or `:emoji` popup is open).
   - Always merge upstream sync PRs with a merge commit (`--merge`), **never** squash.

## Fork macOS release gate

Before building or publishing any macOS release on this fork (`hoanglong2311/rusty-teams`), read [docs/release-macos.md](docs/release-macos.md) and use `scripts/release-macos.sh` — **never** publish directly with `gh release create` or push an unverified `v*` tag:

1. **Version & branch**: bump `[workspace.package].version` in `Cargo.toml`, run `CARGO_INCREMENTAL=0 cargo update --workspace`, and merge into `main` via PR (`--merge` for upstream syncs, never squash). Never tag `vX.Y.Z` when `Cargo.toml` is still on an older version.
2. **Public repo hygiene**: commit with a `@users.noreply.github.com` email (no company/personal email), no `Co-Authored-By`, and no internal or real-account data.
3. **Mandatory local gate**: run `scripts/release-macos.sh vX.Y.Z` (enforces clean tree, zero conflict markers, `Cargo.toml == tag`, disk space & `CARGO_INCREMENTAL=0`, `cargo test -p app-base --lib --target aarch64-apple-darwin --release --locked`, `cargo check -p app --target aarch64-apple-darwin --release --locked`, `TEAMS_RELEASE_TAG` binary stamp, `codesign --verify --deep --strict`, `Info.plist`, ZIP magic `PK\x03\x04`, and `SHA256SUMS`).
4. **Manual smoke & publish**: complete the smoke checklist in `docs/release-macos.md` on the built `.app`, get explicit confirmation, then publish via `scripts/release-macos.sh vX.Y.Z --publish --notes-file <notes.md> --smoke-verified` (`.github/workflows/build.yml` never auto-publishes on tag push; CI publishing requires `workflow_dispatch` with `smoke_verified: true` and skips overwrite if a manual release with assets already exists).
5. **Homebrew tap (mandatory on every stable release)**: GitHub Actions may be disabled on this fork, so **never** rely solely on `.github/workflows/homebrew-tap.yml` or trust an old green run in `gh run list`. `scripts/release-macos.sh vX.Y.Z --publish` directly clones `hoanglong2311/homebrew-tap`, bumps `Casks/rusty-teams.rb` (`version`, `sha256`, `TeamsMe.app`), validates with `ruby -c`, and pushes to `main`. After publishing, always verify the live tap cask directly (`gh api repos/hoanglong2311/homebrew-tap/contents/Casks/rusty-teams.rb --jq '.content' | base64 -d | grep -E 'version|sha256'`) matches `vX.Y.Z` and `SHA256SUMS`; keep the in-repo `Casks/rusty-teams.rb` in step in a follow-up PR.
