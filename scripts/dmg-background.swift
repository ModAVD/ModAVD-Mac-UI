// Draw the Finder backdrop at both scales with system fonts, without opening Finder.
import AppKit

let size = NSSize(width: 688, height: 410)
let folder = URL(fileURLWithPath: CommandLine.arguments[1], isDirectory: true)
let local = CommandLine.arguments[2] == "local"
let ink = NSColor(srgbRed: 0.065, green: 0.11, blue: 0.20, alpha: 1)
let muted = NSColor(srgbRed: 0.27, green: 0.34, blue: 0.46, alpha: 1)
let blue = NSColor(srgbRed: 0.09, green: 0.31, blue: 0.91, alpha: 1)
let edge = NSColor(srgbRed: 0.84, green: 0.88, blue: 0.94, alpha: 1)

func rect(_ x: CGFloat, _ y: CGFloat, _ w: CGFloat, _ h: CGFloat) -> NSRect {
    NSRect(x: x, y: size.height - y - h, width: w, height: h)
}

func label(_ value: String, x: CGFloat, top: CGFloat, pt: CGFloat,
           weight: NSFont.Weight = .regular, color: NSColor, right: Bool = false) {
    let attributes: [NSAttributedString.Key: Any] = [
        .font: NSFont.systemFont(ofSize: pt, weight: weight), .foregroundColor: color,
    ]
    let text = NSString(string: value)
    let bounds = text.size(withAttributes: attributes)
    let point = NSPoint(x: right ? x - bounds.width : x, y: size.height - top - bounds.height)
    text.draw(at: point, withAttributes: attributes)
}

func render(_ scale: Int) throws {
    let image = NSBitmapImageRep(bitmapDataPlanes: nil,
        pixelsWide: Int(size.width) * scale, pixelsHigh: Int(size.height) * scale,
        bitsPerSample: 8, samplesPerPixel: 4, hasAlpha: true, isPlanar: false,
        colorSpaceName: .deviceRGB, bytesPerRow: 0, bitsPerPixel: 0)!
    image.size = size
    NSGraphicsContext.saveGraphicsState()
    let context = NSGraphicsContext(bitmapImageRep: image)!
    NSGraphicsContext.current = context
    let background = NSColor(srgbRed: 0.938, green: 0.958, blue: 0.998, alpha: 1)
    NSGradient(starting: background, ending: .white)!.draw(in: rect(0, 0, size.width, size.height), angle: 90)
    label("ModAVD", x: 40, top: 27, pt: 30, weight: .bold, color: ink)
    label("Apple Silicon", x: 648, top: 39, pt: 14, weight: .semibold, color: blue, right: true)
    label("将 ModAVD 拖入「应用程序」", x: 40, top: 73, pt: 16, weight: .medium, color: ink)
    label("Drag ModAVD to Applications", x: 648, top: 76, pt: 14, color: muted, right: true)
    edge.setFill()
    rect(40, 111, 608, 1).fill()
    rect(40, 315, 608, 1).fill()
    let arrow = NSBezierPath()
    arrow.move(to: NSPoint(x: 300, y: 210))
    arrow.line(to: NSPoint(x: 388, y: 210))
    arrow.move(to: NSPoint(x: 370, y: 228))
    arrow.line(to: NSPoint(x: 388, y: 210))
    arrow.line(to: NSPoint(x: 370, y: 192))
    arrow.lineCapStyle = .round
    arrow.lineJoinStyle = .round
    arrow.lineWidth = 4.0
    blue.setStroke()
    arrow.stroke()
    label("打开后按 ⌘O 选择已准备好的工作区", x: 40, top: 336, pt: 15, weight: .medium, color: ink)
    label("Press ⌘O to choose a prepared workspace.", x: 40, top: 361, pt: 13, color: muted)
    if local {
        label("本机测试版 · 未公证", x: 648, top: 336, pt: 14, weight: .medium, color: muted, right: true)
        label("Local build · Unnotarized", x: 648, top: 361, pt: 13, color: muted, right: true)
    }
    context.flushGraphics()
    NSGraphicsContext.restoreGraphicsState()
    let file = scale == 1 ? "Install.png" : "Install@2x.png"
    try image.representation(using: .png, properties: [:])!.write(to: folder.appendingPathComponent(file))
}

try render(1)
try render(2)
