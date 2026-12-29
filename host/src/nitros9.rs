//! A NitrOS-9 Level 2 disk for this machine, made on the user's computer:
//! NitrOS-9 has no clear licence for us to pass it on, so its source and
//! BASIC09 come from the NitrOS-9 kit on GitHub and are assembled here, by
//! LWTOOLS' assembler (lwasm/). The same as rs6809's
//! scripts/build-level2-disk.py --tools, without Microware's C compiler, and
//! with the ku compiler and TurboKu, which come with this program.
use eframe::egui::{self, vec2};
use sha2::{Digest, Sha256};
use std::ffi::CString;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use nano6809::rbf::{to_os9_text, Volume, FILE_ATTR, PROGRAM_ATTR};

pub const KIT: &str = "https://raw.githubusercontent.com/kyo-ta04/nitros9-basic09-starter-kit/bf60370cfa180636cde3ee305d089d94872de82a";
const KIT_PAGE: &str = "github.com/kyo-ta04/nitros9-basic09-starter-kit";
/// Below KIT: NitrOS-9's source, and the disk with BASIC09.
const TREE: &str = "nitros9-mc09-build";
const BASIC09: (&str, &str) = ("nitros9-runtime/NOS9_mc09_basic09.dsk", "35dc52eca07c125c0703e9d706d97a3f6d371137e89d81c34ba2102dba5ef74d");
/// SHA-256 and path of each file of the source that is needed.
const SOURCES: &str = include_str!("../nitros9/sources.txt");
/// What this machine needs changed in them.
const PATCH: &str = include_str!("../nitros9/level2.patch");
const COPY_MEMORY: &str = include_str!("../nitros9/fcpymem_compat.asm");
const TURBOKU: &[u8] = include_bytes!("../nitros9/turboku.dsk");
/// The second disk begins behind so many sectors.
const SECTORS: usize = 4096;
const STARTUP: &str = "setime </term\necho TurboKu: tku    BASIC09: basic09    games: reversi, chip8\n";

/// Name, source, and its settings.
type Module = (&'static str, &'static str, &'static [&'static str]);
const TRACK: [&str; 3] = ["rel", "boot", "krn"];
const BOOT_FILE: [&str; 15] = ["krnp2", "ioman", "init", "rbf", "sd", "dd", "d1", "scf", "acia", "term", "pipeman", "piper", "pipe", "clock", "clock2"];
#[rustfmt::skip]
const MODULES: &[Module] = &[
    ("rel", "level1/coco1/modules/rel.asm", &["Width=80"]),
    ("boot", "level1/coco1/modules/boot_sdc.asm", &["COCOSDC=1", "ITTYP=128"]),
    ("krn", "level2/modules/kernel/mc09krn.asm", &[]),
    ("krnp2", "level2/modules/kernel/krnp2.asm", &[]),
    ("ioman", "level1/modules/ioman.asm", &[]),
    ("init", "level1/modules/init.asm", &[]),
    ("sysgo", "level1/modules/sysgo.asm", &["DD=1"]),
    ("rbf", "level2/modules/rbf.asm", &[]),
    ("scf", "level1/modules/scf.asm", &[]),
    ("acia", "level1/modules/mc6850.asm", &[]),
    ("term", "level1/modules/term_mc6850.asm", &["Pauses=0"]),
    ("sd", "level1/mc09/modules/mc09sdc.asm", &[]),
    ("dd", "level1/mc09/modules/mc09sdcdesc.asm", &["DNum=0", "SDOFFSET=0x0280", "DD=1", "Cyls=80", "Sides=2", "SectTrk=18", "SectTrk0=18"]),
    ("d1", "level1/mc09/modules/mc09sdcdesc.asm", &["DNum=1", "SDOFFSET=0x0290", "Cyls=80", "Sides=2", "SectTrk=18", "SectTrk0=18"]),
    ("pipeman", "level1/modules/pipeman.asm", &[]),
    ("piper", "level1/modules/piper.asm", &[]),
    ("pipe", "level1/modules/pipe.asm", &[]),
    ("clock2", "level1/modules/clock2_soft.asm", &[]),
    ("clock", "level2/mc09l2/modules/mc09clock.asm", &["MainsFrq=50", "RTCSoft=1"]),
    ("shell", "level1/cmds/shell_21.asm", &[]),
    ("echo", "level1/cmds/echo.asm", &[]),
    ("mfree", "level2/cmds/mfree.asm", &[]),
    ("del", "level1/cmds/del.asm", &[]),
    ("attr", "level1/cmds/attr.asm", &[]),
    ("build", "level1/cmds/build.asm", &[]),
    ("cmp", "level1/cmds/cmp.asm", &[]),
    ("copy", "level1/cmds/copy.asm", &[]),
    ("date", "level1/cmds/date.asm", &[]),
    ("deldir", "level1/cmds/deldir.asm", &[]),
    ("dir", "level1/cmds/dir.asm", &[]),
    ("display", "level1/cmds/display.asm", &[]),
    ("dump", "level1/cmds/dump.asm", &[]),
    ("edit", "level1/cmds/edit.asm", &[]),
    ("free", "level1/cmds/free.asm", &[]),
    ("ident", "level1/cmds/ident.asm", &[]),
    ("list", "level1/cmds/list.asm", &[]),
    ("load", "level1/cmds/load.asm", &[]),
    ("makdir", "level1/cmds/makdir.asm", &[]),
    ("merge", "level1/cmds/merge.asm", &[]),
    ("rename", "level1/cmds/rename.asm", &[]),
    ("setime", "level1/cmds/setime.asm", &[]),
    ("sleep", "level1/cmds/sleep.asm", &[]),
    ("tee", "level1/cmds/tee.asm", &[]),
    ("touch", "level1/cmds/touch.asm", &[]),
    ("unlink", "level1/cmds/unlink.asm", &[]),
    ("xmode", "level1/cmds/xmode.asm", &[]),
    ("tmode", "level1/cmds/xmode.asm", &["TMODE=1"]),
];

extern "C" {
    fn lwasm_main(argc: i32, argv: *mut *mut std::ffi::c_char) -> i32;
}

/// This program as the assembler, in a process of its own: it ends the
/// program at an error, and keeps what it knows of a file.
pub fn assembler(args: impl Iterator<Item = String>) -> ! {
    let args: Vec<CString> = ["lwasm".to_string()].into_iter().chain(args).filter_map(|a| CString::new(a).ok()).collect();
    let mut argv: Vec<_> = args.iter().map(|a| a.as_ptr().cast_mut()).chain([std::ptr::null_mut()]).collect();
    // SAFETY: a C main with its arguments, which live until the process ends
    std::process::exit(unsafe { lwasm_main(args.len() as i32, argv.as_mut_ptr()) })
}

fn assembler_command() -> std::io::Result<Command> {
    let mut c = Command::new(std::env::current_exe()?);
    c.arg("--lwasm");
    Ok(c)
}

/// How far the work is; `stop` is set when nobody waits for it any more.
#[derive(Default)]
struct Work {
    what: String,
    part: f32,
    stop: bool,
    end: Option<Result<Vec<u8>, String>>,
}

type Shared = Arc<Mutex<Work>>;

fn lock(w: &Shared) -> std::sync::MutexGuard<'_, Work> {
    w.lock().unwrap_or_else(|e| e.into_inner())
}

/// Without a console window of its own.
fn quiet(c: &mut Command) -> &mut Command {
    #[cfg(windows)]
    std::os::windows::process::CommandExt::creation_flags(c, 0x0800_0000);
    c
}

/// Its error output, if it failed.
fn wait(mut c: Child, log: &Path, look: &mut dyn FnMut() -> Result<(), String>) -> Result<(), String> {
    loop {
        if let Err(e) = look() {
            let _ = c.kill();
            let _ = c.wait();
            return Err(e);
        }
        if let Some(s) = c.try_wait().map_err(|e| e.to_string())? {
            let said = || String::from_utf8_lossy(&std::fs::read(log).unwrap_or_default()).lines().take(3).collect::<Vec<_>>().join(" ");
            return if s.success() { Ok(()) } else { Err(said()) };
        }
        std::thread::sleep(Duration::from_millis(5));
    }
}

fn sources() -> impl Iterator<Item = (&'static str, &'static str)> {
    SOURCES.lines().filter_map(|l| l.split_once(' '))
}

/// The files at `kit`, checked, below `dir`.
fn download(kit: &str, dir: &Path, look: &mut dyn FnMut(&str, f32) -> Result<(), String>) -> Result<(), String> {
    let all: Vec<(String, &str)> = sources().map(|(sum, p)| (format!("{TREE}/{p}"), sum)).chain([(BASIC09.0.into(), BASIC09.1)]).collect();
    // what to get goes to its input, as a command line may be too short; the
    // system's curl, so that its proxy and certificates count
    let list: String = all.iter().map(|(p, _)| format!("url = \"{kit}/{p}\"\noutput = \"{p}\"\n")).collect();
    let log = dir.join("log");
    let err = std::fs::File::create(&log).map_err(|e| e.to_string())?;
    let mut c = Command::new("curl");
    c.args(["--fail", "--silent", "--show-error", "--location", "--parallel", "--create-dirs", "--retry", "2", "--connect-timeout", "20", "--max-time", "300", "--config", "-"]);
    let mut c = quiet(&mut c).current_dir(dir).stdin(Stdio::piped()).stdout(Stdio::null()).stderr(err).spawn().map_err(|e| format!("curl, which gets the files, did not start: {e}"))?;
    let _ = c.stdin.take().unwrap().write_all(list.as_bytes());
    let mut seen = 0;
    let r = wait(c, &log, &mut || {
        seen += all[seen..].iter().take_while(|(p, _)| dir.join(p).exists()).count();
        look("Downloading NitrOS-9's source and BASIC09", seen as f32 / all.len() as f32)
    });
    r.map_err(|e| format!("The download failed. {e}"))?;
    for (p, sum) in &all {
        let data = std::fs::read(dir.join(p)).map_err(|e| format!("The download failed. {p}: {e}"))?;
        let is: String = Sha256::digest(&data).iter().map(|b| format!("{b:02x}")).collect();
        if is != *sum {
            return Err(format!("{p} is not the file expected; nothing was made."));
        }
    }
    Ok(())
}

/// PATCH's changes of one file: `diff -U0`, and only for the very same file.
fn patched(path: &str, text: &str) -> Result<String, String> {
    let bad = || format!("{path}: the change does not fit");
    let mut out = Vec::new();
    let mut old = text.lines();
    let mut at = 0; // lines of `old` taken
    let hunks = PATCH.lines().skip_while(|l| l.strip_prefix("+++ ") != Some(path)).skip(1).take_while(|l| !l.starts_with("+++ "));
    for l in hunks {
        if let Some(h) = l.strip_prefix("@@ -") {
            let mut n = h.split(' ').next().unwrap_or_default().split(',').map(|n| n.parse::<usize>());
            let (Some(Ok(from)), len) = (n.next(), n.next()) else { return Err(bad()) };
            // with no lines to take away it names the one before
            let before = if matches!(len, Some(Ok(0))) { from } else { from - 1 };
            while at < before {
                out.push(old.next().ok_or_else(bad)?);
                at += 1;
            }
        } else if let Some(l) = l.strip_prefix('-') {
            if old.next() != Some(l) {
                return Err(bad());
            }
            at += 1;
        } else if let Some(l) = l.strip_prefix('+') {
            out.push(l);
        }
    }
    out.extend(old);
    Ok(out.join("\n") + "\n")
}

/// All modules, from the files below `dir`.
fn assemble(dir: &Path, command: fn() -> std::io::Result<Command>, look: &mut dyn FnMut(&str, f32) -> Result<(), String>) -> Result<Vec<Vec<u8>>, String> {
    let text = |e: std::io::Error| e.to_string();
    let (tree, work) = (dir.join(TREE), dir.join("work"));
    std::fs::create_dir_all(&work).map_err(text)?;
    let put = |name: &str, s: &str| std::fs::write(work.join(name), s).map_err(text);
    let get = |p: &str| Ok::<_, String>(String::from_utf8_lossy(&std::fs::read(tree.join(p)).map_err(|e| format!("{p}: {e}"))?).into_owned());
    // found there before the original ones
    put("defsfile", "Level equ 2\n use os9.d\n use scf.d\n use rbf.d\n use mc09.d\n")?;
    put("fcpymem_compat.asm", &COPY_MEMORY.replace("\r\n", "\n"))?;
    for p in PATCH.lines().filter_map(|l| l.strip_prefix("+++ ")) {
        put(p.rsplit('/').next().unwrap(), &patched(p, &get(p)?)?)?;
    }
    let mut made = Vec::new();
    for (n, (name, source, settings)) in MODULES.iter().enumerate() {
        look(&format!("Assembling {name}"), n as f32 / MODULES.len() as f32)?;
        // not in its own directory: Level 1's defsfile is there
        let main = format!("source-{name}.asm");
        put(&main, &patched(source, &get(source)?)?)?;
        let log = work.join("log");
        let err = std::fs::File::create(&log).map_err(text)?;
        let mut c = command().map_err(text)?;
        c.args(["--6809", "--format=os9", "--no-warn=ifp1"]);
        c.arg("--pragma=pcaspcr,nosymbolcase,condundefzero,undefextern,dollarnotlocal,noforwardrefmax");
        c.args(["-Dmc09=1", "-DNOS9VER=3", "-DNOS9MAJ=3", "-DNOS9MIN=0", "-I."]);
        for i in ["defs", "level2/modules/kernel", "level1/modules/kernel", "level2/modules", "level1/modules", "level1/mc09/modules"] {
            c.arg(format!("-I../{TREE}/{i}"));
        }
        c.args(settings.iter().map(|s| format!("-D{s}"))).arg(format!("-o{name}")).arg(&main);
        let c = quiet(&mut c).current_dir(&work).stdin(Stdio::null()).stdout(Stdio::null()).stderr(err).spawn().map_err(text)?;
        wait(c, &log, &mut || look(&format!("Assembling {name}"), n as f32 / MODULES.len() as f32)).map_err(|e| format!("{name}: {e}"))?;
        made.push(std::fs::read(work.join(name)).map_err(|e| format!("{name}: {e}"))?);
    }
    Ok(made)
}

/// The disk of the modules, BASIC09 from the kit's disk, and TurboKu.
fn disk(made: &[Vec<u8>], basic09: Vec<u8>, date: [u8; 5]) -> std::io::Result<Vec<u8>> {
    let module = |n: &str| &made[MODULES.iter().position(|m| m.0 == n).unwrap()];
    let join = |names: &[&str]| names.iter().flat_map(|n| module(n)).copied().collect::<Vec<u8>>();
    let bad = |s: &str| std::io::Error::new(std::io::ErrorKind::InvalidData, s.to_string());
    let track = join(&TRACK);
    // the kernel must begin at $F000
    if (module("rel").len(), module("boot").len(), track.len()) != (0x130, 0x1d0, 0x1200) {
        return Err(bad("the boot track has not the size it must have"));
    }
    let mut v = Volume::blank(SECTORS, "NitrOS-9 Level 2");
    v.make_bootable(&track, &join(&BOOT_FILE), date)?;
    let root = v.root();
    let cmds = v.make_dir(root, "CMDS", date)?;
    v.add(root, "sysgo", module("sysgo"), PROGRAM_ATTR, date)?;
    for m in MODULES.iter().map(|m| m.0).filter(|m| *m != "sysgo" && !TRACK.contains(m) && !BOOT_FILE.contains(m)) {
        v.add(cmds, m, module(m), PROGRAM_ATTR, date)?;
    }
    let kit = Volume::from_bytes(basic09)?;
    let from = kit.find(kit.root(), "CMDS")?.ok_or_else(|| bad("the kit's disk has no CMDS"))?.fd;
    for m in ["basic09", "runb", "inkey", "syscall"] {
        let e = kit.find(from, m)?.ok_or_else(|| bad("the kit's disk has no BASIC09"))?;
        v.add(cmds, m, &kit.read(e.fd)?, PROGRAM_ATTR, date)?;
    }
    v.copy_all(&Volume::from_bytes(TURBOKU.to_vec())?, date)?;
    v.add(root, "startup", &to_os9_text(STARTUP.as_bytes()), FILE_ATTR, date)?;
    Ok(v.bytes().to_vec())
}

/// All of it, in a directory of its own that is gone afterwards.
fn make(kit: &str, command: fn() -> std::io::Result<Command>, date: [u8; 5], look: &mut dyn FnMut(&str, f32) -> Result<(), String>) -> Result<Vec<u8>, String> {
    static NEXT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    let n = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!("nano6809-nitros9-{}-{n}", std::process::id()));
    std::fs::create_dir(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    let r = download(kit, &dir, look).and_then(|()| {
        let made = assemble(&dir, command, look)?;
        let basic09 = std::fs::read(dir.join(BASIC09.0)).map_err(|e| e.to_string())?;
        disk(&made, basic09, date).map_err(|e| e.to_string())
    });
    let _ = std::fs::remove_dir_all(&dir);
    r
}

pub enum Done {
    Closed,
    /// Write this disk there and start it.
    Made(PathBuf, Vec<u8>),
}

/// The window's dialog.
#[derive(Default)]
pub struct Dialog {
    work: Option<(PathBuf, Shared)>,
    error: Option<String>,
}

impl Drop for Dialog {
    fn drop(&mut self) {
        if let Some((_, w)) = &self.work {
            lock(w).stop = true;
        }
    }
}

impl Dialog {
    #[cfg(test)]
    pub fn busy(&self) -> bool {
        self.work.is_some()
    }

    pub fn fail(&mut self, e: String) {
        self.error = Some(e);
    }

    pub fn run(&mut self, ctx: &egui::Context, kit: String, command: fn() -> std::io::Result<Command>, to: PathBuf) {
        let (work, ctx) = (Shared::default(), ctx.clone());
        self.error = None;
        self.work = Some((to, work.clone()));
        std::thread::spawn(move || {
            let r = make(&kit, command, crate::now(), &mut |what, part| {
                let mut w = lock(&work);
                if w.stop {
                    return Err("stopped".into());
                }
                if w.what != what || w.part != part {
                    (w.what, w.part) = (what.into(), part);
                    ctx.request_repaint();
                }
                Ok(())
            });
            lock(&work).end = Some(r);
            ctx.request_repaint();
        });
    }

    /// iss: the emulator is to run it. idle: no machine runs.
    pub fn show(&mut self, ctx: &egui::Context, iss: &mut bool, idle: bool, place: impl Fn() -> rfd::FileDialog) -> Option<Done> {
        if let Some(end) = self.work.as_ref().and_then(|(_, w)| lock(w).end.take()) {
            let (to, _) = self.work.take().unwrap();
            match end {
                Ok(d) => return Some(Done::Made(to, d)),
                Err(e) => self.error = Some(e),
            }
        }
        let mut close = false;
        let r = egui::Modal::new(egui::Id::unique("nitros9")).show(ctx, |ui| {
            ui.set_width(540.0);
            ui.heading("Make a NitrOS-9 disk");
            ui.separator();
            ui.label("NitrOS-9 Level 2 with BASIC09, the ku compiler, its editor TurboKu, and two games.");
            ui.add_space(4.0);
            crate::look::section(ui, "Where it comes from", |ui| {
                ui.label("NitrOS-9 and BASIC09 are not part of this program. It downloads their files (2.3 MB) from the NitrOS-9 BASIC09 starter kit and assembles NitrOS-9 on this computer:");
                ui.monospace(KIT_PAGE);
                ui.add_space(4.0);
                ui.label("The NitrOS-9 project names the GPL version 2 as its licence. It continues Microware's OS-9. BASIC09 says:");
                ui.monospace("COPYRIGHT 1980 BY MOTOROLA INC. AND MICROWARE SYSTEMS CORP.\nREPRODUCED UNDER LICENSE TO TANDY CORP. ALL RIGHTS RESERVED.");
                ui.label("We found no permission to pass BASIC09 on: do not give the disk to others.");
            });
            crate::look::section(ui, "Run it on", |ui| {
                ui.add_enabled_ui(self.work.is_none() && idle, |ui| {
                    if let Some(n) = crate::look::segments(ui, &[("Board", true, !*iss), ("Emulator", true, *iss)]) {
                        *iss = n == 1;
                    }
                });
            });
            ui.add_space(6.0);
            if let Some((_, w)) = &self.work {
                let w = lock(w);
                ui.add(egui::ProgressBar::new(w.part).text(w.what.clone()));
            } else if let Some(e) = &self.error {
                ui.colored_label(egui::Color32::from_rgb(0xff, 0x80, 0x70), e);
            } else if !idle {
                ui.colored_label(crate::AMBER, "The machine is running. Stop it first.");
            }
            ui.horizontal(|ui| {
                let make = egui::Button::new("Download, make and boot…").min_size(vec2(0.0, 32.0));
                if ui.add_enabled(self.work.is_none() && idle, make).on_hover_text("Asks where to save the disk").clicked() {
                    if let Some(to) = place().set_file_name("nitros9-level2.dsk").save_file() {
                        self.run(ui.ctx(), KIT.into(), assembler_command, to);
                    }
                }
                close = ui.add(egui::Button::new("Cancel").min_size(vec2(0.0, 32.0))).clicked();
            });
        });
        // a click beside it does not end the work
        (close || r.should_close() && self.work.is_none()).then_some(Done::Closed)
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::iss::tests::wait;

    /// What rs6809's scripts/build-level2-disk.py --tools makes of the same
    /// sources, one module after the other; without sysgo, which has the time
    /// when it was made.
    const MODULES_SUM: &str = "ca90f3c2ac5c9e8ef0ef80f263c332d46ce75fdf15726732f2db83837f00da6d";

    /// The test program again, as the assembler: with ARGS it is no test.
    #[test]
    fn as_the_assembler() {
        if std::env::var_os("TN20K_AS_LWASM").is_some() {
            assembler(std::env::args().skip_while(|a| a != "--").skip(1));
        }
    }

    pub(crate) fn command() -> std::io::Result<Command> {
        // the test program takes what is behind -- for names of tests, too
        let mut c = Command::new(std::env::current_exe()?);
        c.env("TN20K_AS_LWASM", "1").args(["--exact", "nitros9::tests::as_the_assembler", "--nocapture", "--"]);
        Ok(c)
    }

    fn temp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("nano6809-nitros9-test-{}-{name}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn the_assembler_is_in_the_program() {
        let d = temp("asm");
        std::fs::write(d.join("a.asm"), " org 0\n ldd #$1234\n rts\n").unwrap();
        std::fs::write(d.join("bad.asm"), " nonsense\n").unwrap();
        let run = |f: &str| command().unwrap().current_dir(&d).args(["--6809", "--format=raw", "-oout", f]).output().unwrap();
        let o = run("a.asm");
        assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
        assert_eq!(std::fs::read(d.join("out")).unwrap(), [0xcc, 0x12, 0x34, 0x39]);
        assert!(!run("bad.asm").status.success());
        std::fs::remove_dir_all(d).unwrap();
    }

    #[test]
    fn a_change_fits_only_its_file() {
        let p = "level1/modules/kernel/fnproc.asm";
        let line = "                    bra       KrnJoin2  ; go switch GIME over to new process & run";
        let text = format!("{}{line}\nend\n", "x\n".repeat(143));
        let new = patched(p, &text).unwrap();
        assert_eq!(new.lines().count(), 145);
        assert!(new.lines().nth(143).unwrap().contains("lbra      KrnJoin2") && new.ends_with("\nend\n"));
        assert!(patched(p, &format!("x\n{text}")).is_err());
        assert_eq!(patched("level1/cmds/dir.asm", "a\r\nb\n").unwrap(), "a\nb\n");
        assert!(PATCH.lines().filter_map(|l| l.strip_prefix("+++ ")).all(|p| sources().any(|s| s.1 == p)));
        assert!(MODULES.iter().all(|m| sources().any(|s| s.1 == m.1)));
    }

    #[test]
    fn a_wrong_file_or_none_makes_no_disk() {
        let d = temp("wrong");
        let kit = format!("file://{}{}", if cfg!(windows) { "/" } else { "" }, d.to_str().unwrap().replace('\\', "/"));
        let make = || make(&kit, command, [126, 12, 29, 0, 0], &mut |_, _| Ok(())).unwrap_err();
        let e = make();
        assert!(e.starts_with("The download failed"), "{e}");
        for (_, p) in sources() {
            let p = d.join(TREE).join(p);
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(p, "something else").unwrap();
        }
        std::fs::create_dir_all(d.join("nitros9-runtime")).unwrap();
        std::fs::write(d.join(BASIC09.0), "no disk").unwrap();
        let e = make();
        assert!(e.contains("not the file expected"), "{e}");
        std::fs::remove_dir_all(d).unwrap();
    }

    /// With the kit: TN20K_KIT=https (from GitHub) or file:///its/directory
    #[test]
    fn the_disk_boots_and_compiles() {
        let Ok(kit) = std::env::var("TN20K_KIT") else { return };
        let kit = if kit == "https" { KIT.to_string() } else { kit };
        let d = temp("boots");
        let date = [126, 12, 29, 10, 0];
        let mut look = |_: &str, _: f32| Ok(());
        download(&kit, &d, &mut look).unwrap();
        let made = assemble(&d, command, &mut look).unwrap();
        let same: Vec<u8> = MODULES.iter().zip(&made).filter(|m| m.0 .0 != "sysgo").flat_map(|m| m.1).copied().collect();
        let sum: String = Sha256::digest(same).iter().map(|b| format!("{b:02x}")).collect();
        assert_eq!(sum, MODULES_SUM);
        let image = d.join("a.dsk");
        std::fs::write(&image, disk(&made, std::fs::read(d.join(BASIC09.0)).unwrap(), date).unwrap()).unwrap();
        if let Ok(to) = std::env::var("TN20K_KEEP") {
            std::fs::copy(&image, to).unwrap();
        }
        let path = image.to_str().unwrap();
        assert_eq!(nano6809::rbf::boot_words(path).unwrap(), ["NITROS9"]);
        let mut m = crate::iss::Iss::new(path, nano6809::image::Image::open(path, true).unwrap(), crate::iss::BOARD_MHZ).unwrap();
        wait(&mut m, "CamelForth", 5);
        let mut say = |keys: &str, answer: &str| {
            m.keys(format!("{keys}\r").as_bytes());
            wait(&mut m, answer, 300)
        };
        say("NITROS9", "Time ?");
        say("2026/12/29 10:00:00", "OS9:");
        say("dir /dd/cmds", "OS9:");
        say("basic09", "B:");
        say("bye", "OS9:");
        say("chd /dd/examples", "OS9:");
        say("ku -O2 hello.ku", "with kur");
        say("/dd/examples/hello", "gcd(1071, 462) = 21");
        say("", "OS9:");
        // TurboKu draws its screen with the file
        let shown = say("tku hello.ku", "fn gcd");
        assert!(shown.contains('\x1b'), "{shown:?}");
        drop(m);
        let v = Volume::open(path).unwrap();
        let ex = v.find(v.root(), "EXAMPLES").unwrap().unwrap().fd;
        assert!(v.find(ex, "hello").unwrap().is_some(), "the program is not in the image");
        println!("{} sectors free", v.free_sectors());
        assert_eq!(v.bytes()[0x1a..0x1f], date);
        std::fs::remove_dir_all(d).unwrap();
    }
}
