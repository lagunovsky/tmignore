import AppKit
import Combine
import os.log

/// App state and the scan scheduler. Scans run on the interval from
/// config.toml (`service_interval_seconds`), counted from the last finished
/// scan, which the CLI records in state.json — so manual CLI runs count too.
/// In between, folders that changed are checked once a minute.
@MainActor
final class AppModel: ObservableObject {
    static let shared = AppModel()

    @Published private(set) var status: CoreStatus?
    @Published private(set) var config: EffectiveConfig?
    @Published private(set) var isScanning = false
    /// Whether the scan in progress was started on the schedule, at low priority.
    @Published private(set) var isBackgroundScan = false
    /// Set when the user asks for a scan while a scheduled one runs: that one is
    /// stopped and a full speed scan starts in its place.
    private var restartAtFullSpeed = false
    @Published private(set) var progress: ScanProgress?
    @Published private(set) var lastError: String?
    @Published private(set) var hasFullDiskAccess = FullDiskAccess.isGranted

    @Published var settingsSectionExpanded: Bool {
        didSet { UserDefaults.standard.set(settingsSectionExpanded, forKey: Keys.settingsExpanded) }
    }

    static let intervalChoices: [(label: String, seconds: UInt64)] = [
        ("1h", 3600),
        ("3h", 3 * 3600),
        ("6h", 6 * 3600),
        ("12h", 12 * 3600),
        ("1d", 24 * 3600),
    ]

    private enum Keys {
        static let settingsExpanded = "settingsSectionExpanded"
        static let didFirstLaunch = "didFirstLaunchSetup"
    }

    private let logger = Logger(subsystem: "com.lagunovsky.tmignore", category: "AppModel")
    private var timer: Timer?
    private var wakeObserver: NSObjectProtocol?
    /// After a failed or contended run, wait before trying again.
    private var retryAfter: Date?
    private let changeChecker = ChangeChecker()
    /// Early scans, asked for by `changeChecker`, come no closer together than this.
    private static let earlyScanInterval: TimeInterval = 3600

    private init() {
        settingsSectionExpanded = UserDefaults.standard.bool(forKey: Keys.settingsExpanded)
    }

    func start() {
        Task {
            await refresh()
            firstLaunchSetup()
            await retireLaunchAgent()
            await tick()
        }
        timer = Timer.scheduledTimer(withTimeInterval: 60, repeats: true) { [weak self] _ in
            Task { await self?.tick() }
        }
        timer?.tolerance = 15
        wakeObserver = NSWorkspace.shared.notificationCenter.addObserver(
            forName: NSWorkspace.didWakeNotification, object: nil, queue: .main
        ) { [weak self] _ in
            Task { await self?.tick() }
        }
    }

    // MARK: - State

    func refresh() async {
        hasFullDiskAccess = FullDiskAccess.isGranted
        do {
            status = try await Core.shared.status()
            config = try await Core.shared.effectiveConfig()
        } catch {
            logger.error("Refresh failed: \(error.localizedDescription)")
            if !isScanning { lastError = error.localizedDescription }
        }
    }

    var intervalSeconds: UInt64 {
        config?.serviceIntervalSeconds ?? status?.intervalSeconds ?? 6 * 3600
    }

    var nextScanDate: Date? {
        guard status != nil else { return nil }
        guard let last = status?.lastScan else { return Date() }
        var interval = TimeInterval(intervalSeconds)
        if changeChecker.needsFullScan { interval = min(interval, Self.earlyScanInterval) }
        let due = last.finishedAt.addingTimeInterval(interval)
        if let retryAfter, retryAfter > due { return retryAfter }
        return due
    }

    var honorsGitignore: Bool {
        config?.localIgnoreFiles.contains(".gitignore") ?? false
    }

    // MARK: - Scanning

    private func tick() async {
        guard !isScanning, let next = nextScanDate else { return }
        if next <= Date() {
            await scan(manual: false)
        } else {
            if let config, await changeChecker.check(config) { await refresh() }
        }
    }

    func scanNow() {
        if isScanning {
            guard isBackgroundScan, !restartAtFullSpeed else { return }
            logger.info("Restarting the scheduled scan at full speed")
            restartAtFullSpeed = true
            Core.shared.cancelScan()
            return
        }
        retryAfter = nil
        Task { await scan(manual: true) }
    }

    private func scan(manual: Bool) async {
        isScanning = true
        isBackgroundScan = !manual
        progress = nil
        lastError = nil
        let start = FolderChanges.now
        // swiftlint:disable:next public_log_value - which trigger started the scan, not user data
        logger.info("Scan started (\(manual ? "manual" : "scheduled", privacy: .public))")
        do {
            let result = try await Core.shared.scan(priority: manual ? .manual : .scheduled) { progress in
                Task { @MainActor in
                    let model = Self.shared
                    guard model.isScanning else { return }
                    model.progress = progress
                }
            }
            retryAfter = nil
            changeChecker.scanFinished(startedAt: start)
            logger.info(
                "Scan finished: \(result.excluded.count) new, \(result.alreadyExcluded) already, \(result.failures.count) failures"
            )
        } catch CoreError.cancelled {
            logger.info("Scan stopped")
        } catch CoreError.busy {
            // The CLI or an old LaunchAgent is scanning; its result lands in state.json
            retryAfter = Date().addingTimeInterval(10 * 60)
        } catch {
            lastError = error.localizedDescription
            retryAfter = Date().addingTimeInterval(30 * 60)
            logger.error("Scan failed: \(error.localizedDescription)")
        }
        isScanning = false
        isBackgroundScan = false
        progress = nil
        if restartAtFullSpeed {
            restartAtFullSpeed = false
            await scan(manual: true)
            return
        }
        await refresh()
    }

    // MARK: - Settings

    func setInterval(_ seconds: UInt64) {
        Task { await setConfig("service_interval_seconds", json: String(seconds)) }
    }

    func setHonorsGitignore(_ enabled: Bool) {
        var files = config?.localIgnoreFiles ?? []
        files.removeAll { $0 == ".gitignore" }
        if enabled { files.append(".gitignore") }
        let encoded = (try? JSONEncoder().encode(files)).flatMap { String(bytes: $0, encoding: .utf8) }
        let json = files.isEmpty ? "null" : encoded ?? "null"
        Task { await setConfig("local_ignore_files", json: json) }
    }

    private func setConfig(_ key: String, json: String) async {
        do {
            try await Core.shared.setConfig(key, json: json)
            lastError = nil
        } catch {
            lastError = error.localizedDescription
        }
        await refresh()
    }

    /// Opens config.toml in the default editor for .toml, or TextEdit.
    func editConfig() {
        Task {
            do {
                let path = try await Core.shared.configPath()
                let url = URL(fileURLWithPath: path)
                if !FileManager.default.fileExists(atPath: path) {
                    try FileManager.default.createDirectory(
                        at: url.deletingLastPathComponent(), withIntermediateDirectories: true)
                    try Self.configTemplate.write(to: url, atomically: true, encoding: .utf8)
                }
                NSApp.activate(ignoringOtherApps: true)
                if NSWorkspace.shared.urlForApplication(toOpen: url) != nil {
                    NSWorkspace.shared.open(url)
                } else if let textEdit = NSWorkspace.shared.urlForApplication(
                    withBundleIdentifier: "com.apple.TextEdit")
                {
                    NSWorkspace.shared.open(
                        [url], withApplicationAt: textEdit, configuration: NSWorkspace.OpenConfiguration(),
                        completionHandler: nil)
                }
            } catch {
                lastError = error.localizedDescription
            }
        }
    }

    func revealState() {
        guard let path = status?.statePath else { return }
        NSWorkspace.shared.activateFileViewerSelecting([URL(fileURLWithPath: path)])
    }

    private static let configTemplate = """
        # tmignore configuration — see https://github.com/lagunovsky/tmignore#config
        # Changes apply to the next scan.

        # Where to scan (default: your home folder)
        # scan_paths = ["~"]

        # Folders skipped during the scan, on top of the defaults
        # (.Trash, Library, Applications, Downloads, Music, Pictures)
        # exclude_paths = ["~/archive"]

        # Extra cache folders, excluded unconditionally; * and {a,b} match folder names
        # cache_paths = ["~/models", "~/Library/Application Support/JetBrains/*/plugins"]

        # Built-in cache folders to leave alone
        # disabled_cache_paths = ["~/.vscode/extensions"]

        # Ignore files with gitignore syntax whose patterns are excluded too
        # local_ignore_files = [".gitignore"]
        # global_ignore_files = ["~/.config/git/ignore"]

        # Extra dependency folders: excluded when the sentinel file sits next to them.
        # Keep tables last: in TOML every key after [[known_patterns]] belongs to it.
        # [[known_patterns]]
        # directory = "out"
        # sentinel = "angular.json"

        """

    // MARK: - Setup

    /// The app replaces both the CLI's LaunchAgent and a manual login item
    /// setup: on first launch it starts at login.
    private func firstLaunchSetup() {
        let defaults = UserDefaults.standard
        guard !defaults.bool(forKey: Keys.didFirstLaunch) else { return }
        defaults.set(true, forKey: Keys.didFirstLaunch)
        LaunchAtLoginManager.shared.setEnabled(true)
    }

    /// A LaunchAgent from `tmignore install` would scan on its own schedule
    /// next to the app's.
    private func retireLaunchAgent() async {
        guard status?.launchAgentInstalled == true else { return }
        do {
            try await Core.shared.uninstallLaunchAgent()
            logger.info("Removed the CLI LaunchAgent; the app schedules scans now")
        } catch {
            logger.error("Could not remove the CLI LaunchAgent: \(error.localizedDescription)")
        }
        await refresh()
    }
}
