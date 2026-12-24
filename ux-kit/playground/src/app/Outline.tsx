import { EmptyState, SidePanelContent, Tree, type TreeItem } from "@preset.nz/ux-kit"
import { useState } from "react"

import { docInfo } from "../documents"
import { opKind } from "../documents/ops"
import type { Row } from "../rhizome"
import type { Selection } from "../selection"

/**
 * The rhizome tree as an outline: one row per document, under Card its layers, under Ops its stack.
 * Selecting a document opens it; selecting a layer opens Card and selects the layer. The document
 * row is selected while no item inside it is.
 */
export function Outline({
  docs,
  layers,
  ops,
  openId,
  selection,
  onOpen,
  onSelectLayer,
  onSelectOp,
}: {
  docs: Row[]
  layers: Row[]
  ops: Row[]
  openId: string | null
  selection: Selection
  onOpen: (id: string) => void
  onSelectLayer: (docId: string, layerId: string) => void
  onSelectOp: (docId: string, opId: string) => void
}) {
  const [collapsed, setCollapsed] = useState<string[]>([])

  const items: TreeItem[] = docs.map((d) => {
    const info = docInfo(d.type)
    return {
      id: d.id,
      label: info?.label ?? d.name,
      icon: info && <info.Icon weight={d.id === openId ? "fill" : "regular"} />,
      children:
        d.type === "ops"
          ? ops.map((o) => ({ id: o.id, label: opKind(o.type)?.label ?? o.name }))
          : d.type === "card"
            ? layers.map((l) => ({ id: l.id, label: String(l.values?.name ?? l.name) }))
            : undefined,
    }
  })

  const itemId = selection.kind === "op" || selection.kind === "layer" ? selection.id : null
  const selectedId = itemId ?? (selection.kind === "none" ? openId : null)

  const select = (id: string | undefined) => {
    if (id === undefined) return
    if (docs.some((d) => d.id === id)) return onOpen(id)
    const card = docs.find((d) => d.type === "card")
    if (card && layers.some((l) => l.id === id)) return onSelectLayer(card.id, id)
    const stack = docs.find((d) => d.type === "ops")
    if (stack && ops.some((o) => o.id === id)) onSelectOp(stack.id, id)
  }

  return (
    <SidePanelContent className="p-1">
      <Tree
        aria-label="Documents"
        items={items}
        selected={selectedId === null ? [] : [selectedId]}
        onSelectedChange={(ids) => select(ids[0])}
        collapsed={collapsed}
        onCollapsedChange={setCollapsed}
        multiple={false}
        empty={<EmptyState title="No documents" description="The tree has none." className="p-4" />}
      />
    </SidePanelContent>
  )
}
