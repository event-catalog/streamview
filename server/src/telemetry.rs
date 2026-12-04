//! Anonymous usage data: which commands and sources people use, whether a source connects,
//! how big the streams are, and which parts of the page people use. It goes to the PostHog
//! project of EventCatalog. docs/reference/telemetry.md lists each event and each property.
//!
//! The content of the events is never sent: no event types, lane names, field names, values,
//! broker addresses, file names, or text. Only names of commands, flags and features (from
//! lists in this program), counts, and the version, system and architecture.
//!
//! Each computer gets a random ID the first time, kept in the configuration directory. The
//! ID is the only thing that connects the events of one computer. PostHog keeps no person
//! profile, and does not look up a location from the address.
//!
//! To turn it off: STREAMVIEW_TELEMETRY_DISABLED=1, DO_NOT_TRACK=1, or `streamview telemetry off`.
//! It is also off in tests, in debug builds, and in the programs that streamview starts.
//! STREAMVIEW_TELEMETRY=debug turns it on in a debug build, and prints each event.
//!
//! As the update check, it runs `curl`. Without curl, nothing is sent. A send never delays
//! the program, and a send that fails is not tried again.

use serde_json::{json, Map, Value};
use std::io::{Read, Write};
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::sync::{Mutex, Once, OnceLock};
use std::time::Duration;

/// The public key of the project. It can only send events.
const KEY: &str = "phc_HQZncKORYsXgO87WuSjSdKbQSTzylljE6HTtUw0fBIH";
/// The relay of EventCatalog, in front of PostHog (EU).
const HOST: &str = "https://e.eventcatalog.dev/relay-fBIH";
pub const DOCS: &str = "https://www.eventcatalog.dev/tools/streamview/docs/reference/telemetry";
const MAX_QUEUED: usize = 500;
const SEND_EVERY: Duration = Duration::from_secs(10);

/// The features of the page that it reports, the first time each is used after the page opens.
pub const PAGE_FEATURES: [&str; 24] = [
    "filter", "event_opened", "trace_step", "trace_copied", "trace_link", "payload_copied", "zoom", "time_preset", "live",
    "correlation_search", "set_saved", "set_shown", "lane_colour", "lane_pinned", "lane_moved", "note_added", "notes_tab",
    "export", "share_link", "share_embed", "dashboard", "theme", "compact", "panel_resized",
];
/// The kinds of filter. A filter on a field of the payload is `field`, never the field's name.
const FILTER_KEYS: [&str; 8] = ["channel", "type", "source", "broker", "is", "correlationid", "dataschema", "field"];

struct State {
    id: String,
    run: String,
    first_run: bool,
    debug: bool,
    command: Mutex<String>,
}

static STATE: OnceLock<Option<State>> = OnceLock::new();
static QUEUE: Mutex<Vec<Value>> = Mutex::new(Vec::new());
static SENDER: Once = Once::new();

fn env_says_yes(name: &str) -> bool {
    matches!(std::env::var(name).map(|value| value.trim().to_ascii_lowercase()).as_deref(), Ok("1" | "true"))
}

fn debug_setting() -> bool {
    std::env::var("STREAMVIEW_TELEMETRY").is_ok_and(|value| value == "debug")
}

fn config_dir() -> Option<PathBuf> {
    let base = std::env::var_os("XDG_CONFIG_HOME").filter(|dir| !dir.is_empty()).map(PathBuf::from).or_else(|| std::env::var_os("HOME").map(|home| PathBuf::from(home).join(".config")))?;
    Some(base.join("streamview"))
}

fn id_file() -> Option<PathBuf> {
    config_dir().map(|dir| dir.join("install-id"))
}

fn setting_file() -> Option<PathBuf> {
    config_dir().map(|dir| dir.join("telemetry"))
}

fn saved_off() -> bool {
    setting_file().and_then(|file| std::fs::read_to_string(file).ok()).is_some_and(|text| text.trim() == "off")
}

/// Why telemetry is off, or `None` if it is on.
pub fn off_because() -> Option<String> {
    if let Some(name) = ["STREAMVIEW_TELEMETRY_DISABLED", "DO_NOT_TRACK"].into_iter().find(|name| env_says_yes(name)) {
        return Some(format!("{name} is set"));
    }
    if saved_off() {
        return Some("it was turned off with `streamview telemetry off`".into());
    }
    if std::env::var_os("STREAMVIEW_CHILD").is_some() {
        return Some("this is a program that streamview started".into());
    }
    if (cfg!(test) || cfg!(debug_assertions)) && !debug_setting() {
        return Some("this is a test or a debug build".into());
    }
    None
}

/// 128 random bits as a UUID (version 4).
fn random_id() -> String {
    let mut bytes = [0u8; 16];
    let read = std::fs::File::open("/dev/urandom").and_then(|mut file| file.read_exact(&mut bytes));
    if read.is_err() {
        // The standard library seeds each RandomState from the system.
        use std::hash::{BuildHasher, Hasher};
        for half in bytes.chunks_mut(8) {
            let mut hasher = std::collections::hash_map::RandomState::new().build_hasher();
            hasher.write_u128(std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |since| since.as_nanos()));
            half.copy_from_slice(&hasher.finish().to_le_bytes());
        }
    }
    bytes[6] = (bytes[6] & 0x0f) | 0x40;
    bytes[8] = (bytes[8] & 0x3f) | 0x80;
    let hex: String = bytes.iter().map(|byte| format!("{byte:02x}")).collect();
    format!("{}-{}-{}-{}-{}", &hex[0..8], &hex[8..12], &hex[12..16], &hex[16..20], &hex[20..32])
}

/// The ID of this computer, and whether it was made now.
fn install_id() -> (String, bool) {
    let saved = id_file().and_then(|file| std::fs::read_to_string(file).ok()).map(|text| text.trim().to_string());
    if let Some(id) = saved.filter(|id| id.len() == 36 && id.chars().all(|c| c.is_ascii_hexdigit() || c == '-')) {
        return (id, false);
    }
    let id = random_id();
    if let Some(file) = id_file() {
        if let Some(dir) = file.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        let _ = std::fs::write(file, format!("{id}\n"));
    }
    (id, true)
}

/// Starts telemetry for this run, unless it is off. The first time, it prints what it does.
pub fn init() {
    STATE.get_or_init(|| {
        if off_because().is_some() {
            return None;
        }
        let (id, first_run) = install_id();
        if first_run {
            eprintln!("streamview sends anonymous usage data: commands, counts, and the features that you use. It never sends your events.");
            eprintln!("To turn it off: streamview telemetry off  ·  what it sends: {DOCS}");
        }
        Some(State { id, run: random_id(), first_run, debug: debug_setting(), command: Mutex::new("none".into()) })
    });
}

fn state() -> Option<&'static State> {
    STATE.get().and_then(Option::as_ref)
}

pub fn enabled() -> bool {
    state().is_some()
}

pub fn first_run() -> bool {
    state().is_some_and(|state| state.first_run)
}

/// The command of this run. Each later event carries it.
pub fn set_command(command: &str) {
    if let Some(state) = state() {
        *state.command.lock().unwrap() = command.to_string();
    }
}

fn install_kind() -> &'static str {
    if std::path::Path::new("/.dockerenv").exists() {
        return "docker";
    }
    match std::env::current_exe() {
        Ok(path) if path.to_string_lossy().contains("/target/") => "cargo",
        _ => "binary",
    }
}

/// Puts an event in the queue. The properties must be an object.
pub fn capture(event: &str, properties: Value) {
    let Some(state) = state() else { return };
    let mut all = Map::new();
    all.insert("distinct_id".into(), state.id.clone().into());
    all.insert("$process_person_profile".into(), false.into());
    all.insert("$geoip_disable".into(), true.into());
    all.insert("$lib".into(), "streamview".into());
    all.insert("product".into(), "streamview".into());
    all.insert("version".into(), env!("CARGO_PKG_VERSION").into());
    all.insert("os".into(), std::env::consts::OS.into());
    all.insert("arch".into(), std::env::consts::ARCH.into());
    all.insert("install".into(), install_kind().into());
    all.insert("ci".into(), (std::env::var("CI").is_ok_and(|value| !value.is_empty() && value != "0" && value != "false")).into());
    all.insert("environment".into(), (if cfg!(debug_assertions) || state.debug { "development" } else { "production" }).into());
    all.insert("run_id".into(), state.run.clone().into());
    all.insert("command".into(), state.command.lock().unwrap().clone().into());
    if let Value::Object(properties) = properties {
        for (key, value) in properties {
            if !value.is_null() {
                all.insert(key, value);
            }
        }
    }
    if state.debug {
        eprintln!("[telemetry] {event} {}", Value::Object(all.clone()));
    }
    let mut queue = QUEUE.lock().unwrap();
    if queue.len() < MAX_QUEUED {
        queue.push(json!({ "event": event, "properties": all }));
    }
}

/// Starts `curl` with the queued events. Does not wait for it.
fn send_queued() -> Option<Child> {
    let batch = std::mem::take(&mut *QUEUE.lock().unwrap());
    if batch.is_empty() {
        return None;
    }
    let body = json!({ "api_key": KEY, "batch": batch }).to_string();
    let host = std::env::var("STREAMVIEW_TELEMETRY_URL").unwrap_or_else(|_| HOST.into());
    let mut child = Command::new("curl")
        .args(["-sS", "--max-time", "10", "-o", "/dev/null", "-H", "Content-Type: application/json", "--data-binary", "@-"])
        .arg(format!("{}/batch/", host.trim_end_matches('/')))
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .ok()?;
    let mut stdin = child.stdin.take()?;
    let _ = stdin.write_all(body.as_bytes());
    Some(child)
}

/// For a server: sends the queue every ten seconds, in the background.
pub fn send_in_background() {
    if !enabled() {
        return;
    }
    SENDER.call_once(|| {
        std::thread::spawn(|| loop {
            std::thread::sleep(SEND_EVERY);
            if let Some(mut child) = send_queued() {
                let _ = child.wait();
            }
        });
    });
}

/// At the end of the program: sends what is in the queue. `curl` continues after this
/// program stops, so the end is not delayed. In a container that is not so: when the
/// program stops, the container stops, and its other processes stop too. There the program
/// waits for `curl`, for 3 seconds at most.
pub fn finish() {
    if !enabled() {
        return;
    }
    let Some(mut child) = send_queued() else { return };
    if install_kind() == "docker" {
        let until = std::time::Instant::now() + Duration::from_secs(3);
        while std::time::Instant::now() < until && matches!(child.try_wait(), Ok(None)) {
            std::thread::sleep(Duration::from_millis(20));
        }
    }
}

/// The minutes after the start at which a server reports that it still runs: 1, 5, 15, 30
/// and 60, then each hour.
pub fn alive_minutes() -> impl Iterator<Item = u64> {
    [1, 5, 15, 30].into_iter().chain((1..).map(|hours| hours * 60))
}

/// The names of the flags in the arguments, sorted, with no values: `--url=amqp://...` is `--url`.
pub fn flag_names(args: &[String]) -> String {
    let mut names: Vec<&str> = args
        .iter()
        .filter_map(|arg| arg.split('=').next())
        .filter(|name| name.len() > 2 && name.len() <= 32 && name.starts_with("--") && name[2..].chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-'))
        .collect();
    names.sort_unstable();
    names.dedup();
    names.join(",")
}

/// The kind of an error message. The message itself is never sent: it can have a path or an address.
pub fn error_kind(message: &str) -> &'static str {
    if message.starts_with("unknown command") {
        "unknown_command"
    } else if message.starts_with("cannot listen on") {
        "cannot_listen"
    } else if message.contains("needs Node.js") {
        "needs_node"
    } else if message.contains("npm could not install") {
        "adapter_install_failed"
    } else if message.contains(": not a number: ") {
        "not_a_number"
    } else if message.starts_with("cannot get the latest version") {
        "update_no_network"
    } else if message.starts_with("this is a container") {
        "update_in_container"
    } else if message.contains("os error 2") || message.contains("No such file") {
        "file_not_found"
    } else {
        "other"
    }
}

/// An event that the page sends, if it is one that it may send: `{"event": ..., "properties": {...}}`.
/// Anything not on the lists is refused, so a page cannot send text through this.
pub fn page_event(body: &[u8]) -> Option<(String, Value)> {
    let message: Value = serde_json::from_slice(body).ok()?;
    let event = message.get("event")?.as_str()?;
    let properties = message.get("properties").and_then(Value::as_object).cloned().unwrap_or_default();
    let word = |value: &Value, max: usize| value.as_str().filter(|text| text.len() <= max && text.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_')).map(String::from);
    let mut clean = Map::new();
    match event {
        "page_opened" => {
            for (key, value) in properties {
                let value = match key.as_str() {
                    "theme" => word(&value, 5).filter(|theme| theme == "light" || theme == "dark").map(Value::from),
                    "mode" => word(&value, 4).filter(|mode| mode == "live" || mode == "mock").map(Value::from),
                    "width" => value.as_u64().map(|width| Value::from(width.min(100_000))),
                    "read_only" | "shared_link" | "embedded" => value.as_bool().map(Value::from),
                    _ => return None,
                };
                clean.insert(key, value?);
            }
        }
        "page_feature_used" => {
            for (key, value) in properties {
                let value = match key.as_str() {
                    "feature" => word(&value, 24).filter(|feature| PAGE_FEATURES.contains(&feature.as_str())),
                    "filter_key" => word(&value, 16).filter(|key| FILTER_KEYS.contains(&key.as_str())),
                    _ => return None,
                };
                clean.insert(key, value?.into());
            }
            clean.get("feature")?;
        }
        _ => return None,
    }
    Some((event.to_string(), Value::Object(clean)))
}

/// `streamview telemetry [on | off]`
pub fn run(args: &[String]) -> Result<(), String> {
    let file = setting_file().ok_or("cannot find the configuration directory: HOME is not set")?;
    match args.get(1).map(String::as_str) {
        Some("off") => {
            if let Some(dir) = file.parent() {
                std::fs::create_dir_all(dir).map_err(|error| format!("{}: {error}", dir.display()))?;
            }
            std::fs::write(&file, "off\n").map_err(|error| format!("{}: {error}", file.display()))?;
            // The ID has no use while telemetry is off. If it is turned on again, it gets a new one.
            if let Some(id) = id_file() {
                let _ = std::fs::remove_file(id);
            }
            println!("telemetry is off. streamview sends no usage data from this computer.");
        }
        Some("on") => {
            let _ = std::fs::remove_file(&file);
            match off_because() {
                None => println!("telemetry is on. What it sends: {DOCS}"),
                Some(reason) => println!("the setting is on, but telemetry stays off because {reason}."),
            }
        }
        None | Some("status") => {
            match off_because() {
                None => println!("telemetry is on. What it sends: {DOCS}"),
                Some(reason) => println!("telemetry is off because {reason}."),
            }
            println!("To turn it off: streamview telemetry off, or set DO_NOT_TRACK=1. To turn it on: streamview telemetry on.");
        }
        Some(other) => return Err(format!("unknown choice `{other}`. Use: streamview telemetry [on | off | status]")),
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(list: &[&str]) -> Vec<String> {
        list.iter().map(|arg| arg.to_string()).collect()
    }

    #[test]
    fn flags_are_sent_without_their_values() {
        let names = flag_names(&args(&["rabbitmq", "--url=amqp://user:secret@host", "--port", "4800", "--no-open", "--port", "-h", "file.json"]));
        assert_eq!(names, "--no-open,--port,--url");
        assert!(!names.contains("secret"));
        assert_eq!(flag_names(&args(&["serve", "--Weird_Flag", "--", "--x".repeat(20).as_str()])), "");
    }

    #[test]
    fn an_error_is_sent_as_its_kind_only() {
        assert_eq!(error_kind("unknown command `bogus`. Run `streamview --help` for all commands"), "unknown_command");
        assert_eq!(error_kind("cannot listen on 127.0.0.1:4747: Address in use (os error 48). If ..."), "cannot_listen");
        assert_eq!(error_kind("--rate: not a number: fast"), "not_a_number");
        assert_eq!(error_kind("/home/me/secret.jsonl: No such file or directory (os error 2)"), "file_not_found");
        assert_eq!(error_kind("something new"), "other");
    }

    #[test]
    fn the_page_can_send_only_known_events_and_properties() {
        let (event, properties) = page_event(br#"{"event":"page_feature_used","properties":{"feature":"filter","filter_key":"type"}}"#).unwrap();
        assert_eq!(event, "page_feature_used");
        assert_eq!(properties, json!({ "feature": "filter", "filter_key": "type" }));
        let (_, opened) = page_event(br#"{"event":"page_opened","properties":{"theme":"dark","mode":"live","width":1440,"read_only":false}}"#).unwrap();
        assert_eq!(opened["width"], 1440);
        // A field name, free text, an unknown property, or an unknown event: refused.
        assert!(page_event(br#"{"event":"page_feature_used","properties":{"feature":"filter","filter_key":"customer_email"}}"#).is_none());
        assert!(page_event(br#"{"event":"page_feature_used","properties":{"feature":"order 123"}}"#).is_none());
        assert!(page_event(br#"{"event":"page_feature_used","properties":{"feature":"zoom","value":"x"}}"#).is_none());
        assert!(page_event(br#"{"event":"page_feature_used","properties":{}}"#).is_none());
        assert!(page_event(br#"{"event":"$identify","properties":{}}"#).is_none());
        assert!(page_event(b"not json").is_none());
    }

    #[test]
    fn a_new_id_is_a_uuid_and_different_each_time() {
        let (a, b) = (random_id(), random_id());
        assert_eq!(a.len(), 36);
        assert_eq!(&a[14..15], "4");
        assert_ne!(a, b);
    }

    #[test]
    fn a_server_reports_at_1_5_15_30_and_60_minutes_then_each_hour() {
        assert_eq!(alive_minutes().take(7).collect::<Vec<_>>(), [1, 5, 15, 30, 60, 120, 180]);
    }

    #[test]
    fn telemetry_is_off_in_tests() {
        if !debug_setting() {
            assert!(off_because().is_some());
        }
    }
}
