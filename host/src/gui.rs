//! nano6809 - a window for the Tang Nano 20K's 6809 machine: the disk images,
//! the console, and the files inside the images. GPL-3.0-or-later.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
mod engine;
mod flashui;
mod iss;
mod look;
mod nitros9;

use chrono::{Datelike, Timelike};
use eframe::egui::{self, vec2, Color32, Key, RichText};
use engine::{code, Cmd, Engine, Start, State};
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use std::time::{Duration, Instant};
use nano6809::rbf::{boot_words, is_fuzix_disk, from_os9_text, looks_like_text, make_name, new_disk, to_os9_text, Entry, Volume, FILE_ATTR};

const AMBER: Color32 = Color32::from_rgb(0xff, 0xb0, 0x00);
const BRIGHT: Color32 = Color32::from_rgb(0xff, 0xe0, 0x90);
const SCREEN: [usize; 2] = [720, 400];

/// The phosphor of the terminal's tube.
struct Phosphor {
    /// as stored, and for --color
    key: &'static str,
    name: &'static str,
    normal: Color32,
    bold: Color32,
}

/// The first is the HDMI console's.
const PHOSPHORS: [Phosphor; 3] = [
    Phosphor { key: "amber", name: "Amber", normal: AMBER, bold: BRIGHT },
    Phosphor { key: "green", name: "Green", normal: Color32::from_rgb(0x33, 0xff, 0x33), bold: Color32::from_rgb(0xc0, 0xff, 0xb8) },
    // P4, a white with some blue
    Phosphor { key: "white", name: "White, as the VT100", normal: Color32::from_rgb(0xc8, 0xd2, 0xe6), bold: Color32::WHITE },
];

/// egui's own fonts have no Japanese, which file names may have; take the system's.
fn fonts(ctx: &egui::Context) {
    let home = std::env::var("HOME").unwrap_or_default();
    let windir = std::env::var("WINDIR").unwrap_or("C:\\Windows".into());
    let paths = [
        format!("{windir}\\Fonts\\YuGothM.ttc"),
        format!("{windir}\\Fonts\\meiryo.ttc"),
        format!("{windir}\\Fonts\\msgothic.ttc"),
        "/System/Library/Fonts/ヒラギノ角ゴシック W3.ttc".into(),
        "/usr/share/fonts/opentype/noto/NotoSansCJK-Regular.ttc".into(),
        "/usr/share/fonts/noto-cjk/NotoSansCJK-Regular.ttc".into(),
        format!("{home}/.local/share/fonts/NotoSansCJKjp-Regular.otf"),
        std::env::var("TN20K_FONT").unwrap_or_default(),
    ];
    let read = |p: &String| std::fs::read(p).ok();
    let mut d = egui::FontDefinitions::default();
    let own = ["/System/Library/Fonts/SFNS.ttf".into(), format!("{windir}\\Fonts\\segoeui.ttf")];
    if let Some(f) = own.iter().find_map(read) {
        d.font_data.insert("own".into(), egui::FontData::from_owned(f).into());
        d.families.get_mut(&egui::FontFamily::Proportional).unwrap().insert(0, "own".into());
    }
    if let Some(f) = paths.iter().rev().find_map(read) {
        d.font_data.insert("system".into(), egui::FontData::from_owned(f).into());
        for family in d.families.values_mut() {
            family.push("system".into());
        }
    }
    ctx.set_fonts(d);
}

/// The HDMI console's font.
fn font() -> &'static [u8] {
    static FONT: OnceLock<Vec<u8>> = OnceLock::new();
    FONT.get_or_init(|| include_str!("../../common/font8x16.hex").split_whitespace().filter_map(|h| u8::from_str_radix(h, 16).ok()).collect())
}

/// The screen as common/term80x25.v draws it: cells of 9 x 16.
fn draw(s: &vt100::Screen, cursor: bool, tube: &Phosphor) -> egui::ColorImage {
    let mut px = vec![Color32::BLACK; SCREEN[0] * SCREEN[1]];
    let at = s.cursor_position();
    for row in 0..25u16 {
        for col in 0..80u16 {
            let Some(cell) = s.cell(row, col) else { continue };
            let c = code(cell.contents().chars().next());
            let color = if cell.bold() { tube.bold } else { tube.normal };
            let flip = cell.inverse() ^ (cursor && !s.hide_cursor() && at == (row, col));
            for y in 0..16 {
                let bits = font().get(usize::from(c) * 16 + y).copied().unwrap_or(0);
                // line drawing characters reach the next cell
                let bits = u16::from(bits) << 1 | u16::from(c >> 5 == 6 && bits & 1 != 0);
                for x in 0..9 {
                    let on = bits & (0x100 >> x) != 0 || cell.underline() && y == 14;
                    if on ^ flip {
                        px[(usize::from(row) * 16 + y) * SCREEN[0] + usize::from(col) * 9 + x] = color;
                    }
                }
            }
        }
    }
    egui::ColorImage::new(SCREEN, px)
}

/// What the window's keyboard sends, and whether it is a pasted text.
fn key_bytes(e: &egui::Event) -> Option<(Vec<u8>, bool)> {
    use egui::Event;
    let s: &[u8] = match e {
        Event::Text(t) => return Some((t.bytes().filter(u8::is_ascii).collect(), false)),
        Event::Paste(t) => return Some((to_os9_text(t.as_bytes()).into_iter().filter(u8::is_ascii).collect(), true)),
        // egui makes these of Ctrl-C and Ctrl-X
        Event::Copy => b"\x03",
        Event::Cut => b"\x18",
        Event::Key { key, pressed: true, modifiers, .. } => match key {
            Key::Enter => b"\r",
            Key::Backspace => b"\x08", // what OS-9 deletes with
            Key::Tab => b"\t",
            Key::Escape => b"\x1b",
            Key::Delete => b"\x7f",
            Key::ArrowUp => b"\x1b[A",
            Key::ArrowDown => b"\x1b[B",
            Key::ArrowRight => b"\x1b[C",
            Key::ArrowLeft => b"\x1b[D",
            Key::Home => b"\x1b[H",
            Key::End => b"\x1b[F",
            Key::Insert => b"\x1b[2~",
            Key::PageUp => b"\x1b[5~",
            Key::PageDown => b"\x1b[6~",
            k if k.name().len() > 1 && k.name().starts_with('F') => {
                let n = k.name()[1..].parse().ok()?;
                return nano6809::link::function_key(n, modifiers.shift, modifiers.alt, modifiers.ctrl).map(|s| (s, false));
            }
            k if modifiers.ctrl && !modifiers.alt => {
                let n = k.name().as_bytes();
                if n.len() != 1 || !n[0].is_ascii_alphabetic() {
                    return None;
                }
                return Some((vec![n[0] & 0x1f], false));
            }
            _ => return None,
        },
        _ => return None,
    };
    Some((s.to_vec(), false))
}

/// The letter or digit of a key pressed with Alt. (Ctrl and Alt together are AltGr.)
fn alt_char(e: &egui::Event) -> Option<u8> {
    match e {
        egui::Event::Key { key, pressed: true, modifiers: m, .. } if m.alt && !m.ctrl => match key.name().as_bytes() {
            [c] if c.is_ascii_alphanumeric() => Some(if m.shift { *c } else { c.to_ascii_lowercase() }),
            _ => None,
        },
        _ => None,
    }
}

/// What the window's keyboard sends for these events. Alt-F is ESC f, and the
/// text "f" that egui reports after the key is not sent again.
fn keys_of(events: &[egui::Event]) -> Vec<(Vec<u8>, bool)> {
    let mut out = vec![];
    let mut i = events.iter().peekable();
    while let Some(e) = i.next() {
        let Some(c) = alt_char(e) else {
            out.extend(key_bytes(e));
            continue;
        };
        if let Some(egui::Event::Text(t)) = i.peek() {
            // another character: the Mac's Option key made it, as @ of Option-L
            if t.is_ascii() && !t.eq_ignore_ascii_case(&char::from(c).to_string()) {
                continue;
            }
            i.next();
        }
        out.push((vec![0x1b, c], false));
    }
    out
}

fn now() -> [u8; 5] {
    let n = chrono::Local::now();
    [(n.year() - 1900).clamp(0, 255) as u8, n.month() as u8, n.day() as u8, n.hour() as u8, n.minute() as u8]
}

/// One of the user's images.
struct Item {
    path: String,
    keep: bool,
    about: String,
    bootable: bool,
    /// What starts its systems, and the one chosen if there are two.
    systems: Vec<&'static str>,
    word: Option<String>,
    /// For FUZIX, not NitrOS-9.
    fuzix: bool,
    /// Can be another image's second disk.
    data: bool,
    /// The path of its second disk.
    second: Option<String>,
    /// The file when it was looked at.
    seen: Option<Stamp>,
    /// The machine writes into it: a new time is no news.
    ours: bool,
}

/// Tells a file from another one in its place: time, size, and its number.
type Stamp = (std::time::SystemTime, u64, u64);

fn stamp(path: &str) -> Option<Stamp> {
    let m = std::fs::metadata(path).ok()?;
    #[cfg(unix)]
    let number = std::os::unix::fs::MetadataExt::ino(&m);
    #[cfg(not(unix))]
    let number = 0;
    Some((m.modified().ok()?, m.len(), number))
}

impl Item {
    fn new(path: String, keep: bool) -> Item {
        let mut i = Item { path, keep, about: String::new(), bootable: false, systems: vec![], word: None, fuzix: false, data: false, second: None, seen: None, ours: false };
        i.look();
        i
    }

    fn look(&mut self) {
        self.seen = stamp(&self.path);
        self.bootable = false;
        let volume = Volume::open(&self.path);
        self.systems = boot_words(&self.path).unwrap_or_default();
        self.data = volume.is_ok();
        self.fuzix = false;
        if volume.is_err() {
            let boots = !self.systems.is_empty();
            let data = std::fs::File::open(&self.path).and_then(|mut f| is_fuzix_disk(&mut f)).unwrap_or(false);
            if boots || data {
                (self.bootable, self.data, self.fuzix) = (boots, data, true);
                self.about = format!("FUZIX  {}", if boots { "boots" } else { "data only" });
                return;
            }
        }
        (self.about, self.bootable) = match volume {
            Ok(v) if self.systems.len() > 1 => (format!("{} and FUZIX", v.name()), true),
            // FUZIX beside a NitrOS-9 disk that does not boot
            Ok(v) if !v.bootable() && !self.systems.is_empty() => (format!("FUZIX  boots; {}", v.name()), true),
            Ok(v) => (format!("{}  {}", v.name(), if v.bootable() { "boots" } else { "data only" }), v.bootable()),
            Err(e) if e.kind() == std::io::ErrorKind::InvalidData => ("not a disk for NitrOS-9 or FUZIX".into(), false),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => ("the file is not there any more".into(), false),
            Err(e) => (e.to_string(), false),
        };
    }

    fn name(&self) -> String {
        file_name(Path::new(&self.path))
    }

    fn folder(&self) -> String {
        Path::new(&self.path).parent().map_or_else(String::new, file_name)
    }

    /// When it was made, and what it has.
    fn describe(&self) -> String {
        match self.seen {
            Some((t, ..)) => format!("{} · {}", chrono::DateTime::<chrono::Local>::from(t).format("%Y-%m-%d %H:%M"), self.about),
            None => self.about.clone(),
        }
    }

    /// What starts the image: the system chosen, else its first.
    fn boot(&self) -> &'static str {
        let chosen = self.systems.iter().find(|s| self.word.as_deref() == Some(**s));
        chosen.or(self.systems.first()).copied().unwrap_or("NITROS9")
    }
}

/// What a word at the CamelForth prompt starts.
fn system(word: &str) -> &'static str {
    match word {
        "NITROS9" => "NitrOS-9",
        "FUZIX" => "FUZIX",
        _ => "CamelForth",
    }
}

fn file_name(p: &Path) -> String {
    p.file_name().map_or_else(String::new, |n| n.to_string_lossy().into_owned())
}

/// The release's images, beside the program: the system and its second disk.
const BUNDLED: [&str; 2] = ["fuzix6809-system.img", "fuzix6809-games.img"];

/// Where the images are kept: all in it come into the list by themselves.
fn images_folder() -> Option<PathBuf> {
    Some(dirs::document_dir().or_else(dirs::home_dir)?.join("TangNano20K"))
}

/// The disk images in a directory, in the order of their names.
fn images_in(d: &Path) -> Vec<String> {
    let image = |p: &PathBuf| {
        let end = p.extension().map(|e| e.to_string_lossy().to_lowercase());
        !file_name(p).starts_with('.') && end.is_some_and(|e| ["img", "dsk", "os9"].contains(&e.as_str())) && p.is_file()
    };
    let mut all: Vec<_> = std::fs::read_dir(d).into_iter().flatten().filter_map(|e| Some(e.ok()?.path())).filter(image).map(|p| p.to_string_lossy().into_owned()).collect();
    all.sort();
    all
}

/// Show a directory in the system's file manager.
fn show_folder(d: &Path) -> std::io::Result<()> {
    std::fs::create_dir_all(d)?;
    let program = if cfg!(windows) { "explorer" } else if cfg!(target_os = "macos") { "open" } else { "xdg-open" };
    let mut c = std::process::Command::new(program).arg(d).spawn()?;
    std::thread::spawn(move || c.wait());
    Ok(())
}

/// The list as it was saved, `here` being the program's directory. For a file
/// that is gone, one of the same name there or in the images' folder is taken,
/// as after a change to a new release; an empty list starts with the release's
/// images. Also the names of the files that were replaced.
fn restore(images: &str, seconds: &str, here: Option<&Path>, folder: Option<&Path>) -> (Vec<Item>, Vec<String>) {
    let beside = |name: &str| here.map(|d| d.join(name)).filter(|p| p.is_file()).map(|p| p.to_string_lossy().into_owned());
    let place = |p: &str| match Path::new(p).try_exists() {
        Ok(false) => {
            let name = file_name(Path::new(p));
            let kept = folder.map(|d| d.join(&name)).filter(|p| p.is_file()).map(|p| p.to_string_lossy().into_owned());
            beside(&name).or(kept).unwrap_or(p.into())
        }
        _ => p.into(),
    };
    let (mut items, mut moved) = (Vec::<Item>::new(), Vec::new());
    for (keep, old) in images.lines().filter_map(|l| l.split_once('|')) {
        let path = place(old);
        if path != old {
            moved.push(file_name(Path::new(&path)));
        }
        if !items.iter().any(|i| i.path == path) {
            items.push(Item::new(path, keep == "1"));
        }
    }
    for (p, second) in seconds.lines().filter_map(|l| l.split_once('|')) {
        let (p, second) = (place(p), place(second));
        if items.iter().any(|i| i.path == second) {
            items.iter_mut().filter(|i| i.path == p && i.second.is_none()).for_each(|i| i.second = Some(second.clone()));
        }
    }
    if items.is_empty() {
        items.extend(BUNDLED.iter().filter_map(|n| beside(n)).map(|p| Item::new(p, true)));
        if let [system, games] = &mut items[..] {
            system.second = Some(games.path.clone());
        }
    }
    (items, moved)
}

/// A question over the window.
enum Ask {
    Delete(Vec<String>),
    /// Files from the PC whose names are taken: put them in place?
    Overwrite(Vec<PathBuf>, Vec<String>),
    NewDir(String),
}

#[derive(PartialEq, Clone, Copy)]
enum Over {
    /// Only the terminal.
    Nothing,
    Settings,
    Files,
}

/// What can be started from an SD card, whose systems cannot be seen from
/// here. Nothing typed: CamelForth stays.
const WORDS: [&str; 3] = ["NITROS9", "FUZIX", ""];

/// The open directory of the chosen image.
#[derive(Default)]
struct Browser {
    path: String,
    /// The directories from the root down, without the root.
    at: Vec<(String, u32)>,
    root: u32,
    files: Vec<Entry>,
    free: usize,
    chosen: BTreeSet<String>,
    error: Option<String>,
}

impl Browser {
    fn dir(&self) -> u32 {
        self.at.last().map_or(self.root, |d| d.1)
    }

    fn load(&mut self) {
        self.files.clear();
        self.error = None;
        let r = Volume::open(&self.path).and_then(|v| {
            self.root = v.root();
            self.free = v.free_sectors() * 256;
            v.list(self.dir())
        });
        match r {
            Ok(f) => self.files = f,
            Err(_) if !self.at.is_empty() => {
                self.at.clear(); // the directory is gone
                self.load();
            }
            Err(e) => self.error = Some(e.to_string()),
        }
        let names: BTreeSet<_> = self.files.iter().map(|f| f.name.clone()).collect();
        self.chosen.retain(|n| names.contains(n));
    }

    /// A change on a fresh copy of the volume, then into the file.
    fn change(&mut self, f: impl FnOnce(&mut Volume, u32) -> std::io::Result<()>) -> Result<(), String> {
        let dir = self.dir();
        let r = Volume::open(&self.path).and_then(|mut v| {
            f(&mut v, dir)?;
            v.save(&self.path)
        });
        self.load();
        r.map_err(|e| e.to_string())
    }
}

struct Options {
    image: Option<String>,
    disk2: Option<String>,
    start: bool,
    discard: bool,
    files: bool,
    settings: bool,
    clock: bool,
    emulator: bool,
    flash: bool,
    nitros9: bool,
    port: Option<String>,
    ice_port: u16,
    /// NITROS9 or FUZIX, for an image with both.
    boot: Option<String>,
    /// The key of one of PHOSPHORS.
    color: Option<String>,
    typed: Option<String>,
    screenshot: Option<PathBuf>,
    after: f32,
    /// The images' folder, if it is to be used.
    folder: Option<PathBuf>,
}

struct App {
    engine: Engine,
    items: Vec<Item>,
    /// All images in it are in the list, but for those taken off it.
    folder: Option<PathBuf>,
    hidden: BTreeSet<String>,
    /// Files there that are no disks, as they were when looked at.
    no_disks: BTreeMap<String, Option<Stamp>>,
    chosen: Option<usize>,
    /// The machine has the SD card in the board, not one of the images.
    card: bool,
    /// What the machine started from, for the bar, and whether what it writes is kept.
    running: (String, bool),
    /// Typed at the CamelForth prompt with the card: one of WORDS.
    word: &'static str,
    /// The dialog over the terminal.
    over: Over,
    browser: Browser,
    port: Option<String>,
    ports: Vec<String>,
    slow: bool,
    /// Run on the emulator, not on the board.
    iss: bool,
    /// Its clock.
    mhz: f32,
    /// Answer the questions for the date and time at a boot.
    clock: bool,
    text_ends: bool,
    ask: Option<Ask>,
    flash: Option<flashui::Dialog>,
    board: flashui::Board,
    /// Making a NitrOS-9 disk.
    nitros9: Option<nitros9::Dialog>,
    message: Option<(bool, String)>,
    /// Images changed here since the machine last booted: it must not go on
    /// with what it remembers of them.
    stale: BTreeSet<String>,
    /// Another file is where the running machine's image was.
    replaced: bool,
    looked: Instant,
    /// The image the machine booted from, its second disk, and whether what
    /// it wrote was saved.
    booted: Option<(String, Option<String>, bool)>,
    texture: Option<egui::TextureHandle>,
    texture_of: (u64, bool, usize),
    /// Of PHOSPHORS.
    tube: usize,
    shot: Option<(Instant, PathBuf)>,
    /// Started for a screenshot: the user's settings stay as they are.
    for_shot: bool,
    typed: Option<(Instant, String)>,
}

impl App {
    fn new(cc: &eframe::CreationContext<'_>, o: Options) -> App {
        fonts(&cc.egui_ctx);
        cc.egui_ctx.set_theme(egui::Theme::Dark);
        cc.egui_ctx.all_styles_mut(look::style);
        let stored = |k: &str| cc.storage.and_then(|s| s.get_string(k));
        let (mut items, moved) = if o.screenshot.is_some() {
            Default::default()
        } else {
            // with an image named, the list stays as it is
            let exe = std::env::current_exe().ok().filter(|_| o.image.is_none());
            restore(&stored("images").unwrap_or_default(), &stored("seconds").unwrap_or_default(), exe.as_deref().and_then(Path::parent), o.folder.as_deref())
        };
        let last = stored("chosen").and_then(|p| items.iter().position(|i| i.path == p));
        let mut chosen = last.or((!items.is_empty()).then_some(0));
        let full = |p: String| std::path::absolute(&p).map_or(p, |a| a.to_string_lossy().into_owned());
        let card = o.image.is_none() && stored("card").as_deref() == Some("1");
        if let Some(p) = o.image.map(full) {
            let second = o.disk2.map(full);
            items.retain(|i| i.path != p && Some(&i.path) != second.as_ref());
            items.push(Item::new(p, !o.discard));
            chosen = Some(items.len() - 1);
            if let Some(s) = second {
                items.last_mut().unwrap().second = Some(s.clone());
                items.push(Item::new(s, !o.discard));
            }
        }
        // also for an image named on the command line
        for (word, path) in stored("systems").iter().flat_map(|s| s.lines()).filter_map(|l| l.split_once('|')) {
            items.iter_mut().filter(|i| i.path == path).for_each(|i| i.word = Some(word.into()));
        }
        if let (Some(w), Some(i)) = (o.boot, chosen) {
            items[i].word = Some(w);
        }
        let color = o.color.or_else(|| stored("color"));
        let tube = PHOSPHORS.iter().position(|p| color.as_deref() == Some(p.key)).unwrap_or(0);
        let word = stored("word").and_then(|w| WORDS.into_iter().find(|x| *x == w)).unwrap_or(WORDS[0]);
        let nothing = !o.start && !card && !chosen.is_some_and(|i| items[i].bootable);
        let over = if o.files { Over::Files } else if o.settings || nothing { Over::Settings } else { Over::Nothing };
        // the first start works for everyone; but up to v0.1.4, which kept
        // "slow", there was only the board
        let emulator = o.port.is_none() && stored("slow").is_none();
        let ctx = cc.egui_ctx.clone();
        let mut app = App {
            engine: Engine::new(o.ice_port, move || ctx.request_repaint()),
            items,
            folder: o.folder,
            hidden: stored("hidden").iter().flat_map(|s| s.lines()).map(Into::into).collect(),
            no_disks: BTreeMap::new(),
            chosen,
            card,
            running: Default::default(),
            word,
            over,
            browser: Browser::default(),
            port: o.port,
            ports: Vec::new(),
            slow: stored("slow").as_deref() == Some("1"),
            iss: o.emulator || stored("emulator").map_or(emulator, |s| s == "1"),
            mhz: stored("mhz").and_then(|m| m.parse().ok()).unwrap_or(iss::BOARD_MHZ),
            clock: o.clock || stored("clock").is_none_or(|s| s == "1"),
            text_ends: true,
            ask: None,
            flash: o.flash.then(|| flashui::Dialog::new(flashui::Board::default())),
            board: flashui::Board::default(),
            nitros9: o.nitros9.then(nitros9::Dialog::default),
            message: (!moved.is_empty()).then(|| (true, format!("{}: {}", "Not where it was, but found again", moved.join(", ")))),
            stale: BTreeSet::new(),
            replaced: false,
            looked: Instant::now(),
            booted: None,
            texture: None,
            texture_of: (u64::MAX, false, 0),
            tube,
            for_shot: o.screenshot.is_some(),
            shot: o.screenshot.map(|p| (Instant::now() + Duration::from_secs_f32(o.after), p)),
            typed: o.typed.map(|s| (Instant::now() + Duration::from_secs_f32(o.after / 2.0), s)),
        };
        let none = app.items.is_empty();
        app.look_in_folder();
        // the first start with images there
        if none && app.can_boot() && app.over == Over::Settings && !o.settings {
            app.over = Over::Nothing;
        }
        app.fit();
        app.open_browser();
        if o.start {
            app.start(true);
        }
        app
    }

    /// The images whose files can be seen: those of NitrOS-9.
    fn volumes(&self) -> impl Iterator<Item = &Item> {
        self.items.iter().filter(|i| i.data && !i.fuzix)
    }

    /// Stays with the image it has, if that is still there; else the chosen one.
    fn open_browser(&mut self) {
        let has = |p: &str| self.volumes().any(|i| i.path == p);
        if has(&self.browser.path) {
            return;
        }
        let chosen = self.chosen.map(|i| self.items[i].path.clone()).filter(|p| has(p));
        let path = chosen.or_else(|| Some(self.volumes().next()?.path.clone())).unwrap_or_default();
        self.browse(path);
    }

    fn browse(&mut self, path: String) {
        self.browser = Browser { path, ..Browser::default() };
        if !self.browser.path.is_empty() {
            self.browser.load();
        }
    }

    /// Start from this image and system next time.
    fn choose(&mut self, i: usize, word: &str) {
        self.card = false;
        self.chosen = Some(i);
        self.items[i].word = Some(word.into());
    }

    /// Its second disk, if that is one for the system chosen.
    fn second(&self, i: &Item) -> Option<String> {
        let p = i.second.as_ref()?;
        let fits = |o: &&Item| o.path == *p && o.fuzix == (i.boot() == "FUZIX");
        self.items.iter().find(fits).map(|o| o.path.clone())
    }

    fn remove(&mut self, i: usize) {
        let gone = self.items.remove(i).path;
        self.items.iter_mut().filter(|i| i.second.as_ref() == Some(&gone)).for_each(|i| i.second = None);
        self.chosen = match self.chosen {
            Some(c) if c > i => Some(c - 1),
            Some(c) if c == i => self.items.iter().position(|i| i.bootable),
            c => c,
        };
        self.open_browser();
    }

    fn say(&mut self, r: Result<String, String>) {
        self.message = Some(match r {
            Ok(s) => (true, s),
            Err(s) => (false, s),
        });
    }

    /// The image's name; with its directory if another one has the same.
    fn label(&self, i: &Item) -> String {
        let name = i.name();
        if self.items.iter().any(|o| o.path != i.path && o.name() == name) { format!("{}/{name}", i.folder()) } else { name }
    }

    /// Is it in the images' folder?
    fn in_folder(&self, path: &str) -> bool {
        self.folder.is_some() && Path::new(path).parent() == self.folder.as_deref()
    }

    /// The list follows the images' folder.
    fn look_in_folder(&mut self) {
        let Some(d) = &self.folder else { return };
        let d = d.clone();
        let there = images_in(&d);
        let mut new = Vec::new();
        let busy = self.busy();
        let gone = |a: &App, p: &String| a.in_folder(p) && !busy.contains(p) && !Path::new(p).exists();
        while let Some(i) = self.items.iter().position(|i| gone(self, &i.path)) {
            self.remove(i);
        }
        // one that was added again, or is gone, is not hidden any more
        self.hidden.retain(|p| there.contains(p) && !self.items.iter().any(|i| i.path == *p));
        for p in there {
            if self.hidden.contains(&p) || self.items.iter().any(|i| i.path == p) {
                continue;
            }
            // one that is still being copied may be a disk later
            let now = stamp(&p);
            if self.no_disks.get(&p) == Some(&now) {
                continue;
            }
            let i = Item::new(p, true);
            if i.bootable || i.data {
                self.no_disks.remove(&i.path);
                new.push(i.path.clone());
                self.items.push(i);
            } else {
                self.no_disks.insert(i.path, now);
            }
        }
        // the release's FUZIX, when it is new here, has its games
        let [system, games] = BUNDLED.map(|n| d.join(n).to_string_lossy().into_owned());
        if new.contains(&system) && self.items.iter().any(|i| i.path == games) {
            self.items.iter_mut().filter(|i| i.path == system).for_each(|i| i.second = Some(games.clone()));
        }
        if !self.chosen.is_some_and(|i| self.items[i].bootable) {
            self.chosen = self.items.iter().position(|i| i.bootable).or(self.chosen);
        }
    }

    /// A dialog for a new disk, which starts in the images' folder.
    fn save_dialog(&self) -> rfd::FileDialog {
        let d = rfd::FileDialog::new().add_filter("NitrOS-9", &["dsk"]);
        match &self.folder {
            Some(f) if std::fs::create_dir_all(f).is_ok() => d.set_directory(f),
            _ => d,
        }
    }

    /// Look again at the files that others have changed.
    fn look_again(&mut self) {
        let busy = self.busy();
        let mut changed = false;
        for i in &mut self.items {
            let now = stamp(&i.path);
            let used = busy.contains(&i.path);
            let same_file = now.map(|n| n.2) == i.seen.map(|n| n.2);
            if now == i.seen {
                i.ours = used && i.keep;
            } else if same_file && (i.ours || used && i.keep) {
                (i.seen, i.ours) = (now, used && i.keep);
            } else {
                i.look();
                i.ours = false;
                self.stale.insert(i.path.clone());
                self.replaced |= used;
                changed |= i.path == self.browser.path;
            }
        }
        if changed {
            self.browser.load();
        }
        self.looked = Instant::now();
    }

    /// What Boot starts.
    fn next(&self) -> String {
        let on = if self.iss { " (emulator)" } else { "" };
        match self.chosen.and_then(|i| self.items.get(i)) {
            _ if self.card => format!("{} — SD card{on}", system(self.word)),
            Some(i) => format!("{} — {}{on}", if i.bootable { system(i.boot()) } else if i.data { "data only" } else { "cannot start" }, self.label(i)),
            None => "nothing chosen".into(),
        }
    }

    fn can_boot(&self) -> bool {
        if self.card { !self.iss } else { self.chosen.is_some_and(|i| self.items[i].bootable) }
    }

    /// What the machine remembers of the disks still holds.
    fn can_go_on(&self, i: &Item) -> bool {
        let good = |p: &String| !self.stale.contains(p) && self.items.iter().any(|i| i.path == *p);
        !self.iss && i.keep && self.booted.as_ref().is_some_and(|(p, second, kept)| *kept && *p == i.path && *second == self.second(i)) && good(&i.path) && self.second(i).as_ref().is_none_or(good)
    }

    fn start(&mut self, reset: bool) {
        self.look_again();
        if let Some(i) = self.chosen.map(|i| &self.items[i]).filter(|i| !self.card && !i.bootable && !i.data) {
            return self.say(Err(format!("{}: {}", i.path, i.about)));
        }
        self.replaced = false;
        let baud = if self.slow { 115_200 } else { 921_600 };
        let (port, booted);
        let start = if self.card {
            (port, booted) = (self.port.clone(), None);
            self.running = (self.next(), true);
            Start { iss: self.iss.then_some(self.mhz), port, path: None, word: self.word.into(), clock: self.clock && !self.word.is_empty(), keep: false, second: None, baud, reset }
        } else {
            let Some(i) = self.chosen else { return };
            let i = &self.items[i];
            (port, booted) = (self.port.clone(), Some((i.path.clone(), self.second(i), i.keep)));
            self.running = (self.next(), i.keep);
            Start { iss: self.iss.then_some(self.mhz), port, path: Some(i.path.clone()), word: i.boot().into(), clock: self.clock, keep: i.keep, second: self.second(i).map(|p| (p, i.keep)), baud, reset }
        };
        self.message = None;
        if reset && !self.iss {
            self.stale.clear();
            self.booted = booted;
        }
        if self.engine.shared().state != State::Idle {
            self.engine.send(Cmd::Stop); // the engine then takes the next one
        }
        self.engine.send(Cmd::Start(start));
        self.over = Over::Nothing;
    }

    fn add(&mut self, paths: Vec<PathBuf>) {
        for p in paths {
            let p = p.to_string_lossy().into_owned();
            let at = self.items.iter().position(|i| i.path == p).unwrap_or_else(|| {
                self.items.push(Item::new(p, true));
                self.items.len() - 1
            });
            self.items[at].look();
            let (name, item) = (self.items[at].name(), &self.items[at]);
            if item.bootable {
                self.choose(at, item.boot());
            } else if item.data {
                self.say(Ok(format!("{name}: {}", "a disk with data only. Choose it as the second disk of an image.")));
            } else {
                let e = format!("{name}: {}", item.about);
                self.items.pop();
                self.say(Err(e));
            }
        }
        self.open_browser();
    }

    /// The files the machine uses.
    fn busy(&self) -> Vec<String> {
        let s = self.engine.shared();
        s.path.iter().chain(&s.second).cloned().collect()
    }

    /// An empty disk, as the second one of an image.
    fn new_disk(&mut self, i: usize) {
        let Some(to) = self.save_dialog().set_file_name("data.dsk").save_file() else { return };
        let (me, p) = (self.items[i].path.clone(), to.to_string_lossy().into_owned());
        self.make_disk(to);
        // the list may have lost an older disk of this name
        if let Some(i) = self.items.iter().position(|i| i.path == me).filter(|_| me != p && self.items.iter().any(|i| i.path == p)) {
            self.items[i].second = Some(p);
            self.chosen = Some(i);
        }
    }

    fn make_disk(&mut self, to: PathBuf) {
        let r = self.put_disk(to, &new_disk());
        self.say(r.map(|()| "An empty NitrOS-9 disk of 4 MB is made: it is /d1, the second disk.".into()));
    }

    /// Write a new image, and into the list with it.
    fn put_disk(&mut self, to: PathBuf, data: &[u8]) -> Result<(), String> {
        // the dialog asked before an old file is replaced
        let p = to.to_string_lossy().into_owned();
        if self.busy().contains(&p) {
            return Err("cannot write over the image in use".into());
        }
        std::fs::write(&to, data).map_err(|e| format!("{}: {e}", to.display()))?;
        self.stale.insert(p.clone());
        self.items.retain(|i| i.path != p);
        self.browser = Browser::default();
        self.chosen = self.chosen.filter(|i| *i < self.items.len());
        self.add(vec![to]);
        Ok(())
    }

    /// The dialog that makes a NitrOS-9 disk; then that starts.
    fn nitros9(&mut self, ctx: &egui::Context, state: State) {
        let Some(mut d) = self.nitros9.take() else { return };
        let mut iss = self.iss;
        let done = d.show(ctx, &mut iss, state == State::Idle, || self.save_dialog());
        self.iss = iss;
        match done {
            Some(nitros9::Done::Closed) => {}
            None => self.nitros9 = Some(d),
            Some(nitros9::Done::Made(to, data)) => match self.put_disk(to, &data) {
                Ok(()) => self.start(true),
                Err(e) => {
                    d.fail(e);
                    self.nitros9 = Some(d);
                }
            },
        }
        self.fit();
    }

    // files

    fn export(&mut self) {
        let chosen: Vec<Entry> = self.browser.files.iter().filter(|f| !f.is_dir() && self.browser.chosen.contains(&f.name)).cloned().collect();
        let to = match &chosen[..] {
            [] => return,
            [one] => rfd::FileDialog::new().set_file_name(&one.name).save_file().map(|p| vec![p]),
            many => rfd::FileDialog::new().pick_folder().map(|d| many.iter().map(|f| d.join(&f.name)).collect()),
        };
        let Some(to) = to else { return };
        if chosen.len() > 1 {
            if let Some(p) = to.iter().find(|p| p.exists()) {
                return self.say(Err(format!("{}: {}", "stopped, as this computer has a file of this name", p.display())));
            }
        }
        let text = self.text_ends;
        let r = Volume::open(&self.browser.path).and_then(|v| {
            for (f, p) in chosen.iter().zip(&to) {
                let d = v.read(f.fd)?;
                std::fs::write(p, if text && looks_like_text(&d) { from_os9_text(&d) } else { d })?;
            }
            Ok(())
        });
        self.say(r.map(|()| format!("{} {}", chosen.len(), "file(s) saved on this computer")).map_err(|e| e.to_string()));
    }

    fn import(&mut self, paths: Vec<PathBuf>) {
        let taken: Vec<String> = paths
            .iter()
            .map(|p| make_name(&file_name(p)))
            .filter(|n| self.browser.files.iter().any(|f| f.name.eq_ignore_ascii_case(n)))
            .collect();
        if taken.is_empty() {
            self.import_now(paths);
        } else {
            self.ask = Some(Ask::Overwrite(paths, taken));
        }
    }

    fn import_now(&mut self, paths: Vec<PathBuf>) {
        let text = self.text_ends;
        let n = paths.len();
        // all of them or none
        let r = self.browser.change(|v, dir| {
            for p in &paths {
                let d = std::fs::read(p)?;
                let d = if text && looks_like_text(&d) { to_os9_text(&d) } else { d };
                let name = make_name(&file_name(p));
                if v.find(dir, &name)?.is_some() {
                    v.replace(dir, &name, &d, now())?;
                } else {
                    // OS-9 programs start with 87CD and must be executable
                    let attr = if d.starts_with(&[0x87, 0xcd]) { FILE_ATTR | 0x24 } else { FILE_ATTR };
                    v.add(dir, &name, &d, attr, now())?;
                }
            }
            Ok(())
        });
        self.changed(r, format!("{n} {}", "file(s) put into the image"));
    }

    fn changed(&mut self, r: Result<(), String>, done: String) {
        if r.is_ok() {
            self.stale.insert(self.browser.path.clone());
        }
        self.say(r.map(|()| done));
        let path = &self.browser.path;
        self.items.iter_mut().filter(|i| i.path == *path).for_each(Item::look);
    }

    fn question(&mut self, ctx: &egui::Context) {
        let Some(mut ask) = self.ask.take() else { return };
        let mut answer = None;
        let r = egui::Modal::new(egui::Id::unique("ask")).show(ctx, |ui| {
            ui.set_width(380.0);
            let yes = match &mut ask {
                Ask::Delete(names) => {
                    ui.heading("Delete from the image?");
                    ui.label(names.join(", "));
                    ui.label("This cannot be undone.");
                    "Delete"
                }
                Ask::Overwrite(_, names) => {
                    ui.heading("Replace?");
                    ui.label(names.join(", "));
                    ui.label("The image has files of these names. This cannot be undone.");
                    "Replace"
                }
                Ask::NewDir(name) => {
                    ui.heading("New folder");
                    ui.text_edit_singleline(name).request_focus();
                    if ui.input(|i| i.key_pressed(Key::Enter)) {
                        answer = Some(true);
                    }
                    "Create"
                }
            };
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                if ui.button(yes).clicked() {
                    answer = Some(true);
                }
                if ui.button("Cancel").clicked() {
                    answer = Some(false);
                }
            });
        });
        match (answer, ask) {
            (Some(true), Ask::Delete(names)) => {
                let n = names.len();
                let r = self.browser.change(|v, dir| names.iter().try_for_each(|n| v.delete(dir, n)));
                self.changed(r, format!("{n} {}", "deleted"));
            }
            (Some(true), Ask::Overwrite(paths, _)) => self.import_now(paths),
            (Some(true), Ask::NewDir(name)) => {
                let r = self.browser.change(|v, dir| v.make_dir(dir, name.trim(), now()).map(drop));
                self.changed(r, format!("{name}: {}", "created"));
            }
            (None, ask) if !r.should_close() => self.ask = Some(ask),
            _ => {}
        }
    }

    // the window's parts

    /// The disk and the system that Boot starts.
    fn disks(&mut self, ui: &mut egui::Ui, busy: &[String]) {
        let mut files = None;
        let mut remove = None;
        for (i, item) in self.items.iter().enumerate() {
            let label = self.label(item);
            let used = busy.contains(&item.path);
            let on = !self.card && self.chosen == Some(i);
            let r = look::row(ui, &label, &item.describe(), on, item.bootable, |ui| {
                if look::small(ui, "×", !used).on_hover_text("Take it off this list; the file stays. Add an image… brings it back").clicked() {
                    remove = Some(i);
                }
                if item.data && !item.fuzix && look::small(ui, "Look inside…", true).on_hover_text("The files of NitrOS-9 in this image: take some out, or put some in").clicked() {
                    files = Some(i);
                }
            });
            if r.on_hover_text(&item.path).clicked() {
                (self.card, self.chosen) = (false, Some(i));
            }
        }
        // the emulator has none
        if !self.iss && look::row(ui, "SD card", "in the board's slot", self.card, true, |_| {}).clicked() {
            self.card = true;
        }
        if let Some(i) = files {
            self.browse(self.items[i].path.clone());
            self.over = Over::Files;
        }
        if let Some(i) = remove {
            // or the folder would bring it back
            if self.in_folder(&self.items[i].path) {
                self.hidden.insert(self.items[i].path.clone());
            }
            self.remove(i);
        }
    }

    /// The emulator has no card: take an image.
    fn fit(&mut self) {
        if self.iss && self.card {
            self.card = false;
            self.chosen = self.chosen.or(self.items.iter().position(|i| i.bootable));
        }
    }

    /// What the emulator reaches, while it runs.
    fn speed(&self) -> Option<f32> {
        let s = self.engine.shared();
        s.mhz.filter(|_| s.state == State::Running)
    }

    /// Faster than the board, a CPU that waits for a key jumps to any clock:
    /// that is no speed to show.
    fn waits(&self) -> bool {
        self.mhz > iss::BOARD_MHZ && self.engine.shared().waits
    }

    /// Amber if this computer cannot keep up with the clock.
    fn speed_color(&self, ui: &egui::Ui, now: f32) -> Color32 {
        if now < self.mhz * 0.95 { AMBER } else { ui.visuals().weak_text_color() }
    }

    /// The machine, and what runs on it.
    fn system(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            if let Some(n) = look::segments(ui, &[("Board", true, !self.iss), ("Emulator", true, self.iss)]) {
                self.iss = n == 1;
                self.fit();
            }
            ui.weak(if self.iss { "a 6809 on this computer" } else { "the Tang Nano 20K" });
        });
        if self.iss {
            ui.horizontal(|ui| {
                let label = ui.label("Clock");
                let slider = egui::Slider::new(&mut self.mhz, 1.0..=iss::MOST_MHZ).logarithmic(true).step_by(0.5).suffix(" MHz");
                let mut changed = ui.add(slider).labelled_by(label.id).on_hover_text("Also while it runs").changed();
                if ui.button("Real board speed").clicked() {
                    self.mhz = iss::BOARD_MHZ;
                    changed = true;
                }
                if changed {
                    self.engine.send(Cmd::Clock(self.mhz));
                }
                if let Some(now) = self.speed() {
                    if self.waits() {
                        ui.weak("idle");
                    } else {
                        ui.colored_label(self.speed_color(ui, now), format!("runs at {now:.1} MHz"));
                    }
                }
            });
            ui.weak(if self.mhz > iss::BOARD_MHZ {
                "Faster than the real board: uses more of this computer's CPU and battery."
            } else if self.mhz < iss::BOARD_MHZ {
                "Slower than the real board."
            } else {
                "The speed of the real board, a Tang Nano 20K."
            });
        }
        let item = self.chosen.filter(|_| !self.card).and_then(|i| self.items.get(i));
        let now = if self.card { self.word } else { item.filter(|i| i.bootable).map_or("-", Item::boot) };
        let has = |w: &str| self.card || self.items.iter().any(|i| i.systems.contains(&w));
        // without an image's help the card may also have neither
        let words = &WORDS[..if self.card { 3 } else { 2 }];
        let all: Vec<_> = words.iter().map(|w| (if w.is_empty() { "CamelForth only" } else { system(w) }, has(w), now == *w)).collect();
        let mut pressed = None;
        ui.horizontal_wrapped(|ui| {
            pressed = look::segments(ui, &all);
            if !self.card || !self.word.is_empty() {
                ui.checkbox(&mut self.clock, "Fill in the date and time").on_hover_text("Answers the system's questions at a boot with this computer's time");
            }
        });
        if let Some(n) = pressed {
            let w = WORDS[n];
            // the image chosen, or else the first one that has it
            let with = |i: &usize| self.items[*i].systems.contains(&w);
            match self.chosen.filter(with).or_else(|| (0..self.items.len()).find(with)) {
                _ if self.card => self.word = w,
                Some(i) => self.choose(i, w),
                None => {}
            }
        }
        if self.card {
            ui.weak("Choose the one that is on the card.");
        }
    }

    /// How the image chosen is used.
    fn image(&mut self, ui: &mut egui::Ui) {
        let Some(i) = self.chosen.filter(|i| !self.card && self.items[*i].bootable) else { return };
        let me = &self.items[i];
        let fuzix = me.boot() == "FUZIX";
        let fit: Vec<(String, String)> = self.items.iter().filter(|o| o.path != me.path && o.data && o.fuzix == fuzix).map(|o| (o.path.clone(), self.label(o))).collect();
        let now = self.second(me);
        let shown = fit.iter().find(|f| Some(&f.0) == now.as_ref()).map_or("none".into(), |f| f.1.clone());
        let (mut other, mut empty) = (false, false);
        ui.horizontal(|ui| {
            let me = &mut self.items[i];
            ui.checkbox(&mut me.keep, "Save what the OS writes in the image").on_hover_text("If not, it is lost when the machine stops");
            ui.add_space(8.0);
            let label = ui.label("Second disk");
            let r = egui::ComboBox::from_id_salt("second").width(150.0).truncate().selected_text(shown).show_ui(ui, |ui| {
                ui.selectable_value(&mut me.second, None, "none");
                for (p, n) in fit {
                    ui.selectable_value(&mut me.second, Some(p), n);
                }
                other = ui.selectable_label(false, "Another file…").clicked();
                empty = !fuzix && ui.selectable_label(false, "New empty disk…").on_hover_text("4 MB, for NitrOS-9").clicked();
            });
            r.response.labelled_by(label.id).on_hover_text(if fuzix { "/usr/games in FUZIX" } else { "/d1 in NitrOS-9" });
        });
        if empty {
            self.new_disk(i);
        }
        if other {
            if let Some(p) = rfd::FileDialog::new().add_filter("Disk images", &["img", "dsk", "os9"]).add_filter("*", &["*"]).pick_file() {
                self.add_second(i, p.to_string_lossy().into_owned());
            }
        }
    }

    /// Put a file in the list, as the second disk of an image.
    fn add_second(&mut self, i: usize, p: String) {
        let at = self.items.iter().position(|o| o.path == p).unwrap_or_else(|| {
            self.items.push(Item::new(p.clone(), self.items[i].keep));
            self.items.len() - 1
        });
        let (o, me) = (&self.items[at], &self.items[i]);
        if at != i && o.data && o.fuzix == (me.boot() == "FUZIX") {
            self.items[i].second = Some(p);
        } else {
            let e = format!("{}: not a second disk for {}", o.name(), system(me.boot()));
            if !o.bootable && !o.data {
                self.items.pop();
            }
            self.say(Err(e));
        }
    }

    fn settings(&mut self, ui: &mut egui::Ui, state: State, busy: &[String]) {
        let idle = state == State::Idle;
        look::section(ui, "System", |ui| self.system(ui));
        let mut add = false;
        let mut make = false;
        let mut open = false;
        let folder = self.folder.is_some();
        let button = |ui: &mut egui::Ui| {
            add = ui.button("Add an image…").on_hover_text("NitrOS-9 or FUZIX, .img or .dsk; or drop the file on this window").clicked();
            open = folder && ui.button("Images folder").on_hover_text("Opens it. Images that you put there come into this list").clicked();
            make = ui.button("Make a NitrOS-9 disk…").on_hover_text("Level 2 with BASIC09 and TurboKu, from the internet").clicked();
        };
        look::section_with(ui, "Boot from", button, |ui| {
            self.disks(ui, busy);
            self.image(ui);
        });
        if let Some(d) = self.folder.as_ref().filter(|_| open) {
            if let Err(e) = show_folder(d) {
                let e = format!("{}: {e}", d.display());
                self.say(Err(e));
            }
        }
        if make {
            self.nitros9 = Some(nitros9::Dialog::default());
            self.over = Over::Nothing;
        }
        if add {
            if let Some(p) = rfd::FileDialog::new().add_filter("Disk images", &["img", "dsk", "os9"]).add_filter("*", &["*"]).pick_files() {
                self.add(p);
            }
        }
        look::section(ui, "Terminal colour", |ui| {
            ui.horizontal(|ui| {
                for (i, p) in PHOSPHORS.iter().enumerate() {
                    ui.radio_value(&mut self.tube, i, RichText::new(p.name).color(p.normal));
                }
            });
        });
        if self.iss {
            return;
        }
        look::section(ui, "Board connection", |ui| {
            if !idle {
                ui.colored_label(AMBER, "The machine is running. Stop it to change these.");
            }
            ui.add_enabled_ui(idle, |ui| {
                ui.horizontal(|ui| {
                    let label = ui.label("Port");
                    let auto = "find the board";
                    let r = egui::ComboBox::from_id_salt("port").width(180.0).truncate().selected_text(self.port.as_deref().unwrap_or(auto)).show_ui(ui, |ui| {
                        ui.selectable_value(&mut self.port, None, auto);
                        for p in &self.ports {
                            ui.selectable_value(&mut self.port, Some(p.clone()), p);
                        }
                    });
                    if r.response.labelled_by(label.id).clicked() {
                        self.ports = nano6809::link::ports();
                    }
                    ui.checkbox(&mut self.slow, "Slow (115200)").on_hover_text("If the fast line fails");
                    if ui.button("Write the board's flash…").on_hover_text("Once, to make the board the 6809 machine").clicked() {
                        self.flash = Some(flashui::Dialog::new(self.board));
                        self.over = Over::Nothing;
                    }
                });
            });
            let s = self.engine.shared();
            if state == State::Running {
                ui.weak(format!("{}   read {}   written {}", s.line, s.reads, s.writes));
            }
            if let Err(e) = &s.ice {
                ui.weak(format!("ICE: {e}"));
            }
        });
    }

    /// The settings or the files, over the terminal.
    fn dialog(&mut self, ctx: &egui::Context, state: State, busy: &[String]) {
        let (over, width) = match self.over {
            Over::Nothing => return,
            Over::Settings => (Over::Settings, 580.0),
            Over::Files => (Over::Files, 700.0),
        };
        let room = ctx.content_rect().size() - vec2(60.0, 60.0);
        let r = egui::Modal::new(egui::Id::unique(("over", over == Over::Files))).show(ctx, |ui| {
            ui.set_width(room.x.min(width));
            let mut close = false;
            ui.horizontal(|ui| {
                ui.heading(match over {
                    Over::Files => format!("Inside {}", file_name(Path::new(&self.browser.path))),
                    _ => "Settings".into(),
                });
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| close = ui.button("Close").clicked());
            });
            ui.separator();
            if over == Over::Files {
                let size = vec2(ui.available_width(), room.y.min(480.0) - 60.0);
                ui.allocate_ui_with_layout(size, egui::Layout::top_down(egui::Align::Min), |ui| {
                    ui.set_min_size(size);
                    self.files(ui, busy);
                });
            } else {
                egui::ScrollArea::vertical().max_height(room.y - 60.0).min_scrolled_height(room.y - 60.0).show(ui, |ui| {
                    self.settings(ui, state, busy);
                    ui.add_space(4.0);
                });
            }
            self.notice(ui);
            close
        });
        // a question above it is closed first
        if r.inner || r.should_close() && self.ask.is_none() {
            self.over = Over::Nothing;
        }
    }

    fn notice(&mut self, ui: &mut egui::Ui) {
        let Some((good, m)) = self.message.clone() else { return };
        ui.horizontal(|ui| {
            if ui.button("×").clicked() {
                self.message = None;
            }
            let c = if good { ui.visuals().text_color() } else { Color32::from_rgb(0xff, 0x80, 0x70) };
            ui.add(egui::Label::new(RichText::new(m).color(c)).wrap());
        });
    }

    fn controls(&mut self, ui: &mut egui::Ui, state: State) {
        ui.add_space(6.0);
        ui.horizontal(|ui| {
            let (idle, on) = (state == State::Idle, state == State::Running);
            let next = self.next();
            // also while it runs, for another system
            if look::tool(ui, look::Icon::Play, "Boot", state != State::Connecting && self.can_boot(), idle).on_hover_text(format!("Start {next}")).clicked() {
                self.start(true);
            }
            if look::tool(ui, look::Icon::Again, "Reset", on, false).clicked() {
                self.look_again();
                // the machine still has the old file open
                if self.replaced && self.running.0 == self.next() {
                    self.start(true);
                } else {
                    self.engine.send(Cmd::Reset);
                }
            }
            if look::tool(ui, look::Icon::Stop, "Stop", on, false).clicked() {
                self.engine.send(Cmd::Stop);
            }
            if idle && !self.card && self.chosen.is_some_and(|i| self.can_go_on(&self.items[i])) && ui.button("Go on").on_hover_text("Without a reset, from where it stopped").clicked() {
                self.start(false);
            }
            // with its card the machine runs without this program
            if idle && self.card && !self.iss && ui.button("Connect only").on_hover_text("To a machine that runs already, without a reset").clicked() {
                self.start(false);
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if look::cog(ui, self.over == Over::Settings).on_hover_text("Settings: disk, system, colour, board").clicked() {
                    self.over = Over::Settings;
                }
                if self.speed().is_some() && self.waits() {
                    ui.weak("idle").on_hover_text("The 6809 waits, for a key for example");
                } else if let Some(now) = self.speed() {
                    let about = if now < self.mhz * 0.95 { "This computer cannot keep up with the clock in the settings, and the system's time falls behind" } else { "The emulator's speed" };
                    ui.colored_label(self.speed_color(ui, now), format!("{now:.1} MHz")).on_hover_text(about);
                }
                if !idle && !self.running.1 {
                    ui.colored_label(AMBER, "not saved").on_hover_text("What the OS writes is lost at Stop. The settings have a switch for this.");
                }
                if !idle && self.replaced {
                    ui.colored_label(AMBER, "the image has changed: Boot again").on_hover_text("Another file is in its place; the machine still runs from the old one");
                }
                if state == State::Connecting {
                    ui.weak("connecting…");
                    ui.spinner();
                }
                ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                    ui.add_space(8.0);
                    let text = match () {
                        _ if idle => next,
                        _ if self.running.0 == next => next,
                        _ => format!("{}     next Boot: {next}", self.running.0),
                    };
                    ui.add(egui::Label::new(RichText::new(text).weak()).truncate());
                });
            });
        });
        ui.add_space(6.0);
    }

    fn screen(&mut self, ui: &mut egui::Ui, state: State) {
        let size = ui.available_size();
        let k = (size.x / SCREEN[0] as f32).min(size.y / SCREEN[1] as f32);
        // whole pixels are sharp, when they waste little
        let px = ui.ctx().pixels_per_point();
        let k = if k * px >= 1.0 && (k * px).fract() < 0.25 { (k * px).floor() / px } else { k };
        let (area, r) = ui.allocate_exact_size(size, egui::Sense::click());
        ui.painter().rect_filled(area, 0.0, Color32::BLACK);
        // keys are the machine's only while nothing is over the terminal
        let free = self.over == Over::Nothing && self.ask.is_none() && self.flash.is_none();
        if free && (r.clicked() || ui.memory(|m| m.focused().is_none())) {
            r.request_focus();
        } else if !free && r.has_focus() {
            r.surrender_focus();
        }
        let filter = egui::EventFilter { tab: true, horizontal_arrows: true, vertical_arrows: true, escape: true };
        ui.memory_mut(|m| m.set_focus_lock_filter(r.id, filter));
        if free && r.has_focus() && state == State::Running {
            for (k, slowly) in ui.input(|i| keys_of(&i.events)) {
                self.engine.send(if slowly { Cmd::Type(k) } else { Cmd::Keys(k) });
            }
        }
        let blink = state == State::Running && ui.input(|i| i.time) % 1.0 < 0.5;
        if state == State::Running {
            ui.ctx().request_repaint_after(Duration::from_millis(250));
        }
        let s = self.engine.shared();
        if self.texture.is_none() || self.texture_of != (s.drawn, blink, self.tube) {
            let image = draw(s.term.screen(), blink, &PHOSPHORS[self.tube]);
            self.texture_of = (s.drawn, blink, self.tube);
            match &mut self.texture {
                Some(x) => x.set(image, egui::TextureOptions::LINEAR),
                x => *x = Some(ui.ctx().load_texture("screen", image, egui::TextureOptions::LINEAR)),
            }
        }
        drop(s);
        if let Some(x) = &self.texture {
            let at = egui::Rect::from_center_size(area.center(), vec2(SCREEN[0] as f32, SCREEN[1] as f32) * k);
            let uv = egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0));
            ui.painter().image(x.id(), at, uv, Color32::WHITE);
        }
        if state == State::Idle && self.running.0.is_empty() {
            let what = if self.can_boot() { format!("Press Boot to start {}.\nThe cog has other disks and systems, and the board.", self.next()) } else { "Choose a disk with the cog, then press Boot.".into() };
            ui.painter().text(area.center(), egui::Align2::CENTER_CENTER, what, egui::FontId::proportional(16.0), PHOSPHORS[self.tube].normal);
        }
    }

    fn files(&mut self, ui: &mut egui::Ui, busy: &[String]) {
        if self.browser.path.is_empty() {
            ui.label("There is no NitrOS-9 image in the list.");
            return;
        }
        let locked = busy.contains(&self.browser.path);
        let mut go = None;
        // where we are, and what goes into it
        ui.horizontal(|ui| {
            ui.weak("NitrOS-9 disk");
            let top = file_name(Path::new(&self.browser.path));
            let last = self.browser.at.len();
            let names = std::iter::once(top.as_str()).chain(self.browser.at.iter().map(|d| d.0.as_str()));
            for (i, name) in names.enumerate() {
                if i > 0 {
                    ui.weak("/");
                }
                if i == last {
                    ui.strong(name);
                } else if ui.link(name).on_hover_text("Go back to this folder").clicked() {
                    go = Some(i);
                }
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui.button("Reload").clicked() {
                    go = Some(last);
                }
                ui.weak(format!("{} KB free", self.browser.free / 1024));
            });
        });
        if locked {
            ui.colored_label(AMBER, "The machine uses this image: stop it to change files here.");
        }
        ui.horizontal_wrapped(|ui| {
            ui.add_enabled_ui(!locked && self.browser.error.is_none(), |ui| {
                if ui.button("Put files into the image…").on_hover_text("Copies files of this computer into the folder shown; or drop them on this window").clicked() {
                    if let Some(p) = rfd::FileDialog::new().pick_files() {
                        self.import(p);
                    }
                }
                if ui.button("New folder…").clicked() {
                    self.ask = Some(Ask::NewDir(String::new()));
                }
            });
            ui.checkbox(&mut self.text_ends, "Convert line ends of texts").on_hover_text("OS-9 ends a line with CR alone. Both ways; programs and other files stay as they are");
        });
        ui.separator();
        if let Some(e) = &self.browser.error {
            ui.label(e);
        }
        // what is done with the files ticked
        let ticked = self.browser.chosen.len();
        let files = self.browser.files.iter().filter(|f| !f.is_dir() && self.browser.chosen.contains(&f.name)).count();
        ui.horizontal(|ui| {
            if ticked == 0 {
                ui.weak(if self.browser.files.is_empty() { "This folder is empty." } else { "These files are inside the image. Tick some to save them on this computer or to delete them. Click a folder to open it." });
                return;
            }
            ui.strong(format!("{ticked} ticked"));
            if ui.add_enabled(files > 0, egui::Button::new("Save on this computer…")).on_disabled_hover_text("Folders cannot be saved, only files").clicked() {
                self.export();
            }
            if ui.add_enabled(!locked, egui::Button::new("Delete…")).clicked() {
                self.ask = Some(Ask::Delete(self.browser.chosen.iter().cloned().collect()));
            }
            if ui.button("Untick all").clicked() {
                self.browser.chosen.clear();
            }
        });
        let mut open = None;
        egui::ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
            for f in &self.browser.files {
                let on = self.browser.chosen.contains(&f.name);
                let mut tick = false;
                ui.horizontal(|ui| {
                    let mut now = on;
                    let r = ui.checkbox(&mut now, "");
                    r.widget_info(|| egui::WidgetInfo::selected(egui::Role::CheckBox, true, now, format!("Tick {}", f.name)));
                    tick |= r.clicked();
                    let size = if f.is_dir() { "folder".into() } else { f.size.to_string() };
                    if look::entry(ui, &f.name, &size, &f.date_text(), f.is_dir(), on).clicked() {
                        if f.is_dir() {
                            open = Some((f.name.clone(), f.fd));
                        } else {
                            tick = true;
                        }
                    }
                });
                if tick && !self.browser.chosen.remove(&f.name) {
                    self.browser.chosen.insert(f.name.clone());
                }
            }
        });
        if let Some(d) = open {
            self.browser.at.push(d);
            self.browser.chosen.clear();
            self.browser.load();
        } else if let Some(n) = go {
            self.browser.at.truncate(n);
            self.browser.load();
        }
    }

    fn dropped(&mut self, ctx: &egui::Context, busy: &[String]) {
        let paths: Vec<PathBuf> = ctx.input(|i| i.raw.dropped_files.iter().map(|f| f.path().to_path_buf()).collect());
        if paths.is_empty() || self.ask.is_some() || self.flash.is_some() || self.nitros9.is_some() {
            return;
        }
        let image = |p: &PathBuf| p.extension().is_some_and(|e| ["img", "dsk", "os9"].iter().any(|x| e.eq_ignore_ascii_case(x)));
        if paths.iter().all(image) {
            self.add(paths);
        } else if self.over == Over::Files && !self.browser.path.is_empty() && self.browser.error.is_none() {
            if busy.contains(&self.browser.path) {
                self.say(Err("The machine uses this image: stop it first.".into()));
            } else {
                self.import(paths);
            }
        }
    }
}

impl eframe::App for App {
    fn ui(&mut self, ui: &mut egui::Ui, _: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        if self.looked.elapsed() > Duration::from_secs(1) {
            self.look_in_folder();
            self.look_again();
        }
        ctx.request_repaint_after(Duration::from_millis(1100));
        let busy = self.busy();
        let (state, error) = {
            let mut s = self.engine.shared();
            (s.state, s.error.take())
        };
        if let Some(e) = error {
            self.say(Err(e));
        }
        let busy = &busy[..];
        self.dropped(&ctx, busy);
        egui::Panel::top("controls").show(ui, |ui| self.controls(ui, state));
        if self.message.is_some() && self.over == Over::Nothing {
            egui::Panel::bottom("message").show(ui, |ui| self.notice(ui));
        }
        egui::CentralPanel::default().show(ui, |ui| {
            self.screen(ui, state);
        });
        self.dialog(&ctx, state, busy);
        self.question(&ctx);
        self.nitros9(&ctx, state);
        if let Some(d) = &mut self.flash {
            // half a design in the flash is of no use: finish first
            if d.busy() && ctx.input(|i| i.viewport().close_requested()) {
                ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            }
            if !d.show(&ctx) {
                self.flash = None;
            }
        }

        if let Some((_, s)) = self.typed.take_if(|t| Instant::now() >= t.0) {
            self.engine.send(Cmd::Type(s.replace("\\r", "\r").into_bytes()));
        }
        if let Some((_, path)) = self.shot.take_if(|s| Instant::now() >= s.0) {
            let done = ctx.clone();
            ctx.send_viewport_cmd(egui::ViewportCommand::Screenshot(egui::ScreenshotCallback::new(move |i| {
                let mut d = format!("P6 {} {} 255\n", i.resolution()[0], i.resolution()[1]).into_bytes();
                d.extend(i.pixels().iter().flat_map(|p| [p.r(), p.g(), p.b()]));
                let _ = std::fs::write(path, d);
                done.send_viewport_cmd(egui::ViewportCommand::Close);
            })));
        }
        if self.shot.is_some() || self.typed.is_some() {
            ctx.request_repaint_after(Duration::from_millis(100));
        }
    }

    fn save(&mut self, storage: &mut dyn eframe::Storage) {
        if self.for_shot {
            return;
        }
        let flag = |b: bool| if b { "1" } else { "0" };
        let images: Vec<String> = self.items.iter().map(|i| format!("{}|{}", flag(i.keep), i.path)).collect();
        storage.set_string("images", images.join("\n"));
        storage.set_string("hidden", self.hidden.iter().cloned().collect::<Vec<_>>().join("\n"));
        let seconds: Vec<String> = self.items.iter().filter_map(|i| Some(format!("{}|{}", i.path, i.second.as_ref()?))).collect();
        storage.set_string("seconds", seconds.join("\n"));
        let systems: Vec<String> = self.items.iter().filter_map(|i| Some(format!("{}|{}", i.word.as_ref()?, i.path))).collect();
        storage.set_string("systems", systems.join("\n"));
        storage.set_string("color", PHOSPHORS[self.tube].key.into());
        storage.set_string("card", flag(self.card).into());
        storage.set_string("word", self.word.into());
        storage.set_string("slow", flag(self.slow).into());
        storage.set_string("emulator", flag(self.iss).into());
        storage.set_string("mhz", self.mhz.to_string());
        storage.set_string("clock", flag(self.clock).into());
        storage.set_string("chosen", self.chosen.map(|i| self.items[i].path.clone()).unwrap_or_default());
    }
}

/// nano6809 [IMAGE] and, mainly for tests, the options below.
fn options() -> Result<Options, String> {
    let mut o = Options { image: None, disk2: None, start: false, discard: false, files: false, settings: false, clock: false, emulator: false, flash: false, nitros9: false, port: None, ice_port: 6820, boot: None, color: None, typed: None, screenshot: None, after: 10.0, folder: None };
    let mut args = std::env::args().skip(1);
    while let Some(a) = args.next() {
        let mut value = || args.next().ok_or(format!("{a} needs a value"));
        match a.as_str() {
            "--start" => o.start = true,
            "--discard" => o.discard = true,
            "--files" => o.files = true,
            "--clock" => o.clock = true,
            "--emulator" => o.emulator = true,
            "--settings" => o.settings = true,
            "--flash" => o.flash = true,
            "--nitros9" => o.nitros9 = true,
            "--disk2" => o.disk2 = Some(value()?),
            "--port" => o.port = Some(value()?),
            "--ice-port" => o.ice_port = value()?.parse().map_err(|_| "--ice-port: a TCP port")?,
            "--boot" => o.boot = Some(value()?),
            "--color" => o.color = Some(value().map(|c| c.to_lowercase()).ok().filter(|c| PHOSPHORS.iter().any(|p| p.key == c)).ok_or("--color: amber, green or white")?),
            "--type" => o.typed = Some(value()?),
            "--screenshot" => o.screenshot = Some(value()?.into()), // PPM, then ends
            "--images" => o.folder = Some(value()?.into()),
            "--after" => o.after = value()?.parse().map_err(|_| "--after: seconds")?,
            _ if a.starts_with("--") => return Err(format!("unknown argument {a}")),
            _ => o.image = Some(a),
        }
    }
    if o.folder.is_none() && o.screenshot.is_none() {
        o.folder = images_folder();
    }
    Ok(o)
}

/// The window's title, and where the settings are kept.
const NAME: &str = "Nano6809";
/// Up to v0.1.4.
const OLD_NAME: &str = "Tang Nano 20K - 6809";

/// The first start under the new name goes on with the old one's settings.
fn keep_settings(old: &Path, new: &Path) {
    let (old, to) = (old.join("app.ron"), new.join("app.ron"));
    if old.is_file() && !to.exists() {
        if let Err(e) = std::fs::create_dir_all(new).and_then(|_| std::fs::copy(&old, &to)) {
            eprintln!("nano6809: the settings of before are not taken over: {e}");
        }
    }
}

fn main() -> eframe::Result {
    // this program again, for nitros9.rs
    if std::env::args().nth(1).as_deref() == Some("--lwasm") {
        nitros9::assembler(std::env::args().skip(2));
    }
    let o = options().unwrap_or_else(|e| {
        eprintln!("nano6809: {e}");
        std::process::exit(2);
    });
    let native = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default().with_inner_size([1100.0, 664.0]).with_min_inner_size([760.0, 440.0]),
        persist_window: o.screenshot.is_none(),
        ..Default::default()
    };
    if let (Some(old), Some(new)) = (eframe::storage_dir(OLD_NAME), eframe::storage_dir(NAME)) {
        keep_settings(&old, &new);
    }
    eframe::run_native(NAME, native, Box::new(|cc| Ok(Box::new(App::new(cc, o)))))
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui_kittest::{kittest::Queryable, Harness};
    use std::io::{Read, Write};
    use std::sync::mpsc::{channel, Receiver, Sender};
    use nano6809::proto::{self, *};
    use nano6809::rbf::blank;

    /// Answers like the board does, and hands on what is typed.
    fn fake_board(hellos: Option<Sender<u8>>) -> (String, Receiver<u8>) {
        let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let name = format!("tcp:{}", l.local_addr().unwrap());
        let (tx, rx) = channel();
        std::thread::spawn(move || {
            for mut s in l.incoming().flatten() {
                let (mut p, mut buf) = (Parser::default(), [0; 1024]);
                while let Ok(n @ 1..) = s.read(&mut buf) {
                    for i in p.feed(&buf[..n]) {
                        let _ = match i {
                            proto::Item::Text(t) => {
                                let sent = t.iter().try_for_each(|b| tx.send(*b)).map_err(|_| std::io::ErrorKind::Other.into());
                                if t.contains(&b'\r') { sent.and_then(|()| s.write_all(b"Time ? ")) } else { sent }
                            }
                            proto::Item::Frame(C_HELLO, d) => s.write_all(&checked_frame(B_HELLO, &[1, 0, 1, 25])).and_then(|()| {
                                let Some(h) = &hellos else { return Ok(()) };
                                let _ = h.send(d[0]);
                                if d[0] & 2 != 0 { s.write_all(b"CamelForth\r\n") } else { Ok(()) }
                            }),
                            proto::Item::Frame(C_BAUD, d) => s.write_all(&checked_frame(B_BAUD, &d[..2])),
                            _ => Ok(()),
                        };
                    }
                }
            }
        });
        (name, rx)
    }

    /// Settings of an earlier start.
    struct Kept(&'static [(&'static str, &'static str)]);
    impl eframe::Storage for Kept {
        fn get_string(&self, key: &str) -> Option<String> {
            self.0.iter().find(|k| k.0 == key).map(|k| k.1.into())
        }
        fn set_string(&mut self, _: &str, _: String) {}
        fn remove_string(&mut self, _: &str) {}
        fn flush(&mut self) {}
    }

    /// Settings that the app saves.
    #[derive(Default)]
    struct Saved(BTreeMap<String, String>);
    impl eframe::Storage for Saved {
        fn get_string(&self, key: &str) -> Option<String> {
            self.0.get(key).cloned()
        }
        fn set_string(&mut self, key: &str, value: String) {
            self.0.insert(key.into(), value);
        }
        fn remove_string(&mut self, key: &str) {
            self.0.remove(key);
        }
        fn flush(&mut self) {}
    }

    /// With the board, and the date and time not filled in.
    fn window(image: &Path, port: Option<String>, files: bool) -> Harness<'static, App> {
        let o = Options { image: Some(image.to_str().unwrap().into()), disk2: None, start: !files, discard: false, files, settings: false, clock: false, emulator: false, flash: false, nitros9: false, port, ice_port: 0, boot: None, color: None, typed: None, screenshot: None, after: 0.0, folder: None };
        static KEPT: Kept = Kept(&[("clock", "0"), ("emulator", "0")]);
        Harness::builder().with_size([1100.0, 640.0]).build_eframe(|cc| {
            cc.storage = Some(&KEPT);
            App::new(cc, o)
        })
    }

    fn temp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("nano6809-{}-{name}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    fn names(p: &Path) -> Vec<String> {
        let v = Volume::open(p.to_str().unwrap()).unwrap();
        v.list(v.root()).unwrap().into_iter().map(|e| e.name).collect()
    }

    #[test]
    fn the_settings_of_the_old_name_are_kept() {
        let d = std::env::temp_dir().join(format!("nano6809-{}-names", std::process::id()));
        let (old, new) = (d.join("old"), d.join("new"));
        keep_settings(&old, &new);
        assert!(!new.exists());
        std::fs::create_dir_all(&old).unwrap();
        std::fs::write(old.join("app.ron"), "1").unwrap();
        keep_settings(&old, &new);
        assert_eq!(std::fs::read(new.join("app.ron")).unwrap(), b"1");
        // only once, and the old ones stay
        std::fs::write(old.join("app.ron"), "2").unwrap();
        keep_settings(&old, &new);
        assert_eq!(std::fs::read(new.join("app.ron")).unwrap(), b"1");
        assert_eq!(std::fs::read(old.join("app.ron")).unwrap(), b"2");
        std::fs::remove_dir_all(d).unwrap();
    }

    #[test]
    fn the_first_start_needs_no_board_and_no_answers() {
        let first = |port: Option<&str>, kept: &'static [(&'static str, &'static str)]| {
            let o = Options { image: None, disk2: None, start: false, discard: false, files: false, settings: false, clock: false, emulator: false, flash: false, nitros9: false, port: port.map(Into::into), ice_port: 0, boot: None, color: None, typed: None, screenshot: None, after: 0.0, folder: None };
            let kept: &'static Kept = Box::leak(Box::new(Kept(kept)));
            let h: Harness<App> = Harness::builder().build_eframe(|cc| {
                cc.storage = Some(kept);
                App::new(cc, o)
            });
            (h.state().iss, h.state().clock)
        };
        assert_eq!(first(None, &[]), (true, true));
        assert_eq!(first(Some("tcp:127.0.0.1:1"), &[]), (false, true));
        // v0.1.4 had only the board
        assert_eq!(first(None, &[("slow", "0"), ("clock", "1")]), (false, true));
        assert_eq!(first(None, &[("slow", "0"), ("clock", "0"), ("emulator", "0")]), (false, false));
        assert_eq!(first(None, &[("slow", "0"), ("emulator", "1")]), (true, true));
    }

    #[test]
    fn the_list_follows_the_folder() {
        let d = temp("folder");
        let (old, dir) = (d.join("old"), d.join("images"));
        for d in [&old, &dir] {
            std::fs::create_dir_all(d).unwrap();
        }
        let named = |h: &Harness<App>| h.state().items.iter().map(|i| i.name()).collect::<Vec<_>>();
        let mut boots = blank(2880, "TEST");
        boots[34 * 36 * 256..][..2].copy_from_slice(b"OS");
        boots[0x17] = 1;
        std::fs::write(dir.join("a.dsk"), &boots).unwrap();
        std::fs::write(dir.join("half.img"), b"not yet").unwrap();
        std::fs::write(dir.join("readme.txt"), b"no").unwrap();
        let options = || Options { image: None, disk2: None, start: false, discard: false, files: false, settings: false, clock: false, emulator: true, flash: false, nitros9: false, port: None, ice_port: 0, boot: None, color: None, typed: None, screenshot: None, after: 0.0, folder: Some(dir.clone()) };
        let o = options();
        let mut h = Harness::builder().with_size([1100.0, 640.0]).build_eframe(|cc| App::new(cc, o));
        h.run_steps(2);
        assert_eq!(named(&h), ["a.dsk"]);
        assert_eq!((h.state().chosen, h.state().items[0].bootable), (Some(0), true), "{}", h.state().items[0].about);
        assert!(h.state().over == Over::Nothing);
        // one more, and the one that was half there
        std::fs::write(dir.join("b.dsk"), &boots).unwrap();
        std::fs::write(dir.join("half.img"), blank(4096, "DATA")).unwrap();
        h.state_mut().look_in_folder();
        assert_eq!(named(&h), ["a.dsk", "b.dsk", "half.img"]);
        assert_eq!(h.state().chosen, Some(0));
        h.state_mut().look_in_folder();
        assert_eq!(h.state().items.len(), 3);
        // FUZIX of the release, with its games
        let mut fuzix = vec![0; 1024];
        fuzix[512..514].copy_from_slice(&[0x31, 0xc6]);
        for n in BUNDLED {
            std::fs::write(dir.join(n), &fuzix).unwrap();
        }
        h.state_mut().look_in_folder();
        let at = |n: &str| h.state().items.iter().find(|i| i.name() == n).unwrap().second.clone();
        assert_eq!((at(BUNDLED[0]), at(BUNDLED[1])), (Some(dir.join(BUNDLED[1]).to_str().unwrap().into()), None));
        for n in BUNDLED {
            std::fs::remove_file(dir.join(n)).unwrap();
        }
        h.state_mut().look_in_folder();
        // one taken off the list stays off, also at the next start; its file stays
        click(&mut h, "Settings");
        assert!(h.query_by_label("Images folder").is_some());
        h.query_all_by_label("×").nth(1).unwrap().click();
        h.run_steps(2);
        h.state_mut().look_in_folder();
        assert_eq!(named(&h), ["a.dsk", "half.img"]);
        assert!(dir.join("b.dsk").is_file());
        let mut saved = Saved::default();
        eframe::App::save(h.state_mut(), &mut saved);
        let saved: &'static Saved = Box::leak(Box::new(saved));
        let next = Harness::builder().build_eframe(|cc| {
            cc.storage = Some(saved);
            App::new(cc, options())
        });
        assert_eq!(named(&next), ["a.dsk", "half.img"]);
        drop(next);
        // until it is added again
        h.state_mut().add(vec![dir.join("b.dsk")]);
        h.state_mut().look_in_folder();
        assert_eq!(named(&h), ["a.dsk", "half.img", "b.dsk"]);
        assert!(h.state().hidden.is_empty());
        h.state_mut().chosen = Some(0);
        std::fs::remove_file(dir.join("a.dsk")).unwrap();
        h.state_mut().look_in_folder();
        h.run_steps(2);
        assert_eq!(named(&h), ["half.img", "b.dsk"]);
        assert_eq!(h.state().chosen, Some(1));
        drop(h);
        // one of the list that was moved there
        let list = format!("0|{}", old.join("b.dsk").display());
        let (items, moved) = restore(&list, "", Some(&old), Some(&dir));
        assert_eq!((items[0].path.as_str(), items[0].keep), (dir.join("b.dsk").to_str().unwrap(), false));
        assert_eq!(moved, ["b.dsk"]);
        std::fs::remove_dir_all(d).unwrap();
    }

    fn click(h: &mut Harness<App>, label: &str) {
        h.get_by_label(label).click();
        h.run_steps(3);
    }

    #[test]
    fn alt_and_function_keys() {
        let key = |key, modifiers| egui::Event::Key { key, physical_key: None, pressed: true, repeat: false, modifiers };
        let text = |t: &str| egui::Event::Text(t.into());
        let sent = |e: &[egui::Event]| keys_of(e).into_iter().flat_map(|k| k.0).collect::<Vec<u8>>();
        let (none, alt) = (egui::Modifiers::NONE, egui::Modifiers::ALT);
        // the character comes as a text too, or not
        assert_eq!(sent(&[key(Key::F, alt), text("f"), key(Key::X, alt), text("x")]), b"\x1bf\x1bx");
        assert_eq!(sent(&[key(Key::F, alt)]), b"\x1bf");
        assert_eq!(sent(&[key(Key::F, alt | egui::Modifiers::SHIFT), text("F")]), b"\x1bF");
        // the Mac's Option key: \u{192} of Option-F, and @ of Option-L in German
        assert_eq!(sent(&[key(Key::F, alt), text("\u{192}")]), b"\x1bf");
        assert_eq!(sent(&[key(Key::L, alt), text("@")]), b"@");
        // without Alt the text alone counts
        assert_eq!(sent(&[key(Key::F, none), text("f")]), b"f");
        let names = [Key::F1, Key::F2, Key::F3, Key::F4, Key::F5, Key::F6, Key::F7, Key::F8, Key::F9, Key::F10, Key::F11, Key::F12];
        for (k, want) in names.iter().zip(["OP", "OQ", "OR", "OS", "[15~", "[17~", "[18~", "[19~", "[20~", "[21~", "[23~", "[24~"]) {
            assert_eq!(sent(&[key(*k, none)]), format!("\x1b{want}").as_bytes());
        }
        for (k, want) in [(Key::Home, "[H"), (Key::End, "[F"), (Key::Insert, "[2~"), (Key::PageUp, "[5~"), (Key::PageDown, "[6~")] {
            assert_eq!(sent(&[key(k, none)]), format!("\x1b{want}").as_bytes());
        }
        assert!(sent(&[key(Key::F13, none)]).is_empty());
        // with Ctrl, Alt and Shift, as xterm has it
        let (ctrl, shift) = (egui::Modifiers::CTRL, egui::Modifiers::SHIFT);
        for (k, m, want) in [(Key::F9, ctrl, "[20;5~"), (Key::F5, alt, "[15;3~"), (Key::F4, shift, "[1;2S"), (Key::F1, ctrl | alt, "[1;7P")] {
            assert_eq!(sent(&[key(k, m)]), format!("\x1b{want}").as_bytes());
        }
        assert_eq!(sent(&[key(Key::C, ctrl)]), b"\x03");
    }

    #[test]
    fn files_go_in_and_out_of_an_image() {
        let d = temp("files");
        let image = d.join("a.dsk");
        std::fs::write(&image, blank(2880, "TEST")).unwrap();
        let mut h = window(&image, None, true);
        h.run_steps(3);

        click(&mut h, "New folder…");
        h.event(egui::Event::Text("SRC".into()));
        h.run_steps(3);
        click(&mut h, "Create");
        assert_eq!(names(&image), ["SRC"]);

        let f = d.join("my text.b09");
        std::fs::write(&f, "one\r\ntwo\n").unwrap();
        h.state_mut().import(vec![f.clone()]);
        h.run_steps(3);
        assert_eq!(names(&image), ["SRC", "my_text.b09"]);
        let v = Volume::open(image.to_str().unwrap()).unwrap();
        assert_eq!(v.read(v.find(v.root(), "my_text.b09").unwrap().unwrap().fd).unwrap(), b"one\rtwo\r");

        // a name that is taken: only after a yes
        std::fs::write(&f, "new").unwrap();
        for (answer, size) in [("Cancel", 8), ("Replace", 3)] {
            h.state_mut().import(vec![f.clone()]);
            h.run_steps(3);
            click(&mut h, answer);
            let v = Volume::open(image.to_str().unwrap()).unwrap();
            assert_eq!(v.find(v.root(), "my_text.b09").unwrap().unwrap().size, size);
        }

        // a folder opens with one click, and the way back is above
        click(&mut h, "SRC");
        assert_eq!(h.state().browser.at.len(), 1);
        click(&mut h, "a.dsk");
        assert!(h.state().browser.at.is_empty());
        // a file is ticked, on its box or its name
        assert!(h.query_by_label("Delete…").is_none(), "nothing is ticked");
        click(&mut h, "Tick SRC");
        assert!(h.state().browser.chosen.contains("SRC") && h.state().browser.at.is_empty());
        click(&mut h, "Untick all");
        click(&mut h, "my_text.b09");
        assert!(h.query_by_label("Save on this computer…").is_some());
        click(&mut h, "Delete…");
        click(&mut h, "Cancel");
        assert_eq!(names(&image).len(), 2);
        click(&mut h, "Delete…");
        click(&mut h, "Delete");
        assert_eq!(names(&image), ["SRC"]);
        assert!(h.state().stale.contains(image.to_str().unwrap()));
        drop(h);
        std::fs::remove_dir_all(d).unwrap();
    }

    #[test]
    fn the_images_beside_the_program_are_found() {
        let d = temp("beside");
        let (old, new) = (d.join("old"), d.join("new"));
        let path = |d: &Path, n: usize| d.join(BUNDLED[n]).to_str().unwrap().to_string();
        let list = |items: &[super::Item]| items.iter().map(|i| (i.path.clone(), i.keep, i.second.clone())).collect::<Vec<_>>();
        for d in [&old, &new] {
            std::fs::create_dir_all(d).unwrap();
            (0..2).for_each(|n| std::fs::write(path(d, n), "x").unwrap());
        }
        let bundled = vec![(path(&new, 0), true, Some(path(&new, 1))), (path(&new, 1), true, None)];
        // the first start
        assert_eq!(list(&restore("", "", Some(&new), None).0), bundled);
        assert!(restore("", "", Some(&d), None).0.is_empty() && restore("", "", None, None).0.is_empty());

        // a file that is there stays in the list, whatever is beside the program
        let images = format!("0|{}\n1|{}", path(&old, 0), path(&old, 1));
        let seconds = format!("{}|{}", path(&old, 0), path(&old, 1));
        let (items, moved) = restore(&images, &seconds, Some(&new), None);
        assert_eq!(list(&items), [(path(&old, 0), false, Some(path(&old, 1))), (path(&old, 1), true, None)]);
        assert!(moved.is_empty());

        // only the games are gone; then both, with the new ones in the list too
        std::fs::remove_file(path(&old, 1)).unwrap();
        let (items, moved) = restore(&images, &seconds, Some(&new), None);
        assert_eq!(list(&items), [(path(&old, 0), false, Some(path(&new, 1))), (path(&new, 1), true, None)]);
        assert_eq!(moved, [BUNDLED[1]]);
        std::fs::remove_file(path(&old, 0)).unwrap();
        let (items, moved) = restore(&format!("{images}\n1|{}", path(&new, 0)), &seconds, Some(&new), None);
        assert_eq!(list(&items), [(path(&new, 0), false, Some(path(&new, 1))), (path(&new, 1), true, None)]);
        assert_eq!(moved, BUNDLED);

        // nothing to take instead: the list says so
        let (items, moved) = restore(&images, &seconds, Some(&d), None);
        assert_eq!(list(&items), [(path(&old, 0), false, Some(path(&old, 1))), (path(&old, 1), true, None)]);
        assert!(moved.is_empty() && items[0].about.starts_with("the file is not there"), "{}", items[0].about);
        std::fs::remove_dir_all(d).unwrap();
    }

    #[test]
    fn a_new_disk_is_the_second_one() {
        let d = temp("second");
        let (image, data, fuzix) = (d.join("a.dsk"), d.join("data.dsk"), d.join("games.img"));
        let mut boots = blank(2880, "TEST");
        boots[34 * 36 * 256..][..2].copy_from_slice(b"OS");
        boots[0x17] = 1;
        std::fs::write(&image, boots).unwrap();
        let mut f = vec![0; 2048];
        f[512..514].copy_from_slice(&[0x31, 0xc6]);
        std::fs::write(&fuzix, f).unwrap();
        let mut h = window(&image, None, true);
        h.state_mut().add(vec![fuzix.clone()]);
        h.state_mut().make_disk(data.clone());
        assert!(names(&data).is_empty());
        h.state_mut().chosen = Some(0);
        h.run_steps(3);
        assert!(h.state().items[0].bootable);
        assert_eq!(h.state().chosen, Some(0), "a disk that does not boot was chosen");
        click(&mut h, "Close");
        click(&mut h, "Settings");
        h.get_by_label("Second disk").click();
        h.run_steps(3);
        assert!(h.query_by_role_and_label(egui::accesskit::Role::Button, "games.img").is_none(), "offered a disk of the other system");
        h.get_by_role_and_label(egui::accesskit::Role::Button, "data.dsk").click();
        h.run_steps(3);
        assert_eq!(h.state().items[0].second.as_deref(), data.to_str());
        h.state_mut().booted = Some((h.state().items[0].path.clone(), h.state().items[0].second.clone(), true));
        h.state_mut().stale.clear();
        assert!(h.state().can_go_on(&h.state().items[0]));
        h.state_mut().booted.as_mut().unwrap().2 = false; // what it wrote is gone
        assert!(!h.state().can_go_on(&h.state().items[0]));
        h.state_mut().booted.as_mut().unwrap().2 = true;
        h.state_mut().stale.insert(data.to_str().unwrap().into());
        assert!(!h.state().can_go_on(&h.state().items[0]));
        std::fs::remove_dir_all(d).unwrap();
    }

    #[test]
    fn keys_reach_the_board_and_its_image_is_locked() {
        let d = temp("keys");
        let image = d.join("a.dsk");
        std::fs::write(&image, blank(2880, "TEST")).unwrap();
        let (port, typed) = fake_board(None);
        let mut h = window(&image, Some(port), false);
        for _ in 0..200 {
            h.run_steps(1);
            if h.state().engine.shared().state == State::Running {
                break;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        assert!(h.state().engine.shared().state == State::Running);
        h.run_steps(3);
        let key = |key, ctrl| egui::Event::Key {
            key,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: if ctrl { egui::Modifiers::CTRL } else { egui::Modifiers::NONE },
        };
        let events = [
            egui::Event::Text("dir".into()),
            key(Key::Enter, false),
            key(Key::Tab, false),
            key(Key::Escape, false),
            key(Key::ArrowUp, false),
            key(Key::S, true),
            key(Key::Q, true),
            key(Key::E, true),
            egui::Event::Copy,
            key(Key::Backspace, false),
            key(Key::F1, false),
            key(Key::F10, false),
            key(Key::Home, false),
            key(Key::PageDown, false),
        ];
        for e in events {
            h.event(e);
            h.run_steps(2);
        }
        let want = b"dir\r\t\x1b\x1b[A\x13\x11\x05\x03\x08\x1bOP\x1b[21~\x1b[H\x1b[6~";
        let got: Vec<u8> = want.iter().map_while(|_| typed.recv_timeout(Duration::from_secs(2)).ok()).collect();
        assert_eq!(got, want);

        h.state_mut().tube = 1;
        h.run_steps(2);
        assert_eq!(h.state().texture_of.2, 1, "the picture kept its colour");

        // the terminal alone, until the cog is pressed
        assert!(h.query_by_label("Terminal colour").is_none());
        click(&mut h, "Settings");
        assert!(h.query_by_label_contains("Stop it to change these").is_some());
        h.event(egui::Event::Text("no".into()));
        h.run_steps(2);
        assert!(typed.recv_timeout(Duration::from_millis(200)).is_err(), "a key went through the dialog");
        click(&mut h, "Look inside…");
        h.run_steps(5);
        h.run_steps(5);
        assert!(h.query_by_label_contains("stop it to change files").is_some());
        click(&mut h, "New folder…");
        assert!(h.state().ask.is_none(), "a change was offered while the machine runs");
        click(&mut h, "Close");
        assert!(h.state().over == Over::Nothing && h.query_by_label("Close").is_none());
        h.event(egui::Event::Text("y".into()));
        h.run_steps(2);
        assert_eq!(typed.recv_timeout(Duration::from_secs(2)), Ok(b'y'));
        click(&mut h, "Stop");
        for _ in 0..100 {
            h.run_steps(1);
            std::thread::sleep(Duration::from_millis(10));
        }
        h.state_mut().over = Over::Files;
        h.run_steps(2);
        assert!(h.query_by_label_contains("stop it to change files").is_none());
        drop(h);
        std::fs::remove_dir_all(d).unwrap();
    }

    #[test]
    fn an_image_with_both_systems_starts_the_chosen_one() {
        let d = temp("both");
        let image = d.join("both.img");
        let mut boots = blank(2880, "TEST");
        boots[34 * 36 * 256..][..2].copy_from_slice(b"OS");
        boots[0x17] = 1;
        // as on a card: OS-9's sectors in the first half of 512 bytes, FUZIX behind
        let mut f = std::fs::File::create(&image).unwrap();
        let mut put = |at: u64, b: &[u8]| {
            use std::io::Seek;
            f.seek(std::io::SeekFrom::Start(at * 512)).unwrap();
            f.write_all(b).unwrap();
        };
        for (i, s) in boots.chunks(256).enumerate() {
            put(0x28000 + i as u64, &[s, s].concat());
        }
        put(0x30000, &[&[0; 510][..], &[0x55, 0xaa]].concat());
        put(0x31001, &[0x31, 0xc6]);
        put(0x32000, &[0; 512]);
        let (port, typed) = fake_board(Some(channel().0));
        let mut h = window(&image, Some(port), true);
        h.run_steps(3);
        assert_eq!((h.state().items[0].systems.as_slice(), h.state().items[0].boot()), (&["NITROS9", "FUZIX"][..], "NITROS9"));
        click(&mut h, "Close");
        let word = |typed: &Receiver<u8>, n| (0..n).map_while(|_| typed.recv_timeout(Duration::from_secs(4)).ok()).collect::<Vec<u8>>();
        click(&mut h, "Settings");
        click(&mut h, "FUZIX");
        click(&mut h, "Close");
        click(&mut h, "Boot");
        assert_eq!(word(&typed, 6), b"FUZIX\r");

        // the other one, from the running machine
        for _ in 0..100 {
            h.run_steps(1);
            if h.state().engine.shared().state == State::Running {
                break;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        click(&mut h, "Settings");
        click(&mut h, "NitrOS-9");
        click(&mut h, "Close");
        assert!(h.query_by_label_contains("next Boot: NitrOS-9").is_some());
        click(&mut h, "Boot");
        assert_eq!(word(&typed, 8), b"NITROS9\r");
        assert!(h.state().over == Over::Nothing);

        // off the list; the file stays
        click(&mut h, "Stop");
        for _ in 0..100 {
            h.run_steps(1);
            if h.state().engine.shared().state == State::Idle {
                break;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        h.state_mut().message = None; // it has a × too
        h.run_steps(3);
        click(&mut h, "Settings");
        click(&mut h, "×");
        assert!(h.state().items.is_empty() && h.state().chosen.is_none() && image.exists());
        drop(h);
        std::fs::remove_dir_all(d).unwrap();
    }

    #[test]
    fn the_terminal_has_the_colour_chosen() {
        let mut t = vt100::Parser::new(25.try_into().unwrap(), 80.try_into().unwrap(), 0);
        t.process(b"A\x1b[1mA\x1b[m\x1b[?25l");
        for p in &PHOSPHORS {
            let image = draw(t.screen(), false, p);
            let px = image.pixels();
            let colors = |col: usize| -> Vec<Color32> { (0..16).flat_map(|y| px[y * SCREEN[0] + col * 9..][..9].to_vec()).filter(|c| *c != Color32::BLACK).collect() };
            assert!(!colors(0).is_empty() && colors(0).iter().all(|c| *c == p.normal), "{}", p.key);
            assert!(!colors(1).is_empty() && colors(1).iter().all(|c| *c == p.bold), "{}", p.key);
        }
        let d = temp("colour");
        let image = d.join("a.dsk");
        std::fs::write(&image, blank(2880, "TEST")).unwrap();
        let mut h = window(&image, None, true);
        h.run_steps(3);
        click(&mut h, "Close");
        click(&mut h, "Settings");
        click(&mut h, "Green");
        assert_eq!(PHOSPHORS[h.state().tube].key, "green");
        drop(h);
        std::fs::remove_dir_all(d).unwrap();
    }

    #[test]
    fn the_sd_card_boots_without_an_image() {
        let d = temp("card");
        let image = d.join("a.dsk");
        std::fs::write(&image, blank(2880, "TEST")).unwrap();
        for (title, want) in [("FUZIX", &b"FUZIX\r"[..]), ("CamelForth only", b"")] {
            let (tx, hellos) = channel();
            let (port, typed) = fake_board(Some(tx));
            let mut h = window(&image, Some(port), true);
            h.run_steps(3);
            click(&mut h, "Close");
            click(&mut h, "Settings");
            click(&mut h, "SD card");
            click(&mut h, title);
            click(&mut h, "Close");
            click(&mut h, "Boot");
            let got: Vec<u8> = (0..8).map_while(|_| typed.recv_timeout(Duration::from_millis(1500)).ok()).collect();
            assert_eq!(got, want);
            h.run_steps(2);
            click(&mut h, "Stop");
            std::thread::sleep(Duration::from_millis(300));
            let flags: Vec<u8> = hellos.try_iter().collect();
            assert!(flags.contains(&6), "no reset: {flags:?}");
            assert!(flags.iter().all(|f| f & 1 == 0), "the disk was taken from the card: {flags:?}");
        }
        std::fs::remove_dir_all(d).unwrap();
    }

    #[test]
    fn the_time_is_filled_in_only_if_wanted() {
        let d = temp("clock");
        let image = d.join("a.dsk");
        std::fs::write(&image, blank(2880, "TEST")).unwrap();
        for wanted in [false, true] {
            let (port, typed) = fake_board(Some(channel().0));
            let mut h = window(&image, Some(port), true);
            h.run_steps(3);
            click(&mut h, "Close");
            click(&mut h, "Settings");
            click(&mut h, "SD card");
            click(&mut h, "CamelForth only");
            assert!(h.query_by_label("Fill in the date and time").is_none(), "there is no question");
            click(&mut h, "NitrOS-9");
            h.state_mut().clock = false;
            if wanted {
                click(&mut h, "Fill in the date and time");
            }
            assert_eq!(h.state().clock, wanted);
            click(&mut h, "Close");
            click(&mut h, "Boot");
            // the fake board asks again after each line: one answer only
            let got: Vec<u8> = std::iter::from_fn(|| typed.recv_timeout(Duration::from_millis(1500)).ok()).collect();
            let got = String::from_utf8(got).unwrap();
            let time = got.strip_prefix("NITROS9\r").unwrap();
            if wanted {
                assert!(chrono::NaiveDateTime::parse_from_str(time, "%Y/%m/%d %H:%M:%S\r").is_ok(), "{time:?}");
            } else {
                assert_eq!(time, "");
            }
        }
        std::fs::remove_dir_all(d).unwrap();
    }

    #[test]
    fn a_file_in_the_place_of_another_is_seen() {
        let d = temp("again");
        let (one, two) = (d.join("one"), d.join("two"));
        let boots = |p: &Path, name: &str| {
            let mut b = blank(2880, name);
            b[34 * 36 * 256..][..2].copy_from_slice(b"OS");
            b[0x17] = 1;
            // a new file, as a build makes it
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(p.with_extension("new"), b).unwrap();
            std::fs::rename(p.with_extension("new"), p).unwrap();
        };
        let (a, b) = (one.join("same.dsk"), two.join("same.dsk"));
        boots(&a, "OLD");
        boots(&b, "OTHER");
        let mut h = window(&a, Some("tcp:127.0.0.1:1".into()), true);
        h.state_mut().iss = true;
        h.state_mut().add(vec![b.clone()]);
        h.run_steps(3);
        click(&mut h, "Close");
        // two of one name: the directory tells which
        click(&mut h, "Settings");
        click(&mut h, "one/same.dsk");
        assert_eq!(h.state().chosen, Some(0));
        assert!(h.state().next().contains("one/same.dsk"));
        click(&mut h, "Close");
        assert!(h.state().items[0].describe().contains("OLD"));
        h.state_mut().items[0].keep = false;
        click(&mut h, "Boot");
        for _ in 0..300 {
            h.run_steps(1);
            if h.state().engine.shared().state == State::Running {
                break;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        h.state_mut().look_again();
        assert!(!h.state().replaced, "nothing has changed");
        boots(&a, "NEW");
        h.state_mut().look_again();
        assert!(h.state().items[0].describe().contains("NEW") && h.state().replaced);
        h.run_steps(2);
        assert!(h.query_by_label("the image has changed: Boot again").is_some());
        click(&mut h, "Reset"); // takes the new one
        assert!(!h.state().replaced && h.state().message.is_none());

        // gone: Boot says so
        h.state_mut().engine.send(Cmd::Stop);
        std::fs::remove_file(&a).unwrap();
        h.state_mut().start(true);
        assert!(h.state().message.as_ref().is_some_and(|m| !m.0 && m.1.contains("not there")));
        drop(h);
        std::fs::remove_dir_all(d).unwrap();
    }

    #[test]
    fn what_the_machine_writes_is_no_news() {
        let d = temp("ours");
        let image = d.join("a.dsk");
        std::fs::write(&image, blank(2880, "TEST")).unwrap();
        let mut h = window(&image, None, true);
        h.run_steps(2);
        let app = h.state_mut();
        app.stale.clear();
        app.engine.shared().path = Some(app.items[0].path.clone());
        for written in ["while it runs", "just before it stops"] {
            let f = std::fs::File::options().write(true).open(&image).unwrap();
            f.set_modified(std::time::SystemTime::now() + Duration::from_secs(written.len() as u64)).unwrap();
            if written.starts_with("just") {
                app.engine.shared().path = None;
            }
            app.look_again();
            assert!(app.stale.is_empty() && !app.replaced, "{written}");
        }
        drop(h);
        std::fs::remove_dir_all(d).unwrap();
    }

    #[test]
    fn without_a_board_the_emulator_runs() {
        let d = temp("emulator");
        let image = d.join("a.dsk");
        let mut boots = blank(2880, "TEST");
        boots[34 * 36 * 256..][..4].copy_from_slice(b"OS\x20\xfe"); // it stays there
        boots[0x17] = 1;
        std::fs::write(&image, &boots).unwrap();
        let mut h = window(&image, Some("tcp:127.0.0.1:1".into()), true);
        h.run_steps(3);
        click(&mut h, "Close");
        click(&mut h, "Settings");
        click(&mut h, "SD card");
        assert!(h.state().card);
        click(&mut h, "Emulator");
        assert!(h.query_by_label("Port").is_none() && h.query_by_label("SD card").is_none(), "the emulator has neither");
        assert!(!h.state().card && h.state().chosen == Some(0) && h.state().can_boot());
        click(&mut h, "Close");
        click(&mut h, "Boot");
        // it types the word at the prompt; there is no system to start
        let mut seen = String::new();
        for _ in 0..500 {
            h.run_steps(1);
            seen = h.state().engine.shared().term.screen().contents();
            if seen.contains("NITROS9") {
                break;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        assert!(seen.contains("CamelForth") && seen.contains("NITROS9"), "{seen:?} {:?}", h.state().engine.shared().error);
        // what it reaches is shown, and follows the clock
        let reaches = |h: &mut Harness<App>, mhz: f32| {
            for _ in 0..300 {
                h.run_steps(1);
                if h.state().speed().is_some_and(|n| (n / mhz - 1.0).abs() < 0.1) {
                    return;
                }
                std::thread::sleep(Duration::from_millis(10));
            }
            panic!("{:?} for {mhz} MHz", h.state().speed());
        };
        reaches(&mut h, iss::BOARD_MHZ);
        h.state_mut().mhz = 2.0;
        h.state_mut().engine.send(Cmd::Clock(2.0));
        reaches(&mut h, 2.0);
        click(&mut h, "Settings");
        assert!(h.query_by_label_contains("runs at").is_some());
        assert!(h.query_by_label_contains("Slower than the real board").is_some());
        h.state_mut().mhz = 100.0;
        h.run_steps(2);
        assert!(h.query_by_label_contains("Faster than the real board").is_some());
        click(&mut h, "Real board speed");
        h.run_steps(2);
        assert!(h.query_by_label_contains("The speed of the real board").is_some());
        assert_eq!(h.state().mhz, iss::BOARD_MHZ);
        click(&mut h, "Close");
        // one that only waits, CWAI in a loop: a speed is shown at the board's clock alone
        click(&mut h, "Stop");
        boots[34 * 36 * 256..][..6].copy_from_slice(b"OS\x3c\xff\x20\xfc");
        std::fs::write(&image, &boots).unwrap();
        click(&mut h, "Boot");
        let until = |h: &mut Harness<App>, what: &str, f: &dyn Fn(&Harness<App>) -> bool| {
            for _ in 0..500 {
                h.run_steps(1);
                if f(h) {
                    return;
                }
                std::thread::sleep(Duration::from_millis(10));
            }
            panic!("{what}: {}", h.state().engine.shared().term.screen().contents());
        };
        until(&mut h, "waits", &|h| h.state().engine.shared().waits);
        h.run_steps(2);
        assert!(h.query_by_label("idle").is_none() && h.query_by_label_contains(" MHz").is_some());
        h.state_mut().mhz = 100.0;
        h.state_mut().engine.send(Cmd::Clock(100.0));
        until(&mut h, "idle", &|h| h.query_by_label("idle").is_some());
        assert!(h.query_by_label_contains(" MHz").is_none());
        click(&mut h, "Stop");
        until(&mut h, "stops", &|h| h.query_by_label("idle").is_none());
        drop(h);
        std::fs::remove_dir_all(d).unwrap();
    }

    /// Without the kit it only fails, and says so: see nitros9.rs for TN20K_KIT.
    #[test]
    fn a_nitros9_disk_is_made_and_starts() {
        let d = temp("nitros9");
        let mut h = window(&d.join("none.dsk"), Some("tcp:127.0.0.1:1".into()), true);
        h.run_steps(3);
        click(&mut h, "Close");
        click(&mut h, "Settings");
        click(&mut h, "Make a NitrOS-9 disk…");
        assert!(h.query_by_label("Add an image…").is_none(), "the settings are still there");
        click(&mut h, "Emulator");
        assert!(h.state().iss);
        let (ctx, to) = (h.ctx.clone(), d.join("made.dsk"));
        let end = |h: &mut Harness<App>, kit: String| {
            h.state_mut().nitros9.as_mut().unwrap().run(&ctx, kit, nitros9::tests::command, to.clone());
            for _ in 0..3000 {
                h.run_steps(1);
                if h.state().nitros9.as_ref().is_none_or(|d| !d.busy()) {
                    break;
                }
                std::thread::sleep(Duration::from_millis(10));
            }
            h.run_steps(2);
        };
        end(&mut h, "file:///there/is/no/such/kit".into());
        assert!(h.query_by_label_contains("The download failed").is_some() && !to.exists());
        if let Ok(kit) = std::env::var("TN20K_KIT") {
            end(&mut h, if kit == "https" { nitros9::KIT.into() } else { kit });
            let a = h.state();
            assert!(a.nitros9.is_none() && a.over == Over::Nothing);
            assert_eq!(a.chosen.map(|i| a.items[i].path.clone()).as_deref(), to.to_str());
            let mut seen = String::new();
            for _ in 0..1500 {
                h.run_steps(1);
                seen = h.state().engine.shared().term.screen().contents();
                if seen.contains("Time ?") {
                    break;
                }
                std::thread::sleep(Duration::from_millis(10));
            }
            assert!(seen.contains("Level 2") && seen.contains("Time ?"), "{seen}");
            click(&mut h, "Stop");
        } else {
            click(&mut h, "Cancel");
            assert!(h.state().nitros9.is_none());
        }
        drop(h);
        std::fs::remove_dir_all(d).unwrap();
    }

    #[test]
    fn the_flash_is_saved_before_it_is_written() {
        static LOG: std::sync::Mutex<Vec<String>> = std::sync::Mutex::new(Vec::new());
        let d = temp("flash");
        let image = d.join("a.dsk");
        std::fs::write(&image, blank(2880, "TEST")).unwrap();
        let mut h = window(&image, None, true);
        h.state_mut().board = flashui::Board {
            write: |b, p| {
                p("Writing", 0.5);
                LOG.lock().unwrap().push(format!("write {}", b.len()));
                Ok(())
            },
            save: |p| {
                p("Reading", 0.5);
                LOG.lock().unwrap().push("save".into());
                Ok(b"old".to_vec())
            },
        };
        h.run_steps(3);
        click(&mut h, "Close");
        click(&mut h, "Settings");
        click(&mut h, "Write the board's flash…");
        let (bits, old) = (d.join("new.bin"), d.join("old.bin"));
        std::fs::write(&bits, [0xff, 0xff, 0xa5, 0xc3, 0]).unwrap();
        h.state_mut().flash.as_mut().unwrap().file = Some(bits.clone());
        h.run_steps(3);
        click(&mut h, "Write to the board"); // no place for the old contents yet
        assert!(!h.state().flash.as_ref().unwrap().busy());

        let wait = |h: &mut Harness<App>| {
            for _ in 0..200 {
                h.run_steps(1);
                if !h.state().flash.as_ref().unwrap().busy() {
                    break;
                }
                std::thread::sleep(Duration::from_millis(5));
            }
            h.run_steps(2);
        };
        h.state_mut().flash.as_mut().unwrap().backup = Some(old.clone());
        h.run_steps(3);
        click(&mut h, "Write to the board");
        wait(&mut h);
        assert!(h.query_by_label_contains("Done.").is_some());
        assert_eq!(*LOG.lock().unwrap(), ["save", "write 5"]);
        assert_eq!(std::fs::read(&old).unwrap(), b"old");

        // a file that is no bitstream: the board is not touched
        std::fs::write(&bits, "hello").unwrap();
        click(&mut h, "Write to the board");
        wait(&mut h);
        assert!(h.query_by_label_contains("no Gowin bitstream").is_some());
        assert_eq!(LOG.lock().unwrap().len(), 2);
        h.get_all_by_label("Close").last().unwrap().click(); // the settings below have one too
        h.run_steps(3);
        assert!(h.state().flash.is_none());
        drop(h);
        std::fs::remove_dir_all(d).unwrap();
    }
}
