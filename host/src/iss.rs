//! The 6809 machine without a board: rs6809's CPU and Multicomp, with the disk
//! as image.rs serves it to the board.
use rs6809::{cpu::Bus, cpu::Cpu, machine::Machine};
use std::collections::VecDeque;
use std::fs::File;
use std::io;
use std::time::{Duration, Instant};
use nano6809::image::{Image, SECTOR};

/// About as fast as the board: programs that take it 16.2 s take 104.8 s at 1 MHz.
pub const BOARD_MHZ: f32 = 6.5;
/// More than most computers reach: then it runs as fast as it can.
pub const MOST_MHZ: f32 = 1000.0;
/// The same as in the bitstream.
const ROM: &[u8] = include_bytes!("../rom/6809M.bin");

/// The machine as the CPU sees it: rs6809's, but for the SD card's registers.
struct Soc {
    m: Machine,
    image: Image,
    lba: u32,
    data: Vec<u8>,
    at: usize,
    mode: Sd,
    error: Option<io::Error>,
    /// Where each 8 KiB of the CPU's memory is in the RAM, to read and to
    /// write; NOWHERE: ask the machine.
    reads: [usize; 8],
    writes: [usize; 8],
    /// A device was used: the interrupt line may have changed.
    touched: bool,
}

/// Outside of any RAM, whatever is added to it below 8 KiB.
const NOWHERE: usize = usize::MAX & !8191;
/// From here the MMU may leave the memory where it is, and the devices follow.
const TOP: u16 = 0xfe00;

#[derive(PartialEq)]
enum Sd {
    Ready,
    Read,
    Write,
}

impl Soc {
    fn new(m: Machine, image: Image) -> Soc {
        let mut s = Soc { m, image, lba: 0, data: vec![], at: 0, mode: Sd::Ready, error: None, reads: [NOWHERE; 8], writes: [NOWHERE; 8], touched: true };
        s.look_at_map();
        s
    }

    /// After a change of the MMU or of the ROM.
    fn look_at_map(&mut self) {
        let mmu = self.m.mmu();
        for slot in 0..8 {
            let at = self.m.translate((slot << 13) as u16).unwrap_or(NOWHERE);
            let locked = mmu.enabled && mmu.maps[slot | usize::from(mmu.task) << 3] & 0x80 != 0;
            self.reads[slot] = at;
            self.writes[slot] = if locked { NOWHERE } else { at };
        }
    }

    fn step_data(&mut self) {
        self.at += 1;
        if self.at < SECTOR {
            return;
        }
        if self.mode == Sd::Write {
            self.error = self.image.write(self.lba, &self.data).err().or(self.error.take());
            self.touched = true;
        }
        self.mode = Sd::Ready;
    }

    fn command(&mut self, v: u8) {
        if self.mode != Sd::Ready || v > 1 {
            return;
        }
        self.at = 0;
        self.data = vec![0; SECTOR];
        self.mode = if v == 0 { Sd::Read } else { Sd::Write };
        if v == 0 {
            match self.image.read(self.lba) {
                Ok(d) => self.data = d,
                Err(e) => (self.error, self.touched) = (Some(e), true),
            }
        }
    }
}

impl Bus for Soc {
    #[inline]
    fn read(&mut self, a: u16) -> u8 {
        if a < TOP {
            if let Some(v) = self.m.ram.get(self.reads[usize::from(a >> 13)] | usize::from(a & 8191)) {
                return *v;
            }
        }
        self.read_slowly(a)
    }

    #[inline]
    fn write(&mut self, a: u16, v: u8) {
        if a < TOP {
            if let Some(p) = self.m.ram.get_mut(self.writes[usize::from(a >> 13)] | usize::from(a & 8191)) {
                *p = v;
                return;
            }
        }
        self.write_slowly(a, v);
    }
}

impl Soc {
    #[inline(never)]
    fn read_slowly(&mut self, a: u16) -> u8 {
        match a {
            0xffd8 if self.mode == Sd::Read => {
                let v = self.data[self.at];
                self.step_data();
                v
            }
            0xffd9 => match self.mode {
                Sd::Ready => 0x80,
                Sd::Read => 0xe0,
                Sd::Write => 0xa0,
            },
            0xffd8 | 0xffda..=0xffdc => 0xff,
            _ => {
                self.touched |= a >= 0xffd0;
                self.m.read(a)
            }
        }
    }

    #[inline(never)]
    fn write_slowly(&mut self, a: u16, v: u8) {
        match a {
            0xffd8 if self.mode == Sd::Write => {
                self.data[self.at] = v;
                self.step_data();
            }
            0xffd8 => {}
            0xffd9 => self.command(v),
            0xffda..=0xffdc => {
                let shift = (a - 0xffda) * 8;
                self.lba = (self.lba & !(0xff << shift) | u32::from(v) << shift) & 0x7f_ffff;
            }
            _ => {
                self.touched |= a >= 0xffd0;
                self.m.write(a, v);
                if matches!(a, 0xffde | 0xffdf) {
                    self.look_at_map();
                }
            }
        }
    }
}

pub struct Iss {
    cpu: Cpu,
    soc: Soc,
    keys: VecDeque<u8>,
    last: Instant,
    /// Cycles in a second.
    hz: u64,
    /// The CPU's cycle of the timer's next tick.
    tick: u64,
    /// Cycles that the CPU only waited for an interrupt: they cost nothing here.
    waited: u64,
}

impl Iss {
    /// path: the image's file.
    pub fn new(path: &str, image: Image, mhz: f32) -> io::Result<Iss> {
        // its own disk is not used
        let m = Machine::multicomp_with_ram(ROM, File::open(path)?, 1 << 20)?;
        let soc = Soc::new(m, image);
        let mut iss = Iss { cpu: Cpu::default(), soc, keys: VecDeque::new(), last: Instant::now(), hz: 0, tick: 0, waited: 0 };
        iss.set_clock(mhz);
        iss.reset();
        Ok(iss)
    }

    pub fn reset(&mut self) {
        self.keys.clear();
        self.soc.m.reset_hardware();
        (self.soc.lba, self.soc.mode) = (0, Sd::Ready);
        self.soc.look_at_map();
        self.cpu = Cpu::default();
        self.waited = 0;
        self.cpu.reset(&mut self.soc);
        self.tick = self.soc.m.tick_cycles;
        self.last = Instant::now();
    }

    /// Also while it runs. The timer stays at 50 Hz, so the systems' clocks
    /// keep the time.
    pub fn set_clock(&mut self, mhz: f32) {
        self.hz = (mhz.clamp(1.0, MOST_MHZ) * 1e6) as u64;
        self.soc.m.tick_cycles = self.hz / 50;
        self.tick = self.tick.min(self.cpu.cycles + self.soc.m.tick_cycles);
    }

    pub fn keys(&mut self, k: &[u8]) {
        self.keys.extend(k);
    }

    /// Since the reset: all, and those of them in which the CPU only waited.
    pub fn cycles(&self) -> (u64, u64) {
        (self.cpu.cycles, self.waited)
    }

    pub fn counts(&self) -> (u64, u64) {
        (self.soc.image.reads, self.soc.image.writes)
    }

    /// Run for the time gone by. What the console has shown meanwhile.
    pub fn pump(&mut self) -> io::Result<Vec<u8>> {
        // a computer that cannot keep up, or slept, does not catch up later
        let gone = self.last.elapsed().min(Duration::from_millis(20));
        self.last = Instant::now();
        let end = self.cpu.cycles + gone.as_micros() as u64 * self.hz / 1_000_000;
        let mut text = vec![];
        // back to the keys soon, also if the clock is too fast for this computer
        while self.cpu.cycles < end && self.last.elapsed() < Duration::from_millis(10) {
            text.append(&mut self.run((end - self.cpu.cycles).min(self.hz / 1000))?);
        }
        Ok(text)
    }

    /// Whole instructions, until so many cycles are over.
    fn run(&mut self, cycles: u64) -> io::Result<Vec<u8>> {
        let end = self.cpu.cycles + cycles;
        self.soc.touched = true; // there may be new keys
        let mut irq = false;
        while self.cpu.cycles < end {
            // only a device or the timer changes the line
            if self.soc.touched {
                self.soc.touched = false;
                if let Some(e) = self.soc.error.take() {
                    return Err(e);
                }
                // the console has room for one
                if self.soc.m.acia.rx.is_empty() {
                    self.soc.m.acia.rx.extend(self.keys.pop_front());
                }
                irq = self.soc.m.irq();
            }
            if !(irq && self.cpu.interrupt(&mut self.soc, true, false, false)) {
                if self.cpu.waiting() != 0 {
                    // nothing happens before the timer
                    let to = self.tick.min(end);
                    self.waited += to - self.cpu.cycles;
                    self.cpu.cycles = to;
                } else {
                    self.cpu.step(&mut self.soc).map_err(|e| io::Error::other(e.to_string()))?;
                }
            }
            while self.cpu.cycles >= self.tick {
                self.tick += self.soc.m.tick_cycles;
                self.soc.m.tick(self.soc.m.tick_cycles);
                self.soc.touched = true;
            }
        }
        self.soc.error.take().map_or_else(|| Ok(std::mem::take(&mut self.soc.m.acia.tx)), Err)
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// Runs until the text comes, at most for so many seconds of the machine.
    pub(crate) fn wait(iss: &mut Iss, what: &str, secs: u64) -> String {
        let mut all = String::new();
        for _ in 0..secs * 100 {
            all += &String::from_utf8_lossy(&iss.run(iss.hz / 100).unwrap());
            if all.contains(what) {
                return all;
            }
        }
        panic!("no {what:?} in {all:?}");
    }

    #[test]
    fn forth_reads_and_writes_the_disk() {
        let p = std::env::temp_dir().join(format!("nano6809-iss-{}.img", std::process::id()));
        std::fs::write(&p, vec![0x41; 8 * SECTOR]).unwrap();
        let path = p.to_str().unwrap();
        let mut iss = Iss::new(path, Image::open(path, true).unwrap(), BOARD_MHZ).unwrap();
        wait(&mut iss, "CamelForth", 5);
        iss.keys(b"6 7 * .\r");
        wait(&mut iss, "42 ", 5);

        // a sector through the registers, as the systems do
        let s = &mut iss.soc;
        s.write(0xffda, 2);
        s.write(0xffd9, 0);
        assert_eq!(s.read(0xffd9), 0xe0);
        assert!((0..SECTOR).all(|_| s.read(0xffd8) == 0x41) && s.read(0xffd9) == 0x80);
        s.write(0xffda, 3);
        s.write(0xffd9, 1);
        assert_eq!(s.read(0xffd9), 0xa0);
        (0..SECTOR).for_each(|i| s.write(0xffd8, i as u8));
        assert_eq!((s.read(0xffd9), iss.counts()), (0x80, (1, 1)));
        let f = std::fs::read(&p).unwrap();
        assert_eq!((f[3 * SECTOR - 1], f[3 * SECTOR + 5], f[4 * SECTOR]), (0x41, 5, 0x41));

        iss.reset();
        wait(&mut iss, "CamelForth", 5);
        drop(iss);
        std::fs::remove_file(p).unwrap();
    }

    #[test]
    fn the_clock_changes_and_the_timer_does_not() {
        let p = std::env::temp_dir().join(format!("nano6809-iss-clock-{}.img", std::process::id()));
        std::fs::write(&p, [0; SECTOR]).unwrap();
        let path = p.to_str().unwrap();
        let mut iss = Iss::new(path, Image::open(path, false).unwrap(), 1.0).unwrap();
        for mhz in [1.0, 25.0, MOST_MHZ, 1e9] {
            iss.set_clock(mhz);
            let hz = (mhz.min(MOST_MHZ) * 1e6) as u64;
            assert_eq!((iss.hz, iss.soc.m.tick_cycles * 50), (hz, hz));
            iss.last = Instant::now() - Duration::from_millis(5);
            let from = iss.cpu.cycles;
            iss.pump().unwrap();
            // the time gone by, or as much as goes into 10 ms
            let (ran, took) = (iss.cpu.cycles - from, iss.last.elapsed());
            assert!(ran >= hz / 200 || took >= Duration::from_millis(10), "{mhz} MHz");
            assert!(took < Duration::from_millis(200), "{mhz} MHz: {took:?}");
        }
        std::fs::remove_file(p).unwrap();
    }

    /// With an image of your own: TN20K_IMAGE=... cargo test --features gui
    #[test]
    fn the_systems_of_an_image_start() {
        let Ok(path) = std::env::var("TN20K_IMAGE") else { return };
        for word in nano6809::rbf::boot_words(&path).unwrap() {
            let mut iss = Iss::new(&path, Image::open(&path, false).unwrap(), BOARD_MHZ).unwrap();
            wait(&mut iss, "CamelForth", 5);
            iss.keys(format!("{word}\r").as_bytes());
            if word == "FUZIX" {
                wait(&mut iss, "new date:", 60);
                iss.keys(b"2026-12-29\r");
                wait(&mut iss, "new time:", 20);
                iss.keys(b"10:00:00\r");
                wait(&mut iss, "login:", 60);
                iss.keys(b"root\r");
                wait(&mut iss, "# ", 60);
                // the image of a release has the ku compiler
                if std::env::var_os("TN20K_KU").is_some() {
                    iss.keys(b"cp /usr/src/ku/examples/hello.ku /root/h.ku; cd /root; ku -O2 h.ku && ./h\r");
                    wait(&mut iss, "gcd(1071, 462) = 21", 120);
                }
            } else {
                wait(&mut iss, "Time ?", 60);
                iss.keys(b"2026/12/29 10:00:00\r");
                wait(&mut iss, "OS9:", 60);
            }
        }
    }
}
