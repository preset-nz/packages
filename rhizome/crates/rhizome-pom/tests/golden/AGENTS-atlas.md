# Atlas: building and reading its files

Atlas files end in `.atlas`. This is Atlas's rhizome plugin (no version recorded). `descriptor.json` beside this file is the exact list of node types and their values; this file says how to use it.

## Build a file

Use `atlas`. It changes a document only by running commands, the same ones the app runs, so every rule the app has applies. There is no way to write a raw edit.

```sh
atlas new FILE.atlas                   # a new document
atlas apply FILE.atlas script.jsonl    # run a script of commands, all or nothing
atlas set FILE.atlas /path/key=value   # set values
atlas read FILE.atlas                  # the document as JSON
```

Every verb of `atlas`:

```text
atlas new         Make a new document and save it
atlas run         Open a document, run one command, save
atlas apply       Run a JSONL script of commands in one gesture, all or nothing
atlas commands    List the commands and whether each can run now
atlas set         Set values: `<path>/<key>=<value>`, all in one edit or none
atlas descriptor  Write the plugin descriptor: types, values, commands, for tools that don't have the app
atlas plugin      Build this app's plugin bundle: descriptor, manifest and AGENTS.md
atlas read        Print the document as JSON
```

Atlas's own verbs:

```text
atlas size  Print the first map's size
```

## A script

One command per line (JSON Lines). A line is a command run:

```text
{"run": {"id": "<command id>", "payload": {<the command's payload>}}}
```

- `payload` defaults to `{}`. Blank lines and lines starting with `#` are skipped.
- All or nothing: the first refused line stops `apply`, names the line and the reason, and leaves the file exactly as it was. `--keep-going` runs every line, reports each refusal and saves what worked.
- Only `run` lines exist. A raw edit (an `edit` line) is refused: edits go through commands.
- `-` as the script reads it from stdin.
- Exit codes: 0 done, 1 refused (the line, the command and why), 2 usage or I/O.

## Set values

`atlas set FILE.atlas <node>/<key>=<value> ...` sets values, all in one edit or none. The node is a path like `/<category>/<name>`; the key is a value's key from the types below (it may hold dots); everything after the first `=` is the value. Numbers, `true`/`false` and text are written as they are; a choice is one of its listed choices; `vec2`, `vec3`, `colour`, `floats` and `shaped` values are JSON (`[1920, 1080]`). A bad path, key or value refuses the whole call and names which. The same `--set` works on any verb that takes one, in memory only.

## Commands

These are the ids a script's `run` takes. Payload shapes aren't described yet: `atlas commands FILE.atlas '<payload json>'` shows which commands accept that payload now (`on` or `off`), and a refused `run` says why.

```text
file.save       Save
file.revert     Revert to Saved
edit.undo       Undo
edit.redo       Redo
edit.delete     Delete
edit.duplicate  Duplicate
edit.copy       Copy
edit.paste      Paste
value.set       Set Value
values.set      Set Values
node.add        New
preset.apply    Apply Preset
preset.save     Save Preset…
preset.update   Update Preset
preset.rename   Rename Preset…
preset.delete   Delete Preset
preset.export   Export Presets…
preset.import   Import Presets…
```

## What a document holds

A document is a tree of nodes addressed by path. Each node has a type; a type has values, each with a kind, a range or choices, and a default. A value left unset reads as its default.

Top-level categories:

- `presets` (loaded)
- `campaigns` (loaded)
- `themes` (loaded)

### `campaign`

- Lives in: `campaigns`
- References: `palette`

No values.

### `grid`

- Lives in: `campaigns`

No values.

### `map`

- Lives in: `campaigns`
- References: `palette`

| key | kind and range | default | about |
|---|---|---|---|
| `map.size` | vec2 | `[800.0,600.0]` |  |

### `palette`

- Lives in: `themes`

| key | kind and range | default | about |
|---|---|---|---|
| `palette.fill` | text | `"#000000"` |  |
| `palette.line` | text | `"#ffffff"` |  |

### `paper`

- Lives in: `campaigns`

No values.

### `preset`

- Lives in: `presets`

| key | kind and range | default | about |
|---|---|---|---|
| `preset.for` | text | `""` |  |
| `preset.label` | text | `""` |  |
| `preset.state` | text | `"null"` |  |

### `terrain`

- Lives in: `campaigns`

| key | kind and range | default | about |
|---|---|---|---|
| `terrain.seed` | int 0..999 | `0` |  |

## Read a file

`atlas read FILE.atlas [path]` prints the document as JSON. Without the app, `rhizome` reads any file; with this plugin installed (`rhizome plugin install <this folder>`) it shows the names, ranges and defaults above:

```sh
rhizome tree FILE.atlas               # every node
rhizome get FILE.atlas /path [--json] # one node, values with defaults
rhizome validate FILE.atlas           # what loading changed or couldn't read
```
