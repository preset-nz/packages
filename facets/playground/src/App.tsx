import { ArrowCounterClockwiseIcon } from "@phosphor-icons/react"
import type { ReactCodeMirrorRef } from "@uiw/react-codemirror"
import {
  Component,
  type CSSProperties,
  type ReactNode,
  useEffect,
  useMemo,
  useRef,
  useState,
  useSyncExternalStore,
} from "react"
import { Checkbox } from "@/components/ui/checkbox"
import { Label } from "@/components/ui/label"
import {
  Select,
  SelectContent,
  SelectItem,
  SelectTrigger,
  SelectValue,
} from "@/components/ui/select"
import { cn } from "@/lib/utils"
import {
  type CheckboxFieldDef,
  getFieldRenderer,
  type PanelView,
  type PromoteView,
  PropertyPanel,
  type PropertySchema,
  promotedFields,
  registerScope,
} from "../../src"
import {
  CATALOGUE,
  DISABLED_WHEN_DOC,
  type Doc,
  GROUP_DOC,
  type KindEntry,
  PROMOTE_DOC,
} from "./catalogue"
import { cursorTarget, describeTarget, idOffset } from "./cursor"
import { DEFAULT_STARTER, pretty, STARTERS, type Starter } from "./defaults"
import { FACETS } from "./facets-version"
import { JsonPane } from "./json-pane"
import { fieldKeys, parseSchema, parseValues, schemaFields } from "./parse"
import { ResizeHandle, SplitHandle, useColumnWidths, useHelpSplit } from "./resize"
import { load, save } from "./storage"
import { schemaWarnings } from "./validate"

// One stable scope key. Its registration is replaced whenever the schema
// changes; `read` hands the panel the values object as the selection.
const SCOPE = "playground"

interface LogEntry {
  n: number
  path: string
  value: unknown
}

export function App() {
  const initial = useMemo(load, [])
  const [schemaText, setSchemaText] = useState(initial.schemaText ?? pretty(DEFAULT_STARTER.schema))
  const [valueText, setValueText] = useState(initial.valueText ?? pretty(DEFAULT_STARTER.values))
  const [readOnly, setReadOnly] = useState(initial.readOnly ?? false)
  const [hideEmpty, setHideEmpty] = useState(false)
  // The toggle picks inspector or card; folding is a click on the
  // inspector's title bar. An older save may hold "collapsed".
  const [view, setView] = useState<TopView>(initial.view === "card" ? "card" : "inspector")
  const [folded, setFolded] = useState(initial.folded ?? false)
  const [starter, setStarter] = useState(initial.starter ?? DEFAULT_STARTER.id)
  // The preview's open page, held here so a palette click lands on it.
  const [page, setPage] = useState<string>()
  const [showLog, setShowLog] = useState(false)
  const [log, setLog] = useState<LogEntry[]>([])
  const [hovered, setHovered] = useState<Doc | null>(null)
  const dark = usePrefersDark()
  const cols = useColumnWidths()
  const help = useHelpSplit()
  const palette = useRef<HTMLElement>(null)

  // While either pane holds invalid JSON, keep showing the last good version.
  const schemaParse = useMemo(() => parseSchema(schemaText), [schemaText])
  const valueParse = useMemo(() => parseValues(valueText), [valueText])
  const warnings = useMemo(() => {
    try {
      return schemaWarnings(JSON.parse(schemaText))
    } catch {
      return [] // invalid JSON: the parse error is already shown
    }
  }, [schemaText])
  const lastSchema = useLastGood(schemaParse, DEFAULT_STARTER.schema)
  const lastValues = useLastGood(valueParse, DEFAULT_STARTER.values)

  const [caret, setCaret] = useState(-1)
  const schemaEditor = useRef<ReactCodeMirrorRef>(null)
  const pendingFocus = useRef<string | null>(null)
  // biome-ignore lint/correctness/useExhaustiveDependencies: schemaText is the trigger; the effect reads the editor view and a ref
  useEffect(() => {
    const id = pendingFocus.current
    const view = schemaEditor.current?.view
    if (!id || !view) return
    pendingFocus.current = null
    const offset = idOffset(view.state.doc.toString(), id)
    if (offset < 0) return
    view.dispatch({ selection: { anchor: offset }, scrollIntoView: true })
    view.focus()
  }, [schemaText])

  const valuesRef = useRef(lastValues)
  valuesRef.current = lastValues
  const logCount = useRef(0)
  // "Changed" here is a value that differs from the chosen starter's, so a
  // tab or a closed fold hiding one shows its mark.
  const starterRef = useRef(starter)
  starterRef.current = starter

  useMemo(
    () =>
      registerScope<Record<string, unknown>, Record<string, unknown>>(SCOPE, {
        schema: lastSchema,
        read: (selection) => selection,
        changed: (selection) => {
          const base = (STARTERS.find((st) => st.id === starterRef.current) ?? DEFAULT_STARTER)
            .values
          const differs = (k: string) => JSON.stringify(selection[k]) !== JSON.stringify(base[k])
          return Object.keys(selection).filter(differs)
        },
        write: (path, value) => {
          const next = { ...valuesRef.current, [path]: value }
          valuesRef.current = next
          setValueText(pretty(next))
          const n = ++logCount.current
          setLog((l) => [{ n, path, value }, ...l].slice(0, 200))
        },
      }),
    [lastSchema],
  )

  useEffect(() => {
    save({ schemaText, valueText, readOnly, starter, view, folded })
  }, [schemaText, valueText, readOnly, starter, view, folded])

  const unknownKinds = useMemo(
    () =>
      [...new Set(schemaFields(lastSchema).map((f) => f.kind))].filter((k) => !getFieldRenderer(k)),
    [lastSchema],
  )

  // Palette clicks insert at the schema caret (see cursor.ts), then move the
  // caret onto what was inserted, so the next step is editing it.
  const target = () => (schemaParse.ok ? cursorTarget(schemaParse.value, schemaText, caret) : null)

  const applySchema = (schema: PropertySchema, focusId: string) => {
    setSchemaText(pretty(schema))
    pendingFocus.current = focusId
  }

  // The page the preview shows: the open one, if the schema still declares it.
  const openPage = (schema: PropertySchema) =>
    schema.pages?.find((p) => p.id === page)?.id ?? schema.pages?.[0]?.id

  // With no caret, a new field goes to the last group the preview shows: on
  // the open page, and not behind its Advanced row if it can help it.
  const fallbackGroup = (schema: PropertySchema) => {
    const pageId = openPage(schema)
    const shown = schema.groups.filter((g) => pageId === undefined || g.page === pageId)
    const pick =
      [...shown].reverse().find((g) => !g.advanced) ?? shown.at(-1) ?? schema.groups.at(-1)
    return pick ? schema.groups.indexOf(pick) : schema.groups.length - 1
  }

  const addField = (entry: KindEntry) => {
    if (!schemaParse.ok) return
    const schema = structuredClone(schemaParse.value)
    const at = target()
    const made = makeUnique(entry, schema)
    if (schema.groups.length === 0) schema.groups.push({ id: "group", title: "Group", rows: [] })
    const group = schema.groups[at?.group ?? fallbackGroup(schema)]
    if (group.page) setPage(group.page)
    group.rows.splice(
      at?.group != null && at.insertAt != null ? at.insertAt : group.rows.length,
      0,
      made.field,
    )
    applySchema(schema, made.field.id)
    // A custom field may hold no value.
    if ("path" in made.field && made.field.path !== undefined) {
      setValueText(pretty({ ...valuesRef.current, [made.field.path]: made.value }))
    }
  }

  const addGroup = () => {
    if (!schemaParse.ok) return
    const schema = structuredClone(schemaParse.value)
    const at = target()
    const ids = new Set([
      ...schema.groups.map((g) => g.id),
      ...schemaFields(schema).map((f) => f.id),
    ])
    let n = schema.groups.length + 1
    while (ids.has(`group${n}`)) n++
    // On a paged schema the group needs a page: the caret's group's, else the open one.
    const pageId = schema.pages && (schema.groups[at?.group ?? -1]?.page ?? openPage(schema))
    const group = {
      id: `group${n}`,
      title: `Group ${n}`,
      ...(pageId ? { page: pageId } : {}),
      collapsible: true,
      rows: [],
    }
    if (pageId) setPage(pageId)
    schema.groups.splice(at?.group != null ? at.group + 1 : schema.groups.length, 0, group)
    applySchema(schema, group.id)
  }

  // Makes the field at the caret (or the last field) depend on the nearest
  // checkbox above it. If there is none, a checkbox is inserted just above.
  const addDisabledWhen = () => {
    if (!schemaParse.ok) return
    const schema = structuredClone(schemaParse.value)
    const fields = schemaFields(schema)
    const at = target()
    // Re-find the caret's field in the clone, by id.
    const target_ = (at?.field && fields.find((f) => f.id === at.field!.id)) || fields.at(-1)
    if (!target_) return
    let values = valuesRef.current
    let driver = fields
      .slice(0, fields.indexOf(target_))
      .reverse()
      .find((f): f is CheckboxFieldDef => f.kind === "checkbox")
    if (!driver) {
      const made = makeUnique(CATALOGUE.find((e) => e.kind === "checkbox")!, schema)
      driver = made.field as CheckboxFieldDef
      for (const group of schema.groups) {
        const i = group.rows.findIndex((row) =>
          Array.isArray(row) ? row.includes(target_) : row === target_,
        )
        if (i >= 0) {
          group.rows.splice(i, 0, driver)
          break
        }
      }
      values = { ...values, [driver.path]: made.value }
    }
    target_.disabledWhen = { path: driver.path, equals: false }
    applySchema(schema, target_.id)
    setValueText(pretty(values))
  }

  // Adds the view to the promote list of the field at the caret (or the
  // last field), or takes it off if it's there.
  const togglePromote = (target_: PromoteView) => {
    if (!schemaParse.ok) return
    const schema = structuredClone(schemaParse.value)
    const fields = schemaFields(schema)
    const at = target()
    const field = (at?.field && fields.find((f) => f.id === at.field!.id)) || fields.at(-1)
    if (!field) return
    const rest = (field.promote ?? []).filter((v) => v !== target_)
    const next = rest.length < (field.promote ?? []).length ? rest : [...rest, target_]
    if (next.length) field.promote = PROMOTE_ORDER.filter((v) => next.includes(v))
    else delete field.promote
    applySchema(schema, field.id)
  }

  const loadStarter = (next: Starter) => {
    setStarter(next.id)
    setSchemaText(pretty(next.schema))
    setValueText(pretty(next.values))
    setLog([])
  }

  return (
    <div className="flex h-dvh flex-col">
      <header className="flex h-10 shrink-0 items-center gap-3 border-b border-border px-4">
        <h1 className="font-mono text-sm font-medium">@preset.nz/facets</h1>
        <span className="text-xs text-muted-foreground">playground</span>
        <LibVersion />
        <nav className="ml-auto flex gap-4 text-xs text-muted-foreground">
          <a className="hover:text-foreground" href="https://preset.nz">
            preset.nz
          </a>
          <a
            className="hover:text-foreground"
            href="https://github.com/preset-nz/packages/tree/main/facets"
          >
            GitHub
          </a>
          <a
            className="hover:text-foreground"
            href="https://www.npmjs.com/package/@preset.nz/facets"
          >
            npm
          </a>
        </nav>
      </header>

      <main
        className="grid min-h-0 flex-1 grid-cols-1 overflow-auto md:grid-cols-(--cols) md:overflow-hidden"
        style={
          {
            "--cols": `${cols.widths.palette}px ${cols.widths.json}px minmax(0,1fr)`,
          } as CSSProperties
        }
      >
        {/* Palette */}
        <aside
          ref={palette}
          className="relative flex min-h-0 flex-col border-b border-border bg-card md:border-r md:border-b-0"
        >
          <ResizeHandle
            label="Resize field kinds"
            width={cols.widths.palette}
            onWidth={(px) => cols.set("palette", px)}
            onReset={() => cols.reset("palette")}
          />
          <div className="min-h-0 flex-1 overflow-auto">
            <PaneTitle>Fields</PaneTitle>
            <ul className="py-1">
              {CATALOGUE.filter((e) => !e.layout).map((entry) => (
                <li key={entry.kind}>
                  <button
                    type="button"
                    disabled={!schemaParse.ok}
                    onClick={() => addField(entry)}
                    onPointerMove={() => setHovered(entry)}
                    onFocus={() => setHovered(entry)}
                    className="flex w-full items-center justify-between px-3 py-1.5 text-left font-mono text-xs hover:bg-accent disabled:opacity-50"
                  >
                    {entry.kind}
                    {entry.custom && (
                      <span className="font-sans text-[10px] text-muted-foreground">custom</span>
                    )}
                  </button>
                </li>
              ))}
            </ul>
            <PaneTitle>Layout</PaneTitle>
            <ul className="py-1">
              <li>
                <PaletteButton
                  label="group"
                  disabled={!schemaParse.ok}
                  onClick={addGroup}
                  onHover={() => setHovered(GROUP_DOC)}
                />
              </li>
              {CATALOGUE.filter((e) => e.layout).map((entry) => (
                <li key={entry.kind}>
                  <PaletteButton
                    label={entry.kind}
                    disabled={!schemaParse.ok}
                    onClick={() => addField(entry)}
                    onHover={() => setHovered(entry)}
                  />
                </li>
              ))}
            </ul>
            <PaneTitle>Conditions</PaneTitle>
            <button
              type="button"
              disabled={!schemaParse.ok}
              onClick={addDisabledWhen}
              onPointerMove={() => setHovered(DISABLED_WHEN_DOC)}
              onFocus={() => setHovered(DISABLED_WHEN_DOC)}
              className="flex w-full px-3 py-1.5 text-left font-mono text-xs hover:bg-accent disabled:opacity-50"
            >
              disabledWhen
            </button>
            <PaneTitle>Views</PaneTitle>
            <ul className="py-1">
              {(["card", "collapsed"] as const).map((v) => (
                <li key={v}>
                  <PaletteButton
                    label={`promote: ${v}`}
                    disabled={!schemaParse.ok}
                    onClick={() => togglePromote(v)}
                    onHover={() => setHovered(PROMOTE_DOC)}
                  />
                </li>
              ))}
            </ul>
          </div>
          <div
            className="relative h-64 shrink-0 border-t border-border md:h-(--help)"
            style={{ "--help": `${help.share * 100}%` } as CSSProperties}
          >
            <SplitHandle
              label="Resize help"
              container={() => palette.current}
              onShare={help.set}
              onReset={help.reset}
            />
            <KindCard entry={hovered} />
          </div>
        </aside>

        {/* JSON */}
        <section className="relative flex min-h-[40rem] flex-col border-b border-border md:min-h-0 md:border-r md:border-b-0">
          <ResizeHandle
            label="Resize JSON"
            width={cols.widths.json}
            onWidth={(px) => cols.set("json", px)}
            onReset={() => cols.reset("json")}
          />
          <JsonPane
            title="schema.json"
            text={schemaText}
            onText={setSchemaText}
            onCursor={setCaret}
            warnings={warnings}
            status={
              schemaParse.ok
                ? describeTarget(
                    schemaParse.value,
                    cursorTarget(schemaParse.value, schemaText, caret),
                    fallbackGroup(schemaParse.value),
                  )
                : null
            }
            editorRef={schemaEditor}
            error={schemaParse.ok ? null : schemaParse.error}
            dark={dark}
          />
          <JsonPane
            title="value.json"
            text={valueText}
            onText={setValueText}
            error={valueParse.ok ? null : valueParse.error}
            dark={dark}
          />
        </section>
        {/* Preview */}
        <section className="flex min-h-0 flex-col">
          <div className="flex h-8 shrink-0 items-center gap-4 border-b border-border px-3">
            <ViewToggle view={view} onView={setView} />
            <Label className="text-xs text-muted-foreground">
              <Checkbox checked={readOnly} onCheckedChange={(c) => setReadOnly(Boolean(c))} />
              Read-only
            </Label>
            <Label className="text-xs text-muted-foreground">
              <Checkbox checked={hideEmpty} onCheckedChange={(c) => setHideEmpty(Boolean(c))} />
              Hide empty
            </Label>
            <Label className="text-xs text-muted-foreground">
              <Checkbox checked={showLog} onCheckedChange={(c) => setShowLog(Boolean(c))} />
              Write log
            </Label>
            <div className="ml-auto flex items-center gap-2 text-xs text-muted-foreground">
              <span>Start from</span>
              <Select
                value={starter}
                items={STARTERS.map((st) => ({ value: st.id, label: st.name }))}
                onValueChange={(id) => {
                  const next = STARTERS.find((st) => st.id === id)
                  if (next) loadStarter(next)
                }}
              >
                <SelectTrigger size="sm" className="min-w-36">
                  <SelectValue />
                </SelectTrigger>
                <SelectContent>
                  {STARTERS.map((st) => (
                    <SelectItem key={st.id} value={st.id}>
                      {st.name}
                    </SelectItem>
                  ))}
                </SelectContent>
              </Select>
              <button
                type="button"
                onClick={() =>
                  loadStarter(STARTERS.find((st) => st.id === starter) ?? DEFAULT_STARTER)
                }
                title="Replace the schema and values with the selected starter"
                className="flex items-center gap-1 hover:text-foreground"
              >
                <ArrowCounterClockwiseIcon className="size-3.5" /> Reset
              </button>
            </div>
          </div>
          <div className="min-h-0 flex-1 overflow-auto bg-muted/40 p-6">
            {unknownKinds.length > 0 && (
              <p className="mb-3 w-80 text-xs text-destructive">
                No renderer registered for {unknownKinds.map((k) => `"${k}"`).join(", ")}. The panel
                skips those fields.
              </p>
            )}
            <ViewPreview
              view={view}
              folded={folded}
              onFolded={setFolded}
              schema={lastSchema}
              schemaText={schemaText}
              values={lastValues}
              readOnly={readOnly}
              hideEmpty={hideEmpty}
              page={page}
              onPage={setPage}
            />
          </div>
          {showLog && <WriteLog log={log} onClear={() => setLog([])} />}
        </section>
      </main>
    </div>
  )
}

type TopView = Exclude<PanelView, "collapsed">
const VIEWS: TopView[] = ["inspector", "card"]
const VIEW_NAME: Record<TopView, string> = { inspector: "Inspector", card: "Card" }
const PROMOTE_ORDER: PromoteView[] = ["card", "collapsed"]

function ViewToggle({ view, onView }: { view: TopView; onView: (v: TopView) => void }) {
  return (
    <div role="radiogroup" aria-label="View" className="flex border border-border text-xs">
      {VIEWS.map((v) => (
        // biome-ignore lint/a11y/useSemanticElements: a styled segmented-control button, not a native radio
        <button
          key={v}
          type="button"
          role="radio"
          aria-checked={view === v}
          onClick={() => onView(v)}
          className={cn(
            "px-2 py-0.5 text-muted-foreground hover:text-foreground",
            view === v && "bg-accent text-foreground",
          )}
        >
          {VIEW_NAME[v]}
        </button>
      ))}
    </div>
  )
}

/**
 * The scope as a card, or as an inspector the playground folds from a title
 * bar, the way a host would: open, it's every group; shut, it's the fields
 * promoted to "collapsed".
 */
function ViewPreview({
  view,
  folded,
  onFolded,
  schema,
  schemaText,
  values,
  readOnly,
  hideEmpty,
  page,
  onPage,
}: {
  view: TopView
  folded: boolean
  onFolded: (folded: boolean) => void
  schema: PropertySchema
  schemaText: string
  values: Record<string, unknown>
  readOnly: boolean
  hideEmpty: boolean
  page: string | undefined
  onPage: (page: string) => void
}) {
  const panel = (v: PanelView) => (
    <PanelBoundary resetKey={schemaText}>
      <PropertyPanel
        scopeKey={SCOPE}
        selection={values}
        ctx={null}
        readOnly={readOnly}
        hideEmpty={hideEmpty}
        view={v}
        page={page}
        onPageChange={onPage}
      />
    </PanelBoundary>
  )
  const hint = (v: PromoteView) => (
    <p className="p-3 text-xs text-muted-foreground">
      Nothing promoted to {v}. Add <span className="font-mono">"promote": ["{v}"]</span> to a field.
    </p>
  )
  if (view === "card") {
    const empty = promotedFields(schema, "card").length === 0
    return (
      <div className="w-64 border border-border bg-background shadow-sm">
        {panel("card")}
        {empty && hint("card")}
      </div>
    )
  }
  const shut = folded && promotedFields(schema, "collapsed").length === 0
  return (
    <div className="w-80 border border-border bg-background shadow-sm">
      <button
        type="button"
        aria-expanded={!folded}
        onClick={() => onFolded(!folded)}
        className="flex h-8 w-full items-center gap-1.5 border-b border-border px-3 text-left text-xs font-semibold hover:bg-accent/50"
      >
        <svg
          aria-hidden
          viewBox="0 0 16 16"
          className={cn("size-3 shrink-0 transition-transform", folded && "-rotate-90")}
        >
          <path d="M4 6l4 4 4-4" fill="none" stroke="currentColor" strokeWidth="1.5" />
        </svg>
        {schema.title ?? <span className="text-muted-foreground">Untitled scope</span>}
      </button>
      {!folded ? panel("inspector") : shut ? hint("collapsed") : panel("collapsed")}
    </div>
  )
}

/** Which facets the preview draws with: a release, or unreleased source. */
function LibVersion() {
  const { version, released, sha, dirty, changed } = FACETS
  if (released) {
    return (
      <a
        href={`https://www.npmjs.com/package/@preset.nz/facets/v/${version}`}
        className="font-mono text-xs text-muted-foreground hover:text-foreground"
      >
        v{version}
      </a>
    )
  }
  const detail = sha
    ? `${changed} file${changed === 1 ? "" : "s"} in src/ or schema/ differ from v${version}, at ${sha}${dirty ? " with uncommitted changes" : ""}.`
    : `Couldn't compare against the v${version} tag.`
  return (
    <span
      title={detail}
      className="border border-amber-500/50 bg-amber-500/10 px-1.5 font-mono text-[11px] text-amber-700 dark:text-amber-400"
    >
      v{version} + unreleased{sha ? ` · ${sha}${dirty ? "*" : ""}` : ""}
    </span>
  )
}

/** The entry's field, numbered so its id and path clash with nothing in the schema. */
function makeUnique(entry: KindEntry, schema: PropertySchema) {
  const taken = new Set([
    ...schemaFields(schema).flatMap(fieldKeys),
    ...schema.groups.map((g) => g.id),
  ])
  let n = 1
  let made = entry.make(n)
  while (fieldKeys(made.field).some((k) => taken.has(k))) made = entry.make(++n)
  return made
}

function PaletteButton({
  label,
  disabled,
  onClick,
  onHover,
}: {
  label: string
  disabled: boolean
  onClick: () => void
  onHover: () => void
}) {
  return (
    <button
      type="button"
      disabled={disabled}
      onClick={onClick}
      onPointerMove={onHover}
      onFocus={onHover}
      className="flex w-full px-3 py-1.5 text-left font-mono text-xs hover:bg-accent disabled:opacity-50"
    >
      {label}
    </button>
  )
}

function PaneTitle({ children }: { children: ReactNode }) {
  return (
    <h2 className="flex h-8 shrink-0 items-center border-b border-border px-3 text-[11px] font-semibold tracking-wider text-muted-foreground uppercase">
      {children}
    </h2>
  )
}

// Its pane has a set height (a third of the palette, draggable), so the
// palette above never moves as the help changes.
// Hover is read from pointer movement, not mouseenter: scrolling the list
// under a still pointer then leaves the help alone.
const HELP_BOX = "h-full overflow-auto p-3 text-xs"

function KindCard({ entry }: { entry: Doc | null }) {
  if (!entry) {
    return (
      <p className={cn(HELP_BOX, "text-muted-foreground")}>
        Click a kind to add it after the row your caret is in, or to the last group. Hover over one
        to see its props.
      </p>
    )
  }
  // Kinds show the exact field a click would add; conditions carry their own.
  const example =
    entry.example ?? ("make" in entry ? pretty((entry as KindEntry).make(1).field) : null)
  return (
    <div className={HELP_BOX}>
      <p className="font-mono font-medium">{entry.kind}</p>
      <p className="mt-1 text-muted-foreground">{entry.blurb}</p>
      {entry.props.length > 0 && (
        <dl className="mt-2 grid grid-cols-[auto_1fr] gap-x-2 gap-y-1">
          {entry.props.map(([name, doc]) => (
            <div key={name} className="contents">
              <dt className="font-mono">{name}</dt>
              <dd className="text-muted-foreground">{doc}</dd>
            </div>
          ))}
        </dl>
      )}
      {example && (
        <pre className="mt-2 overflow-x-auto bg-muted p-2 font-mono text-[11px] select-text">
          {example}
        </pre>
      )}
      <p className="mt-2 text-muted-foreground">
        Every field also takes <span className="font-mono">label</span>,{" "}
        <span className="font-mono">disabledWhen</span> and{" "}
        <span className="font-mono">promote</span>.
      </p>
    </div>
  )
}

function WriteLog({ log, onClear }: { log: LogEntry[]; onClear: () => void }) {
  return (
    <div className="flex h-40 shrink-0 flex-col border-t border-border">
      <div className="flex h-7 shrink-0 items-center justify-between px-3 text-[11px] text-muted-foreground">
        <span>
          <span className="font-mono">write(path, value)</span>, newest first
        </span>
        <button type="button" onClick={onClear} className="hover:text-foreground">
          Clear
        </button>
      </div>
      <ol className="min-h-0 flex-1 overflow-auto px-3 pb-2 font-mono text-[11px]">
        {log.length === 0 && (
          <li className="text-muted-foreground">Nothing written yet. Change a field.</li>
        )}
        {log.map((e) => (
          <li key={e.n} className="flex gap-3">
            <span className="w-8 shrink-0 text-right text-muted-foreground">{e.n}</span>
            <span>
              {e.path} <span className="text-muted-foreground">←</span> {JSON.stringify(e.value)}
            </span>
          </li>
        ))}
      </ol>
    </div>
  )
}

type Parsed<T> = { ok: true; value: T } | { ok: false; error: string }

function useLastGood<T>(parsed: Parsed<T>, fallback: T): T {
  const last = useRef(fallback)
  if (parsed.ok) last.current = parsed.value
  return last.current
}

function usePrefersDark(): boolean {
  return useSyncExternalStore(
    (onChange) => {
      const mq = window.matchMedia("(prefers-color-scheme: dark)")
      mq.addEventListener("change", onChange)
      return () => mq.removeEventListener("change", onChange)
    },
    () => window.matchMedia("(prefers-color-scheme: dark)").matches,
  )
}

/** A schema that parses but breaks a renderer shouldn't take the page down. */
class PanelBoundary extends Component<
  { resetKey: string; children: ReactNode },
  { error: string | null; key: string }
> {
  state = { error: null as string | null, key: this.props.resetKey }
  static getDerivedStateFromError(e: unknown) {
    return { error: e instanceof Error ? e.message : String(e) }
  }
  static getDerivedStateFromProps(
    props: { resetKey: string },
    state: { error: string | null; key: string },
  ) {
    return props.resetKey !== state.key ? { error: null, key: props.resetKey } : null
  }
  render() {
    if (this.state.error) {
      return (
        <p className={cn("p-3 font-mono text-[11px] text-destructive")}>
          The panel threw: {this.state.error}
        </p>
      )
    }
    return this.props.children
  }
}
