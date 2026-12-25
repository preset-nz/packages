# Changelog

Releases up to 0.1.2 are described by their tags and commit messages.
## 0.1.11 (2026-12-25)

### Features

- let an app take Edit > Select All

## 0.1.10 (2026-12-23)

### Features

- show a binding's label in the native menu

## 0.1.9 (2026-12-09)

### Fixes

- keep the page below the title bar in full screen
- allow the macOS-only overlap helper off macOS

## 0.1.8 (2026-12-07)

### Features

- add platform::ai_available for the Mac-only AI gate

## 0.1.7 (2026-12-05)

### Fixes

- show the splash when the app quit in full screen

## 0.1.6 (2026-12-02)

### Features

- launch splash in Rust
- splash page and splashReady

### Fixes

- splash register without the ink label

## 0.1.5 (2026-11-01)

### Features

- add pick, recent paths, reveal and exists for path fields
- add a native Reveal in Finder and Clear menu for paths
- route Finder file drops to the path field under them
- ToolbarFlyout puts several tools behind one button

### Fixes

- keep ampersands in menu text
- a document opened by launching the app opens
- peer on ux-kit 0.1.3, which has the tool flyout's fields

## 0.1.4 (2026-10-21)

### Features

- models registry, download, verify, cancel and remove
- one models folder per machine, with manifests and users
- models commands and event, and an HTTPS client that works
- models subpath with useModelGate and ModelsSection

### Fixes

- export the models commands at the crate root
- require ux-kit 0.1.2, which the models screens import

## 0.1.3 (2026-10-13)

### Fixes

- allow finder_path to go unused off macOS
- start every launch on a fresh Untitled document
