use std::ffi::OsStr;
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StagedApp {
    pub bundle: PathBuf,
    pub staging_root: PathBuf,
}

pub fn app_bundle_path_from_exe(exe: &Path) -> Option<PathBuf> {
    let macos_dir = exe.parent()?;
    if macos_dir.file_name() != Some(OsStr::new("MacOS")) {
        return None;
    }
    let contents_dir = macos_dir.parent()?;
    if contents_dir.file_name() != Some(OsStr::new("Contents")) {
        return None;
    }
    let bundle_dir = contents_dir.parent()?;
    if bundle_dir.extension() != Some(OsStr::new("app")) {
        return None;
    }
    Some(bundle_dir.to_path_buf())
}

pub fn sanitize_tag(tag: &str) -> String {
    let sanitized: String = tag
        .chars()
        .map(|ch| {
            if ch.is_ascii_alphanumeric() || matches!(ch, '.' | '_' | '-') {
                ch
            } else {
                '_'
            }
        })
        .collect();
    if sanitized.is_empty() {
        "update".to_owned()
    } else {
        sanitized
    }
}

#[cfg(target_os = "macos")]
pub fn current_app_bundle() -> Option<PathBuf> {
    let exe = std::env::current_exe().ok()?;
    let bundle = app_bundle_path_from_exe(&exe)?;
    bundle
        .join("Contents/Info.plist")
        .is_file()
        .then_some(bundle)
}

#[cfg(not(target_os = "macos"))]
pub fn current_app_bundle() -> Option<PathBuf> {
    None
}

pub fn can_replace_bundle(bundle: &Path) -> bool {
    let Some(parent) = bundle.parent() else {
        return false;
    };
    let probe = parent.join(format!(".rusty-teams-update-probe-{}", std::process::id()));
    match fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&probe)
    {
        Ok(_) => {
            let _ = fs::remove_file(&probe);
            true
        }
        Err(_) => false,
    }
}

#[cfg(target_os = "macos")]
pub fn prepare_staged_app(zip_bytes: &[u8], tag: &str) -> Result<StagedApp, String> {
    use std::process::Command;

    let staging_root = std::env::temp_dir().join(format!(
        "rusty-teams-update-{}-{}",
        sanitize_tag(tag),
        std::process::id()
    ));
    let _ = fs::remove_dir_all(&staging_root);
    fs::create_dir_all(&staging_root).map_err(|error| error.to_string())?;

    let result = (|| {
        let zip_path = staging_root.join("update.zip");
        let extracted_dir = staging_root.join("extracted");
        fs::create_dir_all(&extracted_dir).map_err(|error| error.to_string())?;
        fs::write(&zip_path, zip_bytes).map_err(|error| error.to_string())?;

        let extract_output = Command::new("/usr/bin/ditto")
            .arg("-x")
            .arg("-k")
            .arg(&zip_path)
            .arg(&extracted_dir)
            .output()
            .map_err(|error| format!("ditto extract failed: {error}"))?;
        let _ = fs::remove_file(&zip_path);
        if !extract_output.status.success() {
            return Err(format!(
                "ditto extract exited with {}: {}",
                extract_output.status,
                String::from_utf8_lossy(&extract_output.stderr).trim()
            ));
        }

        let preferred = extracted_dir.join("Rusty Teams.app");
        let bundle = if preferred.is_dir() {
            preferred
        } else {
            let mut apps = Vec::new();
            for entry in fs::read_dir(&extracted_dir).map_err(|error| error.to_string())? {
                let entry = entry.map_err(|error| error.to_string())?;
                let path = entry.path();
                if path.is_dir() && path.extension() == Some(OsStr::new("app")) {
                    apps.push(path);
                }
            }
            if apps.len() == 1 {
                apps.remove(0)
            } else {
                return Err("extracted archive does not contain a single .app bundle".to_owned());
            }
        };

        if !bundle.join("Contents/Info.plist").is_file()
            || !bundle.join("Contents/MacOS/teams").is_file()
        {
            return Err("staged .app bundle is missing Contents/Info.plist or teams binary".to_owned());
        }

        let _ = Command::new("/usr/bin/xattr")
            .args(["-dr", "com.apple.quarantine"])
            .arg(&bundle)
            .output();

        let verify_output = Command::new("/usr/bin/codesign")
            .args(["--verify", "--deep", "--strict"])
            .arg(&bundle)
            .output()
            .map_err(|error| format!("codesign verify failed: {error}"))?;
        if !verify_output.status.success() {
            return Err(format!(
                "codesign verify failed: {}",
                String::from_utf8_lossy(&verify_output.stderr).trim()
            ));
        }

        Ok(StagedApp {
            bundle,
            staging_root: staging_root.clone(),
        })
    })();

    if result.is_err() {
        let _ = fs::remove_dir_all(&staging_root);
    }
    result
}

#[cfg(not(target_os = "macos"))]
pub fn prepare_staged_app(_zip_bytes: &[u8], _tag: &str) -> Result<StagedApp, String> {
    Err("unsupported platform".to_owned())
}

#[cfg(target_os = "macos")]
pub fn apply_and_relaunch(staged: &StagedApp, target_app: &Path) -> Result<(), String> {
    use std::process::{Command, Stdio};

    if !staged.bundle.is_dir() {
        return Err("staged app bundle no longer exists".to_owned());
    }
    if !target_app.is_dir() {
        return Err("target app bundle does not exist".to_owned());
    }

    let script = r#"
old_pid="$1"
staged_app="$2"
target_app="$3"
staging_root="$4"

i=0
while [ "$i" -lt 150 ] && kill -0 "$old_pid" 2>/dev/null; do
  sleep 0.1
  i=$((i + 1))
done

backup="${target_app}.backup.$$"
rm -rf "$backup"
if ! mv "$target_app" "$backup"; then
  exit 1
fi

if /usr/bin/ditto "$staged_app" "$target_app"; then
  rm -rf "$backup" "$staging_root"
  /usr/bin/open "$target_app"
else
  rm -rf "$target_app"
  mv "$backup" "$target_app"
  exit 1
fi
"#;

    Command::new("/bin/sh")
        .arg("-c")
        .arg(script)
        .arg("rusty-teams-macos-updater")
        .arg(std::process::id().to_string())
        .arg(&staged.bundle)
        .arg(target_app)
        .arg(&staged.staging_root)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map(|_| ())
        .map_err(|error| format!("failed to start updater helper: {error}"))
}

#[cfg(not(target_os = "macos"))]
pub fn apply_and_relaunch(_staged: &StagedApp, _target_app: &Path) -> Result<(), String> {
    Err("unsupported platform".to_owned())
}

#[cfg(test)]
mod tests {
    use std::path::{Path, PathBuf};

    use super::{app_bundle_path_from_exe, sanitize_tag};

    #[test]
    fn resolves_app_bundle_from_bundle_executable() {
        assert_eq!(
            app_bundle_path_from_exe(Path::new("/Applications/Rusty Teams.app/Contents/MacOS/teams")),
            Some(PathBuf::from("/Applications/Rusty Teams.app"))
        );
        assert_eq!(
            app_bundle_path_from_exe(Path::new("/Users/dev/target/release/teams")),
            None
        );
        assert_eq!(
            app_bundle_path_from_exe(Path::new("/Applications/Rusty Teams.dir/Contents/MacOS/teams")),
            None
        );
    }

    #[test]
    fn sanitizes_tags_for_temp_paths() {
        assert_eq!(sanitize_tag("v0.10.1-rc"), "v0.10.1-rc");
        assert_eq!(sanitize_tag("v0.10.1/rc:1"), "v0.10.1_rc_1");
        assert_eq!(sanitize_tag(""), "update");
    }
}
