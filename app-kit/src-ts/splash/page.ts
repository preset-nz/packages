// The launch splash's page. Rust opens `splash.html?name=…&version=…&seed=…` hidden and shows it
// once this page has told it, through `app_kit_splash_painted`, that it has painted with its
// fonts, so the splash is never blank or in a fallback face. The app's `splash.html` has an
// empty body and one script that calls `splashPage`.
import "./splash.css"
import { invoke } from "@tauri-apps/api/core"

/** The register background: crop marks, colour bars and a strip of the app's own ink. */
export type RegisterBackground = {
  /** The app's icon URL, imported as a Vite asset. */
  icon: string
  /** The app's ink, as a hex colour: the strip's swatch and its steps. */
  ink: string
  /** A lighter step of the ink: the halftone dots in the swatch. */
  tint: string
}

/** The picture background: the app's image multiplied onto the paper, fading towards the name. */
export type PictureBackground = {
  icon: string
  /** The picture's URL, imported as a Vite asset. */
  picture: string
}

export type SplashOptions = RegisterBackground | PictureBackground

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

// About one launch in three prints the name out of register (Georg, 2026-11-28): each ink its
// own direction, 1 to 3 px off.
function misprint(name: HTMLElement, seed: number) {
  const random = generator(seed)
  if (random() >= 1 / 3) return
  for (const ink of ["cyan", "magenta"]) {
    const angle = random() * Math.PI * 2
    const distance = 1 + random() * 2
    name.style.setProperty(`--${ink}-x`, `${(Math.cos(angle) * distance).toFixed(2)}px`)
    name.style.setProperty(`--${ink}-y`, `${(Math.sin(angle) * distance).toFixed(2)}px`)
  }
  name.classList.add("misprint")
}

function element<K extends keyof HTMLElementTagNameMap>(
  tag: K,
  className?: string,
  style?: Record<string, string>,
): HTMLElementTagNameMap[K] {
  const el = document.createElement(tag)
  if (className) el.className = className
  for (const [key, value] of Object.entries(style ?? {})) el.style.setProperty(key, value)
  return el
}

// Crop marks in each corner, the registration target on the right edge, then the swatches of
// the four process inks and the app's ink, with a strip of its steps beneath.
function register(options: RegisterBackground, name: string): HTMLElement {
  const bg = element("div", "bg")
  for (const v of ["top", "bottom"])
    for (const h of ["left", "right"]) {
      bg.append(
        element("i", "cm", { [h]: "6px", [v]: "13px", width: "10px", height: "1px" }),
        element("i", "cm", { [h]: "13px", [v]: "6px", width: "1px", height: "10px" }),
      )
    }
  bg.append(element("i", "target"))
  const swatches: [string, string][] = [
    ["var(--brand-ink)", "var(--brand-paper)"],
    ["var(--brand-yellow)", "#111"],
    ["var(--brand-magenta)", "var(--brand-paper)"],
    ["var(--brand-cyan)", "var(--brand-paper)"],
    [options.ink, options.tint],
  ]
  swatches.forEach(([fill, dots], i) => {
    bg.append(element("i", "swatch", { right: `${26 + i * 22}px`, background: fill, color: dots }))
  })
  ;[1, 0.75, 0.5, 0.25].forEach((opacity, i) => {
    bg.append(
      element("i", "step", {
        right: `${26 + i * 18}px`,
        background: options.ink,
        opacity: String(opacity),
      }),
    )
  })
  const label = element("span", "label")
  label.textContent = `${name} ink`
  bg.append(label)
  return bg
}

function picture(url: string): HTMLElement {
  const bg = element("div", "bg")
  bg.append(element("div", "picture", { "background-image": `url("${url}")` }))
  return bg
}

function loaded(img: HTMLImageElement): Promise<void> {
  return img.complete
    ? Promise.resolve()
    : new Promise((resolve) => {
        img.addEventListener("load", () => resolve(), { once: true })
        img.addEventListener("error", () => resolve(), { once: true })
      })
}

/**
 * Builds the splash into the empty body of the app's `splash.html`, reads `name`, `version` and
 * `seed` from the query, defines `window.__appKitSplashStatus` for Rust, and tells Rust when it
 * has painted.
 */
export function splashPage(options: SplashOptions): void {
  const params = new URLSearchParams(window.location.search)
  const name = params.get("name") ?? ""
  const version = params.get("version") ?? ""
  const seed = Number(params.get("seed") ?? 0) >>> 0

  const main = element("main", "splash")
  main.setAttribute("aria-live", "polite")
  const bg = "picture" in options ? picture(options.picture) : register(options, name)

  const icon = element("img", "icon")
  icon.src = options.icon
  icon.alt = ""
  icon.width = 72
  icon.height = 72

  const title = element("h1", "name")
  title.textContent = name
  title.dataset.text = name

  const status = element("p", "status")

  const footer = element("footer")
  const versionEl = element("span", "version")
  versionEl.textContent = version ? `Version ${version}` : ""
  const studio = element("span", "studio")
  studio.textContent = "preset.nz"
  footer.append(versionEl, studio)

  main.append(bg, icon, title, status, footer)
  document.body.replaceChildren(main)
  misprint(title, seed)

  // Rust calls this through `eval` while the app starts: what it is waiting for, in words.
  Object.assign(window, {
    __appKitSplashStatus: (text: string) => {
      status.textContent = text
    },
  })

  void painted(icon, "picture" in options ? options.picture : undefined)
}

async function painted(icon: HTMLImageElement, pictureUrl: string | undefined) {
  const waits: Promise<unknown>[] = [document.fonts.ready, loaded(icon)]
  if (pictureUrl) {
    const img = new Image()
    img.src = pictureUrl
    waits.push(loaded(img))
  }
  await Promise.all(waits)
  // A hidden WKWebView runs no animation frames, so a timer races one; `via` records which fired.
  const via = await new Promise<string>((resolve) => {
    requestAnimationFrame(() => resolve("animation-frame"))
    setTimeout(() => resolve("timer"), 30)
  })
  try {
    await invoke("app_kit_splash_painted", { via })
  } catch {
    // Outside a Tauri window there is nobody to tell.
  }
}
