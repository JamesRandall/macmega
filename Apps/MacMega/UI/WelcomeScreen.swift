import SwiftUI

/// The first thing MacMega shows (unless Settings says otherwise): its
/// three parts, the console, the Game Library and the debugger, and things
/// worth trying. (After MacBeeb's and MacArch's.)
struct WelcomeScreen: View {
    static let title = "Welcome to MacMega"
    @AppStorage(LaunchScreen.key, store: AppSettings.store) private var launch = LaunchScreen.preference
    @State private var library = GameLibrary.shared
    @State private var unseen = WhatsNew.unseen

    var body: some View {
        VStack(alignment: .leading, spacing: 26) {
            hero
            HStack(alignment: .top, spacing: 18) { consoleCard; gamesCard; debugCard }
                .fixedSize(horizontal: false, vertical: true)
            explore
            footer
        }
        .padding(.horizontal, 36).padding(.top, 30).padding(.bottom, 22)
        .frame(width: 1060)
        .background(HomeBackground())
        .preferredColorScheme(.dark)
        .dropDestination(for: URL.self) { urls, _ in
            guard let u = urls.first(where: Machine.canOpen) else { return false }
            go { Machine.shared.open(u) }
            return true
        }
    }

    private func go(_ action: () -> Void) {
        action()
        Windows.dismiss?(id: Windows.ID.welcome.rawValue)
    }

    // MARK: Hero

    private var hero: some View {
        HStack(alignment: .center, spacing: 32) {
            VStack(alignment: .leading, spacing: 12) {
                Text("Welcome to").font(.title2.weight(.medium)).foregroundStyle(.secondary)
                Text("MacMega")
                    .font(.system(size: 64, weight: .heavy, design: .rounded))
                    .foregroundStyle(LinearGradient(colors: [.white, Color(white: 0.78)], startPoint: .top, endPoint: .bottom))
                Text("The Mega Drive, or the Genesis, on your Mac. Put a cartridge in and play, look through your library, or take the whole machine apart while it runs.")
                    .font(.title3).foregroundStyle(.secondary)
                    .fixedSize(horizontal: false, vertical: true)
                    .frame(maxWidth: 470, alignment: .leading)
                ButtonRow().padding(.top, 4)
            }
            Spacer(minLength: 0)
            NightFlightScreen().frame(width: 400, height: 250)
        }
    }

    // MARK: The three parts

    private var consoleCard: some View {
        WelcomeCard(colour: Theme.red, symbol: "gamecontroller", title: "The Console",
                    blurb: "Japanese, American or European, whichever the cartridge wants. Plug in a controller, or play from the keyboard, and use your mouse as the mouse. Rewind when it goes wrong.") {
            CartridgeArt()
        } actions: {
            if let g = library.recent.first {
                Button { go { Machine.shared.open(g.url, resume: Machine.shared.hasResume(g.url)) } } label: {
                    Label("Continue \(g.title)", systemImage: "play.fill").lineLimit(1).frame(maxWidth: .infinity)
                }
                .buttonStyle(.bordered).controlSize(.large)
                .help("Pick up where you left off")
            }
            Button { if let u = Included.all[0].url { go { Machine.shared.open(u) } } } label: { Label("Try a Demo", systemImage: "sparkles.tv").frame(maxWidth: .infinity) }
                .buttonStyle(.bordered).controlSize(.large)
                .help("One of the programs that come with MacMega")
            Button { let m = Machine.shared; m.openCartridge(); if m.isOn { go {} } } label: { Label("Open a Cartridge…", systemImage: "square.and.arrow.down").frame(maxWidth: .infinity) }
                .buttonStyle(.borderedProminent).tint(Theme.red).controlSize(.large)
                .help("A ROM: MD, GEN, BIN or SMD, zipped or not. Or 68000 source")
        }
    }

    private var gamesCard: some View {
        WelcomeCard(colour: Theme.blue, symbol: "books.vertical", title: "Game Library",
                    blurb: "Drag in your ROMs, or a whole folder of them, and they’re sorted, named and ready. With the Mega Classics, a Top 25 to look out on your shelves.") {
            CoverFan()
        } actions: {
            Button { go { Windows.open(.library) } } label: { Label("Browse Games", systemImage: "gamecontroller").frame(maxWidth: .infinity) }
                .buttonStyle(.borderedProminent).tint(Theme.blue).controlSize(.large)
        }
    }

    private var debugCard: some View {
        WelcomeCard(colour: Theme.sky, symbol: "ladybug", title: "The Debugger",
                    blurb: "Step forwards, or backwards. Watch memory, look inside video memory, silence a voice, hide a plane, patch code as it runs, and see which routine is eating the frame.") {
            CodeArt()
        } actions: {
            Button { go { Windows.open(.console); Windows.open(.video) } } label: { Label("Look at Video Memory", systemImage: "square.grid.3x3.square").frame(maxWidth: .infinity) }
                .buttonStyle(.bordered).controlSize(.large)
            Button { go { Windows.open(.console); Windows.open(.debugger) } } label: { Label("Open the Debugger", systemImage: "hammer").frame(maxWidth: .infinity) }
                .buttonStyle(.borderedProminent).tint(Theme.sky).controlSize(.large)
        }
    }

    // MARK: Explore

    private var explore: some View {
        VStack(alignment: .leading, spacing: 10) {
            Text("Things to Try").font(.headline).foregroundStyle(.secondary)
            HStack(spacing: 12) {
                ExploreTile(symbol: "brain", colour: Theme.sky, title: "Let an AI drive", detail: "Connect an agent with MCP") { Windows.open(.agentSetup) }
                ExploreTile(symbol: "lightbulb", colour: .yellow, title: "Shine a lamp", detail: "Shadow and highlight") { if let u = Included.all[1].url { go { Machine.shared.open(u) } } }
                ExploreTile(symbol: "hammer", colour: .orange, title: "Write something", detail: "Open 68000 source, and it runs") {
                    if let u = Included.all[2].url { go { Machine.shared.open(u); Windows.open(.debugger) } }
                }
                ExploreTile(symbol: "gift", colour: Theme.red, title: "What’s new in \(WhatsNew.version)", detail: "Everything in this version", badge: unseen ? "New" : nil) {
                    unseen = false
                    Windows.open(.whatsNew)
                }
            }
        }
    }

    private var footer: some View {
        HStack(spacing: 10) {
            Text("When MacMega opens, show").foregroundStyle(.secondary)
            Picker("When MacMega opens, show", selection: $launch) { ForEach(LaunchScreen.allCases) { Text($0.title).tag($0) } }.labelsHidden().fixedSize()
            Spacer()
            Text("Window ▸ Welcome to MacMega brings this back.").font(.callout).foregroundStyle(.tertiary)
        }
    }
}

// MARK: - Pieces

private struct WelcomeCard<Art: View, Actions: View>: View {
    let colour: Color
    let symbol: String
    var fallback: String?
    let title: String
    let blurb: String
    @ViewBuilder var art: Art
    @ViewBuilder var actions: Actions
    @State private var hovering = false

    var body: some View {
        VStack(alignment: .leading, spacing: 14) {
            art.frame(height: 132).frame(maxWidth: .infinity).clipShape(RoundedRectangle(cornerRadius: 12))
            HStack(spacing: 8) {
                Image(systemName: NSImage(systemSymbolName: symbol, accessibilityDescription: nil) == nil ? fallback ?? "square" : symbol).foregroundStyle(colour)
                Text(title).font(.title2.weight(.bold))
            }
            Text(blurb).font(.callout).foregroundStyle(.secondary).fixedSize(horizontal: false, vertical: true)
            Spacer(minLength: 0)
            VStack(spacing: 8) { actions }
        }
        .padding(16)
        .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .topLeading)
        .background { RoundedRectangle(cornerRadius: 18).fill(.white.opacity(hovering ? 0.085 : 0.055)) }
        .overlay {
            RoundedRectangle(cornerRadius: 18)
                .strokeBorder(LinearGradient(colors: [colour.opacity(hovering ? 0.9 : 0.45), .white.opacity(0.06)], startPoint: .top, endPoint: .bottom), lineWidth: 1.5)
        }
        .shadow(color: colour.opacity(hovering ? 0.35 : 0), radius: 22)
        .scaleEffect(hovering ? 1.012 : 1)
        .animation(.snappy(duration: 0.2), value: hovering)
        .onHover { hovering = $0 }
    }
}

private struct ExploreTile: View {
    let symbol: String, colour: Color, title: String, detail: String
    var badge: String?
    let action: () -> Void
    @State private var hovering = false

    var body: some View {
        Button(action: action) {
            HStack(spacing: 12) {
                Image(systemName: symbol).font(.title2).foregroundStyle(colour).frame(width: 30)
                VStack(alignment: .leading, spacing: 2) {
                    Text(title).font(.callout.weight(.semibold)).lineLimit(1)
                    Text(detail).font(.caption).foregroundStyle(.secondary).lineLimit(1)
                }
                Spacer(minLength: 0)
                if let badge { Text(badge).font(.caption.weight(.bold)).padding(.horizontal, 7).padding(.vertical, 3).background(colour, in: Capsule()) }
            }
            .padding(12)
            .frame(maxWidth: .infinity)
            .background(.white.opacity(hovering ? 0.09 : 0.05), in: RoundedRectangle(cornerRadius: 12))
            .overlay { RoundedRectangle(cornerRadius: 12).strokeBorder(colour.opacity(hovering ? 0.7 : 0), lineWidth: 1.5) }
            .contentShape(RoundedRectangle(cornerRadius: 12))
        }
        .buttonStyle(.plain)
        .onHover { hovering = $0 }
        .animation(.snappy(duration: 0.15), value: hovering)
    }
}

private struct HomeBackground: View {
    var body: some View {
        ZStack {
            Theme.night
            RadialGradient(colors: [Theme.blue.opacity(0.42), .clear], center: UnitPoint(x: 0.05, y: 0), startRadius: 0, endRadius: 520)
            RadialGradient(colors: [Theme.red.opacity(0.2), .clear], center: UnitPoint(x: 1, y: 0.15), startRadius: 0, endRadius: 560)
            RadialGradient(colors: [Theme.blue.opacity(0.2), .clear], center: UnitPoint(x: 0.5, y: 1.1), startRadius: 0, endRadius: 600)
        }
        .ignoresSafeArea()
    }
}

/// The pad's row of three, in black with a red ring.
struct ButtonRow: View {
    var size = 20.0
    var body: some View {
        HStack(spacing: size * 0.55) {
            ForEach(["A", "B", "C"], id: \.self) { l in
                Circle().fill(RadialGradient(colors: [Color(white: 0.34), Color(white: 0.07)], center: UnitPoint(x: 0.35, y: 0.25), startRadius: 0, endRadius: size))
                    .frame(width: size * 1.35, height: size * 1.35)
                    .overlay { Circle().strokeBorder(Theme.red, lineWidth: size * 0.09) }
                    .overlay { Text(l).font(.system(size: size * 0.7, weight: .heavy, design: .rounded)).foregroundStyle(.white.opacity(0.9)) }
            }
        }
        .accessibilityHidden(true)
    }
}

/// A cartridge, going in.
private struct CartridgeArt: View {
    var body: some View {
        TimelineView(.animation(minimumInterval: 1 / 30)) { c in
            let t = c.date.timeIntervalSinceReferenceDate
            ZStack(alignment: .bottom) {
                LinearGradient(colors: [Theme.red.opacity(0.4), Theme.blue.opacity(0.12)], startPoint: .topLeading, endPoint: .bottomTrailing)
                ZStack(alignment: .top) {
                    UnevenRoundedRectangle(topLeadingRadius: 26, topTrailingRadius: 26).fill(LinearGradient(colors: [Color(white: 0.24), Color(white: 0.08)], startPoint: .top, endPoint: .bottom))
                        .overlay { UnevenRoundedRectangle(topLeadingRadius: 26, topTrailingRadius: 26).strokeBorder(.white.opacity(0.14), lineWidth: 1) }
                    RoundedRectangle(cornerRadius: 5)
                        .fill(LinearGradient(colors: [Theme.blue, Theme.night], startPoint: .top, endPoint: .bottom))
                        .overlay(alignment: .bottom) { VStack(spacing: 2.5) { ForEach(0..<4) { i in Rectangle().fill(Theme.red.opacity(0.35 + 0.2 * Double(i))).frame(height: 1.5 + Double(i)) } }.padding(.bottom, 7) }
                        .overlay(alignment: .top) { ButtonRow(size: 13).padding(.top, 10) }
                        .clipShape(RoundedRectangle(cornerRadius: 5))
                        .frame(width: 118, height: 66).padding(.top, 13)
                }
                .frame(width: 158, height: 112)
                .shadow(color: .black.opacity(0.5), radius: 10, y: 4)
                .offset(y: 4 + 5 * sin(t * 1.3))
                Rectangle().fill(Color(white: 0.11)).frame(height: 20).overlay(alignment: .top) { Rectangle().fill(.black).frame(width: 178, height: 5) }
            }
        }
        .accessibilityHidden(true)
    }
}

/// Some covers, fanned out: the user's own, or the Classics'.
private struct CoverFan: View {
    @State private var library = GameLibrary.shared
    var body: some View {
        ZStack {
            LinearGradient(colors: [Theme.blue.opacity(0.42), Theme.night.opacity(0.1)], startPoint: .topLeading, endPoint: .bottomTrailing)
            let mine = library.games.filter { library.cover($0) != nil }.prefix(5)
            ForEach(0..<5) { i in
                let place = Double(i) - 2
                Group {
                    if mine.count >= 5 { CoverView(game: mine[i]) } else { DrawnCover(classic: Classic.all[[6, 3, 1, 2, 17][i]]) }
                }
                .frame(width: 84, height: 84)
                .clipShape(RoundedRectangle(cornerRadius: 5))
                .shadow(color: .black.opacity(0.5), radius: 6, y: 3)
                .rotationEffect(.degrees(place * 9), anchor: .bottom)
                .offset(x: place * 42, y: abs(place) * 7 + 6)
                .zIndex(-abs(place))
            }
        }
        .accessibilityHidden(true)
    }
}

/// Code scrolling past a breakpoint.
private struct CodeArt: View {
    static let code = ["movem.l d0-d7/a0-a6,-(sp)", "lea     Ship,a0", "move.w  Speed,d0", "add.w   d0,(a0)", "bsr     DrawSprites", "tst.w   Lives", "beq.s   GameOver", "move.l  #$40000003,(a5)", "dbra    d7,Next", "movem.l (sp)+,d0-d7/a0-a6", "stop    #$2500", "bra.s   Loop"]
    var body: some View {
        TimelineView(.periodic(from: .now, by: 0.8)) { c in
            let n = Int(c.date.timeIntervalSinceReferenceDate / 0.8)
            ZStack(alignment: .leading) {
                LinearGradient(colors: [Theme.sky.opacity(0.3), Theme.blue.opacity(0.06)], startPoint: .topLeading, endPoint: .bottomTrailing)
                VStack(alignment: .leading, spacing: 2) {
                    ForEach(0..<7) { row in
                        let i = (n + row) % Self.code.count
                        HStack(spacing: 8) {
                            Circle().fill(i == 4 ? Theme.red : .clear).frame(width: 8, height: 8)
                            Text(String(format: "%06X", 0x1A40 + i * 4)).foregroundStyle(.white.opacity(0.35))
                            Text(Self.code[i]).foregroundStyle(row == 3 ? Color.black : .white.opacity(0.85)).lineLimit(1)
                            Spacer(minLength: 0)
                        }
                        .padding(.horizontal, 12)
                        .background(row == 3 ? Theme.sky : .clear)
                    }
                }
                .font(.system(size: 11.5, weight: .medium, design: .monospaced))
            }
        }
        .accessibilityHidden(true)
    }
}

/// What the console was good at: every line of a plane scrolled by its own
/// amount, two planes deep, and a lot going on in front.
struct NightFlightScreen: View {
    private static let across = 100
    /// Skylines, for ever: heights by column.
    private static func hills(_ x: Int, _ a: Double, _ b: Double, _ tall: Double) -> Double { (sin(Double(x) * a) + sin(Double(x) * b + 1.7) * 0.6 + 1.6) / 3.2 * tall }

    var body: some View {
        TimelineView(.animation(minimumInterval: 1 / 30)) { c in
            let t = c.date.timeIntervalSinceReferenceDate.truncatingRemainder(dividingBy: 3600)
            Canvas { g, size in
                let across = Self.across, px = size.width / Double(across), down = Int(size.height / px) + 1, shore = Int(Double(down) * 0.62)
                func dot(_ x: Int, _ y: Int, _ w: Int, _ h: Int, _ c: Color) { g.fill(Path(CGRect(x: Double(x) * px, y: Double(y) * px, width: Double(w) * px + 0.5, height: Double(h) * px + 0.5)), with: .color(c)) }
                // Night, down to a red horizon, a few lines to a colour.
                for y in stride(from: 0, to: shore, by: 3) {
                    let f = Double(y) / Double(shore)
                    dot(0, y, across, 3, Color(red: 0.02 + pow(f, 3) * 0.8, green: 0.03 + f * 0.1, blue: 0.16 + f * 0.34 - pow(f, 5) * 0.3))
                }
                for i in 0..<46 {
                    let x = (i * 37 + 11) % across, y = (i * 23 + 5) % (shore * 3 / 4), blink = (Int(t * 3) + i) % 11 == 0
                    dot(x, y, 1, 1, .white.opacity(blink ? 0.25 : 0.5 + 0.4 * Double(i % 3) / 2))
                }
                // The moon, in bands.
                let moon = (x: 70, y: shore - 13, r: 11)
                for y in -moon.r...moon.r where y < 2 || y % 3 != 0 {
                    let w = Int(Double(moon.r * moon.r - y * y).squareRoot() + 2)
                    dot(moon.x - w, moon.y + y, w * 2, 1, Color(red: 1, green: 0.62 - Double(y + moon.r) * 0.02, blue: 0.42 - Double(y + moon.r) * 0.008))
                }
                // Hills, the near ones faster.
                for (speed, a, b, tall, colour) in [(4.0, 0.11, 0.23, 12.0, Color(red: 0.16, green: 0.08, blue: 0.32)), (11, 0.17, 0.41, 8, Color(red: 0.05, green: 0.04, blue: 0.17))] {
                    for x in 0..<across { let h = Int(Self.hills(x + Int(t * speed), a, b, tall)) + 1; dot(x, shore - h, 1, h, colour) }
                }
                // The sea: every line has its own speed.
                for y in shore..<down {
                    let deep = Double(y - shore) / Double(down - shore)
                    dot(0, y, across, 1, Color(red: 0.03 + (1 - deep) * 0.12, green: 0.06 + (1 - deep) * 0.05, blue: 0.3 + deep * 0.18))
                    let gap = 5 + Int(deep * 22), long = 2 + Int(deep * 9), at = Int(t * (6 + deep * 60)) + y * 13
                    for x in 0..<across where (x + at) % gap < long && (y - shore) % 2 == 0 { dot(x, y, 1, 1, Theme.sky.opacity(0.14 + deep * 0.3)) }
                    let wide = 9 - Int(deep * 5) + Int(sin(t * 3 + Double(y) * 1.9) * 2)
                    if y % 2 == 0 { dot(moon.x - wide, y, wide * 2, 1, Color(red: 1, green: 0.45, blue: 0.35).opacity(0.75 - deep * 0.5)) }
                }
                // Somebody out late.
                let sx = 24 + Int(sin(t * 0.7) * 6), sy = shore - 16 + Int(sin(t * 1.1) * 5), flame = 2 + Int(t * 20) % 3
                dot(sx - 7 - flame, sy + 1, flame, 1, Color(red: 1, green: 0.8, blue: 0.3))
                dot(sx - 7, sy, 12, 3, Color(white: 0.86))
                dot(sx - 7, sy + 2, 12, 1, Color(white: 0.5))
                dot(sx + 5, sy + 1, 4, 1, Color(white: 0.95))
                dot(sx - 7, sy - 3, 3, 3, Theme.red)
                dot(sx - 3, sy + 3, 6, 1, Theme.red)
                dot(sx - 1, sy - 1, 4, 1, Theme.sky)
                for i in 0..<3 { let x = sx + 12 + (Int(t * 70) + i * 26) % 78; dot(x, sy + 1, 4, 1, Color(red: 1, green: 0.9, blue: 0.5)) }
                var y = 0.0
                while y < size.height { g.fill(Path(CGRect(x: 0, y: y, width: size.width, height: 1)), with: .color(.black.opacity(0.18))); y += 3 }
            }
        }
        .clipShape(RoundedRectangle(cornerRadius: 14))
        .overlay { RoundedRectangle(cornerRadius: 14).strokeBorder(.white.opacity(0.14), lineWidth: 1) }
        .padding(10)
        .background(RoundedRectangle(cornerRadius: 20).fill(Color(white: 0.09)).shadow(color: .black.opacity(0.6), radius: 18, y: 8))
        .shadow(color: Theme.blue.opacity(0.45), radius: 30)
        .accessibilityElement()
        .accessibilityLabel("A small ship over the sea at night, with the hills going past")
    }
}

/// What MacMega shows when it opens.
enum LaunchScreen: String, CaseIterable, Identifiable {
    case welcome, console, library
    var id: String { rawValue }
    static let key = "launchScreen"
    var title: String {
        switch self {
        case .welcome: "The Welcome Screen"
        case .console: "The Console"
        case .library: "The Game Library"
        }
    }
    static var preference: LaunchScreen { AppSettings.store.string(forKey: key).flatMap(LaunchScreen.init) ?? .welcome }
    nonisolated static let atLaunch: LaunchScreen = AppSettings.store.string(forKey: key).flatMap(LaunchScreen.init) ?? .welcome
}

/// With the welcome screen as the opening screen, MacMega's a place to
/// come back to: closing the last other window brings it back, and closing
/// that quits.
@MainActor
enum WelcomeReturn {
    static func start() {
        NotificationCenter.default.addObserver(forName: NSWindow.willCloseNotification, object: nil, queue: .main) { note in
            let title = (note.object as? NSWindow)?.title
            MainActor.assumeIsolated {
                guard LaunchScreen.preference == .welcome, !AppSettings.isSelfTest else { return }
                Task { @MainActor in
                    try? await Task.sleep(for: .milliseconds(400))
                    guard !NSApp.windows.contains(where: { $0.isVisible && !($0 is NSPanel) && $0.styleMask.contains(.titled) }) else { return }
                    if title == WelcomeScreen.title { NSApp.terminate(nil) } else { Windows.open(.welcome) }
                }
            }
        }
    }
}
