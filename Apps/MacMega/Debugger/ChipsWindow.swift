import MegaKit
import SwiftUI

/// Everything inside: the picture and what changes on its way down, the
/// sound, and what's being copied.
struct ChipsWindow: View {
    enum Tab: String, CaseIterable, Identifiable { case raster = "Raster", sound = "Sound", copying = "DMA", everything = "The Rest"; var id: Self { self } }
    @State private var machine = Machine.shared
    @State private var tab: Tab
    init(tab: Tab = .raster) { _tab = State(initialValue: tab) }
    private var d: DebuggerModel { machine.debugger }

    var body: some View {
        let _ = d.hardwareNumber
        Group {
            switch tab {
            case .raster: RasterView(h: d.hardware)
            case .sound: SoundView(h: d.hardware)
            case .copying: CopyingView(h: d.hardware)
            case .everything:
                ScrollView { HStack(alignment: .top, spacing: 40) { PictureRows(h: d.hardware); VStack(alignment: .leading, spacing: 16) { PlaneRows(h: d.hardware); InterruptRows(h: d.hardware) } }.padding(20) }
            }
        }
        .frame(minWidth: 760, maxWidth: .infinity, minHeight: 480, maxHeight: .infinity)
        .navigationTitle("Hardware")
        .navigationSubtitle(machine.isOn ? machine.paused ? "Paused" : "Running" : "The console’s off")
        .toolbar { ToolbarItem(placement: .principal) { Picker("Show", selection: $tab) { ForEach(Tab.allCases) { Text($0.rawValue).tag($0) } }.pickerStyle(.segmented) } }
        .onAppear { d.watchers += 1; d.wantsHardware += 1; d.refresh() }
        .onDisappear { d.watchers -= 1; d.wantsHardware -= 1 }
        .disabled(!machine.isOn)
    }
}

/// Asks for something again and again, while it's looked at.
struct Polling<T: Sendable>: ViewModifier {
    let every: Duration
    let ask: @Sendable (Mega) throws -> T
    let take: (T) -> Void
    func body(content: Content) -> some View {
        content.task(id: Machine.shared.consoles) {
            while !Task.isCancelled {
                if let v = try? await Machine.shared.host?.answer(ask), !Task.isCancelled { take(v) }
                try? await Task.sleep(for: every)
            }
        }
    }
}
extension View {
    func polling<T: Sendable>(_ every: Duration, _ ask: @escaping @Sendable (Mega) throws -> T, _ take: @escaping (T) -> Void) -> some View { modifier(Polling(every: every, ask: ask, take: take)) }
}

private func part(_ h: JSON, _ k: String) -> JSON { h[k] as? JSON ?? [:] }
private func names(_ v: Any?) -> String { let l = v as? [String] ?? []; return l.isEmpty ? "none" : l.joined(separator: ", ") }
private func yes(_ v: Any?) -> Bool { v as? Bool ?? false }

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
    var colour: Color { switch self { case .colour: .yellow; case .scroll: .cyan; case .plane: .green; case .mode: .pink; case .memory: .orange; case .other: .white } }
}

/// The last frame, with a dot wherever a register was written.
private struct RasterView: View {
    let h: JSON
    struct Write: Identifiable, Sendable { var id: Int, line: Int, dot: Int, register: Int, name: String, value: Int, dma: Bool }
    struct Shot: Sendable { var image: CGImage?, width: Int, lines: Int, writes: [Write], total: Int }
    @State private var shot: Shot?
    @State private var dots = 1.0
    @State private var selection: Int?
    var body: some View {
        HSplitView {
            VStack(spacing: 0) {
                GeometryReader { g in
                    ZStack(alignment: .topLeading) {
                        if let s = shot, let i = s.image {
                            Image(decorative: i, scale: 1).resizable().interpolation(.none)
                            Canvas { c, size in
                                let (x, y) = (size.width / Double(max(1, s.width)), size.height / Double(s.lines))
                                for w in s.writes where w.line < s.lines {
                                    // (Those at the right-hand side are between the lines.)
                                    let r = w.id == selection ? 6.0 : 2.5, px = Double(w.dot) * x - r
                                    c.fill(Path(ellipseIn: CGRect(x: px, y: (Double(w.line) + 0.5) * y - r, width: r * 2, height: r * 2)), with: .color(WriteKind(w.register).colour))
                                }
                            }.opacity(dots)
                        }
                    }.frame(width: g.size.width, height: g.size.height)
                }.aspectRatio(4 / 3, contentMode: .fit).frame(maxWidth: .infinity, maxHeight: .infinity).background(.black)
                HStack {
                    ForEach(WriteKind.allCases, id: \.self) { k in Label { Text(k.rawValue) } icon: { Circle().fill(k.colour).frame(width: 9, height: 9) }.font(.caption) }
                    Spacer()
                    Slider(value: $dots, in: 0...1) { Text("Dots") }.frame(width: 150)
                }.padding(10)
            }.frame(minWidth: 460, maxWidth: .infinity)
            VStack(alignment: .leading, spacing: 0) {
                VStack(alignment: .leading, spacing: 10) {
                    LayerSwitches()
                    Text("\(shot?.total ?? 0) writes to the picture’s chip last frame").font(.caption).foregroundStyle(.secondary)
                }.padding(12)
                Table(shot?.writes ?? [], selection: $selection) {
                    TableColumn("Line, dot") { w in Text("\(w.line), \(w.dot)").monospacedDigit() }.width(70)
                    TableColumn("Register") { w in Text(w.name) }.width(130)
                    TableColumn("Value") { w in Text(String(format: w.register < 0x40 ? "$%02X" : "$%04X", w.value)).monospaced() }.width(48)
                    TableColumn("By") { w in Text(w.dma ? "DMA" : "").foregroundStyle(.secondary) }.width(48)
                }
            }.frame(minWidth: 280, idealWidth: 310, maxWidth: 380)
        }
        .polling(.milliseconds(200), { s in
            let l = s.object("picture_log", ["max": 3000]), p = s.picture()
            let w = (l["changes"] as? [JSON] ?? []).enumerated().map { i, w in
                Write(id: i, line: w["line"] as? Int ?? 0, dot: w["dot"] as? Int ?? 0, register: w["register"] as? Int ?? 0, name: w["name"] as? String ?? "", value: w["value"] as? Int ?? 0, dma: w["dma"] as? Bool ?? false)
            }
            return Shot(image: p.image, width: p.width, lines: p.lines, writes: w, total: l["total"] as? Int ?? w.count)
        }, { shot = $0 })
        .onDisappear { Machine.shared.host?.send { _ = try? $0.command("options", ["logPicture": false]) } }
    }
}

/// Planes and sprites, to take away and put back.
struct LayerSwitches: View {
    @State private var machine = Machine.shared
    var body: some View {
        ChipGroup("Layers") {
            HStack(spacing: 5) {
                ForEach(Array(["Plane A", "Plane B", "Window", "Sprites"].enumerated()), id: \.offset) { i, n in
                    let off = machine.hiddenLayers >> i & 1 == 1
                    Button { machine.hide(layers: machine.hiddenLayers ^ 1 << i) } label: { Text(n).font(.caption.bold()).strikethrough(off).foregroundStyle(off ? .red : .primary).padding(.horizontal, 6).padding(.vertical, 4).background(.quaternary, in: RoundedRectangle(cornerRadius: 5)) }
                        .buttonStyle(.plain).help(off ? "Draw \(n) again" : "Don’t draw \(n)")
                }
            }
        }
    }
}

struct PictureRows: View {
    let h: JSON
    var body: some View {
        let p = part(h, "picture"), s = part(h, "sprites")
        ChipGroup("The Picture") {
            ChipRow("Size", "\(p["width"] ?? 0) × \(p["height"] ?? 0)\(yes(p["double"]) ? ", twice the lines" : yes(p["interlaced"]) ? ", interlaced" : "")")
            ChipRow("Line, dot", "\(p["line"] ?? 0) of \(p["lines"] ?? 0), \(p["dot"] ?? 0)")
            ChipRow("Frame", "\(p["frame"] ?? 0)")
            ChipRow("Display", yes(p["display"]) ? "on" : "off")
            ChipRow("Shadow and highlight", yes(p["shadows"]) ? "on" : "off")
            HStack {
                Text("Backdrop").foregroundStyle(.secondary)
                Spacer()
                let c = Int(u32(p["backdropColour"]))
                RoundedRectangle(cornerRadius: 3).fill(colour((c & 0xFF) << 16 | c & 0xFF00 | c >> 16 & 0xFF)).frame(width: 26, height: 13)
                Text("colour \(p["backdrop"] as? Int ?? 0)").monospacedDigit()
            }.font(.callout)
            ChipRow("Scrolls across", p["scrollsAcross"] as? String ?? "")
            ChipRow("Scrolls down", p["scrollsDown"] as? String ?? "")
            ChipRow("Sprites", "\(s["perLine"] ?? 0) a line, of \(s["limit"] ?? 0)\(yes(s["tooMany"]) ? ", too many on a line" : "")\(yes(s["touching"]) ? ", touching" : "")")
            ChipRow("Video address", String(format: "%@ $%04X, adding %d", p["target"] as? String ?? "", p["address"] as? Int ?? 0, p["increment"] as? Int ?? 0))
        }
    }
}

private struct PlaneRows: View {
    let h: JSON
    var body: some View {
        let sprites = part(h, "sprites"), picture = part(h, "picture")
        ForEach(Array((h["planes"] as? [JSON] ?? []).enumerated()), id: \.offset) { _, b in
            let z = b["size"] as? [Int] ?? [0, 0]
            ChipGroup(b["name"] as? String == "Window" ? "The Window" : "Plane \(b["name"] ?? "")") {
                ChipRow("Map", String(format: "$%04X, %d×%d", b["address"] as? Int ?? 0, z[0], z[1]))
                if let s = b["scroll"] as? [Int] { ChipRow("Scrolled", "\(s[0]), \(s[1])") } else {
                    let a = part(b, "across"), d = part(b, "down")
                    ChipRow("Now", yes(b["used"]) ? "\(yes(a["right"]) ? "right of" : "left of") column \(a["from"] ?? 0), \(yes(d["below"]) ? "below" : "above") row \(d["from"] ?? 0)" : "not used")
                }
            }
        }
        ChipGroup("Tables") {
            ChipRow("Sprites", String(format: "$%04X", sprites["address"] as? Int ?? 0))
            ChipRow("Scrolling", String(format: "$%04X", picture["scrollAddress"] as? Int ?? 0))
        }
    }
}

struct InterruptRows: View {
    let h: JSON
    var body: some View {
        let i = part(h, "interrupts"), z = part(h, "z80")
        ChipGroup("Interrupts") {
            ChipRow("Each picture", "\(yes(i["vertical"]) ? "on" : "off")\(yes(i["verticalWaiting"]) ? ", waiting" : "")")
            ChipRow("Lines", "\(yes(i["line"]) ? "every \(i["every"] ?? 0)" : "off")\(yes(i["lineWaiting"]) ? ", waiting" : "")")
            ChipRow("From outside", yes(i["external"]) ? "on" : "off")
        }
        ChipGroup("The Z80") {
            ChipRow("Now", yes(z["reset"]) ? "held in reset" : yes(z["busTaken"]) ? "stopped: the 68000 has its bus" : yes(z["halted"]) ? "waiting for an interrupt" : "running")
            ChipRow("Its window on", "$" + hexa(u32(z["bank"])))
        }
        ChipGroup("Controllers") {
            ForEach(Array((h["pads"] as? [JSON] ?? []).enumerated()), id: \.offset) { n, p in ChipRow("Port \(n + 1), \(["pad": "six buttons", "pad3": "three buttons", "none": "nothing"][p["kind"] as? String ?? ""] ?? "mouse")", names(p["buttons"])) }
        }
        if let b = h["banks"] as? [Int] { ChipGroup("The Cartridge’s Banks") { ChipRow("Of 512 KB", b.map(String.init).joined(separator: " ")) } }
    }
}

/// The eleven voices, to look at and to silence.
struct VoicesView: View {
    let h: JSON
    var compact = false
    private static let short = ["1", "2", "3", "4", "5", "6", "DAC", "P1", "P2", "P3", "N"]
    var body: some View {
        let l = part(h, "sound")["voices"] as? [JSON] ?? []
        Text(compact ? "Click a voice to silence it." : "Six of FM, the sixth of which can be samples, and four of the older chip’s. Click one to silence it.").font(.caption).foregroundStyle(.secondary)
        HStack(spacing: compact ? 4 : 14) {
            ForEach(Array(l.enumerated()), id: \.offset) { n, v in
                let muted = yes(v["muted"]), kind = v["kind"] as? String ?? "", name = v["name"] as? String ?? ""
                // (A sample's level is as it goes by: from 0 to 256.)
                let level = Double(v["level"] as? Int ?? 0) / (kind == "dac" ? 256 : 1023)
                Button { Machine.shared.mute(voices: l.enumerated().reduce(0) { $0 | (yes($1.element["muted"]) ? 1 << $1.offset : 0) } ^ 1 << n) } label: {
                    VStack(spacing: 3) {
                        ZStack(alignment: .bottom) {
                            RoundedRectangle(cornerRadius: 4).fill(.quaternary)
                            RoundedRectangle(cornerRadius: 4).fill(muted ? Color.gray : kind == "fm" ? Theme.blue : kind == "dac" ? .orange : Theme.red).frame(height: (compact ? 40 : 120) * min(1, max(0, level)))
                        }.frame(height: compact ? 40 : 120)
                        Text(compact ? Self.short[min(n, 10)] : name).font(.caption.bold()).lineLimit(1).minimumScaleFactor(0.7).strikethrough(muted).foregroundStyle(muted ? .red : .primary)
                    }.contentShape(Rectangle())
                }.buttonStyle(.plain).help(name).accessibilityLabel("\(name)\(muted ? ", silenced" : "")")
            }
        }
    }
}

private struct SoundView: View {
    let h: JSON
    struct Voice: Identifiable { var id: Int, d: JSON }
    @State private var channel = 0
    var body: some View {
        let s = part(h, "sound"), all = (s["voices"] as? [JSON] ?? []).enumerated().map { Voice(id: $0, d: $1) }
        let n = { (v: JSON, k: String) in v[k] as? Int ?? 0 }
        ScrollView {
            VStack(alignment: .leading, spacing: 18) {
                VoicesView(h: h)
                HStack(alignment: .top, spacing: 40) {
                    Grid(alignment: .leading, horizontalSpacing: 18, verticalSpacing: 5) {
                        GridRow { ForEach(["Voice", "Now", "Pitch", "Side", "With"], id: \.self) { Text($0).foregroundStyle(.secondary) } }
                        Divider()
                        ForEach(all) { v in
                            let side = v.d["volume"] as? [Int] ?? [0, 0], fm = v.d["kind"] as? String == "fm"
                            GridRow {
                                Text(v.d["name"] as? String ?? "")
                                Text(v.id == 5 && yes(s["dac"]) ? "it’s the DAC" : v.d["phase"] as? String ?? "")
                                Text(v.id == 6 ? "" : "\(Int(v.d["hz"] as? Double ?? 0)) Hz").monospacedDigit()
                                Text(side[0] > 0 ? side[1] > 0 ? "both" : "left" : side[1] > 0 ? "right" : "neither")
                                Text(fm ? "algorithm \(n(v.d, "algorithm")), feedback \(n(v.d, "feedback"))" : v.id == 6 ? "\(n(v.d, "output"))" : v.id == 10 ? yes(v.d["white"]) ? "white noise" : "a buzz" : "period \(n(v.d, "period"))")
                            }.font(.callout)
                        }
                    }
                    ChipGroup("All Together") {
                        ChipRow("Channel 3", ["ordinary", "a pitch for each operator", "timer A plays it", "a pitch for each operator"][n(s, "special") & 3])
                        ForEach(Array((s["timers"] as? [JSON] ?? []).enumerated()), id: \.offset) { i, t in ChipRow("Timer \(["A", "B"][i & 1])", "\(n(t, "count"))\(yes(t["over"]) ? ", gone off" : "")") }
                    }.frame(maxWidth: 280)
                }
                ChipGroup("Operators") {
                    Picker("Channel", selection: $channel) { ForEach(0..<6) { Text("FM \($0 + 1)").tag($0) } }.pickerStyle(.segmented).labelsHidden().frame(maxWidth: 420)
                    let ops = all.indices.contains(channel) ? all[channel].d["operators"] as? [JSON] ?? [] : []
                    Grid(alignment: .leading, horizontalSpacing: 18, verticalSpacing: 5) {
                        GridRow { ForEach(["", "Now", "Envelope", "Level", "Multiple", "Detune", "Attack", "Decay", "Sustain", "Release", "With"], id: \.self) { Text($0).foregroundStyle(.secondary) } }
                        ForEach(Array(ops.enumerated()), id: \.offset) { i, o in
                            GridRow {
                                Text("\(i + 1)\(yes(o["heard"]) ? ", heard" : "")").foregroundStyle(yes(o["heard"]) ? Theme.sky : .primary)
                                Text(o["phase"] as? String ?? "")
                                Text("\(n(o, "envelope"))")
                                Text("\(n(o, "level"))")
                                Text(n(o, "multiple") == 0 ? "½" : "\(n(o, "multiple"))")
                                Text("\(n(o, "detune") & 4 != 0 ? "−" : "")\(n(o, "detune") & 3)")
                                Text("\(n(o, "attack"))")
                                Text("\(n(o, "decay"))")
                                Text("\(n(o, "sustain")) to \(n(o, "sustainLevel"))")
                                Text("\(n(o, "release"))")
                                Text([yes(o["tremolo"]) ? "tremolo" : "", n(o, "ssg") & 8 != 0 ? "SSG \(n(o, "ssg") & 7)" : ""].filter { !$0.isEmpty }.joined(separator: ", "))
                            }.font(.callout).monospacedDigit()
                        }
                    }
                }
            }.padding(20)
        }
    }
}

private struct CopyingView: View {
    let h: JSON
    var body: some View {
        let d = part(h, "dma"), kind = d["running"] as? String ?? "off", l = h["copies"] as? [JSON] ?? []
        let name = ["memory": "from the 68000’s memory", "fill": "filling", "copy": "within video memory"]
        ScrollView {
            VStack(alignment: .leading, spacing: 20) {
                ChipGroup("Now") {
                    ChipRow("DMA", !yes(d["on"]) ? "switched off" : kind == "off" ? "on, and idle" : name[kind] ?? kind)
                    if kind != "off" { ChipRow("To go", "\(d["left"] ?? 0)") }
                    ChipRow("From", "$" + hexa(u32(d["source"])))
                }.frame(maxWidth: 340)
                ChipGroup("Copied Last Frame") {
                    if l.isEmpty { Text("Nothing").foregroundStyle(.secondary) }
                    Grid(alignment: .leading, horizontalSpacing: 22, verticalSpacing: 4) {
                        ForEach(Array(l.prefix(200).enumerated()), id: \.offset) { _, c in
                            let k = c["kind"] as? String ?? "", n = c["length"] as? Int ?? 0
                            GridRow {
                                Text("line \(c["line"] as? Int ?? 0)").foregroundStyle(.secondary)
                                Text("\(n) \(k == "memory" ? "word" : "byte")\(n == 1 ? "" : "s")")
                                Text(k == "fill" ? "a fill" : "$" + hexa(u32(c["from"]))).monospaced()
                                Text(String(format: "to %@ $%04X", c["target"] as? String ?? "", c["to"] as? Int ?? 0))
                            }.font(.callout).monospacedDigit()
                        }
                    }
                }
            }.frame(maxWidth: .infinity, alignment: .leading).padding(20)
        }
    }
}
