import AppKit
import SwiftUI

/// A window listing every folder tmignore has excluded (state.json).
@MainActor
final class ExclusionsWindowController {
    static let shared = ExclusionsWindowController()
    private var window: NSWindow?

    func show() {
        if window == nil {
            let window = NSWindow(contentViewController: NSHostingController(rootView: ExclusionsView()))
            window.title = "Excluded Folders"
            window.styleMask = [.titled, .closable, .miniaturizable, .resizable]
            window.setContentSize(NSSize(width: 760, height: 480))
            window.minSize = NSSize(width: 480, height: 260)
            window.isReleasedWhenClosed = false
            window.setFrameAutosaveName("ExcludedFolders")
            if window.frame.origin == .zero { window.center() }
            self.window = window
        } else if let hosting = window?.contentViewController as? NSHostingController<ExclusionsView> {
            // Reload: a scan may have added folders since the window was last open
            hosting.rootView = ExclusionsView()
        }
        NSApp.activate(ignoringOtherApps: true)
        window?.makeKeyAndOrderFront(nil)
    }
}

struct ExclusionsView: View {
    @State private var items: [ExclusionItem] = []
    @State private var query = ""
    @State private var loading = true
    @State private var error: String?
    @State private var selection = Set<ExclusionItem.ID>()
    @State private var sortOrder = [KeyPathComparator(\ExclusionItem.path)]

    private static let home = NSHomeDirectory()

    var body: some View {
        VStack(spacing: 0) {
            HStack {
                Image(systemName: "magnifyingglass").foregroundStyle(.secondary).accessibilityHidden(true)
                TextField("Filter", text: $query)
                    .textFieldStyle(.plain)
            }
            .padding(.horizontal, 10)
            .padding(.vertical, 7)
            Divider()

            table
                .overlay {
                    if loading {
                        ProgressView().controlSize(.small)
                    } else if let error {
                        Text(error).foregroundStyle(.secondary).padding()
                    } else if items.isEmpty {
                        Text("Nothing excluded yet").foregroundStyle(.secondary)
                    }
                }

            Divider()
            HStack {
                Text(summary)
                    .font(.system(size: 11))
                    .foregroundStyle(.secondary)
                Spacer()
            }
            .padding(.horizontal, 10)
            .padding(.vertical, 6)
        }
        .task { await load() }
    }

    private var table: some View {
        Table(filtered, selection: $selection, sortOrder: $sortOrder) {
            TableColumn("Folder", value: \.path) { item in
                HStack(spacing: 6) {
                    statusIcon(item)
                    Text(Self.abbreviate(item.path))
                        .lineLimit(1)
                        .truncationMode(.head)
                        .help(item.path)
                }
            }
            TableColumn("Reason", value: \.reason) { item in
                Text(item.reasonLabel).foregroundStyle(.secondary)
            }
            .width(min: 80, ideal: 130, max: 220)
            TableColumn("Added", value: \.addedAt) { item in
                Text(item.addedAt, format: .dateTime.year().month(.abbreviated).day())
                    .foregroundStyle(.secondary)
            }
            .width(min: 80, ideal: 100, max: 140)
        }
        .contextMenu(forSelectionType: ExclusionItem.ID.self) { ids in
            Button("Show in Finder") { reveal(ids) }
            Button("Copy Path") { copy(ids) }
        } primaryAction: { ids in
            reveal(ids)
        }
    }

    private var filtered: [ExclusionItem] {
        let matching =
            query.isEmpty
            ? items
            : items.filter {
                $0.path.localizedCaseInsensitiveContains(query)
                    || $0.reasonLabel.localizedCaseInsensitiveContains(query)
            }
        return matching.sorted(using: sortOrder)
    }

    private var summary: String {
        let missing = items.filter { !$0.exists }.count
        let lost = items.filter { $0.exists && !$0.excluded }.count
        var parts = ["\(items.count) folders"]
        if missing > 0 { parts.append("\(missing) no longer exist") }
        if lost > 0 { parts.append("\(lost) lost their exclusion and will be excluded again on the next scan") }
        return parts.joined(separator: " · ")
    }

    @ViewBuilder
    private func statusIcon(_ item: ExclusionItem) -> some View {
        if !item.exists {
            Image(systemName: "questionmark.folder")
                .foregroundStyle(.tertiary)
                .help("The folder no longer exists")
                .accessibilityLabel("The folder no longer exists")
        } else if !item.excluded {
            Image(systemName: "exclamationmark.triangle.fill")
                .foregroundStyle(.yellow)
                .help("No longer excluded; the next scan excludes it again")
                .accessibilityLabel("No longer excluded; the next scan excludes it again")
        } else {
            Image(systemName: "checkmark.circle.fill")
                .foregroundStyle(.green)
                .help("Excluded from Time Machine")
                .accessibilityLabel("Excluded from Time Machine")
        }
    }

    private func load() async {
        loading = true
        do {
            items = try await Core.shared.list()
            error = nil
        } catch {
            self.error = error.localizedDescription
        }
        loading = false
    }

    private func reveal(_ ids: Set<ExclusionItem.ID>) {
        let urls = ids.filter { FileManager.default.fileExists(atPath: $0) }.map { URL(fileURLWithPath: $0) }
        if !urls.isEmpty { NSWorkspace.shared.activateFileViewerSelecting(urls) }
    }

    private func copy(_ ids: Set<ExclusionItem.ID>) {
        NSPasteboard.general.clearContents()
        NSPasteboard.general.setString(ids.sorted().joined(separator: "\n"), forType: .string)
    }

    private static func abbreviate(_ path: String) -> String {
        path.hasPrefix(home) ? "~" + path.dropFirst(home.count) : path
    }
}
