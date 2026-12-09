import Foundation

enum Format {
    static func bytes(_ value: UInt64) -> String {
        ByteCountFormatter.string(fromByteCount: Int64(clamping: value), countStyle: .file)
    }

    static func count(_ value: UInt64) -> String {
        value.formatted(.number)
    }

    /// "2 hr. ago", "in 4 hr.", "now".
    static func relative(_ date: Date, now: Date = Date()) -> String {
        if abs(date.timeIntervalSince(now)) < 60 { return "now" }
        let formatter = RelativeDateTimeFormatter()
        formatter.unitsStyle = .short
        return formatter.localizedString(for: date, relativeTo: now)
    }

    /// "Scanning… 120,431 folders", "Checking 12 of 198"; a scheduled scan says
    /// it runs in the background.
    static func progress(_ progress: ScanProgress?, background: Bool = false) -> String {
        let scanning = background ? "Scanning in background…" : "Scanning…"
        guard let progress else { return scanning }
        switch progress.phase {
        case "index":
            return "Looking for .tmignore files…"
        case "scan":
            return "\(scanning) \(count(progress.done)) folders"
        case "check":
            return "Checking \(count(progress.done)) of \(count(progress.total))"
        default:
            return scanning
        }
    }
}
