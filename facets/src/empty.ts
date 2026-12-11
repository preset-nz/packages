import type { FieldDef } from "./types"

/**
 * Whether a value is empty: null or undefined, `""`, a number that isn't finite, or an array
 * whose every element is empty (`[]` too). The renderers draw an em dash for exactly these, and
 * `hideEmpty` hides them. `false` and `0` are values. An array with one filled element is not
 * empty, so a mixed multi-selection a host reads as a list stays visible.
 */
export function isEmptyValue(value: unknown): boolean {
  if (value == null || value === "") return true
  if (typeof value === "number") return !Number.isFinite(value)
  if (Array.isArray(value)) return value.every(isEmptyValue)
  return false
}

/** A number or slider's value as a number, `NaN` when it holds none. */
export function numberOf(value: unknown): number {
  if (typeof value === "number") return value
  return value != null && value !== "" ? Number(value) : Number.NaN
}

/**
 * Whether a field holds nothing to show, by its kind: a number or slider by its number
 * (`"abc"` is empty), the legacy file `{ name }` by its name, everything else by `isEmptyValue`.
 * Display-only fields hold no value and are never empty.
 */
export function isEmptyField(field: FieldDef, value: unknown): boolean {
  if (!("path" in field) || field.path === undefined) return false
  if ((field.kind === "number" || field.kind === "slider") && !Array.isArray(value))
    return !Number.isFinite(numberOf(value))
  if (
    field.kind === "file" &&
    value != null &&
    typeof value === "object" &&
    !Array.isArray(value)
  ) {
    return isEmptyValue((value as { name?: unknown }).name)
  }
  return isEmptyValue(value)
}
