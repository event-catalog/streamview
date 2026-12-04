//! Turns CloudEvents into the engine's stream.
//!
//! For each event this decides its channel (one per `type`), its time, its correlation
//! id, which `data` fields are worth filtering on, and whether its shape has drifted
//! from what that type normally looks like. The result is a frame for the browser's
//! engine and a row for the store.

use crate::index::Index;
use crate::time;
use serde_json::{Map, Value};
use std::cmp::Ordering;
use std::collections::hash_map::DefaultHasher;
use std::collections::{BTreeMap, BinaryHeap, HashMap, HashSet};
use std::hash::{Hash, Hasher};
use std::time::Instant;
use streamview_engine::{frame, ABSENT, NO_CORRELATION};

/// Events are held this long so that slightly out-of-order ones can be put in order.
const REORDER_MS: f64 = 1500.0;
/// A type's first events define its normal shape.
const LEARNING_EVENTS: u32 = 20;
/// A clock that is some minutes fast is usual. A time further ahead than this is an error
/// in the event, and the event gets its arrival time instead.
const FUTURE_MS: f64 = 5.0 * 60.0 * 1000.0;
const MAX_FIELDS: usize = 16;
/// A field with more distinct values than this is an identifier, not a category.
const MAX_VALUES: usize = 24;
const MAX_VALUE_LENGTH: usize = 48;

/// `--icon`: the icon of each lane whose events do not ask for one.
pub static DEFAULT_ICON: std::sync::OnceLock<String> = std::sync::OnceLock::new();

/// The icon that an event asks for with its `icon` attribute, if the page can show it:
/// the address of an image (`https:`, `http:`, or a `data:image/` address), the name of
/// one of the icons of the page, or one or two characters, such as an emoji.
pub fn icon_value(text: &str) -> Option<&str> {
    let text = text.trim();
    let image = (text.starts_with("https://") || text.starts_with("http://")) && text.len() <= 2000 || text.starts_with("data:image/") && text.len() <= 60_000;
    // An emoji can be many code points: a flag, or a person with a skin tone.
    let short = !text.is_empty() && text.len() <= 40 && text.chars().count() <= 12 && !text.contains(|c: char| c.is_control() || c == '<' || c == ':' || c == '/');
    (image || short).then_some(text)
}

/// A row for the store.
pub struct Stored {
    pub seq: u32,
    pub time: f64,
    pub kind: String,
    pub violation: Option<String>,
    pub body: String,
}

#[derive(Default, Clone, Copy)]
pub struct Stats {
    pub received: u64,
    pub rejected: u64,
    pub late: u64,
    /// Events with a time too far in the future, which got their arrival time instead.
    pub future: u64,
    /// Events seen before, by source and id, and so ignored.
    pub duplicates: u64,
}

struct Pending {
    time: f64,
    order: u64,
    event: Map<String, Value>,
    body: String,
}

// Ordered so that a max-heap pops the earliest time first.
impl Ord for Pending {
    fn cmp(&self, other: &Pending) -> Ordering {
        other.time.total_cmp(&self.time).then(other.order.cmp(&self.order))
    }
}
impl PartialOrd for Pending {
    fn partial_cmp(&self, other: &Pending) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}
impl PartialEq for Pending {
    fn eq(&self, other: &Pending) -> bool {
        self.cmp(other) == Ordering::Equal
    }
}
impl Eq for Pending {}

#[derive(Default)]
struct FieldState {
    values: HashMap<String, u8>,
    /// Too many distinct values: no longer sent.
    dropped: bool,
}

struct Shape {
    kind: &'static str,
    seen: u32,
}

#[derive(Default)]
struct ChannelState {
    fields: Vec<FieldState>,
    field_index: HashMap<String, usize>,
    events: u32,
    /// The icon that the page has for this lane.
    icon: String,
    /// What `data` normally contains for this type, learned from its first events.
    shape: BTreeMap<String, Shape>,
}

fn kind_of(value: &Value) -> &'static str {
    match value {
        Value::Null => "null",
        Value::Bool(_) => "boolean",
        Value::Number(_) => "number",
        Value::String(_) => "string",
        Value::Array(_) => "array",
        Value::Object(_) => "object",
    }
}

impl ChannelState {
    /// Learns the shape from the first events, then reports every way a later event differs
    /// from it: "field: what is different", with "; " between them.
    fn check_shape(&mut self, data: &Map<String, Value>) -> Option<String> {
        self.events += 1;
        if self.events <= LEARNING_EVENTS {
            for (key, value) in data {
                let shape = self.shape.entry(key.clone()).or_insert(Shape { kind: kind_of(value), seen: 0 });
                shape.seen += 1;
            }
            return None;
        }
        let mut differences = Vec::new();
        for (key, value) in data {
            match self.shape.get(key) {
                None => differences.push(format!("{key}: field is not in this type's usual shape")),
                Some(shape) if !value.is_null() && kind_of(value) != shape.kind => {
                    differences.push(format!("{key}: usually {}, sent as {}", shape.kind, kind_of(value)));
                }
                _ => {}
            }
        }
        for (key, shape) in &self.shape {
            if shape.seen == LEARNING_EVENTS && !data.contains_key(key) {
                differences.push(format!("{key}: usually present, missing"));
            }
        }
        (!differences.is_empty()).then(|| differences.join("; "))
    }
}

#[derive(Default)]
pub struct Ingest {
    channels: Vec<ChannelState>,
    by_type: HashMap<String, u16>,
    /// Correlation text, hashed, to the engine's number for it. Every lone trace id lands
    /// here too, so the text itself is not kept.
    correlations: HashMap<u64, u32>,
    /// A hash of (source, id) for every event taken, which CloudEvents says is unique.
    /// Delivery is at least once, and a restarted source re-reads history, so repeats arrive.
    seen: HashSet<u64>,
    buffer: BinaryHeap<Pending>,
    /// The latest event time seen so far.
    newest: f64,
    /// The time of the latest event that the page has, stored or new. The page asks for it
    /// before it loads, to know if the events reach the present.
    latest: f64,
    /// The time of the last event released; later releases never go below it.
    released: f64,
    arrived: Option<Instant>,
    order: u64,
    next_seq: u32,
    pub stats: Stats,
    /// While set, no event is released: an input that is not in time order is read to its
    /// end first, and then all its events come out in order.
    pub hold: bool,
    /// Every value of every event, for the filters on fields that have many values.
    pub index: Index,
}

/// What a release produced: frames for the browsers and rows for the store.
#[derive(Default)]
pub struct Released {
    pub frames: Vec<u8>,
    pub rows: Vec<Stored>,
}

fn hash_text(text: &str) -> u64 {
    let mut hasher = DefaultHasher::new();
    text.hash(&mut hasher);
    hasher.finish()
}

fn identity(event: &Map<String, Value>) -> u64 {
    let mut hasher = DefaultHasher::new();
    (text(event, "source"), text(event, "id")).hash(&mut hasher);
    hasher.finish()
}

fn text<'a>(event: &'a Map<String, Value>, key: &str) -> Option<&'a str> {
    event.get(key)?.as_str().filter(|value| !value.is_empty())
}

impl Ingest {
    /// Takes one CloudEvent as JSON text. It is held briefly, then comes out of `release`.
    pub fn accept(&mut self, body: &str) -> Result<(), String> {
        self.stats.received += 1;
        let event = match serde_json::from_str::<Value>(body) {
            Ok(Value::Object(event)) => event,
            Ok(_) => return self.reject("not a JSON object".into()),
            Err(error) => return self.reject(format!("not JSON: {error}")),
        };
        if let Some(missing) = ["id", "source", "type"].into_iter().find(|key| text(&event, key).is_none()) {
            return self.reject(format!("not a CloudEvent: no `{missing}`"));
        }
        if !self.seen.insert(identity(&event)) {
            self.stats.duplicates += 1;
            return Ok(());
        }
        // An event without a time, or with one that cannot be read, gets its arrival time.
        // So does an event with a time far in the future. Events come out in time order, and
        // none can be put before the last one: one event dated years ahead would hold every
        // later event at its own time.
        let now = time::now_ms();
        let time = match text(&event, "time").and_then(time::parse_rfc3339) {
            Some(time) if time > now + FUTURE_MS => {
                self.stats.future += 1;
                now
            }
            Some(time) => time,
            None => now,
        };
        self.newest = self.newest.max(time);
        self.arrived = Some(Instant::now());
        self.order += 1;
        self.buffer.push(Pending { time, order: self.order, event, body: body.to_string() });
        Ok(())
    }

    fn reject(&mut self, reason: String) -> Result<(), String> {
        self.stats.rejected += 1;
        Err(reason)
    }

    /// True when events have been waiting with nothing new arriving to push them out.
    pub fn is_idle_with_backlog(&self) -> bool {
        !self.hold && !self.buffer.is_empty() && self.arrived.map_or(false, |at| at.elapsed().as_secs_f64() * 1000.0 > REORDER_MS)
    }

    /// Releases events in time order. Without `all`, the newest are kept back in case
    /// earlier ones are still on their way.
    pub fn release(&mut self, all: bool) -> Released {
        let mut released = Released::default();
        if self.hold && !all {
            return released;
        }
        while self.buffer.peek().map_or(false, |pending| all || pending.time <= self.newest - REORDER_MS) {
            let pending = self.buffer.pop().unwrap();
            let seq = self.next_seq;
            self.process(seq, pending.time, &pending.event, pending.body, &mut released);
        }
        released
    }

    /// Forgets every event taken so far, but keeps what waits in the reorder buffer, the
    /// counters, and the next sequence number. The caller then replays the events it keeps.
    pub fn forget(&mut self) {
        let buffer = std::mem::take(&mut self.buffer);
        // `released` starts again at zero: the replay moves it back up to the last stored event.
        *self = Ingest { buffer, newest: self.newest, latest: self.latest, arrived: self.arrived, order: self.order, next_seq: self.next_seq, stats: self.stats, hold: self.hold, ..Ingest::default() };
    }

    /// Re-applies a stored event at startup. Returns its frames only.
    pub fn replay(&mut self, seq: u32, time: f64, body: String) -> Vec<u8> {
        let mut released = Released::default();
        if let Ok(Value::Object(event)) = serde_json::from_str::<Value>(&body) {
            self.seen.insert(identity(&event));
            self.process(seq, time, &event, body, &mut released);
        }
        released.frames
    }

    pub fn correlation_id(&self, value: &str) -> Option<u32> {
        self.correlations.get(&hash_text(value)).copied()
    }

    pub fn latest(&self) -> f64 {
        self.latest
    }

    pub fn stored(&self) -> u32 {
        self.next_seq
    }

    /// The number of lanes, for telemetry.
    pub fn lanes(&self) -> usize {
        self.channels.len()
    }

    /// The number of different event types, for telemetry.
    pub fn types(&self) -> usize {
        self.by_type.len()
    }

    fn process(&mut self, seq: u32, time: f64, event: &Map<String, Value>, body: String, out: &mut Released) {
        let kind = text(event, "type").unwrap_or("unknown");
        self.latest = self.latest.max(time);
        // An event later than the reorder window allows is placed at the last released time.
        if time < self.released {
            self.stats.late += 1;
        }
        let time = time.max(self.released);
        self.released = time;
        self.next_seq = self.next_seq.max(seq + 1);

        // A lane is one type on one topic, subject or queue. The same type on two topics
        // (an orders topic and its dead-letter topic, for example) is two lanes, and each
        // learns its own usual shape.
        let (broker, address) = (text(event, "broker").unwrap_or(""), text(event, "channel").unwrap_or(""));
        let key = format!("{kind}\u{0}{broker}\u{0}{address}");
        let channel = match self.by_type.get(&key) {
            Some(&index) => index,
            None => {
                let index = self.channels.len() as u16;
                self.channels.push(ChannelState::default());
                self.by_type.insert(key, index);
                out.frames.extend(frame::channel(index, kind, broker, address, text(event, "source").unwrap_or("")));
                if let Some(icon) = DEFAULT_ICON.get() {
                    self.channels[index as usize].icon = icon.clone();
                    out.frames.extend(frame::icon(index, icon));
                }
                index
            }
        };
        // An event can ask for an icon for its lane. The last one that asks gets it.
        if let Some(icon) = text(event, "icon").and_then(icon_value).filter(|&icon| icon != self.channels[channel as usize].icon) {
            self.channels[channel as usize].icon = icon.to_string();
            out.frames.extend(frame::icon(channel, icon));
        }

        // The official tracing extension carries a trace id; many producers add their own id.
        let correlation = text(event, "correlationid")
            .or_else(|| text(event, "traceparent").and_then(|trace| trace.get(3..35)))
            .map_or(NO_CORRELATION, |value| {
                let next = self.correlations.len() as u32;
                *self.correlations.entry(hash_text(value)).or_insert(next)
            });

        self.index.add(channel as usize, seq, event);

        let state = &mut self.channels[channel as usize];
        let mut violation = None;
        if let Some(Value::Object(data)) = event.get("data") {
            violation = state.check_shape(data);
            for (key, value) in data {
                let value = match value {
                    Value::String(value) if value.len() <= MAX_VALUE_LENGTH => value.clone(),
                    Value::Bool(value) => value.to_string(),
                    _ => continue,
                };
                let field = match state.field_index.get(key) {
                    Some(&field) => field,
                    None if state.fields.len() < MAX_FIELDS => {
                        let field = state.fields.len();
                        state.fields.push(FieldState::default());
                        state.field_index.insert(key.clone(), field);
                        out.frames.extend(frame::field(channel, field as u8, key));
                        field
                    }
                    None => continue,
                };
                let field_state = &mut state.fields[field];
                if field_state.dropped || field_state.values.contains_key(&value) {
                    continue;
                }
                if field_state.values.len() == MAX_VALUES {
                    field_state.dropped = true;
                    out.frames.extend(frame::hide_field(channel, field as u8));
                    continue;
                }
                let index = field_state.values.len() as u8;
                out.frames.extend(frame::value(channel, field as u8, index, &value));
                field_state.values.insert(value, index);
            }
        }

        let mut values = vec![ABSENT; state.fields.len()];
        if let Some(Value::Object(data)) = event.get("data") {
            for (key, value) in data {
                let Some(&field) = state.field_index.get(key) else { continue };
                let field_state = &state.fields[field];
                if field_state.dropped {
                    continue;
                }
                let found = match value {
                    Value::String(value) => field_state.values.get(value.as_str()),
                    Value::Bool(value) => field_state.values.get(if *value { "true" } else { "false" }),
                    _ => None,
                };
                if let Some(&index) = found {
                    values[field] = index;
                }
            }
        }

        out.frames.extend(frame::event(channel, time, seq, correlation, violation.is_some(), &values));
        out.rows.push(Stored { seq, time, kind: kind.to_string(), violation, body });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use streamview_engine::Engine;

    fn event(id: u32, kind: &str, second: u32, data: &str) -> String {
        format!(
            r#"{{"specversion":"1.0","id":"e{id}","source":"/orders","type":"{kind}","time":"2026-11-30T13:00:{second:02}Z","broker":"kafka","channel":"orders","correlationid":"ord_{}","data":{data}}}"#,
            id / 2
        )
    }

    #[test]
    fn an_event_can_ask_for_the_icon_of_its_lane() {
        assert_eq!(icon_value("https://example.com/logo.svg"), Some("https://example.com/logo.svg"));
        assert_eq!(icon_value("data:image/svg+xml,%3Csvg/%3E"), Some("data:image/svg+xml,%3Csvg/%3E"));
        assert_eq!(icon_value(" 🪵 "), Some("🪵"));
        assert_eq!(icon_value("kafka"), Some("kafka"));
        assert_eq!(icon_value("DB"), Some("DB"));
        // Not an image, and not short text.
        for bad in ["javascript:alert(1)", "data:text/html,<p>", "<svg/>", "file:///etc/passwd", "", "a text that is much too long for an icon in a small box"] {
            assert_eq!(icon_value(bad), None, "{bad}");
        }

        let mut ingest = Ingest::default();
        let mut engine = Engine::default();
        let send = |ingest: &mut Ingest, id: u32, kind: &str, icon: &str| {
            let icon = if icon.is_empty() { String::new() } else { format!(r#","icon":"{icon}""#) };
            ingest.accept(&format!(r#"{{"specversion":"1.0","id":"i{id}","source":"/app","type":"{kind}","time":"2026-11-30T13:00:{id:02}Z"{icon},"data":{{}}}}"#)).unwrap();
        };
        send(&mut ingest, 0, "app.log", "🪵");
        send(&mut ingest, 1, "app.log", "");
        send(&mut ingest, 2, "db.query", "https://example.com/db.png");
        send(&mut ingest, 3, "plain", "");
        send(&mut ingest, 4, "bad", "javascript:alert(1)");
        engine.ingest(&ingest.release(true).frames);
        let meta: serde_json::Value = serde_json::from_str(&engine.meta_json()).unwrap();
        let icons: Vec<&str> = meta.as_array().unwrap().iter().map(|lane| lane["icon"].as_str().unwrap()).collect();
        assert_eq!(icons, ["🪵", "https://example.com/db.png", "", ""]);
        // A later event changes the icon of its lane.
        send(&mut ingest, 5, "app.log", "📜");
        engine.ingest(&ingest.release(true).frames);
        let meta: serde_json::Value = serde_json::from_str(&engine.meta_json()).unwrap();
        assert_eq!(meta[0]["icon"], "📜");
    }

    #[test]
    fn cloud_events_become_an_engine_stream() {
        let mut ingest = Ingest::default();
        let mut engine = Engine::default();
        let mut rows = Vec::new();
        for id in 0..60 {
            let total = if id == 50 { "\"12.50\"" } else { "12.5" };
            let extra = if id == 52 { r#","debug":true"# } else { "" };
            let data = format!(r#"{{"total":{total},"country":"{}"{extra}}}"#, ["GB", "IE"][id as usize % 2]);
            ingest.accept(&event(id, "orders.placed", id % 60, &data)).unwrap();
        }
        assert!(ingest.accept("{\"type\":\"x\"}").is_err());
        assert!(ingest.accept("not json").is_err());
        assert_eq!((ingest.stats.received, ingest.stats.rejected), (62, 2));

        // Only events older than the reorder window come out until everything is flushed.
        let early = ingest.release(false);
        engine.ingest(&early.frames);
        assert!(!early.rows.is_empty() && early.rows.len() < 60);
        let rest = ingest.release(true);
        engine.ingest(&rest.frames);
        rows.extend(early.rows);
        rows.extend(rest.rows);

        assert_eq!((rows.len(), engine.total(), ingest.stored()), (60, 60, 60));
        assert!(rows.windows(2).all(|pair| pair[0].time <= pair[1].time && pair[0].seq + 1 == pair[1].seq));
        let violations: Vec<&str> = rows.iter().filter_map(|row| row.violation.as_deref()).collect();
        assert_eq!(violations, ["total: usually number, sent as string", "debug: field is not in this type's usual shape"]);
        assert!(engine.meta_json().contains(r#""name":"country","values":["GB","IE"]"#), "{}", engine.meta_json());
        assert_eq!(ingest.correlation_id("ord_7"), Some(7));
        assert_eq!(engine.follow(7), 2);
    }

    #[test]
    fn an_event_dated_far_in_the_future_gets_its_arrival_time() {
        let mut ingest = Ingest::default();
        let at = |id: u32, time: &str| format!(r#"{{"specversion":"1.0","id":"f{id}","source":"/s","type":"t","time":"{time}"}}"#);
        ingest.accept(&at(0, "2099-01-01T00:00:00Z")).unwrap();
        for id in 1..10 {
            ingest.accept(&at(id, "2026-11-30T13:00:00Z")).unwrap();
        }
        let rows = ingest.release(true).rows;
        assert_eq!((rows.len(), ingest.stats.future, ingest.stats.late), (10, 1, 0));
        // The nine usual events keep their own time. The one from 2099 is at "now", after them.
        let usual = time::parse_rfc3339("2026-11-30T13:00:00Z").unwrap();
        assert_eq!(rows.iter().filter(|row| row.time == usual).count(), 9);
        assert!(rows.iter().all(|row| row.time <= time::now_ms()));
    }

    #[test]
    fn every_difference_in_shape_is_reported() {
        let mut ingest = Ingest::default();
        for id in 0..25 {
            let data = if id == 22 { r#"{"total":"12.50","debug":true}"# } else { r#"{"total":12.5,"currency":"GBP"}"# };
            ingest.accept(&event(id, "orders.placed", id, data)).unwrap();
        }
        let rows = ingest.release(true).rows;
        let violations: Vec<&str> = rows.iter().filter_map(|row| row.violation.as_deref()).collect();
        assert_eq!(violations.len(), 1);
        let mut found: Vec<&str> = violations[0].split("; ").collect();
        found.sort();
        assert_eq!(found, ["currency: usually present, missing", "debug: field is not in this type's usual shape", "total: usually number, sent as string"]);
    }

    #[test]
    fn the_same_type_on_two_topics_is_two_lanes() {
        let mut ingest = Ingest::default();
        let mut engine = Engine::default();
        let on = |id: u32, topic: &str| format!(r#"{{"specversion":"1.0","id":"t{id}","source":"/s","type":"order.created","broker":"kafka","channel":"{topic}","time":"2026-11-30T13:00:00Z"}}"#);
        for id in 0..6 {
            ingest.accept(&on(id, ["orders", "orders.dlq"][id as usize % 2])).unwrap();
        }
        engine.ingest(&ingest.release(true).frames);
        let meta = engine.meta_json();
        assert_eq!(meta.matches(r#""type":"order.created""#).count() + meta.matches(r#""name":"order.created""#).count() > 0, true, "{meta}");
        assert!(meta.contains("orders.dlq") && ingest.channels.len() == 2, "{meta}");
    }

    #[test]
    fn an_event_seen_before_is_ignored() {
        let mut ingest = Ingest::default();
        for _ in 0..3 {
            ingest.accept(&event(1, "orders.placed", 1, "{}")).unwrap();
        }
        ingest.accept(&event(2, "orders.placed", 2, "{}")).unwrap();
        assert_eq!((ingest.release(true).rows.len(), ingest.stats.duplicates), (2, 2));

        // After a restart, what was stored still counts as seen.
        let mut restarted = Ingest::default();
        restarted.replay(0, 0.0, event(1, "orders.placed", 1, "{}"));
        restarted.accept(&event(1, "orders.placed", 1, "{}")).unwrap();
        assert_eq!((restarted.release(true).rows.len(), restarted.stats.duplicates), (0, 1));
    }

    #[test]
    fn replay_rebuilds_the_same_stream() {
        let mut first = Ingest::default();
        for id in 0..40 {
            first.accept(&event(id, ["orders.placed", "payments.captured"][id as usize % 2], id, r#"{"method":"card"}"#)).unwrap();
        }
        let released = first.release(true);

        let mut second = Ingest::default();
        let mut frames = Vec::new();
        for row in released.rows {
            frames.extend(second.replay(row.seq, row.time, row.body));
        }
        assert_eq!(frames, released.frames);
        assert_eq!(second.stored(), 40);
    }

    #[test]
    fn a_field_with_too_many_values_is_dropped() {
        let mut ingest = Ingest::default();
        for id in 0..40 {
            ingest.accept(&event(id, "orders.placed", id, &format!(r#"{{"orderId":"o{id}","country":"GB"}}"#))).unwrap();
        }
        let mut engine = Engine::default();
        engine.ingest(&ingest.release(true).frames);
        let meta = engine.meta_json();
        assert!(meta.contains("country") && !meta.contains("orderId"), "{meta}");
    }
}
