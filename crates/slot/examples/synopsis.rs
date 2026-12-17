//! Fills `Synopsis/<console>.tsv` on a card with a year, genre, developer and synopsis for each game, from
//! the LaunchBox games database. Lines already in a file are kept. The database is downloaded once into the
//! cache folder and read as a stream.
//! Usage: synopsis CARD_ROOT [--cache DIR]

#[cfg(feature = "home")]
fn main() {
    use std::path::PathBuf;

    let mut args = std::env::args().skip(1);
    let (mut root, mut cache) = (None, None);
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--cache" => cache = args.next().map(PathBuf::from),
            _ => root = Some(PathBuf::from(arg)),
        }
    }
    let Some(root) = root else {
        eprintln!("usage: synopsis CARD_ROOT [--cache DIR]");
        std::process::exit(2);
    };
    let cache = cache.unwrap_or_else(|| std::env::temp_dir().join("slot-synopsis-cache"));
    let done = slot::synopsis::fill(
        &root,
        &mut || slot::synopsis::download(&cache),
        &mut |line| println!("{line}"),
    );
    match done {
        Ok(done) => println!("{} found, {} not found", done.found, done.missed),
        Err(e) => {
            eprintln!("stopped: {e}");
            std::process::exit(1);
        }
    }
}

#[cfg(not(feature = "home"))]
fn main() {
    eprintln!("build with --features snes,music,home,timer");
}
