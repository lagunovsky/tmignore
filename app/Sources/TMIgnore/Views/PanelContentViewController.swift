import AppKit
import Combine
import SwiftUI

class PanelContentViewController: NSViewController, ExpandableSectionDelegate {
    private var cancellables = Set<AnyCancellable>()
    private var model: AppModel { AppModel.shared }

    // Layout constants
    static let containerWidth: CGFloat = 260
    private let rowHeight: CGFloat = 28
    private let sectionHeaderHeight: CGFloat = 32
    private let dividerHeight: CGFloat = 1
    private let footerPadding: CGFloat = 2
    private let animationDuration: TimeInterval = 0.2
    private let settingsContentHeight: CGFloat = 140

    weak var panel: PopoverPanel?

    /// Option-click on the menu bar icon: rows for rarely needed actions.
    var showAdvancedOptions = false {
        didSet { updateAdvancedRows() }
    }

    private lazy var header = PanelHeaderView { [weak self] in self?.model.scanNow() }
    private lazy var statusRows = StatusRowsView { [weak self] in
        self?.panel?.close()
        ExclusionsWindowController.shared.show()
    }
    private lazy var settingsSection: ExpandableSectionView = {
        let host = NSHostingView(rootView: SettingsContentView())
        host.translatesAutoresizingMaskIntoConstraints = false
        return ExpandableSectionView(title: "Settings", icon: "gearshape", contentView: host)
    }()
    private let footerStack = NSStackView()
    private var accessRow: HoverRowView?
    private var stateFileRow: HoverRowView?

    private let mainStack: NSStackView = {
        let stack = NSStackView()
        stack.orientation = .vertical
        stack.alignment = .width
        stack.spacing = 0
        stack.translatesAutoresizingMaskIntoConstraints = false
        return stack
    }()

    override func loadView() {
        let container = NSView()
        container.wantsLayer = true
        self.view = container
    }

    override func viewDidLoad() {
        super.viewDidLoad()
        setupUI()
        setupBindings()
        updateAll()
    }

    private func setupUI() {
        let visualEffect = NSVisualEffectView()
        visualEffect.material = .popover
        visualEffect.state = .active
        visualEffect.wantsLayer = true
        visualEffect.translatesAutoresizingMaskIntoConstraints = false
        visualEffect.layer?.cornerRadius = 6
        visualEffect.layer?.cornerCurve = .continuous
        visualEffect.layer?.masksToBounds = true
        visualEffect.layer?.borderWidth = 0.5
        visualEffect.layer?.borderColor = NSColor.white.withAlphaComponent(0.2).cgColor

        view.addSubview(visualEffect)
        visualEffect.addSubview(mainStack)

        NSLayoutConstraint.activate([
            visualEffect.topAnchor.constraint(equalTo: view.topAnchor),
            visualEffect.leadingAnchor.constraint(equalTo: view.leadingAnchor),
            visualEffect.trailingAnchor.constraint(equalTo: view.trailingAnchor),
            visualEffect.bottomAnchor.constraint(equalTo: view.bottomAnchor),

            mainStack.topAnchor.constraint(equalTo: visualEffect.topAnchor),
            mainStack.leadingAnchor.constraint(equalTo: visualEffect.leadingAnchor),
            mainStack.trailingAnchor.constraint(equalTo: visualEffect.trailingAnchor),
            mainStack.widthAnchor.constraint(equalToConstant: Self.containerWidth),
        ])

        mainStack.addArrangedSubview(header)
        mainStack.addArrangedSubview(createDivider())
        mainStack.addArrangedSubview(statusRows)
        mainStack.addArrangedSubview(createDivider())
        setupSettingsSection()
        setupFooter()
    }

    private func setupSettingsSection() {
        settingsSection.expandedHeight = settingsContentHeight
        settingsSection.delegate = self
        settingsSection.setInitialExpanded(model.settingsSectionExpanded)
        mainStack.addArrangedSubview(settingsSection)
        settingsSection.widthAnchor.constraint(equalToConstant: Self.containerWidth).isActive = true

        let footerDivider = createDivider()
        settingsSection.bottomDivider = footerDivider
        if model.settingsSectionExpanded {
            footerDivider.alphaValue = 0
        }
        mainStack.addArrangedSubview(footerDivider)
    }

    private func setupBindings() {
        // objectWillChange fires before the change; receive(on:) defers the read until after it.
        model.objectWillChange
            .receive(on: DispatchQueue.main)
            .sink { [weak self] _ in self?.updateAll() }
            .store(in: &cancellables)

        // Relative times ("5 min ago") go stale while the panel is open
        Timer.publish(every: 30, on: .main, in: .common)
            .autoconnect()
            .sink { [weak self] _ in self?.updateAll() }
            .store(in: &cancellables)
    }

    private func updateAll() {
        header.update(from: model)
        statusRows.update(from: model)
        updateFooter()
    }

    // MARK: - Height

    func calculateHeight() -> CGFloat {
        var footerRows = 3  // Check for Updates + About + Quit
        if !model.hasFullDiskAccess { footerRows += 1 }
        if showAdvancedOptions { footerRows += 1 }
        let statusHeight = CGFloat(StatusRowsView.rowCount) * StatusRowsView.rowHeight
        return PanelHeaderView.height + dividerHeight + statusHeight + dividerHeight
            + sectionHeaderHeight + settingsSection.currentHeight
            + dividerHeight + CGFloat(footerRows) * rowHeight + footerPadding
    }

    // MARK: - ExpandableSectionDelegate

    func sectionWillToggle(section: ExpandableSectionView, expanding: Bool) {
        model.settingsSectionExpanded = expanding

        // The section has already flipped isExpanded, so this is the target height
        let newPanelHeight = calculateHeight()

        NSAnimationContext.runAnimationGroup { context in
            context.duration = animationDuration
            context.timingFunction = CAMediaTimingFunction(name: .easeInEaseOut)
            context.allowsImplicitAnimation = true

            section.setExpanded(expanding, animated: true)

            if let panel {
                var newFrame = panel.frame
                let topY = newFrame.maxY
                newFrame.size.height = newPanelHeight
                newFrame.origin.y = topY - newPanelHeight
                panel.animator().setFrame(newFrame, display: false)
            }

            section.rotateChevron(expanded: expanding)
        }
    }

    // MARK: - Footer

    private func setupFooter() {
        footerStack.orientation = .vertical
        footerStack.spacing = 0
        footerStack.edgeInsets = NSEdgeInsets(top: 0, left: 0, bottom: 2, right: 0)
        footerStack.translatesAutoresizingMaskIntoConstraints = false

        let rows = [
            HoverRowView(title: "Check for Updates…") { [weak self] in
                self?.panel?.close()
                Updater.shared.checkForUpdates()
            },
            HoverRowView(title: "About") { [weak self] in
                self?.panel?.close()
                NSApplication.shared.orderFrontStandardAboutPanel(nil)
                NSApp.activate(ignoringOtherApps: true)
            },
            HoverRowView(title: "Quit") { NSApplication.shared.terminate(nil) },
        ]
        for row in rows {
            footerStack.addArrangedSubview(row)
        }
        mainStack.addArrangedSubview(footerStack)
    }

    private func updateFooter() {
        let needsRow = !model.hasFullDiskAccess
        guard needsRow != (accessRow != nil) else { return }

        if let row = accessRow {
            footerStack.removeArrangedSubview(row)
            row.removeFromSuperview()
            accessRow = nil
        } else {
            let row = HoverRowView(
                title: "Allow Full Disk Access…",
                icon: "exclamationmark.triangle.fill",
                iconColor: .systemYellow
            ) { [weak self] in
                self?.panel?.close()
                FullDiskAccess.requestAccess()
            }
            accessRow = row
            footerStack.insertArrangedSubview(row, at: 0)
        }
        resizePanelToFit()
    }

    private func updateAdvancedRows() {
        if let row = stateFileRow {
            footerStack.removeArrangedSubview(row)
            row.removeFromSuperview()
            stateFileRow = nil
        }
        if showAdvancedOptions {
            let row = HoverRowView(title: "Show State File") { [weak self] in
                self?.panel?.close()
                self?.model.revealState()
            }
            stateFileRow = row
            // Above Check for Updates, below the Full Disk Access row if it's there
            footerStack.insertArrangedSubview(row, at: accessRow == nil ? 0 : 1)
        }
        resizePanelToFit()
    }

    /// Keeps the top edge in place, so the panel grows and shrinks downwards from the menu bar.
    private func resizePanelToFit() {
        guard let panel, panel.isVisible else { return }
        let newHeight = calculateHeight()
        var newFrame = panel.frame
        newFrame.origin.y = newFrame.maxY - newHeight
        newFrame.size.height = newHeight
        panel.setFrame(newFrame, display: true)
    }

    // MARK: - Divider

    private func createDivider() -> NSView {
        let container = NSView()
        container.translatesAutoresizingMaskIntoConstraints = false

        // Not separatorColor: inside the vibrant popover material it resolves to an opaque dark gray
        // meant for vibrancy blending, which a plain layer fill shows as a black line.
        let line = ColorView(backgroundColor: .overlay(0.1))
        line.translatesAutoresizingMaskIntoConstraints = false
        container.addSubview(line)

        NSLayoutConstraint.activate([
            container.heightAnchor.constraint(equalToConstant: 1),
            line.leadingAnchor.constraint(equalTo: container.leadingAnchor, constant: 12),
            line.trailingAnchor.constraint(equalTo: container.trailingAnchor, constant: -12),
            line.heightAnchor.constraint(equalToConstant: 1),
            line.centerYAnchor.constraint(equalTo: container.centerYAnchor),
        ])

        return container
    }
}
