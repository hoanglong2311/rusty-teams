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
| Chat list, folders, pins | `crates/app/src/views/sidebar.rs`, state in `crates/app-state/src/sidebar_model.rs` |
| Messages, reactions, save and pin | `crates/app/src/views/conversation.rs`, rows in `crates/app-state/src/rows.rs`, reaction toolbar in `crates/app/src/views/message_actions.rs`, save/pin/forward in `crates/app-state/src/message_actions.rs`. Reaction requests are `set_reaction` in `crates/core/src/actions.rs` |
| Composer, formatting, drafts | `crates/app/src/views/composer.rs`, model `crates/core/src/draft.rs`, saved text `crates/store/src/drafts.rs`. The send request is `send_message` in `crates/core/src/actions.rs` |
| Sync, paging, hide, unread | `crates/core/src/engine.rs`, tests `crates/core/tests/engine.rs`, transport `crates/core/src/remote.rs` and `crates/chatsvc/` |
| Call window and media | `crates/app/src/views/call_view.rs` and the other `call_*.rs` files, state in `crates/app-call-model/`, actions in `crates/app-state/src/call/actions.rs`, media loop `drive` in `crates/calling/src/call/mod.rs` |
| Demo data | Chats in `crates/app-state/src/demo.rs`. Call scenes in `crates/app-call-model/src/demo.rs` and `demo_scene.rs` |
| Layout overlap rules | `crates/app/src/layout_guard.rs` |

## Before you open the PR

Do this without being asked, before you open the PR. Then open it ready for review, not as a draft: the PR gate checks it when it opens and turns it back into a draft with a comment if something is missing. A draft that nobody marks ready is never reviewed. The PR template's HTML comments do not count: a section that is only a comment is empty. The PR gate check enforces the same list (CONTRIBUTING.md, "When a PR is ready for review"). `gate: no visual` and `gate: skip` are for maintainers only.

The body follows the PR template: `## Summary` shown first (a few sentences, a Before/After table, the screenshot), then `## Review`, `## Tests`, `## Problem` (when item 2 applies) and `## AI model`, collapsed as `<details><summary>Tests</summary>` blocks. A plain `##` heading counts the same.

1. Commit, run `git fetch origin`, and get at least two independent reviews of `git diff origin/main...HEAD`. A reviewer must not have written the change: a fresh agent session, a subagent, or a review command such as `/code-review` or `/review` (on Copilot, a Copilot code review on the open PR counts as one; add it to `## Review` afterwards). Fix or answer every valid finding. In `## Review`, write one line per review (what ran it), then one line per finding: fixed, or not fixed and why.
2. No link to an issue on this repo (`#n` or its URL, with or without `Closes`): write `## Problem` (at least 80 characters). Say what is wrong or missing, when a user hits it (steps or when/then), and what should happen instead. Link only an issue that exists. Write `Closes #123` only when the PR finishes that issue, `Part of #123` otherwise.
3. A `feat` PR links an issue labelled `status: accepted` (any link, `Closes` is not needed). A maintainer sets that label. Do not add it yourself. Without it, open the PR as a draft, say so in the description, and mark it ready for review once the issue is accepted.
4. A change under `crates/app/src/views/`, `settings/`, `agents/`, the toast and call card files in `notify/`, a `crates/app/src/*_view.rs` file, `crates/app-ui-kit/src/`, or `locales/` needs a screenshot in the body, taken with `cargo run -p app -- --demo` or `scripts/headless-shot.sh`. No visible change: tick `- [x] No visible change` and say why. Never a real account.
5. In `## Tests`, say what ran and what did not. A change under `crates/` or `vendor/` names the app version and the OS where you tested (`Tested: 0.6.1 on Linux`). If the diff touches Windows-only code, say whether you built it on Windows. A bug report names the same version and OS where it happens.
6. Scope: no planning folders in the diff (`openspec/`, `.specify/`, `.kiro/`). A `vendor/` change says why in the summary.
7. At most 5 open PRs, drafts included.
8. Title: `type(scope): message`. Type is one of `feat fix perf refactor docs test chore ci build`, the scope is lowercase, no emoji. Write it from the user's view. It becomes the release note line.
9. After opening, check the PR gate's comment, or run `python3 .github/scripts/pr_gate.py --dry-run <PR number>`. If it lists anything, add it; if the PR is a draft, mark it ready for review again.

## Fork macOS release gate

Before building or publishing any macOS release on this fork (`hoanglong2311/rusty-teams`), read [docs/release-macos.md](docs/release-macos.md) and use `scripts/release-macos.sh` — **never** publish directly with `gh release create` or push an unverified `v*` tag:

1. **Version & branch**: bump `[workspace.package].version` in `Cargo.toml`, run `CARGO_INCREMENTAL=0 cargo update --workspace`, and merge into `main` via PR (`--merge` for upstream syncs, never squash). Never tag `vX.Y.Z` when `Cargo.toml` is still on an older version.
2. **Public repo hygiene**: commit with a `@users.noreply.github.com` email (no company/personal email), no `Co-Authored-By`, and no internal or real-account data.
3. **Mandatory local gate**: run `scripts/release-macos.sh vX.Y.Z` (enforces clean tree, zero conflict markers, `Cargo.toml == tag`, disk space & `CARGO_INCREMENTAL=0`, `cargo test -p app-base --lib --target aarch64-apple-darwin --release --locked`, `cargo check -p app --target aarch64-apple-darwin --release --locked`, `TEAMS_RELEASE_TAG` binary stamp, `codesign --verify --deep --strict`, `Info.plist`, ZIP magic `PK\x03\x04`, and `SHA256SUMS`).
4. **Manual smoke & publish**: complete the smoke checklist in `docs/release-macos.md` on the built `.app`, get explicit confirmation, then publish via `scripts/release-macos.sh vX.Y.Z --publish --notes-file <notes.md> --smoke-verified` (`.github/workflows/build.yml` never auto-publishes on tag push; CI publishing requires `workflow_dispatch` with `smoke_verified: true` and skips overwrite if a manual release with assets already exists).
5. **Homebrew tap**: a published stable `v*` release triggers `.github/workflows/homebrew-tap.yml`, which bumps `Casks/rusty-teams.rb` in `hoanglong2311/homebrew-tap` (needs the `HOMEBREW_TAP_TOKEN` secret). Check that run after publishing; keep the in-repo `Casks/rusty-teams.rb` in step in a follow-up PR.
