import Foundation
import ServiceManagement
import os.log

@MainActor
class LaunchAtLoginManager: ObservableObject {
    static let shared = LaunchAtLoginManager()
    private let logger = Logger(subsystem: "com.lagunovsky.tmignore", category: "LaunchAtLogin")

    @Published private(set) var isEnabled: Bool = false

    private init() {
        updateStatus()
    }

    private func updateStatus() {
        isEnabled = SMAppService.mainApp.status == .enabled
    }

    func setEnabled(_ enabled: Bool) {
        do {
            if enabled {
                try SMAppService.mainApp.register()
            } else {
                try SMAppService.mainApp.unregister()
            }
            updateStatus()
        } catch {
            logger.error("Failed to \(enabled ? "enable" : "disable") launch at login: \(error.localizedDescription)")
            updateStatus()
        }
    }
}
