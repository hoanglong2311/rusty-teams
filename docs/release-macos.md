# macOS release guide and checklist

This repository uses an enforceable local gate script (`scripts/release-macos.sh`) so no macOS release is uploaded to GitHub Releases unless every build, test, signing, and packaging check passes first.

## Golden rule

Never publish a release directly with `gh release create` or the GitHub web UI. Always run `scripts/release-macos.sh`:

- Stage and verify locally first (does not upload).
- Complete the manual smoke checklist below on the freshly built `.app`.
- Publish only with `--publish --notes-file <notes.md> --smoke-verified`.

## Branch and versioning standard

1. **SemVer tags**: use `vX.Y.Z` for stable releases (patch bumps for fork features so the next upstream minor stays free, e.g. `0.11.0` → `0.11.1`). Use `--prerelease` for tags containing `-` (e.g. `v0.11.2-rc.1`).
2. **Version parity**: update `[workspace.package].version` in `Cargo.toml` and run `CARGO_INCREMENTAL=0 cargo update --workspace` so `Cargo.lock` only bumps workspace crates.
3. **Merge strategy**:
   - Upstream sync PRs: merge with **Create a merge commit** (`--merge`), never squash, so upstream git ancestry stays intact for future syncs.
   - Feature PRs: merge via PR into `main` before publishing.
4. **Public repo hygiene**:
   - Commit with your `@users.noreply.github.com` email (no company email).
   - No `Co-Authored-By`, tokens, credentials, internal URLs, or real account data in code, commits, screenshots, or release notes.

## Automated local gates (`scripts/release-macos.sh`)

Every run enforces Gates 1–5 (fail-fast, cannot be skipped):

| Gate | What it checks | Failure prevented |
|---|---|---|
| 1. Repo & git hygiene | Repo root, clean working tree, zero conflict markers, `main` synced with `fork/main` (or `origin/main`), `noreply` email check on both local config and fork commits since the previous `v*` tag | Releasing dirty code, stale branch, conflict markers, or leaking email |
| 2. Version & tag parity | Strict SemVer tag matches `Cargo.toml` version; release tag does not already exist on GitHub or point to a different local/remote commit (`--publish`) | Tag/binary mismatch, overwriting an existing release, or attaching `main` artifacts to a stale tag |
| 3. Disk & incremental guard | Removes `target/<target>/release/incremental`, sets `CARGO_INCREMENTAL=0`, requires ≥ 3 GiB free on `/` (warns < 6 GiB) | Disk exhaustion (`os error 28`) during release builds |
| 4. Locked tests & check | `cargo test -p app-base --lib --target <target> --release --locked` and `cargo check -p app --target <target> --release --locked` | `ui_locale` parity breaks, `release_feed`/`macos_update` regressions, `custom_theme` WCAG failures, unlocked lockfile drift |
| 5. Build & artifact verify | `TEAMS_RELEASE_TAG=$TAG scripts/build-macos.sh crates/app teams`, `codesign --verify --deep --strict`, `Info.plist` (`CFBundleShortVersionString`, `CFBundleVersion`, `CFBundleIdentifier`), binary arch, `strings` tag stamp check (`$TAG`), ZIP magic `PK\x03\x04`, `SHA256SUMS` | Missing About version tag, invalid ad-hoc signature, corrupt zip, wrong arch/checksum |
| 6. Publish gate (`--publish`) | Requires `--smoke-verified`, non-empty `--notes-file`, `gh auth`, publishes release, cancels auto-triggered tag CI `Build` run | Unverified uploads or CI overwriting manual release assets |

## CI enforcement (`.github/workflows/build.yml`)

Pushing a `v*` tag directly to GitHub cannot bypass these checks:

1. **`gate` job** (`ubuntu-latest`): fails fast if tracked files contain conflict markers, if the SemVer tag does not match `Cargo.toml [workspace.package].version`, and outputs `already_published=true` if a manual release with assets already exists for that tag (preventing CI from overwriting manual release assets).
2. **`macos` job**: runs `cargo test -p app-base --lib --target aarch64-apple-darwin --release --locked` and `cargo check -p app --target aarch64-apple-darwin --release --locked`, builds with `TEAMS_RELEASE_TAG=$TAG`, and verifies `codesign --verify --deep --strict`, `Info.plist`, ZIP magic bytes `PK\x03\x04`, and embedded release tag string in the binary.
3. **`release` job**: **never** auto-publishes on tag push. It only runs via `workflow_dispatch` on a `v*` tag with `smoke_verified: true`, when both `gate` and `macos` succeed and `already_published != true` (or publish locally via `scripts/release-macos.sh --publish --smoke-verified`). The Homebrew cask update step uses `continue-on-error: true` so branch protection on `main` does not mark a valid release red.
4. **`Update Homebrew Tap` workflow** (`.github/workflows/homebrew-tap.yml`): bumps `version` and `sha256` of `Casks/rusty-teams.rb` in [`hoanglong2311/homebrew-tap`](https://github.com/hoanglong2311/homebrew-tap) when a stable release is published, edited or released, when a `v*` tag is pushed (after its release asset exists), or by hand (`gh workflow run homebrew-tap.yml -R hoanglong2311/rusty-teams [-f tag=vX.Y.Z]`). It skips drafts, prereleases and tags without a `rusty-teams-X.Y.Z-macos-arm64.zip` asset, and never moves the tap to an older version unless a tag is given by hand. Requires the repository secret `HOMEBREW_TAP_TOKEN` (fine-grained PAT, `Contents: Read and write` on `hoanglong2311/homebrew-tap`); without it the job only warns.

## Manual smoke checklist (before `--smoke-verified`)

Quit any running `/Applications/Rusty Teams.app` (`Cmd+Q`) first — the app is single-instance, so launching the new bundle while the old one is open only focuses the old window.

1. Launch the built bundle:
   ```sh
   open "target/aarch64-apple-darwin/release/Rusty Teams.app"
   ```
2. **Settings → About**: shows the exact `vX.Y.Z` tag and `main` commit SHA; **Check now** reaches GitHub Releases cleanly.
3. **Touch Bar / Notifications**: clicking a notification toast or closing a window causes no KVO crash (`_NSTouchBarFinderObservation`).
4. **Settings → Appearance and accessibility**:
   - Built-in color schemes and Frost Navy Xmas toggle work cleanly.
   - Custom Image Theme Studio: upload an image, adjust blur / panel opacity / background dim sliders, switch accent swatches, rename/delete preset.
   - Custom App Icon picker loads and resets properly.
5. **Adaptive Cards**: `<at>` mentions, Markdown links, bold/color formatting, column layout, and images render properly.
6. Run relevant checks from [docs/macos-smoke.md](macos-smoke.md) (sign-in cache, tray icon, calls/screen share if touched).

## Release notes standard

Include these sections in `<notes.md>` (public English, zero internal/PII data):

- **Header**: target platform/arch (`macOS Apple Silicon (arm64)`) and `main` commit SHA.
- **What's new in `vX.Y.Z`**: user-facing summary of changes.
- **Upstream Sync & Conflict Resolution (What Happened)** *(when syncing upstream)*: every conflicted file, how it was resolved, and confirmation that fork features were not regressed.
- **Previous Fork Features Included**: concise list of preserved fork features.
- **Install / Update (macOS Apple Silicon)**: Homebrew (`brew install --cask hoanglong2311/tap/rusty-teams`, `brew upgrade --cask rusty-teams`), in-app update (**Settings → About → Check now**), and manual zip steps including:
  ```sh
  xattr -dr com.apple.quarantine "/Applications/Rusty Teams.app"
  ```

## Release workflow

```sh
# 1. Stage and verify all automated gates locally (no upload)
scripts/release-macos.sh v0.11.2

# 2. Quit old app (Cmd+Q) and run the manual smoke checklist on the built .app
open "target/aarch64-apple-darwin/release/Rusty Teams.app"

# 3. Publish after smoke testing passes (re-runs gates, uploads, cancels tag CI Build)
scripts/release-macos.sh v0.11.2 --publish --notes-file /tmp/release-v0.11.2.md --smoke-verified

# 4. Optional: reclaim ~10+ GiB after publishing if disk space is tight
rm -rf target
```

Use `--allow-branch` only for stage-only testing on a feature branch; it is rejected with `--publish`.

`--publish` only cancels the tag `Build` run; `Update Homebrew Tap` keeps running and bumps `hoanglong2311/homebrew-tap`. Check it with `gh run list -R hoanglong2311/rusty-teams --workflow homebrew-tap.yml --limit 1`. The in-repo `Casks/rusty-teams.rb` is not bumped automatically (branch protection on `main`); update `version` and `sha256` in the next PR to keep the direct-tap install in step.
