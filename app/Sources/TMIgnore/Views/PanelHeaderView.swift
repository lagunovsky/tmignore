import AppKit

/// Title, a status line, and the Scan Now button. A spinner takes its place while
/// a scan runs; a scheduled, low priority scan keeps a button that restarts it at
/// full speed.
final class PanelHeaderView: NSView {
    static let height: CGFloat = 52

    private let subtitle = NSTextField(labelWithString: "")
    private let scanButton = NSButton()
    private let spinner = NSProgressIndicator()

    init(onScan: @escaping () -> Void) {
        self.onScan = onScan
        super.init(frame: .zero)
        setupUI()
    }

    @available(*, unavailable)
    required init?(coder _: NSCoder) {
        fatalError("init(coder:) has not been implemented")
    }

    private let onScan: () -> Void

    private func setupUI() {
        translatesAutoresizingMaskIntoConstraints = false

        let title = NSTextField(labelWithString: "TMIgnore")
        title.font = .systemFont(ofSize: 13, weight: .semibold)

        subtitle.font = .systemFont(ofSize: 11)
        subtitle.textColor = .secondaryLabelColor
        subtitle.lineBreakMode = .byTruncatingTail
        subtitle.setContentCompressionResistancePriority(.defaultLow, for: .horizontal)

        let config = NSImage.SymbolConfiguration(pointSize: 13, weight: .medium)
        scanButton.image = NSImage(systemSymbolName: "arrow.clockwise", accessibilityDescription: "Scan Now")?
            .withSymbolConfiguration(config)
        scanButton.isBordered = false
        scanButton.contentTintColor = .secondaryLabelColor
        scanButton.toolTip = "Scan Now"
        scanButton.target = self
        scanButton.action = #selector(scanClicked)

        spinner.style = .spinning
        spinner.controlSize = .small
        spinner.isDisplayedWhenStopped = false

        for view in [title, subtitle, scanButton, spinner] {
            view.translatesAutoresizingMaskIntoConstraints = false
            addSubview(view)
        }

        NSLayoutConstraint.activate([
            heightAnchor.constraint(equalToConstant: Self.height),

            title.leadingAnchor.constraint(equalTo: leadingAnchor, constant: 12),
            title.topAnchor.constraint(equalTo: topAnchor, constant: 12),

            subtitle.leadingAnchor.constraint(equalTo: title.leadingAnchor),
            subtitle.topAnchor.constraint(equalTo: title.bottomAnchor, constant: 1),
            subtitle.trailingAnchor.constraint(lessThanOrEqualTo: scanButton.leadingAnchor, constant: -8),

            scanButton.trailingAnchor.constraint(equalTo: trailingAnchor, constant: -12),
            scanButton.centerYAnchor.constraint(equalTo: centerYAnchor),
            scanButton.widthAnchor.constraint(equalToConstant: 22),
            scanButton.heightAnchor.constraint(equalToConstant: 22),

            spinner.centerXAnchor.constraint(equalTo: scanButton.centerXAnchor),
            spinner.centerYAnchor.constraint(equalTo: scanButton.centerYAnchor),
        ])
    }

    @MainActor
    func update(from model: AppModel) {
        var tooltip: String?
        if model.isScanning {
            subtitle.stringValue = Format.progress(model.progress, background: model.isBackgroundScan)
        } else if let error = model.lastError {
            subtitle.stringValue = "Error: \(error)"
            tooltip = error
        } else if let last = model.status?.lastScan {
            subtitle.stringValue = last.failures > 0 ? "\(last.failures) folders could not be excluded" : "Up to date"
        } else {
            subtitle.stringValue = model.status == nil ? "Loading…" : "Not scanned yet"
        }
        subtitle.toolTip = tooltip

        let fullSpeed = model.isBackgroundScan
        scanButton.image = NSImage(
            systemSymbolName: fullSpeed ? "hare" : "arrow.clockwise",
            accessibilityDescription: fullSpeed ? "Scan at Full Speed" : "Scan Now"
        )?
        .withSymbolConfiguration(NSImage.SymbolConfiguration(pointSize: 13, weight: .medium))
        scanButton.toolTip = fullSpeed ? "Scan at full speed" : "Scan Now"
        scanButton.isHidden = model.isScanning && !fullSpeed
        if model.isScanning && !fullSpeed {
            spinner.startAnimation(nil)
        } else {
            spinner.stopAnimation(nil)
        }
    }

    @objc private func scanClicked() {
        onScan()
    }
}
