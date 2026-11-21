// light: a recording light in the menu bar, so a person at the machine can see a take is alive.
//
// usage: light            (reads commands on stdin, one per line; exits when stdin closes)
//   rec <text>     red dot: recording, at step <text>
//   drive <text>   amber dot: driving the app without recording (a rehearsal)
//   idle <text>    grey dot
//   quit
// The title is the dot and the seconds since the last command. Past 30 s with no command it
// shows "?" after the time, which is what a stuck step looks like from outside. The menu
// names the step. Nothing here touches the app being driven.

import AppKit

final class Light: NSObject {
    let item = NSStatusBar.system.statusItem(withLength: NSStatusItem.variableLength)
    let stepItem = NSMenuItem(title: "starting", action: nil, keyEquivalent: "")
    var colour: NSColor = .systemGray
    var last = Date()
    var on = true

    override init() {
        super.init()
        let menu = NSMenu()
        stepItem.isEnabled = false
        menu.addItem(stepItem)
        item.menu = menu
        Timer.scheduledTimer(withTimeInterval: 0.5, repeats: true) { [weak self] _ in self?.redraw() }
        redraw()
    }

    func set(_ state: String, _ text: String) {
        switch state {
        case "rec": colour = .systemRed
        case "drive": colour = .systemOrange
        default: colour = .systemGray
        }
        stepItem.title = text.isEmpty ? state : text
        last = Date()
        redraw()
    }

    func redraw() {
        on.toggle() // the dot blinks while the light itself is alive
        let age = Int(Date().timeIntervalSince(last))
        let stale = age > 30 && colour != .systemGray
        let dot = NSAttributedString(string: "●", attributes: [
            .foregroundColor: (on || colour == .systemGray) ? colour : colour.withAlphaComponent(0.35),
            .font: NSFont.systemFont(ofSize: 13),
        ])
        let label = NSAttributedString(string: " \(age)s" + (stale ? " ?" : ""), attributes: [
            .font: NSFont.monospacedDigitSystemFont(ofSize: 11, weight: .regular),
        ])
        let title = NSMutableAttributedString(attributedString: dot)
        title.append(label)
        item.button?.attributedTitle = title
        item.button?.toolTip = stepItem.title
    }
}

let app = NSApplication.shared
app.setActivationPolicy(.accessory)
let light = Light()

Thread {
    while let line = readLine() {
        let parts = line.split(separator: " ", maxSplits: 1).map(String.init)
        guard let cmd = parts.first else { continue }
        if cmd == "quit" { break }
        let text = parts.count > 1 ? parts[1] : ""
        DispatchQueue.main.async { light.set(cmd, text) }
    }
    DispatchQueue.main.async { app.terminate(nil) }
}.start()

app.run()
