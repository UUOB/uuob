// Access: every app, person and AI that can reach your data, with what each
// can read or write (`access`, crates/uuob-app/src/screens.rs). Clicking one
// opens what Apps, People and AI access showed for it before.

import SwiftUI

struct AccessView: View {
    @Environment(Shell.self) private var shell
    @State private var rows: [J] = []
    @State private var show = "all"
    @State private var path: [String] = []
    @State private var adding: Adding?
    @State private var naming: Adding?
    @State private var choosing = false
    @State private var url = ""

    enum Adding: String, Identifiable {
        case app, showCode, enterCode, ai
        var id: String { rawValue }
    }

    private var shown: [J] { rows.filter { show == "all" || $0.kind.string == show } }

    private func load() async {
        rows = (try? await Core.call("access"))?.array ?? []
        url = (try? await Core.call("mcp_url"))?.string ?? ""
    }

    /// Linking with a person needs a name for them to see.
    private func person(_ what: Adding) {
        Task {
            let me = (try? await Core.call("status"))?.network.name.string ?? ""
            if me.trimmingCharacters(in: .whitespaces).isEmpty { naming = what } else { adding = what }
        }
    }

    var body: some View {
        NavigationStack(path: $path) {
            Page(title: "Access") {
                PlusButton(help: "Add an app, a person or an AI (⌘N or C)") { choosing = true }
            } content: {
                Segmented([("all", "All"), ("app", "Apps"), ("person", "People"), ("ai", "AI")], selected: show, stretch: true) { show = $0 }
                if rows.isEmpty {
                    EmptyState(icon: "shield", headline: "Nothing has access yet", action: ("Add", { choosing = true }))
                } else {
                    Card {
                        ForEach(shown, id: \.key.string) { r in
                            NavigationLink(value: r.key.string) {
                                AccessRow(row: r).contentShape(Rectangle())
                            }
                            .buttonStyle(.plain)
                        }
                    }
                }
            }
            .navigationDestination(for: String.self) { key in
                let id = String(key.drop { $0 != ":" }.dropFirst())
                Group {
                    if key.hasPrefix("app:") { AppsView(only: id) }
                    else if key.hasPrefix("person:") { PeopleView(only: id) }
                    else { AiView(only: id) }
                }
            }
        }
        .task(id: shell.tick) { await load() }
        .task(id: shell.adding) { if shell.adding { shell.adding = false; choosing = true } }
        .sheet(isPresented: $choosing) {
            AddChooser { what in
                choosing = false
                Task {
                    // One sheet after the other: let the first close.
                    try? await Task.sleep(for: .milliseconds(350))
                    if what == .showCode || what == .enterCode { person(what) } else { adding = what }
                }
            }
        }
        .sheet(item: $adding, onDismiss: { Task { await load() } }) { a in
            switch a {
            case .app: AppCodeSheet()
            case .showCode: AddPersonSheet()
            case .enterCode: MeetSheet()
            case .ai: ConnectAiSheet(url: url)
            }
        }
        .sheet(item: $naming) { next in
            NameSheet(current: "", continues: true) { name in
                try await Core.call("set_name", ["name": name])
                naming = nil
                // One sheet after the other: let the first close.
                try? await Task.sleep(for: .milliseconds(400))
                adding = next
            }
        }
    }
}

/// One app, person or AI: its tile, name, kind, and what it can do.
private struct AccessRow: View {
    @Environment(\.uuobCompact) private var compact
    let row: J
    /// "This device", "Pixel 9a": next to the name, or under it in a small window.
    private var place: String? { row.kind.string != "person" && !row["where"].string.isEmpty ? row["where"].string : nil }

    var body: some View {
        TileRow {
            switch row.kind.string {
            case "app": AppTile(app: row.id, size: 36)
            case "person": Avatar(name: row.name.string, size: 36)
            default:
                RoundedRectangle(cornerRadius: 10, style: .continuous).fill(Color.purple)
                    .frame(width: 36, height: 36).overlay(Ico("ai", size: 20).foregroundStyle(.white))
            }
        } content: {
            VStack(alignment: .leading, spacing: 2) {
                HStack(spacing: 6) {
                    Text(row.name.string).font(.system(size: 17, weight: .semibold)).lineLimit(1).layoutPriority(1)
                    Tag(badge, color: tint)
                    if let place, !compact {
                        Text(place).font(.system(size: 13)).foregroundStyle(Look.text3).lineLimit(1)
                    }
                }
                if let place, compact {
                    Text(place).font(.system(size: 13)).foregroundStyle(Look.text3).lineLimit(1)
                }
                Text(row.summary.string).font(.system(size: 13)).foregroundStyle(Look.text2)
            }
        } trailing: {
            Ico("chevron", size: 18).foregroundStyle(Look.text3).glyphEdge(.trailing, "chevron", size: 18, frame: 18)
        }
    }

    private var badge: String { ["app": "App", "person": "Person"][row.kind.string] ?? "AI" }
    private var tint: String { ["app": "blue", "person": "teal"][row.kind.string] ?? "purple" }
}
