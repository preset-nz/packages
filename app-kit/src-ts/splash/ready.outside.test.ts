import { describe, expect, it, vi } from "vitest"
import { splashReady } from "./ready"

// No mock: the real `invoke` outside a Tauri window, as in a unit test or a plain page.
describe("splashReady outside Tauri", () => {
  it("does nothing and throws nothing", async () => {
    vi.useFakeTimers()
    expect(() => splashReady()).not.toThrow()
    await vi.advanceTimersByTimeAsync(100)
    vi.useRealTimers()
  })
})
