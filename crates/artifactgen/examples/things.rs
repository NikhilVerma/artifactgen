//! Prints every ready-made thing as JSON, for scene files: cargo run --example things -- NAME
use artifactgen::thing::Thing;
fn main() {
    let only = std::env::args().nth(1);
    let v: serde_json::Map<String, serde_json::Value> = Thing::ready().into_iter().filter(|t| only.as_deref().is_none_or(|o| o == t.0)).map(|(n, t)| (n.into(), serde_json::to_value(t).unwrap())).collect();
    println!("{}", serde_json::Value::Object(v));
}
