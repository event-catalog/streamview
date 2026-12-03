//! An index of every value of every event, so that the page can filter on any field.
//!
//! The engine in the browser filters on the fields that have few different values. A
//! field such as a user ID has too many values for that. For those, the server keeps one
//! number for each value of each event: a 32-bit hash. The numbers of one field of one
//! lane are a column. To find the events where a field has a value, the server reads the
//! columns of that field and compares numbers. A column of a million events is four
//! megabytes, and to read it takes less than a millisecond.
//!
//! The index is in memory only. At a start, the server makes it again while it replays
//! the stored events.
//!
//! Two different values can have the same hash. For one comparison, the chance is one in
//! four thousand million. So a filter can, very rarely, show one event that it must not.

use serde_json::{Map, Value};
use std::collections::HashMap;
use std::hash::{BuildHasherDefault, Hasher};
use std::sync::atomic::{AtomicBool, Ordering};

/// `--no-index` turns the index off.
pub static ENABLED: AtomicBool = AtomicBool::new(true);

pub fn enabled() -> bool {
    ENABLED.load(Ordering::Relaxed)
}

/// The most fields that one lane can have in the index. A payload that uses IDs as the
/// names of fields would make a new column for each ID.
const MAX_PATHS: usize = 512;
/// The most values of one event that go in the index.
const MAX_LEAVES: usize = 128;
const MAX_DEPTH: usize = 8;
/// Only the start of a long text goes in the hash, with its length.
const HASHED_BYTES: usize = 256;
/// Attributes that the page filters in a different way, or that are different for each event.
const SKIPPED: [&str; 12] = ["specversion", "id", "time", "type", "source", "datacontenttype", "dataschema", "broker", "channel", "correlationid", "traceparent", "icon"];

/// The keys of the maps are hashes already.
#[derive(Default)]
struct Identity(u64);
impl Hasher for Identity {
    fn finish(&self) -> u64 {
        self.0
    }
    fn write(&mut self, bytes: &[u8]) {
        for &byte in bytes {
            self.0 = (self.0 << 8) | byte as u64;
        }
    }
    fn write_u64(&mut self, value: u64) {
        self.0 = value;
    }
}

const SEED: u64 = 0xcbf2_9ce4_8422_2325;
const PRIME: u64 = 0x0000_0100_0000_01b3;

fn mix(mut hash: u64, bytes: &[u8]) -> u64 {
    for &byte in bytes {
        hash ^= byte as u64;
        hash = hash.wrapping_mul(PRIME);
    }
    hash
}

/// The path to a field, one name at a time: `path_key(path_key(SEED, "data"), "userId")`.
fn path_key(path: u64, key: &str) -> u64 {
    mix(mix(path, key.as_bytes()), &[0xff])
}

/// The items of a list have the path of the list, and one more step. Their position is
/// not part of it: a filter finds a value at each position.
fn path_item(path: u64) -> u64 {
    mix(path, &[0xfe])
}

/// The number for one value. Never zero: in a column, zero is "no value".
fn value_hash(value: &Value) -> Option<u32> {
    let hash = match value {
        Value::String(text) => {
            let bytes = text.as_bytes();
            mix(mix(mix(SEED, b"s"), &bytes[..bytes.len().min(HASHED_BYTES)]), &(bytes.len() as u64).to_le_bytes())
        }
        Value::Bool(value) => mix(SEED, if *value { b"b1" } else { b"b0" }),
        Value::Number(number) => match (number.as_i64(), number.as_f64()) {
            (Some(whole), _) => mix(mix(SEED, b"i"), &whole.to_le_bytes()),
            // 12.0 and 12 are the same number for the page, which reads them with JavaScript.
            (None, Some(real)) if real.fract() == 0.0 && real.abs() < 9.0e15 => mix(mix(SEED, b"i"), &(real as i64).to_le_bytes()),
            (None, Some(real)) => mix(mix(SEED, b"f"), &real.to_bits().to_le_bytes()),
            _ => return None,
        },
        _ => return None,
    };
    let folded = (hash ^ (hash >> 32)) as u32;
    Some(folded.max(1))
}

/// The hashes of one field of one lane. `dense[i]` is for the event `start + i`. A value
/// that comes after a long time without one goes in `sparse`, and so does a second value
/// of the same event, which a list gives.
#[derive(Default)]
struct Column {
    start: u32,
    dense: Vec<u32>,
    /// (event, hash), by event.
    sparse: Vec<(u32, u32)>,
}

impl Column {
    fn push(&mut self, index: u32, hash: u32) {
        let next = self.start + self.dense.len() as u32;
        if index < next {
            self.sparse.push((index, hash));
            return;
        }
        let gap = (index - next) as usize;
        if gap <= 8 || gap <= self.dense.len() / 4 {
            self.dense.resize(self.dense.len() + gap, 0);
            self.dense.push(hash);
        } else {
            self.sparse.push((index, hash));
        }
    }

    fn has(&self, index: u32, hash: u32) -> bool {
        if index >= self.start && self.dense.get((index - self.start) as usize) == Some(&hash) {
            return true;
        }
        let from = self.sparse.partition_point(|&(event, _)| event < index);
        self.sparse[from..].iter().take_while(|&&(event, _)| event == index).any(|&(_, found)| found == hash)
    }

    /// Adds to `out` each event from `from` on that has this hash, in sequence.
    fn scan(&self, from: u32, hash: u32, out: &mut Vec<u32>) {
        let before = out.len();
        let begin = (from.saturating_sub(self.start) as usize).min(self.dense.len());
        let mut at = self.start as usize + begin;
        // Most blocks have no match. This form lets the compiler compare a block at one time.
        for block in self.dense[begin..].chunks(32) {
            if block.iter().fold(false, |any, &found| any | (found == hash)) {
                out.extend(block.iter().enumerate().filter(|(_, &found)| found == hash).map(|(offset, _)| (at + offset) as u32));
            }
            at += block.len();
        }
        let dense_end = out.len();
        let first = self.sparse.partition_point(|&(event, _)| event < from);
        out.extend(self.sparse[first..].iter().filter(|&&(_, found)| found == hash).map(|&(event, _)| event));
        if out.len() > dense_end {
            out[before..].sort_unstable();
            let mut kept = before;
            for read in before..out.len() {
                if read == before || out[read] != out[kept - 1] {
                    out[kept] = out[read];
                    kept += 1;
                }
            }
            out.truncate(kept);
        }
    }

    fn bytes(&self) -> usize {
        self.dense.capacity() * 4 + self.sparse.capacity() * 8
    }
}

#[derive(Default)]
struct Lane {
    /// The sequence number of each event, in the order of the engine: the event `i` of
    /// this lane here is the event `i` of this lane in the browser.
    seqs: Vec<u32>,
    columns: Vec<Column>,
    by_path: HashMap<u64, u32, BuildHasherDefault<Identity>>,
}

/// One "this field has this value".
#[derive(Clone, Copy)]
pub struct Criterion {
    path: u64,
    value: u32,
}

impl Criterion {
    /// `path` is the names from the top of the event to the field, for example
    /// `["data", "customer", "id"]`. A number in it is a position in a list.
    pub fn new(path: &[Value], value: &Value) -> Option<Criterion> {
        let mut hash = SEED;
        for step in path {
            hash = match step {
                Value::String(key) => path_key(hash, key),
                Value::Number(_) => path_item(hash),
                _ => return None,
            };
        }
        Some(Criterion { path: hash, value: value_hash(value)? })
    }
}

#[derive(Default)]
pub struct Index {
    lanes: Vec<Lane>,
    /// The (path, hash) of each value of the event that `add` works on.
    leaves: Vec<(u64, u32)>,
    /// The names of each path, for the search box: `["data", "customer", "id"]`. A list
    /// is a step with the number 0.
    names: HashMap<u64, Vec<Value>, BuildHasherDefault<Identity>>,
}

/// One field that has a value that a person typed: see `Index::find`.
pub struct Found {
    pub path: Vec<Value>,
    pub value: Value,
    pub events: u32,
}

/// The names of the path with the hash `wanted` in `value`. Only for a path that is new.
fn name_of(value: &Value, path: u64, depth: usize, wanted: u64, names: &mut Vec<Value>) -> bool {
    match value {
        Value::Object(map) if depth < MAX_DEPTH => map.iter().any(|(key, value)| {
            names.push(Value::String(key.clone()));
            let found = name_of(value, path_key(path, key), depth + 1, wanted, names);
            if !found {
                names.pop();
            }
            found
        }),
        Value::Array(items) if depth < MAX_DEPTH => {
            names.push(Value::from(0));
            let found = items.iter().any(|item| name_of(item, path_item(path), depth + 1, wanted, names));
            if !found {
                names.pop();
            }
            found
        }
        _ => path == wanted,
    }
}

fn walk(value: &Value, path: u64, depth: usize, leaves: &mut Vec<(u64, u32)>) {
    if leaves.len() >= MAX_LEAVES {
        return;
    }
    match value {
        Value::Object(map) if depth < MAX_DEPTH => {
            for (key, value) in map {
                walk(value, path_key(path, key), depth + 1, leaves);
            }
        }
        Value::Array(items) if depth < MAX_DEPTH => {
            let path = path_item(path);
            for item in items {
                walk(item, path, depth + 1, leaves);
            }
        }
        value => {
            if let Some(hash) = value_hash(value) {
                leaves.push((path, hash));
            }
        }
    }
}

impl Index {
    /// Adds one event. Call it for each event, in the order in which the engine gets them.
    pub fn add(&mut self, lane: usize, seq: u32, event: &Map<String, Value>) {
        if !enabled() {
            return;
        }
        if self.lanes.len() <= lane {
            self.lanes.resize_with(lane + 1, Lane::default);
        }
        self.leaves.clear();
        for (key, value) in event {
            if !SKIPPED.contains(&key.as_str()) {
                walk(value, path_key(SEED, key), 1, &mut self.leaves);
            }
        }
        let lane = &mut self.lanes[lane];
        let index = lane.seqs.len() as u32;
        lane.seqs.push(seq);
        for &(path, hash) in &self.leaves {
            let column = match lane.by_path.get(&path) {
                Some(&column) => column as usize,
                None if lane.columns.len() < MAX_PATHS => {
                    if !self.names.contains_key(&path) {
                        let mut names = Vec::new();
                        if event.iter().any(|(key, value)| {
                            names.clear();
                            names.push(Value::String(key.clone()));
                            !SKIPPED.contains(&key.as_str()) && name_of(value, path_key(SEED, key), 1, path, &mut names)
                        }) {
                            self.names.insert(path, names);
                        }
                    }
                    lane.by_path.insert(path, lane.columns.len() as u32);
                    lane.columns.push(Column { start: index, ..Column::default() });
                    lane.columns.len() - 1
                }
                None => continue,
            };
            lane.columns[column].push(index, hash);
        }
    }

    /// The events with a sequence number of `since` or more that agree with all criteria.
    /// The answer is a list of 32-bit numbers: for each lane that has such events, the
    /// number of the lane, how many events, and then the position of each event in its lane.
    pub fn matches(&self, criteria: &[Criterion], since: u32) -> Vec<u32> {
        let mut answer = Vec::new();
        let Some((first, others)) = criteria.split_first() else { return answer };
        let mut found = Vec::new();
        for (number, lane) in self.lanes.iter().enumerate() {
            let column = |criterion: &Criterion| lane.by_path.get(&criterion.path).map(|&column| &lane.columns[column as usize]);
            let Some(scanned) = column(first) else { continue };
            let Some(checked) = others.iter().map(|criterion| column(criterion).map(|column| (column, criterion.value))).collect::<Option<Vec<_>>>() else { continue };
            let from = lane.seqs.partition_point(|&seq| seq < since) as u32;
            found.clear();
            scanned.scan(from, first.value, &mut found);
            found.retain(|&index| checked.iter().all(|(column, value)| column.has(index, *value)));
            if !found.is_empty() {
                answer.extend([number as u32, found.len() as u32]);
                answer.extend(&found);
            }
        }
        answer
    }

    /// The fields that have one of `values`, with the number of events for each, the
    /// field with the most events first. With `only`, it looks in that field only.
    /// A person types text: the caller gives it as text, and also as a number if it is one.
    pub fn find(&self, values: &[Value], only: Option<&[Value]>, most: usize) -> Vec<Found> {
        let only = only.and_then(|path| Criterion::new(path, &Value::Bool(true))).map(|criterion| criterion.path);
        let wanted: Vec<(usize, u32)> = values.iter().enumerate().filter_map(|(position, value)| Some((position, value_hash(value)?))).collect();
        let mut counts: HashMap<(u64, usize), u32> = HashMap::new();
        let mut events = Vec::new();
        for lane in &self.lanes {
            for (&path, &column) in lane.by_path.iter().filter(|(&path, _)| only.map_or(true, |only| only == path)) {
                for &(position, hash) in &wanted {
                    events.clear();
                    lane.columns[column as usize].scan(0, hash, &mut events);
                    if !events.is_empty() {
                        *counts.entry((path, position)).or_default() += events.len() as u32;
                    }
                }
            }
        }
        let mut found: Vec<Found> = counts.into_iter().filter_map(|((path, position), events)| Some(Found { path: self.names.get(&path)?.clone(), value: values[position].clone(), events })).collect();
        found.sort_by(|a, b| b.events.cmp(&a.events).then_with(|| a.path.len().cmp(&b.path.len())).then_with(|| format!("{:?}", a.path).cmp(&format!("{:?}", b.path))));
        found.truncate(most);
        found
    }

    /// All fields, each with the number of lanes that have it: for the search box.
    pub fn paths(&self) -> Vec<(Vec<Value>, u32)> {
        let mut lanes: HashMap<u64, u32> = HashMap::new();
        for lane in &self.lanes {
            for &path in lane.by_path.keys() {
                *lanes.entry(path).or_default() += 1;
            }
        }
        let mut paths: Vec<(Vec<Value>, u32)> = lanes.into_iter().filter_map(|(path, lanes)| Some((self.names.get(&path)?.clone(), lanes))).collect();
        paths.sort_by_cached_key(|(path, _)| format!("{path:?}"));
        paths
    }

    /// The memory that the index uses, in bytes. An estimate.
    pub fn bytes(&self) -> usize {
        self.lanes.iter().map(|lane| lane.seqs.capacity() * 4 + lane.by_path.capacity() * 16 + lane.columns.iter().map(Column::bytes).sum::<usize>()).sum()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn add(index: &mut Index, lane: usize, seq: u32, event: Value) {
        index.add(lane, seq, event.as_object().unwrap());
    }

    /// The answer as (lane, positions) pairs.
    fn find(index: &Index, criteria: &[(Value, Value)], since: u32) -> Vec<(u32, Vec<u32>)> {
        let criteria: Vec<Criterion> = criteria.iter().map(|(path, value)| Criterion::new(path.as_array().unwrap(), value).unwrap()).collect();
        let answer = index.matches(&criteria, since);
        let (mut lanes, mut at) = (Vec::new(), 0);
        while at < answer.len() {
            let count = answer[at + 1] as usize;
            lanes.push((answer[at], answer[at + 2..at + 2 + count].to_vec()));
            at += 2 + count;
        }
        lanes
    }

    fn count(index: &Index, path: Value, value: Value) -> usize {
        find(index, &[(path, value)], 0).iter().map(|(_, positions)| positions.len()).sum()
    }

    #[test]
    fn a_value_at_each_depth_is_found() {
        let mut index = Index::default();
        // Two lanes: the even sequence numbers are in the lane 0, and the others in the lane 1.
        for seq in 0..1000u32 {
            let tag = format!("t{}", seq % 4);
            add(&mut index, (seq % 2) as usize, seq, json!({
                "id": format!("e{seq}"), "type": "orders.placed", "subject": format!("s{}", seq % 7),
                "data": { "userId": format!("u_{}", seq % 100), "total": seq % 10, "paid": seq % 3 == 0,
                          "customer": { "id": format!("c_{}", seq % 50) }, "tags": ["new", tag] }
            }));
        }
        // u_42 is in the events 42, 142, ...: all in the lane 0, at the positions 21, 71, ...
        assert_eq!(find(&index, &[(json!(["data", "userId"]), json!("u_42"))], 0), vec![(0, (0..10).map(|n| 21 + n * 50).collect())]);
        // c_7 is in the events 7, 57, 107, ...: all in the lane 1.
        assert_eq!(find(&index, &[(json!(["data", "customer", "id"]), json!("c_7"))], 0), vec![(1, (0..20).map(|n| 3 + n * 25).collect())]);
        // A value of a list, at each position.
        assert_eq!(count(&index, json!(["data", "tags", 1]), json!("t3")), 250);
        assert_eq!(count(&index, json!(["data", "tags", 0]), json!("new")), 1000);
        // A number, a truth value, and an attribute of the event.
        assert_eq!(count(&index, json!(["data", "total"]), json!(3)), 100);
        assert_eq!(count(&index, json!(["data", "total"]), json!(3.0)), 100);
        assert_eq!(count(&index, json!(["data", "paid"]), json!(true)), 334);
        assert_eq!(count(&index, json!(["subject"]), json!("s3")), 143);
        // Text and a number are different values.
        assert_eq!(count(&index, json!(["data", "total"]), json!("3")), 0);
        // The attributes that the page filters in a different way are not in the index.
        assert_eq!(count(&index, json!(["id"]), json!("e5")), 0);
        assert_eq!(count(&index, json!(["data", "nothing"]), json!("x")), 0);
    }

    #[test]
    fn a_typed_value_finds_its_fields() {
        let mut index = Index::default();
        for seq in 0..300u32 {
            let lane = (seq % 3) as usize;
            let event = match lane {
                0 => json!({ "subject": format!("ord_{}", seq / 3), "data": { "orderId": format!("ord_{}", seq / 3), "items": 3, "lines": [{ "sku": "A-3" }] } }),
                1 => json!({ "data": { "order": { "id": format!("ord_{}", seq / 3) }, "note": "3" } }),
                _ => json!({ "data": { "orderId": format!("ord_{}", seq / 3), "refs": [format!("ord_{}", seq / 3), "ord_7"] } }),
            };
            add(&mut index, lane, seq, event);
        }
        let shown = |found: Vec<Found>| found.iter().map(|one| format!("{}={} {}", Value::Array(one.path.clone()), one.value, one.events)).collect::<Vec<_>>();
        // One order: in four fields. `refs` has ord_7 in each event of its lane.
        assert_eq!(shown(index.find(&[json!("ord_7")], None, 10)), vec![
            r#"["data","refs",0]="ord_7" 100"#, r#"["data","orderId"]="ord_7" 2"#, r#"["subject"]="ord_7" 1"#, r#"["data","order","id"]="ord_7" 1"#,
        ]);
        // "3" as text and as a number are different values, in different fields.
        assert_eq!(shown(index.find(&[json!("3"), json!(3)], None, 10)), vec![r#"["data","items"]=3 100"#, r#"["data","note"]="3" 100"#]);
        // In one field only.
        assert_eq!(shown(index.find(&[json!("ord_7")], Some(&[json!("data"), json!("orderId")]), 10)), vec![r#"["data","orderId"]="ord_7" 2"#]);
        assert!(index.find(&[json!("nothing")], None, 10).is_empty());
        // The names of all fields, with the lanes that have each.
        let paths: Vec<String> = index.paths().iter().map(|(path, lanes)| format!("{} {lanes}", Value::Array(path.clone()))).collect();
        assert_eq!(paths, vec![
            r#"["data","items"] 1"#, r#"["data","lines",0,"sku"] 1"#, r#"["data","note"] 1"#, r#"["data","order","id"] 1"#,
            r#"["data","orderId"] 2"#, r#"["data","refs",0] 1"#, r#"["subject"] 1"#,
        ]);
    }

    #[test]
    fn criteria_combine_and_since_gives_only_new_events() {
        let mut index = Index::default();
        for seq in 0..600u32 {
            let country = ["GB", "IE", "FR"][seq as usize % 3];
            add(&mut index, 0, seq, json!({ "data": { "userId": format!("u_{}", seq % 10), "country": country } }));
        }
        let both = [(json!(["data", "userId"]), json!("u_4")), (json!(["data", "country"]), json!("IE"))];
        // 4, 34, 64, ...: the events that are 4 in tens and 1 in threes.
        assert_eq!(find(&index, &both, 0), vec![(0, (0..20).map(|n| 4 + n * 30).collect())]);
        assert_eq!(find(&index, &both, 500), vec![(0, vec![514, 544, 574])]);
        assert!(find(&index, &both, 600).is_empty());
    }

    #[test]
    fn a_field_that_is_not_in_each_event_is_found() {
        let mut index = Index::default();
        for seq in 0..5000u32 {
            let mut data = json!({ "n": seq });
            // In one event of a thousand, and in a run of events.
            if seq % 1000 == 999 || (2000..2100).contains(&seq) {
                data["coupon"] = json!("SAVE10");
            }
            add(&mut index, 0, seq, json!({ "data": data }));
        }
        let found = &find(&index, &[(json!(["data", "coupon"]), json!("SAVE10"))], 0)[0].1;
        assert_eq!(found.len(), 105);
        assert_eq!(&found[..3], &[999, 1999, 2000]);
        assert_eq!(found[104], 4999);
        assert!(found.windows(2).all(|pair| pair[0] < pair[1]));
        // A list with the same value two times gives the event one time.
        add(&mut index, 0, 5000, json!({ "data": { "tags": ["a", "a", "b"] } }));
        assert_eq!(find(&index, &[(json!(["data", "tags", 0]), json!("a"))], 0), vec![(0, vec![5000])]);
        assert_eq!(find(&index, &[(json!(["data", "tags", 0]), json!("b"))], 0), vec![(0, vec![5000])]);
    }
}
