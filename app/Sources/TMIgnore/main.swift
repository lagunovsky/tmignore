import AppKit

/// Never shown in a menu bar app, but it is what gives ⌘W and ⌘Q to windows such as About.
@MainActor
private func makeMainMenu() -> NSMenu {
    let appMenu = NSMenu()
    appMenu.addItem(withTitle: "Close Window", action: #selector(NSWindow.performClose(_:)), keyEquivalent: "w")
    appMenu.addItem(withTitle: "Quit TMIgnore", action: #selector(NSApplication.terminate(_:)), keyEquivalent: "q")
    let appItem = NSMenuItem()
    appItem.submenu = appMenu
    let mainMenu = NSMenu()
    mainMenu.addItem(appItem)
    return mainMenu
}

// Plain AppKit entry point: a SwiftUI App needs at least one scene, and macOS can restore
// or open that scene's window on its own, which a menu bar app has no use for.
MainActor.assumeIsolated {
    let delegate = AppDelegate()
    NSApplication.shared.delegate = delegate
    NSApplication.shared.mainMenu = makeMainMenu()
    withExtendedLifetime(delegate) {
        NSApplication.shared.run()
    }
}
