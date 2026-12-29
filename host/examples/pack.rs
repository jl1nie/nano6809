//! pack DIR DATE OUT.dsk: a disk of OS-9 with the files of DIR, those of CMDS
//! as programs. For tools/turboku-dsk.sh. DATE: YYYY-MM-DD, for every file.
use std::path::Path;
use nano6809::rbf::{to_os9_text, Volume, FILE_ATTR, PROGRAM_ATTR};

fn put(v: &mut Volume, dir: u32, from: &Path, date: [u8; 5], attr: u8) -> std::io::Result<()> {
    let mut all = std::fs::read_dir(from)?.map(|e| e.map(|e| e.path())).collect::<Result<Vec<_>, _>>()?;
    all.sort();
    for p in all {
        let name = p.file_name().unwrap().to_str().unwrap();
        if p.is_dir() {
            let d = v.make_dir(dir, name, date)?;
            put(v, d, &p, date, if name == "CMDS" { PROGRAM_ATTR } else { attr })?;
        } else {
            let text = p.extension().is_some_and(|e| ["ku", "toml", "s", "md", "b09"].iter().any(|x| e == *x));
            let data = std::fs::read(&p)?;
            v.add(dir, name, &if text { to_os9_text(&data) } else { data }, attr, date)?;
        }
    }
    Ok(())
}

fn main() -> std::io::Result<()> {
    let a: Vec<String> = std::env::args().collect();
    let [_, from, date, out] = &a[..] else { panic!("pack DIR DATE OUT.dsk") };
    let d: Vec<u16> = date.split('-').map(|n| n.parse().unwrap()).collect();
    let date = [(d[0] - 1900) as u8, d[1] as u8, d[2] as u8, 0, 0];
    let mut v = Volume::blank(2880, "TurboKu");
    let root = v.root();
    put(&mut v, root, Path::new(from), date, FILE_ATTR)?;
    println!("{out}: {} of {} sectors free", v.free_sectors(), v.total());
    std::fs::write(out, v.bytes())
}
