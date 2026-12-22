//! I'mFast: the assistant for Path of Exile 2, in one small program.
//!
//! imfast --app [--toques]   the assistant itself, run by the tray application, which sends it orders through its input
//! imfast guides <order>     loads, lists, activates and deletes guides, and writes the item filter
//! imfast --engine           Path of Building without a window, for the assistant
fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let has = |a: &str| args.iter().any(|x| x == a);
    std::process::exit(match args.first().map(String::as_str) {
        Some("--engine") => imfast::engine::host(),
        Some("guides") => imfast::guides::command(&args[1..]),
        _ => imfast::app::run(has("--app"), has("--toques")),
    })
}
