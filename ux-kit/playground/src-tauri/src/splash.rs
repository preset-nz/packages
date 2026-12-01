//! The launch splash, as a spike for app-kit (`guidance/projects/app-kit/design/splash.md`).
//! It lives in the playground until the spike's answers are in, then moves to app-kit.
//!
//! The order of a launch:
//! 1. The main window is created hidden (`"visible": false` in `tauri.conf.json`), and the
//!    window-state plugin puts it back where it was.
//! 2. [`open`] creates the splash, hidden, centred on the display the main window is on.
//! 3. The splash page shows its window once it has painted with its fonts ([`splash_painted`]).
//! 4. The main window's first frame calls [`app_ready`]. Once the app is ready and the splash
//!    has been on screen for at least [`MIN_SHOWN`], the main window shows and the splash
//!    fades and closes.
//!
//! Every step's time since launch goes to stderr and to `splash.log` in the app's log folder.
//!
//! Spike-only knobs, read from the environment:
//! - `PLAYGROUND_SLOW_START_MS`: pretend an engine (Oblique's sidecar) takes this long, with
//!   its name on the splash meanwhile.
//! - `PLAYGROUND_SPLASH_MIN_MS`: change the minimum time on screen.
//! - `PLAYGROUND_SPLASH_SEED`: replay a launch's look (the seed is in `splash.log`).

use std::io::Write as _;
use std::sync::Mutex;
use std::thread;
use std::time::{Duration, Instant};

use tauri::{AppHandle, Manager, PhysicalPosition, WebviewUrl, WebviewWindowBuilder};

/// The splash stays on screen at least this long, counted from when it is shown, not from
/// launch: a dev build takes ~750 ms to paint it, so counting from launch left it up for a
/// quarter of a second (Georg, 2026-11-30; splash.md, open question 1).
const MIN_SHOWN: Duration = Duration::from_millis(2000);
/// If the main window never says it is ready (a crash in the webview), show it anyway: an app
/// must never be stuck behind its splash.
const GIVE_UP: Duration = Duration::from_secs(10);
/// How long the splash takes to fade once the main window is up.
const FADE: Duration = Duration::from_millis(160);
const SIZE: (f64, f64) = (480.0, 300.0);

pub struct Splash {
    start: Instant,
    min_shown: Duration,
    state: Mutex<State>,
}

#[derive(Default)]
struct State {
    webview_ready: bool,
    engine_ready: bool,
    handed_over: bool,
    /// When the splash window was shown; the minimum counts from here.
    shown_at: Option<Instant>,
    /// The latest status, kept so the page gets it once it has loaded (an `eval` before then
    /// is lost: the spike's second finding).
    status: String,
    lines: Vec<String>,
}

impl Splash {
    pub fn new(start: Instant) -> Self {
        let min_shown = env_ms("PLAYGROUND_SPLASH_MIN_MS").unwrap_or(MIN_SHOWN);
        Self {
            start,
            min_shown,
            state: Mutex::new(State::default()),
        }
    }

    fn note(&self, what: &str) {
        let line = format!("{:>6} ms  {what}", self.start.elapsed().as_millis());
        eprintln!("[splash] {line}");
        self.state.lock().unwrap().lines.push(line);
    }
}

fn env_ms(name: &str) -> Option<Duration> {
    std::env::var(name).ok()?.parse().ok().map(Duration::from_millis)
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

/// Create the splash, hidden, and start the engine stand-in and the give-up timer. Call from
/// `setup`, after the window-state plugin has placed the main window.
pub fn open(app: &AppHandle) -> tauri::Result<()> {
    let splash = app.state::<Splash>();
    splash.note("setup reached");

    let info = app.package_info();
    // The page draws its misprint from this seed, so every launch can look different and any
    // one look can be brought back from the log.
    let seed = std::env::var("PLAYGROUND_SPLASH_SEED")
        .ok()
        .and_then(|s| s.parse::<u32>().ok())
        .unwrap_or_else(launch_seed);
    splash.note(&format!("seed {seed}"));
    let url = format!(
        "splash.html?name={}&version={}&seed={seed}",
        encode(&info.name),
        encode(&info.version.to_string())
    );
    let window = WebviewWindowBuilder::new(app, "splash", WebviewUrl::App(url.into()))
        .title(&info.name)
        .inner_size(SIZE.0, SIZE.1)
        .resizable(false)
        .minimizable(false)
        .maximizable(false)
        .decorations(false)
        .transparent(true)
        .shadow(true)
        .skip_taskbar(true)
        .visible(false)
        .build()?;
    centre_on_main(app, &window);
    splash.note("splash window created (hidden)");

    match env_ms("PLAYGROUND_SLOW_START_MS") {
        Some(wait) => {
            let app = app.clone();
            thread::spawn(move || {
                set_status(&app, "Starting the engine…");
                thread::sleep(wait);
                let splash = app.state::<Splash>();
                splash.note("engine ready");
                splash.state.lock().unwrap().engine_ready = true;
                set_status(&app, "");
                try_hand_over(&app);
            });
        }
        None => splash.state.lock().unwrap().engine_ready = true,
    }

    let app = app.clone();
    thread::spawn(move || {
        thread::sleep(GIVE_UP);
        let splash = app.state::<Splash>();
        if !splash.state.lock().unwrap().handed_over {
            splash.note("gave up waiting: showing the main window anyway");
            hand_over(&app);
        }
    });
    Ok(())
}

/// On the display the main window will appear on, so the splash and the window it gives way
/// to are in the same place. Falls back to the splash's own display.
fn centre_on_main(app: &AppHandle, splash: &tauri::WebviewWindow) {
    let monitor = app
        .get_webview_window("main")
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

/// What the app is waiting for, in words, on the splash. Empty clears it.
pub fn set_status(app: &AppHandle, text: &str) {
    app.state::<Splash>().state.lock().unwrap().status = text.to_string();
    send_status(app, text);
}

fn send_status(app: &AppHandle, text: &str) {
    if let Some(w) = app.get_webview_window("splash") {
        let text = serde_json::to_string(text).unwrap_or_default();
        let _ = w.eval(format!("window.setStatus && window.setStatus({text})"));
    }
}

/// The splash page has laid out with its fonts: show its window.
#[tauri::command]
pub fn splash_painted(app: AppHandle, via: String) {
    let splash = app.state::<Splash>();
    let status = {
        let mut state = splash.state.lock().unwrap();
        if state.handed_over || state.shown_at.is_some() {
            return;
        }
        state.shown_at = Some(Instant::now());
        state.status.clone()
    };
    send_status(&app, &status);
    if let Some(w) = app.get_webview_window("splash") {
        let _ = w.show();
    }
    splash.note(&format!("splash laid out and shown (via {via})"));
    try_hand_over(&app);
}

/// The main window has drawn its first frame (`via` says whether an animation frame or the
/// timer fired first, since a hidden webview may not run animation frames).
#[tauri::command]
pub fn app_ready(app: AppHandle, via: String) {
    let splash = app.state::<Splash>();
    {
        let mut state = splash.state.lock().unwrap();
        if state.webview_ready {
            return;
        }
        state.webview_ready = true;
    }
    splash.note(&format!("main window drew its first frame (via {via})"));
    try_hand_over(&app);
}

fn try_hand_over(app: &AppHandle) {
    let splash = app.state::<Splash>();
    let shown_at = {
        let state = splash.state.lock().unwrap();
        if !(state.webview_ready && state.engine_ready) || state.handed_over {
            return;
        }
        // Not on screen yet: `splash_painted` calls back here once it is (the give-up still
        // covers a splash that never paints).
        let Some(shown_at) = state.shown_at else {
            return;
        };
        shown_at
    };
    let wait = splash.min_shown.saturating_sub(shown_at.elapsed());
    let app = app.clone();
    thread::spawn(move || {
        thread::sleep(wait);
        hand_over(&app);
    });
}

/// Show the main window, then fade the splash and close it. The main window goes first so
/// there is never a moment with neither on screen.
fn hand_over(app: &AppHandle) {
    let splash = app.state::<Splash>();
    {
        let mut state = splash.state.lock().unwrap();
        if state.handed_over {
            return;
        }
        state.handed_over = true;
    }
    if let Some(main) = app.get_webview_window("main") {
        let _ = main.show();
        let _ = main.set_focus();
    }
    splash.note("main window shown");
    if let Some(w) = app.get_webview_window("splash") {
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

fn write_log(app: &AppHandle) {
    let Ok(dir) = app.path().app_log_dir() else {
        return;
    };
    let _ = std::fs::create_dir_all(&dir);
    let path = dir.join("splash.log");
    let lines = app.state::<Splash>().state.lock().unwrap().lines.join("\n");
    let build = if cfg!(debug_assertions) { "dev" } else { "release" };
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
    use super::encode;

    #[test]
    fn encodes_spaces_and_keeps_versions() {
        assert_eq!(encode("ux-kit playground"), "ux-kit%20playground");
        assert_eq!(encode("0.0.1"), "0.0.1");
    }
}
