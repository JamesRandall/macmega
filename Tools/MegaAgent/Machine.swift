import Foundation
import MegaKit

/// What agent tools and the debug adapter drive: a console of their own, or the app's.
public protocol AgentMachine: AnyObject {
    /// Uses the console between slices of emulation. Fails if there's no cartridge in.
    func use<T>(_ body: @escaping (Mega) throws -> T) throws -> T
    /// Runs on for up to so many emulated seconds, with this on a port.
    /// Returns why the debugger stopped it, if it did.
    func advance(seconds: Double, input: PadState?, port: Int) throws -> [String: Any]?
    /// The console's its own to run, between calls. (An app can be paused.)
    func setRunning(_ running: Bool) throws
    var isRunning: Bool { get }
    /// Runs at its own speed for as long as `going` says (it’s asked many
    /// times a second), or until it’s stopped. Returns why the debugger did.
    func runOn(while going: () -> Bool) throws -> [String: Any]?
    /// Ends an `advance` early.
    func interrupt()
    /// Puts a cartridge in and switches on, as the user would. Says what it is.
    func open(_ path: String, region: String) throws -> Any
}

public let noCartridge = MegaError("There’s no cartridge in: use “open” first.")

/// A console without a window, which only runs when asked.
public final class HeadlessMachine: AgentMachine, @unchecked Sendable {
    private var mega: Mega?
    private let lock = NSRecursiveLock()

    public init() {}

    public func use<T>(_ body: @escaping (Mega) throws -> T) throws -> T {
        lock.lock(); defer { lock.unlock() }
        guard let mega else { throw noCartridge }
        return try body(mega)
    }

    /// (From another thread, to stop a long run.)
    private var interrupted = false
    public func interrupt() { interrupted = true }

    public func advance(seconds: Double, input: PadState?, port: Int) throws -> [String: Any]? {
        lock.lock(); defer { lock.unlock() }
        guard let mega else { throw noCartridge }
        interrupted = false
        if let input { mega.input(port: port, input) }
        defer { if let input { mega.input(port: port, PadState(kind: input.kind)) } }
        let end = mega.now + UInt64(max(0, seconds) * mega.hz)
        var sound = [Int16](repeating: 0, count: 8192)
        while mega.now < end, !interrupted {
            let stop = mega.run(clocks: min(end - mega.now, 1_000_000))
            _ = mega.takeAudio(&sound)
            if stop == .debugger { return mega.object("stop_reason") }
        }
        return nil
    }

    public func runOn(while going: () -> Bool) throws -> [String: Any]? {
        var next = Date()
        while going() {
            if let why = try advance(seconds: 1 / 50.0, input: nil, port: 0) { return why }
            next += 1 / 50.0
            let wait = next.timeIntervalSinceNow
            if wait > 0 { Thread.sleep(forTimeInterval: wait) } else if wait < -0.5 { next = Date() }
        }
        return nil
    }

    public func setRunning(_ running: Bool) throws {
        if running { throw MegaError("This console has no window, so it only runs while a tool runs it: use “run”.") }
    }
    public var isRunning: Bool { false }

    public func open(_ path: String, region: String) throws -> Any {
        let s = try Mega(path: path, region: region)
        lock.lock(); defer { lock.unlock() }
        mega = s
        return try s.command("cartridge")
    }
}

/// Source that's assembled as it's opened.
public func isSource(_ path: String) -> Bool { ["s", "asm", "68k", "x68"].contains((path as NSString).pathExtension.lowercased()) }

public enum AgentPaths {
    #if os(Linux)
    /// The XDG data folder's.
    public static var supportDirectory: String {
        let data = ProcessInfo.processInfo.environment["XDG_DATA_HOME"].flatMap { $0.hasPrefix("/") ? $0 : nil } ?? NSHomeDirectory() + "/.local/share"
        return data + "/MacMega"
    }
    #else
    public static var supportDirectory: String { NSHomeDirectory() + "/Library/Application Support/MacMega" }
    #endif
}
