//! UUOB's window on Linux: GTK 4 and Libadwaita through Relm4, straight on
//! the Rust core (crates/uuob-app), the same functions the Mac and Android
//! apps reach through UniFFI. Closing the window keeps UUOB running; opening
//! UUOB again brings it back, and "Quit UUOB" in the menu stops it.

mod dialogs;
mod graph;
mod ui;

use relm4::adw::prelude::*;
use relm4::{ComponentParts, ComponentSender, RelmApp, adw, gtk, gtk::gio, gtk::glib};
use serde_json::Value;
use std::sync::atomic::{AtomicBool, Ordering};

use ui::*;

/// Runs a method of the core as the UUOB app; the error is a message for the user.
pub async fn call(method: &str, params: Value) -> Result<Value, String> {
    let params = if params.is_null() { String::new() } else { params.to_string() };
    match uuob_app::ffi::call(method.into(), params).await {
        Ok(text) => Ok(serde_json::from_str(&text).unwrap_or(Value::Null)),
        Err(e) => Err(e.to_string()),
    }
}

/// Where UUOB keeps its data on Linux (the `uuob` command finds it there too).
fn data_dir() -> std::path::PathBuf {
    let home = std::path::PathBuf::from(std::env::var_os("HOME").unwrap_or_default());
    std::env::var_os("XDG_DATA_HOME").map(Into::into).unwrap_or_else(|| home.join(".local/share")).join("app.uuob")
}

/// Where new versions of UUOB for Linux are.
const DOWNLOADS: &str = "https://github.com/jachymri/uuob-releases";

/// Everything the three pages show, loaded together.
#[derive(Default, Clone, Debug)]
pub struct Data {
    pub status: Value,
    /// The Network page's graph and the Access page's list (crates/uuob-app/src/screens.rs).
    pub graph: Value,
    pub access: Vec<Value>,
    pub version: String,
    pub devices: Vec<Value>,
    pub people: Vec<Value>,
    pub containers: Vec<Value>,
    pub apps: Value,
    pub clients: Value,
    pub asks: Vec<Value>,
    pub autostart: bool,
    pub mcp_url: String,
    pub server_error: Option<String>,
    /// "system", "light", "dark" or "oled": how this computer's apps look.
    pub appearance: String,
}

async fn load(width: f64, open: Vec<String>) -> Data {
    let list = |v: Result<Value, String>| v.ok().and_then(|v| v.as_array().cloned()).unwrap_or_default();
    Data {
        status: call("status", Value::Null).await.unwrap_or_default(),
        graph: call("graph", serde_json::json!({ "width": width, "open": open })).await.unwrap_or_default(),
        access: list(call("access", Value::Null).await),
        version: call("version", Value::Null).await.ok().and_then(|v| v.as_str().map(String::from)).unwrap_or_default(),
        devices: list(call("devices", Value::Null).await),
        people: list(call("people", Value::Null).await),
        containers: list(call("containers", Value::Null).await),
        apps: call("apps", Value::Null).await.unwrap_or_default(),
        clients: call("clients", Value::Null).await.unwrap_or_default(),
        asks: list(call("asks", Value::Null).await),
        autostart: call("autostart", Value::Null).await.ok().and_then(|v| v.as_bool()).unwrap_or(false),
        mcp_url: call("mcp_url", Value::Null).await.ok().and_then(|v| v.as_str().map(String::from)).unwrap_or_default(),
        server_error: call("server_error", Value::Null).await.ok().and_then(|v| v.as_str().map(String::from)),
        appearance: call("settings", Value::Null).await.ok().and_then(|v| v["appearance"].as_str().map(String::from)).unwrap_or_else(|| "system".into()),
    }
}

#[derive(Debug)]
pub enum Msg {
    /// Something changed in the network (from the core), or a screen asked to reload.
    Changed(Value),
    Reload,
    /// Run a method, then reload; show `toast` on success, the error otherwise.
    Act(&'static str, Value, Option<String>),
    Toast(String),
    Dialog(dialogs::Open),
    InstallUpdate,
    /// The graph: open or fold a group; pick a node to see what it is.
    Toggle(String),
    Pick(String),
    /// Access: open one app, person or AI (its key), or go back to the list.
    Row(Option<String>),
    Filter(String),
    /// The window's width changed: the graph may need laying out again.
    Resized,
}

#[derive(Debug)]
pub enum Cmd {
    Loaded(Box<Data>),
    Done(Result<(), String>, Option<String>),
    Update(Option<String>),
}

pub struct App {
    data: Data,
    /// The question or offer shown right now, so it is shown once.
    shown: Option<String>,
    /// Offers put aside until UUOB is opened again.
    later: Vec<String>,
    update: Option<String>,
    /// The latest change, for a dialog waiting for one (a device joining).
    pub last_event: Value,
    /// The graph's open groups, its picked node and the width it was laid out for.
    open: std::collections::BTreeSet<String>,
    picked: Option<String>,
    width: f64,
    /// What Access shows: one entry (its key), and which kinds in the list.
    row: Option<String>,
    show: String,
}

pub struct Widgets {
    toasts: adw::ToastOverlay,
    banner: adw::Banner,
    update: gtk::Button,
    pages: [gtk::Box; 3],
    /// The sidebar's buttons: the screen each opens, the button, its dot.
    navs: Vec<(&'static str, gtk::Button, gtk::Box)>,
    /// Access's + on the header row: shown on the Access list only.
    add: gtk::Button,
    listing: std::rc::Rc<std::cell::Cell<bool>>,
    groups: Vec<(usize, adw::PreferencesGroup)>,
    stack: adw::ViewStack,
}

impl relm4::Component for App {
    type Init = ();
    type Input = Msg;
    type Output = ();
    type CommandOutput = Cmd;
    type Root = adw::ApplicationWindow;
    type Widgets = Widgets;

    fn init_root() -> Self::Root {
        adw::ApplicationWindow::builder().title("UUOB").default_width(980).default_height(720).width_request(360).height_request(480).build()
    }

    fn init(_: (), root: Self::Root, sender: ComponentSender<Self>) -> ComponentParts<Self> {
        style();
        let stack = adw::ViewStack::new();
        // Each page: the kit's page column (its margins, title and width), groups of rows in it.
        let pages: [gtk::Box; 3] = std::array::from_fn(|_| gtk::Box::builder().orientation(gtk::Orientation::Vertical).css_classes(["uuob-page"]).build());
        for (page, (id, title, icon)) in pages.iter().zip([
            ("network", "Network", "network-workgroup-symbolic"),
            ("access", "Access", "security-high-symbolic"),
            ("settings", "Settings", "emblem-system-symbolic"),
        ]) {
            let scroll = gtk::ScrolledWindow::builder().hscrollbar_policy(gtk::PolicyType::Never).vexpand(true).child(&uuob_kit_gtk::page_column(680, page)).build();
            stack.add_titled_with_icon(&scroll, Some(id), title, icon);
        }

        // The kit's header row: the toggle, Update after it; Access's + and the menu by the window's buttons.
        // Update: the kit's small pill.
        let update = gtk::Button::builder().css_classes(["btn", "primary", "sm"]).valign(gtk::Align::Center).visible(false).build();
        update.connect_clicked({
            let sender = sender.clone();
            move |_| sender.input(Msg::InstallUpdate)
        });
        let menu = gio::Menu::new();
        menu.append(Some("Quit UUOB"), Some("app.quit"));
        let add = uuob_kit_gtk::plus_button("Add an app, a person or an AI (Ctrl+N or C)");
        {
            let sender = sender.clone();
            add.connect_clicked(move |_| sender.input(Msg::Dialog(dialogs::Open::Add)));
        }
        add.set_visible(false);
        let end = gtk::Box::builder().spacing(6).build();
        end.append(&add);
        end.append(&gtk::MenuButton::builder().icon_name("open-menu-symbolic").menu_model(&menu).tooltip_text("Menu").valign(gtk::Align::Center).css_classes(["uuob-menu"]).build());

        let banner = adw::Banner::new("");
        let toasts = adw::ToastOverlay::new();
        let content = gtk::Box::new(gtk::Orientation::Vertical, 0);
        content.append(&banner);
        content.append(&stack);
        stack.set_vexpand(true);
        toasts.set_child(Some(&content));

        // The sidebar every UUOB app has (the kit's): the pages with their names.
        let mut navs = Vec::new();
        let side = gtk::Box::builder().orientation(gtk::Orientation::Vertical).vexpand(true).build();
        for (n, (id, title, glyph)) in [("network", "Network", "network"), ("access", "Access", "shield"), ("settings", "Settings", "settings")].into_iter().enumerate() {
            let dot = gtk::Box::builder().css_classes(["navdot"]).valign(gtk::Align::Center).visible(false).build();
            let b = uuob_kit_gtk::sidebar_row(Some(&icon(glyph, uuob_kit_gtk::size::GLYPH)), title, Some(dot.upcast_ref()), false);
            b.set_tooltip_text(Some(&format!("{title} (Ctrl+{})", n + 1)));
            {
                let stack = stack.clone();
                b.connect_clicked(move |_| stack.set_visible_child_name(id));
            }
            side.append(&b);
            navs.push((id, b, dot));
        }
        const ENCRYPTED: &str = "End-to-end encrypted. Your data is stored only on your own devices.";
        // At the sidebar's foot (the kit's footer), the lock on the rows' icon line.
        let lock = gtk::Box::builder().spacing(8).margin_start(10).margin_top(6).margin_bottom(6).css_classes(["lock"]).tooltip_text(ENCRYPTED).build();
        lock.append(&icon("lock", 14));
        lock.append(&gtk::Label::new(Some("End-to-end encrypted")));
        let scaffold = uuob_kit_gtk::SidebarScaffold::new("uuob", &side, &toasts);
        scaffold.set_header(&update);
        scaffold.set_footer(&lock);
        scaffold.set_end(&end);
        root.set_content(Some(&scaffold.widget()));
        // A page picked in the sidebar over a narrow window closes it.
        for (_, b, _) in navs.iter() {
            let close = scaffold.closer();
            b.connect_clicked(move |_| close());
        }
        let mark = {
            let navs: Vec<(&'static str, gtk::Button)> = navs.iter().map(|(id, b, _)| (*id, b.clone())).collect();
            move |stack: &adw::ViewStack| {
                let on = stack.visible_child_name().unwrap_or_default();
                for (id, b) in &navs {
                    if on == *id { b.add_css_class("selected") } else { b.remove_css_class("selected") }
                }
            }
        };
        mark(&stack);
        stack.connect_visible_child_name_notify(mark);
        // Access's + shows on the Access list (not on one entry; `render` keeps `listing`).
        let listing = std::rc::Rc::new(std::cell::Cell::new(true));
        {
            let (add, listing) = (add.clone(), listing.clone());
            stack.connect_visible_child_name_notify(move |st| add.set_visible(listing.get() && st.visible_child_name().as_deref() == Some("access")));
        }

        // The keys every UUOB app answers to: Ctrl+, Settings, Ctrl+N Add (in
        // Access), Ctrl+Alt+S the sidebar, Ctrl+R Refresh, Ctrl+1–3 the pages.
        let go = {
            let stack = stack.clone();
            move |id: &'static str| -> std::rc::Rc<dyn Fn()> {
                let stack = stack.clone();
                std::rc::Rc::new(move || stack.set_visible_child_name(id))
            }
        };
        uuob_kit_gtk::Shortcuts {
            settings: Some(go("settings")),
            new: Some(("Add".into(), {
                let (stack, sender) = (stack.clone(), sender.clone());
                std::rc::Rc::new(move || {
                    stack.set_visible_child_name("access");
                    sender.input(Msg::Dialog(dialogs::Open::Add));
                })
            })),
            find: None,
            toggle_sidebar: Some(scaffold.toggler()),
            refresh: Some({
                let sender = sender.clone();
                std::rc::Rc::new(move || sender.input(Msg::Reload))
            }),
            extra: vec![
                ("Network".into(), "<Control>1".into(), go("network")),
                ("Access".into(), "<Control>2".into(), go("access")),
                ("Settings".into(), "<Control>3".into(), go("settings")),
            ],
        }
        .install(root.upcast_ref());

        // Closing the window keeps UUOB running; opening UUOB again shows it.
        root.set_hide_on_close(true);
        let app = relm4::main_application();
        std::mem::forget(app.hold());
        app.connect_activate({
            let root = root.clone();
            move |app| {
                // Updated since this copy started: hand over to the new one.
                if replaced().is_some() {
                    RESTART.store(true, Ordering::Relaxed);
                    return app.quit();
                }
                root.present()
            }
        });
        let quit = gio::SimpleAction::new("quit", None);
        quit.connect_activate(|_, _| relm4::main_application().quit());
        app.add_action(&quit);
        app.set_accels_for_action("app.quit", &["<Ctrl>q"]);
        // Nothing focused at the start: no ring around the first sidebar row.
        glib::idle_add_local_once({
            let root = root.clone();
            move || gtk::prelude::GtkWindowExt::set_focus(&root, None::<&gtk::Widget>)
        });
        if std::env::args().any(|a| a == "--hidden") {
            let root = root.clone();
            glib::idle_add_local_once(move || root.set_visible(false));
        }

        // Follow the core's changes for as long as UUOB runs.
        relm4::spawn({
            let sender = sender.clone();
            async move {
                loop {
                    let e = uuob_app::ffi::next_event().await;
                    sender.input(Msg::Changed(serde_json::from_str(&e).unwrap_or_default()));
                }
            }
        });
        sender.oneshot_command(async { Cmd::Update(call("update_check", Value::Null).await.ok().and_then(|v| v.as_str().map(String::from))) });
        sender.input(Msg::Reload);

        root.connect_default_width_notify({
            let sender = sender.clone();
            move |_| sender.input(Msg::Resized)
        });
        let width = graph_width(root.default_width());
        let model = App {
            data: Data::default(),
            shown: None,
            later: Vec::new(),
            update: None,
            last_event: Value::Null,
            open: Default::default(),
            picked: None,
            width,
            row: None,
            show: "all".into(),
        };
        ComponentParts { model, widgets: Widgets { toasts, banner, update, pages, navs, add, listing, groups: Vec::new(), stack } }
    }

    fn update_with_view(&mut self, w: &mut Widgets, msg: Msg, sender: ComponentSender<Self>, root: &Self::Root) {
        match msg {
            Msg::Changed(e) => {
                let kind = e["type"].as_str().unwrap_or_default().to_string();
                self.last_event = e.clone();
                dialogs::changed(&e);
                match kind.as_str() {
                    "container_changed" => return,
                    "device_joined" => w.toasts.add_toast(uuob_kit_gtk::toast(&format!("{} joined your network", e["name"].as_str().unwrap_or("A device")))),
                    "removed_from_network" => w.toasts.add_toast(uuob_kit_gtk::warning_toast("This device was removed from the network")),
                    // This window doesn't update itself (it is a system package): the device that asked is told how this one updates.
                    "update_requested" => {
                        relm4::spawn(async {
                            let outcome = serde_json::json!({ "outcome": "Update UUOB on that computer from the downloads page." });
                            let _ = uuob_app::ffi::call("update_outcome".into(), outcome.to_string()).await;
                        });
                    }
                    _ => {}
                }
                sender.input(Msg::Reload);
            }
            Msg::Reload => {
                let (width, open) = (self.width, self.open.iter().cloned().collect());
                sender.oneshot_command(async move { Cmd::Loaded(Box::new(load(width, open).await)) })
            }
            Msg::Toggle(group) => {
                if !self.open.remove(&group) {
                    self.open.insert(group);
                }
                sender.input(Msg::Reload);
            }
            Msg::Pick(id) => {
                self.picked = Some(id);
                self.render(w, &sender);
            }
            Msg::Row(key) => {
                self.row = key;
                self.render(w, &sender);
            }
            Msg::Filter(show) => {
                if self.show != show {
                    self.show = show;
                    self.render(w, &sender);
                }
            }
            Msg::Resized => {
                let width = graph_width(root.default_width());
                if (width - self.width).abs() > 24.0 {
                    self.width = width;
                    sender.input(Msg::Reload);
                }
            }
            Msg::Act(method, params, toast) => sender.oneshot_command(async move { Cmd::Done(call(method, params).await.map(drop), toast) }),
            Msg::Toast(text) => w.toasts.add_toast(uuob_kit_gtk::toast(&text)),
            Msg::Dialog(open) => dialogs::open(open, root, &sender, &self.data),
            Msg::InstallUpdate => {
                // The window is a system package, which only the system may replace: open the page it comes from.
                let sender = sender.clone();
                gtk::UriLauncher::new(DOWNLOADS).launch(Some(root), gio::Cancellable::NONE, move |opened| {
                    if opened.is_err() {
                        sender.input(Msg::Toast(format!("The new version is at {DOWNLOADS}")));
                    }
                });
            }
        }
    }

    fn update_cmd_with_view(&mut self, w: &mut Widgets, cmd: Cmd, sender: ComponentSender<Self>, root: &Self::Root) {
        match cmd {
            Cmd::Loaded(data) => {
                // UUOB's own window looks as this computer's apps do.
                if data.appearance != uuob_kit_gtk::appearance() {
                    uuob_kit_gtk::set_appearance(&data.appearance);
                }
                self.data = *data;
                w.banner.set_title(&self.data.server_error.as_ref().map(|e| format!("{e} Close other copies of UUOB and open it again.")).unwrap_or_default());
                w.banner.set_revealed(self.data.server_error.is_some());
                self.render(w, &sender);
                self.ask(root, &sender);
            }
            Cmd::Done(result, toast) => {
                match (result, toast) {
                    (Err(e), _) => w.toasts.add_toast(uuob_kit_gtk::warning_toast(&e)),
                    (Ok(()), Some(t)) => w.toasts.add_toast(uuob_kit_gtk::toast(&t)),
                    _ => {}
                }
                sender.input(Msg::Reload);
            }
            Cmd::Update(version) => {
                self.update = version;
                if let Some(v) = &self.update {
                    w.update.set_label(&format!("Update to {v}"));
                    w.update.set_visible(true);
                }
            }
        }
    }
}

impl App {
    /// Shows the next question from an app, or the next offer from a person, once.
    fn ask(&mut self, root: &adw::ApplicationWindow, sender: &ComponentSender<Self>) {
        if let Some(a) = self.data.asks.first() {
            let id = format!("ask:{}", a["id"].as_str().unwrap_or_default());
            if self.shown.as_deref() != Some(&id) {
                self.shown = Some(id);
                if a["here"].as_bool() == Some(true) {
                    root.present();
                }
                dialogs::open(dialogs::Open::Ask(a.clone()), root, sender, &self.data);
            }
            return;
        }
        let offer = self.data.people.iter().find_map(|p| {
            let s = p["receiving"].as_array()?.iter().find(|s| s["offered"].as_bool() == Some(true) && !self.later.iter().any(|l| l == s["container"].as_str().unwrap_or_default()))?;
            Some((s.clone(), p.clone()))
        });
        if let Some((s, p)) = offer {
            let container = s["container"].as_str().unwrap_or_default().to_string();
            if self.shown.as_deref() != Some(&format!("offer:{container}")) {
                self.shown = Some(format!("offer:{container}"));
                self.later.push(container);
                dialogs::open(dialogs::Open::Offer(s, p), root, sender, &self.data);
            }
        } else {
            self.shown = None;
        }
    }

    /// Rebuilds the three pages from the latest data.
    fn render(&self, w: &mut Widgets, sender: &ComponentSender<Self>) {
        for (page, group) in w.groups.drain(..) {
            w.pages[page].remove(&group);
        }
        let mut add = |page: usize, group: adw::PreferencesGroup| {
            w.pages[page].append(&group);
            w.groups.push((page, group));
        };
        for g in pages::network(&self.data, self.picked.as_deref(), sender) {
            add(0, g);
        }
        for g in pages::access(&self.data, self.row.as_deref(), &self.show, sender) {
            add(1, g);
        }
        for g in pages::settings(&self.data, sender) {
            add(2, g);
        }
        // The sidebar's dots: devices online (green) or not, and something waiting in Access.
        let total = self.data.status["devices_total"].as_u64().unwrap_or(0);
        let online = self.data.status["devices_online"].as_u64().unwrap_or(0);
        let offers = self.data.people.iter().flat_map(|p| p["receiving"].as_array().cloned().unwrap_or_default()).filter(|s| s["offered"].as_bool() == Some(true)).count();
        for (id, _, dot) in &w.navs {
            let class = match *id {
                "network" if total > 1 => Some(if online > 1 { "ok" } else { "off" }),
                "access" if self.data.asks.len() + offers > 0 => Some("warn"),
                _ => None,
            };
            for c in ["ok", "off", "warn"] {
                dot.remove_css_class(c);
            }
            dot.set_visible(class.is_some());
            if let Some(c) = class {
                dot.add_css_class(c);
            }
        }
        w.listing.set(self.row.is_none());
        w.add.set_visible(self.row.is_none() && w.stack.visible_child_name().as_deref() == Some("access"));
        // UUOB_SCREEN=access opens on that page (for screenshots).
        if let Ok(screen) = std::env::var("UUOB_SCREEN") {
            w.stack.set_visible_child_name(&screen);
        }
    }
}

mod pages;

/// How wide the graph is drawn in a window this wide: less the sidebar (220
/// at first; closed below 600) and the page column's sides (20, or 16 below
/// 600); pages are at most 680 wide.
fn graph_width(window: i32) -> f64 {
    (window as f64 - if window >= uuob_kit_gtk::NARROW { 2.0 * 20.0 + 220.0 } else { 2.0 * 16.0 }).clamp(300.0, 680.0)
}

/// Set when UUOB was opened after its package was updated: `main` then starts the new program.
static RESTART: AtomicBool = AtomicBool::new(false);

/// The program that took this one's place, if an update of the package replaced it.
fn replaced() -> Option<std::path::PathBuf> {
    let now = std::env::current_exe().ok()?;
    let new = std::path::PathBuf::from(now.to_str()?.strip_suffix(" (deleted)")?);
    new.exists().then_some(new)
}

fn main() {
    // UUOB's own flags (--hidden) are not GTK's.
    let app = RelmApp::new("app.uuob").with_args(Vec::new());
    // Only the first copy starts up: opening UUOB again just brings its window back,
    // and must not run a second core on the same data meanwhile.
    relm4::main_application().connect_startup(|_| {
        if let Err(e) = uuob_app::runtime().block_on(uuob_app::start(data_dir())) {
            eprintln!("UUOB could not start: {e}");
        }
    });
    app.run::<App>(());
    if let Some(new) = replaced().filter(|_| RESTART.load(Ordering::Relaxed)) {
        use std::os::unix::process::CommandExt;
        eprintln!("UUOB could not start again: {}", std::process::Command::new(new).exec());
    }
}
