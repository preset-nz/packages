# preset-agent-kit

A local-first agent for a desktop app. A model running on the user's own machine (LM Studio, Ollama, llama.cpp, anything speaking the OpenAI chat API) is shown the app's commands as tools, calls them to edit the open document, and the app takes the whole reply back as one undo step. Nothing leaves the machine.

Four modules:

- `client`: an OpenAI-compatible streaming chat client over `ureq`, with a user message that carries an image for a vision model, embeddings from `/v1/embeddings` with a listing of the embedding models, reranking documents against a query with `/v1/rerank` (`Http::rerank`, with `Reranked::Unsupported` for a server without the route) and a listing of oMLX's rerankers, unloading a model to free the GPU, sampling presets for quick and considered replies, an optional API key, model listings from LM Studio, oMLX and plain OpenAI servers, the `KNOWN_SERVERS` list (oMLX, the default, then LM Studio), errors that name the server's address, and a watch that stops a model going in circles.
- `tools`: a command shown to a model (name, description, JSON Schema, read or write), and `Toolbox`, the seam. An app implements `Toolbox` over its own commands; the crate knows no app and no UI toolkit.
- `run`: the tool loop. Ask, run what the model calls, hand back the results, ask again. Every limit (tokens, wall-clock, turns, cancel) is reported, never silent. It also reports the phase a reply is in (loading, waiting, thinking, answering).
- `log`: every event of a run, written out as text or JSON lines for later investigation.

```toml
[dependencies]
preset-agent-kit = "0.3"
```

## `@preset.nz/agent-kit` (npm)

The Settings half, in `src-ts/`: the fields an app puts in its Settings to say where the model is. It ships as unbuilt TypeScript, like the other packages here, and shares the crate's version.

- `AgentFields`: Server (the crate's known servers plus Other… with a typed address), API key (password input, saved on blur or Enter), Model (a dropdown of what the server lists, a typed input when it lists nothing). Takes an `AgentApi`, so the package holds no Tauri command names.
- `ServerSelect`, `ModelSelect`: the dropdowns on their own. `ModelSelect` takes `models` and `value`, so an app mounts it again for a second model (a search model from the embedding models). `allowLoaded` (default true) offers "Whatever is loaded", which saves an empty model; an app where empty means "not set" passes false, and an empty model then shows the `placeholder` (default "Choose a model"). `AgentFields` takes `allowLoaded` too and passes it on.
- `AUTO`, `OTHER`, `modelFromPick`, `serverFromPick`, `serverShown`: the pick rules, which never save `"null"`.
- Types `AgentSettings`, `ModelEntry`, `KnownServer`, `AgentApi`: they mirror the crate's `Settings`, `ModelEntry` and `KNOWN_SERVERS`; the camelCase serde is the wire.

```ts
const api: AgentApi = {
  servers: () => invoke("agent_servers"),
  models: (baseUrl, apiKey) => invoke("agent_models", { baseUrl, apiKey }),
  settings: () => invoke("agent_settings"),
  setSettings: (settings) => invoke("set_agent_settings", { settings }),
}

<AgentFields api={api} open={open} onError={showError} />
```

Keep `api` and `onError` stable between renders (module scope or `useMemo`): the fields read again when either changes. Peers: `react` and `@preset.nz/ux-kit` (the `Select` and `Input`). The consumer adds a Tailwind `@source "../node_modules/@preset.nz/agent-kit/src-ts"`. The chat panel and the run events stay in the app.

MIT. Part of [preset-nz/packages](https://github.com/preset-nz/packages).
