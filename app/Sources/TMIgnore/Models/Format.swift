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

    /// "Scanning… 120,431 folders", "Checking 12 of 198".
    static func progress(_ progress: ScanProgress?) -> String {
        guard let progress else { return "Scanning…" }
        switch progress.phase {
        case "index":
            return "Looking for .tmignore files…"
        case "scan":
            return "Scanning… \(count(progress.done)) folders"
        case "check":
            return "Checking \(count(progress.done)) of \(count(progress.total))"
        default:
            return "Scanning…"
        }
    }
}
