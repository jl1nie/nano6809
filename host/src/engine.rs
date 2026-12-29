//! The window's worker: owns the serial port and the image while the machine
//! runs, so that the disk is served whatever the window does.
use std::io::{self, Write};
use std::net::TcpStream;
use std::sync::mpsc::{channel, Receiver, Sender, TryRecvError};
use std::sync::{Arc, Mutex, MutexGuard};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};
use crate::iss::Iss;
use nano6809::board::{Board, Port};
use nano6809::charset::Charset;
use nano6809::image::Image;
use nano6809::link::{find_port, ice_door, Clock, Input, Typist};

pub enum Cmd {
    Start(Start),
    Stop,
    Reset,
    /// The emulator's, in MHz.
    Clock(f32),
    Keys(Vec<u8>),
    /// Typed slowly, as the guest has no way to say wait.
    Type(Vec<u8>),
    Quit,
}

pub struct Start {
    /// The emulator with this clock in MHz, not the board.
    pub iss: Option<f32>,
    /// None: look for the board.
    pub port: Option<String>,
    /// None: the SD card in the board.
    pub path: Option<String>,
    /// What to type at the CamelForth prompt; nothing if empty.
    pub word: String,
    /// Answer the system's questions for the date and time.
    pub clock: bool,
    pub keep: bool,
    /// The second disk, and whether to keep what is written.
    pub second: Option<(String, bool)>,
    pub baud: u32,
    /// false: go on with a machine that waits for its disk.
    pub reset: bool,
}

#[derive(Clone, Copy, PartialEq, Default)]
pub enum State {
    #[default]
    Idle,
    Connecting,
    Running,
}

pub struct Shared {
    pub term: vt100::Parser,
    /// Counts the changes of the screen.
    pub drawn: u64,
    pub state: State,
    /// The image in use, also while connecting. None then: the SD card.
    pub path: Option<String>,
    pub second: Option<String>,
    pub line: String,
    pub reads: u64,
    pub writes: u64,
    /// How fast the emulator really is, in MHz.
    pub mhz: Option<f32>,
    /// Its CPU mostly waits: then mhz does not say what this computer can do.
    pub waits: bool,
    pub error: Option<String>,
    pub ice: Result<u16, String>,
}

fn new_term() -> vt100::Parser {
    vt100::Parser::new(25.try_into().unwrap(), 80.try_into().unwrap(), 0)
}

pub struct Engine {
    tx: Sender<Cmd>,
    shared: Arc<Mutex<Shared>>,
    thread: Option<JoinHandle<()>>,
}

impl Engine {
    pub fn new(ice_port: u16, repaint: impl Fn() + Send + 'static) -> Engine {
        let (ice_tx, ice_rx) = channel();
        let ice = ice_door(ice_port, ice_tx).map_err(|e| e.to_string());
        let shared = Arc::new(Mutex::new(Shared {
            term: new_term(),
            drawn: 0,
            state: State::Idle,
            path: None,
            second: None,
            line: String::new(),
            reads: 0,
            writes: 0,
            mhz: None,
            waits: false,
            error: None,
            ice,
        }));
        let (tx, rx) = channel();
        let w = Worker { rx, ice_rx, shared: shared.clone(), repaint: Box::new(repaint) };
        let thread = Some(std::thread::spawn(move || w.run()));
        Engine { tx, shared, thread }
    }

    pub fn send(&self, c: Cmd) {
        let _ = self.tx.send(c);
    }

    pub fn shared(&self) -> MutexGuard<'_, Shared> {
        self.shared.lock().unwrap_or_else(|e| e.into_inner())
    }
}

impl Drop for Engine {
    /// Waits until the board is back at its power-on speed.
    fn drop(&mut self) {
        self.send(Cmd::Quit);
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

struct Worker {
    rx: Receiver<Cmd>,
    ice_rx: Receiver<Input>,
    shared: Arc<Mutex<Shared>>,
    repaint: Box<dyn Fn() + Send>,
}

impl Worker {
    fn set(&self, f: impl FnOnce(&mut Shared)) {
        f(&mut self.shared.lock().unwrap_or_else(|e| e.into_inner()));
        (self.repaint)();
    }

    fn run(self) {
        while let Ok(cmd) = self.rx.recv() {
            let start = match cmd {
                Cmd::Start(s) => s,
                Cmd::Quit => return,
                _ => continue,
            };
            self.set(|s| {
                s.state = State::Connecting;
                s.path = start.path.clone();
                s.second = start.second.as_ref().map(|s| s.0.clone());
                s.error = None;
                (s.reads, s.writes) = (0, 0);
                s.line.clear();
            });
            let end = self.session(&start);
            let quit = matches!(end, Ok(true));
            self.set(|s| {
                s.state = State::Idle;
                s.path = None;
                s.second = None;
                s.error = end.err();
            });
            if quit {
                return;
            }
        }
    }

    /// Ok(true): the program ends.
    fn session(&self, o: &Start) -> Result<bool, String> {
        let (word, mut image) = (o.word.as_str(), None);
        if let Some(path) = &o.path {
            let mut i = Image::open(path, o.keep).map_err(|e| format!("{path}: {e}"))?;
            if let Some((p, keep)) = &o.second {
                i.add_second(p, *keep, word == "FUZIX").map_err(|e| format!("{p}: {e}"))?;
            }
            image = Some(i);
        }
        if let Some(mhz) = o.iss {
            let (Some(path), Some(image)) = (&o.path, image) else { return Err("the emulator needs an image".into()) };
            let mut iss = Iss::new(path, image, mhz).map_err(|e| format!("{path}: {e}"))?;
            self.running("emulator".into(), true);
            return self.serve(&mut iss, word, o.clock).map_err(|e| format!("emulator: {e}"));
        }
        let name = o.port.clone().map_or_else(find_port, Ok).map_err(|e| format!("{e}. Without a board, choose the emulator in the settings."))?;
        let on_line = |e: io::Error| format!("{name}: {e}");
        let mut board = Board::new(Port::open(&name).map_err(on_line)?, image);
        let baud = board.attach(o.baud, o.reset).map_err(on_line)?.ok_or(format!("{name}: the board does not answer (is the 6809 machine's bitstream loaded?)"))?;
        self.running(format!("{name}, {baud} baud"), o.reset);
        let end = self.serve(&mut board, word, o.clock).map_err(on_line);
        // also after a failure, for the next program
        let _ = board.leave();
        end
    }

    fn running(&self, line: String, clear: bool) {
        self.set(|s| {
            s.state = State::Running;
            s.line = line;
            s.mhz = None;
            if clear {
                s.term = new_term();
                s.drawn += 1;
            }
        });
    }

    fn serve(&self, board: &mut dyn Guest, word: &str, clock: bool) -> io::Result<bool> {
        let mut clock = clock.then(Clock::default);
        let mut typist = Typist::new(word, Default::default(), None);
        let mut client: Option<TcpStream> = None;
        let mut counts = (0, 0);
        let mut from = (Instant::now(), board.cycles());
        let mut charset = Charset::new(font_char);
        loop {
            let text = board.text()?;
            typist.watch(&text);
            if let Some(now) = clock.as_mut().and_then(|c| c.watch(&text)) {
                typist.line(now.as_bytes());
            }
            let now = board.counts();
            if !text.is_empty() || now != counts {
                counts = now;
                self.set(|s| {
                    s.term.process(for_screen(&mut charset, &text).as_bytes());
                    s.drawn += u64::from(!text.is_empty());
                    (s.reads, s.writes) = now;
                });
            }
            if from.0.elapsed() >= Duration::from_secs(1) {
                let to = (Instant::now(), board.cycles());
                // none after a reset: it begins at 0 again
                if let Some((n, waited)) = to.1.zip(from.1).and_then(|(b, a)| Some((b.0.checked_sub(a.0)?, b.1.checked_sub(a.1)?))) {
                    self.set(|s| {
                        s.mhz = Some((n as f64 / (to.0 - from.0).as_secs_f64() / 1e6) as f32);
                        s.waits = waited > n / 2;
                    });
                }
                from = to;
            }
            let raw = board.ice();
            if let Some(c) = &mut client {
                if !raw.is_empty() && c.write_all(&raw).is_err() {
                    client = None;
                }
            }
            if let Some(k) = typist.key() {
                board.keys(&[k])?;
            }
            while let Ok(i) = self.ice_rx.try_recv() {
                match i {
                    Input::Ice(line) => board.from_ice(&line)?,
                    Input::IceClient(c) => client = Some(c),
                    Input::Keys(_) | Input::Quit => {}
                }
            }
            loop {
                match self.rx.try_recv() {
                    Ok(Cmd::Keys(k)) if typist.keys.is_empty() => board.keys(&k)?,
                    Ok(Cmd::Keys(k) | Cmd::Type(k)) => typist.keys.extend(k),
                    Ok(Cmd::Reset) => {
                        typist.keys.clear();
                        if !board.reset()? {
                            return Err(io::Error::other("the board does not answer"));
                        }
                    }
                    Ok(Cmd::Clock(mhz)) => {
                        board.set_clock(mhz);
                        from = (Instant::now(), board.cycles());
                    }
                    Ok(Cmd::Stop) => return Ok(false),
                    Ok(Cmd::Quit) | Err(TryRecvError::Disconnected) => return Ok(true),
                    Ok(Cmd::Start(_)) => {}
                    Err(TryRecvError::Empty) => break,
                }
            }
            if text.is_empty() {
                std::thread::sleep(Duration::from_millis(1));
            }
        }
    }
}

/// What the worker runs: the board, or the emulator.
trait Guest {
    /// Go on for a moment. What the console got.
    fn text(&mut self) -> io::Result<Vec<u8>>;
    fn keys(&mut self, k: &[u8]) -> io::Result<()>;
    /// false: no answer.
    fn reset(&mut self) -> io::Result<bool>;
    /// Sectors read and written.
    fn counts(&self) -> (u64, u64);
    fn set_clock(&mut self, _: f32) {}
    /// Of the emulator's CPU so far: all, and those in which it waited.
    fn cycles(&self) -> Option<(u64, u64)> {
        None
    }
    fn ice(&mut self) -> Vec<u8> {
        vec![]
    }
    fn from_ice(&mut self, _: &[u8]) -> io::Result<()> {
        Ok(())
    }
}

impl Guest for Board {
    fn text(&mut self) -> io::Result<Vec<u8>> {
        self.pump()?;
        Ok(std::mem::take(&mut self.console))
    }
    fn keys(&mut self, k: &[u8]) -> io::Result<()> {
        self.type_text(k)
    }
    fn reset(&mut self) -> io::Result<bool> {
        Board::reset(self)
    }
    fn counts(&self) -> (u64, u64) {
        self.image.as_ref().map_or((0, 0), |i| (i.reads, i.writes))
    }
    fn ice(&mut self) -> Vec<u8> {
        std::mem::take(&mut self.ice)
    }
    fn from_ice(&mut self, line: &[u8]) -> io::Result<()> {
        Board::from_ice(self, line)
    }
}

impl Guest for Iss {
    fn text(&mut self) -> io::Result<Vec<u8>> {
        self.pump()
    }
    fn keys(&mut self, k: &[u8]) -> io::Result<()> {
        Iss::keys(self, k);
        Ok(())
    }
    fn reset(&mut self) -> io::Result<bool> {
        Iss::reset(self);
        Ok(true)
    }
    fn counts(&self) -> (u64, u64) {
        Iss::counts(self)
    }
    fn set_clock(&mut self, mhz: f32) {
        Iss::set_clock(self, mhz);
    }
    fn cycles(&self) -> Option<(u64, u64)> {
        Some(Iss::cycles(self))
    }
}

/// A character of the font on its way through the terminal: its code stays, in
/// the private use area.
fn font_char(b: u8) -> char {
    char::from_u32(0xe000 + u32::from(b)).unwrap()
}

/// What the machine sent, for the terminal. The vt100 crate does not know the
/// VT100's ESC D (down, scrolls) and ESC E (next line); its line feed is the
/// same as ESC D. The charset never cuts between ESC and the letter.
fn for_screen(c: &mut Charset, text: &[u8]) -> String {
    c.for_term(text).replace("\x1bD", "\n").replace("\x1bE", "\r\n")
}

/// The code in the font of a character on the screen.
pub fn code(c: Option<char>) -> u8 {
    match c.map_or(0x20, u32::from) {
        c @ 0..=0x7f => c as u8,
        c @ 0xe000..=0xe0ff => (c - 0xe000) as u8,
        _ => b'?',
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn upper_half_goes_through_the_terminal() {
        let mut t = new_term();
        t.process(Charset::new(font_char).for_term(b"x\x0cA\xdb").as_bytes());
        let at = |x| code(t.screen().cell(0, x).unwrap().contents().chars().next());
        assert_eq!((at(0), at(1), at(2)), (b'A', 0xdb, b' '));
    }

    /// The codes on the first line after these pieces.
    fn first_line(pieces: &[&[u8]], n: u16) -> Vec<u8> {
        let (mut t, mut c) = (new_term(), Charset::new(font_char));
        for p in pieces {
            t.process(c.for_term(p).as_bytes());
        }
        (0..n).map(|x| code(t.screen().cell(0, x).unwrap().contents().chars().next())).collect()
    }

    #[test]
    fn vt100_line_drawing() {
        // the letters of a sequence stay what they are, wherever it is cut
        assert_eq!(first_line(&[b"\x1b", b"(", b"0lq\x1b[1", b"mqk\x1b(Bqx"], 6), b"\xda\xc4\xc4\xbfqx");
        assert_eq!(first_line(&[b"\x1b)0q\x0eqx\x0fq"], 4), b"q\xc4\xb3q");
        // a reset ends it; code page 437 goes through in either set
        assert_eq!(first_line(&[b"\x1b(0\x1bcq\xc4\x1b(0\xc4"], 3), b"q\xc4\xc4");
    }

    /// As the editor tku scrolls: a region, its last or first line, ESC D or M.
    #[test]
    fn a_region_scrolls_both_ways() {
        let show = |scroll: &[&[u8]]| -> Vec<u8> {
            let (mut t, mut c) = (new_term(), Charset::new(font_char));
            for p in [&[&b"a\r\nb\r\nc\r\nd\r\ne"[..]], scroll].concat() {
                t.process(for_screen(&mut c, p).as_bytes());
            }
            (0..5).map(|y| code(t.screen().cell(y, 0).unwrap().contents().chars().next())).collect()
        };
        assert_eq!(show(&[b"\x1b[2;4r\x1b[2;1H\x1bM\x1b[r"]), b"a bce", "down");
        assert_eq!(show(&[b"\x1b[2;4r\x1b[4;1H\x1bD\x1b[r"]), b"acd e", "up");
        assert_eq!(show(&[b"\x1b[2;4r\x1b[4;1H\x1b", b"D\x1b[r"]), b"acd e", "up, cut");
        assert_eq!(show(&[b"\x1b[2;4r\x1b[4;9H\x1bEx\x1b[r"]), b"acdxe", "next line");
        assert_eq!(show(&[b"\x1b[1;1H\x1b[DD"]), b"Dbcde", "cursor left is another");
    }
}
