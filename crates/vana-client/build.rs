//! The mods that come with the installed client (client/bundled.rs), and the Windows exe: its icon (assets/vana-client.rc) linked into the binaries, through rc.exe (MSVC) or windres (MinGW,
//! cross builds too; RC_<target> or RC names another compiler), and a 16 MB main-thread stack.

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    if std::env::var("CARGO_CFG_TARGET_ARCH").as_deref() != Ok("wasm32") {
        bundled_mods();
    }
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }
    // Windows gives the main thread 1 MB of stack (Linux 8): a debug build's frames overflow it at start.
    match std::env::var("CARGO_CFG_TARGET_ENV").as_deref() {
        Ok("msvc") => println!("cargo:rustc-link-arg-bins=/STACK:16777216"),
        Ok("gnu") => println!("cargo:rustc-link-arg-bins=-Wl,--stack,16777216"),
        _ => {}
    }
    println!("cargo:rerun-if-changed=assets/vana-client.rc");
    println!("cargo:rerun-if-changed=assets/vana-client.ico");
    // rc.exe looks for the icon in its include dirs, not beside the .rc.
    let assets = std::path::Path::new(&std::env::var("CARGO_MANIFEST_DIR").unwrap()).join("assets");
    if let Err(e) = embed_resource::compile("assets/vana-client.rc", embed_resource::ParamsIncludeDirs([assets]))
        .manifest_optional()
    {
        println!("cargo:warning=no exe icon: {e}");
    }
}

/// The quoted words of a line of web/mods.js.
fn words(s: &str) -> Vec<String> {
    s.split('\'').skip(1).step_by(2).map(str::to_string).collect()
}

/// Writes OUT_DIR/bundled_mods.rs: the mods of the browser page's Options menu (web/mods.js is the one list), with their
/// files, the settings that make them show something, and whether they start on.
fn bundled_mods() {
    let root = std::path::PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").unwrap());
    let (list, mods) = (root.join("../../web/mods.js"), root.join("assets/mods"));
    println!("cargo:rerun-if-changed={}", list.display());
    println!("cargo:rerun-if-changed={}", mods.display());
    let js = std::fs::read_to_string(&list).expect("web/mods.js");
    let line =
        |start: &str| js.lines().find(|l| l.starts_with(start)).unwrap_or_else(|| panic!("web/mods.js: no {start}"));
    let fixed = words(line("const FIXED = "));
    // The list for a computer is the line's second one; the first is a phone's.
    let first = words(line("const FIRST = ").rsplit('[').next().unwrap());
    let mut all: Vec<(String, Vec<String>)> = fixed.iter().map(|id| (id.clone(), vec!["on".to_string()])).collect();
    for l in js.lines().filter(|l| l.starts_with("    ['")) {
        let l = l.trim().trim_end_matches(',');
        let settings = if l.ends_with(", on]") { vec!["on".to_string()] } else { words(l.rsplit('[').next().unwrap()) };
        all.push((words(l)[0].clone(), settings));
    }
    let mut out = String::from("pub static BUNDLED: &[Bundled] = &[\n");
    for (id, settings) in &all {
        let on = fixed.contains(id) || first.contains(id);
        out += &format!("Bundled {{ id: {id:?}, on: {on}, settings: &{settings:?}, files: &[");
        let mut folders = vec![mods.join(id)];
        let mut files = Vec::new();
        while let Some(d) = folders.pop() {
            for e in std::fs::read_dir(&d).unwrap_or_else(|e| panic!("{}: {e}", d.display())) {
                let p = e.unwrap().path();
                if !p.is_dir() {
                    files.push(p);
                } else if p != mods.join(id).join("tests") {
                    folders.push(p);
                }
            }
        }
        files.sort();
        for f in files {
            let name = f.strip_prefix(mods.join(id)).unwrap().to_string_lossy().replace('\\', "/");
            out += &format!("({name:?}, include_bytes!({:?})),", f.to_string_lossy());
        }
        out += "] },\n";
    }
    out += "];\n";
    let to = std::path::PathBuf::from(std::env::var("OUT_DIR").unwrap()).join("bundled_mods.rs");
    std::fs::write(to, out).unwrap();
}
