import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from "@preset.nz/ux-kit"
import { AUTO, modelFromPick } from "./modelPick.ts"
import type { ModelEntry } from "./types.ts"

/**
 * A model, from a server's list. It knows nothing of which list it shows, so
 * an app mounts it again for another (a search model from the embedding
 * models). A model that isn't loaded can be picked, but a reply asks the
 * server only for a loaded one and says so otherwise: LM Studio would load a
 * named model, 20 GB or more, behind your back.
 */
export function ModelSelect({
  id,
  models,
  value,
  onPick,
}: {
  id?: string
  models: ModelEntry[]
  value: string
  onPick: (model: string) => void
}) {
  const label = (m: ModelEntry) => (m.loaded === false ? `${m.id} (not loaded)` : m.id)
  const items: Record<string, string> = {
    [AUTO]: "Whatever is loaded",
    ...Object.fromEntries(models.map((m) => [m.id, label(m)])),
  }
  const current = value.trim() === "" || value.trim().toLowerCase() === AUTO ? AUTO : value
  // A saved model the server no longer lists still shows, rather than a blank.
  if (!(current in items)) items[current] = `${current} (not listed)`
  return (
    <Select
      items={items}
      value={current}
      onValueChange={(v) => {
        const next = modelFromPick(v, value)
        if (next !== null) onPick(next)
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
