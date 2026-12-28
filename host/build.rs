//! LWTOOLS' assembler becomes a part of the window's program: it assembles
//! NitrOS-9 there (src/nitros9.rs). Its source is in lwasm/, unchanged.
#[cfg(feature = "gui")]
fn main() {
    let mut c = cc::Build::new();
    for dir in ["lwasm/lwasm", "lwasm/lwlib"] {
        println!("cargo:rerun-if-changed={dir}");
        for f in std::fs::read_dir(dir).unwrap() {
            let f = f.unwrap().path();
            let windows = f.ends_with("lw_win.c");
            if f.extension().is_some_and(|e| e == "c") && (!windows || std::env::var("CARGO_CFG_TARGET_ENV").unwrap() == "msvc") {
                c.file(f);
            }
        }
    }
    c.include("lwasm/lwlib").include("lwasm").define("main", "lwasm_main").warnings(false);
    if std::env::var("CARGO_CFG_WINDOWS").is_ok() {
        c.define("WIN32", None).define("_CRT_SECURE_NO_WARNINGS", None);
    }
    c.compile("lwasm");
}

#[cfg(not(feature = "gui"))]
fn main() {}
