import AppKit
import Combine

@MainActor
class AppDelegate: NSObject, NSApplicationDelegate {
    private lazy var statusItem = NSStatusBar.system.statusItem(withLength: NSStatusItem.variableLength)
    private let panel = PopoverPanel()
    private let panelController = PanelContentViewController()
    private var dotOverlayView: NSImageView?
    private var model: AppModel { AppModel.shared }
    private var cancellables = Set<AnyCancellable>()

    func applicationDidFinishLaunching(_: Notification) {
        guard ensureSingleInstance() else {
            NSApp.terminate(nil)
            return
        }

        setupStatusItem()
        setupPanel()
        setupBindings()
        #if DEBUG
            if let path = ProcessInfo.processInfo.environment["TMIGNORE_SNAPSHOT"] {
                // Read-only: no scheduling, login item or LaunchAgent changes
                Task { await model.refresh() }
                snapshotPanel(to: path)
                return
            }
        #endif

        _ = Updater.shared
        model.start()
    }

    private func ensureSingleInstance() -> Bool {
        #if DEBUG
            // A snapshot run only renders and quits; the installed copy may keep running
            if ProcessInfo.processInfo.environment["TMIGNORE_SNAPSHOT"] != nil { return true }
        #endif
        guard let bundleID = Bundle.main.bundleIdentifier else { return true }
        let others = NSRunningApplication.runningApplications(withBundleIdentifier: bundleID)
            .filter { $0 != .current }
        if let existing = others.first {
            existing.activate()
            return false
        }
        return true
    }

    private func setupStatusItem() {
        if let button = statusItem.button {
            updateStatusIcon()
            button.action = #selector(handleClick)
            button.sendAction(on: [.leftMouseUp, .rightMouseUp])
        }
    }

    private func setupBindings() {
        model.objectWillChange
            .receive(on: DispatchQueue.main)
            .sink { [weak self] _ in self?.updateStatusIcon() }
            .store(in: &cancellables)
    }

    private func setupPanel() {
        panelController.panel = panel
        panel.contentViewController = panelController
        panel.setContentSize(
            NSSize(width: PanelContentViewController.containerWidth, height: panelController.calculateHeight()))
    }

    private func updateStatusIcon() {
        guard let button = statusItem.button else { return }

        let image = model.isScanning ? StatusIcon.scanning : StatusIcon.idle
        button.image = image
        button.toolTip =
            model.isScanning ? Format.progress(model.progress, background: model.isBackgroundScan) : "TMIgnore"

        dotOverlayView?.removeFromSuperview()
        dotOverlayView = nil

        // Red dot: Full Disk Access is missing, or the last run failed
        guard !model.hasFullDiskAccess || model.lastError != nil else { return }
        let iconSize = image.size
        let dotSize: CGFloat = 5
        let dotImage = NSImage(size: iconSize, flipped: false) { _ in
            NSColor.systemRed.setFill()
            let dotRect = NSRect(
                x: iconSize.width - dotSize + 2,
                y: iconSize.height - dotSize + 2,
                width: dotSize - 2,
                height: dotSize - 2
            )
            NSBezierPath(ovalIn: dotRect).fill()
            return true
        }
        let dotView = NSImageView(image: dotImage)
        dotView.frame = button.bounds
        dotView.autoresizingMask = [.width, .height]
        button.addSubview(dotView)
        dotOverlayView = dotView
    }

    @objc private func handleClick() {
        guard let event = NSApp.currentEvent else { return }
        if event.type == .rightMouseUp {
            model.scanNow()
        } else {
            togglePanel(showAdvanced: event.modifierFlags.contains(.option))
        }
    }

    private func togglePanel(showAdvanced: Bool) {
        guard let button = statusItem.button else { return }
        if panel.isVisible {
            panel.close()
        } else {
            // Full Disk Access or the config may have changed meanwhile
            Task { await model.refresh() }
            panelController.showAdvancedOptions = showAdvanced
            panel.setContentSize(
                NSSize(width: PanelContentViewController.containerWidth, height: panelController.calculateHeight()))
            panel.show(relativeTo: button)
        }
    }

    #if DEBUG
        /// Renders the panel to a PNG and quits — for checking the layout without clicking.
        private func snapshotPanel(to path: String) {
            Task {
                try? await Task.sleep(nanoseconds: 3_000_000_000)
                // Shares UserDefaults with an installed copy: restore what was there
                let wasExpanded = model.settingsSectionExpanded
                model.settingsSectionExpanded = ProcessInfo.processInfo.environment["TMIGNORE_SNAPSHOT_EXPANDED"] != nil
                defer { model.settingsSectionExpanded = wasExpanded }
                let controller = PanelContentViewController()
                _ = controller.view
                controller.showAdvancedOptions =
                    ProcessInfo.processInfo.environment["TMIGNORE_SNAPSHOT_ADVANCED"] != nil
                let window = NSWindow(contentViewController: controller)
                window.setContentSize(
                    NSSize(width: PanelContentViewController.containerWidth, height: controller.calculateHeight()))
                window.appearance = NSAppearance(named: .darkAqua)
                window.orderFrontRegardless()
                try? await Task.sleep(nanoseconds: 1_000_000_000)
                if let view = window.contentView, let rep = view.bitmapImageRepForCachingDisplay(in: view.bounds) {
                    view.cacheDisplay(in: view.bounds, to: rep)
                    try? rep.representation(using: .png, properties: [:])?.write(to: URL(fileURLWithPath: path))
                }
                NSApp.terminate(nil)
            }
        }
    #endif
}
