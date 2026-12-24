import { act, cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react"
import * as React from "react"
import { afterEach, describe, expect, it, vi } from "vitest"

import { ContextMenuItem } from "../src/components/context-menu"
import { Tree, type TreeHandle, type TreeProps } from "../src/components/tree"
import type { TreeItem } from "../src/lib/tree"
import { treeAncestors, visibleRows } from "../src/lib/tree"

afterEach(cleanup)

const ITEMS: TreeItem[] = [
  {
    id: "a",
    label: "Alpha",
    visible: true,
    children: [
      { id: "a1", label: "Ash", detail: "1 linked", visible: true },
      { id: "a2", label: "Birch", visible: true, children: [{ id: "a21", label: "Cedar" }] },
    ],
  },
  { id: "b", label: "Beta" },
  { id: "c", label: "Cobalt", renamable: false },
]

interface Setup extends Partial<TreeProps> {
  items?: TreeItem[]
  selected?: string[]
  collapsed?: string[]
}

/** A host that owns the state, as an app does. Returns spies for what the tree asked for. */
function setup({ items = ITEMS, selected = [], collapsed = [], ...more }: Setup = {}) {
  const spies = {
    select: vi.fn(),
    collapse: vi.fn(),
    rename: vi.fn(),
    visible: vi.fn(),
    hostKey: vi.fn(),
  }
  const ref = React.createRef<TreeHandle>()
  let host: { select: (ids: string[]) => void; setItems: (items: TreeItem[]) => void }
  // biome-ignore lint/correctness/noComponentHookFactories: one host per setup, rendered once
  function Host() {
    const [sel, setSel] = React.useState(selected)
    const [folded, setFolded] = React.useState(collapsed)
    const [list, setList] = React.useState(items)
    host = { select: setSel, setItems: setList }
    return (
      // biome-ignore lint/a11y/noStaticElementInteractions: stands in for an app's own shortcuts
      <div onKeyDown={spies.hostKey}>
        <Tree
          ref={ref}
          aria-label="Things"
          items={list}
          selected={sel}
          onSelectedChange={(ids) => {
            spies.select(ids)
            setSel(ids)
          }}
          collapsed={folded}
          onCollapsedChange={(ids) => {
            spies.collapse(ids)
            setFolded(ids)
          }}
          onRename={spies.rename}
          onVisibleChange={spies.visible}
          {...more}
        />
      </div>
    )
  }
  render(<Host />)
  return { ...spies, ref, host: () => host }
}

const row = (id: string) => document.querySelector(`[data-tree-id="${id}"]`) as HTMLElement
const shown = () =>
  [...document.querySelectorAll("[data-tree-id]")].map((e) => e.getAttribute("data-tree-id"))
const selectedIds = () =>
  [...document.querySelectorAll('[aria-selected="true"]')].map((e) =>
    e.getAttribute("data-tree-id"),
  )
const key = (name: string, more: object = {}) =>
  fireEvent.keyDown(document.activeElement as Element, { key: name, ...more })
const focused = () => document.activeElement?.getAttribute("data-tree-id")
const field = () => screen.queryByRole("textbox", { name: "Name" }) as HTMLInputElement | null

describe("visibleRows", () => {
  it("leaves out what is folded and dims under a hidden parent", () => {
    const hidden = [{ ...ITEMS[0], visible: false } as TreeItem]
    const rows = visibleRows(hidden, new Set(["a2"]))
    expect(rows.map((r) => [r.item.id, r.level, r.dimmed])).toEqual([
      ["a", 0, true],
      ["a1", 1, true],
      ["a2", 1, true],
    ])
  })

  it("finds ancestors", () => {
    expect(treeAncestors(ITEMS, "a21")).toEqual(["a", "a2"])
    expect(treeAncestors(ITEMS, "a")).toEqual([])
    expect(treeAncestors(ITEMS, "nope")).toEqual([])
  })
})

describe("aria", () => {
  it("is a multiselectable tree with levels, open state and one tab stop", () => {
    setup({ selected: ["a2"], collapsed: ["a2"] })
    expect(screen.getByRole("tree", { name: "Things" }).getAttribute("aria-multiselectable")).toBe(
      "true",
    )
    expect(screen.getAllByRole("treeitem")).toHaveLength(5)
    expect(row("a").getAttribute("aria-level")).toBe("1")
    expect(row("a").getAttribute("aria-expanded")).toBe("true")
    expect(row("a2").getAttribute("aria-level")).toBe("2")
    expect(row("a2").getAttribute("aria-expanded")).toBe("false")
    expect(row("a1").hasAttribute("aria-expanded")).toBe(false)
    expect(row("a2").getAttribute("aria-selected")).toBe("true")
    expect(row("a1").getAttribute("aria-selected")).toBe("false")
    expect(row("a2").getAttribute("aria-posinset")).toBe("2")
    expect(row("a2").getAttribute("aria-setsize")).toBe("2")
    const stops = [...document.querySelectorAll('[tabindex="0"]')]
    expect(stops).toEqual([row("a2")])
    // Nothing else in the tree is a tab stop.
    for (const button of document.querySelectorAll("button")) expect(button.tabIndex).toBe(-1)
  })

  it("names a row by its label and trailing text", () => {
    setup()
    expect(screen.getByRole("treeitem", { name: "Ash 1 linked" })).toBe(row("a1"))
  })

  it("shows the empty slot with no items", () => {
    setup({ items: [], empty: "Nothing yet" })
    expect(screen.queryByRole("tree")).toBeNull()
    expect(screen.getByText("Nothing yet")).toBeTruthy()
  })
})

describe("pointer", () => {
  it("selects one, toggles with Cmd and takes a range with Shift", () => {
    setup()
    fireEvent.click(row("a1"))
    expect(selectedIds()).toEqual(["a1"])
    fireEvent.click(row("b"), { metaKey: true })
    expect(selectedIds()).toEqual(["a1", "b"])
    fireEvent.click(row("b"), { metaKey: true })
    expect(selectedIds()).toEqual(["a1"])
    fireEvent.click(row("a2"))
    fireEvent.click(row("c"), { shiftKey: true })
    expect(selectedIds()).toEqual(["a2", "a21", "b", "c"])
    // The anchor stays put.
    fireEvent.click(row("a"), { shiftKey: true })
    expect(selectedIds()).toEqual(["a", "a1", "a2"])
    fireEvent.click(row("c"))
    expect(selectedIds()).toEqual(["c"])
  })

  it("adds a range with Cmd and Shift", () => {
    const t = setup()
    fireEvent.click(row("a"))
    fireEvent.click(row("b"), { metaKey: true })
    fireEvent.click(row("c"), { metaKey: true, shiftKey: true })
    expect(t.select).toHaveBeenLastCalledWith(["a", "b", "c"])
  })

  it("leaves folded rows out of a range", () => {
    setup({ collapsed: ["a2"] })
    fireEvent.click(row("a1"))
    fireEvent.click(row("b"), { shiftKey: true })
    expect(selectedIds()).toEqual(["a1", "a2", "b"])
  })

  it("starts a range afresh when the host has selected something else", () => {
    const t = setup()
    fireEvent.click(row("a"))
    act(() => t.host().select(["b"]))
    fireEvent.click(row("c"), { shiftKey: true })
    expect(selectedIds()).toEqual(["b", "c"])
  })

  it("keeps one selected row when multiple is off", () => {
    setup({ multiple: false })
    fireEvent.click(row("a1"))
    fireEvent.click(row("b"), { metaKey: true })
    fireEvent.click(row("c"), { shiftKey: true })
    expect(selectedIds()).toEqual(["c"])
  })

  it("folds from the arrow without selecting", () => {
    const t = setup()
    fireEvent.click(row("a").querySelector('[data-slot="tree-fold"]') as Element)
    expect(shown()).toEqual(["a", "b", "c"])
    expect(t.select).not.toHaveBeenCalled()
  })

  it("asks to hide from the eye without selecting, and dims under a hidden parent", () => {
    const t = setup()
    fireEvent.click(screen.getByRole("button", { name: "Hide Ash" }))
    expect(t.visible).toHaveBeenCalledWith("a1", false)
    expect(t.select).not.toHaveBeenCalled()
    expect(row("b").querySelector('[data-slot="tree-eye"]')).toBeNull()
    act(() => t.host().setItems([{ ...(ITEMS[0] as TreeItem), visible: false }]))
    expect(row("a21").hasAttribute("data-dimmed")).toBe(true)
    expect(screen.getByRole("button", { name: "Hide Ash" })).toBeTruthy()
    expect(screen.getByRole("button", { name: "Show Alpha" })).toBeTruthy()
  })
})

describe("keys", () => {
  it("moves and extends with the arrows, Home and End", () => {
    setup()
    fireEvent.click(row("a1"))
    key("ArrowDown")
    expect([focused(), selectedIds()]).toEqual(["a2", ["a2"]])
    key("ArrowDown", { shiftKey: true })
    key("ArrowDown", { shiftKey: true })
    expect([focused(), selectedIds()]).toEqual(["b", ["a2", "a21", "b"]])
    key("ArrowUp", { shiftKey: true })
    expect(selectedIds()).toEqual(["a2", "a21"])
    key("End")
    expect(selectedIds()).toEqual(["c"])
    key("Home", { shiftKey: true })
    expect(selectedIds()).toEqual(["a", "a1", "a2", "a21", "b", "c"])
    key("Home")
    key("ArrowUp")
    expect(selectedIds()).toEqual(["a"])
  })

  it("closes and opens with Left and Right, and goes to parent and child", () => {
    setup()
    fireEvent.click(row("a21"))
    key("ArrowLeft")
    expect(focused()).toBe("a2")
    key("ArrowLeft")
    expect(shown()).toEqual(["a", "a1", "a2", "b", "c"])
    key("ArrowLeft")
    expect(focused()).toBe("a")
    key("ArrowRight")
    expect(focused()).toBe("a1")
    key("ArrowRight")
    expect(focused()).toBe("a1")
    key("ArrowDown")
    key("ArrowRight")
    expect(shown()).toContain("a21")
    expect(focused()).toBe("a2")
    key("ArrowRight")
    expect(focused()).toBe("a21")
  })

  it("selects with Space only what isn't selected", () => {
    const t = setup()
    act(() => row("a").focus())
    key(" ")
    expect(selectedIds()).toEqual(["a"])
    key(" ")
    expect(t.hostKey).toHaveBeenCalledTimes(2)
    expect(t.hostKey.mock.lastCall?.[0].defaultPrevented).toBe(false)
  })

  it("leaves Cmd and Alt keys to the app", () => {
    const t = setup()
    fireEvent.click(row("a1"))
    for (const more of [{ metaKey: true }, { altKey: true }]) {
      key("ArrowDown", more)
      expect(t.hostKey.mock.lastCall?.[0].defaultPrevented).toBe(false)
    }
    expect(selectedIds()).toEqual(["a1"])
  })

  it("jumps to a typed name, unless type-ahead is off", () => {
    vi.useFakeTimers()
    try {
      setup()
      fireEvent.click(row("a"))
      key("b")
      expect(focused()).toBe("a2")
      key("e")
      expect(focused()).toBe("b")
      vi.advanceTimersByTime(700)
      key("c")
      expect(focused()).toBe("c")
      key("c")
      expect(focused()).toBe("a21")
      cleanup()
      setup({ typeAhead: false })
      fireEvent.click(row("a"))
      key("b")
      expect(focused()).toBe("a")
    } finally {
      vi.useRealTimers()
    }
  })

  it("keeps the keyboard in the tree when the focused row goes", () => {
    const t = setup()
    fireEvent.click(row("a21"))
    fireEvent.click(row("a").querySelector('[data-slot="tree-fold"]') as Element)
    expect(focused()).toBe("a")
    key("ArrowDown")
    expect(focused()).toBe("b")
    act(() => t.host().setItems(ITEMS.filter((i) => i.id !== "b")))
    expect(focused()).toBe("c")
  })
})

describe("rename", () => {
  it("starts with Enter, F2 or a double-click, and commits a trimmed name with Enter", () => {
    const t = setup()
    fireEvent.click(row("b"))
    for (const start of [
      () => key("Enter"),
      () => key("F2"),
      () => fireEvent.doubleClick(row("b")),
    ]) {
      act(() => row("b").focus())
      start()
      const input = field() as HTMLInputElement
      expect(document.activeElement).toBe(input)
      expect(input.value).toBe("Beta")
      fireEvent.keyDown(input, { key: "Escape" })
      expect(field()).toBeNull()
      expect(focused()).toBe("b")
    }
    expect(t.rename).not.toHaveBeenCalled()
    key("Enter")
    const input = field() as HTMLInputElement
    fireEvent.change(input, { target: { value: "  Bravo " } })
    fireEvent.keyDown(input, { key: "Enter" })
    expect(t.rename.mock.calls).toEqual([["b", "Bravo"]])
    expect(focused()).toBe("b")
  })

  it("commits on blur, and not an empty or unchanged name", () => {
    const t = setup()
    for (const value of ["", "Beta", "Bee"]) {
      fireEvent.doubleClick(row("b"))
      const input = field() as HTMLInputElement
      fireEvent.change(input, { target: { value } })
      fireEvent.blur(input)
    }
    expect(t.rename.mock.calls).toEqual([["b", "Bee"]])
  })

  it("keeps what is typed in the field from the tree and the app", () => {
    const t = setup()
    fireEvent.click(row("b"))
    key("Enter")
    t.hostKey.mockClear()
    t.select.mockClear()
    for (const name of ["ArrowDown", "ArrowLeft", "Home", "a", " ", "Delete"]) key(name)
    fireEvent.click(field() as Element, { metaKey: true })
    expect(t.hostKey).not.toHaveBeenCalled()
    expect(t.select).not.toHaveBeenCalled()
    expect(field()).not.toBeNull()
  })

  it("is off for a row that says so, and without onRename", () => {
    setup()
    fireEvent.doubleClick(row("c"))
    expect(field()).toBeNull()
    cleanup()
    setup({ onRename: undefined })
    fireEvent.doubleClick(row("b"))
    expect(field()).toBeNull()
  })

  it("starts from the handle, unfolding to the row", () => {
    const t = setup({ collapsed: ["a", "a2"] })
    act(() => t.ref.current?.rename("a21"))
    expect(field()?.value).toBe("Cedar")
    expect(t.collapse).toHaveBeenLastCalledWith([])
  })
})

describe("context menu", () => {
  const menu: TreeProps["menu"] = ({ ids, rename }) => (
    <>
      <ContextMenuItem disabled={!rename} onClick={rename}>
        Rename
      </ContextMenuItem>
      <ContextMenuItem>Delete {ids.join(" ")}</ContextMenuItem>
    </>
  )

  it("keeps a selection it was opened inside", async () => {
    const t = setup({ menu, selected: ["a1", "b"] })
    fireEvent.contextMenu(row("b"))
    expect(await screen.findByRole("menuitem", { name: "Delete a1 b" })).toBeTruthy()
    expect(t.select).not.toHaveBeenCalled()
  })

  it("selects a row it was opened on outside the selection", async () => {
    const t = setup({ menu, selected: ["a1", "b"] })
    fireEvent.contextMenu(row("c"))
    expect(await screen.findByRole("menuitem", { name: "Delete c" })).toBeTruthy()
    expect(t.select).toHaveBeenLastCalledWith(["c"])
  })

  it("renames once the menu has closed, and the field keeps the focus", async () => {
    setup({ menu })
    fireEvent.contextMenu(row("b"))
    fireEvent.click(await screen.findByRole("menuitem", { name: "Rename" }))
    await waitFor(() => expect(field()).not.toBeNull())
    await act(() => new Promise((done) => setTimeout(done, 50)))
    expect(screen.queryByRole("menu")).toBeNull()
    expect(document.activeElement).toBe(field())
  })
})
