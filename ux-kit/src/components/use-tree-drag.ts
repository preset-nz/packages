import * as React from "react"

import type { TreeItem, TreeRow } from "../lib/tree"
import { type DropTarget, dragIds, dropTarget, type TreeMove } from "../lib/tree-drag"

// The Tree's row drag. Pointer events, not HTML5 drag and drop: Tauri's file drop takes that
// over in a window.

/** How far the pointer goes before a press is a drag, in px. */
const DRAG_FROM = 4
/** How long a drag rests on a folded group before it opens. */
const OPEN_AFTER_MS = 600

interface DragState {
  ids: ReadonlySet<string>
  target: DropTarget | null
}

interface Options {
  /** The element holding the rows. */
  rowsRef: React.RefObject<HTMLDivElement | null>
  items: readonly TreeItem[]
  rows: readonly TreeRow[]
  selected: readonly string[]
  canDrag: ((item: TreeItem) => boolean) | undefined
  canDrop: ((move: TreeMove) => boolean) | undefined
  onMove: ((move: TreeMove) => void) | undefined
  open: (id: string) => void
  /** Left edge of level 0, and the width of a level, in px. */
  pad: number
  indent: number
  rowHeight: number
}

const sameState = (a: DragState | null, b: DragState) =>
  a !== null &&
  a.ids.size === b.ids.size &&
  [...b.ids].every((id) => a.ids.has(id)) &&
  JSON.stringify(a.target) === JSON.stringify(b.target)

function useTreeDrag(options: Options) {
  const latest = React.useRef(options)
  latest.current = options
  const [drag, setDrag] = React.useState<DragState | null>(null)
  // The running press: how to look again at where it is, and how to drop it.
  const pressRef = React.useRef<{ look: () => void; end: () => void } | null>(null)

  React.useEffect(() => () => pressRef.current?.end(), [])
  // Rows can change under a still pointer: a group opened, or the host's own changes.
  // biome-ignore lint/correctness/useExhaustiveDependencies: these two are what moves the rows
  React.useLayoutEffect(() => pressRef.current?.look(), [options.rows, options.items])

  return {
    drag,
    onPointerDown: (down: React.PointerEvent) => {
      const { rowsRef, items, selected, canDrag, onMove } = latest.current
      const root = rowsRef.current
      if (!onMove || !root || down.button !== 0 || down.ctrlKey) return
      const from = down.target as Element
      // The arrow, the eye, the rename field and a menu in a portal keep their own presses.
      if (!root.contains(from) || from.closest("button, input")) return
      const pressed = from.closest("[data-tree-id]")?.getAttribute("data-tree-id")
      if (!pressed || dragIds(items, pressed, selected, canDrag).length === 0) return
      pressRef.current?.end()

      const { pointerId, clientX: startX, clientY: startY } = down
      let x = startX
      let y = startY
      let ids: string[] | null = null
      let cancelled = false
      let resting: { id: string; timer: number } | null = null
      let userSelect = ""

      const rest = (id: string | null) => {
        if (resting?.id === id) return
        if (resting) window.clearTimeout(resting.timer)
        resting = null
        if (id === null) return
        const timer = window.setTimeout(() => latest.current.open(id), OPEN_AFTER_MS)
        resting = { id, timer }
      }

      const targetAt = (): DropTarget | null => {
        const { rows, items, canDrop, pad, indent, rowHeight } = latest.current
        if (!ids) return null
        const box = root.getBoundingClientRect()
        const level = Math.floor((x - box.left - pad) / indent)
        const under = document.elementFromPoint(x, y)
        const element = under?.closest("[data-tree-id]")
        if (element && root.contains(element)) {
          const id = element.getAttribute("data-tree-id")
          const index = rows.findIndex((r) => r.item.id === id)
          const row = rows[index]
          const folded = row?.hasChildren && !row.expanded && !ids.includes(row.item.id)
          rest(folded ? row.item.id : null)
          const { top, height } = element.getBoundingClientRect()
          const fraction = height ? (y - top) / height : 0
          return dropTarget(items, rows, ids, { index, fraction, level }, canDrop)
        }
        rest(null)
        // Under the last row: the end of the top level.
        const inside = under && root.parentElement?.contains(under)
        const near = x >= box.left && x <= box.right && y < box.bottom + rowHeight
        if (y < box.bottom || !(inside || near)) return null
        const at = { index: rows.length - 1, fraction: 1, level: 0 }
        return dropTarget(items, rows, ids, at, canDrop)
      }

      const look = () => {
        if (!ids || cancelled) return
        const next = { ids: new Set(ids), target: targetAt() }
        setDrag((now) => (sameState(now, next) ? now : next))
      }

      const stopLooking = () => {
        rest(null)
        setDrag(null)
        if (ids) document.body.style.userSelect = userSelect
      }

      const end = () => {
        stopLooking()
        pressRef.current = null
        window.removeEventListener("pointermove", move)
        window.removeEventListener("pointerup", up)
        window.removeEventListener("pointercancel", abandon)
        window.removeEventListener("keydown", key, true)
        window.removeEventListener("scroll", look, true)
        window.removeEventListener("blur", end)
      }

      // The click that follows letting go of a drag selects nothing.
      const swallowClick = () => {
        const swallow = (event: Event) => {
          event.stopPropagation()
          event.preventDefault()
        }
        window.addEventListener("click", swallow, true)
        window.setTimeout(() => window.removeEventListener("click", swallow, true))
      }

      const move = (event: PointerEvent) => {
        if (event.pointerId !== pointerId) return
        // The button came up somewhere that didn't tell us.
        if (event.buttons === 0) return end()
        x = event.clientX
        y = event.clientY
        if (cancelled) return
        if (!ids) {
          if (Math.hypot(x - startX, y - startY) <= DRAG_FROM) return
          const { items, selected, canDrag } = latest.current
          ids = dragIds(items, pressed, selected, canDrag)
          if (ids.length === 0) return end()
          userSelect = document.body.style.userSelect
          document.body.style.userSelect = "none"
          window.getSelection()?.removeAllRanges()
        }
        look()
      }

      const up = (event: PointerEvent) => {
        if (event.pointerId !== pointerId) return
        x = event.clientX
        y = event.clientY
        const target = cancelled ? null : targetAt()
        const dragged = ids !== null
        end()
        if (!dragged) return
        swallowClick()
        if (target && !target.refused) latest.current.onMove?.(target.move)
      }

      const abandon = (event: PointerEvent) => {
        if (event.pointerId === pointerId) end()
      }

      // Escape drops the drag, and the app's own Escape doesn't run too. The button is still
      // down, so the press stays until it comes up.
      const key = (event: KeyboardEvent) => {
        if (event.key !== "Escape" || !ids || cancelled) return
        event.preventDefault()
        event.stopPropagation()
        cancelled = true
        stopLooking()
      }

      window.addEventListener("pointermove", move)
      window.addEventListener("pointerup", up)
      window.addEventListener("pointercancel", abandon)
      window.addEventListener("keydown", key, true)
      window.addEventListener("scroll", look, true)
      window.addEventListener("blur", end)
      pressRef.current = { look, end }
    },
  }
}

export type { DragState }
export { useTreeDrag }
