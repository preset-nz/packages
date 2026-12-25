import { createContext, useContext } from "react"
import type { FieldDef, LabelLayout } from "./types"

/**
 * The panel's label layout, for the built-in renderers. Context rather than a renderer prop, so
 * custom renderers need no change; one that wants to follow the layout may read it with
 * `useLabelLayout()`. Outside a `PropertyPanel` it is `"auto"`.
 */
export const LabelLayoutContext = createContext<LabelLayout>("auto")
export const useLabelLayout = () => useContext(LabelLayoutContext)

/** The CSS variable that holds the label column's width in `"column"` layout. Set on the panel root. */
export const LABEL_WIDTH_VAR = "--facets-label-w"

/**
 * The grid every `"column"` row sits on: the label, then the control. Written out, variable name
 * and all: Tailwind reads the source as text, so a class built from a value gets no rule.
 * The row has the labels' font size because the column's width is in `ch`, which is measured here.
 */
export const COLUMN_ROW =
  "grid min-h-8 grid-cols-[var(--facets-label-w)_minmax(0,1fr)] items-center gap-x-3 text-[11px]"

/** A field's help in `"column"` layout: the same columns, the text under the control. */
export const HELP_ROW = "grid grid-cols-[var(--facets-label-w)_minmax(0,1fr)] gap-x-3 text-[11px]"

/**
 * One width for every number field in a panel, whatever its label: the box is this wide in a label
 * column or under a label, and `NUMBER_WIDTH_INSIDE` when the label sits inside it (the default
 * layout, where it lines the boxes up on the right edge).
 */
export const NUMBER_WIDTH = "w-28"
export const NUMBER_WIDTH_INSIDE = "w-44 ml-auto"

/**
 * One width for the whole panel: the longest label among the fields the view draws, in `ch`,
 * at least 8. Past 16 it takes at most 35% of the row, so a long label shows in full in a wide
 * panel (a settings window) and doesn't squeeze every control in a narrow one. What still
 * doesn't fit truncates, with its full text as a tooltip.
 */
export function labelColumnWidth(fields: FieldDef[]): string {
  const longest = fields.reduce(
    (n, f) =>
      f.kind === "separator" || f.kind === "label" ? n : Math.max(n, (f.label ?? f.id).length),
    0,
  )
  return longest > 16 ? `clamp(16ch, 35%, ${longest}ch)` : `${Math.max(8, longest)}ch`
}
