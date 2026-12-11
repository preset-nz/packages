import { cleanup, render, screen } from "@testing-library/react"
import { afterEach, beforeAll, describe, expect, it } from "vitest"
import {
  type FieldDef,
  isEmptyField,
  isEmptyValue,
  PropertyPanel,
  type PropertySchema,
  registerBuiltinRenderers,
  registerScope,
} from "../../src"

beforeAll(registerBuiltinRenderers)
afterEach(cleanup)

describe("isEmptyValue", () => {
  it("is empty for null, undefined, empty string, empty array and non-finite numbers", () => {
    for (const v of [null, undefined, "", [], [null, ""], Number.NaN, Number.POSITIVE_INFINITY]) {
      expect(isEmptyValue(v)).toBe(true)
    }
  })

  it("holds a value for zero, false, text, a filled array and a mixed array", () => {
    for (const v of [0, false, "a", " ", [0], [null, 3], { a: 1 }]) {
      expect(isEmptyValue(v)).toBe(false)
    }
  })
})

describe("isEmptyField, per kind", () => {
  const f = (kind: string): FieldDef => ({ kind, id: kind, path: kind }) as FieldDef
  const cases: Array<[string, unknown, boolean]> = [
    ["text", "", true],
    ["text", "hi", false],
    ["textarea", null, true],
    ["textarea", "line", false],
    ["number", Number.NaN, true],
    ["number", undefined, true],
    ["number", "abc", true],
    ["number", 0, false],
    ["slider", null, true],
    ["slider", 0, false],
    ["select", "", true],
    ["select", "a", false],
    ["color", null, true],
    ["color", "#fff", false],
    ["checkbox", null, true],
    ["checkbox", false, false],
    ["file", null, true],
    ["file", "", true],
    ["file", "a.png", false],
    ["file", { name: "" }, true],
    ["file", { name: "a.png" }, false],
    ["vector", [], true],
    ["vector", [null, null], true],
    ["vector", [0, 0], false],
    ["custom-kind", [], true],
    ["custom-kind", "x", false],
  ]
  it.each(cases)("%s with %j is empty: %s", (kind, value, empty) => {
    expect(isEmptyField(f(kind), value)).toBe(empty)
  })

  it("never calls a display-only field empty", () => {
    expect(isEmptyField({ kind: "label", id: "l", label: "Note" }, undefined)).toBe(false)
    expect(isEmptyField({ kind: "separator", id: "s" }, undefined)).toBe(false)
  })
})

const SCHEMA: PropertySchema = {
  version: 1,
  groups: [
    {
      id: "one",
      title: "Filled group",
      rows: [
        { kind: "text", id: "name", path: "name", label: "Name" },
        { kind: "text", id: "note", path: "note", label: "Note" },
      ],
    },
    {
      id: "two",
      title: "Empty group",
      rows: [
        { kind: "text", id: "caption", path: "caption", label: "Caption" },
        [{ kind: "number", id: "w", path: "w", label: "Width" }],
        { kind: "label", id: "hint", label: "A hint" },
      ],
    },
    {
      id: "three",
      title: "Notes only",
      rows: [{ kind: "label", id: "only", label: "Only a label" }],
    },
  ],
}

let n = 0
function draw(
  values: Record<string, unknown>,
  props: Partial<React.ComponentProps<typeof PropertyPanel>> = {},
  write?: () => void,
  schema = SCHEMA,
) {
  const key = `hide-${n++}`
  registerScope(key, { schema, read: () => values, write })
  return render(<PropertyPanel scopeKey={key} selection={{}} ctx={null} {...props} />)
}
const shown = (text: string) => screen.queryByText(text) !== null

describe("hideEmpty", () => {
  const values = { name: "Rock", note: "", caption: null, w: Number.NaN }

  it("changes nothing when it is off", () => {
    draw(values, { readOnly: true })
    expect(shown("Note")).toBe(true)
    expect(shown("Empty group")).toBe(true)
  })

  it("hides empty rows of a read-only panel and keeps the filled ones", () => {
    draw(values, { readOnly: true, hideEmpty: true })
    expect(shown("Name")).toBe(true)
    expect(shown("Note")).toBe(false)
    expect(shown("Caption")).toBe(false)
    expect(shown("Width")).toBe(false)
  })

  it("hides a group whose valued rows are all hidden, header and label included", () => {
    draw(values, { readOnly: true, hideEmpty: true })
    expect(shown("Filled group")).toBe(true)
    expect(shown("Empty group")).toBe(false)
    expect(shown("A hint")).toBe(false)
  })

  it("leaves a group of only labels alone", () => {
    draw(values, { readOnly: true, hideEmpty: true })
    expect(shown("Notes only")).toBe(true)
    expect(shown("Only a label")).toBe(true)
  })

  it("keeps a mixed multi-selection row: some have a value, some don't", () => {
    draw({ ...values, note: ["a", null], w: [1, Number.NaN] }, { readOnly: true, hideEmpty: true })
    expect(shown("Note")).toBe(true)
    expect(shown("Width")).toBe(true)
    expect(shown("Empty group")).toBe(true)
  })

  it("keeps an empty row that has a zero or false value", () => {
    draw({ ...values, w: 0 }, { readOnly: true, hideEmpty: true })
    expect(shown("Width")).toBe(true)
  })

  it("hides in a scope with no write, as it is read-only", () => {
    draw(values, { hideEmpty: true })
    expect(shown("Note")).toBe(false)
  })

  it("shows empty rows when the panel is editable, so they can be filled in", () => {
    draw(values, { hideEmpty: true }, () => {})
    expect(shown("Note")).toBe(true)
    expect(screen.getAllByRole("textbox").length).toBeGreaterThan(1)
    expect(shown("Empty group")).toBe(true)
  })

  it("per field: in a writable scope hides an empty readOnly field and shows an empty editable one", () => {
    const mixed: PropertySchema = {
      version: 1,
      groups: [
        {
          id: "g",
          title: "G",
          rows: [
            { kind: "text", id: "make", path: "make", label: "Make", readOnly: true },
            { kind: "text", id: "desc", path: "desc", label: "Description" },
            { kind: "text", id: "lens", path: "lens", label: "Lens", readOnly: true },
          ],
        },
      ],
    }
    draw({ make: "", desc: "", lens: "50mm" }, { hideEmpty: true }, () => {}, mixed)
    expect(shown("Make")).toBe(false)
    expect(shown("Description")).toBe(true)
    expect(screen.getAllByRole("textbox")).toHaveLength(1)
    expect(shown("50mm")).toBe(true)
  })

  it("drops a page whose groups are all hidden, and the tab row with the last other page", () => {
    const paged: PropertySchema = {
      version: 1,
      pages: [
        { id: "a", label: "Alpha" },
        { id: "b", label: "Beta" },
      ],
      groups: [
        {
          id: "ga",
          title: "GA",
          page: "a",
          rows: [{ kind: "text", id: "name", path: "name", label: "Name" }],
        },
        {
          id: "gb",
          title: "GB",
          page: "b",
          rows: [{ kind: "text", id: "note", path: "note", label: "Note" }],
        },
      ],
    }
    draw(values, { readOnly: true, hideEmpty: true }, undefined, paged)
    // One page left is no tab row, like an unpaged schema.
    expect(screen.queryAllByRole("tab")).toEqual([])
    expect(shown("Name")).toBe(true)
  })

  it("hides the Advanced row when its groups are hidden", () => {
    const withAdvanced: PropertySchema = {
      version: 1,
      groups: [
        SCHEMA.groups[0],
        {
          id: "adv",
          title: "Adv",
          advanced: true,
          rows: [{ kind: "text", id: "note", path: "note", label: "Note" }],
        },
      ],
    }
    draw(values, { readOnly: true, hideEmpty: true }, undefined, withAdvanced)
    expect(screen.queryByRole("button", { name: /^Advanced/ })).toBeNull()
  })
})
