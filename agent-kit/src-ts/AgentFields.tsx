import { Input } from "@preset.nz/ux-kit"
import { type KeyboardEvent, useEffect, useId, useState } from "react"
import { ModelSelect } from "./ModelSelect.tsx"
import { OTHER, serverShown } from "./modelPick.ts"
import { ServerSelect } from "./ServerSelect.tsx"
import type { AgentApi, AgentSettings, KnownServer, ModelEntry } from "./types.ts"

/**
 * Where the agent's model is: server, API key, model. Read when `open` becomes
 * true, saved when a field is left (or Enter is pressed); Rust cleans the
 * values and says what it kept. The model is a dropdown of what the server
 * lists, read again whenever the address or key is saved; a server that lists
 * nothing gets a typed name instead.
 */
export function AgentFields({
  api,
  open = true,
  onError,
  allowLoaded = true,
}: {
  api: AgentApi
  /** False while the surface holding the fields is closed; it reads again on opening. */
  open?: boolean
  onError: (message: string) => void
  /** False drops "Whatever is loaded" from the Model field, for an app where an empty model means "not set". */
  allowLoaded?: boolean
}) {
  const [saved, setSaved] = useState<AgentSettings | null>(null)
  const [baseUrl, setBaseUrl] = useState("")
  const [model, setModel] = useState("")
  const [apiKey, setApiKey] = useState("")
  // Null until listed, or when nothing answers at the address.
  const [models, setModels] = useState<ModelEntry[] | null>(null)
  const [servers, setServers] = useState<KnownServer[]>([])
  // Other… picked: the URL input shows even while the saved URL is a known one.
  const [otherPicked, setOtherPicked] = useState(false)
  const urlId = useId()
  const modelId = useId()
  const keyId = useId()

  useEffect(() => {
    if (!open) return
    setOtherPicked(false)
    api.servers().then(setServers, (e) => onError(String(e)))
    api
      .settings()
      .then((s) => {
        setSaved(s)
        setBaseUrl(s.baseUrl)
        setModel(s.model)
        setApiKey(s.apiKey)
      })
      .catch((e) => onError(String(e)))
  }, [open, api, onError])

  const listedAt = saved?.baseUrl
  const listedWith = saved?.apiKey
  useEffect(() => {
    if (!open || listedAt === undefined) return
    let current = true
    setModels(null)
    api.models(listedAt, listedWith ?? "").then(
      (m) => current && setModels(m),
      () => current && setModels(null),
    )
    return () => {
      current = false
    }
  }, [open, api, listedAt, listedWith])

  const save = (next: AgentSettings) => {
    if (
      !saved ||
      (next.baseUrl === saved.baseUrl && next.model === saved.model && next.apiKey === saved.apiKey)
    )
      return
    api
      .setSettings(next)
      .then((s) => {
        setSaved(s)
        setBaseUrl(s.baseUrl)
        setModel(s.model)
        setApiKey(s.apiKey)
      })
      .catch((e) => onError(String(e)))
  }
  const showUrl =
    saved !== null &&
    (otherPicked ||
      serverShown(
        saved.baseUrl,
        servers.map((k) => k.baseUrl),
      ) === OTHER)
  const commit = () => save({ baseUrl, model, apiKey })
  const onEnter = (e: KeyboardEvent) => {
    if (e.key === "Enter") commit()
  }

  return (
    <div className="mt-1 space-y-2 px-3">
      <div className="text-xs">
        <label htmlFor={urlId} className="text-muted-foreground">
          Server
        </label>
        <ServerSelect
          id={urlId}
          servers={servers}
          baseUrl={saved?.baseUrl ?? baseUrl}
          other={otherPicked}
          disabled={!saved}
          onPick={(pick) => {
            if ("other" in pick) {
              setOtherPicked(true)
              return
            }
            setOtherPicked(false)
            setBaseUrl(pick.save)
            save({ baseUrl: pick.save, model, apiKey })
          }}
        />
        {showUrl && (
          <Input
            aria-label="Server address"
            className="mt-1"
            value={baseUrl}
            onChange={(e) => setBaseUrl(e.target.value)}
            onBlur={commit}
            onKeyDown={onEnter}
            disabled={!saved}
            spellCheck={false}
          />
        )}
      </div>
      <div className="text-xs">
        <label htmlFor={keyId} className="text-muted-foreground">
          API key
        </label>
        <Input
          id={keyId}
          type="password"
          value={apiKey}
          placeholder="Only if the server asks for one"
          onChange={(e) => setApiKey(e.target.value)}
          onBlur={commit}
          onKeyDown={onEnter}
          disabled={!saved}
          autoComplete="off"
          spellCheck={false}
        />
      </div>
      <div className="text-xs">
        <label htmlFor={modelId} className="text-muted-foreground">
          Model
        </label>
        {models?.length ? (
          <ModelSelect
            id={modelId}
            models={models}
            value={model}
            allowLoaded={allowLoaded}
            onPick={(m) => {
              setModel(m)
              save({
                baseUrl: saved?.baseUrl ?? baseUrl,
                model: m,
                apiKey: saved?.apiKey ?? apiKey,
              })
            }}
          />
        ) : (
          <Input
            id={modelId}
            value={model}
            placeholder={allowLoaded ? "Whatever is loaded" : "Choose a model"}
            onChange={(e) => setModel(e.target.value)}
            onBlur={commit}
            onKeyDown={onEnter}
            disabled={!saved}
            spellCheck={false}
          />
        )}
      </div>
    </div>
  )
}
