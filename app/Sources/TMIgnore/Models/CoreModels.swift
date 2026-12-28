import Foundation

/// Mirrors the JSON the `tmignore` CLI prints with `--json`. Keys arrive in
/// snake_case and are converted by the decoder.

struct LastScan: Decodable, Equatable {
    let finishedAt: Date
    let durationSecs: Double
    let visitedDirs: UInt64
    let excludedNew: Int
    let bytesNew: UInt64
    let alreadyExcluded: Int
    let bytesAlready: UInt64
    let failures: Int

    var totalExcluded: Int { excludedNew + alreadyExcluded }
    var totalBytes: UInt64 { bytesNew + bytesAlready }
}

struct CoreStatus: Decodable, Equatable {
    let version: String
    let configPath: String
    let configExists: Bool
    let statePath: String
    let exclusions: Int
    let lastScan: LastScan?
    let intervalSeconds: UInt64
    let launchAgentInstalled: Bool
}

struct EffectiveConfig: Decodable, Equatable {
    let scanPaths: [String]
    let excludePaths: [String]
    let localIgnoreFiles: [String]
    let globalIgnoreFiles: [String]
    let serviceIntervalSeconds: UInt64
}

struct ExclusionItem: Decodable, Identifiable, Hashable {
    let path: String
    let reason: String
    let addedAt: Date
    let excluded: Bool
    let exists: Bool

    var id: String { path }

    /// Comes from the user's own list (`cache_paths`), so it can be taken off it.
    var isManual: Bool { reason == "manual" }

    /// `sentinel:package.json` → `package.json`, `cache` → `Cache`, …
    var reasonLabel: String {
        if reason.hasPrefix("sentinel:") { return String(reason.dropFirst("sentinel:".count)) }
        if reason.hasPrefix("ignore:") { return String(reason.dropFirst("ignore:".count)) }
        switch reason {
        case "cache": return "Cache"
        case "manual": return "Added manually"
        case "tmignore": return ".tmignore"
        default: return reason
        }
    }
}

struct ScanProgress: Equatable {
    let phase: String
    let done: UInt64
    let total: UInt64
}

struct ScanResult: Decodable {
    struct Item: Decodable {
        let path: String
        let reason: String
        let bytes: UInt64?
    }

    struct Failure: Decodable {
        let path: String
        let error: String
    }

    let durationSecs: Double
    let visitedDirs: UInt64
    let excluded: [Item]
    let bytesNew: UInt64
    let alreadyExcluded: Int
    let bytesAlready: UInt64
    let failures: [Failure]
}

/// What `tmignore check` excluded.
struct CheckResult: Decodable {
    let excluded: [ScanResult.Item]
    let failures: [ScanResult.Failure]
}

extension JSONDecoder {
    /// chrono writes RFC 3339 with microseconds, which `.iso8601` rejects.
    static let core: JSONDecoder = {
        let decoder = JSONDecoder()
        decoder.keyDecodingStrategy = .convertFromSnakeCase
        let withFraction = ISO8601DateFormatter()
        withFraction.formatOptions = [.withInternetDateTime, .withFractionalSeconds]
        let plain = ISO8601DateFormatter()
        plain.formatOptions = [.withInternetDateTime]
        decoder.dateDecodingStrategy = .custom { decoder in
            let container = try decoder.singleValueContainer()
            let string = try container.decode(String.self)
            if let date = withFraction.date(from: string) ?? plain.date(from: string) {
                return date
            }
            throw DecodingError.dataCorruptedError(in: container, debugDescription: "Bad date: \(string)")
        }
        return decoder
    }()
}
