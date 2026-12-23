use gpui_kit::Window;
use objc2::MainThreadMarker;
use objc2_app_kit::{NSFloatingWindowLevel, NSScreen, NSView, NSWindow};
use objc2_foundation::{NSPoint, NSRect, NSSize};
use raw_window_handle::{HasWindowHandle, RawWindowHandle};

use super::{NativeHandle, WorkArea};

/// Primary screen height in logical points (AppKit's coordinate origin is the bottom-left
/// of the primary screen, whereas GPUI uses top-left).
fn primary_screen_height(mtm: MainThreadMarker) -> Option<f64> {
    let screens = NSScreen::screens(mtm);
    let primary = screens.firstObject()?;
    Some(primary.frame().size.height)
}

pub fn native_handle(window: &Window) -> Option<NativeHandle> {
    let raw = HasWindowHandle::window_handle(window).ok()?.as_raw();
    let RawWindowHandle::AppKit(handle) = raw else {
        return None;
    };
    let ns_view: &NSView = unsafe { handle.ns_view.cast::<NSView>().as_ref() };
    let ns_window = ns_view.window()?;
    Some(objc2::rc::Retained::as_ptr(&ns_window) as isize)
}

pub fn prepare_toast_window(handle: NativeHandle) {
    if handle == 0 || MainThreadMarker::new().is_none() {
        return;
    }
    let window = unsafe { &*(handle as *const NSWindow) };
    window.setLevel(NSFloatingWindowLevel);
    window.setHasShadow(true);
}

pub fn work_area(handle: NativeHandle) -> Option<WorkArea> {
    let mtm = MainThreadMarker::new()?;
    let primary_height = primary_screen_height(mtm)?;
    let screen = if handle != 0 {
        let window = unsafe { &*(handle as *const NSWindow) };
        window.screen().or_else(|| NSScreen::mainScreen(mtm))
    } else {
        NSScreen::mainScreen(mtm)
    }?;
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

pub fn place_rect(handle: NativeHandle, x: i32, y: i32, width: i32, height: i32) {
    if handle == 0 {
        return;
    }
    let Some(mtm) = MainThreadMarker::new() else {
        return;
    };
    let Some(primary_height) = primary_screen_height(mtm) else {
        return;
    };
    let window = unsafe { &*(handle as *const NSWindow) };
    let frame = NSRect::new(
        NSPoint::new(x as f64, primary_height - (y + height) as f64),
        NSSize::new(width as f64, height as f64),
    );
    window.setFrame_display(frame, true);
}
