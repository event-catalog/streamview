//! The documentation, inside the program: `streamview docs`.
//!
//! build.rs makes the text from the pages of the website. So the documentation is the one
//! of this version, and a person or an AI agent can read it with no network.

use std::io::Read;

const PACKED: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/docs.txt.gz"));
const WEBSITE: &str = "https://www.eventcatalog.dev/tools/streamview/docs";

pub struct Page {
    pub kind: String,
    pub name: String,
    pub title: String,
    pub description: String,
    pub body: String,
}

impl Page {
    pub fn markdown(&self) -> String {
        format!("# {}\n\n{}\n\n{}\n", self.title, self.description, self.body)
    }
}

/// All pages, in the sequence of the website.
pub fn pages() -> Vec<Page> {
    let mut text = String::new();
    let _ = flate2::read::GzDecoder::new(PACKED).read_to_string(&mut text);
    text.split('\u{1e}')
        .filter_map(|page| {
            let (head, body) = page.split_once('\n')?;
            let mut fields = head.split('\u{1f}');
            let (kind, _order, name, title, description) = (fields.next()?, fields.next()?, fields.next()?, fields.next()?, fields.next()?);
            Some(Page { kind: kind.into(), name: name.into(), title: title.into(), description: description.into(), body: body.trim().into() })
        })
        .collect()
}

fn version() -> String {
    format!("streamview {}", env!("CARGO_PKG_VERSION"))
}

const KINDS: [(&str, &str); 5] = [
    ("start", "Start here"),
    ("tutorials", "Tutorials: lessons for a new user"),
    ("how-to", "How-to guides: the steps for one task"),
    ("reference", "Reference: exact descriptions of the commands, the formats, and the page"),
    ("explanation", "Explanation: the reasons, the design, and the limits"),
];

/// The list of all pages. `link` makes the text that gets a page: a command, or an address.
pub fn list(pages: &[Page], link: impl Fn(&Page) -> String) -> String {
    let mut out = format!("# The documentation of {}\n\nThis documentation is in the program. It is for this version.\n", version());
    for (kind, title) in KINDS {
        let of_kind: Vec<&Page> = pages.iter().filter(|page| page.kind == kind).collect();
        if of_kind.is_empty() {
            continue;
        }
        out.push_str(&format!("\n## {title}\n\n"));
        for page in of_kind {
            out.push_str(&format!("- {}: {}. {}\n", link(page), page.title, page.description));
        }
    }
    out
}

/// All pages as one text.
pub fn all(pages: &[Page]) -> String {
    let mut out = format!("# The documentation of {}\n", version());
    for page in pages {
        out.push_str(&format!("\n---\n\nPage: {} ({})\n\n{}", page.name, page.kind, page.markdown()));
    }
    out
}

/// The page with this name. A part of a name is sufficient if only one page has it.
pub fn find<'a>(pages: &'a [Page], name: &str) -> Result<&'a Page, Vec<&'a Page>> {
    let wanted = name.trim().trim_end_matches(".md").to_lowercase().replace(' ', "-");
    if let Some(page) = pages.iter().find(|page| page.name == wanted) {
        return Ok(page);
    }
    let near: Vec<&Page> = pages.iter().filter(|page| page.name.contains(&wanted) || page.title.to_lowercase().replace(' ', "-").contains(&wanted)).collect();
    match near.as_slice() {
        [one] => Ok(one),
        _ => Err(near),
    }
}

/// Each line of the documentation that has the text, with the name of its page.
pub fn search(pages: &[Page], text: &str) -> String {
    let wanted = text.to_lowercase();
    let mut out = String::new();
    for page in pages {
        let markdown = page.markdown();
        let lines: Vec<&str> = markdown.lines().filter(|line| line.to_lowercase().contains(&wanted)).collect();
        if !lines.is_empty() {
            out.push_str(&format!("{} ({} lines)\n", page.name, lines.len()));
            for line in lines.iter().take(8) {
                let line = line.trim();
                out.push_str(&format!("    {}\n", if line.len() > 200 { format!("{}…", line.chars().take(200).collect::<String>()) } else { line.to_string() }));
            }
        }
    }
    out
}

/// What the server gives for `/llms.txt`, `/llms-full.txt`, and `/docs/NAME.md`: the same
/// text as the command, for an AI agent that has only the address of the page.
pub fn served(path: &str) -> Option<String> {
    let pages = pages();
    if pages.is_empty() {
        return None;
    }
    match path {
        "/llms.txt" => Some(format!("{}\nAll pages in one text: /llms-full.txt\nThe same documentation from a terminal: streamview docs\n", list(&pages, |page| format!("[/docs/{}.md](/docs/{}.md)", page.name, page.name)))),
        "/llms-full.txt" => Some(all(&pages)),
        _ => {
            let name = path.strip_prefix("/docs/")?.strip_suffix(".md")?;
            pages.iter().find(|page| page.name == name).map(Page::markdown)
        }
    }
}

/// `streamview docs`, `streamview docs NAME`, `streamview docs --all`, and `streamview docs --search TEXT`.
pub fn run(args: &[String]) -> Result<(), String> {
    let pages = pages();
    if pages.is_empty() {
        println!("This build of streamview has no documentation in it. Read it at {WEBSITE}");
        return Ok(());
    }
    let rest: Vec<&str> = args.iter().skip(1).map(String::as_str).collect();
    match rest.as_slice() {
        [] => {
            print!("{}", list(&pages, |page| format!("`streamview docs {}`", page.name)));
            println!("\nRead one page:        streamview docs NAME      (a part of the name is sufficient)");
            println!("Read all pages:       streamview docs --all");
            println!("Find a word:          streamview docs --search TEXT");
            println!("With a server in operation, the same text is at /llms.txt, /llms-full.txt, and /docs/NAME.md");
            println!("The website has the documentation of the latest version: {WEBSITE}");
        }
        ["--all"] => print!("{}", all(&pages)),
        ["--search", words @ ..] if !words.is_empty() => {
            let found = search(&pages, &words.join(" "));
            if found.is_empty() {
                println!("No page has \"{}\".", words.join(" "));
            } else {
                print!("{found}");
                println!("\nRead a page: streamview docs NAME");
            }
        }
        [name] if !name.starts_with("--") => match find(&pages, name) {
            Ok(page) => print!("{}", page.markdown()),
            Err(near) if near.is_empty() => return Err(format!("no page has the name `{name}`. For the list of pages: streamview docs")),
            Err(near) => return Err(format!("more than one page has `{name}` in its name: {}", near.iter().map(|page| page.name.as_str()).collect::<Vec<_>>().join(", "))),
        },
        _ => return Err("usage: streamview docs [NAME | --all | --search TEXT]".into()),
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_documentation_is_in_the_program() {
        let pages = pages();
        // The first page, and the four kinds.
        assert_eq!(pages[0].name, "start");
        for kind in ["tutorials", "how-to", "reference", "explanation"] {
            assert!(pages.iter().any(|page| page.kind == kind), "no page of the kind {kind}");
        }
        let kafka = find(&pages, "connect-to-kafka").ok().unwrap();
        assert_eq!(kafka.title, "Connect to Kafka");
        assert!(kafka.body.contains("streamview kafka --brokers localhost:9092"));
        // Nothing that only the website can show.
        for page in &pages {
            assert!(!page.body.contains("<ReadDiagram") && !page.body.contains("<ExplainDiagram") && !page.body.lines().any(|line| line.starts_with("import ")), "{}", page.name);
            assert!(!page.body.contains("](/docs/") && !page.body.contains("../assets/"), "{} has a link that works only on the website", page.name);
            assert!(!page.body.lines().any(|line| line.starts_with(":::")), "{}", page.name);
        }
        assert!(kafka.body.contains("(`streamview docs how-streamview-reads`)"));
        // A part of a name, and the title.
        assert_eq!(find(&pages, "kafka-system").ok().unwrap().name, "watch-a-kafka-system");
        assert_eq!(find(&pages, "Command line").ok().unwrap().name, "command-line");
        assert!(find(&pages, "connect-to").is_err());
        assert!(search(&pages, "--correlation-field").contains("command-line"));
        assert!(list(&pages, |page| page.name.clone()).contains("- connect-to-kafka: Connect to Kafka."));
    }
}
