## 0.2.0 (2026-12-01)

### Breaking Changes

- `rhizome_pom::Error` has two new variants, and opening
a file whose app isn't the model's is now refused.
- main_with and run_with take a `context: impl FnOnce() -> Result<M::Context, String>` before `handler`; pass `|| Ok(Default::default())` to keep the old behaviour.

### Features

- a per-app CLI harness over Pom
- --set assignments and a name hook for the CLI
- apps add their own verbs to the CLI harness
- a rhizome file names the app that wrote it
- the rhizome command reads any rhizome file
- descriptors tell the rhizome command an app's types
- plugin bundles carry an app's descriptor to every tool
- CLI harness opens documents with the app's context

### Fixes

- git sources ignore a GIT_DIR inherited from a hook

## 0.1.8 (2026-11-01)

### Features

- pom on_status hook; value sets named by their label
- the object model's projection reaches the mirror

### Fixes

- hold mirrored's contract; test gap and coalesced paths

## 0.1.7 (2026-10-17)

### Fixes

- ship the MIT licence in each crate

## 0.1.6 (2026-10-14)

### Features

- words on node types and values
- rhizome-docs, markdown pages from a schema
- value names, and units read as people write them
- head the hand-written section "Using it"
- a category on node types, and labels for choices

## 0.1.5 (2026-10-13)

### Features

- the webview client as @preset.nz/pom
- Node::value_ref borrows a value
