//! The live demo of the website, without a server.
//!
//! The page normally gets its events from the server: the mock order system makes them,
//! the ingest turns them into frames and indexes their values, and the store keeps each
//! CloudEvent. This crate compiles those same parts, from the same source files, to WASM,
//! so they run inside the visitor's browser. `web/demo.js` sends the page's requests to
//! `/api/...` here, and `Demo::answer` answers them as `handle_live` in main.rs does.
//!
//! Each visitor has their own events, at the time of their visit. Nothing is sent or kept:
//! when the tab closes, the events are gone. Events older than `keep` are dropped, as with
//! `--keep` on the server, so a tab that stays open does not use more and more memory.

#[allow(dead_code)]
#[path = "../../server/src/index.rs"]
mod index;
#[allow(dead_code)]
#[path = "../../server/src/ingest.rs"]
mod ingest;
#[allow(dead_code)]
#[path = "../../server/src/producer.rs"]
mod producer;
#[allow(dead_code)]
#[path = "../../server/src/time.rs"]
mod time;

use ingest::{Ingest, Released, Stored};
use producer::Mock;
use serde_json::{json, Value};
use std::collections::VecDeque;

/// The most events that one export gives, as on the server.
const EXPORT_MAX: usize = 100_000;

pub struct Demo {
    mock: Mock,
    ingest: Ingest,
    /// The CloudEvent of each kept event, in `seq` order: the store of the server.
    rows: VecDeque<Stored>,
    /// Every frame since the last drop. The page reads it from the start, then follows it.
    log: Vec<u8>,
    /// How many times the page must load the frames again from the start.
    epoch: u32,
    rate: f64,
    backfill: f64,
    keep: f64,
    dropped_at: f64,
    ticked_at: f64,
}

/// An answer to one request.
pub struct Answer {
    pub status: u16,
    pub content_type: &'static str,
    pub body: Vec<u8>,
    /// For an export: the number of events in it, for the header `X-Streamview-Events`.
    pub events: Option<usize>,
}

impl Answer {
    fn json(status: u16, body: impl Into<String>) -> Answer {
        Answer { status, content_type: "application/json", body: body.into().into_bytes(), events: None }
    }
}

/// The value of one query parameter, with %XX and + decoded.
fn query_value(query: &str, name: &str) -> Option<String> {
    let raw = query.split('&').find_map(|pair| pair.split_once('=').filter(|(key, _)| *key == name).map(|(_, value)| value))?;
    let (bytes, mut out, mut at) = (raw.as_bytes(), Vec::with_capacity(raw.len()), 0);
    while at < bytes.len() {
        match bytes[at] {
            b'%' => {
                out.push(raw.get(at + 1..at + 3).and_then(|pair| u8::from_str_radix(pair, 16).ok())?);
                at += 3;
            }
            b'+' => {
                out.push(b' ');
                at += 1;
            }
            byte => {
                out.push(byte);
                at += 1;
            }
        }
    }
    String::from_utf8(out).ok()
}

impl Demo {
    /// `rate` is orders per second. `backfill` and `keep` are in milliseconds.
    pub fn new(now: f64, rate: f64, backfill: f64, keep: f64) -> Demo {
        Demo {
            mock: Mock::new(rate, now - backfill),
            ingest: Ingest::default(),
            rows: VecDeque::new(),
            log: Vec::new(),
            epoch: 0,
            rate,
            backfill,
            keep,
            dropped_at: now,
            ticked_at: now,
        }
    }

    /// Makes every event up to `now`, and drops old events now and then.
    pub fn tick(&mut self, now: f64) {
        // A tab in the background gets few ticks. After a long gap, start again with a
        // fresh backfill: that is faster than making all the events that were missed.
        if now - self.ticked_at > self.keep {
            let epoch = self.epoch + 1;
            *self = Demo::new(now, self.rate, self.backfill, self.keep);
            self.epoch = epoch;
        }
        self.ticked_at = now;

        while self.mock.next_time().is_some_and(|time| time <= now) {
            if let Some(event) = self.mock.next_event() {
                // The mock makes only valid events, so the ingest takes each one.
                let _ = self.ingest.accept(&event.to_string());
            }
        }
        let released = self.ingest.release(false);
        self.publish(released);
        if self.ingest.is_idle_with_backlog() {
            let released = self.ingest.release(true);
            self.publish(released);
        }

        // Dropping old events makes the page load again, so do it only now and then, as the server does.
        let every = (self.keep / 4000.0).clamp(10.0, 900.0) * 1000.0;
        if now - self.dropped_at >= every {
            self.dropped_at = now;
            self.drop_old(now);
        }
    }

    fn publish(&mut self, released: Released) {
        self.log.extend(released.frames);
        self.rows.extend(released.rows);
    }

    /// Deletes events older than `keep`, then makes the frames and the index again from the kept events.
    fn drop_old(&mut self, now: f64) {
        let before = self.rows.len();
        while self.rows.front().is_some_and(|row| row.time < now - self.keep) {
            self.rows.pop_front();
        }
        if self.rows.len() == before {
            return;
        }
        self.ingest.forget();
        self.log.clear();
        for row in &self.rows {
            self.log.extend(self.ingest.replay(row.seq, row.time, row.body.clone()));
        }
        self.epoch += 1;
    }

    fn row(&self, seq: u32) -> Option<&Stored> {
        self.rows.binary_search_by_key(&seq, |row| row.seq).ok().map(|at| &self.rows[at])
    }

    pub fn log(&self) -> &[u8] {
        &self.log
    }

    pub fn epoch(&self) -> u32 {
        self.epoch
    }

    /// Answers a request of the page, with the same answer as the server for
    /// `streamview demo --public`. `/api/stream` is in demo.js: it is not one answer.
    pub fn answer(&self, method: &str, target: &str, body: &[u8]) -> Answer {
        let (path, query) = target.split_once('?').unwrap_or((target, ""));
        match (method, path) {
            ("GET", "/api/mode") => Answer::json(200, json!({ "mode": "live", "index": true, "readOnly": true, "demo": true, "latest": self.ingest.latest(), "telemetry": false, "title": null }).to_string()),
            // The demo sends no telemetry, and the page sends none when `telemetry` is false.
            ("POST", "/api/usage") => Answer { status: 204, content_type: "text/plain", body: Vec::new(), events: None },
            ("GET", "/api/correlation") => {
                let id = query_value(query, "value").and_then(|value| self.ingest.correlation_id(&value));
                Answer::json(200, json!({ "id": id }).to_string())
            }
            ("GET", "/api/match") => match self.matching_events(query) {
                Some(answer) => Answer { status: 200, content_type: "application/octet-stream", body: answer, events: None },
                None => Answer::json(400, r#"{"error":"q must be a JSON list of {path, value}"}"#),
            },
            ("GET", "/api/find") => match self.find_value(query) {
                Some(answer) => Answer::json(200, answer),
                None => Answer::json(400, r#"{"error":"give a value"}"#),
            },
            ("GET", "/api/paths") => {
                let paths: Vec<Value> = self.ingest.index.paths().into_iter().map(|(path, lanes)| json!({ "path": path, "lanes": lanes })).collect();
                Answer::json(200, Value::from(paths).to_string())
            }
            ("GET", "/api/sets" | "/api/pins" | "/api/order" | "/api/notes") => Answer::json(200, "[]"),
            ("GET", "/api/colors") => Answer::json(200, "{}"),
            ("GET", path) if path.starts_with("/api/event/") => {
                let found = path["/api/event/".len()..].parse().ok().and_then(|seq| self.row(seq));
                match found {
                    Some(row) => Answer::json(200, format!("{{\"seq\":{},\"violation\":{},\"event\":{}}}", row.seq, json!(row.violation), row.body)),
                    None => Answer::json(404, r#"{"error":"no such event"}"#),
                }
            }
            ("POST", "/api/export") => match self.export_events(body) {
                Ok((lines, count)) => Answer { status: 200, content_type: "application/x-ndjson", body: lines.into_bytes(), events: Some(count) },
                Err(error) => Answer::json(400, json!({ "error": error }).to_string()),
            },
            ("GET", _) => Answer::json(404, r#"{"error":"not found"}"#),
            _ => Answer::json(403, r#"{"error":"this streamview is read-only"}"#),
        }
    }

    /// As `matching_events` in main.rs: how many times old events were dropped, the next
    /// `since`, and then the list that `Index::matches` gives, as 32-bit numbers.
    fn matching_events(&self, query: &str) -> Option<Vec<u8>> {
        let wanted: Vec<Value> = serde_json::from_str(&query_value(query, "q")?).ok()?;
        let criteria: Vec<index::Criterion> = wanted.iter().map(|one| index::Criterion::new(one.get("path")?.as_array()?, one.get("value")?)).collect::<Option<_>>()?;
        if criteria.is_empty() || criteria.len() > 16 {
            return None;
        }
        let since = query_value(query, "since").and_then(|text| text.parse().ok()).unwrap_or(0);
        let found = self.ingest.index.matches(&criteria, since);
        let head = [self.epoch, self.ingest.stored()];
        Some(head.iter().chain(&found).flat_map(|number| number.to_le_bytes()).collect())
    }

    /// As `find_value` in main.rs.
    fn find_value(&self, query: &str) -> Option<String> {
        let text = query_value(query, "value").filter(|text| !text.is_empty() && text.len() <= 4096)?;
        let mut values = vec![Value::String(text.clone())];
        if let Ok(other @ (Value::Number(_) | Value::Bool(_))) = serde_json::from_str(text.trim()) {
            values.push(other);
        }
        let only: Option<Vec<Value>> = match query_value(query, "path") {
            Some(path) => Some(serde_json::from_str(&path).ok()?),
            None => None,
        };
        let found = self.ingest.index.find(&values, only.as_deref(), 12);
        Some(Value::from(found.into_iter().map(|one| json!({ "path": one.path, "value": one.value, "events": one.events })).collect::<Vec<_>>()).to_string())
    }

    /// As `export_events` in main.rs: the kept events with the given sequence numbers, one per line.
    fn export_events(&self, body: &[u8]) -> Result<(String, usize), String> {
        let seqs: Vec<u32> = serde_json::from_slice(body).map_err(|_| "the body must be a JSON array of sequence numbers".to_string())?;
        if seqs.len() > EXPORT_MAX {
            return Err(format!("too many events: {} asked for, and the maximum is {EXPORT_MAX}", seqs.len()));
        }
        let (mut lines, mut count) = (String::new(), 0);
        for row in seqs.iter().filter_map(|&seq| self.row(seq)) {
            lines.push_str(&row.body);
            lines.push('\n');
            count += 1;
        }
        Ok((lines, count))
    }
}

// ---- WASM interface -------------------------------------------------------------

struct State {
    demo: Option<Demo>,
    /// A request from the page, and the answer to it.
    input: Vec<u8>,
    text: Vec<u8>,
}

static mut STATE: State = State { demo: None, input: Vec::new(), text: Vec::new() };

#[allow(static_mut_refs)]
fn state() -> &'static mut State {
    // WASM here is single-threaded, so there is exactly one caller at a time.
    unsafe { &mut STATE }
}

fn demo() -> &'static mut Demo {
    state().demo.as_mut().expect("demo_start is called first")
}

/// Starts the demo. `backfill` and `keep` are in seconds.
#[no_mangle]
pub extern "C" fn demo_start(rate: f64, backfill: f64, keep: f64) {
    state().demo = Some(Demo::new(time::now_ms(), rate, backfill * 1000.0, keep * 1000.0));
}

#[no_mangle]
pub extern "C" fn demo_tick() {
    demo().tick(time::now_ms());
}

#[no_mangle]
pub extern "C" fn demo_epoch() -> u32 {
    demo().epoch()
}

#[no_mangle]
pub extern "C" fn demo_log_len() -> u32 {
    demo().log().len() as u32
}

#[no_mangle]
pub extern "C" fn demo_log_ptr() -> *const u8 {
    demo().log().as_ptr()
}

/// Returns a buffer of `length` bytes for the page to write a request into.
#[no_mangle]
pub extern "C" fn demo_input(length: u32) -> *mut u8 {
    let state = state();
    state.input.resize(length as usize, 0);
    state.input.as_mut_ptr()
}

/// Answers the request in the input buffer: `METHOD TARGET`, a line break, then the body.
/// Writes `STATUS CONTENT-TYPE EVENTS`, a line break, then the body, to the text buffer,
/// and returns its length. EVENTS is `-` when the answer is not an export.
#[no_mangle]
pub extern "C" fn demo_request() -> u32 {
    let input = std::mem::take(&mut state().input);
    let (head, body) = match input.iter().position(|&byte| byte == b'\n') {
        Some(at) => (&input[..at], &input[at + 1..]),
        None => (&input[..], &[][..]),
    };
    let head = String::from_utf8_lossy(head);
    let (method, target) = head.split_once(' ').unwrap_or((&head, ""));
    let answer = demo().answer(method, target, body);
    let events = answer.events.map_or("-".to_string(), |count| count.to_string());
    let mut text = format!("{} {} {events}\n", answer.status, answer.content_type).into_bytes();
    text.extend(answer.body);
    state().text = text;
    state().input = input;
    state().text.len() as u32
}

#[no_mangle]
pub extern "C" fn demo_text_ptr() -> *const u8 {
    state().text.as_ptr()
}

#[cfg(test)]
mod tests {
    use super::*;
    use streamview_engine::Engine;

    const MINUTE: f64 = 60_000.0;

    fn encode(text: &str) -> String {
        text.bytes().map(|byte| if byte.is_ascii_alphanumeric() { (byte as char).to_string() } else { format!("%{byte:02X}") }).collect()
    }

    fn json_of(answer: &Answer) -> Value {
        serde_json::from_slice(&answer.body).unwrap()
    }

    /// The tests move the clock forward by up to an hour. They start in the past, because
    /// the ingest gives an event that is far in the future the time of its arrival.
    fn started(backfill: f64, keep: f64) -> (Demo, f64) {
        let now = time::now_ms() - 90.0 * MINUTE;
        let mut demo = Demo::new(now, 5.0, backfill, keep);
        demo.tick(now);
        (demo, now)
    }

    #[test]
    fn makes_the_recent_past_then_keeps_going() {
        let (mut demo, now) = started(2.0 * MINUTE, 30.0 * MINUTE);
        let mut engine = Engine::default();
        engine.ingest(demo.log());
        let first = engine.total();
        assert!(first > 1000, "{first} events");
        assert_eq!(first, demo.rows.len());
        assert!(demo.rows.iter().all(|row| row.time >= now - 2.0 * MINUTE && row.time <= now));

        // Ten seconds later there are more events, and the log only grew.
        let length = demo.log().len();
        demo.tick(now + 10_000.0);
        engine.ingest(&demo.log()[length..]);
        assert!(engine.total() > first);
        assert_eq!(demo.epoch(), 0);
    }

    #[test]
    fn answers_as_the_server_does() {
        let (demo, now) = started(2.0 * MINUTE, 30.0 * MINUTE);

        let mode = json_of(&demo.answer("GET", "/api/mode", b""));
        assert_eq!((mode["mode"].as_str(), mode["readOnly"].as_bool(), mode["demo"].as_bool(), mode["telemetry"].as_bool()), (Some("live"), Some(true), Some(true), Some(false)));
        assert!((now - mode["latest"].as_f64().unwrap()).abs() < 5000.0);

        // Each event has its CloudEvent.
        let event = json_of(&demo.answer("GET", "/api/event/0", b""));
        assert_eq!((event["seq"].as_u64(), event["event"]["specversion"].as_str()), (Some(0), Some("1.0")));
        assert_eq!(demo.answer("GET", "/api/event/999999999", b"").status, 404);

        // An order can be found by its correlation ID.
        let order = demo.rows.iter().find_map(|row| serde_json::from_str::<Value>(&row.body).ok()?["correlationid"].as_str().map(String::from)).unwrap();
        assert!(json_of(&demo.answer("GET", &format!("/api/correlation?value={order}"), b""))["id"].is_u64());
        assert!(json_of(&demo.answer("GET", "/api/correlation?value=ord_none", b""))["id"].is_null());

        // A value can be found in a field, and then the events that have it.
        let found = json_of(&demo.answer("GET", "/api/find?value=GB", b""));
        let country = found.as_array().unwrap().iter().find(|one| one["path"] == json!(["data", "country"])).expect("data.country has GB");
        assert!(country["events"].as_u64().unwrap() > 0);
        let q = encode(&json!([{ "path": ["data", "country"], "value": "GB" }]).to_string());
        let matched = demo.answer("GET", &format!("/api/match?since=0&q={q}"), b"");
        let numbers: Vec<u32> = matched.body.chunks(4).map(|four| u32::from_le_bytes(four.try_into().unwrap())).collect();
        assert_eq!((numbers[0], numbers[1]), (0, demo.ingest.stored()));
        assert!(numbers.len() > 4, "{numbers:?}");
        let paths = json_of(&demo.answer("GET", "/api/paths", b""));
        assert!(paths.as_array().unwrap().iter().any(|one| one["path"] == json!(["data", "country"])));

        // An export gives the events asked for, one per line, and leaves out those it does not have.
        let export = demo.answer("POST", "/api/export", b"[0, 1, 2, 999999999]");
        assert_eq!((export.status, export.events), (200, Some(3)));
        assert_eq!(String::from_utf8(export.body).unwrap().lines().count(), 3);

        // Nothing can be changed.
        assert_eq!(demo.answer("PUT", "/api/sets", b"[]").status, 403);
        assert_eq!(demo.answer("POST", "/events", b"{}").status, 403);
    }

    /// The page and the demo must agree: a new request in the page needs an answer here.
    #[test]
    fn answers_each_request_of_the_page() {
        let (demo, _) = started(MINUTE, 30.0 * MINUTE);
        let page = include_str!("../../server/ui/index.html");
        let paths: std::collections::BTreeSet<&str> = page
            .match_indices("fetch('/api/")
            .map(|(at, start)| {
                let rest = &page[at + start.len() - "/api/".len()..];
                &rest[..rest.find(|c| c == '\'' || c == '?').unwrap()]
            })
            .collect();
        assert!(paths.len() >= 10, "{paths:?}");
        for path in paths {
            if path == "/api/stream" {
                continue; // demo.js answers it
            }
            let target = if path.ends_with('/') { format!("{path}0") } else { path.to_string() };
            let answered = ["GET", "POST", "PUT"].iter().any(|method| demo.answer(method, &target, b"[]").status != 404);
            assert!(answered, "the page asks for {path}, and the demo has no answer");
        }
        assert!(include_str!("../web/demo.js").contains("'/api/stream'"));
    }

    #[test]
    fn drops_old_events_and_starts_the_frames_again() {
        let keep = 2.0 * MINUTE;
        let (mut demo, now) = started(keep, keep);
        let oldest = demo.rows.front().unwrap().seq;

        // A minute later, the first minute of events is older than `keep`.
        demo.tick(now + MINUTE);
        assert_eq!(demo.epoch(), 1);
        assert!(demo.rows.front().unwrap().seq > oldest);
        assert!(demo.rows.iter().all(|row| row.time >= now + MINUTE - keep));
        assert_eq!(demo.answer("GET", &format!("/api/event/{oldest}"), b"").status, 404);

        // The new log holds exactly the kept events, and so does the index.
        let mut engine = Engine::default();
        engine.ingest(demo.log());
        assert_eq!(engine.total(), demo.rows.len());
        let q = encode(&json!([{ "path": ["data", "currency"], "value": "GBP" }]).to_string());
        let numbers: Vec<u32> = demo.answer("GET", &format!("/api/match?q={q}"), b"").body.chunks(4).map(|four| u32::from_le_bytes(four.try_into().unwrap())).collect();
        assert_eq!(numbers[0], 1);
    }

    #[test]
    fn starts_again_after_a_long_gap() {
        let (mut demo, now) = started(MINUTE, 5.0 * MINUTE);
        let later = now + 60.0 * MINUTE;
        demo.tick(later);
        assert_eq!(demo.epoch(), 1);
        assert!(demo.rows.front().unwrap().time >= later - MINUTE - 1.0);
    }
}
