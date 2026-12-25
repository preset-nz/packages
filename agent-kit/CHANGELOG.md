# Changelog
## 0.3.2 (2026-12-25)

### Features

- list the vision models a server offers

## 0.3.1 (2026-12-12)

### Features

- add Http::rerank and the reranker listing

## 0.3.0 (2026-12-11)

### Breaking Changes

- Failure is #[non_exhaustive]; an exhaustive match on it
needs a catch-all arm.

### Features

- a user message that carries an image
- embeddings and a list of embedding models
- unload a model to free the GPU
- add the TypeScript half with the model settings fields
- add Failure::Unreachable and an optional loaded model

## 0.2.1 (2026-11-12)

### Features

- default to oMLX; errors name the server address

## 0.2.0 (2026-11-11)

### Breaking Changes

- Model::resolve and pick_model return Chosen { id, load }, and Ask has a load field.

### Features

- add the model client and tool loop, lifted from Shard
- an optional API key, oMLX, and the phase of a reply
