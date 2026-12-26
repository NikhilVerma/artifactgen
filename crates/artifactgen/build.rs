//! Names this version of the generator by its source, so rocks cached by older code are baked again.
fn walk(d: &std::path::Path, out: &mut Vec<std::path::PathBuf>) {
    for e in std::fs::read_dir(d).unwrap().flatten() {
        if e.path().is_dir() { walk(&e.path(), out) } else { out.push(e.path()) }
    }
}
fn main() {
    let mut files = vec![];
    walk("src".as_ref(), &mut files);
    files.sort();
    let mut h = 0xcbf2_9ce4_8422_2325u64;
    for f in files {
        // Line endings differ between Windows and Mac checkouts.
        for b in std::fs::read(f).unwrap().into_iter().filter(|b| *b != b'\r') {
            h = (h ^ b as u64).wrapping_mul(0x0100_0000_01b3);
        }
    }
    println!("cargo:rerun-if-changed=src");
    println!("cargo:rustc-env=ARTIFACTGEN_SOURCE={h:016x}");
}
