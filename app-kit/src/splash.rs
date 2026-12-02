//! The launch splash: a small window that opens first, and a main window that shows once the
//! app says it is ready. Design: guidance `projects/app-kit/design/splash.md`; the story is
//! app-kit epic 07, story 01.
//!
//! Like models, not a plugin: the app calls [`open`] in `setup` and lists
//! [`app_kit_splash_painted`] and [`app_kit_splash_ready`] in its own `generate_handler!`.
//! The page calls only app-listed commands, so the app's capability files stay as they are.
//!
//! The order of a launch:
//! 1. The main window is created hidden (`"visible": false` in `tauri.conf.json`).
//! 2. [`open`] puts it back where it was, but not into full screen yet: a window in full screen
//!    goes onto its own Space and shows at once, and the splash would run unseen behind it.
//!    Then it creates the splash, hidden, centred on the display the main window is on. The
//!    log calls this "setup reached", and the clock starts here.
//! 3. The splash page shows its window once it has painted with its fonts
//!    ([`app_kit_splash_painted`]).
//! 4. The app calls [`app_kit_splash_ready`] once the main window has drawn what it needs. Once
//!    it is ready and the splash has been on screen for at least 2 s (counted from when it was
//!    shown, not from launch), the main window shows (going back into full screen if it was
//!    there at quit) and the splash fades and closes. If
//!    ready never comes, the main window shows after 10 s anyway: an app is never stuck
//!    behind its splash.
//!
//! Every step's time goes to stderr and, as one block per launch, to `splash.log` in the app's
//! log folder.
//!
//! Debug builds read three knobs from the environment, to check a launch:
//! - `PRESET_SPLASH_SLOW_MS`: hold ready back this long, with "Starting…" as the status.
//! - `PRESET_SPLASH_MIN_MS`: change the minimum time on screen.
//! - `PRESET_SPLASH_SEED`: replay a launch's look (the seed is in `splash.log`).

use std::io::Write as _;
use std::sync::Mutex;
use std::thread;
use std::time::{Duration, Instant};

use tauri::{AppHandle, Manager, PhysicalPosition, Runtime, WebviewUrl, WebviewWindowBuilder};

/// The splash stays on screen at least this long, counted from when it is shown, not from
/// launch: a dev build takes ~750 ms to paint it, so counting from launch left it up for a
/// quarter of a second (Georg, 2026-11-30; splash.md, open question 1).
const MIN_SHOWN: Duration = Duration::from_millis(2000);
/// If the app never says it is ready (a crash in the webview), show the main window anyway.
const GIVE_UP: Duration = Duration::from_secs(10);
/// How long the splash takes to fade once the main window is up.
const FADE: Duration = Duration::from_millis(160);
const SIZE: (f64, f64) = (480.0, 300.0);
/// The splash page's own corner radius (`border-radius` in the page), in points.
#[cfg(all(target_os = "macos", not(test)))]
const CORNER_RADIUS: f64 = 12.0;
const LABEL: &str = "splash";

/// The timing of a launch, with no window in it. Times are passed in so tests can choose them.
#[derive(Debug)]
pub(crate) struct Launch {
    start: Instant,
    min_shown: Duration,
    give_up: Duration,
    painted_at: Option<Instant>,
    ready: bool,
    handed_over: bool,
}

impl Launch {
    pub(crate) fn new(start: Instant, min_shown: Duration, give_up: Duration) -> Self {
        Self {
            start,
            min_shown,
            give_up,
            painted_at: None,
            ready: false,
            handed_over: false,
        }
    }

    /// The splash is on screen. True the first time; a second paint is ignored, and so is one
    /// after the hand-over.
    pub(crate) fn painted(&mut self, now: Instant) -> bool {
        if self.handed_over || self.painted_at.is_some() {
            return false;
        }
        self.painted_at = Some(now);
        true
    }

    /// The app is ready. True the first time; later calls are ignored.
    pub(crate) fn ready(&mut self, _now: Instant) -> bool {
        if self.handed_over || self.ready {
            return false;
        }
        self.ready = true;
        true
    }

    /// When the main window should show: the minimum after the splash was shown once the app
    /// is ready and the splash is up, otherwise the give-up (which also caps the first). Never
    /// before `now`. `None` once handed over.
    pub(crate) fn due(&self, now: Instant) -> Option<Instant> {
        if self.handed_over {
            return None;
        }
        let give_up = self.start + self.give_up;
        let at = match self.painted_at {
            Some(painted) if self.ready => (painted + self.min_shown).min(give_up),
            _ => give_up,
        };
        Some(at.max(now))
    }

    /// Ready and on screen: what the launch is waiting on before it can schedule the hand-over.
    pub(crate) fn ready_and_painted(&self) -> bool {
        self.ready && self.painted_at.is_some() && !self.handed_over
    }

    /// Mark the hand-over done. True only the first time, so exactly one caller does it.
    pub(crate) fn hand_over(&mut self) -> bool {
        !std::mem::replace(&mut self.handed_over, true)
    }
}

struct Inner {
    launch: Launch,
    /// The latest status, kept so the page gets it once it has loaded (an `eval` before then
    /// is lost: the spike's second finding).
    status: String,
    lines: Vec<String>,
}

/// The splash's state, managed by [`open`].
pub struct Splash {
    start: Instant,
    /// Debug knob: ready counts only from this time (`PRESET_SPLASH_SLOW_MS`).
    hold_ready_until: Option<Instant>,
    /// The main window was in full screen at quit: it goes back there at the hand-over.
    full_screen: bool,
    inner: Mutex<Inner>,
}

impl Splash {
    fn new(start: Instant, min_shown: Duration, hold: Option<Duration>) -> Self {
        Self {
            start,
            hold_ready_until: hold.map(|h| start + h),
            full_screen: false,
            inner: Mutex::new(Inner {
                launch: Launch::new(start, min_shown, GIVE_UP),
                status: String::new(),
                lines: Vec::new(),
            }),
        }
    }

    fn note(&self, what: &str) {
        let line = format!("{:>6} ms  {what}", self.start.elapsed().as_millis());
        eprintln!("[splash] {line}");
        self.inner.lock().unwrap().lines.push(line);
    }

    /// The page has painted: the status to send it (the kept one), or `None` when this is not
    /// the first paint.
    fn on_painted(&self, now: Instant) -> Option<String> {
        let mut inner = self.inner.lock().unwrap();
        inner.launch.painted(now).then(|| inner.status.clone())
    }
}

/// A debug-only environment knob.
fn knob(name: &str) -> Option<String> {
    if cfg!(debug_assertions) {
        std::env::var(name).ok()
    } else {
        None
    }
}

fn knob_ms(name: &str) -> Option<Duration> {
    knob(name)?.parse().ok().map(Duration::from_millis)
}

/// A seed from the launch time: different on every launch, recorded in the log.
fn launch_seed() -> u32 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.subsec_nanos() ^ d.as_secs() as u32)
        .unwrap_or(0)
}

/// Query-string encoding for the name and version; only what a product name can hold.
fn encode(s: &str) -> String {
    s.bytes()
        .map(|b| match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'.' | b'_' | b'~' => {
                (b as char).to_string()
            }
            _ => format!("%{b:02X}"),
        })
        .collect()
}

/// Turn the splash on: manage its state and create the window, hidden. The page calls only
/// app-listed commands, which Tauri checks only in an app with an app manifest (none of ours),
/// so the splash needs no capability. Call from `setup`, with [`crate::window_state`] on the
/// builder: this restores the main window's place, which that plugin leaves to the splash. The
/// clock starts here.
pub fn open<R: Runtime>(app: &AppHandle<R>) -> tauri::Result<()> {
    let start = Instant::now();
    let min_shown = knob_ms("PRESET_SPLASH_MIN_MS").unwrap_or(MIN_SHOWN);
    let hold = knob_ms("PRESET_SPLASH_SLOW_MS");
    let full_screen = crate::restore::restore_main_window(app);
    app.manage(Splash {
        full_screen,
        ..Splash::new(start, min_shown, hold)
    });
    let splash = app.state::<Splash>();
    splash.note("setup reached");
    if full_screen {
        splash.note("main window was in full screen: back there at the hand-over");
    }

    let info = app.package_info();
    // The page draws its misprint from this seed, so every launch can look different and any
    // one look can be brought back from the log.
    let seed = knob("PRESET_SPLASH_SEED")
        .and_then(|s| s.parse::<u32>().ok())
        .unwrap_or_else(launch_seed);
    splash.note(&format!("seed {seed}"));
    let url = format!(
        "splash.html?name={}&version={}&seed={seed}",
        encode(&info.name),
        encode(&info.version.to_string())
    );
    let window = WebviewWindowBuilder::new(app, LABEL, WebviewUrl::App(url.into()))
        .title(&info.name)
        .inner_size(SIZE.0, SIZE.1)
        .resizable(false)
        .minimizable(false)
        .maximizable(false)
        .decorations(false)
        .shadow(true)
        .skip_taskbar(true)
        .visible(false)
        .build()?;
    centre_on_main(app, &window);
    // Not in unit tests: the mock runtime's `ns_window` is not a real NSWindow.
    #[cfg(all(target_os = "macos", not(test)))]
    round_corners(&window);
    splash.note("splash window created (hidden)");

    // Slow-start check: say what is being waited for; ready is held back in `ready`.
    if hold.is_some() {
        status(app, "Starting…");
    }

    let app = app.clone();
    thread::spawn(move || {
        thread::sleep(GIVE_UP);
        let splash = app.state::<Splash>();
        if splash
            .inner
            .lock()
            .unwrap()
            .launch
            .due(Instant::now())
            .is_some()
        {
            splash.note("gave up waiting: showing the main window anyway");
            hand_over(&app);
        }
    });
    Ok(())
}

/// On the display the main window will appear on, so the splash and the window it gives way
/// to are in the same place. Falls back to the splash's own display.
fn centre_on_main<R: Runtime>(app: &AppHandle<R>, splash: &tauri::WebviewWindow<R>) {
    let monitor = app
        .get_webview_window(crate::restore::MAIN)
        .and_then(|m| m.current_monitor().ok().flatten())
        .or_else(|| splash.current_monitor().ok().flatten());
    let Some(monitor) = monitor else {
        let _ = splash.center();
        return;
    };
    let scale = monitor.scale_factor();
    let (w, h) = ((SIZE.0 * scale) as i32, (SIZE.1 * scale) as i32);
    let pos = monitor.position();
    let size = monitor.size();
    let _ = splash.set_position(PhysicalPosition::new(
        pos.x + (size.width as i32 - w) / 2,
        pos.y + (size.height as i32 - h) / 2,
    ));
}

/// Rounded corners without Tauri's `macos-private-api`: the window stays an ordinary (opaque
/// to the webview) borderless window, but its content view's layer is rounded and masked and
/// the window itself is told it is not opaque, with a clear background, so the corners show
/// the desktop. The shadow is recomputed from the new shape. Public AppKit only.
#[cfg(all(target_os = "macos", not(test)))]
fn round_corners<R: Runtime>(window: &tauri::WebviewWindow<R>) {
    use objc2::runtime::AnyObject;
    use objc2::{msg_send, MainThreadMarker};
    use objc2_app_kit::{NSColor, NSWindow};

    let Ok(ptr) = window.ns_window() else {
        return;
    };
    let ptr = ptr as usize;
    // AppKit is main-thread only; `setup` is already there, but don't rely on it.
    let _ = window.run_on_main_thread(move || {
        if ptr == 0 || MainThreadMarker::new().is_none() {
            return;
        }
        // SAFETY: `ns_window` is the live NSWindow of this webview window, and we are on the
        // main thread, inside the window's lifetime (the window holds this closure's caller).
        let ns_window: &NSWindow = unsafe { &*(ptr as *const NSWindow) };
        ns_window.setOpaque(false);
        ns_window.setBackgroundColor(Some(&NSColor::clearColor()));
        if let Some(view) = ns_window.contentView() {
            view.setWantsLayer(true);
            // SAFETY: `layer` returns the view's CALayer (or nil); both calls are plain
            // CALayer setters taking a CGFloat and a BOOL.
            unsafe {
                let layer: *mut AnyObject = msg_send![&*view, layer];
                if !layer.is_null() {
                    let _: () = msg_send![layer, setCornerRadius: CORNER_RADIUS];
                    let _: () = msg_send![layer, setMasksToBounds: true];
                }
            }
        }
        ns_window.invalidateShadow();
    });
}

/// What the app is waiting for, in words, on the splash. Empty clears it. Safe to call before
/// the page has painted: the latest text is kept and sent on paint.
pub fn status<R: Runtime>(app: &AppHandle<R>, text: &str) {
    let Some(splash) = app.try_state::<Splash>() else {
        return;
    };
    splash.inner.lock().unwrap().status = text.to_string();
    send_status(app, text);
}

fn send_status<R: Runtime>(app: &AppHandle<R>, text: &str) {
    if let Some(w) = app.get_webview_window(LABEL) {
        let text = serde_json::to_string(text).unwrap_or_default();
        let _ = w.eval(format!(
            "window.__appKitSplashStatus && window.__appKitSplashStatus({text})"
        ));
    }
}

/// The splash page has laid out with its fonts: show its window. Called by the page
/// (`@preset.nz/app-kit`'s `splashPage`).
#[tauri::command]
pub fn app_kit_splash_painted<R: Runtime>(app: AppHandle<R>, via: String) {
    let splash = app.state::<Splash>();
    let Some(status) = splash.on_painted(Instant::now()) else {
        return;
    };
    send_status(&app, &status);
    if let Some(w) = app.get_webview_window(LABEL) {
        let _ = w.show();
    }
    splash.note(&format!("splash laid out and shown (via {via})"));
    schedule(&app);
}

/// The app is ready: its main window has drawn what it needs (`splashReady()` in
/// `@preset.nz/app-kit`). `via` says what fired it, for the log; a hidden webview may not run
/// animation frames.
#[tauri::command]
pub fn app_kit_splash_ready<R: Runtime>(app: AppHandle<R>, via: String) {
    let splash = app.state::<Splash>();
    let wait = splash
        .hold_ready_until
        .map(|t| t.saturating_duration_since(Instant::now()))
        .unwrap_or_default();
    if wait.is_zero() {
        mark_ready(&app, &via);
    } else {
        // The slow-start knob: pretend the app took this long.
        thread::spawn(move || {
            thread::sleep(wait);
            status(&app, "");
            mark_ready(&app, &via);
        });
    }
}

fn mark_ready<R: Runtime>(app: &AppHandle<R>, via: &str) {
    let splash = app.state::<Splash>();
    if !splash.inner.lock().unwrap().launch.ready(Instant::now()) {
        return;
    }
    splash.note(&format!("app ready (via {via})"));
    schedule(app);
}

/// If the launch can end, end it at its due time.
fn schedule<R: Runtime>(app: &AppHandle<R>) {
    let splash = app.state::<Splash>();
    let due = {
        let inner = splash.inner.lock().unwrap();
        // Not ready, or not on screen yet: the other call comes back here, and the give-up
        // timer covers a splash that never paints or an app that never says ready.
        if !(inner.launch.ready_and_painted()) {
            return;
        }
        inner.launch.due(Instant::now())
    };
    let Some(due) = due else {
        return;
    };
    let app = app.clone();
    thread::spawn(move || {
        thread::sleep(due.saturating_duration_since(Instant::now()));
        hand_over(&app);
    });
}

/// Show the main window, then fade the splash and close it. The main window goes first so
/// there is never a moment with neither on screen.
fn hand_over<R: Runtime>(app: &AppHandle<R>) {
    let splash = app.state::<Splash>();
    if !splash.inner.lock().unwrap().launch.hand_over() {
        return;
    }
    if let Some(main) = app.get_webview_window(crate::restore::MAIN) {
        let _ = main.show();
        let _ = main.set_focus();
        if splash.full_screen {
            let _ = main.set_fullscreen(true);
        }
    }
    splash.note("main window shown");
    if let Some(w) = app.get_webview_window(LABEL) {
        let _ = w.eval(format!(
            "document.body.style.transition='opacity {}ms';document.body.style.opacity='0'",
            FADE.as_millis()
        ));
        thread::sleep(FADE);
        let _ = w.close();
    }
    splash.note("splash closed");
    write_log(app);
}

fn write_log<R: Runtime>(app: &AppHandle<R>) {
    let Ok(dir) = app.path().app_log_dir() else {
        return;
    };
    let _ = std::fs::create_dir_all(&dir);
    let path = dir.join("splash.log");
    let lines = app.state::<Splash>().inner.lock().unwrap().lines.join("\n");
    let build = if cfg!(debug_assertions) {
        "dev"
    } else {
        "release"
    };
    if let Ok(mut f) = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(&path)
    {
        let _ = writeln!(f, "--- launch ({build} build)\n{lines}");
    }
    eprintln!("[splash] log: {}", path.display());
}

#[cfg(test)]
mod tests {
    use super::*;

    const MIN: Duration = Duration::from_millis(2000);
    const GIVE: Duration = Duration::from_secs(10);

    fn ms(n: u64) -> Duration {
        Duration::from_millis(n)
    }

    fn launch(start: Instant) -> Launch {
        Launch::new(start, MIN, GIVE)
    }

    #[test]
    fn ready_before_the_minimum_waits_for_it() {
        let t0 = Instant::now();
        let mut l = launch(t0);
        assert!(l.painted(t0 + ms(700)));
        assert!(l.ready(t0 + ms(900)));
        // Shown at 700 ms: due at 2700 ms, not at 900 ms.
        assert_eq!(l.due(t0 + ms(900)), Some(t0 + ms(2700)));
    }

    #[test]
    fn ready_after_the_minimum_hands_over_at_once() {
        let t0 = Instant::now();
        let mut l = launch(t0);
        l.painted(t0 + ms(700));
        let now = t0 + ms(4000);
        assert!(l.ready(now));
        assert_eq!(l.due(now), Some(now));
    }

    #[test]
    fn the_minimum_counts_from_painted_not_from_open() {
        let t0 = Instant::now();
        let mut l = launch(t0);
        l.ready(t0 + ms(100));
        // Not on screen yet: nothing is due before the give-up.
        assert_eq!(l.due(t0 + ms(100)), Some(t0 + GIVE));
        // A slow paint at 3 s: 2 s from then, though 2 s from open has long passed.
        l.painted(t0 + ms(3000));
        assert_eq!(l.due(t0 + ms(3100)), Some(t0 + ms(5000)));
    }

    #[test]
    fn no_ready_hands_over_at_the_give_up() {
        let t0 = Instant::now();
        let mut l = launch(t0);
        l.painted(t0 + ms(700));
        assert_eq!(l.due(t0 + ms(5000)), Some(t0 + GIVE));
        // And a launch that never paints either.
        let l = launch(t0);
        assert_eq!(l.due(t0 + ms(5000)), Some(t0 + GIVE));
    }

    #[test]
    fn the_give_up_caps_a_late_paint() {
        let t0 = Instant::now();
        let mut l = launch(t0);
        l.ready(t0);
        l.painted(t0 + ms(9500));
        assert_eq!(l.due(t0 + ms(9500)), Some(t0 + GIVE));
    }

    #[test]
    fn a_second_ready_or_paint_is_ignored() {
        let t0 = Instant::now();
        let mut l = launch(t0);
        assert!(l.painted(t0 + ms(700)));
        assert!(!l.painted(t0 + ms(1500)));
        assert!(l.ready(t0 + ms(800)));
        assert!(!l.ready(t0 + ms(900)));
        // The first paint still sets the time.
        assert_eq!(l.due(t0 + ms(900)), Some(t0 + ms(2700)));
    }

    #[test]
    fn it_hands_over_once() {
        let t0 = Instant::now();
        let mut l = launch(t0);
        assert!(l.hand_over());
        assert!(!l.hand_over());
        assert_eq!(l.due(t0), None);
        assert!(!l.painted(t0));
        assert!(!l.ready(t0));
    }

    #[test]
    fn a_status_set_before_the_page_paints_is_sent_on_paint() {
        let t0 = Instant::now();
        let splash = Splash::new(t0, MIN, None);
        splash.inner.lock().unwrap().status = "Starting the image engine…".into();
        assert_eq!(
            splash.on_painted(t0).as_deref(),
            Some("Starting the image engine…")
        );
        // Only the first paint sends.
        assert_eq!(splash.on_painted(t0), None);
    }

    #[test]
    fn status_through_the_app_is_kept_until_the_paint_command() {
        let app = tauri::test::mock_app();
        let handle = app.handle();
        open(handle).unwrap();
        status(handle, "Reading the catalogue…");
        let splash = handle.state::<Splash>();
        assert_eq!(
            splash.inner.lock().unwrap().status,
            "Reading the catalogue…"
        );
        // The mock window can't say whether it is shown, so check the state the command sets.
        assert!(handle.get_webview_window(LABEL).is_some());
        assert!(splash
            .inner
            .lock()
            .unwrap()
            .launch
            .due(Instant::now())
            .is_some());
        app_kit_splash_painted(handle.clone(), "test".into());
        assert!(splash.inner.lock().unwrap().launch.painted_at.is_some());
        // Not ready yet, so the launch is not scheduled to end before the give-up.
        assert!(!splash.inner.lock().unwrap().launch.ready_and_painted());
    }

    #[test]
    fn encodes_spaces_and_keeps_versions() {
        assert_eq!(encode("ux-kit playground"), "ux-kit%20playground");
        assert_eq!(encode("0.0.1"), "0.0.1");
    }
}
