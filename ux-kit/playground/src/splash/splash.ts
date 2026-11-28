// The launch splash's page (spike, app-kit design/splash.md). Rust opens it hidden with the
// app's name and version in the query, and shows the window once this page has painted with
// its fonts, so the splash never appears blank or in a fallback face.
import "./splash.css"
import { invoke } from "@tauri-apps/api/core"

const params = new URLSearchParams(window.location.search)
const name = params.get("name") ?? ""
const version = params.get("version") ?? ""

const title = document.querySelector<HTMLElement>(".name")
const status = document.querySelector<HTMLElement>(".status")
const versionEl = document.querySelector<HTMLElement>(".version")
const seed = Number(params.get("seed") ?? 0) >>> 0
if (title) {
  title.textContent = name
  title.dataset.text = name
}
if (versionEl) versionEl.textContent = version ? `Version ${version}` : ""
misprint(seed)

// mulberry32: a small seeded generator, so a launch's look can be replayed from its seed.
function generator(start: number) {
  let a = start >>> 0
  return () => {
    a = (a + 0x6d2b79f5) >>> 0
    let t = a
    t = Math.imul(t ^ (t >>> 15), t | 1)
    t ^= t + Math.imul(t ^ (t >>> 7), t | 61)
    return ((t ^ (t >>> 14)) >>> 0) / 4294967296
  }
}

// About one launch in three prints the name out of register (Georg, 2026-11-28): each ink
// its own direction, 1 to 3 px off.
function misprint(start: number) {
  const random = generator(start)
  const name = document.querySelector<HTMLElement>(".name")
  if (!name || random() >= 1 / 3) return
  for (const ink of ["cyan", "magenta"]) {
    const angle = random() * Math.PI * 2
    const distance = 1 + random() * 2
    name.style.setProperty(`--${ink}-x`, `${(Math.cos(angle) * distance).toFixed(2)}px`)
    name.style.setProperty(`--${ink}-y`, `${(Math.sin(angle) * distance).toFixed(2)}px`)
  }
  name.classList.add("misprint")
}

// Rust calls this through `eval` while the app starts: what it is waiting for, in words.
Object.assign(window, {
  setStatus: (text: string) => {
    if (status) status.textContent = text
  },
})

async function painted() {
  await document.fonts.ready
  const icon = document.querySelector<HTMLImageElement>(".icon")
  if (icon && !icon.complete)
    await new Promise((r) => icon.addEventListener("load", r, { once: true }))
  // A hidden WKWebView runs no animation frames (the spike's first finding), so a timer
  // races one; `via` records which fired.
  const via = await new Promise<string>((r) => {
    requestAnimationFrame(() => r("animation-frame"))
    setTimeout(() => r("timer"), 30)
  })
  await invoke("splash_painted", { via })
}

void painted()
