import Foundation
import os

enum CoreError: LocalizedError {
    case missingBinary
    case busy
    /// The scan was stopped with `cancelScan()`.
    case cancelled
    case failed(String)
    case badOutput(String)

    var errorDescription: String? {
        switch self {
        case .missingBinary: return "The tmignore command-line tool is missing from the app bundle."
        case .busy: return "Another scan is already running."
        case .cancelled: return "The scan was stopped."
        case .failed(let message): return message
        case .badOutput(let message): return "Unexpected output from tmignore: \(message)"
        }
    }
}

/// How hard a scan may work.
enum ScanPriority {
    /// Started on the schedule: utility QoS, which macOS runs behind anything
    /// interactive with throttled disk I/O, on two worker threads, so a scan
    /// takes at most about two cores however many the Mac has.
    case scheduled
    /// Started by the user, who waits for it: every core, at full priority.
    case manual

    var qos: QualityOfService { self == .manual ? .userInitiated : .utility }
    var extraArguments: [String] { self == .manual ? [] : ["--workers", "2"] }
}

/// Runs the bundled Rust CLI. All scanning and exclusion logic lives there;
/// the app only schedules runs and shows their results.
final class Core: Sendable {
    static let shared = Core()

    /// The CLI exits with EX_TEMPFAIL when another scan holds the lock.
    private static let exitBusy: Int32 = 75

    private let logger = Logger(subsystem: "com.lagunovsky.tmignore", category: "Core")
    let executableURL: URL?
    /// The scan in progress, so it can be stopped. Process is not Sendable, but
    /// is only touched under the lock.
    private let runningScan = OSAllocatedUnfairLock<Process?>(uncheckedState: nil)

    private init() {
        executableURL = Self.locateExecutable()
        if let url = executableURL {
            logger.info("Using CLI at \(url.path)")
        } else {
            logger.error("tmignore CLI not found")
        }
    }

    /// `Contents/Helpers/tmignore` in the bundle. A bare `swift run` has no
    /// bundle, so development builds may point elsewhere with TMIGNORE_CLI.
    private static func locateExecutable() -> URL? {
        let fileManager = FileManager.default
        let bundled = Bundle.main.bundleURL.appendingPathComponent("Contents/Helpers/tmignore")
        if fileManager.isExecutableFile(atPath: bundled.path) {
            return bundled
        }
        if let override = ProcessInfo.processInfo.environment["TMIGNORE_CLI"],
            fileManager.isExecutableFile(atPath: override)
        {
            return URL(fileURLWithPath: override)
        }
        return nil
    }

    // MARK: - Commands

    func status() async throws -> CoreStatus {
        try decode(CoreStatus.self, from: try await run(["status", "--json"]))
    }

    func effectiveConfig() async throws -> EffectiveConfig {
        try decode(EffectiveConfig.self, from: try await run(["config", "show"]))
    }

    func list() async throws -> [ExclusionItem] {
        try decode([ExclusionItem].self, from: try await run(["list", "--json"], qos: .utility))
    }

    /// Excludes what a scan would exclude among these folders and directly in them.
    func check(_ folders: Set<String>) async throws -> CheckResult {
        let input = Data(folders.joined(separator: "\0").utf8)
        return try decode(
            CheckResult.self, from: try await run(["check", "--json"], qos: .utility, input: input))
    }

    /// Excludes folders now and on every scan.
    func add(_ folders: [String]) async throws {
        _ = try await run(["add", "--"] + folders)
    }

    /// Puts folders added by hand back into backups.
    func remove(_ folders: [String]) async throws {
        _ = try await run(["remove", "--"] + folders)
    }

    func configPath() async throws -> String {
        let data = try await run(["config", "path"])
        return (String(bytes: data, encoding: .utf8) ?? "").trimmingCharacters(in: .whitespacesAndNewlines)
    }

    /// `value` is JSON, e.g. `3600` or `[".gitignore"]`.
    func setConfig(_ key: String, json value: String) async throws {
        _ = try await run(["config", "set", key, value])
    }

    /// Removes the LaunchAgent older setups installed with `tmignore install`;
    /// the app schedules scans itself.
    func uninstallLaunchAgent() async throws {
        _ = try await run(["uninstall"])
    }

    /// Runs `tmignore scan --json`, reporting progress events as they arrive.
    func scan(
        priority: ScanPriority,
        onProgress: @escaping @Sendable (ScanProgress) -> Void
    ) async throws -> ScanResult {
        let launched = try launch(["scan", "--json"] + priority.extraArguments, qos: priority.qos)
        runningScan.withLockUnchecked { $0 = launched.process }
        defer { runningScan.withLockUnchecked { $0 = nil } }

        var result: ScanResult?
        for try await line in launched.stdout.bytes.lines {
            let data = Data(line.utf8)
            guard let event = try? JSONDecoder.core.decode(ScanEvent.self, from: data) else { continue }
            switch event.event {
            case "progress":
                onProgress(ScanProgress(phase: event.phase ?? "", done: event.done ?? 0, total: event.total ?? 0))
            case "done":
                result = try decode(ScanResult.self, from: data)
            default:
                break
            }
        }

        try await finish(launched, command: "scan")
        guard let result else { throw CoreError.badOutput("no result") }
        return result
    }

    /// Stops the scan in progress, if any; its `scan` call throws `.cancelled`.
    /// Folders it has excluded so far stay excluded.
    func cancelScan() {
        runningScan.withLockUnchecked { process in
            if let process, process.isRunning { process.terminate() }
        }
    }

    // MARK: - Process plumbing

    /// A started CLI process.
    private struct Launched {
        let process: Process
        let stdout: FileHandle
        let errors: StderrCollector
        let finished: Task<Int32, Never>
    }

    /// One NDJSON line of `scan --json`.
    private struct ScanEvent: Decodable {
        let event: String
        let phase: String?
        let done: UInt64?
        let total: UInt64?
    }

    private func launch(_ arguments: [String], qos: QualityOfService, input: Data? = nil) throws -> Launched {
        guard let executableURL else { throw CoreError.missingBinary }

        let process = Process()
        process.executableURL = executableURL
        process.arguments = arguments
        process.qualityOfService = qos
        let stdout = Pipe()
        let stderr = Pipe()
        process.standardOutput = stdout
        process.standardError = stderr
        let stdin = input.map { _ in Pipe() }
        process.standardInput = stdin ?? FileHandle.nullDevice

        let launched = Launched(
            process: process,
            stdout: stdout.fileHandleForReading,
            errors: StderrCollector(stderr.fileHandleForReading),
            finished: Self.termination(of: process)
        )
        try process.run()
        if let input, let writer = stdin?.fileHandleForWriting {
            // A CLI that exits early must fail the write, not kill the app with SIGPIPE
            _ = fcntl(writer.fileDescriptor, F_SETNOSIGPIPE, 1)
            Task.detached(priority: .utility) {
                try? writer.write(contentsOf: input)
                try? writer.close()
            }
        }
        return launched
    }

    /// Waits for the process to exit and turns a failure into an error.
    private func finish(_ launched: Launched, command: String) async throws {
        let status = await launched.finished.value
        let message = launched.errors.finish()
        if launched.process.terminationReason == .uncaughtSignal { throw CoreError.cancelled }
        if status == Self.exitBusy { throw CoreError.busy }
        guard status == 0 else {
            let text = Self.lastLine(of: message) ?? "tmignore \(command) failed (exit code \(status))."
            // swiftlint:disable:next public_log_value - the command name is an operation, not user data
            logger.error("tmignore \(command, privacy: .public) failed: \(text)")
            throw CoreError.failed(text)
        }
    }

    private func run(
        _ arguments: [String], qos: QualityOfService = .userInitiated, input: Data? = nil
    ) async throws -> Data {
        let launched = try launch(arguments, qos: qos, input: input)
        // Read until EOF before waiting, or a large `list` fills the pipe and stalls
        let stdout = launched.stdout
        let output = try await Task.detached(priority: .userInitiated) {
            try stdout.readToEnd() ?? Data()
        }.value
        try await finish(launched, command: arguments.first ?? "")
        return output
    }

    private static func termination(of process: Process) -> Task<Int32, Never> {
        let stream = AsyncStream<Int32> { continuation in
            process.terminationHandler = { process in
                continuation.yield(process.terminationStatus)
                continuation.finish()
            }
        }
        return Task {
            for await status in stream { return status }
            return -1
        }
    }

    private func decode<T: Decodable>(_ type: T.Type, from data: Data) throws -> T {
        do {
            return try JSONDecoder.core.decode(type, from: data)
        } catch {
            // swiftlint:disable:next public_log_value - a type name, not user data
            logger.error("Decoding \(String(describing: type), privacy: .public) failed: \(error)")
            throw CoreError.badOutput(String(describing: error))
        }
    }

    /// The CLI prints `✗ message`; keep the last one without the marker.
    private static func lastLine(of text: String) -> String? {
        let line =
            text
            .split(whereSeparator: \.isNewline)
            .last
            .map { String($0).trimmingCharacters(in: .whitespaces) }
        guard var line, !line.isEmpty else { return nil }
        if line.hasPrefix("✗ ") { line.removeFirst(2) }
        return line
    }
}

/// Drains stderr on its own so a chatty run can't block on a full pipe.
/// Sendable because `data` is only touched under `lock` and `handle` never changes.
private final class StderrCollector: @unchecked Sendable {  // swiftlint:disable:this unchecked_isolation
    private let handle: FileHandle
    private let lock = NSLock()
    private var data = Data()
    /// Stderr lists every failed path; keep the tail, which has the summary.
    private let limit = 64 * 1024

    init(_ handle: FileHandle) {
        self.handle = handle
        handle.readabilityHandler = { [weak self] handle in
            let chunk = handle.availableData
            guard let self, !chunk.isEmpty else { return }
            self.lock.lock()
            self.data.append(chunk)
            if self.data.count > self.limit {
                self.data.removeFirst(self.data.count - self.limit)
            }
            self.lock.unlock()
        }
    }

    func finish() -> String {
        handle.readabilityHandler = nil
        let rest = (try? handle.readToEnd()) ?? Data()
        lock.lock()
        defer { lock.unlock() }
        data.append(rest)
        // Strip ANSI colors in case the CLI decided stderr is a terminal
        let text = String(bytes: data, encoding: .utf8) ?? ""
        return text.replacingOccurrences(of: "\u{1B}\\[[0-9;]*m", with: "", options: .regularExpression)
    }
}
