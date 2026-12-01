import { afterEach, beforeEach, describe, expect, it, vi } from "vitest"

const invoke = vi.fn()
vi.mock("@tauri-apps/api/core", () => ({ invoke: (...args: unknown[]) => invoke(...args) }))

import { resetSplashReady, splashReady } from "./ready"

describe("splashReady", () => {
  beforeEach(() => {
    vi.useFakeTimers()
    invoke.mockReset()
    resetSplashReady()
  })
  afterEach(() => vi.useRealTimers())

  it("sends once, however often it is called", () => {
    invoke.mockResolvedValue(undefined)
    splashReady()
    splashReady()
    vi.advanceTimersByTime(100)
    expect(invoke).toHaveBeenCalledTimes(1)
    expect(invoke).toHaveBeenCalledWith("app_kit_splash_ready", { via: "timer" })
  })

  it("swallows a rejected invoke", async () => {
    invoke.mockRejectedValue(new Error("not in Tauri"))
    expect(() => splashReady()).not.toThrow()
    vi.advanceTimersByTime(100)
    await vi.runAllTimersAsync()
  })

  it("swallows a synchronous throw", () => {
    invoke.mockImplementation(() => {
      throw new TypeError("no __TAURI_INTERNALS__")
    })
    splashReady()
    expect(() => vi.advanceTimersByTime(100)).not.toThrow()
  })
})
