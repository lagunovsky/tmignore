import AppKit

/// Label–value rows: last and next scan, what's excluded, disk access.
final class StatusRowsView: NSStackView {
    static let rowHeight: CGFloat = 28

    private enum Row: CaseIterable {
        case last
        case next
        case excluded
        case access

        var icon: String {
            switch self {
            case .last: return "clock"
            case .next: return "calendar.badge.clock"
            case .excluded: return "externaldrive.badge.xmark"
            case .access: return "lock.shield"
            }
        }

        var label: String {
            switch self {
            case .last: return "Last scan"
            case .next: return "Next scan"
            case .excluded: return "Excluded"
            case .access: return "Disk access"
            }
        }
    }

    static var rowCount: Int { Row.allCases.count }

    private var values: [Row: NSTextField] = [:]
    private let onShowExcluded: () -> Void

    /// `onShowExcluded` runs when the Excluded row is clicked.
    init(onShowExcluded: @escaping () -> Void) {
        self.onShowExcluded = onShowExcluded
        super.init(frame: .zero)
        orientation = .vertical
        spacing = 0
        translatesAutoresizingMaskIntoConstraints = false
        for row in Row.allCases {
            addArrangedSubview(makeRow(row))
        }
    }

    @available(*, unavailable)
    required init?(coder _: NSCoder) {
        fatalError("init(coder:) has not been implemented")
    }

    private func makeRow(_ row: Row) -> NSView {
        // The Excluded row opens the list of excluded folders, so it reads as a link
        let clickable = row == .excluded
        let container = clickable ? HoverableView(action: onShowExcluded) : NSView()
        container.translatesAutoresizingMaskIntoConstraints = false

        let config = NSImage.SymbolConfiguration(textStyle: .body, scale: .medium)
        let iconView = NSImageView()
        iconView.image = NSImage(systemSymbolName: row.icon, accessibilityDescription: nil)?
            .withSymbolConfiguration(config)
        iconView.contentTintColor = .secondaryLabelColor

        let labelField = NSTextField(labelWithString: row.label)
        labelField.font = .systemFont(ofSize: 13)
        labelField.setContentCompressionResistancePriority(.required, for: .horizontal)
        let valueField = Self.makeValueField()
        values[row] = valueField

        let chevron = Self.makeChevron()
        chevron.isHidden = !clickable

        for view in [iconView, labelField, valueField, chevron] {
            view.translatesAutoresizingMaskIntoConstraints = false
            container.addSubview(view)
        }

        NSLayoutConstraint.activate([
            iconView.leadingAnchor.constraint(equalTo: container.leadingAnchor, constant: 12),
            iconView.centerYAnchor.constraint(equalTo: container.centerYAnchor),
            iconView.widthAnchor.constraint(equalToConstant: 16),
            iconView.heightAnchor.constraint(equalToConstant: 16),

            labelField.leadingAnchor.constraint(equalTo: iconView.trailingAnchor, constant: 8),
            labelField.centerYAnchor.constraint(equalTo: container.centerYAnchor),

            chevron.trailingAnchor.constraint(equalTo: container.trailingAnchor, constant: -12),
            chevron.centerYAnchor.constraint(equalTo: container.centerYAnchor),
            valueField.trailingAnchor.constraint(
                equalTo: clickable ? chevron.leadingAnchor : container.trailingAnchor,
                constant: clickable ? -6 : -12
            ),
            valueField.centerYAnchor.constraint(equalTo: container.centerYAnchor),
            valueField.leadingAnchor.constraint(greaterThanOrEqualTo: labelField.trailingAnchor, constant: 8),
        ])
        if !clickable {
            container.heightAnchor.constraint(equalToConstant: Self.rowHeight).isActive = true
        }
        return container
    }

    private static func makeValueField() -> NSTextField {
        let field = NSTextField(labelWithString: "—")
        field.font = .systemFont(ofSize: 13)
        field.textColor = .secondaryLabelColor
        field.alignment = .right
        field.lineBreakMode = .byTruncatingTail
        field.setContentCompressionResistancePriority(.defaultLow, for: .horizontal)
        return field
    }

    private static func makeChevron() -> NSImageView {
        let chevron = NSImageView()
        chevron.image = NSImage(systemSymbolName: "chevron.right", accessibilityDescription: nil)?
            .withSymbolConfiguration(NSImage.SymbolConfiguration(pointSize: 11, weight: .medium))
        chevron.contentTintColor = .tertiaryLabelColor
        chevron.setContentHuggingPriority(.required, for: .horizontal)
        return chevron
    }

    @MainActor
    func update(from model: AppModel) {
        let last = model.status?.lastScan

        values[.last]?.stringValue =
            model.isScanning ? "In progress" : last.map { Format.relative($0.finishedAt) } ?? "Never"
        values[.last]?.toolTip = last.map {
            "Took \(Int($0.durationSecs.rounded())) s, \(Format.count($0.visitedDirs)) folders scanned"
        }

        if !model.isScanning, let next = model.nextScanDate {
            values[.next]?.stringValue = Format.relative(max(next, Date()))
        } else {
            values[.next]?.stringValue = "—"
        }

        if let last {
            values[.excluded]?.stringValue =
                "\(Format.count(UInt64(last.totalExcluded))) · \(Format.bytes(last.totalBytes))"
            values[.excluded]?.toolTip = "\(last.excludedNew) added by the last scan (\(Format.bytes(last.bytesNew)))"
        } else {
            values[.excluded]?.stringValue = "—"
            values[.excluded]?.toolTip = nil
        }

        values[.access]?.stringValue = model.hasFullDiskAccess ? "Full" : "Limited"
        values[.access]?.textColor = model.hasFullDiskAccess ? .secondaryLabelColor : .systemOrange
    }
}
