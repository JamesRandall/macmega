// Draws the app icon's layers:  swiftc Tools/icon/draw.swift -o build/draw-icon && build/draw-icon
// (Apps/MacMega/Resources/AppIcon.icon/icon.json puts them together.)
import AppKit

let out = URL(fileURLWithPath: "Apps/MacMega/Resources/AppIcon.icon/Assets")
let size = 1024.0
func layer(_ name: String, _ draw: (CGContext) -> Void) {
    let c = CGContext(data: nil, width: Int(size), height: Int(size), bitsPerComponent: 8, bytesPerRow: 0, space: CGColorSpace(name: CGColorSpace.sRGB)!, bitmapInfo: CGImageAlphaInfo.premultipliedLast.rawValue)!
    draw(c)
    try! NSBitmapImageRep(cgImage: c.makeImage()!).representation(using: .png, properties: [:])!.write(to: out.appendingPathComponent(name + ".png"))
}
func colour(_ r: Double, _ g: Double, _ b: Double, _ a: Double = 1) -> CGColor { CGColor(srgbRed: r, green: g, blue: b, alpha: a) }
func circle(_ c: CGContext, _ p: CGPoint, _ r: Double) { c.addEllipse(in: CGRect(x: p.x - r, y: p.y - r, width: r * 2, height: r * 2)) }
func shade(_ c: CGContext, _ a: CGColor, _ b: CGColor, from: CGPoint, to: CGPoint) {
    c.drawLinearGradient(CGGradient(colorsSpace: CGColorSpace(name: CGColorSpace.sRGB)!, colors: [a, b] as CFArray, locations: [0, 1])!, start: from, end: to, options: [.drawsBeforeStartLocation, .drawsAfterEndLocation])
}
let moon = CGPoint(x: 512, y: 560), radius = 300.0, shore = 400.0

// A moon in bands, going down behind the sea.
layer("moon") { c in
    c.saveGState()
    c.clip(to: CGRect(x: 0, y: shore, width: size, height: size))
    var y = moon.y + radius, tall = 170.0, gap = 12.0
    while y > shore + 12 { c.addRect(CGRect(x: 0, y: y - tall, width: size, height: tall)); y -= tall + gap; tall *= 0.62; gap += 5 }
    c.clip()
    circle(c, moon, radius); c.clip()
    shade(c, colour(1, 0.80, 0.42), colour(0.90, 0.10, 0.20), from: CGPoint(x: 512, y: moon.y + radius), to: CGPoint(x: 512, y: shore))
    c.restoreGState()
}

// The sea, each line of it slid by its own amount, as the console did it.
layer("sea") { c in
    let wide = [560.0, 640, 500, 700, 420, 300], slide = [0.0, 46, -58, 34, -26, 40]
    for i in 0..<6 {
        let r = CGRect(x: 512 - wide[i] / 2 + slide[i], y: shore - 52 - Double(i) * 52, width: wide[i], height: 30)
        c.saveGState()
        c.addPath(CGPath(roundedRect: r, cornerWidth: 15, cornerHeight: 15, transform: nil)); c.clip()
        let f = Double(i) / 6
        shade(c, colour(0.95 - f * 0.75, 0.25 + f * 0.2, 0.32 + f * 0.65), colour(0.30, 0.45, 1), from: CGPoint(x: r.midX, y: 0), to: CGPoint(x: r.midX + 330, y: 0))
        c.restoreGState()
    }
}

// The pad's three buttons, across the front.
layer("buttons") { c in
    for i in 0..<3 {
        let p = CGPoint(x: 512 + Double(i - 1) * 236, y: 470 + Double(i - 1) * 62), r = 98.0
        c.saveGState()
        circle(c, p, r); c.clip()
        shade(c, colour(0.96, 0.22, 0.28), colour(0.62, 0.02, 0.10), from: CGPoint(x: p.x, y: p.y + r), to: CGPoint(x: p.x, y: p.y - r))
        c.restoreGState()
        c.saveGState()
        circle(c, p, r - 13); c.clip()
        shade(c, colour(0.24, 0.25, 0.30), colour(0.02, 0.02, 0.05), from: CGPoint(x: p.x - 30, y: p.y + r), to: CGPoint(x: p.x + 30, y: p.y - r))
        c.restoreGState()
    }
}
