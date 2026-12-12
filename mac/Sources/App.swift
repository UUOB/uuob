// UUOB for the Mac: SwiftUI screens over the Rust core, in a window that
// AppKit keeps, plus the menu bar icon. Closing the window keeps UUOB running
// (apps and your other devices use it), in the menu bar only: no Dock icon and
// not in ⌘Tab until the window opens again. Quit stops it.

import AppKit
import SwiftUI

@main
struct UUOBApp: App {
    @NSApplicationDelegateAdaptor(AppDelegate.self) var delegate

    var body: some Scene {
        MenuBarExtra("UUOB", systemImage: "point.3.connected.trianglepath.dotted") {
            Button("Open UUOB") { delegate.showWindow() }
            Divider()
            Button("Quit UUOB") { NSApp.terminate(nil) }.keyboardShortcut("q")
        }
        .commands {
            // The keys every UUOB app answers to (the kit's UuobCommands), and Go → Network (⌘1) …
            UuobCommands.uuob(delegate.shell) { delegate.showWindow() }
        }
    }
}

extension UuobCommands {
    /// UUOB's: ⌘, Settings, ⌘N Add (in Access), ⌘R Refresh, ⌘1–3 the pages.
    @MainActor static func uuob(_ shell: Shell, show: @escaping () -> Void = {}) -> UuobCommands {
        func go(_ s: Screen) { shell.screen = s; show() }
        return UuobCommands(
            settings: { go(.settings) },
            new: { go(.access); shell.adding = true },
            newTitle: "Add",
            refresh: { shell.tick += 1 },
            extra: Screen.allCases.enumerated().map { i, s in
                Shortcut(title: s.rawValue, key: KeyEquivalent(Character(String(i + 1)))) { go(s) }
            })
    }
}

@MainActor
final class AppDelegate: NSObject, NSApplicationDelegate, NSWindowDelegate {
    let shell = Shell()
    private var window: NSWindow?

    func applicationDidFinishLaunching(_ notification: Notification) {
        let content = NSHostingController(rootView: ContentView().environment(shell))
        // No title: the sidebar and the pages are the window (the kit adds an empty toolbar for the window buttons).
        content.sceneBridgingOptions = []
        let window = NSWindow(contentViewController: content)
        window.title = "UUOB"
        window.styleMask = [.titled, .closable, .miniaturizable, .resizable, .fullSizeContentView]
        window.titlebarAppearsTransparent = true
        window.titleVisibility = .hidden
        window.setContentSize(NSSize(width: 1000, height: 720))
        // Small is fine: below 600 points the sidebar closes and the
        // pages their wide margins (ContentView), and the graph scales to fit.
        window.contentMinSize = NSSize(width: 360, height: 420)
        // Closing only hides it; showWindow brings the same window back.
        window.isReleasedWhenClosed = false
        window.center()
        window.setFrameAutosaveName("main")
        window.delegate = self
        self.window = window
        shell.onAskHere = { [weak self] in self?.showWindow() }
        // Started at login (see Settings → Start at login) UUOB stays in the menu bar.
        if CommandLine.arguments.contains("--hidden") { NSApp.setActivationPolicy(.accessory) } else { showWindow() }
        Task { await shell.run() }
    }

    func showWindow() {
        // Back in the Dock and ⌘Tab while the window is open.
        NSApp.setActivationPolicy(.regular)
        NSApp.activate(ignoringOtherApps: true)
        window?.makeKeyAndOrderFront(nil)
    }

    // The window closed: only the menu bar icon is left.
    func windowWillClose(_ notification: Notification) {
        NSApp.setActivationPolicy(.accessory)
    }

    // Opening UUOB again (Finder, Spotlight, the Dock while the window is open) brings the window back.
    func applicationShouldHandleReopen(_ sender: NSApplication, hasVisibleWindows: Bool) -> Bool {
        if !hasVisibleWindows { showWindow() }
        return true
    }

    func applicationShouldTerminateAfterLastWindowClosed(_ sender: NSApplication) -> Bool { false }
}

/// What the whole app shows: the network, questions from apps, offers from people, toasts, updates.
@Observable
@MainActor
final class Shell {
    var status = J(nil)
    var people: [J] = []
    /// Questions from apps, answered here.
    var asks: [J] = []
    /// Offers put aside until UUOB is opened again.
    var later: Set<String> = []
    var serverError: String?
    /// "system", "light", "dark" or "oled": how this device's apps look.
    var appearance = "system"
    /// The screen in the window. UUOB_SCREEN=access opens on that one (the screenshots in mac.yml).
    var screen: Screen? = Screen.allCases.first { "\($0)" == ProcessInfo.processInfo.environment["UUOB_SCREEN"] } ?? .network
    /// Add was asked for from the menu (⌘N): Access opens its chooser.
    var adding = false
    /// Bumped on network changes, so screens reload.
    var tick = 0
    /// The latest change, for a screen waiting for one (a device joining).
    var lastEvent = J(nil)
    var events = 0
    var toast: String?
    var update: String?
    var updating = false
    var updateError: String?
    /// An app asked something on this Mac: bring the window forward.
    var onAskHere: () -> Void = {}

    private var toastTask: Task<Void, Never>?
    private var checkedUpdate = Date.distantPast

    var ask: J? { asks.first }
    /// Things other people offered to share, waiting for an answer.
    var offers: [(share: J, person: J)] {
        people.flatMap { p in p.receiving.array.filter { $0.offered.bool }.map { (share: $0, person: p) } }
    }
    var offer: (share: J, person: J)? { offers.first { !later.contains($0.share.container.string) } }

    func show(_ text: String) {
        toast = text
        toastTask?.cancel()
        toastTask = Task {
            try? await Task.sleep(for: .seconds(3.2))
            if !Task.isCancelled { toast = nil }
        }
    }

    /// Runs `work`; a failure shows as a toast.
    func act(_ work: @escaping @MainActor () async throws -> Void) {
        Task {
            do { try await work() } catch { show(error.localizedDescription) }
        }
    }

    func refresh() async {
        if let s = try? await Core.call("status") { status = s }
        if let p = try? await Core.call("people") { people = p.array }
        if let e = try? await Core.call("server_error") { serverError = e.str }
        // How this device's apps look, UUOB's own window too (set in any app's Settings, or here).
        if let a = (try? await Core.call("settings"))?.appearance.str { appearance = a }
        Appearance.shared.apply(appearance)
    }

    func loadAsks() async {
        guard let list = try? await Core.call("asks") else { return }
        let before = Set(asks.map(\.id))
        asks = list.array
        if asks.contains(where: { $0.here.bool && !before.contains($0.id) }) { onAskHere() }
    }

    /// Starts UUOB and follows its changes for as long as the app runs.
    func run() async {
        Appearance.shared.apply(appearance)
        do {
            try await Core.start()
        } catch {
            serverError = error.localizedDescription
        }
        await refresh()
        await loadAsks()
        // The screens may have loaded before UUOB was running: now they can.
        tick += 1
        checkUpdate()
        for await e in Core.events() {
            lastEvent = e
            events += 1
            switch e.type.string {
            case "container_changed": continue
            case "asks_changed":
                await loadAsks()
                continue
            case "device_joined": show("\(e.name.string) joined your network")
            // Another device asked this Mac to update UUOB: as the Update button does.
            case "update_requested": installUpdate(asked: true)
            case "removed_from_network": show("This device was removed from the network")
            case "lagged": await loadAsks()
            default: break
            }
            await refresh()
            tick += 1
        }
    }

    /// When UUOB starts and when you come back to it, at most hourly.
    func checkUpdate() {
        guard !updating, Date().timeIntervalSince(checkedUpdate) > 3600 else { return }
        checkedUpdate = Date()
        Task { update = (try? await Core.call("update_check"))?.str }
    }

    /// Downloads the new version, checks its signature, puts it in place of this app and restarts.
    /// `asked`: another device asked for it; how it went goes back to that device.
    func installUpdate(asked: Bool = false) {
        guard !updating else { return }
        updating = true
        updateError = nil
        Task {
            let outcome = { (text: String) async in
                if asked { _ = try? await Core.call("update_outcome", ["outcome": text]) }
            }
            do {
                let done = try await Core.call("update_install")
                if let app = done.restart.str {
                    await outcome("installing")
                    let reopen = Process()
                    reopen.executableURL = URL(fileURLWithPath: "/bin/sh")
                    reopen.arguments = ["-c", "sleep 1; open \"$0\"", app]
                    try reopen.run()
                    NSApp.terminate(nil)
                } else {
                    await outcome("No newer version is published for it yet.")
                }
            } catch {
                updateError = error.localizedDescription
                await outcome(error.localizedDescription)
            }
            updating = false
        }
    }
}
