import { describe, expect, it } from "vitest"

import { type Binding, bindCommands, type CommandSpec } from "./commands"
import { menuStates } from "./useMenuSync"

const spec = (id: string, label: string, toolbarLabel: string | null = null): CommandSpec => ({
  id,
  label,
  toolbarLabel,
  accelerator: null,
  shortcut: null,
  menu: "edit",
  domain: null,
  submenu: null,
  category: null,
  tags: [],
  kind: "item",
})

const run = () => {}
const labelOf = (s: CommandSpec, b: Binding) =>
  menuStates(bindCommands([s], { [s.id]: b }))[0]?.label

describe("a menu item's label", () => {
  it("is the binding's, and the table's again once the binding drops it", () => {
    const del = spec("edit.delete", "Delete")
    expect(labelOf(del, { run, label: "Delete Layer" })).toBe("Delete Layer")
    expect(labelOf(del, { run })).toBe("Delete")
  })

  it("is never the toolbar's shorter text", () => {
    const add = spec("add.outline", "Add Outline Layer", "Outline")
    expect(bindCommands([add], { [add.id]: { run } })[0]?.label).toBe("Outline")
    expect(labelOf(add, { run })).toBe("Add Outline Layer")
  })

  it("is not sent for Undo, whose title follows the history", () => {
    expect(menuStates(bindCommands([spec("edit.undo", "Undo")], {}))).toEqual([])
  })
})
