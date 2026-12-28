import CoreServices
import Foundation

/// Folders that changed since some moment, from the journal of file system
/// events macOS keeps for Time Machine and Spotlight.
///
/// Read once a minute rather than followed live: a live stream wakes the app
/// for every batch and drops events when a big install outruns it, while the
/// journal keeps them all, across app restarts too, and costs nothing between
/// reads.
struct FolderChanges: Sendable {
    /// Folders whose direct contents changed.
    var folders = Set<String>()
    /// macOS lost track of what changed, or too much did to go one by one.
    var needsFullScan = false

    /// The present, as a point in the journal to read from later.
    static var now: UInt64 { FSEventsGetCurrentEventId() }

    /// Checking more folders than this costs about as much as a scan.
    fileprivate static let limit = 50_000

    /// Nil if the journal can't be read or doesn't answer.
    static func read(since: UInt64, in roots: [String], skipping skipped: [String]) async -> Self? {
        await withCheckedContinuation { continuation in
            JournalReader { continuation.resume(returning: $0) }.start(since: since, roots: roots, skipped: skipped)
        }
    }
}

/// One read of the journal. Sendable because its state is only touched on `queue`.
private final class JournalReader: @unchecked Sendable {  // swiftlint:disable:this unchecked_isolation
    /// macOS takes at most this many folders to leave out.
    private static let maxSkipped = 8
    private static let timeout: TimeInterval = 20

    private let queue = DispatchQueue(label: "com.lagunovsky.tmignore.journal", qos: .utility)
    private var stream: FSEventStreamRef?
    private var changes = FolderChanges()
    private var completion: (@Sendable (FolderChanges?) -> Void)?

    init(completion: @escaping @Sendable (FolderChanges?) -> Void) {
        self.completion = completion
    }

    func start(since: UInt64, roots: [String], skipped: [String]) {
        queue.async { [self] in
            guard let stream = makeStream(since: since, roots: roots) else {
                finish(nil)
                return
            }
            self.stream = stream
            _ = FSEventStreamSetExclusionPaths(stream, Array(skipped.prefix(Self.maxSkipped)) as CFArray)
            FSEventStreamSetDispatchQueue(stream, queue)
            guard FSEventStreamStart(stream) else {
                finish(nil)
                return
            }
            queue.asyncAfter(deadline: .now() + Self.timeout) { [self] in finish(nil) }
        }
    }

    /// The stream retains the reader until it is released in `finish`.
    private func makeStream(since: UInt64, roots: [String]) -> FSEventStreamRef? {
        var context = FSEventStreamContext(
            version: 0,
            info: Unmanaged.passUnretained(self).toOpaque(),
            retain: { info in
                guard let info else { return nil }
                return UnsafeRawPointer(Unmanaged<JournalReader>.fromOpaque(info).retain().toOpaque())
            },
            release: { info in
                guard let info else { return }
                Unmanaged<JournalReader>.fromOpaque(info).release()
            },
            copyDescription: nil
        )
        let callback: FSEventStreamCallback = { _, info, count, paths, flags, _ in
            guard let info else { return }
            let paths = unsafeBitCast(paths, to: CFArray.self) as? [String] ?? []
            let flags = UnsafeBufferPointer(start: flags, count: count)
            Unmanaged<JournalReader>.fromOpaque(info).takeUnretainedValue().receive(zip(paths, flags))
        }
        return FSEventStreamCreate(
            nil, callback, &context, roots as CFArray, since, 0,
            FSEventStreamCreateFlags(kFSEventStreamCreateFlagUseCFTypes))
    }

    private func receive(_ events: Zip2Sequence<[String], UnsafeBufferPointer<FSEventStreamEventFlags>>) {
        for (path, flags) in events {
            if flags & FSEventStreamEventFlags(kFSEventStreamEventFlagHistoryDone) != 0 {
                finish(changes)
                return
            }
            if flags & FSEventStreamEventFlags(kFSEventStreamEventFlagMustScanSubDirs) != 0 {
                changes.needsFullScan = true
            }
            changes.folders.insert(path)
        }
        if changes.folders.count > FolderChanges.limit {
            changes.needsFullScan = true
            finish(changes)
        }
    }

    private func finish(_ result: FolderChanges?) {
        guard let completion else { return }
        self.completion = nil
        if let stream {
            FSEventStreamStop(stream)
            FSEventStreamInvalidate(stream)
            FSEventStreamRelease(stream)
            self.stream = nil
        }
        // The timeout still holds the reader for a while
        changes = FolderChanges()
        completion(result)
    }
}
