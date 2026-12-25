// @vitest-environment node
import { fileURLToPath } from "node:url"
import tailwindcss from "@tailwindcss/vite"
import { build } from "vite"
import { describe, expect, it } from "vitest"
import { COLUMN_ROW, HELP_ROW, labelColumnWidth } from "../../src/layout"

// jsdom lays nothing out, so the other tests can't see a class that no rule was
// made for. Tailwind reads the source as text: a class put together in code is
// in the DOM and missing from the host's CSS. This builds that CSS as a host does.
const ENTRY = fileURLToPath(new URL("./host.css", import.meta.url))
// What a host asks of Tailwind for this package (README, "You supply the
// primitives") and nothing else. Served from here: no such file is on disk.
const HOST_CSS = `@import "tailwindcss" source(none); @source "../../src";`

async function hostCss(): Promise<string> {
  const out = await build({
    configFile: false,
    logLevel: "silent",
    plugins: [
      {
        name: "host-css",
        enforce: "pre",
        resolveId: (id) => (id === ENTRY ? ENTRY : null),
        load: (id) => (id === ENTRY ? HOST_CSS : null),
      },
      tailwindcss(),
    ],
    build: { write: false, minify: false, rollupOptions: { input: ENTRY } },
  })
  const { output } = (Array.isArray(out) ? out[0] : out) as { output: { source?: unknown }[] }
  return output.map((file) => String(file.source ?? "")).join("")
}

describe("the classes a host's Tailwind makes from the package", () => {
  it("includes the label column of rows and of help", async () => {
    const css = await hostCss()
    // COLUMN_ROW and HELP_ROW: the label's width, then the control.
    expect(css).toMatch(/grid-template-columns:\s*var\(--facets-label-w\)\s+minmax\(0,\s*1fr\)/)
    // ReadOnlyText: breaks between words, not at any letter.
    expect(css).toMatch(/overflow-wrap:\s*anywhere/)
  }, 30_000)

  // The width is in `ch`, measured in the row's font: at the host's 16px, 16ch
  // of 11px labels took most of a narrow panel.
  it("measures the label column in the labels' font size", () => {
    for (const row of [COLUMN_ROW, HELP_ROW]) expect(row.split(" ")).toContain("text-[11px]")
  })

  const named = (label: string) => [{ kind: "text" as const, id: "a", label, path: "a" }]
  it("fits the longest label, and lets one past 16 letters have a third of a wide panel", () => {
    expect(labelColumnWidth(named("Size"))).toBe("8ch")
    expect(labelColumnWidth(named("Source filename"))).toBe("15ch")
    expect(labelColumnWidth(named("Describe new images automatically"))).toBe(
      "clamp(16ch, 35%, 33ch)",
    )
  })
})
