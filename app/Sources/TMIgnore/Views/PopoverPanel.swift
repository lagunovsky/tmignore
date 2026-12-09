import AppKit

class PopoverPanel: NSPanel {
    var onClose: (() -> Void)?

    init() {
        super.init(
            contentRect: NSRect(x: 0, y: 0, width: 250, height: 100),
            styleMask: [.borderless, .nonactivatingPanel],
            backing: .buffered,
            defer: true
        )

        isOpaque = false
        backgroundColor = .clear
        level = .popUpMenu
        collectionBehavior = [.canJoinAllSpaces, .fullScreenAuxiliary]
        isMovable = false
        hidesOnDeactivate = false
        hasShadow = true
        // The panel never activates the app, and AppKit hides tooltips in inactive apps
        allowsToolTipsWhenApplicationIsInactive = true
    }

    // Close when clicking outside
    override var canBecomeKey: Bool { true }

    override func resignKey() {
        super.resignKey()
        close()
    }

    override func close() {
        super.close()
        onClose?()
    }

    func show(relativeTo button: NSStatusBarButton) {
        guard let buttonWindow = button.window else { return }

        let buttonFrame = button.convert(button.bounds, to: nil)
        let screenFrame = buttonWindow.convertToScreen(buttonFrame)

        // Position below the button, centered, but kept on screen for icons near the edge
        let panelWidth = frame.width
        var originX = screenFrame.midX - panelWidth / 2
        if let visible = buttonWindow.screen?.visibleFrame {
            originX = min(max(originX, visible.minX + 4), visible.maxX - panelWidth - 4)
        }
        let originY = screenFrame.minY - frame.height - 4

        setFrameOrigin(NSPoint(x: originX, y: originY))
        makeKeyAndOrderFront(nil)
    }
}
