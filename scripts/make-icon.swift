// Builds both icons from one glyph, app/Sources/TMIgnore/Resources/Glyph.svg
// (a dashed folder that stays out of the backup, with the Time Machine clock):
//
// - AppIcon-master.png: the glyph in white on the green rounded square
// - StatusIcon.pdf: the glyph alone, vector, for the menu bar (a template image)
// - StatusIconScanning.pdf: the same folder with arrows going round in place of
//   the clock (the SVG's "clock" group), shown while a scan runs
//
//   swift scripts/make-icon.swift
//   ./scripts/build-icon.sh
import AppKit

let resources = "app/Sources/TMIgnore/Resources"
guard let svg = try? String(contentsOfFile: "\(resources)/Glyph.svg", encoding: .utf8),
    let glyph = NSImage(data: Data(svg.utf8))
else {
    fatalError("cannot read \(resources)/Glyph.svg")
}

/// The SVG with one of its top-level groups left out.
func svgImage(without group: String) -> NSImage {
    guard let start = svg.range(of: "<g id=\"\(group)\">"),
        let end = svg.range(of: "</g>", range: start.upperBound..<svg.endIndex),
        let image = NSImage(data: Data(svg.replacingCharacters(in: start.lowerBound..<end.upperBound, with: "").utf8))
    else { fatalError("Glyph.svg has no <g id=\"\(group)\"> group") }
    return image
}

/// Each path of the SVG's "folder" group on its own: the dashes.
func folderDashes() -> [NSImage] {
    guard let start = svg.range(of: "<g id=\"folder\">"),
        let end = svg.range(of: "</g>", range: start.upperBound..<svg.endIndex),
        let clockStart = svg.range(of: "<g id=\"clock\">"),
        let clockEnd = svg.range(of: "</g>", range: clockStart.upperBound..<svg.endIndex)
    else { fatalError("Glyph.svg has no folder or clock group") }
    let head = String(svg[..<start.upperBound])
    let tail = "</g>" + String(svg[clockEnd.upperBound...])
    let paths = svg[start.upperBound..<end.lowerBound].components(separatedBy: "<path").dropFirst()
    return paths.map { path in
        guard let image = NSImage(data: Data((head + "<path" + path + tail).utf8)) else {
            fatalError("cannot read a folder path")
        }
        return image
    }
}

/// An image's alpha drawn into a bitmap at a quarter size, rows top down.
struct Coverage {
    static let scale: CGFloat = 0.25
    let width: Int, height: Int, alpha: [UInt8]

    init(_ image: NSImage) {
        width = Int(image.size.width * Self.scale)
        height = Int(image.size.height * Self.scale)
        let rep = NSBitmapImageRep(
            bitmapDataPlanes: nil, pixelsWide: width, pixelsHigh: height,
            bitsPerSample: 8, samplesPerPixel: 4, hasAlpha: true, isPlanar: false,
            colorSpaceName: .deviceRGB, bytesPerRow: width * 4, bitsPerPixel: 32
        )!
        NSGraphicsContext.saveGraphicsState()
        NSGraphicsContext.current = NSGraphicsContext(bitmapImageRep: rep)
        image.draw(in: CGRect(x: 0, y: 0, width: width, height: height))
        NSGraphicsContext.restoreGraphicsState()
        let data = rep.bitmapData!
        alpha = (0..<width * height).map { data[$0 * 4 + 3] }
    }

    /// The drawn pixels, as points in the image's own coordinates (y up).
    var points: [CGPoint] {
        var result: [CGPoint] = []
        for row in 0..<height {
            for column in 0..<width where alpha[row * width + column] > 127 {
                result.append(CGPoint(x: CGFloat(column) / Self.scale, y: CGFloat(height - 1 - row) / Self.scale))
            }
        }
        return result
    }
}

/// The share of an image's drawn pixels that fall inside a circle.
func share(of image: NSImage, inside center: CGPoint, radius: CGFloat) -> Double {
    let points = Coverage(image).points
    let inside = points.filter { hypot($0.x - center.x, $0.y - center.y) < radius }.count
    return points.isEmpty ? 0 : Double(inside) / Double(points.count)
}

/// The box the drawn pixels of an image take up, in its own points.
func drawnBounds(of image: NSImage) -> CGRect {
    let points = Coverage(image).points
    guard let first = points.first else { return .zero }
    let step = 1 / Coverage.scale
    var box = CGRect(origin: first, size: CGSize(width: step, height: step))
    for point in points { box = box.union(CGRect(origin: point, size: CGSize(width: step, height: step))) }
    return box
}

func writePDF(_ name: String, size: CGSize, draw: (CGRect) -> Void) {
    var box = CGRect(origin: .zero, size: size)
    let url = URL(fileURLWithPath: "\(resources)/\(name)") as CFURL
    guard let pdf = CGContext(url, mediaBox: &box, nil) else { fatalError("cannot write \(name)") }
    pdf.beginPDFPage(nil)
    NSGraphicsContext.saveGraphicsState()
    NSGraphicsContext.current = NSGraphicsContext(cgContext: pdf, flipped: false)
    draw(box)
    NSGraphicsContext.restoreGraphicsState()
    pdf.endPDFPage()
    pdf.closePDF()
    print("Wrote \(resources)/\(name)")
}

// MARK: - The glyph, with the clock optionally enlarged

/// How much bigger than in the SVG the clock (and, while scanning, the arrows)
/// is drawn. At 1 the glyph is exactly the SVG. Above 1 it grows from its bottom
/// right corner, which is the glyph's, so the glyph keeps its bounds, and the
/// folder's dashes under it are cut away.
let badgeScale: CGFloat = 1.1
/// Clear space between the badge and the folder's dashes it now covers.
let badgeGap = glyph.size.height * 0.035

let clock = svgImage(without: "folder")
let clockBox = drawnBounds(of: clock)
let anchor = CGPoint(x: clockBox.maxX, y: clockBox.minY)

/// Maps a rect in the SVG's coordinates to where the enlarged badge puts it.
func enlarged(_ rect: CGRect) -> CGRect {
    CGRect(
        x: anchor.x + (rect.minX - anchor.x) * badgeScale,
        y: anchor.y + (rect.minY - anchor.y) * badgeScale,
        width: rect.width * badgeScale,
        height: rect.height * badgeScale
    )
}

let badgeBox = enlarged(clockBox)

// The clock is round: the cut is a circle as tall as the badge, at its right
let cutRadius = badgeBox.height / 2 + badgeGap
let cutCenter = CGPoint(x: badgeBox.maxX - badgeBox.height / 2, y: badgeBox.midY)
/// Dashes a quarter or more under the badge are dropped rather than left as slivers.
let dashes =
    badgeScale > 1
    ? folderDashes().filter { share(of: $0, inside: cutCenter, radius: cutRadius) < 0.25 } : folderDashes()

/// The folder with room cut out round the badge, then the badge drawn into its box.
/// Each dash can be nudged by its own offset, for the menu bar's pixel grid.
func composedGlyph(shifts: [CGSize]? = nil, badge: @escaping (CGRect) -> Void) -> NSImage {
    NSImage(size: glyph.size, flipped: false) { bounds in
        guard let ctx = NSGraphicsContext.current?.cgContext else { return false }
        ctx.saveGState()
        if badgeScale > 1 {
            ctx.addRect(bounds)
            ctx.addEllipse(
                in: CGRect(
                    x: cutCenter.x - cutRadius, y: cutCenter.y - cutRadius,
                    width: cutRadius * 2, height: cutRadius * 2))
            ctx.clip(using: .evenOdd)
        }
        for (index, dash) in dashes.enumerated() {
            let shift = shifts?[index] ?? .zero
            dash.draw(in: bounds.offsetBy(dx: shift.width, dy: shift.height))
        }
        ctx.restoreGState()
        badge(badgeBox)
        return true
    }
}


// MARK: - Menu bar

/// The menu bar icon's height in points: well under the 18 pt of a 14 pt SF
/// Symbol, since the glyph fills its box edge to edge.
let menuBarHeight: CGFloat = 15
let menuBarScale = menuBarHeight / glyph.size.height
let menuBarSize = CGSize(width: (glyph.size.width * menuBarScale).rounded(), height: menuBarHeight)
let menuBarOffsetX = (menuBarSize.width - glyph.size.width * menuBarScale) / 2

/// The dashes' strokes are about a point thick. Left where the SVG puts them, a
/// stroke straddles three Retina pixel rows and draws as a faint smear, so each
/// dash moves (by at most a quarter point) to put its outer edge on the pixel grid.
let dashBoxes = dashes.map(drawnBounds)
/// The glyph's stroke width, read off the straight dashes.
let strokeWidth: CGFloat = {
    let straight = dashBoxes.filter { max($0.width, $0.height) > 1.5 * min($0.width, $0.height) }
    return straight.map { min($0.width, $0.height) }.sorted()[straight.count / 2]
}()

let dashShifts: [CGSize] = {
    let grid: CGFloat = 0.5
    let boxes = dashBoxes
    let thickness = strokeWidth
    let folder = boxes.reduce(boxes[0]) { $0.union($1) }
    func snap(_ value: CGFloat) -> CGFloat { (value / grid).rounded() * grid - value }
    var shifts = boxes.map { box -> CGSize? in
        guard max(box.width, box.height) > 1.3 * thickness else { return nil }  // a fragment
        var shift = CGSize.zero
        if box.height > 1.6 * thickness, box.width < 1.4 * thickness || box.width > 1.6 * thickness {
            let edge = box.midX < folder.midX ? box.minX : box.maxX
            shift.width = snap(menuBarOffsetX + edge * menuBarScale)
        }
        if box.width > 1.6 * thickness, box.height < 1.4 * thickness || box.height > 1.6 * thickness {
            let edge = box.midY < folder.midY ? box.minY : box.maxY
            shift.height = snap(edge * menuBarScale)
        }
        return CGSize(width: shift.width / menuBarScale, height: shift.height / menuBarScale)
    }
    // A fragment moves with the dash it is part of
    for index in shifts.indices where shifts[index] == nil {
        let near = boxes[index].insetBy(dx: -0.3 * thickness, dy: -0.3 * thickness)
        let parent = boxes.indices.first { shifts[$0] != nil && boxes[$0].intersects(near) }
        shifts[index] = parent.flatMap { shifts[$0] } ?? .zero
    }
    return shifts.map { $0 ?? .zero }
}()

func writeMenuBarPDF(_ name: String, _ image: NSImage) {
    writePDF(name, size: menuBarSize) { _ in
        image.draw(
            in: CGRect(
                x: menuBarOffsetX, y: 0, width: glyph.size.width * menuBarScale, height: menuBarHeight))
    }
}

let clockBadge: (CGRect) -> Void = { _ in clock.draw(in: enlarged(CGRect(origin: .zero, size: glyph.size))) }
writeMenuBarPDF("StatusIcon.pdf", composedGlyph(shifts: dashShifts, badge: clockBadge))

/// Two arrows going round clockwise in the clock's circle, drawn with the
/// glyph's own stroke and round ends. (An SF Symbol would match less well, and
/// in a PDF it is a soft mask that vanishes when drawn this small.)
func drawRefreshArrows(in box: CGRect) {
    guard let ctx = NSGraphicsContext.current?.cgContext else { return }
    let headHalfWidth = strokeWidth * 1.35
    let headLength = strokeWidth * 1.5
    let center = CGPoint(x: box.maxX - box.height / 2, y: box.midY)
    let radius = box.height / 2 - headHalfWidth
    func point(_ degrees: CGFloat, _ distance: CGFloat = radius) -> CGPoint {
        let angle = degrees * .pi / 180
        return CGPoint(x: center.x + cos(angle) * distance, y: center.y + sin(angle) * distance)
    }
    ctx.saveGState()
    ctx.setLineWidth(strokeWidth)
    ctx.setLineCap(.round)
    ctx.setLineJoin(.round)
    ctx.setStrokeColor(.black)
    ctx.setFillColor(.black)
    // Each arc runs clockwise (falling angle) from its tail to the head's base
    for (tail, head) in [(CGFloat(165), CGFloat(40)), (CGFloat(345), CGFloat(220))] {
        ctx.addArc(
            center: center, radius: radius, startAngle: tail * .pi / 180, endAngle: head * .pi / 180,
            clockwise: true)
        ctx.strokePath()
        // The head points along the clockwise tangent at its base
        let angle = head * .pi / 180
        let tangent = CGPoint(x: sin(angle), y: -cos(angle))
        let base = point(head)
        let tip = CGPoint(x: base.x + tangent.x * headLength, y: base.y + tangent.y * headLength)
        ctx.move(to: tip)
        ctx.addLine(to: point(head, radius + headHalfWidth))
        ctx.addLine(to: point(head, radius - headHalfWidth))
        ctx.closePath()
        ctx.setLineWidth(strokeWidth * 0.4)
        ctx.drawPath(using: .fillStroke)
        ctx.setLineWidth(strokeWidth)
    }
    ctx.restoreGState()
}

writeMenuBarPDF("StatusIconScanning.pdf", composedGlyph(shifts: dashShifts, badge: drawRefreshArrows))

// MARK: - App icon

let output = "\(resources)/AppIcon-master.png"
let size: CGFloat = 1024
let rep = NSBitmapImageRep(
    bitmapDataPlanes: nil, pixelsWide: Int(size), pixelsHigh: Int(size),
    bitsPerSample: 8, samplesPerPixel: 4, hasAlpha: true, isPlanar: false,
    colorSpaceName: .deviceRGB, bytesPerRow: 0, bitsPerPixel: 0
)!
NSGraphicsContext.saveGraphicsState()
NSGraphicsContext.current = NSGraphicsContext(bitmapImageRep: rep)
let ctx = NSGraphicsContext.current!.cgContext

func color(_ hex: UInt32, _ alpha: CGFloat = 1) -> CGColor {
    CGColor(
        srgbRed: CGFloat((hex >> 16) & 0xFF) / 255,
        green: CGFloat((hex >> 8) & 0xFF) / 255,
        blue: CGFloat(hex & 0xFF) / 255,
        alpha: alpha
    )
}

// Body: the macOS icon grid's 824 pt rounded square, with a soft drop shadow
let body = CGRect(x: 100, y: 100, width: 824, height: 824)
let bodyPath = CGPath(roundedRect: body, cornerWidth: 185, cornerHeight: 185, transform: nil)

ctx.saveGState()
ctx.setShadow(offset: CGSize(width: 0, height: -12), blur: 28, color: color(0x000000, 0.35))
ctx.addPath(bodyPath)
ctx.setFillColor(color(0x1F8F68))
ctx.fillPath()
ctx.restoreGState()

ctx.saveGState()
ctx.addPath(bodyPath)
ctx.clip()
let gradient = CGGradient(
    colorsSpace: CGColorSpace(name: CGColorSpace.sRGB),
    colors: [color(0x3FD08F), color(0x168062)] as CFArray,
    locations: [0, 1]
)!
ctx.drawLinearGradient(gradient, start: CGPoint(x: 512, y: 924), end: CGPoint(x: 512, y: 100), options: [])
// Gentle top highlight
let highlight = CGGradient(
    colorsSpace: CGColorSpace(name: CGColorSpace.sRGB),
    colors: [color(0xFFFFFF, 0.18), color(0xFFFFFF, 0)] as CFArray,
    locations: [0, 1]
)!
ctx.drawLinearGradient(highlight, start: CGPoint(x: 512, y: 924), end: CGPoint(x: 512, y: 600), options: [])
ctx.restoreGState()

// The glyph in white, centred in the square and nudged up a little, which
// reads as centred
let glyphSize = glyph.size
let fit = min(600 / glyphSize.width, 600 / glyphSize.height)
let glyphRect = CGRect(
    x: 512 - glyphSize.width * fit / 2,
    y: 524 - glyphSize.height * fit / 2,
    width: glyphSize.width * fit,
    height: glyphSize.height * fit
)
let white = NSImage(size: glyphRect.size, flipped: false) { bounds in
    composedGlyph(badge: clockBadge).draw(in: bounds)
    NSColor.white.set()
    bounds.fill(using: .sourceIn)
    return true
}
ctx.saveGState()
ctx.setShadow(offset: CGSize(width: 0, height: -6), blur: 14, color: color(0x000000, 0.18))
white.draw(in: glyphRect)
ctx.restoreGState()

NSGraphicsContext.restoreGraphicsState()
try! rep.representation(using: .png, properties: [:])!.write(to: URL(fileURLWithPath: output))
print("Wrote \(output)")
