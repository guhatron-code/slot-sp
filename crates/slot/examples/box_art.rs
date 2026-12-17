//! Fetches box art for every game on a card that has none, into `Boxart/<console>/<game>.png`.
//! Existing files are never replaced. Usage: box_art CARD_ROOT

#[cfg(all(feature = "home", feature = "snes"))]
fn main() {
    use slot::trip::{fetch_box_art, BoxArt, Online};

    let Some(root) = std::env::args().nth(1) else {
        eprintln!("usage: box_art CARD_ROOT");
        std::process::exit(2);
    };
    let mut done = BoxArt::default();
    let result = fetch_box_art(
        std::path::Path::new(&root),
        &Online::new(),
        &mut done,
        &mut |line| println!("{line}"),
    );
    if let Err(e) = result {
        eprintln!("stopped: {e:?}");
        std::process::exit(1);
    }
    println!(
        "{} fetched, {} already there, {} not found",
        done.found, done.had, done.missing
    );
}

#[cfg(not(all(feature = "home", feature = "snes")))]
fn main() {
    eprintln!("build with --features snes,music,home,timer");
}
