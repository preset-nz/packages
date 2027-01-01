import { CaretDownIcon, CaretRightIcon, EyeIcon, EyeSlashIcon } from "@phosphor-icons/react"
import * as React from "react"

import { rangeIds, type TreeItem, type TreeRow, treeAncestors, visibleRows } from "../lib/tree"
import type { DropTarget, TreeMove } from "../lib/tree-drag"
import { cn } from "../lib/utils"
import { ContextMenu, ContextMenuContent, ContextMenuTrigger } from "./context-menu"
import { useTreeDrag } from "./use-tree-drag"

// Tree: nested rows with folding, several rows selected, rename in place, an eye and a context
// menu. Controlled: the host owns the items, the selection and what is folded, and each `visible`.
// The Tree keeps only what is passing: focus, the range anchor, the rename field.
//
// Keys (ux-patterns.md § Tree): Up and Down move, with Shift they extend; Right opens or goes to
// the first child, Left closes or goes to the parent; Home and End; Enter or F2 rename, Escape
// cancels; typing jumps to a name. Anything with Cmd, Ctrl or Alt is left for the menu.
//
// Drag: only with `onMove`, and the Tree moves nothing itself (see use-tree-drag.ts). No
// virtualisation; the rows are a flat list so it can be added.

// Geometry, in px. A row is 28 tall; each level steps in by INDENT.
const PAD = 4
const INDENT = 16
const ROW_HEIGHT = 28
const TYPE_AHEAD_MS = 600

interface TreeHandle {
  /** Opens the rename field on a row, unfolding its ancestors. For Edit > Rename. */
  rename: (id: string) => void
  /** Focuses a row in view, or the tab stop. */
  focus: (id?: string) => void
}

interface TreeMenuContext {
  item: TreeItem
  /** What a command from this menu acts on: the selection, top first as the host gave it. */
  ids: readonly string[]
  /** Starts renaming this row once the menu has closed. Undefined where it can't be renamed. */
  rename: (() => void) | undefined
}

interface TreeProps
  extends Omit<React.ComponentProps<"div">, "children" | "role" | "onSelect" | "ref"> {
  ref?: React.Ref<TreeHandle>
  items: readonly TreeItem[]
  selected: readonly string[]
  onSelectedChange: (ids: string[]) => void
  /** The folded rows. Everything else is open. */
  collapsed: readonly string[]
  onCollapsedChange: (ids: string[]) => void
  /** Without it the eyes show their state and can't be clicked. */
  onVisibleChange?: (id: string, visible: boolean) => void
  /** Without it nothing renames. Called with a trimmed name that differs and isn't empty. */
  onRename?: (id: string, label: string) => void
  /**
   * Turns dragging rows on. Called when rows are let go somewhere that changes their place.
   * A row takes rows inside it when it has `children`, even an empty list.
   */
  onMove?: (move: TreeMove) => void
  /** Which rows may be dragged. All, without it. */
  canDrag?: (item: TreeItem) => boolean
  /** Which drops are allowed. All, without it; never into a moved row or under one. */
  canDrop?: (move: TreeMove) => boolean
  /** A row's context menu: `ContextMenuItem`s. Return null for no menu. */
  menu?: (context: TreeMenuContext) => React.ReactNode
  /** `false` allows one selected row at most. */
  multiple?: boolean
  /** `false` leaves typed letters to the app's own shortcuts. */
  typeAhead?: boolean
  /** Shown in place of the rows when there are no items. Usually an EmptyState. */
  empty?: React.ReactNode
}

const sameIds = (a: readonly string[], b: readonly string[]) => {
  const set = new Set(b)
  return a.length === b.length && a.every((id) => set.has(id))
}

function Tree({
  ref,
  items,
  selected,
  onSelectedChange,
  collapsed,
  onCollapsedChange,
  onVisibleChange,
  onRename,
  onMove,
  canDrag,
  canDrop,
  menu,
  multiple = true,
  typeAhead = true,
  empty,
  className,
  onKeyDown,
  onFocus,
  onBlur,
  "aria-label": ariaLabel,
  "aria-labelledby": ariaLabelledBy,
  ...props
}: TreeProps) {
  const rows = React.useMemo(() => visibleRows(items, new Set(collapsed)), [items, collapsed])
  const selectedSet = React.useMemo(() => new Set(selected), [selected])
  const [focusId, setFocusId] = React.useState<string | undefined>(undefined)
  const [renaming, setRenaming] = React.useState<string | null>(null)

  const rootRef = React.useRef<HTMLDivElement>(null)
  const rowRefs = React.useRef(new Map<string, HTMLDivElement>())
  // Where a range starts, with the selection it belongs to: once the host selects something
  // else, the old anchor no longer counts.
  const anchorRef = React.useRef<{ id: string; ids: readonly string[] } | null>(null)
  const focusWithinRef = React.useRef(false)
  const focusIndexRef = React.useRef(0)
  const typedRef = React.useRef({ text: "", at: 0 })

  // With an eye on any row, the rows without keep its place, so the trailing text lines up.
  const eyes = rows.some((r) => r.item.visible !== undefined)

  const indexOf = (id: string | undefined) => rows.findIndex((r) => r.item.id === id)
  const firstSelected = rows.find((r) => selectedSet.has(r.item.id))?.item.id
  const focusInView = indexOf(focusId) !== -1
  // The one tab stop: the last focused row while it still fits the selection, else the
  // first selected row, else the first row.
  const tabStopId =
    focusInView && (selectedSet.has(focusId as string) || firstSelected === undefined)
      ? focusId
      : (firstSelected ?? (focusInView ? focusId : rows[0]?.item.id))

  const emit = (ids: string[], anchor: string) => {
    anchorRef.current = { id: anchor, ids }
    if (!sameIds(ids, selected)) onSelectedChange(ids)
  }
  const selectOne = (id: string) => emit([id], id)
  const selectRange = (to: string, add: boolean) => {
    const held = anchorRef.current
    const anchor =
      held && sameIds(held.ids, selected) && indexOf(held.id) !== -1
        ? held.id
        : (firstSelected ?? to)
    const range = rangeIds(rows, anchor, to)
    emit(add ? [...new Set([...selected, ...range])] : range, anchor)
  }
  const toggle = (id: string) =>
    emit(selectedSet.has(id) ? selected.filter((x) => x !== id) : [...selected, id], id)

  const focusRow = (id: string) => {
    setFocusId(id)
    rowRefs.current.get(id)?.focus()
  }

  const setOpen = (id: string, open: boolean) => {
    const rest = collapsed.filter((x) => x !== id)
    onCollapsedChange(open ? rest : [...rest, id])
  }

  const canRename = (item: TreeItem) => onRename !== undefined && item.renamable !== false
  const startRename = (id: string) => {
    const above = new Set(treeAncestors(items, id))
    if (collapsed.some((x) => above.has(x))) {
      onCollapsedChange(collapsed.filter((x) => !above.has(x)))
    }
    setFocusId(id)
    setRenaming(id)
  }
  const endRename = (id: string, name: string | null, refocus: boolean) => {
    setRenaming(null)
    const item = rows[indexOf(id)]?.item
    const next = name?.trim()
    if (item && next && next !== item.label) onRename?.(id, next)
    if (refocus) focusRow(id)
  }

  React.useImperativeHandle(ref, () => ({
    rename: (id) => {
      const path = [...treeAncestors(items, id), id]
      let list: readonly TreeItem[] = items
      let item: TreeItem | undefined
      for (const step of path) {
        item = list.find((x) => x.id === step)
        list = item?.children ?? []
      }
      if (item && canRename(item)) startRename(id)
    },
    focus: (id) => {
      const target = id ?? tabStopId
      if (target !== undefined) focusRow(target)
    },
  }))

  const { drag, onPointerDown } = useTreeDrag({
    rowsRef: rootRef,
    items,
    rows,
    selected,
    canDrag,
    canDrop,
    onMove,
    open: (id) => {
      if (collapsed.includes(id)) setOpen(id, true)
    },
    pad: PAD,
    indent: INDENT,
    rowHeight: ROW_HEIGHT,
  })

  // The focused row can go: deleted, or folded away by a click on an arrow. Keep the keyboard
  // in the tree, on the nearest ancestor still shown, else on the row now in its place.
  React.useLayoutEffect(() => {
    if (focusInView) {
      focusIndexRef.current = indexOf(focusId)
      return
    }
    if (renaming !== null && indexOf(renaming) === -1) setRenaming(null)
    const active = document.activeElement
    if (!focusWithinRef.current || (active && active !== document.body)) return
    const above = focusId === undefined ? [] : treeAncestors(items, focusId)
    const next =
      above.reverse().find((id) => indexOf(id) !== -1) ??
      rows[Math.min(focusIndexRef.current, rows.length - 1)]?.item.id
    if (next !== undefined) focusRow(next)
  })

  // A selection made elsewhere (a viewport) scrolls into view.
  React.useEffect(() => {
    if (rootRef.current?.contains(document.activeElement)) return
    const id = selected[0]
    if (id !== undefined) rowRefs.current.get(id)?.scrollIntoView?.({ block: "nearest" })
  }, [selected])

  const findByTyping = (key: string, from: number) => {
    const typed = typedRef.current
    const now = Date.now()
    const text = (now - typed.at > TYPE_AHEAD_MS ? "" : typed.text) + key.toLowerCase()
    typedRef.current = { text, at: now }
    // One letter, also repeated, steps to the next match; more letters refine where it is.
    const repeated = [...text].every((c) => c === text[0])
    const needle = repeated ? (text[0] as string) : text
    const start = repeated ? from + 1 : from
    return rows
      .map((_, i) => rows[(start + i) % rows.length] as TreeRow)
      .find((r) => r.item.label.toLowerCase().startsWith(needle))
  }

  const handleKeyDown = (event: React.KeyboardEvent<HTMLDivElement>) => {
    onKeyDown?.(event)
    if (event.defaultPrevented || event.metaKey || event.ctrlKey || event.altKey) return
    // Only keys from a row itself: not from the rename field, nor from a menu in a portal.
    const index = rows.findIndex((r) => rowRefs.current.get(r.item.id) === event.target)
    const row = rows[index]
    if (!row) return
    const { id } = row.item
    const extend = multiple && event.shiftKey

    const go = (to: number) => {
      const next = rows[Math.max(0, Math.min(to, rows.length - 1))]?.item.id
      if (next === undefined) return
      focusRow(next)
      if (extend) selectRange(next, false)
      else selectOne(next)
    }

    switch (event.key) {
      case "ArrowDown":
      case "ArrowUp": {
        const step = event.key === "ArrowDown" ? 1 : -1
        // Shift from an unselected focus still counts this row in the range.
        if (extend && !anchorRef.current) anchorRef.current = { id, ids: selected }
        go(index + step)
        break
      }
      case "Home":
        go(0)
        break
      case "End":
        go(rows.length - 1)
        break
      case "ArrowRight":
        if (!row.hasChildren) break
        if (!row.expanded) setOpen(id, true)
        else go(index + 1)
        break
      case "ArrowLeft":
        if (row.expanded) setOpen(id, false)
        else if (row.parentId !== undefined) go(indexOf(row.parentId))
        break
      case "Enter":
      case "F2":
        if (canRename(row.item)) startRename(id)
        else if (!selectedSet.has(id)) selectOne(id)
        break
      default: {
        const typing = Date.now() - typedRef.current.at <= TYPE_AHEAD_MS && typedRef.current.text
        if (event.key === " " && !typing) {
          if (selectedSet.has(id)) return
          selectOne(id)
          break
        }
        if (!typeAhead || event.key.length !== 1) return
        const match = findByTyping(event.key, index)
        if (!match) return
        go(indexOf(match.item.id))
      }
    }
    event.preventDefault()
  }

  const handleClick = (id: string, event: React.MouseEvent) => {
    focusRow(id)
    if (multiple && event.shiftKey) selectRange(id, event.metaKey || event.ctrlKey)
    else if (multiple && (event.metaKey || event.ctrlKey)) toggle(id)
    else selectOne(id)
  }

  return (
    <div data-slot="tree" className={cn("flex flex-col", className)} {...props}>
      {rows.length === 0 ? (
        empty
      ) : (
        <div
          ref={rootRef}
          role="tree"
          aria-label={ariaLabel}
          aria-labelledby={ariaLabelledBy}
          aria-multiselectable={multiple}
          data-slot="tree-rows"
          className="flex flex-col"
          onKeyDown={handleKeyDown}
          onPointerDown={onMove ? onPointerDown : undefined}
          onFocus={(event) => {
            onFocus?.(event)
            focusWithinRef.current = true
          }}
          onBlur={(event) => {
            onBlur?.(event)
            const to = event.relatedTarget as Element | null
            if (to && !event.currentTarget.contains(to) && !to.closest("[role=menu]")) {
              focusWithinRef.current = false
            }
          }}
        >
          {rows.map((row) => {
            const { id } = row.item
            const isSelected = selectedSet.has(id)
            return (
              <Row
                key={id}
                row={row}
                eyeColumn={eyes}
                selected={isSelected}
                dragging={drag !== null}
                dragged={drag?.ids.has(id) ?? false}
                drop={drag?.target?.rowId === id ? drag.target : undefined}
                refusing={drag?.target?.refused ?? false}
                tabStop={tabStopId === id}
                renaming={renaming === id}
                rowRef={(element) => {
                  if (element) rowRefs.current.set(id, element)
                  else rowRefs.current.delete(id)
                }}
                onClick={(event) => handleClick(id, event)}
                onContextMenu={() => {
                  focusRow(id)
                  if (!isSelected) selectOne(id)
                }}
                onFocus={() => setFocusId(id)}
                onToggleOpen={() => setOpen(id, !row.expanded)}
                onVisibleChange={onVisibleChange}
                onStartRename={canRename(row.item) ? () => startRename(id) : undefined}
                onEndRename={(name, refocus) => endRename(id, name, refocus)}
                menu={menu}
                menuIds={isSelected ? selected : [id]}
              />
            )
          })}
        </div>
      )}
    </div>
  )
}

interface RowProps {
  row: TreeRow
  eyeColumn: boolean
  selected: boolean
  /** A drag is running, and `dragged` when this row is part of it. */
  dragging: boolean
  dragged: boolean
  drop: DropTarget | undefined
  refusing: boolean
  tabStop: boolean
  renaming: boolean
  rowRef: React.RefCallback<HTMLDivElement>
  onClick: (event: React.MouseEvent) => void
  onContextMenu: () => void
  onFocus: () => void
  onToggleOpen: () => void
  onVisibleChange: TreeProps["onVisibleChange"]
  onStartRename: (() => void) | undefined
  onEndRename: (name: string | null, refocus: boolean) => void
  menu: TreeProps["menu"]
  menuIds: readonly string[]
}

// The arrow and the eye act on their own: they don't select, rename or take the focus.
const ownClick = {
  tabIndex: -1,
  onMouseDown: (event: React.MouseEvent) => event.preventDefault(),
  onDoubleClick: (event: React.MouseEvent) => event.stopPropagation(),
}

function Row({
  row,
  eyeColumn,
  selected,
  dragging,
  dragged,
  drop,
  refusing,
  tabStop,
  renaming,
  rowRef,
  onClick,
  onContextMenu,
  onFocus,
  onToggleOpen,
  onVisibleChange,
  onStartRename,
  onEndRename,
  menu,
  menuIds,
}: RowProps) {
  const { item, level, hasChildren, expanded, dimmed } = row
  const labelId = React.useId()
  const detailId = React.useId()
  // Rename picked in the menu waits for the menu to close, so the menu can't take the focus back.
  const renameNextRef = React.useRef(false)
  const dim = dimmed && "opacity-50"

  const element = (
    // biome-ignore lint/a11y/useKeyWithClickEvents: the tree handles the keys for all its rows
    <div
      ref={rowRef}
      role="treeitem"
      data-slot="tree-row"
      data-tree-id={item.id}
      data-selected={selected ? "" : undefined}
      data-dimmed={dimmed ? "" : undefined}
      data-dragged={dragged ? "" : undefined}
      data-drop={drop?.position}
      data-drop-refused={drop?.refused ? "" : undefined}
      aria-labelledby={item.detail == null ? labelId : `${labelId} ${detailId}`}
      aria-description={dimmed ? "Hidden" : undefined}
      aria-level={level + 1}
      aria-posinset={row.position}
      aria-setsize={row.siblings}
      aria-selected={selected}
      aria-expanded={hasChildren ? expanded : undefined}
      tabIndex={tabStop ? 0 : -1}
      title={item.title}
      style={{ paddingLeft: PAD + level * INDENT, height: ROW_HEIGHT }}
      className={cn(
        "selectable group relative flex shrink-0 cursor-default items-center gap-1.5 rounded-sm pr-1 text-sm outline-none select-none focus-visible:ring-2 focus-visible:ring-ring/50 focus-visible:ring-inset",
        !selected && !dragging && "hover:bg-sidebar-accent/50",
        dragging && (refusing ? "cursor-not-allowed" : "cursor-grabbing"),
        // Not the row itself: the drop line it may carry stays at full strength.
        dragged && "[&>*:not([data-slot=tree-drop-line])]:opacity-50",
        drop?.position === "inside" &&
          (drop.refused
            ? "ring-2 ring-destructive ring-inset"
            : "bg-sidebar-accent ring-2 ring-ring ring-inset"),
      )}
      onClick={onClick}
      onDoubleClick={(event) => {
        if (!event.metaKey && !event.ctrlKey && !event.shiftKey) onStartRename?.()
      }}
      onContextMenu={onContextMenu}
      onFocus={(event) => {
        if (event.target === event.currentTarget) onFocus()
      }}
    >
      {level > 0 ? <Guides row={row} /> : null}
      {drop && drop.position !== "inside" ? <DropLine drop={drop} /> : null}
      {hasChildren ? (
        <button
          {...ownClick}
          type="button"
          aria-hidden
          data-slot="tree-fold"
          className="grid size-4 shrink-0 place-items-center text-muted-foreground"
          onClick={(event) => {
            event.stopPropagation()
            onToggleOpen()
          }}
        >
          {expanded ? <CaretDownIcon className="size-3" /> : <CaretRightIcon className="size-3" />}
        </button>
      ) : (
        <span className="size-4 shrink-0" />
      )}
      {item.icon ? (
        <span aria-hidden className={cn("shrink-0 text-muted-foreground [&_svg]:size-4", dim)}>
          {item.icon}
        </span>
      ) : null}
      {renaming ? (
        <RenameField name={item.label} onDone={onEndRename} />
      ) : (
        <span id={labelId} className={cn("min-w-0 flex-1 truncate", dim)}>
          {item.label}
        </span>
      )}
      {item.detail == null ? null : (
        <span
          id={detailId}
          className={cn("shrink-0 text-xs text-muted-foreground tabular-nums", dim)}
        >
          {item.detail}
        </span>
      )}
      {item.visible === undefined ? (
        eyeColumn && <span className="size-6 shrink-0" />
      ) : (
        <button
          {...ownClick}
          type="button"
          aria-label={`${item.visible ? "Hide" : "Show"} ${item.label}`}
          data-slot="tree-eye"
          disabled={!onVisibleChange}
          className={cn(
            "grid size-6 shrink-0 place-items-center rounded-sm text-muted-foreground hover:text-foreground",
            item.visible && "opacity-0 group-hover:opacity-100 group-focus-visible:opacity-100",
          )}
          onClick={(event) => {
            event.stopPropagation()
            onVisibleChange?.(item.id, !item.visible)
          }}
        >
          {item.visible ? <EyeIcon className="size-3.5" /> : <EyeSlashIcon className="size-3.5" />}
        </button>
      )}
    </div>
  )

  // Base UI asks where the focus goes as the menu closes. With a rename waiting, the answer is
  // nowhere, and the field opens then.
  const finalFocus = () => {
    if (!renameNextRef.current) return true
    renameNextRef.current = false
    onStartRename?.()
    return false
  }

  if (!menu) return element
  const content = menu({
    item,
    ids: menuIds,
    rename: onStartRename
      ? () => {
          renameNextRef.current = true
        }
      : undefined,
  })
  return (
    <ContextMenu>
      <ContextMenuTrigger render={element} />
      {content == null || content === false ? null : (
        <ContextMenuContent finalFocus={finalFocus}>{content}</ContextMenuContent>
      )}
    </ContextMenu>
  )
}

/** Where the dragged rows would go between two rows, indented to the level they would have. */
function DropLine({ drop }: { drop: DropTarget }) {
  return (
    <span
      aria-hidden
      data-slot="tree-drop-line"
      data-level={drop.level}
      className={cn(
        "pointer-events-none absolute right-1 z-10 h-0.5 rounded-full",
        drop.position === "before" ? "-top-px" : "-bottom-px",
        drop.refused ? "bg-destructive" : "bg-ring",
      )}
      style={{ left: PAD + drop.level * INDENT }}
    />
  )
}

/** The lines from a parent's arrow to its children, with an elbow into this row. */
function Guides({ row }: { row: TreeRow }) {
  const { level, guides, hasChildren } = row
  // The arrow column of a row's parent at `depth`: the centre of that parent's arrow.
  const column = (depth: number) => PAD + 8 + (depth - 1) * INDENT
  const stroke = "pointer-events-none absolute box-border border-sidebar-border"
  const last = row.position === row.siblings
  // Into the arrow where there is one, else on to the icon.
  const reach = PAD + level * INDENT + (hasChildren ? 2 : 20) - column(level)
  return (
    <span aria-hidden data-slot="tree-guides">
      {guides.map((runsOn, i) =>
        runsOn ? (
          <span
            // biome-ignore lint/suspicious/noArrayIndexKey: one per depth, the index is the depth
            key={i}
            className={cn(stroke, "inset-y-0 border-l")}
            style={{ left: column(i + 1) }}
          />
        ) : null,
      )}
      <span
        className={cn(stroke, "top-0 border-l", last && "rounded-bl-[3px] border-b")}
        style={{
          left: column(level),
          width: last ? reach : 1,
          height: last ? ROW_HEIGHT / 2 + 0.5 : ROW_HEIGHT,
        }}
      />
      {last ? null : (
        <span
          className={cn(stroke, "border-t")}
          style={{ left: column(level), top: ROW_HEIGHT / 2 - 0.5, width: reach, height: 1 }}
        />
      )}
    </span>
  )
}

function RenameField({
  name,
  onDone,
}: {
  name: string
  onDone: (name: string | null, refocus: boolean) => void
}) {
  // Enter and Escape unmount the field, which can blur it: the first end counts.
  const doneRef = React.useRef(false)
  const end = (value: string | null, refocus: boolean) => {
    if (doneRef.current) return
    doneRef.current = true
    onDone(value, refocus)
  }
  const start = React.useCallback((input: HTMLInputElement | null) => {
    input?.focus()
    input?.select()
  }, [])
  const stop = (event: React.SyntheticEvent) => event.stopPropagation()
  return (
    <input
      ref={start}
      defaultValue={name}
      aria-label="Name"
      className="min-w-0 flex-1 rounded-sm bg-background px-1 ring-1 ring-ring outline-none select-text"
      onClick={stop}
      onDoubleClick={stop}
      // The field keeps its own text menu, not the row's.
      onContextMenu={stop}
      onKeyUp={stop}
      onKeyDown={(event) => {
        event.stopPropagation()
        // Enter that ends an input-method composition isn't the end of the name.
        if (event.nativeEvent.isComposing) return
        if (event.key === "Enter") {
          event.preventDefault()
          end(event.currentTarget.value, true)
        } else if (event.key === "Escape") {
          event.preventDefault()
          end(null, true)
        }
      }}
      onBlur={(event) => end(event.currentTarget.value, false)}
    />
  )
}

export type { TreeHandle, TreeItem, TreeMenuContext, TreeMove, TreeProps }
export { Tree, treeAncestors }
