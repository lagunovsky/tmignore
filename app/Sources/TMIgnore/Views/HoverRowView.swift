import AppKit

/// A row that tints under the pointer and runs an action when clicked.
class HoverableView: NSView {
    private let action: () -> Void
    private var trackingArea: NSTrackingArea?
    private let backgroundView = ColorView()

    init(action: @escaping () -> Void) {
        self.action = action
        super.init(frame: .zero)
        translatesAutoresizingMaskIntoConstraints = false

        backgroundView.layer?.cornerRadius = 6
        backgroundView.translatesAutoresizingMaskIntoConstraints = false
        addSubview(backgroundView)
        addGestureRecognizer(NSClickGestureRecognizer(target: self, action: #selector(handleClick)))

        NSLayoutConstraint.activate([
            heightAnchor.constraint(equalToConstant: 28),
            backgroundView.leadingAnchor.constraint(equalTo: leadingAnchor, constant: 4),
            backgroundView.trailingAnchor.constraint(equalTo: trailingAnchor, constant: -4),
            backgroundView.topAnchor.constraint(equalTo: topAnchor, constant: 2),
            backgroundView.bottomAnchor.constraint(equalTo: bottomAnchor, constant: -2),
        ])
    }

    @available(*, unavailable)
    required init?(coder _: NSCoder) {
        fatalError("init(coder:) has not been implemented")
    }

    @objc private func handleClick() {
        action()
    }

    override func updateTrackingAreas() {
        super.updateTrackingAreas()
        if let trackingArea {
            removeTrackingArea(trackingArea)
        }
        let newTrackingArea = NSTrackingArea(
            rect: bounds,
            options: [.mouseEnteredAndExited, .activeInActiveApp],
            owner: self,
            userInfo: nil
        )
        trackingArea = newTrackingArea
        addTrackingArea(newTrackingArea)
    }

    override func mouseEntered(with _: NSEvent) {
        backgroundView.setHighlighted(true)
    }

    override func mouseExited(with _: NSEvent) {
        backgroundView.setHighlighted(false)
    }
}

/// A menu-like row: an optional icon and a title.
final class HoverRowView: HoverableView {
    init(title: String, icon: String? = nil, iconColor: NSColor? = nil, action: @escaping () -> Void) {
        super.init(action: action)

        let label = NSTextField(labelWithString: title)
        label.font = .systemFont(ofSize: 13)
        label.textColor = .labelColor
        label.translatesAutoresizingMaskIntoConstraints = false
        addSubview(label)

        let labelLeading: NSLayoutConstraint
        if let icon {
            let iconView = NSImageView()
            iconView.image = NSImage(systemSymbolName: icon, accessibilityDescription: nil)
            iconView.contentTintColor = iconColor ?? .secondaryLabelColor
            iconView.translatesAutoresizingMaskIntoConstraints = false
            addSubview(iconView)

            NSLayoutConstraint.activate([
                iconView.leadingAnchor.constraint(equalTo: leadingAnchor, constant: 12),
                iconView.centerYAnchor.constraint(equalTo: centerYAnchor),
                iconView.widthAnchor.constraint(equalToConstant: 16),
                iconView.heightAnchor.constraint(equalToConstant: 16),
            ])
            labelLeading = label.leadingAnchor.constraint(equalTo: iconView.trailingAnchor, constant: 6)
        } else {
            labelLeading = label.leadingAnchor.constraint(equalTo: leadingAnchor, constant: 12)
        }

        NSLayoutConstraint.activate([
            labelLeading,
            label.centerYAnchor.constraint(equalTo: centerYAnchor),
        ])
    }
}
