import { invoke } from "@tauri-apps/api/core"

let sent = false

/**
 * Tells Rust the main window has drawn what it needs, so the splash can hand over. Call it once
 * the first real frame is up (Oblique: once its sidecar has answered). Sends once; later calls do
 * nothing. A failed invoke (outside Tauri, in the Settings window, in a test) is swallowed.
 *
 * A hidden WKWebView runs no animation frames, so a timer races the frame; `via` records which
 * one fired.
 */
export function splashReady(): void {
  if (sent) return
  sent = true
  let done = false
  const send = (via: string) => {
    if (done) return
    done = true
    try {
      invoke("app_kit_splash_ready", { via }).catch(() => {})
    } catch {
      // Not in a Tauri window: nothing to tell.
    }
  }
  if (typeof requestAnimationFrame === "function")
    requestAnimationFrame(() => requestAnimationFrame(() => send("animation-frame")))
  setTimeout(() => send("timer"), 50)
}

/** Lets a test call `splashReady` again. */
export function resetSplashReady(): void {
  sent = false
}
