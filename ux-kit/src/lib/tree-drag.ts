import type { TreeItem, TreeRow } from "./tree"

// Where dragged rows would land. Pure: the pointer handling is in components/use-tree-drag.ts.

/** A move the Tree asks the host for. The host changes its items, or doesn't. */
interface TreeMove {
  /** The rows to move, in tree order. A row inside another moved row isn't listed. */
  ids: string[]
  /** The row they go inside; undefined for the top level. */
  parentId: string | undefined
  /** The child of `parentId` they go before; undefined for the end. Never one of `ids`. */
  beforeId: string | undefined
}

type DropPosition = "before" | "after" | "inside"

interface DropTarget {
  /** The row that shows the indicator. */
  rowId: string
  position: DropPosition
  /** The level the dropped rows would have, for the line's indent. */
  level: number
  move: TreeMove
  refused: boolean
}

/** A row takes rows inside it when it has `children`, even none. */
const takesChildren = (item: TreeItem) => item.children !== undefined

/**
 * What a drag of `pressed` takes: the whole selection if the row is in it, else the row alone.
 * Rows that may not be dragged stay; nothing moves if `pressed` is one.
 */
function dragIds(
  items: readonly TreeItem[],
  pressed: string,
  selected: readonly string[],
  canDrag: (item: TreeItem) => boolean = () => true,
): string[] {
  const wanted = new Set(selected.includes(pressed) ? selected : [pressed])
  const ids: string[] = []
  let allowed = false
  const walk = (list: readonly TreeItem[], taken: boolean) => {
    for (const item of list) {
      if (item.id === pressed) allowed = canDrag(item)
      const take = !taken && wanted.has(item.id) && canDrag(item)
      if (take) ids.push(item.id)
      walk(item.children ?? [], taken || take)
    }
  }
  walk(items, false)
  return allowed ? ids : []
}

/** Every item by id, with its parent's, and the top list under undefined. */
function indexItems(items: readonly TreeItem[]) {
  const byId = new Map<string, TreeItem>()
  const parents = new Map<string, string | undefined>()
  const walk = (list: readonly TreeItem[], parentId: string | undefined) => {
    for (const item of list) {
      byId.set(item.id, item)
      parents.set(item.id, parentId)
      walk(item.children ?? [], item.id)
    }
  }
  walk(items, undefined)
  const childIds = (id: string | undefined) =>
    (id === undefined ? items : (byId.get(id)?.children ?? [])).map((item) => item.id)
  return { byId, parents, childIds }
}

interface DropAt {
  /** The row under the pointer, as an index into `rows`. */
  index: number
  /** How far down that row the pointer is, 0 to 1. */
  fraction: number
  /** The level the pointer's x points at. Only matters below the last row of a group. */
  level: number
}

/**
 * The drop at a point, or null where letting go would change nothing. `refused` covers a drop
 * into a moved row or its descendants, and one the host's `canDrop` turns down.
 */
function dropTarget(
  items: readonly TreeItem[],
  rows: readonly TreeRow[],
  dragged: readonly string[],
  at: DropAt,
  canDrop?: (move: TreeMove) => boolean,
): DropTarget | null {
  const row = rows[at.index]
  if (!row) return null
  const { byId, parents, childIds } = indexItems(items)
  const ids = dragged.filter((id) => byId.has(id))
  if (ids.length === 0) return null
  const moved = new Set(ids)
  // A moved row, or under one.
  const within = (id: string | undefined): boolean =>
    id !== undefined && (moved.has(id) || within(parents.get(id)))

  const { id } = row.item
  const edge = takesChildren(row.item) ? 0.25 : 0.5
  const position: DropPosition =
    at.fraction < edge ? "before" : at.fraction >= 1 - edge ? "after" : "inside"

  let parentId: string | undefined
  let level = row.level
  /** The sibling to go before, which may itself be moving. */
  let from: string | undefined
  if (position === "inside") {
    parentId = id
    level = row.level + 1
  } else if (position === "before") {
    parentId = row.parentId
    from = id
  } else if (row.expanded) {
    // The line under an open group is above its first child.
    parentId = id
    level = row.level + 1
    from = childIds(id)[0]
  } else {
    // Below the last row of a group the line can stand at any level down to the next row's.
    const next = rows.slice(at.index + 1).find((r) => !within(r.item.id))
    level = Math.max(next?.level ?? 0, Math.min(at.level, row.level))
    let above = id
    for (let depth = row.level; depth > level; depth--) above = parents.get(above) as string
    parentId = parents.get(above)
    const siblings = childIds(parentId)
    from = siblings[siblings.indexOf(above) + 1]
  }

  const siblings = childIds(parentId)
  const beforeId =
    from === undefined
      ? undefined
      : siblings.slice(siblings.indexOf(from)).find((x) => !moved.has(x))
  const move: TreeMove = { ids, parentId, beforeId }
  const target = { rowId: id, position, level, move }

  if (within(parentId)) return moved.has(id) ? null : { ...target, refused: true }

  if (ids.every((x) => parents.get(x) === parentId)) {
    const after = siblings.filter((x) => !moved.has(x))
    after.splice(beforeId === undefined ? after.length : after.indexOf(beforeId), 0, ...ids)
    if (after.every((x, i) => x === siblings[i])) return null
  }
  return { ...target, refused: canDrop ? !canDrop(move) : false }
}

export type { DropAt, DropPosition, DropTarget, TreeMove }
export { dragIds, dropTarget, takesChildren }
