//! Fills `Synopsis/<console>.tsv` on a card with a year, genre, developer and synopsis for each game, from
//! the LaunchBox games database. Lines already in a file are kept. The database is downloaded once into the
//! cache folder and read as a stream.
//! Usage: synopsis CARD_ROOT [--cache DIR]

#[cfg(feature = "home")]
mod tool {
    use std::collections::{HashMap, HashSet};
    use std::io::{BufRead, Read};
    use std::path::{Path, PathBuf};

    use slot::blurb::{
        blurbs, normalize_title, trim_synopsis, without_article, write_blurbs, Blurb,
    };
    use slot_store::{scan, Platform};

    const DATABASE: &str = "https://gamesdb.launchbox-app.com/Metadata.zip";
    const MAX_TEXT: usize = 600;

    /// LaunchBox's name for a system.
    fn launchbox(platform: Platform) -> Option<&'static str> {
        match platform {
            Platform::Gba => Some("Nintendo Game Boy Advance"),
            Platform::Gb => Some("Nintendo Game Boy"),
            Platform::Gbc => Some("Nintendo Game Boy Color"),
            #[cfg(feature = "snes")]
            Platform::Snes => Some("Super Nintendo Entertainment System"),
            _ => None,
        }
    }

    #[derive(Default)]
    struct Entry {
        id: String,
        name: String,
        platform: String,
        year: String,
        genre: String,
        developer: String,
        overview: String,
    }

    fn entity(text: &str) -> String {
        if !text.contains('&') {
            return text.to_string();
        }
        let mut out = String::with_capacity(text.len());
        let mut rest = text;
        while let Some(at) = rest.find('&') {
            out.push_str(&rest[..at]);
            rest = &rest[at..];
            let Some(end) = rest.find(';').filter(|&e| e <= 10) else {
                out.push('&');
                rest = &rest[1..];
                continue;
            };
            let name = &rest[1..end];
            let c = match name {
                "amp" => Some('&'),
                "lt" => Some('<'),
                "gt" => Some('>'),
                "quot" => Some('"'),
                "apos" => Some('\''),
                _ => name
                    .strip_prefix("#x")
                    .and_then(|h| u32::from_str_radix(h, 16).ok())
                    .or_else(|| name.strip_prefix('#').and_then(|d| d.parse().ok()))
                    .and_then(char::from_u32),
            };
            match c {
                Some(c) => {
                    out.push(c);
                    rest = &rest[end + 1..];
                }
                None => {
                    out.push('&');
                    rest = &rest[1..];
                }
            }
        }
        out.push_str(rest);
        out
    }

    /// What a database file held that matters here: games on the wanted systems and every other name a game
    /// goes by.
    #[derive(Default)]
    struct Found {
        games: Vec<Entry>,
        alternates: Vec<(String, String)>,
    }

    fn read_database(source: impl Read, wanted: &HashSet<&str>) -> std::io::Result<Found> {
        let mut found = Found::default();
        let mut reader = std::io::BufReader::with_capacity(1 << 20, source);
        let mut raw = Vec::new();
        let mut game: Option<Entry> = None;
        let mut alternate: Option<(String, String)> = None;
        // A value that runs over several lines: its tag and what has been read of it.
        let mut open: Option<(String, String)> = None;
        let mut seen = 0u64;
        loop {
            raw.clear();
            if reader.read_until(b'\n', &mut raw)? == 0 {
                break;
            }
            let line = String::from_utf8_lossy(&raw);
            let line = line.trim_end_matches(['\n', '\r']);
            if let Some((tag, mut text)) = open.take() {
                let close = format!("</{tag}>");
                match line.find(&close) {
                    Some(at) => {
                        text.push('\n');
                        text.push_str(&line[..at]);
                        store(&tag, &entity(&text), &mut game, &mut alternate);
                    }
                    None => {
                        text.push('\n');
                        text.push_str(line);
                        open = Some((tag, text));
                    }
                }
                continue;
            }
            let line = line.trim_start();
            match line {
                "<Game>" => game = Some(Entry::default()),
                "</Game>" => {
                    seen += 1;
                    if seen.is_multiple_of(50_000) {
                        eprintln!("  read {seen} games");
                    }
                    if let Some(g) = game.take() {
                        if wanted.contains(g.platform.as_str()) {
                            found.games.push(g);
                        }
                    }
                }
                "<GameAlternateName>" => alternate = Some(Default::default()),
                "</GameAlternateName>" => {
                    if let Some((id, name)) = alternate.take() {
                        if !id.is_empty() && !name.is_empty() {
                            found.alternates.push((id, name));
                        }
                    }
                }
                _ if game.is_some() || alternate.is_some() => {
                    let Some(rest) = line.strip_prefix('<') else {
                        continue;
                    };
                    let Some(end) = rest.find(['>', ' ', '/']) else {
                        continue;
                    };
                    let tag = &rest[..end];
                    if rest[end..].starts_with("/>") || rest[end..].starts_with(" />") {
                        continue;
                    }
                    let Some(body) = rest[end..].strip_prefix('>') else {
                        continue;
                    };
                    let close = format!("</{tag}>");
                    match body.find(&close) {
                        Some(at) => store(tag, &entity(&body[..at]), &mut game, &mut alternate),
                        None => open = Some((tag.to_string(), body.to_string())),
                    }
                }
                _ => {}
            }
        }
        Ok(found)
    }

    fn store(
        tag: &str,
        value: &str,
        game: &mut Option<Entry>,
        alternate: &mut Option<(String, String)>,
    ) {
        if let Some((id, name)) = alternate {
            match tag {
                "DatabaseID" => *id = value.to_string(),
                "AlternateName" => *name = value.to_string(),
                _ => {}
            }
            return;
        }
        let Some(g) = game else {
            return;
        };
        match tag {
            "DatabaseID" => g.id = value.to_string(),
            "Name" => g.name = value.to_string(),
            "Platform" => g.platform = value.to_string(),
            "ReleaseYear" => g.year = value.trim().to_string(),
            "ReleaseDate" if g.year.is_empty() => {
                g.year = value.chars().take(4).collect::<String>()
            }
            "Genres" => g.genre = value.trim().to_string(),
            "Developer" => g.developer = value.trim().to_string(),
            "Overview" => g.overview = value.to_string(),
            _ => {}
        }
    }

    /// Titles of each system's games, by the two forms the lookup tries.
    #[derive(Default)]
    struct Index {
        exact: HashMap<String, usize>,
        bare: HashMap<String, usize>,
    }

    fn add(games: &[Entry], index: &mut Index, name: &str, at: usize) {
        let key = normalize_title(name);
        if key.is_empty() {
            return;
        }
        let longer = |old: Option<&usize>| {
            old.is_none_or(|&o| games[o].overview.len() < games[at].overview.len())
        };
        if longer(index.exact.get(&key)) {
            index.exact.insert(key.clone(), at);
        }
        let bare = without_article(&key).to_string();
        if longer(index.bare.get(&bare)) {
            index.bare.insert(bare, at);
        }
    }

    fn download(cache: &Path) -> Result<PathBuf, String> {
        std::fs::create_dir_all(cache).map_err(|e| format!("cache folder: {e}"))?;
        let zip = cache.join("Metadata.zip");
        if zip.is_file() {
            eprintln!("using {}", zip.display());
            return Ok(zip);
        }
        eprintln!("downloading {DATABASE}");
        let agent: ureq::Agent = ureq::Agent::config_builder()
            .timeout_global(Some(std::time::Duration::from_secs(1800)))
            .user_agent("slot-art-tool")
            .build()
            .into();
        let response = agent
            .get(DATABASE)
            .call()
            .map_err(|e| format!("download: {e}"))?;
        let part = cache.join("Metadata.zip.part");
        let mut file = std::fs::File::create(&part).map_err(|e| format!("cache file: {e}"))?;
        let mut body = response.into_body().into_reader();
        let bytes = std::io::copy(&mut body, &mut file).map_err(|e| format!("download: {e}"))?;
        eprintln!("  {} MB", bytes / 1_000_000);
        std::fs::rename(&part, &zip).map_err(|e| format!("cache file: {e}"))?;
        Ok(zip)
    }

    pub fn main() {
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
        let carts = match scan(&root) {
            Ok(carts) => carts,
            Err(e) => {
                eprintln!("could not read the card: {e:?}");
                std::process::exit(1);
            }
        };
        // Per system: what it already has and the games still to look up.
        let mut todo: Vec<(Platform, HashMap<String, Blurb>, Vec<String>)> = Vec::new();
        for platform in Platform::ALL {
            if launchbox(platform).is_none() {
                continue;
            }
            let have = blurbs(&root, platform);
            let missing: Vec<String> = carts
                .iter()
                .filter(|c| c.platform == platform && !have.contains_key(&c.stem))
                .map(|c| c.stem.clone())
                .collect();
            let kept = carts
                .iter()
                .filter(|c| c.platform == platform && have.contains_key(&c.stem))
                .count();
            println!(
                "{}: {kept} already there, {} to find",
                platform.name(),
                missing.len()
            );
            todo.push((platform, have, missing));
        }
        if todo.iter().all(|(_, _, missing)| missing.is_empty()) {
            println!("nothing to do");
            return;
        }
        let zip = match download(&cache) {
            Ok(zip) => zip,
            Err(e) => {
                eprintln!("stopped: {e}");
                std::process::exit(1);
            }
        };
        let wanted: HashSet<&str> = todo
            .iter()
            .filter(|(_, _, missing)| !missing.is_empty())
            .filter_map(|(p, _, _)| launchbox(*p))
            .collect();
        let found = std::fs::File::open(&zip)
            .map_err(|e| e.to_string())
            .and_then(|f| zip::ZipArchive::new(f).map_err(|e| e.to_string()))
            .and_then(|mut archive| {
                let entry = archive.by_name("Metadata.xml").map_err(|e| e.to_string())?;
                read_database(entry, &wanted).map_err(|e| e.to_string())
            });
        let found = match found {
            Ok(found) => found,
            Err(e) => {
                eprintln!("stopped: could not read {}: {e}", zip.display());
                std::process::exit(1);
            }
        };
        eprintln!(
            "{} games on these systems, {} alternate names",
            found.games.len(),
            found.alternates.len()
        );
        let mut indexes: HashMap<&str, Index> = HashMap::new();
        let mut by_id: HashMap<&str, usize> = HashMap::new();
        for (at, g) in found.games.iter().enumerate() {
            if g.overview.trim().is_empty() {
                continue;
            }
            by_id.insert(&g.id, at);
        }
        for (at, g) in found.games.iter().enumerate() {
            if g.overview.trim().is_empty() {
                continue;
            }
            let index = indexes.entry(g.platform.as_str()).or_default();
            add(&found.games, index, &g.name, at);
        }
        for (id, name) in &found.alternates {
            if let Some(&at) = by_id.get(id.as_str()) {
                let index = indexes
                    .entry(found.games[at].platform.as_str())
                    .or_default();
                add(&found.games, index, name, at);
            }
        }
        let (mut hit, mut miss) = (0, 0);
        for (platform, mut have, missing) in todo {
            let Some(index) = launchbox(platform).and_then(|n| indexes.get(n)) else {
                for stem in &missing {
                    println!("not found  {}/{stem}", platform.dir_name());
                    miss += 1;
                }
                continue;
            };
            let before = have.len();
            for stem in missing {
                let key = normalize_title(&stem);
                let at = index
                    .exact
                    .get(&key)
                    .or_else(|| index.bare.get(without_article(&key)));
                match at.map(|&at| &found.games[at]) {
                    Some(g) => {
                        println!("found      {}/{stem}", platform.dir_name());
                        hit += 1;
                        have.insert(
                            stem,
                            Blurb {
                                year: g.year.clone(),
                                genre: g.genre.clone(),
                                developer: g.developer.clone(),
                                text: trim_synopsis(&g.overview, MAX_TEXT),
                            },
                        );
                    }
                    None => {
                        println!("not found  {}/{stem}", platform.dir_name());
                        miss += 1;
                    }
                }
            }
            if have.len() > before {
                if let Err(e) = write_blurbs(&root, platform, &have) {
                    eprintln!("could not write {} synopses: {e}", platform.name());
                    std::process::exit(1);
                }
            }
        }
        println!("{hit} found, {miss} not found");
    }
}

#[cfg(feature = "home")]
fn main() {
    tool::main();
}

#[cfg(not(feature = "home"))]
fn main() {
    eprintln!("build with --features snes,music,home,timer");
}
