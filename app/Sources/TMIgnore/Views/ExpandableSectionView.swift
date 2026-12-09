import AppKit

protocol ExpandableSectionDelegate: AnyObject {
    func sectionWillToggle(section: ExpandableSectionView, expanding: Bool)
}

class ExpandableSectionView: NSView {
    private let title: String
    private let icon: String
    private let contentView: NSView

    weak var delegate: ExpandableSectionDelegate?

    private(set) var isExpanded = false
    private let chevronImageView = NSImageView()
    private let contentContainer = ColorView(backgroundColor: .overlay(0.1))
    private let headerContainer = NSView()
    private let headerBackground = ColorView()
    private lazy var contentHeightConstraint = contentContainer.heightAnchor.constraint(equalToConstant: 0)
    private lazy var chevronTrailingConstraint = chevronImageView.trailingAnchor.constraint(
        equalTo: headerContainer.trailingAnchor, constant: -17)
    private var trackingArea: NSTrackingArea?

    var expandedHeight: CGFloat = 0 {
        didSet {
            if isExpanded {
                contentHeightConstraint.constant = expandedHeight
            }
        }
    }

    weak var bottomDivider: NSView?

    var currentHeight: CGFloat {
        return isExpanded ? expandedHeight : 0
    }

    init(title: String, icon: String, contentView: NSView) {
        self.title = title
        self.icon = icon
        self.contentView = contentView
        super.init(frame: .zero)
        setupUI()
    }

    required init?(coder _: NSCoder) {
        fatalError("init(coder:) has not been implemented")
    }

    private func setupUI() {
        translatesAutoresizingMaskIntoConstraints = false
        setupHeader()
        setupContent()
        addSubview(headerContainer)
        addSubview(contentContainer)

        NSLayoutConstraint.activate([
            headerContainer.topAnchor.constraint(equalTo: topAnchor),
            headerContainer.leadingAnchor.constraint(equalTo: leadingAnchor),
            headerContainer.trailingAnchor.constraint(equalTo: trailingAnchor),
            headerContainer.heightAnchor.constraint(equalToConstant: 32),

            contentContainer.topAnchor.constraint(equalTo: headerContainer.bottomAnchor),
            contentContainer.leadingAnchor.constraint(equalTo: leadingAnchor),
            contentContainer.trailingAnchor.constraint(equalTo: trailingAnchor),
            contentContainer.bottomAnchor.constraint(equalTo: bottomAnchor),
            contentHeightConstraint,
        ])
    }

    private func setupHeader() {
        headerContainer.translatesAutoresizingMaskIntoConstraints = false
        headerBackground.layer?.cornerRadius = 6
        headerBackground.translatesAutoresizingMaskIntoConstraints = false

        let iconView = NSImageView()
        iconView.image = NSImage(systemSymbolName: icon, accessibilityDescription: nil)
        iconView.contentTintColor = .secondaryLabelColor
        iconView.translatesAutoresizingMaskIntoConstraints = false

        let titleLabel = NSTextField(labelWithString: title)
        titleLabel.font = .systemFont(ofSize: 13)
        titleLabel.lineBreakMode = .byClipping
        titleLabel.translatesAutoresizingMaskIntoConstraints = false
        titleLabel.setContentCompressionResistancePriority(.required, for: .horizontal)

        let chevronConfig = NSImage.SymbolConfiguration(pointSize: 12, weight: .medium)
        chevronImageView.image = NSImage(systemSymbolName: "chevron.right", accessibilityDescription: nil)?
            .withSymbolConfiguration(chevronConfig)
        chevronImageView.contentTintColor = .tertiaryLabelColor
        chevronImageView.translatesAutoresizingMaskIntoConstraints = false
        chevronImageView.setContentHuggingPriority(.required, for: .horizontal)
        chevronImageView.setContentCompressionResistancePriority(.required, for: .horizontal)

        for view in [headerBackground, iconView, titleLabel, chevronImageView] {
            headerContainer.addSubview(view)
        }
        headerContainer.addGestureRecognizer(NSClickGestureRecognizer(target: self, action: #selector(toggle)))

        NSLayoutConstraint.activate([
            headerBackground.leadingAnchor.constraint(equalTo: headerContainer.leadingAnchor, constant: 4),
            headerBackground.trailingAnchor.constraint(equalTo: headerContainer.trailingAnchor, constant: -4),
            headerBackground.topAnchor.constraint(equalTo: headerContainer.topAnchor, constant: 2),
            headerBackground.bottomAnchor.constraint(equalTo: headerContainer.bottomAnchor, constant: -2),

            iconView.leadingAnchor.constraint(equalTo: headerContainer.leadingAnchor, constant: 12),
            iconView.centerYAnchor.constraint(equalTo: headerContainer.centerYAnchor),
            iconView.widthAnchor.constraint(equalToConstant: 16),
            iconView.heightAnchor.constraint(equalToConstant: 16),

            titleLabel.leadingAnchor.constraint(equalTo: iconView.trailingAnchor, constant: 8),
            titleLabel.centerYAnchor.constraint(equalTo: headerContainer.centerYAnchor),
            titleLabel.trailingAnchor.constraint(equalTo: chevronImageView.leadingAnchor, constant: -8),

            chevronImageView.centerYAnchor.constraint(equalTo: headerContainer.centerYAnchor),
            chevronTrailingConstraint,
        ])
    }

    private func setupContent() {
        contentContainer.translatesAutoresizingMaskIntoConstraints = false
        contentContainer.layer?.masksToBounds = true

        let topBorder = ColorView(backgroundColor: .overlay(0.15))
        topBorder.translatesAutoresizingMaskIntoConstraints = false
        let bottomBorder = ColorView(backgroundColor: .overlay(0.15))
        bottomBorder.translatesAutoresizingMaskIntoConstraints = false
        contentView.translatesAutoresizingMaskIntoConstraints = false
        for view in [topBorder, bottomBorder, contentView] {
            contentContainer.addSubview(view)
        }

        NSLayoutConstraint.activate([
            topBorder.topAnchor.constraint(equalTo: contentContainer.topAnchor),
            topBorder.leadingAnchor.constraint(equalTo: contentContainer.leadingAnchor),
            topBorder.trailingAnchor.constraint(equalTo: contentContainer.trailingAnchor),
            topBorder.heightAnchor.constraint(equalToConstant: 1),

            bottomBorder.bottomAnchor.constraint(equalTo: contentContainer.bottomAnchor),
            bottomBorder.leadingAnchor.constraint(equalTo: contentContainer.leadingAnchor),
            bottomBorder.trailingAnchor.constraint(equalTo: contentContainer.trailingAnchor),
            bottomBorder.heightAnchor.constraint(equalToConstant: 1),

            contentView.topAnchor.constraint(equalTo: contentContainer.topAnchor),
            contentView.leadingAnchor.constraint(equalTo: contentContainer.leadingAnchor),
            contentView.trailingAnchor.constraint(equalTo: contentContainer.trailingAnchor),
        ])
    }

    @objc private func toggle() {
        isExpanded.toggle()
        delegate?.sectionWillToggle(section: self, expanding: isExpanded)
    }

    func setExpanded(_ expanded: Bool, animated: Bool = false) {
        let newHeight = expanded ? expandedHeight : 0
        let dividerAlpha: CGFloat = expanded ? 0 : 1

        if animated {
            contentHeightConstraint.animator().constant = newHeight
            bottomDivider?.animator().alphaValue = dividerAlpha
        } else {
            contentHeightConstraint.constant = newHeight
            bottomDivider?.alphaValue = dividerAlpha
        }
    }

    func setInitialExpanded(_ expanded: Bool) {
        isExpanded = expanded
        setExpanded(expanded, animated: false)
        updateChevronIcon(expanded: expanded)
    }

    private func updateChevronIcon(expanded: Bool) {
        let symbolName = expanded ? "chevron.down" : "chevron.right"
        let pointSize: CGFloat = expanded ? 13 : 12
        let trailingOffset: CGFloat = expanded ? -14 : -17
        let config = NSImage.SymbolConfiguration(pointSize: pointSize, weight: .medium)
        chevronImageView.image = NSImage(systemSymbolName: symbolName, accessibilityDescription: nil)?
            .withSymbolConfiguration(config)
        chevronTrailingConstraint.constant = trailingOffset
    }

    private weak var pendingChevron: NSImageView?

    func rotateChevron(expanded: Bool) {
        // Remove any pending chevron from previous animation
        pendingChevron?.removeFromSuperview()

        let symbolName = expanded ? "chevron.down" : "chevron.right"
        let pointSize: CGFloat = expanded ? 13 : 12
        let trailingOffset: CGFloat = expanded ? -14 : -17
        let config = NSImage.SymbolConfiguration(pointSize: pointSize, weight: .medium)

        // Create temporary chevron for cross-fade
        let newChevron = NSImageView()
        newChevron.image = NSImage(systemSymbolName: symbolName, accessibilityDescription: nil)?
            .withSymbolConfiguration(config)
        newChevron.contentTintColor = .tertiaryLabelColor
        newChevron.translatesAutoresizingMaskIntoConstraints = false
        newChevron.alphaValue = 0
        headerContainer.addSubview(newChevron)
        pendingChevron = newChevron

        NSLayoutConstraint.activate([
            newChevron.centerYAnchor.constraint(equalTo: headerContainer.centerYAnchor),
            newChevron.trailingAnchor.constraint(equalTo: headerContainer.trailingAnchor, constant: trailingOffset),
        ])

        NSAnimationContext.runAnimationGroup { context in
            context.duration = 0.15
            context.timingFunction = CAMediaTimingFunction(name: .easeInEaseOut)
            chevronImageView.animator().alphaValue = 0
            newChevron.animator().alphaValue = 1
        } completionHandler: { [weak self] in
            self?.chevronImageView.image = newChevron.image
            self?.chevronImageView.alphaValue = 1
            self?.chevronTrailingConstraint.constant = trailingOffset
            newChevron.removeFromSuperview()
            self?.pendingChevron = nil
        }
    }

    // MARK: - Hover

    override func updateTrackingAreas() {
        super.updateTrackingAreas()

        if let trackingArea = trackingArea {
            removeTrackingArea(trackingArea)
        }

        let newTrackingArea = NSTrackingArea(
            rect: headerContainer.frame,
            options: [.mouseEnteredAndExited, .activeInActiveApp],
            owner: self,
            userInfo: nil
        )
        trackingArea = newTrackingArea
        addTrackingArea(newTrackingArea)
    }

    override func mouseEntered(with event: NSEvent) {
        let location = convert(event.locationInWindow, from: nil)
        guard headerContainer.frame.contains(location) else { return }

        headerBackground.setHighlighted(true)
    }

    override func mouseExited(with _: NSEvent) {
        headerBackground.setHighlighted(false)
    }

}
