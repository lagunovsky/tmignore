import AppKit

/// Layer-backed view whose colors follow the light/dark appearance.
/// Layer colors are plain CGColors and don't update by themselves when the appearance changes.
final class ColorView: NSView {
    var backgroundColor: NSColor = .clear {
        didSet { applyColors() }
    }

    override init(frame frameRect: NSRect) {
        super.init(frame: frameRect)
        wantsLayer = true
    }

    convenience init(backgroundColor: NSColor) {
        self.init(frame: .zero)
        self.backgroundColor = backgroundColor
        applyColors()
    }

    required init?(coder _: NSCoder) {
        fatalError("init(coder:) has not been implemented")
    }

    override func viewDidChangeEffectiveAppearance() {
        super.viewDidChangeEffectiveAppearance()
        applyColors()
    }

    /// The hover tint rows and section headers show under the pointer.
    func setHighlighted(_ highlighted: Bool) {
        NSAnimationContext.runAnimationGroup { context in
            context.duration = 0.15
            context.allowsImplicitAnimation = true
            backgroundColor = highlighted ? .overlay(0.1) : .clear
        }
    }

    private func applyColors() {
        effectiveAppearance.performAsCurrentDrawingAppearance {
            layer?.backgroundColor = backgroundColor.cgColor
        }
    }
}

extension NSColor {
    /// Translucent overlay that reads as a tint in both appearances: white in dark mode, black in light.
    /// Built with a provider because `withAlphaComponent` on a system color freezes it to whatever
    /// appearance is current at creation time.
    static func overlay(_ alpha: CGFloat) -> NSColor {
        NSColor(name: nil) { appearance in
            let isDark = appearance.bestMatch(from: [.darkAqua, .aqua]) == .darkAqua
            return (isDark ? Self.white : Self.black).withAlphaComponent(alpha)
        }
    }
}
