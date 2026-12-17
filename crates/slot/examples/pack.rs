//! Packs a card for a trip: fetches the box art, labels and synopses that are missing, backs up the saves
//! and states, and leaves a note on the card. Everything is only ever added.
//! Usage: pack CARD_ROOT [--backup DIR] [--cache DIR] [--offline]

#[cfg(all(feature = "home", feature = "snes"))]
fn main() {
    use slot::trip::{self, Online, Options};
    use std::path::PathBuf;

    let mut args = std::env::args().skip(1);
    let (mut root, mut backup, mut cache, mut offline) = (None, None, None, false);
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--backup" => backup = args.next().map(PathBuf::from),
            "--cache" => cache = args.next().map(PathBuf::from),
            "--offline" => offline = true,
            _ => root = Some(PathBuf::from(arg)),
        }
    }
    let Some(root) = root else {
        eprintln!("usage: pack CARD_ROOT [--backup DIR] [--cache DIR] [--offline]");
        std::process::exit(2);
    };
    let backup = backup.unwrap_or_else(|| {
        let home = std::env::var_os("HOME")
            .map(PathBuf::from)
            .unwrap_or_default();
        home.join(trip::BACKUP_FOLDER)
    });
    let cache = cache.unwrap_or_else(|| std::env::temp_dir().join("slot-synopsis-cache"));
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs() as i64);
    let opts = Options {
        root,
        backup,
        cache,
        offline,
        now,
        utc_offset: trip::local_offset(now),
    };
    let report = trip::run(&opts, &Online::new(), &mut |line| println!("{line}"));
    println!("\n{}", report.summary());
    if report.failed() {
        std::process::exit(1);
    }
}

#[cfg(not(all(feature = "home", feature = "snes")))]
fn main() {
    eprintln!("build with --features snes,music,home,timer");
}
