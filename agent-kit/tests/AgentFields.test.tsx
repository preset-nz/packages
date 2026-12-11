// @vitest-environment jsdom
import { cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react"
import { afterEach, describe, expect, it, vi } from "vitest"
import { AgentFields } from "../src-ts/AgentFields.tsx"
import type { AgentApi, AgentSettings, KnownServer, ModelEntry } from "../src-ts/types.ts"

const OMLX = "http://localhost:8000/v1"
const LM = "http://localhost:1234/v1"
const servers: KnownServer[] = [
  { name: "oMLX", baseUrl: OMLX, address: "localhost:8000" },
  { name: "LM Studio", baseUrl: LM, address: "localhost:1234" },
]

function fakeApi(initial: AgentSettings, models: ModelEntry[] | Error = []) {
  const setSettings = vi.fn(async (next: AgentSettings) => next)
  const api: AgentApi = {
    servers: async () => servers,
    models: async () => {
      if (models instanceof Error) throw models
      return models
    },
    settings: async () => initial,
    setSettings,
  }
  return { api, setSettings }
}

const base: AgentSettings = { baseUrl: OMLX, model: "", apiKey: "" }

async function pickFromDropdown(trigger: HTMLElement, label: string) {
  fireEvent.click(trigger)
  const option = await screen.findByRole("option", { name: label })
  // A click with no pointer press before it counts as a keyboard one and needs a highlight.
  fireEvent.pointerDown(option, { pointerType: "mouse" })
  fireEvent.click(option)
}

/**
 * The enabled dropdown trigger for a label. Base UI also renders a hidden input the label
 * points at, and the Model field is a plain input until the list arrives.
 */
const triggerFor = (label: string) =>
  waitFor(() => {
    const button = screen
      .queryAllByLabelText(label)
      .find((e): e is HTMLButtonElement => e instanceof HTMLButtonElement && !e.disabled)
    if (!button) throw new Error(`no dropdown labelled ${label}`)
    return button
  })

afterEach(cleanup)

describe("AgentFields", () => {
  it("saves a known server at once", async () => {
    const { api, setSettings } = fakeApi(base)
    render(<AgentFields api={api} onError={() => {}} />)
    await pickFromDropdown(await triggerFor("Server"), "LM Studio (localhost:1234)")
    await waitFor(() => expect(setSettings).toHaveBeenCalledWith({ ...base, baseUrl: LM }))
  })

  it("saves nothing for Other… and shows the address input", async () => {
    const { api, setSettings } = fakeApi(base)
    render(<AgentFields api={api} onError={() => {}} />)
    expect(screen.queryByLabelText("Server address")).toBeNull()
    await pickFromDropdown(await triggerFor("Server"), "Other…")
    expect(await screen.findByLabelText("Server address")).toBeTruthy()
    expect(setSettings).not.toHaveBeenCalled()
  })

  it("shows the address input for a saved URL no known server has", async () => {
    const { api } = fakeApi({ ...base, baseUrl: "http://10.0.0.5:9000/v1" })
    render(<AgentFields api={api} onError={() => {}} />)
    const input = await screen.findByLabelText("Server address")
    expect((input as HTMLInputElement).value).toBe("http://10.0.0.5:9000/v1")
  })

  it("gives a server that lists nothing a typed model input", async () => {
    const { api, setSettings } = fakeApi(base, [])
    render(<AgentFields api={api} onError={() => {}} />)
    const input = await screen.findByPlaceholderText("Whatever is loaded")
    await waitFor(() => expect((input as HTMLInputElement).disabled).toBe(false))
    fireEvent.change(input, { target: { value: "qwen/qwen3" } })
    fireEvent.blur(input)
    await waitFor(() => expect(setSettings).toHaveBeenCalledWith({ ...base, model: "qwen/qwen3" }))
  })

  it("gives a server that doesn't answer a typed model input too", async () => {
    const { api } = fakeApi(base, new Error("refused"))
    render(<AgentFields api={api} onError={() => {}} />)
    expect(await screen.findByPlaceholderText("Whatever is loaded")).toBeTruthy()
  })

  it("lists the server's models, and a pick saves", async () => {
    const { api, setSettings } = fakeApi(base, [
      { id: "a/one", loaded: true },
      { id: "b/two", loaded: false },
    ])
    render(<AgentFields api={api} onError={() => {}} />)
    const trigger = await triggerFor("Model")
    await pickFromDropdown(trigger, "b/two (not loaded)")
    await waitFor(() => expect(setSettings).toHaveBeenCalledWith({ ...base, model: "b/two" }))
  })

  it("still shows a saved model the server stopped listing", async () => {
    const { api } = fakeApi({ ...base, model: "gone/model" }, [{ id: "a/one", loaded: true }])
    render(<AgentFields api={api} onError={() => {}} />)
    const trigger = await triggerFor("Model")
    expect(trigger.textContent).toContain("gone/model (not listed)")
  })

  it("reports a failed read", async () => {
    const onError = vi.fn()
    const { api } = fakeApi(base)
    api.settings = async () => {
      throw new Error("no settings")
    }
    render(<AgentFields api={api} onError={onError} />)
    await waitFor(() => expect(onError).toHaveBeenCalledWith("Error: no settings"))
  })
})

describe("allowLoaded", () => {
  const models: ModelEntry[] = [{ id: "qwen", loaded: true }]

  it("offers Whatever is loaded by default", async () => {
    const { api } = fakeApi(base, models)
    render(<AgentFields api={api} onError={() => {}} />)
    fireEvent.click(await triggerFor("Model"))
    expect(await screen.findByRole("option", { name: "Whatever is loaded" })).toBeTruthy()
  })

  it("drops it when false, and shows the placeholder for an empty model", async () => {
    const { api } = fakeApi(base, models)
    render(<AgentFields api={api} onError={() => {}} allowLoaded={false} />)
    const trigger = await triggerFor("Model")
    expect(trigger.textContent).toContain("Choose a model")
    fireEvent.click(trigger)
    expect(await screen.findByRole("option", { name: "qwen" })).toBeTruthy()
    expect(screen.queryByRole("option", { name: "Whatever is loaded" })).toBeNull()
  })

  it("still shows a saved model when false", async () => {
    const { api } = fakeApi({ ...base, model: "qwen" }, models)
    render(<AgentFields api={api} onError={() => {}} allowLoaded={false} />)
    const trigger = await triggerFor("Model")
    expect(trigger.textContent).toContain("qwen")
  })
})
