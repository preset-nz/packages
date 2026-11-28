// Tells Rust the main window has drawn its first frame, so it can be shown and the splash
// closed (spike, app-kit design/splash.md). The main window is hidden while this runs, and a
// hidden WKWebView may not fire requestAnimationFrame, so a timer races it; `via` records which
// one won, for the spike's notes.
import { invoke } from "@tauri-apps/api/core"

export function signalReady() {
  let sent = false
  const send = (via: string) => {
    if (sent) return
    sent = true
    void invoke("app_ready", { via })
  }
  requestAnimationFrame(() => requestAnimationFrame(() => send("animation-frame")))
  setTimeout(() => send("timer"), 50)
}
