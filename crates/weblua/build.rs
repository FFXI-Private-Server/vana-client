//! Lua's C sources (lua/, unchanged, without its io, package and debug libraries) and the C library it needs (c/).
fn main() {
    println!("cargo:rerun-if-changed=lua");
    println!("cargo:rerun-if-changed=c");
    if std::env::var("CARGO_CFG_TARGET_ARCH").as_deref() != Ok("wasm32") {
        return;
    }
    let mut c = cc::Build::new();
    c.warnings(false).include("c/include").include("lua").define("LUA_COMPAT_5_3", None).opt_level(2);
    for f in ["-nostdlibinc", "-fno-common", "-fno-builtin-printf", "-matomics", "-mbulk-memory", "-mexception-handling"] {
        c.flag(f);
    }
    // longjmp as a wasm exception, the older encoding (every browser with threads has it).
    c.flag("-mllvm").flag("-wasm-enable-sjlj");
    for d in ["lua", "c"] {
        for f in std::fs::read_dir(d).unwrap().map(|f| f.unwrap().path()) {
            if f.extension().is_some_and(|e| e == "c") {
                c.file(f);
            }
        }
    }
    c.compile("lua5.4");
}
