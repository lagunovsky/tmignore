import Foundation
import os

/// Excludes new dependency folders and caches between scans: checks only the
/// folders that changed since the last time.
@MainActor
final class ChangeChecker {
    /// Changes couldn't be followed one by one, so a scan is due early.
    private(set) var needsFullScan = false

    private let logger = Logger(subsystem: "com.lagunovsky.tmignore", category: "ChangeChecker")
    private var isChecking = false
    /// Where the journal stood when the last check began.
    private var lastStart: UInt64?

    private static let checkedUpToKey = "checkedUpToEvent"

    /// Everything before this event has been checked.
    private var checkedUpTo: UInt64? {
        get { UserDefaults.standard.object(forKey: Self.checkedUpToKey) as? UInt64 }
        set { UserDefaults.standard.set(newValue, forKey: Self.checkedUpToKey) }
    }

    /// Returns whether the list of excluded folders may have changed.
    func check(_ config: EffectiveConfig) async -> Bool {
        guard !isChecking else { return false }
        isChecking = true
        defer { isChecking = false }

        let start = FolderChanges.now
        guard let since = checkedUpTo, since <= start else {
            checkedUpTo = start
            return false
        }
        guard
            let changes = await FolderChanges.read(
                since: since, in: config.scanPaths, skipping: config.excludePaths)
        else { return false }

        var found = false
        if changes.needsFullScan {
            logger.info("Changes can't be checked one by one; scanning early")
            needsFullScan = true
        } else if !changes.folders.isEmpty {
            do {
                let result = try await Core.shared.check(changes.folders)
                found = !result.excluded.isEmpty
                if found || !result.failures.isEmpty {
                    logger.info("Check: \(result.excluded.count) new, \(result.failures.count) failures")
                }
            } catch {
                // Most likely a scan is running; the next check covers this one
                logger.info("Check failed: \(error.localizedDescription)")
                return false
            }
        }
        // The newest events reach the journal with a delay, so each check goes
        // back to where the one before it began
        checkedUpTo = lastStart ?? since
        lastStart = start
        return found
    }

    /// A scan that began at `event` in the journal has finished.
    func scanFinished(startedAt event: UInt64) {
        needsFullScan = false
        checkedUpTo = event
        lastStart = nil
    }
}
