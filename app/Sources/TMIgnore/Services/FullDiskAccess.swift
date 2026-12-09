import AppKit

/// Full Disk Access can't be requested with a prompt: the user turns it on in
/// System Settings. Without it, scanning the home folder runs into privacy
/// prompts (Desktop, Documents, iCloud Drive) or silently skips protected
/// folders. The scan runs as a child of the app, so the app's grant covers it.
enum FullDiskAccess {
    /// The user's TCC database is readable only with Full Disk Access — the
    /// usual probe, since there is no API to ask.
    static var isGranted: Bool {
        let path = NSHomeDirectory() + "/Library/Application Support/com.apple.TCC/TCC.db"
        let descriptor = open(path, O_RDONLY)
        if descriptor >= 0 {
            close(descriptor)
            return true
        }
        // Missing file or another error: nothing to go on, don't nag
        return errno != EPERM && errno != EACCES
    }

    static func openSettings() {
        let urls = [
            "x-apple.systempreferences:com.apple.settings.PrivacySecurity.extension?Privacy_AllFiles",
            "x-apple.systempreferences:com.apple.preference.security?Privacy_AllFiles",
        ]
        for string in urls {
            if let url = URL(string: string), NSWorkspace.shared.open(url) {
                return
            }
        }
    }

    /// Explains what to do, then opens the settings pane. The app shows up in
    /// the list only after it is added once, so the alert says how.
    @MainActor
    static func requestAccess() {
        NSApp.activate(ignoringOtherApps: true)
        let alert = NSAlert()
        alert.messageText = "Allow Full Disk Access"
        alert.informativeText = """
            TMIgnore needs Full Disk Access to look for dependency folders everywhere in your home folder \
            without a privacy prompt for each protected location.

            In the list that opens, turn on TMIgnore. If it isn't listed, click +, choose TMIgnore \
            in Applications, then turn it on.
            """
        alert.addButton(withTitle: "Open System Settings")
        alert.addButton(withTitle: "Cancel")
        guard alert.runModal() == .alertFirstButtonReturn else { return }
        openSettings()
    }
}
