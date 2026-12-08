//! Full screen on macOS 26 and later: the page starts below a pinned title bar.
//!
//! In full screen the window's content view and its WKWebView fill the whole window, and the
//! title bar is a separate window (`NSToolbarFullScreenWindow`) laid over the top 32 pt of it.
//! Nothing tells WebKit about the bar: `contentLayoutRect`, the safe-area insets and the
//! webview's `obscuredContentInsets` are all zero, so an app's toolbar ends up underneath it.
//! In a window AppKit sets that inset itself, and the page sits below the title bar.
//!
//! So on every resize (entering and leaving full screen both resize) [`on_resized`] sets the
//! webview's top `obscuredContentInsets` to however much of the window the bar covers, and
//! zero when it is not there. The bar can appear a moment after the resize, so the check runs
//! once more shortly after. It never runs from the bar sliding in on hover (that does not
//! resize the window), so with an auto-hiding bar the page does not jump.
//!
//! Only the inset is ours. AppKit does not take it back once we have set one, so on leaving
//! full screen it is set to the window's own value (the content view's top safe-area inset,
//! 32 in a window). Windows and Linux have no such bar, so there it does nothing.

use tauri::{Runtime, Window};

/// A rectangle in AppKit screen coordinates (origin bottom left, y up).
// Only the macOS build and the tests use it.
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Rect {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
}

/// How far down from the top of `window` the `bar` reaches: the height of the intersection of
/// the two, if the bar covers the window's top edge. A bar that is off-screen (above the top
/// of the window, as it is when it has slid away), beside the window, or lower down and not
/// touching the top edge covers nothing.
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
pub(crate) fn top_overlap(window: Rect, bar: Rect) -> f64 {
    let across = bar.x < window.x + window.w && bar.x + bar.w > window.x;
    let window_top = window.y + window.h;
    let reaches_top = bar.y + bar.h >= window_top && bar.y < window_top;
    if !across || !reaches_top {
        return 0.0;
    }
    (window_top - bar.y).min(window.h).max(0.0)
}

/// Call from the window-event handler for `WindowEvent::Resized`.
pub(crate) fn on_resized<R: Runtime>(window: &Window<R>) {
    #[cfg(all(target_os = "macos", not(test)))]
    mac::on_resized(window);
    #[cfg(not(all(target_os = "macos", not(test))))]
    let _ = window;
}

#[cfg(all(target_os = "macos", not(test)))]
mod mac {
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::time::Duration;

    use objc2::runtime::AnyObject;
    use objc2::{class, msg_send, MainThreadMarker};
    use objc2_app_kit::{NSWindow, NSWindowStyleMask};
    use objc2_foundation::{NSEdgeInsets, NSRect};

    use tauri::Manager;

    use super::{top_overlap, Rect, Runtime, Window};

    /// How long to wait for the title bar to settle before looking once more.
    const RECHECK: Duration = Duration::from_millis(400);

    pub(super) fn on_resized<R: Runtime>(window: &Window<R>) {
        let Some(webview_window) = window.app_handle().get_webview_window(window.label()) else {
            return;
        };
        // An ordinary resize in a window, with no inset of ours to undo, has nothing to do:
        // no main-thread call and no recheck while the user drags an edge.
        let full = webview_window.is_fullscreen().unwrap_or(false);
        if !full && !OURS.load(Ordering::SeqCst) {
            return;
        }
        apply(&webview_window);
        let again = webview_window.clone();
        std::thread::spawn(move || {
            std::thread::sleep(RECHECK);
            apply(&again);
        });
    }

    fn apply<R: Runtime>(window: &tauri::WebviewWindow<R>) {
        let _ = window.with_webview(|platform| {
            if MainThreadMarker::new().is_none() {
                return;
            }
            // SAFETY: `inner` is the live WKWebView and `ns_window` its NSWindow, both valid
            // for this call, which runs on the main thread.
            unsafe {
                let webview = platform.inner() as *mut AnyObject;
                let ns_window = platform.ns_window() as *const NSWindow;
                if webview.is_null() || ns_window.is_null() {
                    return;
                }
                let full = (*ns_window)
                    .styleMask()
                    .contains(NSWindowStyleMask::FullScreen);
                let inset = if full {
                    bar_height(&*ns_window)
                } else {
                    // Back in a window: AppKit's own inset is the content view's safe area.
                    safe_top(&*ns_window)
                };
                set_top_inset(webview, inset, full);
            }
        });
    }

    /// The top safe-area inset of the content view: the title bar's height in a window.
    fn safe_top(window: &NSWindow) -> f64 {
        let Some(view) = window.contentView() else {
            return 0.0;
        };
        // SAFETY: `safeAreaInsets` is a plain NSView getter returning NSEdgeInsets.
        let insets: NSEdgeInsets = unsafe { msg_send![&*view, safeAreaInsets] };
        insets.top
    }

    /// The height of the full-screen title bar over `window`; 0 when it is not there.
    fn bar_height(window: &NSWindow) -> f64 {
        let frame: NSRect = window.frame();
        let window_rect = rect(frame);
        // SAFETY: `NSApp.windows` is an NSArray of NSWindow; main thread only, checked by caller.
        unsafe {
            let app: *mut AnyObject = msg_send![class!(NSApplication), sharedApplication];
            let windows: *mut AnyObject = msg_send![app, windows];
            let count: usize = msg_send![windows, count];
            for i in 0..count {
                let other: *mut AnyObject = msg_send![windows, objectAtIndex: i];
                let name = (*other).class().name().to_string_lossy().into_owned();
                // KVO can wrap the class as `NSKVONotifying_NSToolbarFullScreenWindow`.
                if !name.ends_with("NSToolbarFullScreenWindow") {
                    continue;
                }
                let visible: bool = msg_send![other, isVisible];
                if !visible {
                    continue;
                }
                let bar_frame: NSRect = msg_send![other, frame];
                return top_overlap(window_rect, rect(bar_frame));
            }
        }
        0.0
    }

    fn rect(r: NSRect) -> Rect {
        Rect {
            x: r.origin.x,
            y: r.origin.y,
            w: r.size.width,
            h: r.size.height,
        }
    }

    /// Whether the inset on the webview is one we set. Outside full screen AppKit owns it, so
    /// we only ever undo our own.
    static OURS: AtomicBool = AtomicBool::new(false);

    /// Set only the top inset, and only if it changed, so nothing is laid out twice.
    ///
    /// In full screen `top` is the bar's height. Outside it AppKit owns the inset, but it does
    /// not take it back once we have set our own (measured on macOS 27), so after leaving full
    /// screen `top` is the window's own value and is set once, then left alone.
    ///
    /// # Safety
    /// `webview` is a live WKWebView and this is the main thread.
    unsafe fn set_top_inset(webview: *mut AnyObject, top: f64, full_screen: bool) {
        let current: NSEdgeInsets = msg_send![webview, obscuredContentInsets];
        if !full_screen && !OURS.swap(false, Ordering::SeqCst) {
            return;
        }
        if (current.top - top).abs() < 0.5 {
            return;
        }
        if full_screen {
            OURS.store(true, Ordering::SeqCst);
        }
        let next = NSEdgeInsets {
            top,
            left: current.left,
            bottom: current.bottom,
            right: current.right,
        };
        let _: () = msg_send![webview, setObscuredContentInsets: next];
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const WINDOW: Rect = Rect {
        x: 0.0,
        y: 0.0,
        w: 2056.0,
        h: 1290.0,
    };

    fn bar(y: f64) -> Rect {
        Rect {
            x: 0.0,
            y,
            w: 2056.0,
            h: 32.0,
        }
    }

    #[test]
    fn a_pinned_bar_covers_its_height() {
        assert_eq!(top_overlap(WINDOW, bar(1258.0)), 32.0);
    }

    #[test]
    fn a_bar_half_slid_away_covers_part_of_it() {
        assert_eq!(top_overlap(WINDOW, bar(1274.0)), 16.0);
    }

    #[test]
    fn a_bar_above_the_window_covers_nothing() {
        assert_eq!(top_overlap(WINDOW, bar(1290.0)), 0.0);
        assert_eq!(top_overlap(WINDOW, bar(1400.0)), 0.0);
    }

    #[test]
    fn a_bar_lower_down_is_not_a_title_bar() {
        assert_eq!(top_overlap(WINDOW, bar(500.0)), 0.0);
    }

    #[test]
    fn a_bar_on_another_screen_covers_nothing() {
        let beside = Rect {
            x: 2056.0,
            ..bar(1258.0)
        };
        assert_eq!(top_overlap(WINDOW, beside), 0.0);
    }
}
