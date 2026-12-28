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
        }
        NSApp.activate(ignoringOtherApps: true)
        window?.makeKeyAndOrderFront(nil)
    }
}

struct ExclusionsView: View {
    @ObservedObject private var model = AppModel.shared
    @State private var items: [ExclusionItem] = []
    @State private var query = ""
    @State private var loading = true
    @State private var error: String?
    /// Why adding or removing a folder failed.
    @State private var editError: String?
    @State private var editing = false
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
            footer
        }
        // Again after every scan and check, which may have added folders
        .task(id: model.status) { await load() }
        .alert(
            "Couldn’t Change Excluded Folders",
            isPresented: Binding(get: { editError != nil }, set: { if !$0 { editError = nil } })
        ) {
            Button("OK") {}
        } message: {
            Text(editError ?? "")
        }
    }

    /// + and − like the lists in System Settings, then the totals.
    private var footer: some View {
        HStack(spacing: 2) {
            Button(action: chooseFolders) {
                Image(systemName: "plus").frame(width: 20, height: 18).contentShape(Rectangle())
            }
            .help("Exclude a folder of your choice")
            .accessibilityLabel("Add Folder")
            .disabled(editing)

            Button {
                remove(selection)
            } label: {
                Image(systemName: "minus").frame(width: 20, height: 18).contentShape(Rectangle())
            }
            .help(removeHelp)
            .accessibilityLabel("Stop Excluding")
            .disabled(!canRemove(selection))

            Text(summary)
                .font(.system(size: 11))
                .foregroundStyle(.secondary)
                .padding(.leading, 6)
            Spacer()
        }
        .buttonStyle(.borderless)
        .padding(.horizontal, 8)
        .padding(.vertical, 5)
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
            Divider()
            Button("Stop Excluding") { remove(ids) }.disabled(!canRemove(ids))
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

    // MARK: - Adding and removing

    private func chooseFolders() {
        let panel = NSOpenPanel()
        panel.message = "Choose folders to keep out of Time Machine backups."
        panel.prompt = "Exclude"
        panel.canChooseFiles = false
        panel.canChooseDirectories = true
        panel.allowsMultipleSelection = true
        // Caches mostly live in dot folders
        panel.showsHiddenFiles = true
        guard panel.runModal() == .OK else { return }
        let paths = panel.urls.map(\.path)
        edit(selecting: Set(paths)) { try await Core.shared.add(paths) }
    }

    private func remove(_ ids: Set<ExclusionItem.ID>) {
        edit(selecting: []) { try await Core.shared.remove(ids.sorted()) }
    }

    private func edit(selecting ids: Set<ExclusionItem.ID>, _ change: @escaping () async throws -> Void) {
        editing = true
        Task {
            do {
                try await change()
            } catch {
                editError = error.localizedDescription
            }
            await load()
            selection = ids.intersection(items.map(\.id))
            editing = false
        }
    }

    /// Only folders from the user's list: a scan would exclude the others again.
    /// Not during a scan either, which has read that list already.
    private func canRemove(_ ids: Set<ExclusionItem.ID>) -> Bool {
        !editing && !model.isScanning && !ids.isEmpty
            && items.filter { ids.contains($0.id) }.allSatisfy(\.isManual)
    }

    private var removeHelp: String {
        if model.isScanning { return "Wait for the scan to finish" }
        if selection.isEmpty || canRemove(selection) { return "Put the selected folders back into backups" }
        return "Only folders you added can be removed here. To keep another one, use a ! pattern in .tmignore"
    }

    // MARK: - Actions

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
