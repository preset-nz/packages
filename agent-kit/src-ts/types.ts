/**
 * Where the model is. Mirrors the crate's `Settings` (`client.rs`) without
 * `sampling`, which is edited in `agent.json` by hand; the camelCase serde is
 * the wire.
 */
export interface AgentSettings {
  baseUrl: string
  /** Empty means whatever the server has loaded; a named one is loaded on demand. */
  model: string
  /** Only for a server that asks for one (oMLX). Never logged or saved with a session. */
  apiKey: string
}

/** A model the server offers. Mirrors the crate's `ModelEntry`; `loaded` is null when the server doesn't say. */
export interface ModelEntry {
  id: string
  loaded: boolean | null
}

/** A model server the crate knows (`KNOWN_SERVERS`). `address` is host and port, for display. */
export interface KnownServer {
  name: string
  baseUrl: string
  address: string
}

/**
 * What the fields need from the app: its own Tauri commands, wrapped. The
 * package imports no `invoke`, so it holds no command names.
 */
export interface AgentApi {
  /** The servers the dropdown offers, from the crate's list. */
  servers(): Promise<KnownServer[]>
  /** The chat models at `baseUrl` (sending `apiKey` when it isn't empty). Rejects when nothing answers; empty when the server lists none. */
  models(baseUrl: string, apiKey: string): Promise<ModelEntry[]>
  settings(): Promise<AgentSettings>
  /** Saves and returns what was kept: an empty address goes back to the crate's default. */
  setSettings(next: AgentSettings): Promise<AgentSettings>
}
