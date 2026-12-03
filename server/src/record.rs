//! Plain JSON records: a line that is JSON but not a CloudEvent, as in an archive in an S3
//! bucket, the output of Amazon Data Firehose, or a log file. `streamview serve` and
//! `POST /events` make a CloudEvent of each one, so that it shows on the timeline.
//!
//! Three things must come from the record: what kind of event it is, when it occurred,
//! and which other events it belongs with. The options `--type-field`, `--time-field` and
//! `--correlation-field` name the fields. Without them, the usual names are tried.

use crate::time;
use crate::webhook::{body_type, dig};
use serde_json::{json, Map, Value};
use std::collections::hash_map::DefaultHasher;
use std::collections::HashMap;
use std::hash::{Hash, Hasher};

/// How `serve` was told to read records.
#[derive(Default)]
pub struct Mapping {
    /// `--type TEXT`: all records have this type.
    pub fixed_type: Option<String>,
    pub type_fields: Vec<String>,
    pub time_fields: Vec<String>,
    pub correlation_fields: Vec<String>,
    /// `--icon-field NAME`: the field of a record that has the icon of its lane.
    pub icon_fields: Vec<String>,
}

/// Fields that usually hold the time of a record, when `--time-field` does not say.
const TIME_FIELDS: [&str; 8] = ["time", "timestamp", "@timestamp", "ts", "eventTime", "event_time", "occurred_at", "occurredAt"];

/// A comma-separated option as a list.
pub fn list(text: Option<&str>) -> Vec<String> {
    text.into_iter().flat_map(|text| text.split(',')).map(|part| part.trim().to_string()).filter(|part| !part.is_empty()).collect()
}

/// Reads a time: text as in RFC 3339, or a number of seconds, milliseconds, microseconds
/// or nanoseconds since 1970. Returns milliseconds.
pub fn parse_time(value: &Value) -> Option<f64> {
    let number = |n: f64| match n {
        n if n >= 1e17 => Some(n / 1e6),
        n if n >= 1e14 => Some(n / 1e3),
        n if n >= 1e11 => Some(n),
        n if n >= 1e8 => Some(n * 1e3),
        _ => None,
    };
    match value {
        Value::Number(n) => number(n.as_f64()?),
        Value::String(text) => {
            let text = text.trim();
            // A time with no zone is read as UTC.
            time::parse_rfc3339(text).or_else(|| time::parse_rfc3339(&format!("{text}Z"))).or_else(|| number(text.parse().ok()?))
        }
        _ => None,
    }
}

/// Follows `a.b.c` into the record, to a value of any kind.
fn find<'a>(record: &'a Value, path: &str) -> Option<&'a Value> {
    record.get(path).or_else(|| path.split('.').try_fold(record, |at, key| at.get(key)))
}

/// The JSON values in one line. Firehose and others write records one after the other
/// with nothing between them, so one line can hold many.
fn values(line: &str) -> Option<Vec<Value>> {
    serde_json::Deserializer::from_str(line).into_iter::<Value>().collect::<Result<Vec<_>, _>>().ok()
}

/// Makes CloudEvents of the records in a line that `Ingest::accept` refused. `origin` is
/// where the line came from (a file name, `stdin` or `events`); `seen` counts equal
/// records, so that each gets an ID of its own. Returns `None` if the line is not records.
pub fn wrap(line: &str, origin: &str, mapping: &Mapping, seen: &mut HashMap<u64, u32>) -> Option<Vec<String>> {
    let found = values(line)?;
    let mut events = Vec::with_capacity(found.len());
    for value in found {
        let Value::Object(fields) = &value else { return None };
        // Something that says it is a CloudEvent but is not complete is an error, not a record.
        if fields.contains_key("specversion") {
            return None;
        }
        let complete = ["id", "source", "type"].iter().all(|key| fields.get(*key).and_then(Value::as_str).map_or(false, |text| !text.is_empty()));
        events.push(if complete { value.to_string() } else { wrap_one(&value, origin, mapping, seen) });
    }
    (!events.is_empty()).then_some(events)
}

fn wrap_one(record: &Value, origin: &str, mapping: &Mapping, seen: &mut HashMap<u64, u32>) -> String {
    // The ID comes from the content. When the same file is read again, each record gets
    // the ID that it had, and the server keeps one copy.
    let text = record.to_string();
    let mut hasher = DefaultHasher::new();
    text.hash(&mut hasher);
    let hash = hasher.finish();

    let stem = origin.rsplit('/').next().unwrap_or(origin).split('.').next().filter(|stem| !stem.is_empty()).unwrap_or("record");
    let kind = mapping
        .fixed_type
        .clone()
        .or_else(|| mapping.type_fields.iter().find_map(|path| dig(record, path).or_else(|| find(record, path).and_then(Value::as_str).map(String::from))))
        .or_else(|| body_type(record))
        .unwrap_or_else(|| if matches!(origin, "stdin" | "events") { "record".into() } else { stem.to_string() });
    let when = mapping.time_fields.iter().find_map(|path| find(record, path).and_then(parse_time)).or_else(|| TIME_FIELDS.iter().find_map(|name| record.get(name).and_then(parse_time)));

    // A record with a time of its own and the same text as an earlier one is the same event:
    // a command that asks an API again and again gives the same records many times. Without
    // a time, two equal records are two events, such as two equal lines of a log.
    let copy = if when.is_some() { 0 } else { std::mem::replace(seen.entry(hash).or_insert(0), 0) };
    if when.is_none() {
        *seen.entry(hash).or_insert(0) = copy + 1;
    }
    let id = if copy == 0 { format!("rec-{hash:016x}") } else { format!("rec-{hash:016x}-{copy}") };

    let mut event = Map::new();
    event.insert("specversion".into(), json!("1.0"));
    event.insert("id".into(), json!(id));
    event.insert("source".into(), json!(format!("/{origin}")));
    event.insert("type".into(), json!(kind));
    // With no time in the record, the server gives the event its arrival time.
    if let Some(when) = when {
        event.insert("time".into(), json!(time::format_rfc3339(when)));
    }
    if let Some(correlation) = mapping.correlation_fields.iter().find_map(|path| dig(record, path)) {
        event.insert("correlationid".into(), json!(correlation));
    }
    if let Some(icon) = mapping.icon_fields.iter().find_map(|path| dig(record, path)) {
        event.insert("icon".into(), json!(icon));
    }
    if let Some(trace) = record.get("traceparent").and_then(Value::as_str) {
        event.insert("traceparent".into(), json!(trace));
    }
    event.insert("datacontenttype".into(), json!("application/json"));
    event.insert("data".into(), record.clone());
    Value::Object(event).to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn one(line: &str, origin: &str, mapping: &Mapping) -> Value {
        let made = wrap(line, origin, mapping, &mut HashMap::new()).unwrap();
        assert_eq!(made.len(), 1);
        serde_json::from_str(&made[0]).unwrap()
    }

    #[test]
    fn a_record_becomes_an_event_with_its_own_time() {
        let mapping = Mapping { type_fields: list(Some("meta.kind")), time_fields: list(Some("meta.at")), correlation_fields: list(Some("orderId, order.id")), ..Mapping::default() };
        let made = one(r#"{"meta":{"kind":"order.placed","at":"2026-12-01T10:00:00Z"},"order":{"id":7}}"#, "orders.jsonl", &mapping);
        assert_eq!((&made["type"], &made["time"], &made["correlationid"]), (&json!("order.placed"), &json!("2026-12-01T10:00:00.000Z"), &json!("7")));
        assert_eq!(made["source"], "/orders.jsonl");
        assert_eq!(made["data"]["order"]["id"], 7);
        assert!(made.get("broker").is_none());
    }

    #[test]
    fn the_usual_fields_are_found_without_options() {
        let made = one(r#"{"detail-type":"Order Placed","time":"2026-12-01T10:00:00Z","detail":{}}"#, "stdin", &Mapping::default());
        assert_eq!((&made["type"], &made["time"]), (&json!("order_placed"), &json!("2026-12-01T10:00:00.000Z")));
        // Nothing says the type: the file name does, or `record`.
        assert_eq!(one(r#"{"n":1}"#, "archive/payments.2026.ndjson", &Mapping::default())["type"], "payments");
        assert_eq!(one(r#"{"n":1}"#, "stdin", &Mapping::default())["type"], "record");
        assert!(one(r#"{"n":1}"#, "stdin", &Mapping::default()).get("time").is_none());
        let fixed = Mapping { fixed_type: Some("audit".into()), ..Mapping::default() };
        assert_eq!(one(r#"{"type":"ignored"}"#, "stdin", &fixed)["type"], "audit");
    }

    #[test]
    fn times_are_read_in_the_usual_forms() {
        let at = time::parse_rfc3339("2026-12-01T10:00:00Z").unwrap();
        for value in [json!("2026-12-01T10:00:00Z"), json!("2026-12-01 10:00:00"), json!("2026-12-01T11:00:00+01:00"), json!(at / 1000.0), json!(at), json!(at * 1e3), json!(at * 1e6), json!((at as u64).to_string())] {
            assert_eq!(parse_time(&value), Some(at), "{value}");
        }
        for value in [json!("soon"), json!(12), json!(true), json!(null)] {
            assert_eq!(parse_time(&value), None, "{value}");
        }
    }

    #[test]
    fn one_line_can_hold_many_records_and_equal_records_get_their_own_ids() {
        let mut seen = HashMap::new();
        let made = wrap(r#"{"event":"a"}{"event":"b"} {"event":"a"}"#, "stdin", &Mapping::default(), &mut seen).unwrap();
        let ids: Vec<Value> = made.iter().map(|event| serde_json::from_str::<Value>(event).unwrap()["id"].clone()).collect();
        assert_eq!(made.len(), 3);
        assert!(ids[0] != ids[1] && ids[0] != ids[2]);
        assert_eq!(ids[2].as_str().unwrap(), format!("{}-1", ids[0].as_str().unwrap()));
        // With a time of their own, two equal records are one event.
        let timed = wrap(r#"{"event":"a","ts":1796119690000}{"event":"a","ts":1796119690000}"#, "stdin", &Mapping::default(), &mut seen).unwrap();
        assert_eq!(serde_json::from_str::<Value>(&timed[0]).unwrap()["id"], serde_json::from_str::<Value>(&timed[1]).unwrap()["id"]);
        // The same records in a new run get the same IDs.
        let again = wrap(r#"{"event":"a"}"#, "stdin", &Mapping::default(), &mut HashMap::new()).unwrap();
        assert_eq!(serde_json::from_str::<Value>(&again[0]).unwrap()["id"], ids[0]);
    }

    #[test]
    fn what_is_not_a_record_stays_refused() {
        let mut seen = HashMap::new();
        for line in ["not json", "[1,2]", "42", r#"{"specversion":"1.0","type":"no id or source"}"#, r#"{"a":1} trailing"#] {
            assert!(wrap(line, "stdin", &Mapping::default(), &mut seen).is_none(), "{line}");
        }
        // A CloudEvent next to a record on one line stays as it is.
        let made = wrap(r#"{"id":"1","source":"/s","type":"t"}{"n":1}"#, "stdin", &Mapping::default(), &mut seen).unwrap();
        assert_eq!(made[0], r#"{"id":"1","source":"/s","type":"t"}"#);
    }
}
