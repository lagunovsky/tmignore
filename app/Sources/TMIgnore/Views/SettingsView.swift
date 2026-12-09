import SwiftUI

struct SettingsContentView: View {
    @ObservedObject private var model = AppModel.shared
    @ObservedObject private var launchManager = LaunchAtLoginManager.shared

    private static let gitignoreHelp =
        "Also exclude files and folders matched by .gitignore files in your projects: "
        + "build output, generated code, local caches. Anything ignored by git is usually "
        + "reproducible, but check that nothing you care about is only on this Mac."

    var body: some View {
        VStack(alignment: .leading, spacing: 7) {
            Toggle(
                "Launch at login",
                isOn: Binding(
                    get: { launchManager.isEnabled },
                    set: { launchManager.setEnabled($0) }
                ))
            gitignoreRow
            intervalSection
                .padding(.top, 3)
            SettingsLinkRow(title: "Edit Config…", icon: "doc.text") { model.editConfig() }
                .padding(.top, 1)
        }
        .toggleStyle(.checkbox)
        .font(.system(size: 12))
        .frame(maxWidth: .infinity, alignment: .leading)
        .padding(.horizontal, 12)
        .padding(.top, 10)
        .padding(.bottom, 6)
    }

    private var gitignoreRow: some View {
        HStack(spacing: 4) {
            Toggle(
                "Exclude what .gitignore ignores",
                isOn: Binding(
                    get: { model.honorsGitignore },
                    set: { model.setHonorsGitignore($0) }
                ))
            Image(systemName: "info.circle")
                .foregroundStyle(.secondary)
                .help(Self.gitignoreHelp)
                .accessibilityLabel(Self.gitignoreHelp)
        }
    }

    private var intervalSection: some View {
        VStack(alignment: .leading, spacing: 5) {
            HStack {
                Text("Scan every")
                Spacer()
                if !AppModel.intervalChoices.contains(where: { $0.seconds == model.intervalSeconds }) {
                    Text(customIntervalLabel).foregroundStyle(.secondary)
                }
            }
            HStack(spacing: 6) {
                ForEach(AppModel.intervalChoices, id: \.seconds) { choice in
                    ChoiceButton(label: choice.label, isSelected: model.intervalSeconds == choice.seconds) {
                        model.setInterval(choice.seconds)
                    }
                }
            }
        }
    }

    /// A value set in config.toml that none of the buttons matches.
    private var customIntervalLabel: String {
        let formatter = DateComponentsFormatter()
        formatter.unitsStyle = .abbreviated
        formatter.allowedUnits = [.day, .hour, .minute]
        return formatter.string(from: TimeInterval(model.intervalSeconds)) ?? "\(model.intervalSeconds) s"
    }
}

/// A grid button in Lucid's style: tinted when selected or hovered.
private struct ChoiceButton: View {
    let label: String
    let isSelected: Bool
    let action: () -> Void

    @State private var isHovered = false

    var body: some View {
        Button(action: action) {
            Text(label)
                .font(.system(size: 11, weight: isSelected ? .semibold : .regular))
                .frame(maxWidth: .infinity)
                .padding(.vertical, 5)
                .background(
                    RoundedRectangle(cornerRadius: 6, style: .continuous)
                        .fill(background)
                )
                .foregroundStyle(isSelected ? .white : .primary)
        }
        .buttonStyle(.plain)
        .onHover { isHovered = $0 }
        .accessibilityAddTraits(isSelected ? .isSelected : [])
    }

    private var background: Color {
        if isSelected { return .accentColor }
        return Color.secondary.opacity(isHovered ? 0.25 : 0.15)
    }
}

/// A full-width row that acts like a menu item, for actions inside the section.
private struct SettingsLinkRow: View {
    let title: String
    let icon: String
    let action: () -> Void

    @State private var isHovered = false

    var body: some View {
        Button(action: action) {
            HStack(spacing: 6) {
                Image(systemName: icon)
                    .foregroundStyle(.secondary)
                    .frame(width: 14)
                    .accessibilityHidden(true)
                Text(title)
                Spacer()
            }
            .padding(.horizontal, 6)
            .padding(.vertical, 4)
            .contentShape(Rectangle())
            .background(
                RoundedRectangle(cornerRadius: 5, style: .continuous)
                    .fill(Color.secondary.opacity(isHovered ? 0.2 : 0))
            )
        }
        .buttonStyle(.plain)
        .padding(.horizontal, -6)
        .onHover { isHovered = $0 }
    }
}
