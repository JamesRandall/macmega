import MegaKit
import CGtk
import Foundation

/// The first thing MacMega shows (unless Preferences says otherwise): its
/// three parts, the console, the Game Library and the debugger, and things
/// worth trying.
@MainActor
enum WelcomeWindow {
    private static var m: Machine { .shared }
    private static func go(_ run: () -> Void) { run(); Windows.dismiss(.welcome) }
    private static func play(_ n: Int) { if let u = Included.all[n].url { m.open(u) } }

    static func make() -> Window {
        let hero = Box(.horizontal, spacing: 32) {
            Box(.vertical, spacing: 12) {
                Label("Welcome to", style: "title-2", "dim-label").xalign(0)
                Label(App.name, style: "hero").xalign(0)
                Label("The Mega Drive, or the Genesis, on your computer. Put a cartridge in and play, look through your library, or take the whole machine apart while it runs.", style: "title-4", "dim-label").xalign(0).wrap().maxWidthChars(48)
                LittleButtons.make(20).align(horizontal: GTK_ALIGN_START)
            }.expand(horizontal: true).align(vertical: GTK_ALIGN_CENTER)
            NightFlight.make().align(vertical: GTK_ALIGN_CENTER)
        }
        let cards = Box(.horizontal, spacing: 18) {
            card("first", "The Console", "Japanese, American or European, whichever the cartridge wants. Plug in a controller, or play from the keyboard, and use your mouse as the mouse. Rewind when it goes wrong.", Art.cartridge()) {
                if let g = GameLibrary.shared.recent.first { Button("Continue \(g.title)") { go { m.open(g.url, resume: m.hasResume(g.url)) } }.tooltip("Pick up where you left off") }
                Button("Try a Demo") { go { play(0) } }.tooltip("One of the programs that come with \(App.name)")
                Button("Open a Cartridge…") { m.openCartridge() }.style("first").tooltip("A ROM: MD, GEN, BIN or SMD, zipped or not. Or 68000 source")
            }
            card("second", "Game Library", "Drag in your ROMs, or a whole folder of them, and they’re sorted, named and ready. With the Mega Classics, a Top 25 to look out on your shelves.", Art.covers()) {
                Button("Browse Games") { go { Windows.open(.library) } }.style("second")
            }
            card("third", "The Debugger", "Step forwards, or backwards. Watch memory, look inside video memory, silence a voice, hide a plane, patch code as it runs, and see which routine is eating the frame.", Art.code()) {
                Button("Look at Video Memory") { go { Windows.open(.console); Windows.open(.video) } }
                Button("Open the Debugger") { go { Windows.open(.console); Windows.open(.debugger) } }.style("third")
            }
        }.homogeneous()
        let explore = Box(.horizontal, spacing: 12) {
            tile("network-server-symbolic", "Let an AI drive", "Connect an agent with MCP") { Windows.open(.agentSetup) }
            tile("weather-clear-symbolic", "Shine a lamp", "Shadow and highlight") { go { play(1) } }
            tile("document-edit-symbolic", "Write something", "Open 68000 source, and it runs") { go { play(2); Windows.open(.debugger) } }
            tile("starred-symbolic", "What’s new in \(WhatsNew.version)", "Everything in this version", new: WhatsNew.unseen) { Windows.open(.whatsNew) }
        }.homogeneous()
        let all = LaunchScreen.allCases
        let launch = DropDown(all.map(\.title), selected: all.firstIndex(of: LaunchScreen.preference) ?? 0) { AppSettings.store.set(all[$0].rawValue, forKey: LaunchScreen.key) }
        let footer = Box(.horizontal, spacing: 10) {
            Label("When \(App.name) opens, show", style: "dim-label")
            launch
            Spacer()
            Label("Menu ▸ Welcome to \(App.name) brings this back.", style: "dim-label")
        }
        let body = Box(.vertical, spacing: 24) { hero; cards; Label("Things to Try", style: "heading", "dim-label").xalign(0); explore; footer }.margin(top: 0, bottom: 22, start: 36, end: 36)
        let w = toolWindow("Welcome to \(App.name)", 1080, 960, header: HeaderBar(title: Label("")), ScrolledWindow(body, horizontal: GTK_POLICY_NEVER).expand())
        w.style("home")
        // (It's dark whatever the rest of the desktop is.)
        w.minimumSize(width: 900, height: 480)
        body.onDropFiles { u, _, _ in
            guard let f = u.first(where: Machine.canOpen) else { return false }
            go { m.open(f) }
            return true
        }
        // A cartridge chosen from here has gone in.
        let before = m.consoles
        w.track { if m.consoles != before { MainLoop.after(0) { w.close() } } }
        return w
    }

    private static func card(_ style: String, _ title: String, _ blurb: String, _ art: Widget, @WidgetList _ actions: () -> [Widget]) -> Widget {
        Box(.vertical, spacing: 12) {
            art.size(height: 132)
            Label(title, style: "title-2").xalign(0)
            Label(blurb, style: "dim-label").xalign(0).wrap().align(vertical: GTK_ALIGN_START).expand(vertical: true)
            Box(.vertical, spacing: 8, actions)
        }.style("home-card", style)
    }
    private static func tile(_ icon: String, _ title: String, _ detail: String, new: Bool = false, _ run: @escaping () -> Void) -> Widget {
        Button(child: Box(.horizontal, spacing: 12) {
            Icon(icon, size: 22)
            Box(.vertical, spacing: 2) { Label(title, style: "heading").xalign(0).ellipsize(); Label(detail, style: "caption", "dim-label").xalign(0).ellipsize() }.expand(horizontal: true)
            if new { Label("New", style: "new").align(vertical: GTK_ALIGN_CENTER) }
        }, run).style("explore")
    }
}

/// Something that moves, drawn so many times a second while it can be seen.
@MainActor
func moving(_ width: Int32, _ height: Int32, _ perSecond: Double, _ draw: @escaping @MainActor (Cairo, Double, Double, Double) -> Void) -> DrawingArea {
    let from = Date.now.timeIntervalSinceReferenceDate.truncatingRemainder(dividingBy: 3600), started = CACurrentMediaTime()
    let d = DrawingArea(width: width, height: height) { c, w, h in draw(c, w, h, from + CACurrentMediaTime() - started) }
    var last = 0.0
    d.onTick { _ in
        let t = CACurrentMediaTime()
        if t - last >= 1 / perSecond - 0.004 { last = t; d.queueDraw() }
        return true
    }
    return d.canTarget(false)
}

/// The pad's row of three, in black with a red ring.
@MainActor
enum LittleButtons {
    static func make(_ s: Double) -> Widget {
        DrawingArea(width: Int32(s * 5.15), height: Int32(s * 1.35 + 1)) { c, _, h in draw(c, 0, h / 2, s) }.align(horizontal: GTK_ALIGN_CENTER).canTarget(false)
    }
    /// From the left, and about the middle.
    static func draw(_ c: Cairo, _ left: Double, _ y: Double, _ s: Double) {
        for (i, l) in ["A", "B", "C"].enumerated() {
            let r = s * 0.675, x = left + r + s * 1.9 * Double(i), font = "Sans Heavy \(Int(s * 0.7))px"
            c.circle(x, y, radius: r)
            let p = cairo_pattern_create_radial(x - r * 0.3, y - r * 0.5, 0, x - r * 0.3, y - r * 0.5, s)
            cairo_pattern_add_color_stop_rgb(p, 0, 0.34, 0.34, 0.34)
            cairo_pattern_add_color_stop_rgb(p, 1, 0.07, 0.07, 0.07)
            cairo_set_source(c.context, p)
            c.fill()
            cairo_pattern_destroy(p)
            c.paint(Look.red); c.circle(x, y, radius: r - s * 0.045); c.stroke(width: s * 0.09)
            let m = c.measure(l, font: font)
            c.color(1, 1, 1, 0.9)
            c.text(l, x: x - m.width / 2, y: y - m.height / 2, font: font)
        }
    }
}

/// What the console was good at: every line of a plane scrolled by its own
/// amount, two planes deep, and a lot going on in front.
@MainActor
enum NightFlight {
    private static let across = 100
    /// Skylines, for ever: heights by column.
    private static func hills(_ x: Int, _ a: Double, _ b: Double, _ tall: Double) -> Double { (sin(Double(x) * a) + sin(Double(x) * b + 1.7) * 0.6 + 1.6) / 3.2 * tall }

    static func make() -> Widget {
        moving(420, 270, 30) { c, w, h, t in
            c.color(0.09, 0.09, 0.09); c.roundedRectangle(0, 0, w, h, radius: 20); c.fill()
            c.save()
            c.translate(10, 10)
            c.roundedRectangle(0, 0, w - 20, h - 20, radius: 14)
            c.clip()
            picture(c, w - 20, h - 20, t)
            c.restore()
            c.color(1, 1, 1, 0.14); c.roundedRectangle(10.5, 10.5, w - 21, h - 21, radius: 14); c.stroke()
        }.accessibleLabel("A small ship over the sea at night, with the hills going past")
    }

    private static func picture(_ c: Cairo, _ width: Double, _ height: Double, _ t: Double) {
        let px = width / Double(across), down = Int(height / px) + 1, shore = Int(Double(down) * 0.62)
        func dot(_ x: Int, _ y: Int, _ w: Int, _ h: Int, _ p: Paint, _ a: Double = 1) { c.paint(p, a); c.rectangle(Double(x) * px, Double(y) * px, Double(w) * px + 0.5, Double(h) * px + 0.5); c.fill() }
        let white = Paint(1, 1, 1)
        // Night, down to a red horizon, a few lines to a colour.
        for y in stride(from: 0, to: shore, by: 3) {
            let f = Double(y) / Double(shore)
            dot(0, y, across, 3, Paint(0.02 + pow(f, 3) * 0.8, 0.03 + f * 0.1, 0.16 + f * 0.34 - pow(f, 5) * 0.3))
        }
        for i in 0..<46 {
            let x = (i * 37 + 11) % across, y = (i * 23 + 5) % (shore * 3 / 4), blink = (Int(t * 3) + i) % 11 == 0
            dot(x, y, 1, 1, white, blink ? 0.25 : 0.5 + 0.4 * Double(i % 3) / 2)
        }
        // The moon, in bands.
        let moon = (x: 70, y: shore - 13, r: 11)
        for y in -moon.r...moon.r where y < 2 || y % 3 != 0 {
            let w = Int(Double(moon.r * moon.r - y * y).squareRoot() + 2)
            dot(moon.x - w, moon.y + y, w * 2, 1, Paint(1, 0.62 - Double(y + moon.r) * 0.02, 0.42 - Double(y + moon.r) * 0.008))
        }
        // Hills, the near ones faster.
        for (speed, a, b, tall, colour) in [(4.0, 0.11, 0.23, 12.0, Paint(0.16, 0.08, 0.32)), (11, 0.17, 0.41, 8, Paint(0.05, 0.04, 0.17))] {
            for x in 0..<across { let h = Int(hills(x + Int(t * speed), a, b, tall)) + 1; dot(x, shore - h, 1, h, colour) }
        }
        // The sea: every line has its own speed.
        for y in shore..<down {
            let deep = Double(y - shore) / Double(down - shore)
            dot(0, y, across, 1, Paint(0.03 + (1 - deep) * 0.12, 0.06 + (1 - deep) * 0.05, 0.3 + deep * 0.18))
            let gap = 5 + Int(deep * 22), long = 2 + Int(deep * 9), at = Int(t * (6 + deep * 60)) + y * 13
            for x in 0..<across where (x + at) % gap < long && (y - shore) % 2 == 0 { dot(x, y, 1, 1, Look.sky, 0.14 + deep * 0.3) }
            let wide = 9 - Int(deep * 5) + Int(sin(t * 3 + Double(y) * 1.9) * 2)
            if y % 2 == 0 { dot(moon.x - wide, y, wide * 2, 1, Paint(1, 0.45, 0.35), 0.75 - deep * 0.5) }
        }
        // Somebody out late.
        let sx = 24 + Int(sin(t * 0.7) * 6), sy = shore - 16 + Int(sin(t * 1.1) * 5), flame = 2 + Int(t * 20) % 3
        dot(sx - 7 - flame, sy + 1, flame, 1, Paint(1, 0.8, 0.3))
        dot(sx - 7, sy, 12, 3, Paint(0.86, 0.86, 0.86))
        dot(sx - 7, sy + 2, 12, 1, Paint(0.5, 0.5, 0.5))
        dot(sx + 5, sy + 1, 4, 1, Paint(0.95, 0.95, 0.95))
        dot(sx - 7, sy - 3, 3, 3, Look.red)
        dot(sx - 3, sy + 3, 6, 1, Look.red)
        dot(sx - 1, sy - 1, 4, 1, Look.sky)
        for i in 0..<3 { dot(sx + 12 + (Int(t * 70) + i * 26) % 78, sy + 1, 4, 1, Paint(1, 0.9, 0.5)) }
        c.color(0, 0, 0, 0.18)
        for y in stride(from: 0.0, to: height, by: 3) { c.rectangle(0, y, width, 1) }
        c.fill()
    }
}

@MainActor
private enum Art {
    private static func back(_ c: Cairo, _ w: Double, _ h: Double, _ a: Paint, _ b: Paint) {
        c.roundedRectangle(0, 0, w, h, radius: 12)
        c.clip()
        c.rectangle(0, 0, w, h)
        c.shade((0, 0), (w, h), [(a, 0.42), (b, 0.08)])
    }
    /// A cartridge, going in.
    static func cartridge() -> Widget {
        moving(200, 132, 30) { c, w, h, t in
            back(c, w, h, Look.red, Look.blue)
            let x = w / 2 - 79, y = h - 108 + 5 * sin(t * 1.3)
            // (Round at the top, and off the bottom where it's square.)
            c.save()
            c.rectangle(0, 0, w, h - 16); c.clip()
            c.roundedRectangle(x, y, 158, 140, radius: 26)
            c.shade((0, y), (0, y + 112), [(Paint(0.24, 0.24, 0.24), 1), (Paint(0.08, 0.08, 0.08), 1)])
            c.color(1, 1, 1, 0.14); c.roundedRectangle(x + 0.5, y + 0.5, 157, 140, radius: 26); c.stroke()
            let lx = w / 2 - 59, ly = y + 13
            c.roundedRectangle(lx, ly, 118, 66, radius: 5); c.clip()
            c.rectangle(lx, ly, 118, 66)
            c.shade((0, ly), (0, ly + 66), [(Look.blue, 1), (Look.night, 1)])
            LittleButtons.draw(c, w / 2 - 13 * 2.575, ly + 10 + 13 * 0.675, 13)
            var stripe = ly + 66 - 7 - 19.5
            for i in 0..<4 { let tall = 1.5 + Double(i); c.paint(Look.red, 0.35 + 0.2 * Double(i)); c.rectangle(lx, stripe, 118, tall); c.fill(); stripe += tall + 2.5 }
            c.restore()
            c.color(0.11, 0.11, 0.11); c.rectangle(0, h - 20, w, 20); c.fill()
            c.color(0, 0, 0); c.rectangle(w / 2 - 89, h - 20, 178, 5); c.fill()
        }
    }
    /// Some covers, fanned out: the user's own, or the Classics'.
    static func covers() -> Widget {
        let l = GameLibrary.shared, mine = l.games.filter { l.cover($0) != nil }.prefix(5)
        let all: [Cover.What] = mine.count >= 5 ? mine.map { .of($0) } : [6, 3, 1, 2, 17].map { .of(Classic.all[$0]) }
        return DrawingArea(width: 200, height: 132) { c, w, h in
            back(c, w, h, Look.blue, Look.night)
            for i in [0, 4, 1, 3, 2] {
                let place = Double(i) - 2
                c.save()
                c.translate(w / 2 + place * 42, h / 2 + 48 + abs(place) * 7)
                cairo_rotate(c.context, place * 9 * .pi / 180)
                c.translate(-42, -84)
                c.color(0, 0, 0, 0.35); c.roundedRectangle(-2, 0, 88, 88, radius: 7); c.fill()
                c.roundedRectangle(0, 0, 84, 84, radius: 5)
                c.clip()
                Cover.draw(c, all[i], 84, 84)
                c.restore()
            }
        }.canTarget(false)
    }
    /// Code scrolling past a breakpoint.
    private static let lines = ["movem.l d0-d7/a0-a6,-(sp)", "lea     Ship,a0", "move.w  Speed,d0", "add.w   d0,(a0)", "bsr     DrawSprites", "tst.w   Lives", "beq.s   GameOver", "move.l  #$40000003,(a5)", "dbra    d7,Next", "movem.l (sp)+,d0-d7/a0-a6", "stop    #$2500", "bra.s   Loop"]
    static func code() -> Widget {
        moving(200, 132, 4) { c, w, h, t in
            back(c, w, h, Look.sky, Look.blue)
            for row in 0..<7 {
                let i = (Int(t / 0.8) + row) % lines.count, y = h / 2 + (Double(row) - 3.5) * 18, font = "Monospace 12px"
                if row == 3 { c.paint(Look.sky); c.rectangle(0, y, w, 18); c.fill() }
                if i == 4 { c.color(1, 0.25, 0.25); c.circle(16, y + 9, radius: 4); c.fill() }
                c.color(1, 1, 1, 0.35); c.text(String(format: "%06X", 0x1A40 + i * 4), x: 28, y: y + 1, font: font)
                if row == 3 { c.color(0, 0, 0) } else { c.color(1, 1, 1, 0.85) }
                c.text(lines[i], x: 82, y: y + 1, font: font)
            }
        }
    }
}
