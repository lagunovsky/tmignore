import AppKit
import Sparkle

/// Sparkle checks the appcast attached to the latest GitHub release once a day.
@MainActor
final class Updater: NSObject, SPUStandardUserDriverDelegate {
    static let shared = Updater()

    // Lazy: the controller takes `self` as its delegate, which exists only after super.init()
    private lazy var controller = SPUStandardUpdaterController(
        startingUpdater: true,
        updaterDelegate: nil,
        userDriverDelegate: self
    )

    private override init() {
        super.init()
        _ = controller
    }

    func checkForUpdates() {
        NSApp.activate(ignoringOtherApps: true)
        controller.checkForUpdates(nil)
    }

    /// A menu bar app has no Dock icon to badge, so scheduled update alerts must not steal focus.
    nonisolated var supportsGentleScheduledUpdateReminders: Bool { true }
}
