import type * as React from "react"

// The Tree's pure parts: the rows in view, ranges over them, and ancestors.

interface TreeItem {
  /** Unique in the whole tree. */
  id: string
  /** The row's name. A string, because rename and type-ahead work on it. */
  label: string
  icon?: React.ReactNode
  /** Quiet text at the end of the row, such as a count. */
  detail?: React.ReactNode
  /** Leave undefined for a row with no eye. `false` hides it and dims what is under it. */
  visible?: boolean
  /** `false` turns rename off for this row. */
  renamable?: boolean
  /** The row's tooltip. */
  title?: string
  children?: readonly TreeItem[]
}

/** One row in view, in the order drawn. Flat, so the list can be windowed or dragged over later. */
interface TreeRow {
  item: TreeItem
  /** 0 at the top. */
  level: number
  parentId: string | undefined
  hasChildren: boolean
  expanded: boolean
  /** Hidden by its own eye or an ancestor's. */
  dimmed: boolean
  position: number
  siblings: number
  /** For each level between the top and this row's parent: does its guide run on past this row? */
  guides: boolean[]
}

function visibleRows(items: readonly TreeItem[], collapsed: ReadonlySet<string>): TreeRow[] {
  const rows: TreeRow[] = []
  const walk = (
    list: readonly TreeItem[],
    level: number,
    parentId: string | undefined,
    hiddenAbove: boolean,
    guides: boolean[],
  ) => {
    list.forEach((item, index) => {
      const hasChildren = (item.children?.length ?? 0) > 0
      const expanded = hasChildren && !collapsed.has(item.id)
      const dimmed = hiddenAbove || item.visible === false
      rows.push({
        item,
        level,
        parentId,
        hasChildren,
        expanded,
        dimmed,
        position: index + 1,
        siblings: list.length,
        guides,
      })
      if (expanded && item.children) {
        // A child of a top row has no ancestor guides; deeper, this row's line runs on while
        // it has siblings below.
        const below = level === 0 ? guides : [...guides, index < list.length - 1]
        walk(item.children, level + 1, item.id, dimmed, below)
      }
    })
  }
  walk(items, 0, undefined, false, [])
  return rows
}

/** The ids from `from` to `to` over the rows in view, both included, top first. */
function rangeIds(rows: readonly TreeRow[], from: string, to: string): string[] {
  const a = rows.findIndex((r) => r.item.id === from)
  const b = rows.findIndex((r) => r.item.id === to)
  if (b === -1) return []
  if (a === -1) return [to]
  return rows.slice(Math.min(a, b), Math.max(a, b) + 1).map((r) => r.item.id)
}

/**
 * The ids above `id`, top first; empty for a top row or an unknown id. To reveal a row,
 * take these out of `collapsed`.
 */
function treeAncestors(items: readonly TreeItem[], id: string): string[] {
  const find = (list: readonly TreeItem[], path: string[]): string[] | undefined => {
    for (const item of list) {
      if (item.id === id) return path
      const found = item.children && find(item.children, [...path, item.id])
      if (found) return found
    }
    return undefined
  }
  return find(items, []) ?? []
}

export type { TreeItem, TreeRow }
export { rangeIds, treeAncestors, visibleRows }
