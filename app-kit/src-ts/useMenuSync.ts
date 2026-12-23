import { invoke } from "@tauri-apps/api/core"
import { getCurrentWebviewWindow } from "@tauri-apps/api/webviewWindow"
import { useEffect, useRef } from "react"

import type { Command } from "./commands"

/** Rust owns these: Undo and Redo follow the history, Revert to Saved… the document. */
const RUST_GATED_IDS = new Set(["edit.undo", "edit.redo", "file.revert"])

/** What the native menu is told of each command. */
export function menuStates(commands: Command[]) {
  return commands
    .filter((c) => !RUST_GATED_IDS.has(c.id))
    .map((c) => ({ id: c.id, label: c.menuLabel, enabled: c.enabled, checked: c.pressed }))
}

/**
 * Connects the commands to the native menu: menu items arrive as `command` events carrying
 * the command id, and labels, enabled and checked state go back through `app_kit_menu_state`.
 * Undo and redo are not sent; Rust sets their titles from the history, or from `textFocus`
 * (see text.ts) while a text field has focus.
 */
export function useMenuSync(commands: Command[], textFocus: boolean) {
  const latest = useRef(commands)
  // Declared before the effects below, so they see the commands of this render.
  useEffect(() => {
    latest.current = commands
  })

  useEffect(() => {
    const un = getCurrentWebviewWindow().listen<string>("command", (e) => {
      const c = latest.current.find((x) => x.id === e.payload)
      if (c?.enabled) c.run()
    })
    return () => {
      un.then((f) => f())
    }
  }, [])

  const key = JSON.stringify(menuStates(commands)) + textFocus
  // biome-ignore lint/correctness/useExhaustiveDependencies: `key` stands for the commands' menu-relevant state (and textFocus); `latest` holds the commands themselves.
  useEffect(() => {
    const states = menuStates(latest.current)
    invoke("app_kit_menu_state", { states, textFocus }).catch(() => {})
  }, [key])
}
