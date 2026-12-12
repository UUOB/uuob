//! The three pages (Network, Access, Settings), rebuilt from the latest data
//! each time something changes. Access opens one app, person or AI at a time,
//! with what the four pages before them showed for it.

use relm4::adw::prelude::*;
use relm4::{ComponentSender, adw, gtk, gtk::glib};
use serde_json::{Value, json};

use crate::dialogs::Open;
use crate::ui::*;
use crate::{App, Data, Msg};

type Sender = ComponentSender<App>;

fn group(title: &str, description: &str) -> adw::PreferencesGroup {
    let g = adw::PreferencesGroup::new();
    // UUOB's section labels: small capitals (`.section-label`).
    if !title.is_empty() {
        g.set_title(&title.to_uppercase());
    }
    if !description.is_empty() {
        g.set_description(Some(description));
    }
    g
}

fn icon_button(name: &str, tip: &str, sender: &Sender, msg: impl Fn() -> Msg + 'static) -> gtk::Button {
    let b = uuob_kit_gtk::icon_btn(name, 18, tip);
    // Always at a row's (or a card's) right end: the glyph on the inset.
    b.add_css_class("edge-end");
    let sender = sender.clone();
    b.connect_clicked(move |_| sender.input(msg()));
    b
}

/// The kit's pill: `classes` as `btn` takes them ("primary", "danger", "ghost", "lg").
fn button(label: &str, classes: &[&str], sender: &Sender, msg: impl Fn() -> Msg + 'static) -> gtk::Button {
    let b = uuob_kit_gtk::btn(label, None, classes);
    b.set_valign(gtk::Align::Center);
    let sender = sender.clone();
    b.connect_clicked(move |_| sender.input(msg()));
    b
}

/// A row of buttons under a page's groups.
fn actions(buttons: &[gtk::Button]) -> adw::PreferencesGroup {
    let row = gtk::Box::builder().spacing(12).halign(gtk::Align::Start).build();
    for b in buttons {
        b.add_css_class("lg");
        row.append(b);
    }
    let g = adw::PreferencesGroup::new();
    g.add(&row);
    g
}

fn platform(p: &str) -> &str {
    match p {
        "linux" => "Linux",
        "macos" => "macOS",
        "windows" => "Windows",
        "android" => "Android",
        "ios" => "iOS",
        p => p,
    }
}

/// A page's top: the kit's toolbar, its large title and maybe the round +.
pub fn header(title: &str, add: Option<&gtk::Button>) -> adw::PreferencesGroup {
    let g = adw::PreferencesGroup::builder().css_classes(["page-head"]).build();
    let (bar, _) = uuob_kit_gtk::toolbar(&glib::markup_escape_text(title), false, &[], add);
    g.add(&bar);
    g
}

/// Network: the graph, what is picked in it, then your devices.
pub fn network(d: &Data, picked: Option<&str>, sender: &Sender) -> Vec<adw::PreferencesGroup> {
    let mut out = vec![header("Network", None)];
    let top = group("", "");
    if d.graph["nodes"].is_array() {
        top.add(&crate::graph::graph(&d.graph, picked, sender));
    }
    out.push(top);
    let nodes = d.graph["nodes"].as_array().cloned().unwrap_or_default();
    let shown = nodes.iter().find(|n| Some(s(n, "id")) == picked).or_else(|| nodes.iter().find(|n| n["self"].as_bool() == Some(true)));
    if let Some(about) = shown.map(|n| &n["about"]) {
        let g = group("", "");
        let card = gtk::Box::builder().orientation(gtk::Orientation::Vertical).spacing(4).css_classes(["about"]).build();
        if !s(about, "kind").is_empty() {
            card.append(&gtk::Label::builder().label(s(about, "kind").to_uppercase()).css_classes(["kind"]).xalign(0.0).build());
        }
        card.append(&gtk::Label::builder().label(s(about, "title")).css_classes(["what"]).xalign(0.0).build());
        if !s(about, "detail").is_empty() {
            card.append(&gtk::Label::builder().label(s(about, "detail")).css_classes(["lead"]).xalign(0.0).wrap(true).build());
        }
        g.add(&card);
        out.push(g);
    }

    let list = group("Devices", "");
    for dev in &d.devices {
        let me = dev["is_self"].as_bool() == Some(true);
        let online = dev["online"].as_bool() == Some(true);
        let status = if me { "This device" } else if online { "Online" } else { "Offline" };
        let keeps = if dev["keeper"].as_bool() == Some(true) { " · keeps everything" } else { "" };
        let version = dev["version"].as_str().map_or(" · an older UUOB".to_string(), |v| format!(" · UUOB {v}"));
        let phone = matches!(s(dev, "platform"), "android" | "ios");
        let tile = gtk::Box::builder().css_classes(["devtile"]).width_request(TILE).height_request(TILE).halign(gtk::Align::Center).homogeneous(true).build();
        tile.append(&icon(if phone { "phone" } else { "laptop" }, 20));
        let (row, end) = tile_row(&tile, &row_title(s(dev, "name")), &format!("{status} · {}{version}{keeps}", platform(s(dev, "platform"))));
        if me {
            let name = s(dev, "name").to_string();
            end.append(&icon_button("edit", "Rename", sender, move || Msg::Dialog(Open::Rename(name.clone()))));
        } else {
            let dev = dev.clone();
            end.append(&icon_button("trash", "Remove from network", sender, move || Msg::Dialog(Open::RemoveDevice(dev.clone()))));
        }
        list.add(&row);
    }
    out.push(list);
    let add = button("Add a device…", &["primary"], sender, || Msg::Dialog(Open::AddDevice));
    out.push(if d.devices.len() <= 1 { actions(&[add, button("Join a network…", &[], sender, || Msg::Dialog(Open::Join))]) } else { actions(&[add]) });
    out
}

/// Settings: your name, this computer, storage, updates, leaving the network.
pub fn settings(d: &Data, sender: &Sender) -> Vec<adw::PreferencesGroup> {
    let mut out = vec![header("Settings", None)];
    let me = s(&d.status["network"], "name").to_string();
    let you = group("You", "");
    let (row, end) = tile_row(&avatar(&me, TILE), &row_title(if me.is_empty() { "No name yet" } else { &me }), "The name people you link with see");
    let current = me.clone();
    end.append(&icon_button("edit", "Change name", sender, move || Msg::Dialog(Open::Name(current.clone(), None))));
    you.add(&row);
    out.push(you);

    let this = group("This computer", "");
    let row = adw::SwitchRow::builder().use_markup(false).title("Start at login").active(d.autostart).build();
    let s2 = sender.clone();
    row.connect_active_notify(move |r| s2.input(Msg::Act("set_autostart", json!({ "on": r.is_active() }), None)));
    this.add(&row);
    let ok = d.server_error.is_none();
    let row = adw::ActionRow::builder().use_markup(false)
        .title("Apps can connect")
        .subtitle(d.server_error.clone().unwrap_or_else(|| format!("AI server: {}", d.mcp_url)))
        .build();
    row.add_suffix(&gtk::Label::builder().label(if ok { "Running" } else { "Stopped" }).css_classes([if ok { "success" } else { "error" }]).build());
    this.add(&row);
    let row = adw::ActionRow::builder().use_markup(false).title("Look").subtitle("For UUOB and every app on this computer").build();
    let s3 = sender.clone();
    row.add_suffix(&choice(&[("system", "Auto"), ("light", "Light"), ("dark", "Dark"), ("oled", "OLED")], &uuob_kit_gtk::appearance(), move |a| {
        uuob_kit_gtk::set_appearance(&a);
        s3.input(Msg::Act("set_settings", json!({ "appearance": a }), None))
    }));
    this.add(&row);
    out.push(this);

    let alone = d.devices.len() <= 1;
    if !alone {
        let keepers = d.devices.iter().filter(|v| v["keeper"].as_bool() == Some(true)).count();
        let copies = d.status["network"]["copies"].as_u64().unwrap_or(1);
        let storage = group("Storage devices", "");
        for dev in &d.devices {
            let keeper = dev["keeper"].as_bool() == Some(true);
            let row = adw::SwitchRow::builder().use_markup(false).title(s(dev, "name")).subtitle(if keeper { "Keeps everything" } else { "Keeps what its apps ask for" }).active(keeper).build();
            let id = s(dev, "id").to_string();
            let sender = sender.clone();
            row.connect_active_notify(move |r| sender.input(Msg::Act("set_keeper", json!({ "device": id, "on": r.is_active() }), None)));
            storage.add(&row);
        }
        if keepers > 0 {
            let row = adw::ActionRow::builder().use_markup(false).title("Copies").subtitle("How many storage devices keep each thing").build();
            let sender = sender.clone();
            row.add_suffix(&choice(&[("1", "1"), ("2", "2")], &copies.to_string(), move |n| {
                sender.input(Msg::Act("set_copies", json!({ "copies": n.parse::<u64>().unwrap_or(1) }), None))
            }));
            storage.add(&row);
        }
        out.push(storage);
    }

    let updates = group("Updates", "");
    updates.add(&adw::ActionRow::builder().use_markup(false).title(format!("UUOB {}", d.version)).subtitle("When a new version is out, an Update button appears at the top.").build());
    out.push(updates);

    if !alone {
        let net = group("Network", "");
        let row = adw::ActionRow::builder().use_markup(false).title("Leave this network").subtitle("This computer stops syncing with your other devices.").build();
        row.add_suffix(&button("Leave…", &["danger"], sender, || Msg::Dialog(Open::Leave)));
        net.add(&row);
        out.push(net);
    }
    out
}

/// Access: every app, person and AI, filtered; or the one that is open.
pub fn access(d: &Data, open: Option<&str>, show: &str, sender: &Sender) -> Vec<adw::PreferencesGroup> {
    if let Some(key) = open {
        let (kind, id) = key.split_once(':').unwrap_or_default();
        let detail = match kind {
            "app" => apps(d, id, sender),
            "person" => people(d, id, sender),
            _ => ai(d, id, sender),
        };
        // Gone (disconnected, removed): back to the list.
        if !detail.is_empty() {
            // Its chevron on the title's edge (the kit's `edge-start`).
            let back = uuob_kit_gtk::btn("Access", Some("back"), &["ghost", "edge-start"]);
            back.set_halign(gtk::Align::Start);
            let s2 = sender.clone();
            back.connect_clicked(move |_| s2.input(Msg::Row(None)));
            let top = adw::PreferencesGroup::new();
            top.add(&back);
            let name = d.access.iter().find(|r| s(r, "key") == key).map(|r| s(r, "name").to_string()).unwrap_or_default();
            return [top, header(&name, None)].into_iter().chain(detail).collect();
        }
    }
    let add = uuob_kit_gtk::plus_button("Add an app, a person or an AI (Ctrl+N or C)");
    {
        let sender = sender.clone();
        add.connect_clicked(move |_| sender.input(Msg::Dialog(Open::Add)));
    }
    let top = header("Access", Some(&add));
    let list = group("", "");
    let s2 = sender.clone();
    let filter = choice(&[("all", "All"), ("app", "Apps"), ("person", "People"), ("ai", "AI")], show, move |v| s2.input(Msg::Filter(v)));
    filter.set_homogeneous(true);
    filter.add_css_class("stretch");
    filter.set_margin_bottom(12);
    list.add(&filter);
    let rows: Vec<&Value> = d.access.iter().filter(|r| show == "all" || s(r, "kind") == show).collect();
    if d.access.is_empty() {
        let add = uuob_kit_gtk::btn("Add", None, &["primary"]);
        let sender = sender.clone();
        add.connect_clicked(move |_| sender.input(Msg::Dialog(Open::Add)));
        list.add(&uuob_kit_gtk::empty_state("shield", "Nothing has access yet", "text3", Some(&add)));
    }
    let items = gtk::ListBox::builder().css_classes(["boxed-list"]).selection_mode(gtk::SelectionMode::None).build();
    for r in rows {
        let kind = s(r, "kind");
        // The name ("…" when long), a small coloured badge (the kit's `tag`, never squeezed) and where it runs, as on the Mac and Android.
        let (badge, color) = match kind { "app" => ("APP", "blue"), "person" => ("PERSON", "teal"), _ => ("AI", "purple") };
        let title = gtk::Box::builder().spacing(8).build();
        title.append(&row_title(s(r, "name")));
        let tag = gtk::Label::builder().label(badge).valign(gtk::Align::Center).css_classes(["tag", &format!("tag-{color}")]).build();
        title.append(&tag);
        if !s(r, "where").is_empty() && kind != "person" {
            title.append(&gtk::Label::builder().label(s(r, "where")).valign(gtk::Align::Center).css_classes(["row-where"]).build());
        }
        let tile = match kind {
            "app" => app_tile(s(r, "id"), TILE),
            "person" => avatar(s(r, "name"), TILE),
            _ => {
                let tile = gtk::Box::builder().css_classes(["tile", "purple"]).width_request(TILE).height_request(TILE).homogeneous(true).build();
                tile.append(&icon("ai", 20));
                tile.upcast()
            }
        };
        let (row, end) = tile_row(&tile, &title, s(r, "summary"));
        row.set_activatable(true);
        row.set_widget_name(s(r, "key"));
        end.append(&icon("chevron", 18));
        items.append(&row);
    }
    {
        let s2 = sender.clone();
        items.connect_row_activated(move |_, row| s2.input(Msg::Row(Some(row.widget_name().to_string()))));
    }
    list.add(&items);
    vec![top, list]
}

pub fn people(d: &Data, only: &str, sender: &Sender) -> Vec<adw::PreferencesGroup> {
    let mut out = Vec::new();
    for p in d.people.iter().filter(|p| s(p, "id") == only) {
        let name = s(p, "name").to_string();
        let g = group("", "");
        let online = p["online"].as_bool() == Some(true);
        let (head, end) = tile_row(&avatar(&name, TILE), &row_title(&name), if online { "Online" } else { "Offline" });
        let person = p.clone();
        end.append(&icon_button("trash", &format!("Remove {name}"), sender, move || Msg::Dialog(Open::RemovePerson(person.clone()))));
        g.add(&head);
        let receiving = p["receiving"].as_array().cloned().unwrap_or_default();
        let sharing = p["sharing"].as_array().cloned().unwrap_or_default();
        for r in &receiving {
            let can = if s(r, "access") == "write" { "Can edit" } else { "Can view" };
            let (row, end) = tile_row(&app_tile(s(r, "app"), TILE), &row_title(s(r, "name")), &format!("{name} shares · {} · {can}", s(r, "app_name")));
            let c = s(r, "container").to_string();
            if r["offered"].as_bool() == Some(true) {
                let c2 = c.clone();
                end.append(&button("Decline", &["ghost"], sender, move || Msg::Act("delete_container", json!({ "id": c2 }), None)));
                let toast = format!("“{}” was added to {}", s(r, "name"), s(r, "app_name"));
                end.append(&button("Accept", &["primary"], sender, move || Msg::Act("accept_share", json!({ "container": c }), Some(toast.clone()))));
            } else {
                let toast = format!("You left “{}”", s(r, "name"));
                end.append(&button("Leave", &["danger"], sender, move || Msg::Act("delete_container", json!({ "id": c }), Some(toast.clone()))));
            }
            g.add(&row);
        }
        for sh in &sharing {
            let (row, end) = tile_row(&app_tile(s(sh, "app"), TILE), &row_title(s(sh, "name")), &format!("You share · {}", s(sh, "app_name")));
            let (c, pid) = (s(sh, "container").to_string(), s(p, "id").to_string());
            let sender2 = sender.clone();
            let (c2, pid2) = (c.clone(), pid.clone());
            end.append(&choice(&[("read", "Can view"), ("write", "Can edit")], s(sh, "access"), move |v| {
                sender2.input(Msg::Act("share_with", json!({ "container": c2, "person": pid2, "access": v }), None))
            }));
            let toast = format!("Stopped sharing “{}” with {name}", s(sh, "name"));
            end.append(&icon_button("close", "Stop sharing", sender, move || {
                Msg::Act("share_with", json!({ "container": c, "person": pid, "access": null }), Some(toast.clone()))
            }));
            g.add(&row);
        }
        if receiving.is_empty() && sharing.is_empty() {
            g.add(&adw::ActionRow::builder().use_markup(false).title("Nothing shared yet").subtitle("Open a list or a calendar in its app and choose Share.").build());
        }
        out.push(g);
    }
    out
}

pub fn apps(d: &Data, only: &str, sender: &Sender) -> Vec<adw::PreferencesGroup> {
    let mut out = Vec::new();
    let keepers = d.devices.iter().filter(|v| v["keeper"].as_bool() == Some(true)).count() as u64;
    let needed = d.status["network"]["copies"].as_u64().unwrap_or(1);
    let mut ids: Vec<&str> = Vec::new();
    for c in &d.containers {
        if s(c, "owner_app") == only && !ids.contains(&s(c, "owner_app")) {
            ids.push(s(c, "owner_app"));
        }
    }
    for id in ids {
        let cs: Vec<&Value> = d.containers.iter().filter(|c| s(c, "owner_app") == id).collect();
        let name = d.apps[id]["name"].as_str().unwrap_or(id).to_string();
        let installed = d.apps[id]["installed"].as_bool() == Some(true);
        let sum = |k: &str| cs.iter().map(|c| c[k].as_u64().unwrap_or(0)).sum::<u64>();
        let (records, files, here) = (sum("records"), sum("files"), sum("files_here"));
        let bytes = sum("size_bytes") + sum("file_bytes");
        let safe = cs.iter().filter(|c| c["here"].as_bool() == Some(true) && c["records"].as_u64().unwrap_or(0) + c["files"].as_u64().unwrap_or(0) > 0).filter_map(|c| c["copies"].as_u64()).min();
        let mut notes = vec![format!("{} · {} · {}", plural(records, "item", "items"), size(bytes), if installed { "Connected" } else { "Not connected, data kept" })];
        if files > 0 {
            notes.push(if here == files { plural(files, "file", "files") } else { format!("{here} of {files} files on this device") });
        }
        if let (true, Some(safe)) = (keepers > 0, safe) {
            notes.push(if safe >= needed { format!("On {}", plural(safe, "storage device", "storage devices")) } else { "Waiting for a storage device".into() });
        }
        let g = group(&name, "");
        let (head, end) = tile_row(&app_tile(id, TILE), &row_title(&name), &notes.join("\n"));
        let (cs_ids, gname) = (cs.iter().map(|c| (s(c, "id").to_string(), s(c, "name").to_string())).collect::<Vec<_>>(), name.clone());
        let app_id = id.to_string();
        end.append(&icon_button("copy", "Copy as JSON", sender, move || Msg::Dialog(Open::Export(app_id.clone(), gname.clone(), cs_ids.clone()))));
        g.add(&head);
        for part in cs.iter().filter(|c| s(c, "id") != id) {
            let mut sub = if part["here"].as_bool() == Some(true) { plural(part["records"].as_u64().unwrap_or(0), "item", "items") } else { "Not on this device".into() };
            if let Some(from) = part["from"].as_object() {
                sub += &format!(" · From {}", from.get("name").and_then(|n| n.as_str()).unwrap_or_default());
            } else if let Some(with) = part["shared_with"].as_array().filter(|w| !w.is_empty()) {
                sub += &format!(" · Shared with {}", with.iter().map(|p| s(p, "name")).collect::<Vec<_>>().join(", "));
            }
            g.add(&adw::ActionRow::builder().use_markup(false).title(s(part, "name")).subtitle(sub).build());
        }
        for a in cs.first().and_then(|c| c["access"].as_array()).into_iter().flatten() {
            let client = s(a, "client").to_string();
            let owner = client == format!("app:{id}");
            let row = adw::ActionRow::builder().use_markup(false).title(s(a, "client_name")).subtitle(format!("{}{}", if s(a, "access") == "write" { "Read & write" } else { "Read only" }, if owner { " · owner" } else { "" })).build();
            if !owner {
                let (app_id, toast) = (id.to_string(), format!("{} can no longer access {name}", s(a, "client_name")));
                row.add_suffix(&icon_button("close", "Remove access", sender, move || {
                    Msg::Act("set_grant", json!({ "client": client, "app": app_id, "access": null }), Some(toast.clone()))
                }));
            }
            g.add(&row);
        }
        if let Some(clients) = d.clients.as_object() {
            for (cid, copy) in clients.iter().filter(|(_, c)| s(c, "app") == id && !c["endpoint"].is_null()) {
                let device = copy["device"].as_str().unwrap_or("Another device").to_string();
                let row = adw::ActionRow::builder().use_markup(false).title(&device).subtitle(format!("Without UUOB · connected {}", day(copy["created_at"].as_f64().unwrap_or(0.0)))).build();
                let (cid, toast) = (cid.clone(), format!("{name} on {device} was disconnected"));
                row.add_suffix(&icon_button("close", "Disconnect", sender, move || Msg::Act("delete_client", json!({ "id": cid }), Some(toast.clone()))));
                g.add(&row);
            }
        }
        let (app_id, gname) = (id.to_string(), name.clone());
        let label = if installed { format!("Disconnect {name}…") } else { "Delete data…".into() };
        let b = button(&label, &["danger"], sender, move || Msg::Dialog(Open::Uninstall(app_id.clone(), gname.clone(), installed, records)));
        b.set_halign(gtk::Align::End);
        // 28 under the card, as between cards.
        b.set_margin_top(28);
        g.add(&b);
        out.push(g);
    }
    out
}

pub fn ai(d: &Data, only: &str, sender: &Sender) -> Vec<adw::PreferencesGroup> {
    let mut out = vec![];
    let clients: Vec<(&String, &Value)> = d.clients.as_object().map(|m| m.iter().filter(|(id, c)| c["app"].is_null() && id.as_str() == only).collect()).unwrap_or_default();
    let mut apps: Vec<&Value> = Vec::new();
    for c in &d.containers {
        if !apps.iter().any(|a| s(a, "owner_app") == s(c, "owner_app")) {
            apps.push(c);
        }
    }
    for (cid, c) in clients {
        let g = group(s(c, "name"), &format!("Connected {}", day(c["created_at"].as_f64().unwrap_or(0.0))));
        let (cid2, name) = (cid.clone(), s(c, "name").to_string());
        g.set_header_suffix(Some(&icon_button("trash", "Disconnect", sender, move || Msg::Dialog(Open::RemoveAi(cid2.clone(), name.clone())))));
        for k in &apps {
            let app = s(k, "owner_app").to_string();
            let title = d.containers.iter().find(|c| s(c, "id") == app).map(|c| s(c, "name")).unwrap_or(app.as_str()).to_string();
            let level = k["access"].as_array().into_iter().flatten().find(|a| s(a, "client") == format!("ai:{cid}")).map(|a| s(a, "access")).unwrap_or("none");
            let row = adw::ActionRow::builder().use_markup(false).title(&title).build();
            let (sender2, cid3) = (sender.clone(), cid.clone());
            row.add_suffix(&choice(&[("none", "No access"), ("read", "Read"), ("write", "Read & write")], level, move |v| {
                let access = if v == "none" { Value::Null } else { Value::String(v) };
                sender2.input(Msg::Act("set_grant", json!({ "client": format!("ai:{cid3}"), "app": app, "access": access }), None))
            }));
            g.add(&row);
        }
        out.push(g);
    }
    out
}
