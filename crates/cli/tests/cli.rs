use std::process::{Command, Output};
fn run(a: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_artifactgen")).args(a).output().unwrap()
}
/// The JSON part of a .glb file, after checking its frame.
fn doc(f: &std::path::Path) -> serde_json::Value {
    let b = std::fs::read(f).unwrap();
    let u = |i: usize| u32::from_le_bytes(b[i..i + 4].try_into().unwrap()) as usize;
    assert_eq!((&b[..4], u(4), u(8)), (&b"glTF"[..], 2, b.len()));
    let j = serde_json::from_slice(&b[20..20 + u(12)]).unwrap();
    std::fs::remove_file(f).unwrap();
    j
}
#[test]
fn makes_files_other_tools_can_read() {
    let f = std::env::temp_dir().join(format!("artifactgen_cli_{}.glb", std::process::id()));
    let out = f.to_str().unwrap();
    for (args, names) in [
        (vec!["rock", "slate", "--size", "0.1,0.05,0.08", "--texture", "256", "--lods"], ["slate_1_LOD0", "slate_1_LOD1"]),
        (vec!["plant", "daisy", "--variants", "2", "--seed", "4"], ["daisy_4_0", "daisy_4_1"]),
        (vec!["build", "ruined wall", "--size", "1.2,1,0.4", "--texture", "256", "--set", "rubble=1", "--set", "wall.triangles=4000", "--lods"], ["wall_LOD0", "block0_LOD0"]),
        (vec!["build", "oak", "--size", "4,5,4", "--texture", "256"], ["wood", "leaves"]),
    ] {
        let o = run(&[args, vec!["--out", out]].concat());
        assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
        let j = doc(&f);
        let have: Vec<_> = j["nodes"].as_array().unwrap().iter().map(|n| n["name"].as_str().unwrap()).collect();
        assert!(names.iter().all(|n| have.contains(n)), "{have:?}");
        assert!(j["accessors"][0]["count"].as_u64().unwrap() > 100);
    }
}
#[test]
fn mistakes_say_what_to_do() {
    for (args, say) in [
        (vec!["plant", "oak"], "There are: Lawn"),
        (vec!["rock", "granite", "--set", "mos=1"], "no setting called 'mos'"),
        (vec!["rock", "granite", "--size", "1,2"], "width,height,depth"),
        (vec!["rock", "granite", "--texture", "1000"], "power of two"),
        (vec!["build", "castle"], "Castle gate"),
        (vec!["build", "oak", "--set", "leafs=1"], "no setting called 'leafs'"),
        (vec!["build", "oak", "--size", "0,1,1"], "0.01 to 100"),
        (vec!["dress", "nowhere.obj", "--material", "brick"], "nowhere.obj"),
        (vec!["tree"], "--help"),
    ] {
        let o = run(&args);
        assert!(!o.status.success() && String::from_utf8_lossy(&o.stderr).contains(say), "{args:?}: {}", String::from_utf8_lossy(&o.stderr));
    }
}
#[test]
fn dresses_a_mesh_and_keeps_its_shape() {
    let d = std::env::temp_dir();
    let (i, o) = (d.join(format!("artifactgen_in_{}.obj", std::process::id())), d.join(format!("artifactgen_out_{}.glb", std::process::id())));
    std::fs::write(&i, "v 0 0 0\nv 2 0 0\nv 2 1.5 0\nv 0 1.5 0\nf 1 2 3 4\n").unwrap();
    let r = run(&["dress", i.to_str().unwrap(), "--material", "brick", "--texture", "256", "--set", "growth.moss=0.5", "--out", o.to_str().unwrap()]);
    std::fs::remove_file(&i).unwrap();
    assert!(r.status.success(), "{}", String::from_utf8_lossy(&r.stderr));
    let j = doc(&o);
    let a = j["accessors"].as_array().unwrap().iter().find(|a| a["max"].is_array()).unwrap();
    assert_eq!((a["min"].clone(), a["max"].clone()), (serde_json::json!([0.0, 0.0, 0.0]), serde_json::json!([2.0, 1.5, 0.0])));
}
