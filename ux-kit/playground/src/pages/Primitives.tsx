import {
  Avatar,
  AvatarFallback,
  AvatarImage,
  Badge,
  Breadcrumb,
  BreadcrumbEllipsis,
  BreadcrumbItem,
  BreadcrumbLink,
  BreadcrumbList,
  BreadcrumbPage,
  BreadcrumbSeparator,
  Button,
  Card,
  CardAction,
  CardContent,
  CardDescription,
  CardFooter,
  CardHeader,
  CardTitle,
  Checkbox,
  ConfirmDialog,
  ContextMenu,
  ContextMenuCheckboxItem,
  ContextMenuContent,
  ContextMenuGroup,
  ContextMenuItem,
  ContextMenuLabel,
  ContextMenuRadioGroup,
  ContextMenuRadioItem,
  ContextMenuSeparator,
  ContextMenuShortcut,
  ContextMenuSub,
  ContextMenuSubContent,
  ContextMenuSubTrigger,
  ContextMenuTrigger,
  Dialog,
  DialogClose,
  DialogContent,
  DialogDescription,
  DialogFooter,
  DialogHeader,
  DialogTitle,
  DialogTrigger,
  DownloadPrompt,
  type DownloadPromptProps,
  DropdownMenu,
  DropdownMenuCheckboxItem,
  DropdownMenuContent,
  DropdownMenuGroup,
  DropdownMenuItem,
  DropdownMenuLabel,
  DropdownMenuRadioGroup,
  DropdownMenuRadioItem,
  DropdownMenuSeparator,
  DropdownMenuShortcut,
  DropdownMenuSub,
  DropdownMenuSubContent,
  DropdownMenuSubTrigger,
  DropdownMenuTrigger,
  EmptyState,
  formatBytes,
  Icons,
  Input,
  Label,
  List,
  ListRow,
  NavigationMenu,
  NavigationMenuContent,
  NavigationMenuItem,
  NavigationMenuLink,
  NavigationMenuList,
  NavigationMenuTrigger,
  Popover,
  PopoverContent,
  PopoverDescription,
  PopoverHeader,
  PopoverTitle,
  PopoverTrigger,
  Progress,
  Select,
  SelectContent,
  SelectItem,
  SelectTrigger,
  SelectValue,
  Separator,
  Sheet,
  SheetContent,
  SheetDescription,
  SheetFooter,
  SheetHeader,
  SheetTitle,
  SheetTrigger,
  Sidebar,
  SidebarContent,
  SidebarGroup,
  SidebarGroupContent,
  SidebarGroupLabel,
  SidebarHeader,
  SidebarMenu,
  SidebarMenuButton,
  SidebarMenuItem,
  SidebarProvider,
  Skeleton,
  Slider,
  SnackbarProvider,
  SnackbarViewport,
  Tabs,
  TabsContent,
  TabsList,
  TabsTrigger,
  Textarea,
  Toggle,
  ToggleGroup,
  ToggleGroupItem,
  Tooltip,
  TooltipContent,
  TooltipProvider,
  TooltipTrigger,
  Tree,
  type TreeItem,
  type TreeMove,
  useSnackbar,
} from "@preset.nz/ux-kit"
import { type ReactNode, useEffect, useRef, useState } from "react"

const VARIANTS = ["default", "outline", "secondary", "ghost", "destructive", "link"] as const

function Group({ title, note, children }: { title: string; note?: string; children: ReactNode }) {
  return (
    <section className="space-y-4">
      <div>
        <h2 className="font-heading text-lg font-semibold">{title}</h2>
        {note && <p className="text-xs text-muted-foreground">{note}</p>}
      </div>
      <div className="space-y-6">{children}</div>
      <Separator />
    </section>
  )
}

function Demo({ name, children }: { name: string; children: ReactNode }) {
  return (
    <div className="space-y-2">
      <Label className="text-muted-foreground">{name}</Label>
      <div className="flex flex-wrap items-center gap-2">{children}</div>
    </div>
  )
}

function ButtonsAndInputs() {
  return (
    <Group title="Buttons and inputs">
      <Demo name="Button">
        {VARIANTS.map((v) => (
          <Button key={v} variant={v}>
            {v}
          </Button>
        ))}
      </Demo>
      <Demo name="Checkbox">
        <Checkbox id="demo-check" defaultChecked />
        <Label htmlFor="demo-check">Checkbox</Label>
      </Demo>
      <div className="space-y-1.5">
        <Label htmlFor="demo-input">Input</Label>
        <Input id="demo-input" placeholder="Type here" />
      </div>
      <div className="space-y-1.5">
        <Label htmlFor="demo-textarea">Textarea</Label>
        <Textarea id="demo-textarea" placeholder="Several lines" />
      </div>
      <div className="space-y-1.5">
        <Label>Select</Label>
        <Select defaultValue="one">
          <SelectTrigger className="w-48">
            <SelectValue />
          </SelectTrigger>
          <SelectContent>
            <SelectItem value="one">One</SelectItem>
            <SelectItem value="two">Two</SelectItem>
            <SelectItem value="three">Three</SelectItem>
          </SelectContent>
        </Select>
      </div>
      <SliderDemo />
      <ToggleDemo />
    </Group>
  )
}

function SliderDemo() {
  const [single, setSingle] = useState<number | readonly number[]>(40)
  const [range, setRange] = useState<number | readonly number[]>([20, 70])
  return (
    <>
      <div className="space-y-1.5">
        <Label>Slider: {String(single)}</Label>
        <Slider value={single} onValueChange={setSingle} />
      </div>
      <div className="space-y-1.5">
        <Label>Range slider: {Array.isArray(range) ? range.join(" to ") : String(range)}</Label>
        <Slider value={range} onValueChange={setRange} />
      </div>
    </>
  )
}

function ToggleDemo() {
  const [pressed, setPressed] = useState(false)
  const [align, setAlign] = useState<string[]>(["left"])
  const [marks, setMarks] = useState<string[]>(["bold"])
  return (
    <>
      <Demo name={`Toggle: ${pressed ? "on" : "off"}`}>
        <Toggle pressed={pressed} onPressedChange={setPressed} aria-label="Bold">
          <Icons.TextBIcon />
        </Toggle>
        <Toggle variant="outline" defaultPressed>
          Outline
        </Toggle>
      </Demo>
      <Demo name={`Toggle group, single: ${align.join(",") || "none"}`}>
        <ToggleGroup value={align} onValueChange={setAlign} variant="outline" spacing={0}>
          <ToggleGroupItem value="left" aria-label="Left">
            <Icons.TextAlignLeftIcon />
          </ToggleGroupItem>
          <ToggleGroupItem value="center" aria-label="Centre">
            <Icons.TextAlignCenterIcon />
          </ToggleGroupItem>
          <ToggleGroupItem value="right" aria-label="Right">
            <Icons.TextAlignRightIcon />
          </ToggleGroupItem>
        </ToggleGroup>
      </Demo>
      <Demo name={`Toggle group, multiple: ${marks.join(",") || "none"}`}>
        <ToggleGroup multiple value={marks} onValueChange={setMarks}>
          <ToggleGroupItem value="bold">Bold</ToggleGroupItem>
          <ToggleGroupItem value="italic">Italic</ToggleGroupItem>
          <ToggleGroupItem value="underline">Underline</ToggleGroupItem>
        </ToggleGroup>
      </Demo>
    </>
  )
}

const TREE: TreeItem[] = [
  {
    id: "set",
    label: "Set",
    icon: <Icons.TreeStructureIcon />,
    visible: true,
    children: [
      {
        id: "group",
        label: "Group",
        detail: "2 items",
        visible: true,
        children: [
          { id: "one", label: "One", visible: true },
          { id: "two", label: "Two", visible: true },
        ],
      },
      { id: "driver", label: "Driver", detail: "1 linked" },
    ],
  },
  { id: "settings", label: "Settings", icon: <Icons.SlidersHorizontalIcon />, renamable: false },
]

/** Applies `change` to the row with `id`, wherever it is. */
const patchItem = (items: readonly TreeItem[], id: string, change: Partial<TreeItem>): TreeItem[] =>
  items.map((item) => ({
    ...item,
    ...(item.id === id ? change : null),
    children: item.children && patchItem(item.children, id, change),
  }))

/** The items after a move: what a host does with `onMove`. */
const moveItems = (items: readonly TreeItem[], { ids, parentId, beforeId }: TreeMove) => {
  const moved = new Map<string, TreeItem>()
  const take = (list: readonly TreeItem[]): TreeItem[] =>
    list.flatMap((item) => {
      const kept = { ...item, children: item.children && take(item.children) }
      if (!ids.includes(item.id)) return [kept]
      moved.set(item.id, kept)
      return []
    })
  const put = (list: TreeItem[]) => {
    const at = list.findIndex((item) => item.id === beforeId)
    const rows = ids.flatMap((id) => moved.get(id) ?? [])
    list.splice(at === -1 ? list.length : at, 0, ...rows)
    return list
  }
  const into = (list: TreeItem[]): TreeItem[] =>
    list.map((item) => ({
      ...item,
      children:
        item.id === parentId
          ? put([...(item.children ?? [])])
          : item.children && into([...item.children]),
    }))
  const rest = take(items)
  return parentId === undefined ? put(rest) : into(rest)
}

function TreeDemo() {
  const [items, setItems] = useState(TREE)
  const [selected, setSelected] = useState<string[]>(["one"])
  const [collapsed, setCollapsed] = useState<string[]>([])
  return (
    <Demo name={`Tree: ${selected.join(",") || "nothing"} selected`}>
      <Tree
        aria-label="Things"
        className="w-64 rounded-md border border-border p-1"
        items={items}
        selected={selected}
        onSelectedChange={setSelected}
        collapsed={collapsed}
        onCollapsedChange={setCollapsed}
        onVisibleChange={(id, visible) => setItems((now) => patchItem(now, id, { visible }))}
        onRename={(id, label) => setItems((now) => patchItem(now, id, { label }))}
        onMove={(move) => setItems((now) => moveItems(now, move))}
        menu={({ ids, rename }) => (
          <>
            <ContextMenuItem disabled={!rename} onClick={rename}>
              Rename
            </ContextMenuItem>
            <ContextMenuItem onClick={() => setSelected([])}>
              Deselect {ids.length === 1 ? "row" : `${ids.length} rows`}
            </ContextMenuItem>
          </>
        )}
      />
    </Demo>
  )
}

function ConfirmDemo() {
  const [plain, setPlain] = useState(false)
  const [destructive, setDestructive] = useState(false)
  const [count, setCount] = useState(0)
  return (
    <Demo name={`Confirm dialog: confirmed ${count}x`}>
      <Button variant="outline" onClick={() => setPlain(true)}>
        Plain confirm
      </Button>
      <Button variant="outline" onClick={() => setDestructive(true)}>
        Destructive confirm
      </Button>
      <ConfirmDialog
        open={plain}
        onOpenChange={setPlain}
        title="Discard changes?"
        confirmLabel="Discard"
        onConfirm={() => setCount((n) => n + 1)}
      >
        Your edits to this document haven't been saved.
      </ConfirmDialog>
      <ConfirmDialog
        open={destructive}
        onOpenChange={setDestructive}
        title="Remove 3 apps?"
        confirmLabel="Remove"
        destructive
        onConfirm={async () => {
          await new Promise((resolve) => setTimeout(resolve, 1500))
          setCount((n) => n + 1)
        }}
      >
        <ul className="list-disc pl-5">
          <li>Oblique</li>
          <li>Strata</li>
          <li>Shard</li>
        </ul>
        <p className="mt-2">This frees 1.2 GB. It can't be undone. Confirm takes 1.5 s here.</p>
      </ConfirmDialog>
    </Demo>
  )
}

const MODEL_BYTES = 44_700_000
const MODEL_FACTS = { size: "44.7 MB", licence: "Apache-2.0", host: "huggingface.co" }

function DownloadDemo() {
  const [state, setState] = useState<"ask" | "downloading" | "failed" | null>(null)
  const [facts, setFacts] = useState<DownloadPromptProps["facts"]>(MODEL_FACTS)
  const [progress, setProgress] = useState<{ done: number; total: number } | undefined>()
  const [reason, setReason] = useState<string | undefined>()
  const [fake, setFake] = useState(false)
  const [count, setCount] = useState(0)
  const timer = useRef<number | undefined>(undefined)
  const attempts = useRef(0)

  const stop = () => {
    window.clearInterval(timer.current)
    timer.current = undefined
  }
  useEffect(() => () => window.clearInterval(timer.current), [])

  // Fills the bar over about 3 s. The first attempt fails at 60%.
  const run = () => {
    stop()
    attempts.current += 1
    const failAt = attempts.current === 1 ? 0.6 : 2
    let done = 0
    setReason(undefined)
    setProgress({ done: 0, total: MODEL_BYTES })
    setState("downloading")
    timer.current = window.setInterval(() => {
      done = Math.min(MODEL_BYTES, done + MODEL_BYTES / 30)
      setProgress({ done, total: MODEL_BYTES })
      if (done >= MODEL_BYTES * failAt) {
        stop()
        if (failAt < 1) {
          setReason("The connection dropped.")
          setState("failed")
        } else {
          setCount((n) => n + 1)
          setState(null)
        }
      }
    }, 100)
  }

  const open = (
    next: "ask" | "downloading" | "failed",
    f: DownloadPromptProps["facts"] = MODEL_FACTS,
  ) => {
    stop()
    setFake(false)
    setFacts(f)
    setProgress(next === "downloading" ? { done: 28_100_000, total: MODEL_BYTES } : undefined)
    setReason(next === "failed" ? "The connection dropped." : undefined)
    setState(next)
  }
  const close = () => {
    stop()
    setState(null)
  }

  return (
    <Demo name={`Download prompt: ${count} completed`}>
      <Button variant="outline" onClick={() => open("ask")}>
        Ask
      </Button>
      <Button variant="outline" onClick={() => open("ask", { size: "44.7 MB" })}>
        Ask, size only
      </Button>
      <Button variant="outline" onClick={() => open("downloading")}>
        Downloading
      </Button>
      <Button variant="outline" onClick={() => open("failed")}>
        Failed
      </Button>
      <Button
        onClick={() => {
          stop()
          attempts.current = 0
          setFake(true)
          setFacts(MODEL_FACTS)
          setProgress(undefined)
          setReason(undefined)
          setState("ask")
        }}
      >
        Fake download
      </Button>
      <DownloadPrompt
        state={state}
        title="Smart Select needs a model"
        name="MobileSAM"
        facts={facts}
        progress={progress}
        reason={reason}
        onDownload={() => (fake ? run() : open("downloading"))}
        onDismiss={close}
        onCancel={close}
        onRetry={() => (fake ? run() : open("downloading"))}
      />
    </Demo>
  )
}

function Overlays() {
  const [name, setName] = useState("")
  return (
    <Group title="Overlays">
      <Demo name="Dialog">
        <Dialog>
          <DialogTrigger render={<Button variant="outline" />}>Open dialog</DialogTrigger>
          <DialogContent>
            <DialogHeader>
              <DialogTitle>Rename</DialogTitle>
              <DialogDescription>Controlled input inside a dialog.</DialogDescription>
            </DialogHeader>
            <Input value={name} onChange={(e) => setName(e.target.value)} placeholder="Name" />
            <DialogFooter showCloseButton>
              <DialogClose render={<Button />}>Save</DialogClose>
            </DialogFooter>
          </DialogContent>
        </Dialog>
      </Demo>
      <TreeDemo />
      <ConfirmDemo />
      <DownloadDemo />
      <Demo name="Sheet">
        {(["left", "right", "top", "bottom"] as const).map((side) => (
          <Sheet key={side}>
            <SheetTrigger render={<Button variant="outline" />}>{side}</SheetTrigger>
            <SheetContent side={side}>
              <SheetHeader>
                <SheetTitle>Sheet from {side}</SheetTitle>
                <SheetDescription>A dialog docked to one edge.</SheetDescription>
              </SheetHeader>
              <SheetFooter>
                <Button variant="secondary">Action</Button>
              </SheetFooter>
            </SheetContent>
          </Sheet>
        ))}
      </Demo>
      <Demo name="Popover">
        <Popover>
          <PopoverTrigger render={<Button variant="outline" />}>Open popover</PopoverTrigger>
          <PopoverContent>
            <PopoverHeader>
              <PopoverTitle>Dimensions</PopoverTitle>
              <PopoverDescription>Set the size of the layer.</PopoverDescription>
            </PopoverHeader>
            <Input defaultValue="100%" />
          </PopoverContent>
        </Popover>
      </Demo>
      <Demo name="Tooltip">
        <TooltipProvider delay={200}>
          <Tooltip>
            <TooltipTrigger render={<Button variant="outline" />}>Hover me</TooltipTrigger>
            <TooltipContent>Tooltip text</TooltipContent>
          </Tooltip>
        </TooltipProvider>
      </Demo>
    </Group>
  )
}

function Menus() {
  const [bookmarks, setBookmarks] = useState(true)
  const [person, setPerson] = useState("pedro")
  const [last, setLast] = useState("none")
  return (
    <Group title="Menus">
      <p className="text-xs text-muted-foreground">Last action: {last}</p>
      <Demo name="Dropdown menu">
        <DropdownMenu>
          <DropdownMenuTrigger render={<Button variant="outline" />}>Open menu</DropdownMenuTrigger>
          <DropdownMenuContent className="w-52">
            <DropdownMenuGroup>
              <DropdownMenuLabel>Account</DropdownMenuLabel>
              <DropdownMenuItem onClick={() => setLast("profile")}>
                Profile <DropdownMenuShortcut>⌘P</DropdownMenuShortcut>
              </DropdownMenuItem>
              <DropdownMenuItem variant="destructive" onClick={() => setLast("delete")}>
                Delete
              </DropdownMenuItem>
            </DropdownMenuGroup>
            <DropdownMenuSeparator />
            <DropdownMenuCheckboxItem checked={bookmarks} onCheckedChange={setBookmarks}>
              Show bookmarks
            </DropdownMenuCheckboxItem>
            <DropdownMenuSeparator />
            <DropdownMenuRadioGroup value={person} onValueChange={setPerson}>
              <DropdownMenuRadioItem value="pedro">Pedro</DropdownMenuRadioItem>
              <DropdownMenuRadioItem value="colm">Colm</DropdownMenuRadioItem>
            </DropdownMenuRadioGroup>
            <DropdownMenuSub>
              <DropdownMenuSubTrigger>More</DropdownMenuSubTrigger>
              <DropdownMenuSubContent>
                <DropdownMenuItem onClick={() => setLast("sub item")}>Sub item</DropdownMenuItem>
              </DropdownMenuSubContent>
            </DropdownMenuSub>
          </DropdownMenuContent>
        </DropdownMenu>
        <span className="text-xs text-muted-foreground">
          bookmarks {String(bookmarks)}, person {person}
        </span>
      </Demo>
      <Demo name="Context menu (right-click the box)">
        <ContextMenu>
          <ContextMenuTrigger className="flex h-24 w-64 items-center justify-center rounded-md border border-dashed text-xs text-muted-foreground">
            Right-click here
          </ContextMenuTrigger>
          <ContextMenuContent className="w-52">
            <ContextMenuGroup>
              <ContextMenuLabel>Layer</ContextMenuLabel>
              <ContextMenuItem onClick={() => setLast("context: duplicate")}>
                Duplicate <ContextMenuShortcut>⌘D</ContextMenuShortcut>
              </ContextMenuItem>
              <ContextMenuItem variant="destructive" onClick={() => setLast("context: delete")}>
                Delete
              </ContextMenuItem>
            </ContextMenuGroup>
            <ContextMenuSeparator />
            <ContextMenuCheckboxItem checked={bookmarks} onCheckedChange={setBookmarks}>
              Visible
            </ContextMenuCheckboxItem>
            <ContextMenuRadioGroup value={person} onValueChange={setPerson}>
              <ContextMenuRadioItem value="pedro">Pedro</ContextMenuRadioItem>
              <ContextMenuRadioItem value="colm">Colm</ContextMenuRadioItem>
            </ContextMenuRadioGroup>
            <ContextMenuSub>
              <ContextMenuSubTrigger>More</ContextMenuSubTrigger>
              <ContextMenuSubContent>
                <ContextMenuItem onClick={() => setLast("context: sub item")}>
                  Sub item
                </ContextMenuItem>
              </ContextMenuSubContent>
            </ContextMenuSub>
          </ContextMenuContent>
        </ContextMenu>
      </Demo>
      <Demo name="Navigation menu">
        <NavigationMenu>
          <NavigationMenuList>
            <NavigationMenuItem>
              <NavigationMenuTrigger>Docs</NavigationMenuTrigger>
              <NavigationMenuContent>
                <ul className="grid w-56 gap-1">
                  <li>
                    <NavigationMenuLink href="#intro">Introduction</NavigationMenuLink>
                  </li>
                  <li>
                    <NavigationMenuLink href="#install">Installation</NavigationMenuLink>
                  </li>
                </ul>
              </NavigationMenuContent>
            </NavigationMenuItem>
            <NavigationMenuItem>
              <NavigationMenuLink href="#plain" active>
                Plain link
              </NavigationMenuLink>
            </NavigationMenuItem>
          </NavigationMenuList>
        </NavigationMenu>
      </Demo>
    </Group>
  )
}

function SnackbarButton() {
  const snackbar = useSnackbar()
  return (
    <Button
      variant="outline"
      onClick={() =>
        snackbar.show({ message: "Snackbar shown", action: { label: "Undo", onClick: () => {} } })
      }
    >
      Show snackbar
    </Button>
  )
}

function Feedback() {
  return (
    <Group title="Feedback" note="The snackbar is the kit's one toast.">
      <Demo name="Snackbar (Base UI Toast)">
        <SnackbarProvider>
          <SnackbarButton />
          <div className="relative h-0 w-0">
            <SnackbarViewport className="bottom-0 left-0" />
          </div>
        </SnackbarProvider>
      </Demo>
      <Demo name="Badge">
        <Badge>default</Badge>
        <Badge variant="secondary">secondary</Badge>
        <Badge variant="destructive">destructive</Badge>
        <Badge variant="outline">outline</Badge>
      </Demo>
      <Demo name="Skeleton">
        <Skeleton className="h-10 w-10 rounded-full" />
        <div className="space-y-2">
          <Skeleton className="h-4 w-48" />
          <Skeleton className="h-4 w-32" />
        </div>
      </Demo>
      <Demo name="Progress">
        <div className="flex w-full max-w-sm flex-col gap-4">
          <Progress value={0} label="Downloading model" showLabel detail="0%" />
          <Progress
            value={63}
            label="Downloading model"
            showLabel
            detail={`${formatBytes(28_100_000)} / ${formatBytes(44_700_000)}`}
          />
          <Progress value={100} label="Downloading model" showLabel detail="100%" />
          <Progress value={null} label="Preparing" showLabel />
          <Progress value={63} label="Without a visible label" detail="63%" />
          <Progress value={null} label="Indeterminate, no visible label" />
        </div>
      </Demo>
    </Group>
  )
}

function ListDemos() {
  const [selectedId, setSelectedId] = useState<string | null>("mobile_sam")
  const rows = [
    { id: "mobile_sam", title: "MobileSAM", detail: "Smart Select · Apache-2.0 · 44.7 MB" },
    { id: "u2net", title: "U2-Net", detail: "Remove Background · Apache-2.0 · 175 MB" },
    { id: "rmbg", title: "RMBG", detail: "Remove Background · MIT · 44 MB" },
  ]
  return (
    <Group
      title="List"
      note="Plain: Tab walks the buttons. Selectable: Up, Down, Home, End move focus; Enter or Space selects."
    >
      <Demo name="Plain list with trailing buttons and a footer">
        <List
          aria-label="Models"
          className="w-full max-w-md rounded-md border"
          footer="Total 264 MB"
        >
          {rows.map((row) => (
            <ListRow
              key={row.id}
              id={row.id}
              title={row.title}
              detail={row.detail}
              trailing={
                <Button size="sm" variant="outline">
                  Remove
                </Button>
              }
            />
          ))}
        </List>
      </Demo>
      <Demo name="Selectable list">
        <List
          aria-label="Choose a model"
          className="w-full max-w-md rounded-md border"
          selection={{ selectedId, onSelect: setSelectedId }}
        >
          {rows.map((row) => (
            <ListRow key={row.id} id={row.id} title={row.title} detail={row.detail} />
          ))}
        </List>
      </Demo>
      <Demo name="Empty">
        <List
          aria-label="Empty models"
          className="w-full max-w-md rounded-md border"
          empty={<EmptyState title="No models" description="Downloaded models appear here." />}
        />
      </Demo>
    </Group>
  )
}

function Layout() {
  return (
    <Group title="Layout and navigation">
      <Demo name="Tabs">
        <Tabs defaultValue="one" className="w-full max-w-sm">
          <TabsList>
            <TabsTrigger value="one">One</TabsTrigger>
            <TabsTrigger value="two">Two</TabsTrigger>
          </TabsList>
          <TabsContent value="one">First panel</TabsContent>
          <TabsContent value="two">Second panel</TabsContent>
        </Tabs>
      </Demo>
      <Demo name="Tabs, line variant">
        <Tabs defaultValue="a" className="w-full max-w-sm">
          <TabsList variant="line">
            <TabsTrigger value="a">Alpha</TabsTrigger>
            <TabsTrigger value="b">Beta</TabsTrigger>
          </TabsList>
          <TabsContent value="a">Alpha panel</TabsContent>
          <TabsContent value="b">Beta panel</TabsContent>
        </Tabs>
      </Demo>
      <Demo name="Card">
        <Card className="w-72">
          <CardHeader>
            <CardTitle>Card title</CardTitle>
            <CardDescription>Card description</CardDescription>
            <CardAction>
              <Button size="sm" variant="ghost">
                Edit
              </Button>
            </CardAction>
          </CardHeader>
          <CardContent>Content</CardContent>
          <CardFooter>
            <Button size="sm">Save</Button>
          </CardFooter>
        </Card>
      </Demo>
      <Demo name="Avatar">
        <Avatar>
          <AvatarImage src="/does-not-exist.png" alt="" />
          <AvatarFallback>GD</AvatarFallback>
        </Avatar>
      </Demo>
      <Demo name="Breadcrumb">
        <Breadcrumb>
          <BreadcrumbList>
            <BreadcrumbItem>
              <BreadcrumbLink href="#home">Home</BreadcrumbLink>
            </BreadcrumbItem>
            <BreadcrumbSeparator />
            <BreadcrumbItem>
              <BreadcrumbEllipsis />
            </BreadcrumbItem>
            <BreadcrumbSeparator />
            <BreadcrumbItem>
              <BreadcrumbPage>Current</BreadcrumbPage>
            </BreadcrumbItem>
          </BreadcrumbList>
        </Breadcrumb>
      </Demo>
      <SidebarDemo />
    </Group>
  )
}

function SidebarDemo() {
  const [active, setActive] = useState("Inbox")
  return (
    <Demo name={`Sidebar (fixed, non-collapsing form): ${active}`}>
      <SidebarProvider className="min-h-0 w-auto">
        <Sidebar collapsible="none" className="h-56 rounded-md border">
          <SidebarHeader>Workspace</SidebarHeader>
          <SidebarContent>
            <SidebarGroup>
              <SidebarGroupLabel>Mail</SidebarGroupLabel>
              <SidebarGroupContent>
                <SidebarMenu>
                  {["Inbox", "Drafts", "Sent"].map((item) => (
                    <SidebarMenuItem key={item}>
                      <SidebarMenuButton isActive={active === item} onClick={() => setActive(item)}>
                        {item}
                      </SidebarMenuButton>
                    </SidebarMenuItem>
                  ))}
                </SidebarMenu>
              </SidebarGroupContent>
            </SidebarGroup>
          </SidebarContent>
        </Sidebar>
      </SidebarProvider>
    </Demo>
  )
}

export function Primitives() {
  return (
    <section className="max-w-3xl space-y-8">
      <h1 className="font-heading text-2xl font-semibold">Primitives</h1>
      <ButtonsAndInputs />
      <Overlays />
      <Menus />
      <Feedback />
      <ListDemos />
      <Layout />
    </section>
  )
}
