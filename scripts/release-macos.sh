#!/usr/bin/env bash
# Enforceable macOS release gate, packager, and GitHub Release publisher.
# See docs/release-macos.md for the full standard and manual smoke checklist.
set -euo pipefail

usage() {
  cat <<'EOF'
Usage:
  scripts/release-macos.sh <vX.Y.Z> [--out-dir <dir>] [--allow-branch] [--prerelease]
  scripts/release-macos.sh <vX.Y.Z> --publish --notes-file <path> --smoke-verified [--repo <owner/repo>] [--tap-repo <owner/repo>] [--skip-homebrew-tap] [--out-dir <dir>] [--prerelease]
  scripts/release-macos.sh --help

Modes:
  Stage only (default)  Runs all local gates (1-5), builds & signs .app, stages zip + SHA256SUMS.
  --publish             Runs strict gates (disallows --allow-branch), verifies release notes &
                        manual smoke attestation, publishes GitHub Release, syncs the Homebrew tap
                        cask directly for stable arm64 releases, and cancels any auto-triggered
                        tag CI Build workflow run.

Options:
  --out-dir <dir>       Output directory for staged zip and SHA256SUMS (default: dist/<tag>)
  --allow-branch        Allow stage-only build from a branch other than main or unsynced HEAD
  --prerelease          Allow SemVer pre-release tags (e.g. v0.11.2-rc.1) and mark release prerelease
  --publish             Publish to GitHub Releases after all gates pass
  --notes-file <path>   Path to non-empty Markdown release notes (required with --publish)
  --smoke-verified      Confirm manual smoke checklist in docs/release-macos.md passed (required with --publish)
  --repo <owner/repo>   Target GitHub repo for --publish (default: hoanglong2311/rusty-teams)
  --tap-repo <o/r>      Homebrew tap repo to bump on stable arm64 --publish (default: hoanglong2311/homebrew-tap)
  --skip-homebrew-tap   Skip automatic Homebrew tap update on --publish
  -h, --help            Show this help text

Environment:
  MACOS_TARGET                  Target triple (default: aarch64-apple-darwin)
  ALLOW_NON_NOREPLY_EMAIL=1     Bypass @users.noreply.github.com check on --publish
  MIN_FREE_DISK_GIB             Minimum free GiB required on / (default: 3)

Gates (fail-fast, cannot be skipped):
  1. Repo & git hygiene         Clean tree, zero conflict markers, main synced on --publish, noreply config + commit emails
  2. Version & tag parity       Strict SemVer tag == Cargo.toml [workspace.package].version, tag unpublished and not pointing elsewhere
  3. Disk & incremental guard   >= 3 GiB free on /, clears incremental cache, sets CARGO_INCREMENTAL=0
  4. Locked tests & check       cargo test -p app-base --lib --release --locked + cargo check -p app --locked
  5. Build & artifact verify    TEAMS_RELEASE_TAG stamped, codesign --deep --strict, Info.plist, arch, PK header, SHA256SUMS
  6. Publish & tap sync         --smoke-verified, non-empty --notes-file, gh auth, release create, sync Homebrew tap cask, cancel tag CI Build
EOF
}

fail() {
  echo "FAIL: $*" >&2
  exit 1
}

warn() {
  echo "WARN: $*" >&2
}

step() {
  echo ""
  echo "=== $1 ==="
}

TAG=""
OUT_DIR=""
ALLOW_BRANCH=0
PRERELEASE=0
PUBLISH=0
NOTES_FILE=""
SMOKE_VERIFIED=0
REPO="hoanglong2311/rusty-teams"
TAP_REPO="hoanglong2311/homebrew-tap"
SKIP_HOMEBREW_TAP=0

while [[ $# -gt 0 ]]; do
  case "$1" in
    -h|--help)
      usage
      exit 0
      ;;
    --out-dir)
      [[ $# -ge 2 ]] || fail "--out-dir requires a path"
      OUT_DIR="$2"
      shift 2
      ;;
    --allow-branch)
      ALLOW_BRANCH=1
      shift
      ;;
    --prerelease)
      PRERELEASE=1
      shift
      ;;
    --publish)
      PUBLISH=1
      shift
      ;;
    --notes-file)
      [[ $# -ge 2 ]] || fail "--notes-file requires a path"
      NOTES_FILE="$2"
      shift 2
      ;;
    --smoke-verified)
      SMOKE_VERIFIED=1
      shift
      ;;
    --repo)
      [[ $# -ge 2 ]] || fail "--repo requires owner/repo"
      REPO="$2"
      shift 2
      ;;
    --tap-repo)
      [[ $# -ge 2 ]] || fail "--tap-repo requires owner/repo"
      TAP_REPO="$2"
      shift 2
      ;;
    --skip-homebrew-tap)
      SKIP_HOMEBREW_TAP=1
      shift
      ;;
    -*)
      fail "Unknown option: $1 (run with --help)"
      ;;
    *)
      if [[ -z "$TAG" ]]; then
        TAG="$1"
      else
        fail "Unexpected extra argument: $1 (run with --help)"
      fi
      shift
      ;;
  esac
done

[[ -n "$TAG" ]] || fail "Missing release tag argument <vX.Y.Z> (run with --help)"

if [[ "$PUBLISH" -eq 1 && "$ALLOW_BRANCH" -eq 1 ]]; then
  fail "--allow-branch cannot be combined with --publish"
fi

if [[ "$PUBLISH" -eq 1 ]]; then
  [[ "$SMOKE_VERIFIED" -eq 1 ]] || fail "--publish requires --smoke-verified (confirm docs/release-macos.md checklist passed)"
  [[ -n "$NOTES_FILE" ]] || fail "--publish requires --notes-file <path>"
  [[ -s "$NOTES_FILE" ]] || fail "--notes-file does not exist or is empty: $NOTES_FILE"
fi

# Gate 1 (early repo/tag checks)
step "Gate 1/6: Repo & git hygiene"
[[ -f Cargo.toml && -x scripts/build-macos.sh ]] || fail "Run this script from the repository root"

if [[ -n "$(git status --porcelain)" ]]; then
  git status -s >&2
  fail "Working tree is not clean; commit or stash changes before releasing"
fi

if git grep -n -E '^(<<<<<<<|=======|>>>>>>>)' >/dev/null; then
  git grep -n -E '^(<<<<<<<|=======|>>>>>>>)' >&2
  fail "Unresolved git conflict markers found in tracked files"
fi

AUTHOR_EMAIL="$(git config user.email || true)"
[[ -n "$AUTHOR_EMAIL" ]] || fail "git config user.email is empty"
if [[ "$AUTHOR_EMAIL" != *@users.noreply.github.com ]]; then
  if [[ "$PUBLISH" -eq 1 && "${ALLOW_NON_NOREPLY_EMAIL:-0}" != "1" ]]; then
    fail "git user.email ($AUTHOR_EMAIL) does not end with @users.noreply.github.com (set ALLOW_NON_NOREPLY_EMAIL=1 to override)"
  else
    warn "git user.email ($AUTHOR_EMAIL) does not end with @users.noreply.github.com"
  fi
fi

PREV_TAG="$(git describe --tags --abbrev=0 --match 'v*' HEAD^ 2>/dev/null || true)"
CHECK_RANGE="HEAD^..HEAD"
if [[ -n "$PREV_TAG" ]]; then
  CHECK_RANGE="${PREV_TAG}..HEAD"
fi
EXCLUDES=()
if git rev-parse --verify -q origin/main >/dev/null 2>&1; then
  EXCLUDES+=(^origin/main)
fi
BAD_COMMITS=""
while IFS='|' read -r sha ae ce; do
  [[ -n "$sha" ]] || continue
  if [[ "$ae" != *@users.noreply.github.com || "$ce" != *@users.noreply.github.com ]]; then
    BAD_COMMITS+="${sha} (author=${ae}, committer=${ce})"$'\n'
  fi
done < <(git log --format='%h|%ae|%ce' "$CHECK_RANGE" "${EXCLUDES[@]+"${EXCLUDES[@]}"}")
if [[ -n "$BAD_COMMITS" ]]; then
  if [[ "$PUBLISH" -eq 1 && "${ALLOW_NON_NOREPLY_EMAIL:-0}" != "1" ]]; then
    printf '%s' "$BAD_COMMITS" >&2
    fail "Committed metadata contains non-noreply email(s) since ${PREV_TAG:-HEAD^} (set ALLOW_NON_NOREPLY_EMAIL=1 to override)"
  else
    warn "Committed metadata contains non-noreply email(s) since ${PREV_TAG:-HEAD^}:"
    printf '%s' "$BAD_COMMITS" >&2
  fi
fi

# Gate 2: Version & tag parity
step "Gate 2/6: Version & tag parity"
if [[ "$PRERELEASE" -eq 1 ]]; then
  [[ "$TAG" =~ ^v[0-9]+\.[0-9]+\.[0-9]+-[0-9A-Za-z.-]+$ ]] || fail "Invalid prerelease tag '$TAG' (expected vX.Y.Z-suffix)"
else
  [[ "$TAG" =~ ^v[0-9]+\.[0-9]+\.[0-9]+$ ]] || fail "Invalid stable SemVer tag '$TAG' (expected vX.Y.Z; pass --prerelease for RC tags)"
fi

VER="${TAG#v}"
CARGO_VER="$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)"
[[ -n "$CARGO_VER" ]] || fail "Could not read workspace version from Cargo.toml"
[[ "$CARGO_VER" == "$VER" ]] || fail "Tag version '$VER' does not match Cargo.toml version '$CARGO_VER'"
echo "OK: tag $TAG matches Cargo.toml version $CARGO_VER"

if [[ "$PUBLISH" -eq 1 || "$ALLOW_BRANCH" -eq 0 ]]; then
  CURRENT_BRANCH="$(git rev-parse --abbrev-ref HEAD)"
  [[ "$CURRENT_BRANCH" == "main" ]] || fail "Must be on 'main' branch (currently on '$CURRENT_BRANCH'; pass --allow-branch for stage-only testing)"

  REMOTE="origin"
  if git remote get-url fork >/dev/null 2>&1; then
    REMOTE="fork"
  fi
  echo "Fetching $REMOTE/main..."
  git fetch "$REMOTE" main >/dev/null
  LOCAL_HEAD="$(git rev-parse HEAD)"
  REMOTE_HEAD="$(git rev-parse "$REMOTE/main")"
  [[ "$LOCAL_HEAD" == "$REMOTE_HEAD" ]] || fail "HEAD ($LOCAL_HEAD) does not match $REMOTE/main ($REMOTE_HEAD)"
  echo "OK: main is synced with $REMOTE/main ($LOCAL_HEAD)"
fi

if [[ "$PUBLISH" -eq 1 ]]; then
  command -v gh >/dev/null 2>&1 || fail "gh CLI is required for --publish"
  gh auth status >/dev/null 2>&1 || fail "gh CLI is not authenticated (run 'gh auth login')"
  if gh release view "$TAG" --repo "$REPO" >/dev/null 2>&1; then
    fail "GitHub Release $TAG already exists on $REPO"
  fi
  LOCAL_TAG_COMMIT="$(git rev-parse -q --verify "refs/tags/$TAG^{commit}" 2>/dev/null || true)"
  if [[ -n "$LOCAL_TAG_COMMIT" && "$LOCAL_TAG_COMMIT" != "$LOCAL_HEAD" ]]; then
    fail "Local tag $TAG already exists and points to $LOCAL_TAG_COMMIT != HEAD ($LOCAL_HEAD)"
  fi
  REMOTE_TAG_LINES="$(git ls-remote --tags "$REMOTE" "refs/tags/$TAG" "refs/tags/$TAG^{}")"
  if [[ -n "$REMOTE_TAG_LINES" ]]; then
    REMOTE_TAG_COMMIT="$(printf '%s\n' "$REMOTE_TAG_LINES" | awk '/\^\{\}$/ { print $1 }' | tail -1)"
    if [[ -z "$REMOTE_TAG_COMMIT" ]]; then
      REMOTE_TAG_COMMIT="$(printf '%s\n' "$REMOTE_TAG_LINES" | awk 'NR==1 { print $1 }')"
    fi
    if [[ "$REMOTE_TAG_COMMIT" != "$LOCAL_HEAD" ]]; then
      fail "Remote tag $TAG on $REMOTE already exists and points to $REMOTE_TAG_COMMIT != HEAD ($LOCAL_HEAD)"
    fi
  fi
  echo "OK: gh authenticated, release $TAG does not exist on $REPO, and tag target is valid"
fi

TARGET="${MACOS_TARGET:-aarch64-apple-darwin}"
case "$TARGET" in
  aarch64-apple-darwin) ARCH="arm64"; EXPECTED_FILE_ARCH="arm64" ;;
  x86_64-apple-darwin) ARCH="x86_64"; EXPECTED_FILE_ARCH="x86_64" ;;
  *) fail "Unsupported MACOS_TARGET='$TARGET' (expected aarch64-apple-darwin or x86_64-apple-darwin)" ;;
esac

# Gate 3: Disk space & incremental guard
step "Gate 3/6: Disk space & incremental guard"
export CARGO_INCREMENTAL=0
INCREMENTAL_DIR="target/$TARGET/release/incremental"
if [[ -d "$INCREMENTAL_DIR" ]]; then
  echo "Removing stale incremental cache: $INCREMENTAL_DIR"
  rm -rf "$INCREMENTAL_DIR"
fi

MIN_FREE_GIB="${MIN_FREE_DISK_GIB:-3}"
FREE_KIB="$(df -Pk / | awk 'NR==2 { print $4 }')"
FREE_GIB="$((FREE_KIB / 1024 / 1024))"
echo "Free disk on /: ${FREE_GIB} GiB (minimum required: ${MIN_FREE_GIB} GiB)"
(( FREE_GIB >= MIN_FREE_GIB )) || fail "Not enough free disk space on / (${FREE_GIB} GiB < ${MIN_FREE_GIB} GiB)"
if (( FREE_GIB < 6 )); then
  warn "Low free disk space (${FREE_GIB} GiB). Consider deleting target/ after publishing."
fi

# Gate 4: Locked unit tests & app check
step "Gate 4/6: Locked unit tests & app check"
cargo test -p app-base --lib --target "$TARGET" --release --locked
cargo check -p app --target "$TARGET" --release --locked
echo "OK: app-base unit tests and locked app check passed"

# Gate 5: Signed build & artifact verification
step "Gate 5/6: Signed build & artifact verification"
TEAMS_RELEASE_TAG="$TAG" MACOS_TARGET="$TARGET" scripts/build-macos.sh crates/app teams

OUT_ROOT="target/$TARGET/release"
APP="$OUT_ROOT/TeamsMe.app"
ZIP_SRC="$OUT_ROOT/teams-macos.zip"
[[ -d "$APP" ]] || fail "Missing built app bundle: $APP"
[[ -f "$ZIP_SRC" ]] || fail "Missing built zip archive: $ZIP_SRC"

codesign --verify --deep --strict --verbose=2 "$APP"

SHORT_VER="$(/usr/libexec/PlistBuddy -c 'Print :CFBundleShortVersionString' "$APP/Contents/Info.plist")"
BUILD_VER="$(/usr/libexec/PlistBuddy -c 'Print :CFBundleVersion' "$APP/Contents/Info.plist")"
BUNDLE_ID="$(/usr/libexec/PlistBuddy -c 'Print :CFBundleIdentifier' "$APP/Contents/Info.plist")"
[[ "$SHORT_VER" == "$VER" ]] || fail "Info.plist CFBundleShortVersionString ($SHORT_VER) != $VER"
[[ "$BUILD_VER" == "$VER" ]] || fail "Info.plist CFBundleVersion ($BUILD_VER) != $VER"
[[ "$BUNDLE_ID" == "app.rusty-teams.teams" ]] || fail "Info.plist CFBundleIdentifier ($BUNDLE_ID) != app.rusty-teams.teams"

BIN_FILE_INFO="$(file "$APP/Contents/MacOS/teams")"
echo "$BIN_FILE_INFO"
[[ "$BIN_FILE_INFO" == *"$EXPECTED_FILE_ARCH"* ]] || fail "Binary arch mismatch: expected $EXPECTED_FILE_ARCH"

LC_ALL=C grep -aFq "$TAG" "$APP/Contents/MacOS/teams" || fail "Binary does not appear to contain stamped release tag '$TAG'"
echo "OK: binary embeds release tag $TAG"

OUT_DIR="${OUT_DIR:-dist/$TAG}"
mkdir -p "$OUT_DIR"
ZIP_NAME="rusty-teams-$VER-macos-$ARCH.zip"
cp "$ZIP_SRC" "$OUT_DIR/$ZIP_NAME"

# Verify ZIP magic bytes (PK\x03\x04) expected by release_feed.rs
ZIP_MAGIC="$(head -c 4 "$OUT_DIR/$ZIP_NAME" | od -An -tx1 | tr -d ' \n')"
[[ "$ZIP_MAGIC" == "504b0304" ]] || fail "Unexpected ZIP magic bytes '$ZIP_MAGIC' (expected 504b0304)"

(
  cd "$OUT_DIR"
  shasum -a 256 "$ZIP_NAME" > SHA256SUMS
  shasum -a 256 -c SHA256SUMS
  cat SHA256SUMS
)

echo "OK: Staged verified artifacts in $OUT_DIR"

if [[ "$PUBLISH" -eq 0 ]]; then
  echo ""
  echo "Stage complete. Next steps:"
  echo "  1. Quit any running TeamsMe (Cmd+Q)."
  echo "  2. Open and smoke-test: open \"$APP\""
  echo "  3. Complete the manual checklist in docs/release-macos.md."
  echo "  4. Publish with:"
  echo "     scripts/release-macos.sh $TAG --publish --notes-file <notes.md> --smoke-verified"
  exit 0
fi

# Gate 6: Publish to GitHub Releases, sync Homebrew tap cask, and cancel any tag CI Build
step "Gate 6/6: Publish GitHub Release, sync Homebrew tap & cancel tag CI Build"
RELEASE_FLAGS=(--repo "$REPO" --target main --title "$TAG" --notes-file "$NOTES_FILE")
if [[ "$PRERELEASE" -eq 1 ]]; then
  RELEASE_FLAGS+=(--prerelease)
else
  RELEASE_FLAGS+=(--latest)
fi

gh release create "$TAG" "${RELEASE_FLAGS[@]}" "$OUT_DIR/$ZIP_NAME" "$OUT_DIR/SHA256SUMS"

if [[ "$PRERELEASE" -eq 0 && "$ARCH" == "arm64" && "$SKIP_HOMEBREW_TAP" -eq 0 ]]; then
  ZIP_SHA256="$(awk -v n="$ZIP_NAME" '$2 == n || $2 == "*"n { print $1 }' "$OUT_DIR/SHA256SUMS" | head -1)"
  [[ "$ZIP_SHA256" =~ ^[0-9a-f]{64}$ ]] || fail "Could not read valid sha256 for $ZIP_NAME from $OUT_DIR/SHA256SUMS"
  echo "Syncing Homebrew tap $TAP_REPO (Casks/rusty-teams.rb) to $VER ($ZIP_SHA256)..."
  TAP_DIR="$(mktemp -d)"
  trap 'rm -rf "$TAP_DIR"' EXIT
  gh repo clone "$TAP_REPO" "$TAP_DIR" -- --depth 1
  CASK_FILE="$TAP_DIR/Casks/rusty-teams.rb"
  [[ -f "$CASK_FILE" ]] || fail "Casks/rusty-teams.rb not found in $TAP_REPO"

  CURRENT_TAP_VER="$(sed -n -E 's/^  version "([^"]+)"$/\1/p' "$CASK_FILE")"
  SHOULD_BUMP_TAP=1
  if [[ -n "$CURRENT_TAP_VER" && "$CURRENT_TAP_VER" != "$VER" ]]; then
    NEWEST_TAP_VER="$(printf '%s\n%s\n' "$CURRENT_TAP_VER" "$VER" | sort -V | tail -1)"
    if [[ "$NEWEST_TAP_VER" != "$VER" ]]; then
      warn "Tap $TAP_REPO is already at newer version $CURRENT_TAP_VER; skipping bump to $VER"
      SHOULD_BUMP_TAP=0
    fi
  fi

  if [[ "$SHOULD_BUMP_TAP" -eq 1 ]]; then
    VERSION="$VER" SHA256="$ZIP_SHA256" ruby -e '
      path = ARGV[0]
      content = File.read(path)
      content.sub!(/^  version "[^"]+"$/, %Q(  version "#{ENV.fetch("VERSION")}")) || abort("version line not found")
      content.sub!(/^  sha256 "[^"]+"$/, %Q(  sha256 "#{ENV.fetch("SHA256")}")) || abort("sha256 line not found")
      content.sub!(/^  name "Rusty Teams"$/, %Q(  name "TeamsMe"))
      content.sub!(/^  app "Rusty Teams\.app"$/, %Q(  app "TeamsMe.app"))
      content.gsub!("{{appdir}}/Rusty Teams.app", "{{appdir}}/TeamsMe.app")
      File.write(path, content)
    ' "$CASK_FILE"
    ruby -c "$CASK_FILE"

    AUTHOR_NAME="$(git config user.name || echo 'Long Nguyen')"
    git -C "$TAP_DIR" config user.name "$AUTHOR_NAME"
    git -C "$TAP_DIR" config user.email "$AUTHOR_EMAIL"
    git -C "$TAP_DIR" add Casks/rusty-teams.rb
    if git -C "$TAP_DIR" diff --cached --quiet; then
      echo "OK: $TAP_REPO is already up to date at $VER"
    else
      git -C "$TAP_DIR" commit -q -m "chore: bump rusty-teams to v${VER} (TeamsMe.app)"
      git -C "$TAP_DIR" push origin HEAD:main
      echo "OK: Pushed v${VER} cask update to $TAP_REPO"
    fi
  fi
fi

sleep 8
RUN_ID="$(gh run list --repo "$REPO" --workflow Build --branch "$TAG" --limit 1 --json databaseId --jq '.[0].databaseId // empty' || true)"
if [[ -n "$RUN_ID" ]]; then
  echo "Cancelling auto-triggered tag CI Build run: $RUN_ID"
  gh run cancel "$RUN_ID" --repo "$REPO" || warn "Could not cancel Build run $RUN_ID; cancel it manually in GitHub Actions"
else
  echo "OK: No auto-triggered Build workflow run for tag $TAG"
fi

echo ""
echo "DONE: Published $TAG on $REPO from main and synced $TAP_REPO."
