import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from "@preset.nz/ux-kit"
import { OTHER, serverFromPick, serverShown } from "./modelPick.ts"
import type { KnownServer } from "./types.ts"

/**
 * The server: one item per server the crate knows, plus Other…. A saved URL no
 * known server has selects Other…. The list comes from Rust.
 */
export function ServerSelect({
  id,
  servers,
  baseUrl,
  other,
  disabled,
  onPick,
}: {
  id?: string
  servers: KnownServer[]
  baseUrl: string
  /** Other… was picked: it shows even while the saved URL is a known one. */
  other: boolean
  disabled?: boolean
  onPick: (pick: { save: string } | { other: true }) => void
}) {
  const items: Record<string, string> = {
    ...Object.fromEntries(servers.map((k) => [k.baseUrl, `${k.name} (${k.address})`])),
    [OTHER]: "Other…",
  }
  const shown = other
    ? OTHER
    : serverShown(
        baseUrl,
        servers.map((k) => k.baseUrl),
      )
  return (
    <Select
      items={items}
      value={shown}
      disabled={disabled || servers.length === 0}
      onValueChange={(v) => {
        const pick = serverFromPick(v, shown)
        if (pick) onPick(pick)
      }}
    >
      <SelectTrigger id={id} size="sm" className="w-full text-xs">
        <SelectValue />
      </SelectTrigger>
      <SelectContent>
        {Object.entries(items).map(([v, l]) => (
          <SelectItem key={v} value={v} className="text-xs">
            {l}
          </SelectItem>
        ))}
      </SelectContent>
    </Select>
  )
}
