import MegaKit
import CGtk
import Foundation

/// Video memory as it is now: the planes whole, their tiles, the
/// sprites and the colours.
@MainActor
enum VideoWindow {
    enum Tab: String, CaseIterable { case maps = "Planes", tiles = "Tiles", sprites = "Sprites", colours = "Colours" }
    /// The console it last showed.
    fileprivate(set) static weak var answered: EmulatorHost?
    static func make() -> Window { make(.maps) }
    static func make(_ tab: Tab) -> Window { VideoView(tab).window }
}

@MainActor
private final class VideoView {
    struct Sprite: Equatable, Sendable { var id: Int, x: Int, y: Int, width: Int, height: Int, address: Int, palette: Int, flips: String, visible: Bool }
    struct Plane: Sendable { var name: String, address: Int, size: [Int], scroll: [Int]?, used: Bool }
    struct Info: Sendable { var width = 320, height = 224, tall = 8, across = "", down = "", planes: [Plane] = [], sprites: [Sprite] = [], colours: [Int] = [], raw: [Int] = [] }
    struct Asked: Equatable, Sendable { var what: String, plane = "A", numbers: [String: Int] = [:] }
    private static let planes = ["A", "B", "Window"]
    private var m: Machine { .shared }
    private var tab: VideoWindow.Tab { didSet { changed() } }
    private var info = Info(), plane = "A", address = 0, palette = 0, frame = true, chosen = 0
    private var selected: Int?, at: (x: Int, y: Int)?
    private let picture = DotView(), title = WindowTitle("Video Memory"), left = Stack(), right = Stack(), consoleOff = StatusPage(icon: "system-shutdown-symbolic", title: "The console’s off")
    private let facts = FactsView(), sprites = Table(), swatches: DrawingArea, one: DrawingArea, colourTitle = Label("", style: "heading").xalign(0), colourFacts = FactsView(), colourNote = Label("", style: "dim-label").xalign(0).wrap()
    private let from = Label("", style: "numeric"), palettes = ToggleGroup(["0", "1", "2", "3"]) { _ in }, picker = gtk_color_dialog_button_new(gtk_color_dialog_new())!
    private var settingColour = false
    private(set) var window: Window!

    init(_ t: VideoWindow.Tab) {
        tab = t
        weak var me: VideoView?
        swatches = DrawingArea { c, w, h in me?.drawColours(c, w, h) }
        one = DrawingArea(height: 70) { c, w, h in if let me { c.paint(Paint(me.colour)); c.roundedRectangle(0, 0, w, h, radius: 8); c.fill() } }
        me = self
        picture.zoom = 2
        picture.over = { [unowned self] c, dot, _ in over(c, dot) }
        left.add(ScrolledWindow(picture.area.align(horizontal: GTK_ALIGN_CENTER, vertical: GTK_ALIGN_CENTER).margin(16)), name: "picture").add(swatches.margin(20), name: "colours").expand()
        sides()
        let zooms = [0.5, 1, 2, 3, 4], zoom = DropDown(zooms.map { "\($0.formatted())×" }, selected: 2) { [unowned self] in picture.zoom = zooms[$0] }.tooltip("Zoom")
        let group = ToggleGroup(VideoWindow.Tab.allCases.map(\.rawValue), selected: VideoWindow.Tab.allCases.firstIndex(of: t)!) { [unowned self] in tab = VideoWindow.Tab.allCases[$0] }
        let copy = Button(icon: "edit-copy-symbolic") { [unowned self] in if let i = picture.image?.png { Clipboard.setPNG(i) } }.tooltip("Copy the picture")
        let both = Paned(.horizontal, start: left, end: right.size(width: 350), position: 720).resizes(start: true, end: false)
        let bar = HeaderBar(title: title).start(group).end(copy).end(zoom)
        window = toolWindow("Video Memory", 1080, 700, header: bar, Overlay(both) { consoleOff }.expand())
        window.minimumSize(width: 820, height: 480)
        window.keep(self)

        let motion = MotionController()
        motion.onMotion { [unowned self] x, y in at = picture.dot(x, y); say() }
        motion.onLeave { [unowned self] in at = nil; say() }
        picture.area.add(motion)
        picture.area.onClick { [unowned self] _, x, y in
            guard tab == .sprites, let d = picture.dot(x, y) else { return }
            selected = sprite(at: d)
            sprites.select([selected!])
            picture.area.queueDraw()
        }
        swatches.onClick { [unowned self] _, x, y in
            if let n = places(Double(swatches.width)).firstIndex(where: { $0.contains(CGPoint(x: x, y: y)) }) { chosen = n; settle() }
        }
        window.track { [unowned self] in
            _ = m.consoles
            (info, selected, address, palette) = (Info(), nil, 0, 0)
            palettes.selected = 0
            sprites.reload(count: 0)
            consoleOff.isVisible = !m.isOn
            picture.show(nil)
            say()
        }
        poll(both, { Machine.shared.paused ? 300 : 100 }, { [unowned self] in
            let a = asked
            return { s in (a, Self.draw(s, a), Self.look(s)) }
        }) { [unowned self] (a: Asked, i: CGImage?, n: Info) in
            VideoWindow.answered = m.host
            // (Something else may have been asked for since.)
            guard a == asked else { return }
            if tab != .colours { picture.show(i) }
            let old = info.sprites
            info = n
            if n.sprites != old { sprites.reload(count: n.sprites.count) }
            settle()
        }
        changed()
    }

    private var asked: Asked {
        switch tab {
        case .maps: Asked(what: "map", plane: plane)
        case .tiles: Asked(what: "tiles", numbers: ["address": address, "palette": palette, "columns": 16, "rows": 64])
        case .sprites: Asked(what: "sprites")
        case .colours: Asked(what: "palette")
        }
    }
    nonisolated private static func draw(_ s: Mega, _ a: Asked) -> CGImage? {
        s.picture(of: a.what, a.what == "map" ? ["plane": a.plane] : a.numbers).flatMap { CGImage.pixels($0.pixels, width: $0.width, height: $0.height, alpha: true) }
    }
    nonisolated private static func look(_ s: Mega) -> Info {
        let h = s.object("hardware"), p = h["picture"] as? JSON ?? [:]
        var i = Info(width: p["width"] as? Int ?? 320, height: p["height"] as? Int ?? 224, tall: p["double"] as? Bool == true ? 16 : 8, across: p["scrollsAcross"] as? String ?? "", down: p["scrollsDown"] as? String ?? "")
        i.planes = (h["planes"] as? [JSON] ?? []).map { Plane(name: $0["name"] as? String ?? "", address: $0["address"] as? Int ?? 0, size: $0["size"] as? [Int] ?? [64, 32], scroll: $0["scroll"] as? [Int], used: $0["used"] as? Bool ?? true) }
        i.sprites = s.list("sprites").map { d in
            let n = { (k: String) in d[k] as? Int ?? 0 }
            let f = (d["flipX"] as? Bool == true ? "↔" : "") + (d["flipY"] as? Bool == true ? "↕" : "")
            return Sprite(id: n("number"), x: n("x"), y: n("y"), width: n("width"), height: n("height"), address: n("address"), palette: n("palette"), flips: f, visible: d["visible"] as? Bool ?? false)
        }
        i.colours = (s.picture(of: "palette")?.pixels ?? []).map { Int($0 & 0xFF) << 16 | Int($0 & 0xFF00) | Int($0 >> 16 & 0xFF) }
        let hex = Array((s.object("peek", ["space": "cram", "address": 0, "length": 128])["hex"] as? String ?? "").filter(\.isHexDigit))
        i.raw = stride(from: 0, to: hex.count - 3, by: 4).map { Int(String(hex[$0..<$0 + 4]), radix: 16) ?? 0 }
        return i
    }

    /// Another tab, or another thing in it.
    private func changed() {
        at = nil
        left.visible = tab == .colours ? "colours" : "picture"
        right.visible = tab.rawValue
        picture.show(nil)
        settle()
    }
    /// (Sixteen across, and five down.)
    private var cell: (width: Int, height: Int) { (max(1, (picture.image?.width ?? 0) / 16), max(1, (picture.image?.height ?? 0) / 5)) }
    private func sprite(at d: (x: Int, y: Int)) -> Int { min(79, d.y / cell.height * 16 + d.x / cell.width) }
    private func say() {
        title.subtitle = !m.isOn ? "" : at.map { p in
            switch tab {
            case .tiles:
                let n = address + (p.y / info.tall * 16 + p.x / 8) * info.tall * 4
                return String(format: "Tile $%03X, at $%04X", n / (info.tall * 4) & 0x7FF, n & 0xFFFF)
            case .sprites: return "Sprite \(sprite(at: p))"
            default: return "\(p.x), \(p.y)"
            }
        } ?? (info.planes.isEmpty ? "" : "\(info.width) × \(info.height)")
    }
    /// Brings everything at the side up to date.
    private func settle() {
        say()
        picture.area.queueDraw()
        switch tab {
        case .maps:
            guard let b = info.planes.first(where: { $0.name == plane }) else { return facts.show([]) }
            var rows: [(String, String)?] = [("Kept at", String(format: "$%04X", b.address)), ("Tiles", "\(b.size[0]) × \(b.size[1])")]
            if let s = b.scroll { rows += [("Scrolled", "\(s[0]), \(s[1])"), ("Across by", info.across), ("Down by", info.down)] } else { rows.append(("Now", b.used ? "in front of plane A" : "not used")) }
            facts.show([Facts("", rows)])
        case .tiles: from.text = String(format: "$%04X", address)
        case .sprites: break
        case .colours:
            let c = colour, k = info.raw.indices.contains(chosen) ? info.raw[chosen] : 0
            colourTitle.text = "Colour \(chosen)"
            colourFacts.show([Facts("", [("Red, green, blue", "\(k >> 1 & 7), \(k >> 5 & 7), \(k >> 9 & 7)"), ("As it’s kept", String(format: "$%04X", k))])])
            colourNote.text = "Palette \(chosen / 16), colour \(chosen % 16)." + (chosen % 16 == 0 ? " A tile’s colour 0 is clear, so this one’s only seen if it’s the backdrop." : "")
            var v = GdkRGBA(red: Float(c >> 16 & 255) / 255, green: Float(c >> 8 & 255) / 255, blue: Float(c & 255) / 255, alpha: 1)
            settingColour = true
            if let now = gtk_color_dialog_button_get_rgba(cast(picker)), gdk_rgba_equal(now, &v) == 0 { gtk_color_dialog_button_set_rgba(cast(picker), &v) }
            settingColour = false
            swatches.queueDraw()
            one.queueDraw()
        }
    }

    /// What of the plane's on the screen: it goes round. Or the sprite that's chosen.
    private func over(_ c: Cairo, _ dot: Double) {
        guard let i = picture.image else { return }
        if tab == .maps, frame, plane != "Window" {
            let s = info.planes.first { $0.name == plane }?.scroll ?? [0, 0], w = i.width, h = i.height
            // (Across, it's the plane that's moved, and not the screen.)
            let x = ((-s[0] % w) + w) % w, y = ((s[1] % h) + h) % h
            c.rectangle(0, 0, Double(w) * dot, Double(h) * dot)
            c.clip()
            c.color(1, 0.85, 0.1)
            for n in 0..<4 {
                c.rectangle(Double(x - n % 2 * w) * dot + 0.75, Double(y - n / 2 * h) * dot + 0.75, Double(info.width) * dot - 1.5, Double(info.height * info.tall / 8) * dot - 1.5)
                c.stroke(width: 1.5)
            }
        }
        if tab == .sprites, let n = selected {
            let w = Double(cell.width) * dot, h = Double(cell.height) * dot
            c.accent(); c.rectangle(Double(n % 16) * w + 1, Double(n / 16) * h + 1, w - 2, h - 2); c.stroke(width: 2)
        }
    }

    // MARK: Colours

    private var colour: Int { info.colours.indices.contains(chosen) ? info.colours[chosen] : 0 }
    /// (Sixteen to a palette, and a palette to a line.)
    private func places(_ w: Double) -> [CGRect] {
        let each = (w - 45) / 16, tall = each / 1.4
        return info.colours.indices.map { CGRect(x: Double($0 % 16) * (each + 3), y: Double($0 / 16) * (tall + 3), width: each, height: tall) }
    }
    private func drawColours(_ c: Cairo, _ w: Double, _ h: Double) {
        for (n, r) in places(w).enumerated() {
            c.paint(Paint(info.colours[n]))
            c.roundedRectangle(r.minX, r.minY, r.width, r.height, radius: 3)
            c.fill()
            if n == chosen { c.color(1, 1, 1); c.roundedRectangle(r.minX + 1.25, r.minY + 1.25, r.width - 2.5, r.height - 2.5, radius: 3); c.stroke(width: 2.5) }
        }
    }

    // MARK: The side

    private func sides() {
        func note(_ s: String) -> Widget { Label(s, style: "dim-label").xalign(0).wrap() }
        func page(_ w: [Widget]) -> Widget { ScrolledWindow(Box(.vertical, spacing: 14) { w }.margin(16), horizontal: GTK_POLICY_NEVER) }
        func line(_ n: String, _ w: Widget) -> Widget { Box(.horizontal, spacing: 8) { Label(n).xalign(0).expand(horizontal: true); w } }
        func stepper(_ n: String, _ by: Int, _ most: Int) -> Widget {
            func button(_ icon: String, _ what: String, _ by: Int) -> Button {
                Button(icon: icon) { [unowned self] in address = min(most, max(0, address + by)); settle() }.tooltip(what)
            }
            return line(n, Box(.horizontal) { button("list-remove-symbolic", "\(n) back", -by); button("list-add-symbolic", "\(n) on", by) }.linked())
        }
        right.add(page([line("Plane", ToggleGroup(Self.planes) { [unowned self] in plane = Self.planes[$0]; changed() }), facts.box,
                        CheckButton("Show what’s on the screen", isOn: true) { [unowned self] in frame = $0; picture.area.queueDraw() }, ChipsWindow.layers(),
                        note("The yellow frame’s where the top line is. Each line can be scrolled by itself, and a program can move it all on the way down.")]), name: "Planes")
        palettes.object.onChange("active") { [unowned self] in palette = palettes.selected }
        right.add(page([line("From", from), stepper("A page", 0x1000, 0xF000), stepper("A row", 0x200, 0xFE00), line("Palette", palettes),
                        note("A tile says nothing of its colours: whatever shows it chooses one of the four palettes. The planes and the sprites share them.")]), name: "Tiles")
        let s = { [unowned self] (n: Int) in info.sprites.indices.contains(n) ? info.sprites[n] : Sprite(id: 0, x: 0, y: 0, width: 0, height: 0, address: 0, palette: 0, flips: "", visible: false) }
        sprites.column("", width: 34) { "\(s($0).id)" }
        sprites.column("Where", width: 92) { "\(s($0).x), \(s($0).y)" + (s($0).visible ? "" : " –") }
        sprites.column("Size", width: 66) { "\(s($0).width)×\(s($0).height)" }
        sprites.column("Tile", width: 62, monospace: true) { String(format: "$%04X", s($0).address) }
        sprites.column("Pal", width: 44) { "\(s($0).palette)" }
        sprites.column("", width: 34) { s($0).flips }
        sprites.onSelectionChanged { [unowned self] in if let n = $0.first { selected = n; picture.area.queueDraw() } }
        right.add(ScrolledWindow(sprites), name: "Sprites")
        GObjectRef(picker).onChange("rgba") { [unowned self] in
            guard !settingColour, let c = gtk_color_dialog_button_get_rgba(cast(picker))?.pointee else { return }
            let v = [c.red, c.green, c.blue].enumerated().reduce(0) { $0 | Int(($1.element * 7).rounded()) << ($1.offset * 4 + 1) }
            m.debugger.run("poke", ["space": "cram", "address": chosen * 2, "value": v, "size": 2])
        }
        right.add(page([colourTitle, one, colourFacts.box, line("Change it", Widget(cast(picker) as WidgetPointer).tooltip("Change it")), colourNote]), name: "Colours")
    }
}
