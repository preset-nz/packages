import { act, cleanup, fireEvent, render, screen } from "@testing-library/react"
import * as React from "react"
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest"

import { Tree, type TreeProps } from "../src/components/tree"
import type { TreeItem } from "../src/lib/tree"
import { dragIds } from "../src/lib/tree-drag"

const ITEMS: TreeItem[] = [
  {
    id: "g",
    label: "Group",
    children: [
      { id: "g1", label: "One" },
      { id: "g2", label: "Two" },
    ],
  },
  { id: "h", label: "Other", children: [{ id: "h1", label: "Three" }] },
  { id: "e", label: "Empty", children: [] },
  { id: "x", label: "Loose" },
  { id: "y", label: "Last" },
]

const ROW = 28
const row = (id: string) => document.querySelector(`[data-tree-id="${id}"]`) as HTMLElement
const allRows = () => [...document.querySelectorAll<HTMLElement>("[data-tree-id]")]

// jsdom has no layout: the rows are 28 px tall from y = 0, 200 px wide.
const rect = (top: number, height: number) =>
  ({ top, height, bottom: top + height, left: 0, right: 200, width: 200 }) as DOMRect

beforeEach(() => {
  vi.spyOn(HTMLElement.prototype, "getBoundingClientRect").mockImplementation(function (
    this: HTMLElement,
  ) {
    const i = allRows().indexOf(this)
    return i === -1 ? rect(0, allRows().length * ROW) : rect(i * ROW, ROW)
  })
  document.elementFromPoint = (x, y) =>
    x < 0 || x > 200 || y < 0 ? null : (allRows()[Math.floor(y / ROW)] ?? document.body)
})
afterEach(async () => {
  cleanup()
  vi.restoreAllMocks()
  if (vi.isFakeTimers()) vi.runAllTimers()
  vi.useRealTimers()
  // A finished drag swallows clicks until the next task.
  await new Promise((done) => setTimeout(done))
})

interface Setup extends Partial<TreeProps> {
  selected?: string[]
  collapsed?: string[]
}

function setup({ selected = [], collapsed = [], ...more }: Setup = {}) {
  const spies = { move: vi.fn(), select: vi.fn(), collapse: vi.fn(), escape: vi.fn() }
  // biome-ignore lint/correctness/noComponentHookFactories: one host per setup, rendered once
  function Host() {
    const [sel, setSel] = React.useState(selected)
    const [folded, setFolded] = React.useState(collapsed)
    return (
      // biome-ignore lint/a11y/noStaticElementInteractions: stands in for an app's own shortcuts
      <div onKeyDown={spies.escape}>
        <Tree
          aria-label="Things"
          items={ITEMS}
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
          onRename={() => {}}
          onMove={spies.move}
          {...more}
        />
      </div>
    )
  }
  render(<Host />)
  return spies
}

/** A point on a row: how far down it (0 to 1), and the level x points at. */
const on = (id: string, fraction: number, level = 5) => ({
  clientX: 4 + level * 16 + 8,
  clientY: allRows().indexOf(row(id)) * ROW + fraction * ROW,
})
const pointer = { pointerId: 1, button: 0, buttons: 1 }
const press = (id: string) => fireEvent.pointerDown(row(id), { ...pointer, ...on(id, 0.5) })
const moveTo = (point: object) => fireEvent.pointerMove(window, { ...pointer, ...point })
const release = (point: object) => fireEvent.pointerUp(window, { ...pointer, buttons: 0, ...point })
function drag(id: string, to: () => { clientX: number; clientY: number }) {
  press(id)
  moveTo(to())
  release(to())
}
const indicator = () => {
  const el = document.querySelector("[data-drop]")
  if (!el) return null
  const line = el.querySelector('[data-slot="tree-drop-line"]')
  return [
    el.getAttribute("data-tree-id"),
    el.getAttribute("data-drop"),
    ...(line ? [Number(line.getAttribute("data-level"))] : []),
    ...(el.hasAttribute("data-drop-refused") ? ["refused"] : []),
  ]
}
const moved = (ids: string[], parentId?: string, beforeId?: string) => ({ ids, parentId, beforeId })

describe("where a drop lands", () => {
  const cases: [string, string, () => ReturnType<typeof on>, unknown[], object][] = [
    ["into a group", "x", () => on("g", 0.5), ["g", "inside"], moved(["x"], "g")],
    ["into an empty group", "x", () => on("e", 0.5), ["e", "inside"], moved(["x"], "e")],
    [
      "between rows of a group",
      "x",
      () => on("g2", 0.2),
      ["g2", "before", 1],
      moved(["x"], "g", "g2"),
    ],
    [
      "out of a group, before a top row",
      "g1",
      () => on("x", 0.2),
      ["x", "before", 0],
      moved(["g1"], undefined, "x"),
    ],
    [
      "from one group to another",
      "g1",
      () => on("h1", 0.8),
      ["h1", "after", 1],
      moved(["g1"], "h"),
    ],
    [
      "reorder at the top",
      "y",
      () => on("g", 0.1),
      ["g", "before", 0],
      moved(["y"], undefined, "g"),
    ],
    [
      "under an open group: its first child",
      "x",
      () => on("g", 0.9),
      ["g", "after", 1],
      moved(["x"], "g", "g1"),
    ],
    [
      "under a group's last row, inside",
      "x",
      () => on("g2", 0.8, 1),
      ["g2", "after", 1],
      moved(["x"], "g"),
    ],
    [
      "under a group's last row, moved left",
      "x",
      () => on("g2", 0.8, 0),
      ["g2", "after", 0],
      moved(["x"], undefined, "h"),
    ],
    [
      "the last row of a group, moved left on itself",
      "h1",
      () => on("h1", 0.8, 0),
      ["h1", "after", 0],
      moved(["h1"], undefined, "e"),
    ],
    [
      "under all the rows",
      "g1",
      () => ({ clientX: 100, clientY: allRows().length * ROW + 5 }),
      ["y", "after", 0],
      moved(["g1"]),
    ],
  ]
  it.each(cases)("%s", (_, from, to, shows, move) => {
    const t = setup()
    press(from)
    moveTo(to())
    expect(indicator()).toEqual(shows)
    release(to())
    expect(t.move.mock.calls).toEqual([[move]])
    expect(indicator()).toBeNull()
  })

  it.each([
    ["on itself", "x", () => on("x", 0.8)],
    ["just above the next row", "x", () => on("y", 0.2)],
    ["into its group, already last", "g2", () => on("g", 0.5)],
    ["far below the tree", "x", () => ({ clientX: 100, clientY: 900 })],
    ["outside the tree", "x", () => ({ clientX: 500, clientY: 10 })],
  ])("shows and reports nothing %s", (_, from, to) => {
    const t = setup()
    press(from)
    moveTo(to())
    expect(indicator()).toBeNull()
    release(to())
    expect(t.move).not.toHaveBeenCalled()
  })
})

describe("refused drops", () => {
  it("refuses a group's own descendants without asking the host", () => {
    const canDrop = vi.fn(() => true)
    const t = setup({ canDrop })
    press("g")
    moveTo(on("g1", 0.2))
    expect(indicator()).toEqual(["g1", "before", 1, "refused"])
    expect(row("g1").className).toContain("cursor-not-allowed")
    release(on("g1", 0.2))
    expect(canDrop).not.toHaveBeenCalled()
    expect(t.move).not.toHaveBeenCalled()
  })

  it("shows what the host refuses", () => {
    const t = setup({ canDrop: (move) => move.parentId !== "h" })
    press("x")
    moveTo(on("h", 0.5))
    expect(indicator()).toEqual(["h", "inside", "refused"])
    release(on("h", 0.5))
    expect(t.move).not.toHaveBeenCalled()
  })

  it("doesn't pick up a row the host holds", () => {
    const t = setup({ canDrag: (item) => item.id !== "x" })
    press("x")
    moveTo(on("g", 0.5))
    expect(row("x").hasAttribute("data-dragged")).toBe(false)
    release(on("g", 0.5))
    expect(t.move).not.toHaveBeenCalled()
  })
})

describe("several rows", () => {
  it("takes the selection in tree order", () => {
    const t = setup({ selected: ["y", "g1", "h1"] })
    press("y")
    moveTo(on("e", 0.5))
    expect(
      allRows()
        .filter((el) => el.hasAttribute("data-dragged"))
        .map((el) => el.dataset.treeId),
    ).toEqual(["g1", "h1", "y"])
    release(on("e", 0.5))
    expect(t.move).toHaveBeenCalledWith(moved(["g1", "h1", "y"], "e"))
    expect(t.select).not.toHaveBeenCalled()
  })

  it("takes only a row outside the selection", () => {
    const t = setup({ selected: ["g1", "h1"] })
    drag("x", () => on("e", 0.5))
    expect(t.move).toHaveBeenCalledWith(moved(["x"], "e"))
  })

  it("never puts a moving row in beforeId", () => {
    const t = setup({ selected: ["g1", "x"] })
    drag("g1", () => on("x", 0.2))
    expect(t.move).toHaveBeenCalledWith(moved(["g1", "x"], undefined, "y"))
  })

  it("leaves out rows inside a moved group, and rows that can't be dragged", () => {
    expect(dragIds(ITEMS, "g", ["g2", "g", "x"])).toEqual(["g", "x"])
    expect(dragIds(ITEMS, "x", ["g1", "x"], (item) => item.id !== "g1")).toEqual(["x"])
    expect(dragIds(ITEMS, "g1", ["g1", "x"], (item) => item.id !== "g1")).toEqual([])
  })
})

describe("press, click and cancel", () => {
  it("is still a click after a small movement, and double-click renames", () => {
    const t = setup()
    const near = () => ({ clientX: on("x", 0.5).clientX + 2, clientY: on("x", 0.5).clientY + 2 })
    drag("x", near)
    fireEvent.click(row("x"))
    expect(t.select).toHaveBeenLastCalledWith(["x"])
    expect(t.move).not.toHaveBeenCalled()
    fireEvent.doubleClick(row("x"))
    expect(screen.getByRole("textbox", { name: "Name" })).toBeTruthy()
  })

  it("swallows the click that ends a drag, and only that one", () => {
    vi.useFakeTimers()
    const t = setup()
    drag("x", () => on("g", 0.5))
    fireEvent.click(row("x"))
    expect(t.select).not.toHaveBeenCalled()
    act(() => void vi.runAllTimers())
    fireEvent.click(row("x"))
    expect(t.select).toHaveBeenLastCalledWith(["x"])
  })

  it("cancels with Escape, which the app doesn't see", () => {
    const t = setup()
    act(() => row("x").focus())
    press("x")
    moveTo(on("g", 0.5))
    fireEvent.keyDown(row("x"), { key: "Escape" })
    expect(t.escape).not.toHaveBeenCalled()
    expect(indicator()).toBeNull()
    expect(document.querySelector("[data-dragged]")).toBeNull()
    moveTo(on("h", 0.5))
    expect(indicator()).toBeNull()
    release(on("h", 0.5))
    fireEvent.click(row("x"))
    expect(t.move).not.toHaveBeenCalled()
    expect(t.select).not.toHaveBeenCalled()
    fireEvent.keyDown(row("x"), { key: "Escape" })
    expect(t.escape).toHaveBeenCalledTimes(1)
  })

  it("cancels when the pointer is taken away", () => {
    const t = setup()
    press("x")
    moveTo(on("g", 0.5))
    fireEvent.pointerCancel(window, pointer)
    release(on("g", 0.5))
    expect(t.move).not.toHaveBeenCalled()
    expect(indicator()).toBeNull()
  })

  it("leaves the arrow's press and a right-button press alone", () => {
    const t = setup()
    const fold = row("g").querySelector('[data-slot="tree-fold"]') as Element
    fireEvent.pointerDown(fold, { ...pointer, ...on("g", 0.5) })
    moveTo(on("x", 0.5))
    release(on("x", 0.5))
    fireEvent.pointerDown(row("x"), { ...pointer, button: 2, ...on("x", 0.5) })
    moveTo(on("g", 0.5))
    release(on("g", 0.5))
    expect(t.move).not.toHaveBeenCalled()
  })
})

describe("folded groups", () => {
  it("opens after resting on it, and not when passing over", () => {
    vi.useFakeTimers()
    const t = setup({ collapsed: ["h"] })
    press("x")
    moveTo(on("h", 0.5))
    act(() => void vi.advanceTimersByTime(400))
    moveTo(on("g", 0.5))
    act(() => void vi.advanceTimersByTime(400))
    expect(t.collapse).not.toHaveBeenCalled()
    moveTo(on("h", 0.5))
    act(() => void vi.advanceTimersByTime(700))
    expect(t.collapse).toHaveBeenCalledWith([])
    expect(row("h1")).toBeTruthy()
    release(on("h1", 0.2))
    expect(t.move).toHaveBeenCalledWith(moved(["x"], "h", "h1"))
  })
})

describe("without onMove", () => {
  it("does not drag, and a dragged press is the click it always was", () => {
    const t = setup({ onMove: undefined })
    press("x")
    moveTo(on("g", 0.5))
    expect(document.querySelector("[data-drop], [data-dragged]")).toBeNull()
    expect(row("x").className).not.toContain("cursor-grabbing")
    release(on("x", 0.5))
    fireEvent.click(row("x"))
    expect(t.select).toHaveBeenLastCalledWith(["x"])
    expect(fireEvent.keyDown(window, { key: "Escape" })).toBe(true)
  })
})
