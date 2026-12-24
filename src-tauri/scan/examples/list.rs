//! Prints what the scanner finds: `cargo run --example list`.
fn main() {
    let t = std::time::Instant::now();
    let games = openrack_scan::scan(&std::env::temp_dir().join("openrack-icons"));
    for g in &games {
        println!("{:<10} {:<40} cover={} icon={} {:?}\n{:>11}{:?}", g.source, g.name, g.cover.is_some(), g.icon.is_some(), g.playtime, "", g.launch);
    }
    println!("{} games in {:?}", games.len(), t.elapsed());
}
