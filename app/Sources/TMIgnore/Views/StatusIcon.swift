import AppKit

/// The menu bar icon: the same glyph as the app icon (Resources/Glyph.svg,
/// turned into PDFs by scripts/make-icon.swift) as a template image.
enum StatusIcon {
    static let idle = glyph("StatusIcon") ?? symbol("clock.arrow.trianglehead.counterclockwise.rotate.90")
    /// While scanning, the folder's clock gives way to arrows going round.
    static let scanning = glyph("StatusIconScanning") ?? symbol("arrow.triangle.2.circlepath")

    /// The PDFs come at their menu bar size (15 pt high), with the dashes put on
    /// the pixel grid for that size, so they are shown as they are.
    private static func glyph(_ name: String) -> NSImage? {
        guard let url = Bundle.main.url(forResource: name, withExtension: "pdf"),
            let image = NSImage(contentsOf: url)
        else { return nil }
        image.isTemplate = true
        image.accessibilityDescription = "TMIgnore"
        return image
    }

    private static func symbol(_ name: String) -> NSImage {
        let image =
            NSImage(systemSymbolName: name, accessibilityDescription: "TMIgnore")?
            .withSymbolConfiguration(NSImage.SymbolConfiguration(pointSize: 14, weight: .medium)) ?? NSImage()
        image.isTemplate = true
        return image
    }
}
