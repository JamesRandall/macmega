import MegaKit
import SwiftUI

/// Video memory as it is now: the planes whole, their tiles, the
/// sprites and the colours.
struct VideoView: View {
    enum Tab: String, CaseIterable, Identifiable { case maps = "Planes", tiles = "Tiles", sprites = "Sprites", colours = "Colours"; var id: Self { self } }
    struct Drawn: Sendable { var image: CGImage?, width = 0, height = 0 }
    struct Sprite: Identifiable, Sendable { var id: Int, x: Int, y: Int, width: Int, height: Int, address: Int, palette: Int, priority: Int, flips: String, visible: Bool }
    struct Plane: Sendable { var name: String, address: Int, size: [Int], scroll: [Int]?, used: Bool }
    struct Info: Sendable { var width = 320, height = 224, tall = 8, across = "", down = "", planes: [Plane] = [], sprites: [Sprite] = [], colours: [Int] = [], raw: [Int] = [] }
    @State private var machine = Machine.shared
    @State private var tab: Tab
    @State private var drawn = Drawn()
    @State private var info = Info()
    @State private var plane = "A"
    @State private var address = 0
    @State private var palette = 0
    @State private var zoom = 2.0
    @State private var frame = true
    @State private var selected: Int?
    @State private var chosen = 0
    @State private var at: CGPoint?
    /// The console it last showed.
    @MainActor private(set) static weak var answered: EmulatorHost?
    init(tab: Tab = .maps) { _tab = State(initialValue: tab) }

    private var what: (String, [String: any Sendable]) {
        switch tab {
        case .maps: ("map", ["plane": plane])
        case .tiles: ("tiles", ["address": address, "palette": palette, "columns": 16, "rows": 64])
        case .sprites: ("sprites", [:])
        case .colours: ("palette", [:])
        }
    }

    var body: some View {
        HSplitView {
            Group { if tab == .colours { colours } else { picture } }
                .frame(minWidth: 460, maxWidth: .infinity, minHeight: 420, maxHeight: .infinity).background(Color(white: 0.12))
            side.frame(minWidth: 290, idealWidth: 310, maxWidth: 380)
        }
        .navigationTitle("Video Memory")
        .navigationSubtitle(subtitle)
        .toolbar {
            ToolbarItem(placement: .principal) { Picker("Show", selection: $tab) { ForEach(Tab.allCases) { Text($0.rawValue).tag($0) } }.pickerStyle(.segmented) }
            ToolbarItem { Picker("Zoom", selection: $zoom) { ForEach([0.5, 1, 2, 3, 4], id: \.self) { Text("\($0.formatted())×").tag($0) } } }
            ToolbarItem { Button { copy() } label: { Label("Copy", systemImage: "doc.on.doc") }.help("Copy the picture") }
        }
        .onChange(of: machine.consoles) { (drawn, info, selected, address, palette) = (Drawn(), Info(), nil, 0, 0) }
        .task(id: "\(machine.consoles) \(tab) \(plane) \(address) \(palette)") {
            while !Task.isCancelled {
                let (w, a) = what
                let h = machine.host
                if let r = try? await h?.answer({ s in (Self.draw(s, w, a), Self.look(s)) }) {
                    if Task.isCancelled { return }
                    Self.answered = h
                    (drawn, info) = r
                }
                try? await Task.sleep(for: .milliseconds(machine.paused ? 300 : 100))
            }
        }
        .overlay { if !machine.isOn { ContentUnavailableView("The console’s off", systemImage: "power") } }
    }

    nonisolated private static func draw(_ s: Mega, _ what: String, _ a: [String: any Sendable]) -> Drawn {
        guard let p = s.picture(of: what, a) else { return Drawn() }
        return Drawn(image: CGImage.pixels(p.pixels, width: p.width, height: p.height, alpha: true), width: p.width, height: p.height)
    }
    nonisolated private static func look(_ s: Mega) -> Info {
        let h = s.object("hardware"), p = h["picture"] as? JSON ?? [:]
        var i = Info(width: p["width"] as? Int ?? 320, height: p["height"] as? Int ?? 224, tall: p["double"] as? Bool == true ? 16 : 8, across: p["scrollsAcross"] as? String ?? "", down: p["scrollsDown"] as? String ?? "")
        i.planes = (h["planes"] as? [JSON] ?? []).map { Plane(name: $0["name"] as? String ?? "", address: $0["address"] as? Int ?? 0, size: $0["size"] as? [Int] ?? [64, 32], scroll: $0["scroll"] as? [Int], used: $0["used"] as? Bool ?? true) }
        i.sprites = s.list("sprites").map { d in
            let n = { (k: String) in d[k] as? Int ?? 0 }
            let f = (d["flipX"] as? Bool == true ? "↔" : "") + (d["flipY"] as? Bool == true ? "↕" : "")
            return Sprite(id: n("number"), x: n("x"), y: n("y"), width: n("width"), height: n("height"), address: n("address"), palette: n("palette"), priority: n("priority"), flips: f, visible: d["visible"] as? Bool ?? false)
        }
        i.colours = (s.picture(of: "palette")?.pixels ?? []).map { Int($0 & 0xFF) << 16 | Int($0 & 0xFF00) | Int($0 >> 16 & 0xFF) }
        let hex = Array((s.object("peek", ["space": "cram", "address": 0, "length": 128])["hex"] as? String ?? "").filter(\.isHexDigit))
        i.raw = stride(from: 0, to: hex.count - 3, by: 4).map { Int(String(hex[$0..<$0 + 4]), radix: 16) ?? 0 }
        return i
    }

    private var subtitle: String {
        guard machine.isOn else { return "" }
        guard let p = at, tab != .colours else { return info.planes.isEmpty ? "" : "\(info.width) × \(info.height)" }
        let (x, y) = (Int(p.x), Int(p.y))
        switch tab {
        case .tiles:
            let at = address + (y / info.tall * 16 + x / 8) * info.tall * 4
            return String(format: "Tile $%03X, at $%04X", at / (info.tall * 4) & 0x7FF, at & 0xFFFF)
        case .sprites: return "Sprite \(y / max(1, drawn.height / 5) * 16 + x / max(1, drawn.width / 16))"
        default: return "\(x), \(y)"
        }
    }

    private var picture: some View {
        ScrollView([.horizontal, .vertical]) {
            ZStack(alignment: .topLeading) {
                if let i = drawn.image { Image(decorative: i, scale: 1).resizable().interpolation(.none).frame(width: Double(drawn.width) * zoom, height: Double(drawn.height) * zoom) }
                if tab == .maps, frame, plane != "Window" { screen }
                if tab == .sprites, let n = selected {
                    let (w, h) = (Double(drawn.width) / 16 * zoom, Double(drawn.height) / 5 * zoom)
                    Rectangle().strokeBorder(.tint, lineWidth: 2).frame(width: w, height: h).offset(x: Double(n % 16) * w, y: Double(n / 16) * h)
                }
            }
            .background(Color(white: 0.2))
            .contentShape(Rectangle())
            .onContinuousHover { if case .active(let p) = $0 { at = CGPoint(x: p.x / zoom, y: p.y / zoom) } else { at = nil } }
            .onTapGesture { p in
                if tab == .sprites, drawn.width > 0 { selected = min(79, Int(p.y / zoom) / max(1, drawn.height / 5) * 16 + Int(p.x / zoom) / max(1, drawn.width / 16)) }
            }
            .clipped()
            .padding(16)
        }
    }

    /// What of the plane's on the screen: it goes round.
    private var screen: some View {
        let s = info.planes.first { $0.name == plane }?.scroll ?? [0, 0], w = max(1, drawn.width), h = max(1, drawn.height)
        // (Across, it's the plane that's moved, and not the screen.)
        let x = ((-s[0] % w) + w) % w, y = ((s[1] % h) + h) % h
        return ForEach(0..<4) { i in
            Rectangle().strokeBorder(.yellow, lineWidth: 1.5).frame(width: Double(info.width) * zoom, height: Double(info.height * info.tall / 8) * zoom).offset(x: Double(x - i % 2 * w) * zoom, y: Double(y - i / 2 * h) * zoom)
        }.allowsHitTesting(false)
    }

    private var colours: some View {
        LazyVGrid(columns: Array(repeating: GridItem(.flexible(), spacing: 3), count: 16), spacing: 3) {
            ForEach(Array(info.colours.enumerated()), id: \.offset) { n, c in
                RoundedRectangle(cornerRadius: 3).fill(colour(c)).aspectRatio(1.4, contentMode: .fit)
                    .overlay { if n == chosen { RoundedRectangle(cornerRadius: 3).strokeBorder(.white, lineWidth: 2.5) } }
                    .onTapGesture { chosen = n }.accessibilityLabel("Colour \(n)")
            }
        }.padding(20)
    }

    @ViewBuilder private var side: some View {
        switch tab {
        case .maps:
            Form {
                Section {
                    Picker("Plane", selection: $plane) { ForEach(["A", "B", "Window"], id: \.self) { Text($0).tag($0) } }.pickerStyle(.segmented)
                    if let b = info.planes.first(where: { $0.name == plane }) {
                        LabeledContent("Kept at", value: String(format: "$%04X", b.address))
                        LabeledContent("Tiles", value: "\(b.size[0]) × \(b.size[1])")
                        if let s = b.scroll {
                            LabeledContent("Scrolled", value: "\(s[0]), \(s[1])")
                            LabeledContent("Across by", value: info.across)
                            LabeledContent("Down by", value: info.down)
                        } else { LabeledContent("Now", value: b.used ? "in front of plane A" : "not used") }
                    }
                    Toggle("Show what’s on the screen", isOn: $frame)
                }
                Section { LayerSwitches() } footer: { Text("The yellow frame’s where the top line is. Each line can be scrolled by itself, and a program can move it all on the way down.").foregroundStyle(.secondary) }
            }.formStyle(.grouped)
        case .tiles:
            Form {
                Section {
                    LabeledContent("From", value: String(format: "$%04X", address))
                    Stepper("A page", value: $address, in: 0...0xF000, step: 0x1000)
                    Stepper("A row", value: $address, in: 0...0xFE00, step: 0x200)
                    Picker("Palette", selection: $palette) { ForEach(0..<4) { Text("\($0)").tag($0) } }.pickerStyle(.segmented)
                }
                Section { Text("A tile says nothing of its colours: whatever shows it chooses one of the four palettes. The planes and the sprites share them.").foregroundStyle(.secondary) }
            }.formStyle(.grouped)
        case .sprites:
            Table(info.sprites, selection: $selected) {
                TableColumn("") { s in Text("\(s.id)").foregroundStyle(s.visible ? .primary : .tertiary) }.width(26)
                TableColumn("Where") { s in Text("\(s.x), \(s.y)").foregroundStyle(s.visible ? .primary : .tertiary) }.width(80)
                TableColumn("Size") { s in Text("\(s.width)×\(s.height)") }.width(42)
                TableColumn("Tile") { s in Text(String(format: "$%04X", s.address)).monospaced() }.width(48)
                TableColumn("Pal") { s in Text("\(s.palette)") }.width(24)
                TableColumn("") { s in Text(s.flips) }.width(24)
            }.monospacedDigit()
        case .colours:
            Form {
                Section("Colour \(chosen)") {
                    let c = info.colours.indices.contains(chosen) ? info.colours[chosen] : 0, k = info.raw.indices.contains(chosen) ? info.raw[chosen] : 0
                    RoundedRectangle(cornerRadius: 8).fill(colour(c)).frame(height: 70)
                    LabeledContent("Red, green, blue", value: "\(k >> 1 & 7), \(k >> 5 & 7), \(k >> 9 & 7)")
                    LabeledContent("As it’s kept", value: String(format: "$%04X", k))
                    ColorPicker("Change it", selection: Binding(get: { colour(c) }, set: { change($0) }), supportsOpacity: false)
                }
                Section { Text("Palette \(chosen / 16), colour \(chosen % 16)." + (chosen % 16 == 0 ? " A tile’s colour 0 is clear, so this one’s only seen if it’s the backdrop." : "")).foregroundStyle(.secondary) }
            }.formStyle(.grouped)
        }
    }

    private func change(_ c: Color) {
        guard let n = NSColor(c).usingColorSpace(.sRGB) else { return }
        let v = [n.redComponent, n.greenComponent, n.blueComponent].enumerated().reduce(0) { $0 | Int(($1.element * 7).rounded()) << ($1.offset * 4 + 1) }
        machine.debugger.run("poke", ["space": "cram", "address": chosen * 2, "value": v, "size": 2])
    }
    private func copy() {
        guard let i = drawn.image else { return }
        NSPasteboard.general.clearContents()
        NSPasteboard.general.writeObjects([NSImage(cgImage: i, size: .zero)])
    }
}

func colour(_ rgb: Int) -> Color { Color(red: Double(rgb >> 16 & 255) / 255, green: Double(rgb >> 8 & 255) / 255, blue: Double(rgb & 255) / 255) }
