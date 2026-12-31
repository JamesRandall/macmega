import MegaKit
import CGtk
import Foundation

/// Everything inside: the picture and what changes on its way down, the
/// sound, and what's being copied.
@MainActor
enum ChipsWindow {
    enum Tab: String, CaseIterable { case raster = "Raster", sound = "Sound", copying = "DMA", everything = "The Rest" }
    private static var m: Machine { .shared }
    private static var d: DebuggerModel { m.debugger }

    static func make() -> Window { make(.raster) }
    static func make(_ tab: Tab) -> Window {
        let tabs = Tabs([(Tab.raster.rawValue, RasterView().widget), (Tab.sound.rawValue, sound()), (Tab.copying.rawValue, copying()), (Tab.everything.rawValue, everything())], selected: Tab.allCases.firstIndex(of: tab)!)
        let title = WindowTitle("Hardware")
        let w = toolWindow("Hardware", 1080, 740, header: HeaderBar(title: title).start(tabs.group), tabs.stack)
        w.minimumSize(width: 820, height: 480)
        w.track { title.subtitle = m.isOn ? m.paused ? "Paused" : "Running" : "The console’s off"; tabs.stack.isEnabled = m.isOn }
        d.watchers += 1
        d.wantsHardware += 1
        d.refresh()
        w.onDestroy { d.watchers -= 1; d.wantsHardware -= 1 }
        return w
    }

    /// The hardware, whenever there's more of it.
    private static func follow(_ w: Widget, _ show: @escaping @MainActor (JSON) -> Void) { w.track { _ = d.hardwareNumber; show(d.hardware) } }
    private static func page(_ w: Widget) -> Widget { ScrolledWindow(w.margin(20)) }

    /// The debugger's, at its side.
    static func little() -> Widget {
        let b = FactsView()
        let box = Box(.vertical, spacing: 16) {
            Button("All the Hardware…").action("app.hardware").align(horizontal: GTK_ALIGN_START)
            picture()
            Box(.vertical, spacing: 5) { Label("Sound", style: "heading").xalign(0); voices(compact: true) }
            b.box
        }
        follow(box) { b.show(interrupts($0)) }
        box.onMap { d.wantsHardware += 1; d.refresh() }
        box.onUnmap { d.wantsHardware -= 1 }
        return ScrolledWindow(box.margin(14), horizontal: GTK_POLICY_NEVER)
    }
    private static func everything() -> Widget {
        let rest = FactsView(), b = Box(.horizontal, spacing: 40) { picture().align(vertical: GTK_ALIGN_START); rest.box.align(vertical: GTK_ALIGN_START) }.homogeneous()
        follow(b) { rest.show(planes($0) + interrupts($0)) }
        return page(b)
    }

    // MARK: Facts

    static func part(_ h: JSON, _ k: String) -> JSON { h[k] as? JSON ?? [:] }
    static func names(_ v: Any?) -> String { let l = v as? [String] ?? []; return l.isEmpty ? "none" : l.joined(separator: ", ") }
    static func yes(_ v: Any?) -> Bool { v as? Bool ?? false }

    /// The picture, with its backdrop to look at.
    private static func picture() -> Widget {
        let facts = FactsView(), n = Label("", style: "numeric")
        var backdrop = 0
        let swatch = DrawingArea(width: 26, height: 13) { c, w, h in c.paint(Paint(backdrop)); c.roundedRectangle(0, 0, w, h, radius: 3); c.fill() }.align(vertical: GTK_ALIGN_CENTER)
        let b = Box(.vertical, spacing: 5) { facts.box; Box(.horizontal, spacing: 8) { Label("Backdrop", style: "dim-label").xalign(0).expand(horizontal: true); swatch; n } }
        follow(b) { h in
            let p = part(h, "picture"), s = part(h, "sprites"), c = Int(u32(p["backdropColour"]))
            let size = "\(p["width"] ?? 0) × \(p["height"] ?? 0)" + (yes(p["double"]) ? ", twice the lines" : yes(p["interlaced"]) ? ", interlaced" : "")
            let sprites = "\(s["perLine"] ?? 0) a line, of \(s["limit"] ?? 0)" + (yes(s["tooMany"]) ? ", too many on a line" : "") + (yes(s["touching"]) ? ", touching" : "")
            let rows: [(String, String)?] = [
                ("Size", size),
                ("Line, dot", "\(p["line"] ?? 0) of \(p["lines"] ?? 0), \(p["dot"] ?? 0)"),
                ("Frame", "\(p["frame"] ?? 0)"),
                ("Display", yes(p["display"]) ? "on" : "off"),
                ("Shadow and highlight", yes(p["shadows"]) ? "on" : "off"),
                ("Scrolls across", p["scrollsAcross"] as? String ?? ""),
                ("Scrolls down", p["scrollsDown"] as? String ?? ""),
                ("Sprites", sprites),
                ("Video address", (p["target"] as? String ?? "") + String(format: " $%04X, adding %d", p["address"] as? Int ?? 0, p["increment"] as? Int ?? 0))]
            facts.show([Facts("The Picture", rows)])
            backdrop = (c & 0xFF) << 16 | c & 0xFF00 | c >> 16 & 0xFF
            swatch.queueDraw()
            n.text = "colour \(p["backdrop"] as? Int ?? 0)"
        }
        return b
    }
    static func planes(_ h: JSON) -> [Facts?] {
        let all = (h["planes"] as? [JSON] ?? []).map { b -> Facts? in
            let z = b["size"] as? [Int] ?? [0, 0], a = part(b, "across"), d = part(b, "down")
            var rows: [(String, String)?] = [("Map", String(format: "$%04X, %d×%d", b["address"] as? Int ?? 0, z[0], z[1]))]
            if let s = b["scroll"] as? [Int] { rows.append(("Scrolled", "\(s[0]), \(s[1])")) } else {
                let place = "\(yes(a["right"]) ? "right of" : "left of") column \(a["from"] ?? 0), \(yes(d["below"]) ? "below" : "above") row \(d["from"] ?? 0)"
                rows.append(("Now", yes(b["used"]) ? place : "not used"))
            }
            return Facts(b["name"] as? String == "Window" ? "The Window" : "Plane \(b["name"] ?? "")", rows)
        }
        return all + [Facts("Tables", [("Sprites", String(format: "$%04X", part(h, "sprites")["address"] as? Int ?? 0)), ("Scrolling", String(format: "$%04X", part(h, "picture")["scrollAddress"] as? Int ?? 0))])]
    }
    static func interrupts(_ h: JSON) -> [Facts?] {
        let i = part(h, "interrupts"), z = part(h, "z80")
        let doing = yes(z["reset"]) ? "held in reset" : yes(z["busTaken"]) ? "stopped: the 68000 has its bus" : yes(z["halted"]) ? "waiting for an interrupt" : "running"
        let kinds = ["pad": "six buttons", "pad3": "three buttons", "none": "nothing"]
        var all: [Facts?] = [
            Facts("Interrupts", [
                ("Each picture", (yes(i["vertical"]) ? "on" : "off") + (yes(i["verticalWaiting"]) ? ", waiting" : "")),
                ("Lines", (yes(i["line"]) ? "every \(i["every"] ?? 0)" : "off") + (yes(i["lineWaiting"]) ? ", waiting" : "")),
                ("From outside", yes(i["external"]) ? "on" : "off")]),
            Facts("The Z80", [("Now", doing), ("Its window on", "$" + hexa(u32(z["bank"])))]),
            Facts("Controllers", (h["pads"] as? [JSON] ?? []).enumerated().map { n, p in ("Port \(n + 1), \(kinds[p["kind"] as? String ?? ""] ?? "mouse")", names(p["buttons"])) }),
        ]
        if let b = h["banks"] as? [Int] { all.append(Facts("The Cartridge’s Banks", [("Of 512 KB", b.map(String.init).joined(separator: " "))])) }
        return all
    }

    // MARK: Switches

    /// Planes and sprites, to take away and put back.
    static func layers() -> Widget {
        Box(.vertical, spacing: 5) {
            Label("Layers", style: "heading").xalign(0)
            Box(.horizontal, spacing: 5) {
                for (i, n) in ["Plane A", "Plane B", "Window", "Sprites"].enumerated() {
                    let l = Label(n, style: "caption-heading"), b = Button(child: l) { m.hide(layers: m.hiddenLayers ^ 1 << i) }
                    b.track { let off = m.hiddenLayers >> i & 1 == 1; l.setStyle("off", off); b.tooltip(off ? "Draw \(n) again" : "Don’t draw \(n)") }
                }
            }
        }
    }

    private static let short = ["1", "2", "3", "4", "5", "6", "DAC", "P1", "P2", "P3", "N"]
    /// The eleven voices, to look at and to silence.
    static func voices(compact: Bool) -> Widget {
        let row = Box(.horizontal, spacing: compact ? 2 : 10).homogeneous()
        var bars: [(area: DrawingArea, label: Label, button: Button)] = [], levels: [(Double, Bool)] = [], names: [String] = []
        follow(row) { h in
            let l = part(h, "sound")["voices"] as? [JSON] ?? [], new = l.map { $0["name"] as? String ?? "" }, kinds = l.map { $0["kind"] as? String ?? "" }
            // (A sample's level is as it goes by: from 0 to 256.)
            levels = l.enumerated().map { n, v in (min(1, max(0, Double(v["level"] as? Int ?? 0) / (kinds[n] == "dac" ? 256 : 1023))), yes(v["muted"])) }
            if new != names {
                names = new
                row.removeAll()
                bars = new.enumerated().map { n, name in
                    let paint = kinds[n] == "fm" ? Look.blue : kinds[n] == "dac" ? Paint(1, 0.6, 0.1) : Look.red
                    let area = DrawingArea(width: compact ? 16 : 36, height: compact ? 40 : 120) { c, w, h in
                        guard levels.indices.contains(n) else { return }
                        c.color(0.5, 0.5, 0.5, 0.2); c.roundedRectangle(0, 0, w, h, radius: 4); c.fill()
                        let up = h * levels[n].0
                        if up > 0 { if levels[n].1 { c.color(0.5, 0.5, 0.5) } else { c.paint(paint) }; c.roundedRectangle(0, h - up, w, up, radius: min(4, up / 2)); c.fill() }
                    }
                    let label = Label(compact && short.indices.contains(n) ? short[n] : name, style: "caption-heading")
                    let b = Button(child: Box(.vertical, spacing: 3) { area; label }) { m.mute(voices: levels.enumerated().reduce(0) { $0 | ($1.element.1 ? 1 << $1.offset : 0) } ^ 1 << n) }.style("flat", "voice").tooltip(name)
                    row.append(b)
                    return (area, label, b)
                }
            }
            for (n, b) in bars.enumerated() { b.area.queueDraw(); b.label.setStyle("off", levels[n].1); b.button.accessibleLabel(names[n] + (levels[n].1 ? ", silenced" : "")) }
        }
        return Box(.vertical, spacing: 6) {
            Label(compact ? "Click a voice to silence it." : "Six of FM, the sixth of which can be samples, and four of the older chip’s. Click one to silence it.", style: "caption", "dim-label").xalign(0)
            row
        }
    }

    // MARK: Sound, and copying

    private static func number(_ v: JSON, _ k: String) -> Int { v[k] as? Int ?? 0 }
    private static func voice(_ i: Int, _ v: JSON, dac: Bool) -> [String] {
        let side = v["volume"] as? [Int] ?? [0, 0], with: String
        if v["kind"] as? String == "fm" { with = "algorithm \(number(v, "algorithm")), feedback \(number(v, "feedback"))" }
        else if i == 6 { with = "\(number(v, "output"))" }
        else if i == 10 { with = yes(v["white"]) ? "white noise" : "a buzz" }
        else { with = "period \(number(v, "period"))" }
        return [v["name"] as? String ?? "", i == 5 && dac ? "it’s the DAC" : v["phase"] as? String ?? "", i == 6 ? "" : "\(Int(v["hz"] as? Double ?? 0)) Hz",
                side[0] > 0 ? side[1] > 0 ? "both" : "left" : side[1] > 0 ? "right" : "neither", with]
    }
    private static func op(_ i: Int, _ o: JSON) -> [String] {
        let detune = number(o, "detune"), multiple = number(o, "multiple"), ssg = number(o, "ssg")
        let with = [yes(o["tremolo"]) ? "tremolo" : "", ssg & 8 != 0 ? "SSG \(ssg & 7)" : ""].filter { !$0.isEmpty }.joined(separator: ", ")
        return ["\(i + 1)" + (yes(o["heard"]) ? ", heard" : ""), o["phase"] as? String ?? "", "\(number(o, "envelope"))", "\(number(o, "level"))", multiple == 0 ? "½" : "\(multiple)",
                (detune & 4 != 0 ? "−" : "") + "\(detune & 3)", "\(number(o, "attack"))", "\(number(o, "decay"))", "\(number(o, "sustain")) to \(number(o, "sustainLevel"))", "\(number(o, "release"))", with]
    }

    private static func sound() -> Widget {
        let table = WordTable(), all = FactsView(), operators = WordTable()
        var channel = 0
        func showOperators() {
            let l = part(d.hardware, "sound")["voices"] as? [JSON] ?? [], ops = l.indices.contains(channel) ? l[channel]["operators"] as? [JSON] ?? [] : []
            operators.show([["", "Now", "Envelope", "Level", "Multiple", "Detune", "Attack", "Decay", "Sustain", "Release", "With"]] + ops.enumerated().map { op($0, $1) })
        }
        let b = Box(.vertical, spacing: 18) {
            voices(compact: false)
            Box(.horizontal, spacing: 40) { table.grid; all.box.size(width: 280).align(vertical: GTK_ALIGN_START) }
            Box(.vertical, spacing: 8) {
                Label("Operators", style: "heading").xalign(0)
                ToggleGroup((1...6).map { "FM \($0)" }) { channel = $0; showOperators() }.align(horizontal: GTK_ALIGN_START)
                operators.grid
            }
        }
        follow(b) { h in
            let s = part(h, "sound"), dac = yes(s["dac"])
            table.show([["Voice", "Now", "Pitch", "Side", "With"]] + (s["voices"] as? [JSON] ?? []).enumerated().map { voice($0, $1, dac: dac) })
            var rows: [(String, String)?] = [("Channel 3", ["ordinary", "a pitch for each operator", "timer A plays it", "a pitch for each operator"][number(s, "special") & 3])]
            for (i, t) in (s["timers"] as? [JSON] ?? []).enumerated() { rows.append(("Timer \(["A", "B"][i & 1])", "\(number(t, "count"))" + (yes(t["over"]) ? ", gone off" : ""))) }
            all.show([Facts("All Together", rows)])
            showOperators()
        }
        return page(b)
    }

    private static func copying() -> Widget {
        let now = FactsView(), table = Table(), none = Label("Nothing", style: "dim-label").align(horizontal: GTK_ALIGN_CENTER, vertical: GTK_ALIGN_CENTER)
        var copies: [[String]] = []
        for (i, (t, w)) in [("When", 100), ("How much", 120), ("From", 120), ("To", 220)].enumerated() { table.column(t, expand: i == 3, width: Int32(w)) { copies[$0][i] } }
        let b = Box(.vertical, spacing: 20) {
            now.box.size(width: 340).align(horizontal: GTK_ALIGN_START)
            Box(.vertical, spacing: 6) { Label("Copied Last Frame", style: "heading").xalign(0); Overlay(ScrolledWindow(table).expand()) { none } }
        }.margin(20)
        follow(b) { h in
            let d = part(h, "dma"), kind = d["running"] as? String ?? "off"
            let doing = ["memory": "from the 68000’s memory", "fill": "filling", "copy": "within video memory"][kind] ?? kind
            now.show([Facts("Now", [("DMA", !yes(d["on"]) ? "switched off" : kind == "off" ? "on, and idle" : doing), kind != "off" ? ("To go", "\(d["left"] ?? 0)") : nil, ("From", "$" + hexa(u32(d["source"])))])])
            let new = (h["copies"] as? [JSON] ?? []).prefix(200).map { c -> [String] in
                let k = c["kind"] as? String ?? "", n = number(c, "length")
                return ["line \(number(c, "line"))", "\(n) " + (k == "memory" ? "word" : "byte") + (n == 1 ? "" : "s"), k == "fill" ? "a fill" : "$" + hexa(u32(c["from"])),
                        "to " + (c["target"] as? String ?? "") + String(format: " $%04X", number(c, "to"))]
            }
            none.isVisible = new.isEmpty
            if new != copies { copies = new; table.reload(count: new.count) }
        }
        return b
    }
}

/// What a write to the picture's chip changes.
private enum WriteKind: String, CaseIterable {
    case colour = "Colours", scroll = "Scrolling", plane = "Planes", mode = "Modes", memory = "Memory", other = "The rest"
    init(_ r: Int) {
        self = switch r {
        case 0x40, 7: .colour
        case 0x41, 13: .scroll
        case 2...5, 16...18: .plane
        case 0, 1, 11, 12: .mode
        case 0x42: .memory
        default: .other
        }
    }
    var paint: Paint { switch self { case .colour: Paint(1, 0.85, 0.1); case .scroll: Ink.cyan; case .plane: Paint(0.3, 0.85, 0.4); case .mode: Ink.pink; case .memory: Paint(1, 0.6, 0.1); case .other: Paint(1, 1, 1) } }
}

/// The last frame, with a dot wherever a register was written.
@MainActor
private final class RasterView {
    struct Write: Equatable, Sendable { var line: Int, dot: Int, register: Int, name: String, value: Int, dma: Bool }
    struct Shot: Sendable { var image: CGImage?, lines: Int, writes: [Write], total: Int }
    private var writes: [Write] = [], lines = 224, selected: Int?, strength = 1.0
    private let picture = DotView(), table = Table(), total = Label("", style: "caption", "dim-label").xalign(0).wrap()
    private(set) var widget: Widget!

    init() {
        picture.area.expand()
        picture.over = { [unowned self] c, x, y in
            let line = y * Double(picture.image?.height ?? lines) / Double(lines)
            for (i, w) in writes.enumerated() where w.line < lines {
                // (Those at the right-hand side are between the lines.)
                c.paint(WriteKind(w.register).paint, strength)
                c.circle(Double(w.dot) * x, (Double(w.line) + 0.5) * line, radius: i == selected ? 6 : 2.5)
                c.fill()
            }
        }
        let key = WrapBox(spacing: 12)
        for k in WriteKind.allCases {
            key.append(Box(.horizontal, spacing: 5) { DrawingArea(width: 9, height: 9) { c, _, _ in c.color(0, 0, 0, 0.4); c.circle(4.5, 4.5, radius: 4.5); c.fill(); c.paint(k.paint); c.circle(4.5, 4.5, radius: 3.7); c.fill() }.align(vertical: GTK_ALIGN_CENTER); Label(k.rawValue, style: "caption") })
        }
        let dots = Scale(value: 1, range: 0...1, step: 0.05) { [unowned self] in strength = $0; picture.area.queueDraw() }.drawValue(false).size(width: 130).tooltip("Dots").accessibleLabel("Dots")
        table.column("Line, dot", width: 80) { [unowned self] in "\(writes[$0].line), \(writes[$0].dot)" }
        table.column("Register", expand: true) { [unowned self] in writes[$0].name }
        table.column("Value", width: 64, monospace: true) { [unowned self] in String(format: writes[$0].register < 0x40 ? "$%02X" : "$%04X", writes[$0].value) }
        table.column("By", width: 52) { [unowned self] in writes[$0].dma ? "DMA" : "" }
        table.onSelectionChanged { [unowned self] in selected = $0.first; picture.area.queueDraw() }
        let left = Box(.vertical) { picture.area.style("screen"); Box(.horizontal, spacing: 12) { key.expand(horizontal: true); dots }.margin(10) }
        let right = Box(.vertical) { Box(.vertical, spacing: 10) { ChipsWindow.layers(); total }.margin(12); ScrolledWindow(table).expand() }.size(width: 340)
        widget = Paned(.horizontal, start: left, end: right, position: 720).resizes(start: true, end: false).keep(self)
        poll(widget, { 200 }, { { s in
            let l = s.object("picture_log", ["max": 3000]), p = s.picture()
            let w = (l["changes"] as? [JSON] ?? []).map { w in Write(line: w["line"] as? Int ?? 0, dot: w["dot"] as? Int ?? 0, register: w["register"] as? Int ?? 0, name: w["name"] as? String ?? "", value: w["value"] as? Int ?? 0, dma: w["dma"] as? Bool ?? false) }
            return Shot(image: p.image, lines: p.lines, writes: w, total: l["total"] as? Int ?? w.count)
        } }) { [unowned self] (s: Shot) in
            total.text = "\(s.total) writes to the picture’s chip last frame"
            lines = s.lines
            if s.writes != writes { writes = s.writes; table.reload(count: writes.count) }
            if let i = s.image { picture.shape = 4 / 3 * Double(i.height) / Double(i.width) }
            picture.show(s.image)
        }
        widget.onUnmap { Machine.shared.host?.send { _ = try? $0.command("options", ["logPicture": false]) } }
    }
}
