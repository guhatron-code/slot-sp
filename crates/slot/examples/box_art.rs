//! Fetches box art for every game on a card that has none, into `Boxart/<console>/<game>.png`.
//! Existing files are never replaced. Usage: box_art CARD_ROOT

#[cfg(all(feature = "home", feature = "snes"))]
fn main() {
    use slot::art::{jobs, make};
    use slot_store::scan;

    let Some(root) = std::env::args().nth(1) else {
        eprintln!("usage: box_art CARD_ROOT");
        std::process::exit(2);
    };
    let root = std::path::Path::new(&root);
    let carts = match scan(root) {
        Ok(carts) => carts,
        Err(e) => {
            eprintln!("could not read the card: {e:?}");
            std::process::exit(1);
        }
    };
    let agent = jobs::box_agent();
    let (mut found, mut had, mut missing) = (0, 0, 0);
    for cart in carts {
        let (platform, stem) = (cart.platform, cart.stem);
        #[cfg(feature = "music")]
        if platform == slot_store::Platform::Music {
            continue;
        }
        let name = format!("{}/{stem}", platform.dir_name());
        if slot::blurb::box_art(root, platform, &stem).is_some() {
            println!("have       {name}");
            had += 1;
            continue;
        }
        let path = root
            .join(slot::blurb::BOXART_DIR)
            .join(platform.dir_name())
            .join(format!("{stem}.png"));
        match jobs::fetch_box_png(&agent, platform, &stem) {
            Ok(Some(png)) => match make::write_new(&path, &png) {
                Ok(_) => {
                    println!("found      {name}");
                    found += 1;
                }
                Err(e) => {
                    println!("not saved  {name} ({e})");
                    missing += 1;
                }
            },
            Ok(None) => {
                println!("not found  {name}");
                missing += 1;
            }
            Err(e) => {
                eprintln!("stopped: {e:?}");
                std::process::exit(1);
            }
        }
    }
    println!("{found} fetched, {had} already there, {missing} not found");
}

#[cfg(not(all(feature = "home", feature = "snes")))]
fn main() {
    eprintln!("build with --features snes,music,home,timer");
}
