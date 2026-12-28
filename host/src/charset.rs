//! The characters the machine sends, for a terminal: code page 437 above 7F,
//! and the VT100's line drawing set (ESC ( 0, ESC ) 0, SO, SI).

const UPPER: &str = "\
ÇüéâäàåçêëèïîìÄÅÉæÆôöòûùÿÖÜ¢£¥₧ƒ\
áíóúñÑªº¿⌐¬½¼¡«»░▒▓│┤╡╢╖╕╣║╗╝╜╛┐\
└┴┬├─┼╞╟╚╔╩╦╠═╬╧╨╤╥╙╘╒╓╫╪┘┌█▄▌▐▀\
αßΓπΣσµτΦΘΩδ∞φε∩≡±≥≤⌠⌡÷≈°∙·√ⁿ²■\u{a0}";

/// A character of code page 437 above 7F in Unicode.
pub fn cp437(b: u8) -> char {
    UPPER.chars().nth(usize::from(b & 0x7f)).unwrap()
}

/// Turns the machine's output into text for a terminal. The choice of a
/// character set is followed here and not passed on.
pub struct Charset {
    /// what becomes of a character of code page 437 above 7F
    upper: fn(u8) -> char,
    /// G0 and G1: is it the line drawing set?
    lines: [bool; 2],
    /// SO: G1 is in use
    g1: bool,
    at: Place,
}

/// Where in an escape sequence: its letters are not characters.
#[derive(Clone, Copy, PartialEq)]
enum Place {
    Text,
    /// after ESC, which is passed on with what follows
    Esc,
    Csi,
    Set(usize),
    /// another sequence of three bytes: the last one
    Skip,
}

impl Charset {
    pub fn new(upper: fn(u8) -> char) -> Charset {
        Charset { upper, lines: [false; 2], g1: false, at: Place::Text }
    }

    pub fn for_term(&mut self, text: &[u8]) -> String {
        let mut s = String::with_capacity(text.len());
        for &b in text {
            match b {
                0x0c => s.push_str("\x1b[2J\x1b[H"), // clears, as on the HDMI console
                0x0e | 0x0f => self.g1 = b == 0x0e,
                0x1b => self.at = Place::Esc,
                0x20..=0x7e => self.printable(b, &mut s),
                0x80.. => {
                    self.at = Place::Text;
                    s.push((self.upper)(b));
                }
                _ => s.push(char::from(b)),
            }
        }
        s
    }

    fn printable(&mut self, b: u8, s: &mut String) {
        match self.at {
            Place::Text => {
                let line = line_drawing(b).filter(|_| self.lines[usize::from(self.g1)]);
                s.push(line.map_or(char::from(b), self.upper));
                return;
            }
            Place::Esc => {
                self.at = match b {
                    b'[' => Place::Csi,
                    b'(' => Place::Set(0),
                    b')' => Place::Set(1),
                    0x20..=0x2f => Place::Skip,
                    _ => Place::Text,
                };
                if matches!(self.at, Place::Set(_)) {
                    return;
                }
                if b == b'c' {
                    *self = Charset::new(self.upper);
                }
                s.push('\x1b');
            }
            Place::Csi if b < 0x40 => {}
            Place::Set(g) => {
                self.lines[g] = b == b'0';
                self.at = Place::Text;
                return;
            }
            Place::Csi | Place::Skip => self.at = Place::Text,
        }
        s.push(char::from(b));
    }
}

/// The VT100's line drawing set in code page 437.
fn line_drawing(b: u8) -> Option<u8> {
    Some(match b {
        b'`' => 0xfe,         // diamond: the font has only a square
        b'a' => 0xb1,         // checkerboard
        b'f' => 0xf8,         // degree
        b'g' => 0xf1,         // plus/minus
        b'j' => 0xd9,         // corners
        b'k' => 0xbf,
        b'l' => 0xda,
        b'm' => 0xc0,
        b'n' => 0xc5,         // crossing
        b'o'..=b's' => 0xc4,  // lines across, at five heights
        b't' => 0xc3,         // tees
        b'u' => 0xb4,
        b'v' => 0xc1,
        b'w' => 0xc2,
        b'x' => 0xb3,         // line down
        b'y' => 0xf3,         // less or equal
        b'z' => 0xf2,         // greater or equal
        b'{' => 0xe3,         // pi
        b'}' => 0x9c,         // pound
        b'~' => 0xfa,         // dot
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn frames_in_unicode() {
        let all = |t: &[u8]| Charset::new(cp437).for_term(t);
        assert_eq!(UPPER.chars().count(), 128);
        assert_eq!((cp437(0x80), cp437(0xe3), cp437(0xff)), ('\u{c7}', '\u{3c0}', '\u{a0}'));
        assert_eq!(all(b"\xda\xc4\xbf\xb3\xc0\xd9\xdb"), "┌─┐│└┘█");
        assert_eq!(all(b"\x1b(0lqk\x1b[7mx\x1b(Bq\x1b)0\x0eq\x0fq"), "┌─┐\x1b[7m│q─q");
        // other sequences go through as they are, cut anywhere
        let mut c = Charset::new(cp437);
        let t = b"\x1b[2;5H\x1b[?25l\x1b7\x1b#8a\x1bM\r\n\tz";
        let s: String = t.iter().map(|b| c.for_term(&[*b])).collect();
        assert_eq!(s.as_bytes(), t);
    }
}
