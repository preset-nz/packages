// mock <spec.json>: a sketched dialog floating over a real app window. The spec is
// {"frame": [x, y, w, h], "screens": [{"image": "/abs/path.png", "hotspots": [{"rect": [x, y, w, h], "goto": 1}]}], "start": 0}.
// frame is in screen points, top-left origin (as ax and ui). Each image is aspect-fitted into the
// frame; a hotspot rect is in that image's pixel space. A click in a hotspot crossfades to its
// screen; a click anywhere else on the panel does nothing, and none reaches the app below.
// stdin, one per line: show <n> | move x y w h | hide | quit.  stdout: "screen <n>" on each change.
// Escape, `quit` and a closed stdin all exit.
import AppKit
import QuartzCore

setvbuf(stdout, nil, _IOLBF, 0)
func fail(_ m: String) -> Never { FileHandle.standardError.write(Data((m + "\n").utf8)); exit(1) }

struct Hotspot { let rect: CGRect; let goto: Int }
struct Screen { let image: CGImage; let hotspots: [Hotspot] }

func rect4(_ v: Any?) -> CGRect? {
    guard let a = v as? [Any], a.count == 4 else { return nil }
    let n = a.compactMap { ($0 as? NSNumber)?.doubleValue }
    return n.count == 4 ? CGRect(x: n[0], y: n[1], width: n[2], height: n[3]) : nil
}

guard CommandLine.arguments.count == 2 else { fail("usage: mock <spec.json>") }
guard let data = FileManager.default.contents(atPath: CommandLine.arguments[1]),
      let spec = try? JSONSerialization.jsonObject(with: data) as? [String: Any],
      let frame0 = rect4(spec["frame"]),
      let rawScreens = spec["screens"] as? [[String: Any]], !rawScreens.isEmpty
else { fail("mock: bad spec") }

var screens: [Screen] = []
for s in rawScreens {
    guard let path = s["image"] as? String,
          let src = CGImageSourceCreateWithURL(URL(fileURLWithPath: path) as CFURL, nil),
          let img = CGImageSourceCreateImageAtIndex(src, 0, nil) else { fail("mock: can't read image \(s["image"] ?? "?")") }
    var hs: [Hotspot] = []
    for h in (s["hotspots"] as? [[String: Any]] ?? []) {
        guard let r = rect4(h["rect"]), let g = (h["goto"] as? NSNumber)?.intValue, g >= -1, g < rawScreens.count
        else { fail("mock: bad hotspot in \(path)") }
        hs.append(Hotspot(rect: r, goto: g))
    }
    screens.append(Screen(image: img, hotspots: hs))
}
var current = min(max((spec["start"] as? NSNumber)?.intValue ?? 0, 0), screens.count - 1)

// Top-left points (ax, ui) to AppKit's bottom-left: flip on the primary display's height.
@Sendable func appKitRect(_ f: CGRect) -> NSRect {
    let h = CGDisplayBounds(CGMainDisplayID()).height
    return NSRect(x: f.minX, y: h - f.minY - f.height, width: f.width, height: f.height)
}

final class Sketch: NSView {
    let art = CALayer()
    override var isFlipped: Bool { true }
    override func acceptsFirstMouse(for event: NSEvent?) -> Bool { true }
    override init(frame: NSRect) {
        super.init(frame: frame)
        wantsLayer = true
        art.contentsGravity = .resizeAspect
        art.contents = screens[current].image
        layer?.addSublayer(art)
    }
    required init?(coder: NSCoder) { fatalError() }
    override func layout() { super.layout(); art.frame = bounds }

    // Where the image sits in the view: aspect-fit, centred.
    func fit(_ img: CGImage) -> (origin: CGPoint, scale: CGFloat) {
        let s = min(bounds.width / CGFloat(img.width), bounds.height / CGFloat(img.height))
        return (CGPoint(x: (bounds.width - CGFloat(img.width) * s) / 2, y: (bounds.height - CGFloat(img.height) * s) / 2), s)
    }
    func go(_ n: Int) {
        if n == -1 { print("quit"); exit(0) } // a hotspot with goto -1 closes the mock (its close box)
        guard n >= 0, n < screens.count else { return }
        if n != current {
            let t = CATransition(); t.type = .fade; t.duration = 0.15
            art.add(t, forKey: "fade")
            art.contents = screens[n].image
            current = n
            DispatchQueue.main.asyncAfter(deadline: .now() + 0.17) { self.window?.invalidateShadow() }
        }
        print("screen \(n)")
    }
    // The whole panel swallows the click: only a hotspot acts.
    override func mouseDown(with e: NSEvent) {
        let p = convert(e.locationInWindow, from: nil)
        let (o, s) = fit(screens[current].image)
        let q = CGPoint(x: (p.x - o.x) / s, y: (p.y - o.y) / s)
        if let h = screens[current].hotspots.first(where: { $0.rect.contains(q) }) { go(h.goto) }
    }
    override func mouseUp(with e: NSEvent) {}
    override func rightMouseDown(with e: NSEvent) {}
    override func otherMouseDown(with e: NSEvent) {}
    override func scrollWheel(with e: NSEvent) {}
    override var acceptsFirstResponder: Bool { true }
    override func keyDown(with e: NSEvent) { if e.keyCode == 53 { exit(0) } }
}

final class Panel: NSPanel {
    override var canBecomeKey: Bool { true }
    override var canBecomeMain: Bool { false }
}

let app = NSApplication.shared
app.setActivationPolicy(.accessory)
let panel = Panel(contentRect: appKitRect(frame0), styleMask: [.borderless, .nonactivatingPanel],
                  backing: .buffered, defer: false)
let view = Sketch(frame: NSRect(origin: .zero, size: frame0.size))
panel.contentView = view
panel.level = .floating
panel.isOpaque = false
panel.backgroundColor = .clear
panel.hasShadow = true
panel.hidesOnDeactivate = false
panel.isReleasedWhenClosed = false
panel.collectionBehavior = [.canJoinAllSpaces, .fullScreenAuxiliary]
panel.ignoresMouseEvents = false
panel.orderFrontRegardless()
panel.makeKey()
NSEvent.addLocalMonitorForEvents(matching: .keyDown) { e in if e.keyCode == 53 { exit(0) }; return e }

@MainActor func command(_ line: String) {
    let w = line.split(separator: " ").map(String.init)
    switch w.first {
    case "show":
        if w.count == 2, let n = Int(w[1]), n >= 0, n < screens.count { view.go(n); panel.orderFrontRegardless() }
    case "move":
        if w.count == 5 {
            let v = w[1...].compactMap(Double.init)
            if v.count == 4 {
                panel.setFrame(appKitRect(CGRect(x: v[0], y: v[1], width: v[2], height: v[3])), display: true)
                panel.invalidateShadow()
            }
        }
    case "hide": panel.orderOut(nil)
    case "quit": exit(0)
    default: break
    }
}

DispatchQueue.global().async {
    while let line = readLine() { DispatchQueue.main.async { MainActor.assumeIsolated { command(line.trimmingCharacters(in: .whitespaces)) } } }
    exit(0)  // stdin closed
}
app.run()
