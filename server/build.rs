//! Builds the WASM engine before the server, so that one `cargo build` or `cargo install`
//! makes the whole program. The engine goes to its own target directory, because the
//! outer cargo holds a lock on the usual one.

use std::env;
use std::path::PathBuf;
use std::process::Command;

const TARGET: &str = "wasm32-unknown-unknown";

fn build(engine: &PathBuf, target_dir: &PathBuf) -> (bool, String) {
    let output = Command::new(env::var("CARGO").unwrap_or_else(|_| "cargo".into()))
        .args(["build", "--release", "--target", TARGET, "--manifest-path"])
        .arg(engine.join("Cargo.toml"))
        .arg("--target-dir")
        .arg(target_dir)
        // Flags meant for the server build must not reach the engine build.
        .env_remove("CARGO_ENCODED_RUSTFLAGS")
        .env_remove("CARGO_TARGET_DIR")
        .env_remove("CARGO_BUILD_TARGET")
        .env_remove("RUSTFLAGS")
        .output()
        .expect("cannot run cargo");
    (output.status.success(), String::from_utf8_lossy(&output.stderr).into_owned())
}

fn main() {
    let engine = PathBuf::from(env::var("CARGO_MANIFEST_DIR").unwrap()).join("../engine");
    let out = PathBuf::from(env::var("OUT_DIR").unwrap());
    println!("cargo:rerun-if-changed={}", engine.join("src").display());
    println!("cargo:rerun-if-changed={}", engine.join("Cargo.toml").display());

    let target_dir = out.join("engine");
    let (mut ok, mut errors) = build(&engine, &target_dir);
    if !ok && errors.contains(TARGET) {
        // The usual cause: the WASM target is not installed yet. Add it and try again.
        let added = Command::new("rustup").args(["target", "add", TARGET]).status().map(|status| status.success()).unwrap_or(false);
        if added {
            (ok, errors) = build(&engine, &target_dir);
        }
    }
    if !ok {
        panic!("could not build the WASM engine. If the target is missing, run: rustup target add {TARGET}\n{errors}");
    }
    let built = target_dir.join(TARGET).join("release/streamview_engine.wasm");
    std::fs::copy(&built, out.join("streamview_engine.wasm")).expect("the engine build made no .wasm file");

    // The page and the engine also go into the program compressed. A browser that accepts
    // gzip gets these, which are about a third of the size. The fonts are compressed already.
    let page = PathBuf::from(env::var("CARGO_MANIFEST_DIR").unwrap()).join("ui/index.html");
    println!("cargo:rerun-if-changed={}", page.display());
    for (from, to) in [(page, "index.html.gz"), (out.join("streamview_engine.wasm"), "streamview_engine.wasm.gz")] {
        let bytes = std::fs::read(&from).expect("cannot read a file to compress");
        let mut encoder = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::best());
        std::io::Write::write_all(&mut encoder, &bytes).expect("cannot compress");
        std::fs::write(out.join(to), encoder.finish().expect("cannot compress")).expect("cannot write the compressed file");
    }

    // The documentation goes into the program too: `streamview docs` prints it. So a person
    // or an AI agent reads the documentation of the version that they have, with no network.
    let docs = PathBuf::from(env::var("CARGO_MANIFEST_DIR").unwrap()).join("../docs/src/content/docs/docs");
    println!("cargo:rerun-if-changed={}", docs.display());
    let mut encoder = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::best());
    std::io::Write::write_all(&mut encoder, pages(&docs).as_bytes()).expect("cannot compress");
    std::fs::write(out.join("docs.txt.gz"), encoder.finish().expect("cannot compress")).expect("cannot write the documentation");
}

/// The four kinds of page, in the sequence of the website.
const KINDS: [&str; 4] = ["tutorials", "how-to", "reference", "explanation"];

/// All pages of the documentation as one text. Each page starts with a line that has the
/// character U+001E, then its kind, its number in the sequence, its name, its title and
/// its description, with U+001F between them. Its Markdown is on the lines after it.
/// Without the directory of the documentation, for example in a build from a package, the
/// text is empty, and `streamview docs` gives the address of the website.
fn pages(docs: &PathBuf) -> String {
    // (kind, number in the sequence, name, title, description, text)
    let mut found: Vec<(usize, u32, String, String, String, String)> = Vec::new();
    let mut read = |path: PathBuf, kind: usize, name: String| {
        let Ok(text) = std::fs::read_to_string(&path) else { return };
        let Some((front, body)) = text.strip_prefix("---\n").and_then(|rest| rest.split_once("\n---\n")) else { return };
        let field = |key: &str| front.lines().find_map(|line| line.trim().strip_prefix(key)).map(|value| value.trim().trim_matches('"').to_string()).unwrap_or_default();
        found.push((kind, field("order:").parse().unwrap_or(99), name, field("title:"), field("description:"), body.to_string()));
    };
    read(docs.join("index.md"), 0, "start".into());
    for (number, kind) in KINDS.iter().enumerate() {
        let Ok(entries) = std::fs::read_dir(docs.join(kind)) else { continue };
        for entry in entries.flatten() {
            let path = entry.path();
            let name = path.file_stem().and_then(|stem| stem.to_str()).unwrap_or_default().to_string();
            if matches!(path.extension().and_then(|extension| extension.to_str()), Some("md" | "mdx")) {
                read(path, number + 1, name);
            }
        }
    }
    found.sort();
    // A link to a part of a page has the heading of that part as the website writes it in an
    // address: `#the-icon-of-a-lane`. Keep the real heading for each, to show it in the link.
    let mut headings = std::collections::HashMap::new();
    for (_, _, name, _, _, body) in &found {
        for heading in body.lines().filter_map(|line| line.strip_prefix('#').map(|rest| rest.trim_start_matches('#').trim())) {
            let address: String = heading.to_lowercase().chars().filter(|c| c.is_alphanumeric() || *c == ' ' || *c == '-' || *c == '_').map(|c| if c == ' ' { '-' } else { c }).collect();
            headings.insert((name.clone(), address), heading.replace('`', ""));
        }
    }
    found
        .iter()
        .map(|(kind, order, name, title, description, body)| format!("\u{1e}{}\u{1f}{order}\u{1f}{name}\u{1f}{title}\u{1f}{description}\n{}\n", ["start", "tutorials", "how-to", "reference", "explanation"][*kind], markdown(body, &headings)))
        .collect()
}

type Headings = std::collections::HashMap<(String, String), String>;

/// A page of the website as plain Markdown: no parts that only the website can show, and
/// a link to a different page becomes the command that prints that page.
fn markdown(body: &str, headings: &Headings) -> String {
    let mut out = String::new();
    for line in body.trim().lines() {
        let trimmed = line.trim();
        // The diagrams and their imports are for the website.
        if trimmed.starts_with("import ") && trimmed.contains(" from ") || trimmed.starts_with('<') && trimmed.ends_with("/>") {
            continue;
        }
        // A note of the website: `:::caution`, the text, and `:::`.
        if let Some(kind) = trimmed.strip_prefix(":::") {
            if let Some(first) = kind.chars().next().filter(|first| first.is_alphabetic()) {
                out.push_str(&format!("**{}{}:**\n", first.to_uppercase(), &kind[first.len_utf8()..]));
            }
            continue;
        }
        out.push_str(&links(line, headings));
        out.push('\n');
    }
    // No runs of empty lines where a part was taken out.
    while out.contains("\n\n\n") {
        out = out.replace("\n\n\n", "\n\n");
    }
    out.trim().to_string()
}

/// `[Connect to Kafka](/docs/how-to/connect-to-kafka/)` becomes
/// `Connect to Kafka (streamview docs connect-to-kafka)`, and an image becomes its description.
fn links(line: &str, headings: &Headings) -> String {
    let mut out = String::new();
    let mut rest = line;
    while let Some(open) = rest.find('[') {
        let Some((label, after)) = rest[open + 1..].split_once("](") else { break };
        let Some((target, tail)) = after.split_once(')') else { break };
        // This `[` is not the start of a link, as in `NAME[,NAME]`: go on after it.
        if label.contains('[') {
            out.push_str(&rest[..open + 1]);
            rest = &rest[open + 1..];
            continue;
        }
        let image = rest[..open].ends_with('!');
        out.push_str(if image { &rest[..open - 1] } else { &rest[..open] });
        if image {
            out.push_str(&format!("(Picture: {label})"));
        } else if let Some(page) = target.strip_prefix("/docs/") {
            // "/docs/" alone is the first page. For the others, the name is the last part of the address.
            let (address, part) = page.split_once('#').map_or((page, ""), |(address, part)| (address, part));
            let name = address.trim_end_matches('/').rsplit('/').next().filter(|name| !name.is_empty()).unwrap_or("start");
            let part = match headings.get(&(name.to_string(), part.to_string())) {
                Some(heading) => format!(", the part \"{heading}\""),
                None => String::new(),
            };
            out.push_str(&format!("{label} (`streamview docs {name}`{part})"));
        } else {
            out.push_str(&format!("[{label}]({target})"));
        }
        rest = tail;
    }
    out.push_str(rest);
    out
}
