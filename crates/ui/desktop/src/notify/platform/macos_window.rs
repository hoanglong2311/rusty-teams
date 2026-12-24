use gpui_kit::Window;
use objc2::MainThreadMarker;
use objc2::rc::Retained;
use objc2_app_kit::{NSApplication, NSEvent, NSFloatingWindowLevel, NSScreen, NSView, NSWindow};
use objc2_foundation::{NSPoint, NSRect, NSSize};
use raw_window_handle::{HasWindowHandle, RawWindowHandle};

use super::{NativeHandle, WorkArea};

/// Looks up a still-live `NSWindow` owned by this application matching `handle`.
/// Checking `NSApplication::windows()` avoids dereferencing a stale pointer if the
/// window was closed and deallocated.
fn live_window(handle: NativeHandle, mtm: MainThreadMarker) -> Option<Retained<NSWindow>> {
    if handle == 0 {
        return None;
    }
    let app = NSApplication::sharedApplication(mtm);
    let windows = app.windows();
    let target = handle as *const NSWindow;
    windows
        .iter()
        .find(|window| Retained::as_ptr(window) == target)
}

/// Primary screen height in logical points (AppKit's coordinate origin is the bottom-left
/// of the primary screen, whereas GPUI uses top-left).
fn primary_screen_height(mtm: MainThreadMarker) -> Option<f64> {
    let screens = NSScreen::screens(mtm);
    let primary = screens.firstObject()?;
    Some(primary.frame().size.height)
}

pub fn native_handle(window: &Window) -> Option<NativeHandle> {
    let _mtm = MainThreadMarker::new()?;
    let raw = HasWindowHandle::window_handle(window).ok()?.as_raw();
    let RawWindowHandle::AppKit(handle) = raw else {
        return None;
    };
    let ns_view: &NSView = unsafe { handle.ns_view.cast::<NSView>().as_ref() };
    let ns_window = ns_view.window()?;
    Some(Retained::as_ptr(&ns_window) as isize)
}

pub fn prepare_toast_window(handle: NativeHandle) {
    let Some(mtm) = MainThreadMarker::new() else {
        return;
    };
    let Some(window) = live_window(handle, mtm) else {
        return;
    };
    window.setLevel(NSFloatingWindowLevel);
    window.setHasShadow(true);
}

pub fn work_area(handle: NativeHandle) -> Option<WorkArea> {
    let mtm = MainThreadMarker::new()?;
    let primary_height = primary_screen_height(mtm)?;
    let screen = live_window(handle, mtm)
        .and_then(|window| window.screen())
        .or_else(|| NSScreen::mainScreen(mtm))?;
    let visible = screen.visibleFrame();
    let left = visible.origin.x.round() as i32;
    let right = (visible.origin.x + visible.size.width).round() as i32;
    let top = (primary_height - (visible.origin.y + visible.size.height)).round() as i32;
    let bottom = (primary_height - visible.origin.y).round() as i32;
    Some(WorkArea {
        left,
        top,
        right,
        bottom,
        scale: 1.,
    })
}

pub fn place(handle: NativeHandle, x: i32, y: i32, width: i32, height: i32) {
    place_rect(handle, x, y, width, height);
}

pub fn cursor_x() -> Option<f32> {
    let _mtm = MainThreadMarker::new()?;
    Some(NSEvent::mouseLocation().x as f32)
}

pub fn place_rect(handle: NativeHandle, x: i32, y: i32, width: i32, height: i32) {
    let Some(mtm) = MainThreadMarker::new() else {
        return;
    };
    let Some(primary_height) = primary_screen_height(mtm) else {
        return;
    };
    let Some(window) = live_window(handle, mtm) else {
        return;
    };
    let origin = NSPoint::new(x as f64, primary_height - (y + height) as f64);
    let current = window.frame();
    if (current.size.width - width as f64).abs() < 0.5
        && (current.size.height - height as f64).abs() < 0.5
    {
        window.setFrameOrigin(origin);
    } else {
        let frame = NSRect::new(origin, NSSize::new(width as f64, height as f64));
        window.setFrame_display(frame, true);
    }
}

pub fn hide_window(handle: NativeHandle) {
    let Some(mtm) = MainThreadMarker::new() else {
        return;
    };
    if let Some(window) = live_window(handle, mtm) {
        window.orderOut(None);
    }
}

pub fn show_window_inactive(handle: NativeHandle) {
    let Some(mtm) = MainThreadMarker::new() else {
        return;
    };
    if let Some(window) = live_window(handle, mtm) {
        window.orderFrontRegardless();
    }
}

pub fn restore_and_raise(handle: NativeHandle) {
    let Some(mtm) = MainThreadMarker::new() else {
        return;
    };
    if let Some(window) = live_window(handle, mtm) {
        if window.isMiniaturized() {
            window.deminiaturize(None);
        }
        window.makeKeyAndOrderFront(None);
        #[allow(deprecated)]
        NSApplication::sharedApplication(mtm).activateIgnoringOtherApps(true);
    }
}
