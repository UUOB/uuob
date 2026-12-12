//! Small pieces the pages and dialogs share.

use relm4::adw::prelude::*;
use relm4::{adw, gtk, gtk::glib};
use serde_json::Value;

/// A JSON field as text ("" when missing).
pub fn s<'a>(v: &'a Value, key: &str) -> &'a str {
    v[key].as_str().unwrap_or_default()
}

pub fn plural(n: u64, one: &str, many: &str) -> String {
    format!("{n} {}", if n == 1 { one } else { many })
}

pub fn size(b: u64) -> String {
    match b {
        b if b < 1024 => format!("{b} B"),
        b if b < 1 << 20 => format!("{:.1} KB", b as f64 / 1024.0),
        b if b < 1 << 30 => format!("{:.1} MB", b as f64 / 1048576.0),
        b => format!("{:.1} GB", b as f64 / 1073741824.0),
    }
}

/// A date from milliseconds since 1970, like "18 Nov 2026".
pub fn day(ms: f64) -> String {
    glib::DateTime::from_unix_local((ms / 1000.0) as i64).and_then(|d| d.format("%-d %b %Y")).map(|s| s.to_string()).unwrap_or_default()
}

/// Every app gets a tile the same way: a colour from its id (the same on every
/// platform, see `tint` in crates/uuob-app/src/screens.rs) and its first letter.
pub fn app_tile(app: &str, size: i32) -> gtk::Widget {
    const COLORS: [&str; 8] = ["blue", "red", "orange", "green", "purple", "pink", "teal", "indigo"];
    let hash = app.bytes().fold(0x811c_9dc5u32, |h, b| (h ^ b as u32).wrapping_mul(0x0100_0193));
    tile(&initial(app), COLORS[hash as usize % COLORS.len()], size)
}

/// A person: their initial on UUOB's green to blue.
pub fn avatar(name: &str, size: i32) -> gtk::Widget {
    let label = gtk::Label::builder().label(initial(name)).css_classes(["face"]).width_request(size).height_request(size).valign(gtk::Align::Center).halign(gtk::Align::Center).build();
    label.upcast()
}

fn tile(text: &str, color: &str, size: i32) -> gtk::Widget {
    let label = gtk::Label::builder().label(text).css_classes(["tile", color]).width_request(size).height_request(size).valign(gtk::Align::Center).halign(gtk::Align::Center).build();
    label.upcast()
}

/// The one size of a row's leading tile, avatar or app tile (36).
pub const TILE: i32 = 36;

/// A row's name: one line, "…" when it is too long.
pub fn row_title(text: &str) -> gtk::Label {
    gtk::Label::builder().label(text).xalign(0.0).ellipsize(gtk::pango::EllipsizeMode::End).css_classes(["row-title"]).build()
}

/// A row with a leading tile (`TILE`), as every list in UUOB has them: the
/// tile 18 from the card's left, top and bottom; `title` (a `row_title`, or
/// one with a badge) and `subtitle` beside it, centred on the tile, or from
/// the top with it when they wrap taller; the returned box takes the
/// trailing buttons, the last one's glyph 18 from the right.
pub fn tile_row(tile: &impl IsA<gtk::Widget>, title: &impl IsA<gtk::Widget>, subtitle: &str) -> (adw::PreferencesRow, gtk::Box) {
    let line = gtk::Box::builder().spacing(12).build();
    tile.set_valign(gtk::Align::Start);
    line.append(tile);
    let text = gtk::Box::builder().orientation(gtk::Orientation::Vertical).valign(gtk::Align::Center).hexpand(true).build();
    text.append(title);
    if !subtitle.is_empty() {
        text.append(&gtk::Label::builder().label(subtitle).xalign(0.0).wrap(true).wrap_mode(gtk::pango::WrapMode::WordChar).css_classes(["row-sub"]).build());
    }
    line.append(&text);
    let end = gtk::Box::builder().spacing(6).valign(gtk::Align::Center).build();
    line.append(&end);
    // A preferences row, so a group puts it on its card with the others.
    let row = adw::PreferencesRow::builder().child(&line).activatable(false).css_classes(["tile-row"]).build();
    (row, end)
}

pub fn initial(name: &str) -> String {
    name.trim().chars().next().map(|c| c.to_uppercase().to_string()).unwrap_or_else(|| "?".into())
}

/// A choice between a few values (the kit's segmented control), e.g. Can view / Can edit.
pub fn choice(options: &[(&str, &str)], selected: &str, on_select: impl Fn(String) + 'static) -> gtk::Box {
    let labels: Vec<&str> = options.iter().map(|(_, l)| *l).collect();
    let values: Vec<String> = options.iter().map(|(v, _)| v.to_string()).collect();
    let at = values.iter().position(|v| v == selected).unwrap_or(0);
    uuob_kit_gtk::segmented(&labels, at, move |i| on_select(values[i].clone()))
}

/// A QR code of `text`, black on white so any camera reads it.
pub fn qr(text: &str, size: i32) -> gtk::Widget {
    let code = qrcode::QrCode::new(text.as_bytes()).ok();
    let area = gtk::DrawingArea::builder().content_width(size).content_height(size).halign(gtk::Align::Center).build();
    area.set_draw_func(move |_, cr, w, h| {
        cr.set_source_rgb(1.0, 1.0, 1.0);
        cr.paint().ok();
        let Some(code) = &code else { return };
        let n = code.width() as f64;
        let quiet = 2.0;
        let cell = (w.min(h) as f64) / (n + 2.0 * quiet);
        cr.set_source_rgb(0.0, 0.0, 0.0);
        for (i, c) in code.to_colors().iter().enumerate() {
            if *c == qrcode::Color::Dark {
                let (x, y) = ((i as f64 % n) + quiet, (i as f64 / n).floor() + quiet);
                cr.rectangle(x * cell, y * cell, cell + 0.3, cell + 0.3);
            }
        }
        cr.fill().ok();
    });
    let frame = gtk::Frame::builder().child(&area).css_classes(["qr"]).halign(gtk::Align::Center).build();
    frame.upcast()
}

/// Four words or more: a code worth trying.
pub fn complete(code: &str) -> bool {
    code.split(|c: char| c.is_whitespace() || c == '-').filter(|w| !w.is_empty()).count() >= 4
}

/// The look every UUOB app shares (the kit), plus what only UUOB draws: its
/// pages of grouped rows, the graph, app tiles, faces and codes.
pub fn style() {
    uuob_kit_gtk::style();
    let css = gtk::CssProvider::new();
    css.load_from_string(CSS);
    if let Some(display) = gtk::gdk::Display::default() {
        gtk::style_context_add_provider_for_display(&display, &css, gtk::STYLE_PROVIDER_PRIORITY_APPLICATION);
    }
}

/// In the kit's colours (light and dark follow the theme).
const CSS: &str = r#"
window, .background, viewstack { background: @window_bg_color; color: @window_fg_color; }
/* the kit's palette already paints header bars like the window; a background here would cover the sidebar's */
headerbar { box-shadow: none; border: none; }
.lead { font-size: 17px; color: @uuob_text2; }

/* a page (the kit's page column): groups 28 apart, none over the first and under the title */
.uuob-page > preferencesgroup { margin-top: 28px; }
.uuob-page > preferencesgroup:first-child, .uuob-page > preferencesgroup.page-head { margin-top: 0; }
/* the first content sits the toolbar's 18 under the title (the kit's `page-toolbar`), not 28 more */
.uuob-page > preferencesgroup.page-head + preferencesgroup { margin-top: 0; }
/* a group's label 8 above its card */
/* (Adwaita gives a one-line header 34 of height and the group 6 between its parts) */
.uuob-page preferencesgroup > box { border-spacing: 0; }
.uuob-page preferencesgroup > box > box.header, .uuob-page preferencesgroup > box > box.header.single-line { min-height: 0; margin-bottom: 8px; }
/* a group's title: the kit's section label */
preferencesgroup .heading { font-size: 13px; font-weight: 600; color: @uuob_text3; letter-spacing: 0.5px; }
preferencesgroup .description { font-size: 13px; color: @uuob_text2; }

/* groups of rows: a hairline edge, 18 point corners, a line between rows */
list.boxed-list, .boxed-list { background: @card_bg_color; border-radius: 18px; border: 1px solid @uuob_line; box-shadow: none; }
.boxed-list > row { min-height: 56px; padding: 4px 6px; border-bottom: 1px solid @uuob_line; background: transparent; }
.boxed-list > row:last-child { border-bottom: none; }
.boxed-list > row:hover { background: alpha(@window_fg_color, 0.045); }
/* a row's name 17 semibold, its grey line 13 regular (the label, not Adwaita's title box, which holds both) */
row label.title { font-size: 17px; font-weight: 600; }
row label.subtitle { font-size: 13px; font-weight: 400; color: @uuob_text2; }
/* a row with a leading tile (`tile_row`): the 36 tile 18 from the left, top and bottom, so one or two lines make 72 */
.boxed-list > row.tile-row { padding: 18px; min-height: 0; }
/* tile rows straight on a sheet (the share sheet): on the sheet's 22 line, dividers between */
.sheet-list > row.tile-row { padding: 12px 0; min-height: 0; background: none; }
.sheet-list > row.tile-row + row.tile-row { border-top: 1px solid @uuob_line; }
.sheet-list > row.tile-row:focus-visible { outline-offset: 2px; border-radius: 10px; }
.tile-row .row-title { font-size: 17px; font-weight: 600; }
.tile-row .row-sub { font-size: 13px; color: @uuob_text2; }
.tile-row .row-where { font-size: 13px; color: @uuob_text2; }

/* the header bar's menu button, quiet (Update is the kit's pill); its size is the kit's (24, in a 28 header bar):
   a min-height here would win over the kit's (app CSS loads later); 32 made the header bar 32 and the page 4 lower than in the other apps */
headerbar button:not(.btn) { background: transparent; padding: 0 8px; color: @uuob_text2; box-shadow: none; }

banner > revealer > widget { background: alpha(@destructive_color, 0.14); color: @destructive_color; }

/* a segmented control across the page: segments share the width, with little padding so it fits a narrow window */
.segmented.stretch > button { padding-left: 4px; padding-right: 4px; }

/* the sidebar's dots and lock */
.navdot { min-width: 8px; min-height: 8px; border-radius: 999px; }
.navdot.ok { background: @success_color; } .navdot.off { background: @uuob_text3; } .navdot.warn { background: #ff9f0a; }
.rail-btn .navdot { border: 2px solid @uuob_rail; margin: 4px; }
.lock { color: @uuob_text3; font-size: 12px; }

/* app tiles, people, the graph, codes */
.tile { border-radius: 10px; color: white; font-weight: 700; font-size: 1.1em; padding: 0; min-height: 0; }
.tile.blue { background: #0a84ff; } .tile.red { background: #ff453a; } .tile.orange { background: #ff9f0a; }
.tile.green { background: #30d158; } .tile.purple { background: #bf5af2; } .tile.pink { background: #ff375f; }
.tile.teal { background: #40c8e0; } .tile.indigo { background: #5e5ce6; }
.face { border-radius: 999px; color: white; font-weight: 600; background-image: linear-gradient(140deg, #30c48d, #2a9df4); }
.face.mine { background-image: none; background: @accent_color; }
.devtile { border-radius: 10px; background: @uuob_surface2; color: @uuob_text2; }
.qr { border-radius: 16px; padding: 12px; background: white; border: none; }
.word { border-radius: 10px; padding: 8px 12px; font-size: 1.4em; font-weight: 700; background: @uuob_surface2; }
.word.number { background: alpha(@accent_color, 0.16); color: @accent_color; }
.graph { border-radius: 20px; border: 1px solid @uuob_line; background: @view_bg_color; }
.about { background: @card_bg_color; border-radius: 18px; border: 1px solid @uuob_line; padding: 16px 18px; }
.about .kind { font-size: 12px; font-weight: 700; color: @accent_color; letter-spacing: 0.04em; }
.about .what { font-size: 20px; font-weight: 600; }
button.node { padding: 0; min-width: 0; min-height: 0; box-shadow: none; }
.node.device { border-radius: 30%; background: @uuob_surface2; color: @window_fg_color; }
.node.app, .node.ai { border-radius: 28%; }
.node.person, .node.bubble, .node.fold { border-radius: 999px; }
.node.person { background-image: linear-gradient(140deg, #30c48d, #2a9df4); color: white; }
.node.bubble { background: @card_bg_color; border: 1.5px dashed alpha(@window_fg_color, 0.35); font-weight: 700; color: @window_fg_color; }
.node.fold { background: @uuob_surface2; color: @uuob_text2; }
.node.dotted { border: 1.5px dashed alpha(@window_fg_color, 0.35); background: none; }
.node.picked { outline: 3px solid @accent_color; outline-offset: 2px; }
"#;

/// A line icon (24 point grid, 1.75 stroke), the kit's.
pub fn icon(name: &str, size: i32) -> gtk::Widget {
    uuob_kit_gtk::icon(name, size, 1.75, "currentColor").upcast()
}
