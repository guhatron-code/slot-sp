//! Fetches labels for the Super Nintendo games on a card that have none.
//! Usage: snes_labels CARD_ROOT [logo|box]

#[cfg(feature = "snes")]
fn main() {
    use slot::art::make::Kind;
    let mut args = std::env::args().skip(1);
    let Some(root) = args.next() else {
        eprintln!("usage: snes_labels CARD_ROOT [logo|box]");
        std::process::exit(2);
    };
    let kind = match args.next().as_deref() {
        Some("box") => Kind::Real,
        _ => Kind::Logo,
    };
    let done = slot::art::jobs::fetch_snes_labels(std::path::Path::new(&root), kind, |stem, ok| {
        println!("{} {stem}", if ok { "ok  " } else { "miss" });
    });
    match done {
        Ok((landed, missed)) => {
            println!("{landed} labels made, {} games without one", missed.len())
        }
        Err(e) => {
            eprintln!("stopped: {e:?}");
            std::process::exit(1);
        }
    }
}

#[cfg(not(feature = "snes"))]
fn main() {
    eprintln!("build with --features snes");
}
