use objc2::{AnyThread, MainThreadMarker, rc::Retained};
use objc2_app_kit::{NSApplication, NSImage, NSWorkspace, NSWorkspaceIconCreationOptions};
use objc2_foundation::{NSBundle, NSData};

/// Applies `dock_png` to the running macOS Dock icon, and optionally sets the `.app` bundle
/// Finder/pinned-Dock icon when running inside an `.app` bundle (`None` resets to the bundled icon).
pub fn set_app_icon(dock_png: Option<&[u8]>, update_bundle: bool) {
    let Some(mtm) = MainThreadMarker::new() else {
        return;
    };
    let image: Option<Retained<NSImage>> = dock_png.and_then(|bytes| {
        let data = NSData::with_bytes(bytes);
        NSImage::initWithData(NSImage::alloc(), &data)
    });
    if dock_png.is_some() && image.is_none() {
        return;
    }

    if update_bundle {
        let bundle_path = NSBundle::mainBundle().bundlePath();
        // Guard against stamping an icon onto `target/` or a directory when run unbundled (`cargo run`).
        if bundle_path.to_string().ends_with(".app") {
            let workspace = NSWorkspace::sharedWorkspace();
            let _ = workspace.setIcon_forFile_options(
                image.as_deref(),
                &bundle_path,
                NSWorkspaceIconCreationOptions::empty(),
            );
        }
    }

    let app = NSApplication::sharedApplication(mtm);
    // `image.as_deref()` is `Option<&NSImage>` valid for the call; AppKit retains it if needed.
    unsafe { app.setApplicationIconImage(image.as_deref()) };
    app.dockTile().display();
}
