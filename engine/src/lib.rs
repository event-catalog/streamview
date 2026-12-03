//! streamview engine.
//!
//! An append-only store of events, held in per-channel columns sorted by time. Channels
//! and their filterable fields are created as data arrives, so the same engine serves
//! the built-in mock day and a live stream.
//!
//! Queries read a per-second index and scan at most one second of events, so the cost of
//! drawing a frame depends on the number of screen columns, not the number of events.
//! A filter is evaluated once when it changes, into per-second tallies; after that,
//! filtered queries cost the same as unfiltered ones.
//!
//! The browser calls the `sv_*` functions and reads results straight out of WASM memory.
//! No bindings generator is used.

pub mod frame;
mod mock;

use std::collections::HashMap;
use std::hash::{BuildHasherDefault, Hasher};

pub const DAY_MS: f64 = 86_400_000.0;
/// 2026-11-30T00:00:00Z, the day the mock data is set on.
pub const MOCK_DAY_START: f64 = 1_795_996_800_000.0;
pub const NO_CORRELATION: u32 = u32::MAX;
/// Column value for "this event does not have the field".
pub const ABSENT: u8 = u8::MAX;

/// How far either side of an order's first event its other events are looked for.
const FOLLOW_WINDOW_MS: f64 = 45.0 * 60_000.0;

/// The fixed channels of the mock day.
pub struct ChannelInfo {
    pub event: &'static str,
    pub broker: &'static str,
    pub address: &'static str,
    pub source: &'static str,
    pub field: &'static str,
    pub values: &'static [&'static str],
}

pub const CHANNELS: [ChannelInfo; 12] = [
    ChannelInfo { event: "orders.placed", broker: "kafka", address: "orders.placed", source: "/services/orders", field: "country", values: &["GB", "IE", "FR", "DE"] },
    ChannelInfo { event: "inventory.reserved", broker: "kafka", address: "inventory.reserved", source: "/services/inventory", field: "warehouse", values: &["LHR-1", "MAN-2", "EDI-1"] },
    ChannelInfo { event: "payments.authorized", broker: "eventbridge", address: "payments-bus", source: "/services/payments", field: "method", values: &["card", "paypal", "apple_pay"] },
    ChannelInfo { event: "payments.captured", broker: "eventbridge", address: "payments-bus", source: "/services/payments", field: "method", values: &["card", "paypal", "apple_pay"] },
    ChannelInfo { event: "shipments.created", broker: "sns", address: "shipments-topic", source: "/services/shipping", field: "carrier", values: &["royal-mail", "dpd", "evri"] },
    ChannelInfo { event: "notifications.sent", broker: "sqs", address: "notifications-queue", source: "/services/notifications", field: "medium", values: &["email", "sms", "push"] },
    ChannelInfo { event: "payments.failed", broker: "eventbridge", address: "payments-bus", source: "/services/payments", field: "method", values: &["card", "paypal", "apple_pay"] },
    ChannelInfo { event: "cart.updated", broker: "kafka", address: "cart.updated", source: "/services/storefront", field: "action", values: &["add", "remove", "quantity"] },
    ChannelInfo { event: "search.performed", broker: "kafka", address: "search.performed", source: "/services/search", field: "device", values: &["mobile", "desktop", "tablet"] },
    ChannelInfo { event: "users.registered", broker: "sns", address: "user-lifecycle-topic", source: "/services/identity", field: "acquisition", values: &["organic", "referral", "campaign"] },
    ChannelInfo { event: "inventory.adjusted", broker: "sqs", address: "inventory-batch-queue", source: "/services/inventory", field: "reason", values: &["batch-sync", "manual", "return"] },
    ChannelInfo { event: "audit.logged", broker: "kafka", address: "audit.log", source: "/services/gateway", field: "action", values: &["read", "write", "login"] },
];

fn mix(mut x: u64) -> u64 {
    x = (x ^ (x >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    x = (x ^ (x >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    x ^ (x >> 31)
}

/// Correlation ids are already well spread, so one multiply is enough of a hash.
#[derive(Default)]
struct IdHasher(u64);

impl Hasher for IdHasher {
    fn finish(&self) -> u64 {
        self.0
    }
    fn write(&mut self, bytes: &[u8]) {
        for &byte in bytes {
            self.0 = (self.0 << 8) | byte as u64;
        }
        self.0 = mix(self.0);
    }
    fn write_u32(&mut self, value: u32) {
        self.0 = (value as u64 ^ 0x9E37_79B9).wrapping_mul(0x9E37_79B9_7F4A_7C15);
    }
}

type IdMap<V> = HashMap<u32, V, BuildHasherDefault<IdHasher>>;

/// A filterable property of a channel's events, dictionary-encoded.
#[derive(Default)]
struct Field {
    name: String,
    values: Vec<String>,
    /// Index into `values` for each event, or `ABSENT`.
    column: Vec<u8>,
    /// Set when the field turned out to have too many values to be worth filtering on.
    hidden: bool,
}

/// What the active filter lets through on one channel.
#[derive(Clone, Copy, PartialEq, Default)]
enum Mode {
    Excluded,
    #[default]
    All,
    /// Some events pass; `filtered_seconds` holds the tallies.
    Filtered,
}

#[derive(Default)]
pub struct Channel {
    name: String,
    broker: String,
    address: String,
    source: String,
    /// The icon that the events ask for, or empty: then the page shows the icon of the broker.
    icon: String,
    fields: Vec<Field>,

    /// Start of the second containing the first event, in epoch milliseconds.
    origin: f64,
    /// Epoch milliseconds, ascending.
    times: Vec<f64>,
    /// `violations[i]` = number of schema violations among the first `i` events.
    violations: Vec<u32>,
    correlation: Vec<u32>,
    /// The event's sequence number in the server's store, for fetching its payload.
    seq: Vec<u32>,
    /// `seconds[s]` = index of the first event at or after `origin + s` seconds.
    seconds: Vec<u32>,
    has_correlation: bool,
    /// True once this channel has shared a correlation id with another channel. An id seen
    /// on one channel only, such as a trace id on a lone event, does not make a flow.
    in_flow: bool,

    mode: Mode,
    /// Under `Mode::Filtered`: every (field, value) must match.
    predicate: Vec<(u8, u8)>,
    violations_only: bool,
    /// Under a filter on a field with many values: bit `i` is set when the event `i`
    /// agrees. The server finds these events, and `add_matches` sets the bits.
    matched: Option<Vec<u64>>,
    /// `filtered_seconds[s]` = (events, violations) passing the filter before second `s`.
    filtered_seconds: Vec<(u32, u32)>,
    filtered_total: (u32, u32),
}

impl Channel {
    fn new(name: &str, broker: &str, address: &str, source: &str) -> Channel {
        Channel {
            name: name.into(),
            broker: broker.into(),
            address: address.into(),
            source: source.into(),
            violations: vec![0],
            ..Channel::default()
        }
    }

    fn len(&self) -> usize {
        self.times.len()
    }

    fn is_violation(&self, index: usize) -> bool {
        self.violations[index + 1] > self.violations[index]
    }

    fn passes(&self, index: usize) -> bool {
        match self.mode {
            Mode::Excluded => false,
            Mode::All => true,
            Mode::Filtered => {
                (!self.violations_only || self.is_violation(index))
                    && self.matched.as_ref().map_or(true, |bits| bits.get(index / 64).map_or(false, |word| word >> (index % 64) & 1 == 1))
                    && self.predicate.iter().all(|&(field, value)| self.fields[field as usize].column[index] == value)
            }
        }
    }

    /// Appends one event. Times must not go backwards; a late time is held at the last one.
    fn append(&mut self, time: f64, seq: u32, correlation: u32, violation: bool, values: &[u8]) -> usize {
        let time = match self.times.last() {
            Some(&last) => time.max(last),
            None => {
                self.origin = (time / 1000.0).floor() * 1000.0;
                time
            }
        };
        let second = ((time - self.origin) / 1000.0) as usize;
        while self.seconds.len() <= second {
            self.seconds.push(self.times.len() as u32);
            if self.mode == Mode::Filtered {
                self.filtered_seconds.push(self.filtered_total);
            }
        }

        let index = self.times.len();
        self.times.push(time);
        self.violations.push(self.violations[index] + violation as u32);
        self.correlation.push(correlation);
        self.seq.push(seq);
        for (position, field) in self.fields.iter_mut().enumerate() {
            field.column.push(values.get(position).copied().unwrap_or(ABSENT));
        }
        self.has_correlation |= correlation != NO_CORRELATION;

        if self.mode == Mode::Filtered && self.passes(index) {
            self.filtered_total.0 += 1;
            self.filtered_total.1 += violation as u32;
        }
        index
    }

    /// Evaluates the filter over every event once, into per-second tallies.
    fn rebuild_filter(&mut self) {
        self.filtered_seconds.clear();
        self.refresh_filter(0);
    }

    /// Evaluates the filter again for the events from `from` on. The tallies of the
    /// earlier events stay.
    fn refresh_filter(&mut self, from: usize) {
        if self.mode != Mode::Filtered {
            self.filtered_seconds.clear();
            self.filtered_total = (0, 0);
            return;
        }
        let mut tallies = std::mem::take(&mut self.filtered_seconds);
        // A tally of a second that starts at `from` or before counts only earlier events.
        let kept = if tallies.len() == self.seconds.len() { self.seconds.partition_point(|&start| start as usize <= from) } else { 0 };
        tallies.truncate(kept);
        let (mut next, mut total) = if kept == 0 { (0, (0u32, 0u32)) } else { (self.seconds[kept - 1] as usize, tallies[kept - 1]) };
        let count_until = |channel: &Channel, next: &mut usize, until: usize, total: &mut (u32, u32)| {
            while *next < until {
                if channel.passes(*next) {
                    total.0 += 1;
                    total.1 += channel.is_violation(*next) as u32;
                }
                *next += 1;
            }
        };
        tallies.reserve(self.seconds.len() - kept);
        for second in kept..self.seconds.len() {
            count_until(self, &mut next, self.seconds[second] as usize, &mut total);
            tallies.push(total);
        }
        count_until(self, &mut next, self.len(), &mut total);
        self.filtered_seconds = tallies;
        self.filtered_total = total;
    }

    /// The second of the index `time` falls in, or `None` if it is after the last one.
    fn second_of(&self, time: f64) -> Option<usize> {
        let second = ((time - self.origin) / 1000.0) as usize;
        (second < self.seconds.len()).then_some(second)
    }

    /// Index of the first event at or after `time`.
    fn lower_bound(&self, time: f64) -> usize {
        if self.times.is_empty() || time <= self.origin {
            return 0;
        }
        let Some(second) = self.second_of(time) else { return self.len() };
        let low = self.seconds[second] as usize;
        let high = self.seconds.get(second + 1).map_or(self.len(), |&index| index as usize);
        low + self.times[low..high].partition_point(|&t| t < time)
    }

    /// (events, violations) that pass the filter before `time`. Counts in a window are
    /// the difference of two ranks.
    fn rank(&self, time: f64) -> (u32, u32) {
        match self.mode {
            Mode::Excluded => (0, 0),
            Mode::All => {
                let bound = self.lower_bound(time);
                (bound as u32, self.violations[bound])
            }
            Mode::Filtered => {
                if self.times.is_empty() || time <= self.origin {
                    return (0, 0);
                }
                let Some(second) = self.second_of(time) else { return self.filtered_total };
                let (mut count, mut bad) = self.filtered_seconds[second];
                for index in self.seconds[second] as usize..self.lower_bound(time) {
                    if self.passes(index) {
                        count += 1;
                        bad += self.is_violation(index) as u32;
                    }
                }
                (count, bad)
            }
        }
    }
}

/// One event of an order's chain.
#[derive(Clone, Copy)]
struct ChainEvent {
    time: f64,
    channel: usize,
    index: usize,
}

#[derive(Default)]
pub struct Engine {
    channels: Vec<Channel>,
    /// Where each correlation id first appeared: (channel, index).
    first_seen: IdMap<(u32, u32)>,
    /// When set, the filter includes "this one order": only these events can pass.
    only: Option<(u32, Vec<ChainEvent>)>,
    total: u32,
    first: f64,
    last: f64,
    /// Bumped whenever a channel, field or value is added.
    meta_version: u32,

    /// Bytes of a frame that has not fully arrived yet.
    pending: Vec<u8>,
    /// Where the browser writes bytes for `ingest`.
    input: Vec<u8>,
    /// Result of `bin`: (count, violations) per channel per column.
    out: Vec<u32>,
    /// (events, violations, busiest column) per channel for the last `bin`.
    lanes: Vec<u32>,
    /// Result buffer for event lists.
    fout: Vec<f64>,
    text: Vec<u8>,
}

impl Engine {
    // ---- building ---------------------------------------------------------------

    pub fn add_channel(&mut self, name: &str, broker: &str, address: &str, source: &str) -> usize {
        self.channels.push(Channel::new(name, broker, address, source));
        self.meta_version += 1;
        self.channels.len() - 1
    }

    pub fn add_field(&mut self, channel: usize, name: &str) -> usize {
        let channel = &mut self.channels[channel];
        channel.fields.push(Field { name: name.into(), column: vec![ABSENT; channel.times.len()], ..Field::default() });
        self.meta_version += 1;
        channel.fields.len() - 1
    }

    pub fn add_value(&mut self, channel: usize, field: usize, value: &str) -> usize {
        let field = &mut self.channels[channel].fields[field];
        field.values.push(value.into());
        self.meta_version += 1;
        field.values.len() - 1
    }

    pub fn set_icon(&mut self, channel: usize, icon: &str) {
        self.channels[channel].icon = icon.into();
        self.meta_version += 1;
    }

    pub fn hide_field(&mut self, channel: usize, field: usize) {
        self.channels[channel].fields[field].hidden = true;
        self.meta_version += 1;
    }

    pub fn append(&mut self, channel: usize, time: f64, seq: u32, correlation: u32, violation: bool, values: &[u8]) {
        let index = self.channels[channel].append(time, seq, correlation, violation, values);
        let time = self.channels[channel].times[index];
        if self.total == 0 || time < self.first {
            self.first = time;
        }
        self.last = self.last.max(time);
        self.total += 1;

        if correlation != NO_CORRELATION {
            let first = self.first_seen.entry(correlation).or_insert((channel as u32, index as u32)).0 as usize;
            if first != channel {
                self.channels[channel].in_flow = true;
                self.channels[first].in_flow = true;
            }
            if let Some((wanted, events)) = &mut self.only {
                if *wanted == correlation {
                    events.push(ChainEvent { time, channel, index });
                    events.sort_unstable_by(|a, b| a.time.total_cmp(&b.time));
                }
            }
        }
    }

    /// The built-in mock day.
    pub fn mock(seed: u64) -> Engine {
        let mut engine = Engine::default();
        engine.first_seen.reserve(400_000);
        let mut seq = 0;
        for (index, mut events) in mock::generate(seed).into_iter().enumerate() {
            let info = &CHANNELS[index];
            engine.add_channel(info.event, info.broker, info.address, info.source);
            engine.add_field(index, info.field);
            for value in info.values {
                engine.add_value(index, 0, value);
            }
            events.sort_unstable_by(|a, b| a.time.total_cmp(&b.time));
            // Salted by the field name, so one order has the same `method` on every payment channel.
            let salt = info.field.bytes().fold(0u64, |hash, byte| hash.wrapping_mul(131).wrapping_add(byte as u64));
            for (position, event) in events.iter().enumerate() {
                let key = if event.correlation == NO_CORRELATION {
                    position as u64 ^ ((index as u64) << 40)
                } else {
                    event.correlation as u64
                };
                let value = (mix(key ^ salt.rotate_left(17)) % info.values.len() as u64) as u8;
                engine.append(index, MOCK_DAY_START + event.time, seq, event.correlation, event.violation, &[value]);
                seq += 1;
            }
        }
        engine
    }

    /// Applies frames from the server (see `frame`). Bytes may arrive split anywhere;
    /// an incomplete frame waits for the rest. Returns the number of events appended.
    pub fn ingest(&mut self, bytes: &[u8]) -> u32 {
        let mut data = std::mem::take(&mut self.pending);
        data.extend_from_slice(bytes);
        let (mut at, mut appended) = (0, 0);
        while data.len() - at >= 4 {
            let length = u32::from_le_bytes([data[at], data[at + 1], data[at + 2], data[at + 3]]) as usize;
            if data.len() - at - 4 < length {
                break;
            }
            appended += frame::apply(self, &data[at + 4..at + 4 + length]) as u32;
            at += 4 + length;
        }
        data.drain(..at);
        self.pending = data;
        appended
    }

    /// Channels, their visible fields and values, as JSON for the page.
    pub fn meta_json(&self) -> String {
        fn string(out: &mut String, text: &str) {
            out.push('"');
            for c in text.chars() {
                match c {
                    '"' => out.push_str("\\\""),
                    '\\' => out.push_str("\\\\"),
                    c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
                    c => out.push(c),
                }
            }
            out.push('"');
        }
        let mut out = String::from("[");
        for (index, channel) in self.channels.iter().enumerate() {
            if index > 0 {
                out.push(',');
            }
            out.push_str("{\"name\":");
            string(&mut out, &channel.name);
            for (key, value) in [("broker", &channel.broker), ("address", &channel.address), ("source", &channel.source), ("icon", &channel.icon)] {
                out.push_str(&format!(",\"{key}\":"));
                string(&mut out, value);
            }
            out.push_str(",\"fields\":[");
            let mut first = true;
            for (position, field) in channel.fields.iter().enumerate().filter(|(_, field)| !field.hidden) {
                if !first {
                    out.push(',');
                }
                first = false;
                out.push_str(&format!("{{\"index\":{position},\"name\":"));
                string(&mut out, &field.name);
                out.push_str(",\"values\":[");
                for (value_index, value) in field.values.iter().enumerate() {
                    if value_index > 0 {
                        out.push(',');
                    }
                    string(&mut out, value);
                }
                out.push_str("]}");
            }
            out.push_str("]}");
        }
        out.push(']');
        out
    }

    pub fn total(&self) -> usize {
        self.total as usize
    }

    // ---- filter -----------------------------------------------------------------

    pub fn clear_filter(&mut self) {
        for channel in &mut self.channels {
            channel.mode = Mode::All;
            channel.predicate.clear();
            channel.violations_only = false;
            channel.matched = None;
            channel.rebuild_filter();
        }
        self.only = None;
    }

    /// Hides a channel entirely.
    pub fn filter_exclude(&mut self, channel: usize) {
        if let Some(channel) = self.channels.get_mut(channel) {
            channel.mode = Mode::Excluded;
        }
    }

    /// Requires a field to have a value on one channel. Call `filter_apply` afterwards.
    pub fn filter_require(&mut self, channel: usize, field: usize, value: usize) {
        if let Some(channel) = self.channels.get_mut(channel) {
            if channel.mode != Mode::Excluded && field < channel.fields.len() {
                channel.mode = Mode::Filtered;
                channel.predicate.push((field as u8, value as u8));
            }
        }
    }

    /// Shows only events that violate their schema. Call `filter_apply` afterwards.
    pub fn filter_violations(&mut self) {
        for channel in self.channels.iter_mut().filter(|channel| channel.mode != Mode::Excluded) {
            channel.mode = Mode::Filtered;
            channel.violations_only = true;
        }
    }

    /// Shows only the events that `add_matches` gives: the events that the server found
    /// for a filter on a field with many values. Call `filter_apply` afterwards.
    pub fn filter_matches(&mut self) {
        for channel in self.channels.iter_mut().filter(|channel| channel.mode != Mode::Excluded) {
            channel.mode = Mode::Filtered;
            channel.matched = Some(Vec::new());
        }
    }

    /// Adds events to the ones that `filter_matches` shows. `blocks` is the answer of the
    /// server: for each channel, its number, how many events, and the position of each
    /// event in the channel. An event that is not here yet can be in it.
    pub fn add_matches(&mut self, blocks: &[u32]) {
        let mut at = 0;
        while at + 2 <= blocks.len() {
            let (number, count) = (blocks[at] as usize, blocks[at + 1] as usize);
            let positions = &blocks[at + 2..(at + 2 + count).min(blocks.len())];
            at += 2 + count;
            let Some(channel) = self.channels.get_mut(number) else { continue };
            let Some(bits) = channel.matched.as_mut() else { continue };
            let mut first = usize::MAX;
            for &position in positions {
                let position = position as usize;
                if bits.len() <= position / 64 {
                    bits.resize(position / 64 + 1, 0);
                }
                bits[position / 64] |= 1 << (position % 64);
                first = first.min(position);
            }
            if first < channel.len() {
                channel.refresh_filter(first);
            }
        }
    }

    /// Evaluates the criteria set since `clear_filter`.
    pub fn filter_apply(&mut self) {
        for channel in &mut self.channels {
            channel.rebuild_filter();
        }
    }

    /// Shows only the events of one order. Combines with the other criteria.
    pub fn filter_correlation(&mut self, correlation: u32) {
        self.only = Some((correlation, self.chain(correlation)));
    }

    // ---- queries ----------------------------------------------------------------

    /// Counts events per channel in `width` equal time columns across `[t0, t1)`, and
    /// totals each channel. Returns the number of events in the window.
    pub fn bin(&mut self, t0: f64, t1: f64, width: usize) -> u32 {
        let total = self.count_columns(t0, t1, width);
        self.lanes.clear();
        for row in self.out.chunks(width * 2) {
            let (mut events, mut violations, mut peak) = (0, 0, 0);
            for pair in row.chunks_exact(2) {
                events += pair[0];
                violations += pair[1];
                peak = peak.max(pair[0]);
            }
            self.lanes.extend([events, violations, peak]);
        }
        total
    }

    fn count_columns(&mut self, t0: f64, t1: f64, width: usize) -> u32 {
        self.out.clear();
        self.out.resize(self.channels.len() * width * 2, 0);
        let column_ms = (t1 - t0) / width as f64;
        let mut total = 0;

        if let Some((_, only)) = &self.only {
            let passing = only.iter().filter(|event| event.time >= t0 && event.time < t1 && self.channels[event.channel].passes(event.index));
            for event in passing {
                let column = (((event.time - t0) / column_ms) as usize).min(width - 1);
                let at = (event.channel * width + column) * 2;
                self.out[at] += 1;
                self.out[at + 1] += self.channels[event.channel].is_violation(event.index) as u32;
                total += 1;
            }
            return total;
        }

        for (index, channel) in self.channels.iter().enumerate() {
            if channel.mode == Mode::Excluded || channel.times.is_empty() {
                continue;
            }
            let row = &mut self.out[index * width * 2..(index + 1) * width * 2];
            let mut previous = channel.rank(t0);
            for column in 0..width {
                let next = channel.rank(t0 + column_ms * (column + 1) as f64);
                row[column * 2] = next.0 - previous.0;
                row[column * 2 + 1] = next.1 - previous.1;
                total += next.0 - previous.0;
                previous = next;
            }
        }
        total
    }

    /// Writes one event as (time, channel, violation, correlation, index, seq).
    fn push_event(&mut self, channel: usize, index: usize) {
        let source = &self.channels[channel];
        let correlation = source.correlation[index];
        self.fout.extend([
            source.times[index],
            channel as f64,
            source.is_violation(index) as u8 as f64,
            if correlation == NO_CORRELATION { -1.0 } else { correlation as f64 },
            index as f64,
            source.seq[index] as f64,
        ]);
    }

    /// Lists up to `max` individual events in `[t0, t1)` that pass the filter.
    pub fn visible(&mut self, t0: f64, t1: f64, max: usize) -> u32 {
        self.fout.clear();
        if let Some((_, only)) = &self.only {
            let passing: Vec<ChainEvent> = only
                .iter()
                .filter(|event| event.time >= t0 && event.time < t1 && self.channels[event.channel].passes(event.index))
                .take(max)
                .copied()
                .collect();
            for event in &passing {
                self.push_event(event.channel, event.index);
            }
            return passing.len() as u32;
        }

        let mut written = 0;
        for channel in 0..self.channels.len() {
            if self.channels[channel].mode == Mode::Excluded {
                continue;
            }
            let low = self.channels[channel].lower_bound(t0);
            let high = self.channels[channel].lower_bound(t1);
            for index in low..high {
                if !self.channels[channel].passes(index) {
                    continue;
                }
                if written == max {
                    return written as u32;
                }
                self.push_event(channel, index);
                written += 1;
            }
        }
        written as u32
    }

    /// Finds the event on `channel` nearest to `time`, within `tolerance` milliseconds.
    /// With `filtered`, only events that pass the filter count.
    pub fn pick(&mut self, channel: usize, time: f64, tolerance: f64, filtered: bool) -> bool {
        self.fout.clear();
        let Some(source) = self.channels.get(channel) else { return false };
        let distance = |index: usize| (source.times[index] - time).abs();
        let passes = |index: usize| !filtered || source.passes(index);

        let found = if let (true, Some((_, only))) = (filtered, &self.only) {
            only.iter()
                .filter(|event| event.channel == channel && (event.time - time).abs() <= tolerance && source.passes(event.index))
                .min_by(|a, b| (a.time - time).abs().total_cmp(&(b.time - time).abs()))
                .map(|event| event.index)
        } else {
            let after = source.lower_bound(time);
            let before = (0..after).rev().take_while(|&index| distance(index) <= tolerance).find(|&index| passes(index));
            let next = (after..source.len()).take_while(|&index| distance(index) <= tolerance).find(|&index| passes(index));
            [before, next].into_iter().flatten().min_by(|&a, &b| distance(a).total_cmp(&distance(b)))
        };

        match found {
            Some(index) => {
                self.push_event(channel, index);
                true
            }
            None => false,
        }
    }

    /// Writes the event at a known position.
    pub fn event(&mut self, channel: usize, index: usize) -> bool {
        self.fout.clear();
        if self.channels.get(channel).map_or(true, |source| index >= source.len()) {
            return false;
        }
        self.push_event(channel, index);
        true
    }

    /// Finds an event by its sequence number in the store, which is how a shared link
    /// names it. Sequence numbers rise within a channel, so each channel is searched in
    /// a few steps.
    pub fn find_seq(&mut self, seq: u32) -> bool {
        self.fout.clear();
        let found = self.channels.iter().enumerate().find_map(|(channel, source)| Some((channel, source.seq.binary_search(&seq).ok()?)));
        match found {
            Some((channel, index)) => {
                self.push_event(channel, index);
                true
            }
            None => false,
        }
    }

    /// Finds the first event of an order by its correlation id.
    pub fn find(&mut self, correlation: u32) -> bool {
        self.fout.clear();
        match self.first_seen.get(&correlation) {
            Some(&(channel, index)) => {
                self.push_event(channel as usize, index as usize);
                true
            }
            None => false,
        }
    }

    /// Every event sharing `correlation`, in time order.
    fn chain(&self, correlation: u32) -> Vec<ChainEvent> {
        let Some(&(channel, index)) = self.first_seen.get(&correlation) else { return Vec::new() };
        let time = self.channels[channel as usize].times[index as usize];
        let mut found = Vec::new();
        for (index, channel) in self.channels.iter().enumerate().filter(|(_, channel)| channel.has_correlation) {
            let low = channel.lower_bound(time - FOLLOW_WINDOW_MS);
            let high = channel.lower_bound(time + FOLLOW_WINDOW_MS);
            for event in low..high {
                if channel.correlation[event] == correlation {
                    found.push(ChainEvent { time: channel.times[event], channel: index, index: event });
                }
            }
        }
        found.sort_unstable_by(|a, b| a.time.total_cmp(&b.time));
        found
    }

    /// Lists every event sharing `correlation`, as (time, channel, index) in time order.
    /// The filter does not apply: a trace always shows the whole order.
    pub fn follow(&mut self, correlation: u32) -> u32 {
        let found = self.chain(correlation);
        self.fout.clear();
        for event in &found {
            self.fout.extend([event.time, event.channel as f64, event.index as f64]);
        }
        found.len() as u32
    }

    /// For each channel, how long after an order starts its events typically arrive, in
    /// milliseconds: the median over its recent events. -1 for a channel that shares no
    /// correlation id with any other. Sorting channels by this puts cause above effect.
    pub fn flow_offsets(&mut self) -> u32 {
        const SAMPLE: usize = 400;
        self.fout.clear();
        for channel in &self.channels {
            if !channel.in_flow {
                self.fout.push(-1.0);
                continue;
            }
            let mut offsets: Vec<f64> = (0..channel.len())
                .rev()
                .filter(|&index| channel.correlation[index] != NO_CORRELATION)
                .take(SAMPLE)
                .filter_map(|index| {
                    let &(first_channel, first_index) = self.first_seen.get(&channel.correlation[index])?;
                    Some(channel.times[index] - self.channels[first_channel as usize].times[first_index as usize])
                })
                .collect();
            offsets.sort_unstable_by(f64::total_cmp);
            self.fout.push(offsets.get(offsets.len() / 2).copied().unwrap_or(-1.0));
        }
        self.channels.len() as u32
    }

    /// The value index of a field on one event, or -1 if it has none.
    pub fn value(&self, channel: usize, index: usize, field: usize) -> i32 {
        self.channels
            .get(channel)
            .and_then(|channel| channel.fields.get(field))
            .and_then(|field| field.column.get(index))
            .map_or(-1, |&value| if value == ABSENT { -1 } else { value as i32 })
    }
}

// ---- WASM interface -------------------------------------------------------------

static mut ENGINE: Option<Engine> = None;

#[allow(static_mut_refs)]
fn engine() -> &'static mut Engine {
    // WASM here is single-threaded, so there is exactly one caller at a time.
    unsafe { ENGINE.get_or_insert_with(Engine::default) }
}

/// Loads the mock day and returns the number of events.
#[no_mangle]
pub extern "C" fn sv_init_mock(seed: u32) -> u32 {
    unsafe { ENGINE = Some(Engine::mock(seed as u64)) };
    engine().total
}

/// Starts empty, ready for `sv_ingest`.
#[no_mangle]
pub extern "C" fn sv_reset() {
    unsafe { ENGINE = Some(Engine::default()) };
}

/// Returns a buffer of at least `length` bytes for the page to write frames into.
#[no_mangle]
pub extern "C" fn sv_input(length: u32) -> *mut u8 {
    let engine = engine();
    engine.input.resize(length as usize, 0);
    engine.input.as_mut_ptr()
}

/// Applies the first `length` bytes of the input buffer. Returns the events appended.
#[no_mangle]
pub extern "C" fn sv_ingest(length: u32) -> u32 {
    let engine = engine();
    let input = std::mem::take(&mut engine.input);
    let appended = engine.ingest(&input[..(length as usize).min(input.len())]);
    engine.input = input;
    appended
}

/// Writes the channel list as JSON to the text buffer. Returns the byte length.
#[no_mangle]
pub extern "C" fn sv_meta() -> u32 {
    let engine = engine();
    engine.text = engine.meta_json().into_bytes();
    engine.text.len() as u32
}

#[no_mangle]
pub extern "C" fn sv_meta_version() -> u32 {
    engine().meta_version
}

#[no_mangle]
pub extern "C" fn sv_total() -> u32 {
    engine().total
}

/// Time of the earliest event, in epoch milliseconds.
#[no_mangle]
pub extern "C" fn sv_first() -> f64 {
    engine().first
}

/// Time of the latest event, in epoch milliseconds.
#[no_mangle]
pub extern "C" fn sv_last() -> f64 {
    engine().last
}

#[no_mangle]
pub extern "C" fn sv_out_ptr() -> *const u32 {
    engine().out.as_ptr()
}

/// Three numbers per channel for the last `sv_bin`: events, violations, busiest column.
#[no_mangle]
pub extern "C" fn sv_lanes_ptr() -> *const u32 {
    engine().lanes.as_ptr()
}

#[no_mangle]
pub extern "C" fn sv_fout_ptr() -> *const f64 {
    engine().fout.as_ptr()
}

#[no_mangle]
pub extern "C" fn sv_text_ptr() -> *const u8 {
    engine().text.as_ptr()
}

#[no_mangle]
pub extern "C" fn sv_bin(t0: f64, t1: f64, width: u32) -> u32 {
    engine().bin(t0, t1, width as usize)
}

#[no_mangle]
pub extern "C" fn sv_visible(t0: f64, t1: f64, max: u32) -> u32 {
    engine().visible(t0, t1, max as usize)
}

#[no_mangle]
pub extern "C" fn sv_pick(channel: u32, time: f64, tolerance: f64) -> u32 {
    engine().pick(channel as usize, time, tolerance, true) as u32
}

#[no_mangle]
pub extern "C" fn sv_event(channel: u32, index: u32) -> u32 {
    engine().event(channel as usize, index as usize) as u32
}

#[no_mangle]
pub extern "C" fn sv_follow(correlation: u32) -> u32 {
    engine().follow(correlation)
}

#[no_mangle]
pub extern "C" fn sv_find_seq(seq: u32) -> u32 {
    engine().find_seq(seq) as u32
}

#[no_mangle]
pub extern "C" fn sv_find(correlation: u32) -> u32 {
    engine().find(correlation) as u32
}

/// Writes one number per channel: see `Engine::flow_offsets`.
#[no_mangle]
pub extern "C" fn sv_flow() -> u32 {
    engine().flow_offsets()
}

#[no_mangle]
pub extern "C" fn sv_value(channel: u32, index: u32, field: u32) -> i32 {
    engine().value(channel as usize, index as usize, field as usize)
}

#[no_mangle]
pub extern "C" fn sv_filter_clear() {
    engine().clear_filter()
}

#[no_mangle]
pub extern "C" fn sv_filter_exclude(channel: u32) {
    engine().filter_exclude(channel as usize)
}

#[no_mangle]
pub extern "C" fn sv_filter_require(channel: u32, field: u32, value: u32) {
    engine().filter_require(channel as usize, field as usize, value as usize)
}

#[no_mangle]
pub extern "C" fn sv_filter_violations() {
    engine().filter_violations()
}

#[no_mangle]
pub extern "C" fn sv_filter_matches() {
    engine().filter_matches()
}

/// Reads the first `length` bytes of the input buffer as 32-bit numbers, the low byte
/// first, and gives them to `add_matches`.
#[no_mangle]
pub extern "C" fn sv_matches_add(length: u32) {
    let engine = engine();
    let blocks: Vec<u32> = engine.input[..(length as usize).min(engine.input.len())].chunks_exact(4).map(|bytes| u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]])).collect();
    engine.add_matches(&blocks);
}

#[no_mangle]
pub extern "C" fn sv_filter_apply() {
    engine().filter_apply()
}

#[no_mangle]
pub extern "C" fn sv_filter_correlation(correlation: u32) {
    engine().filter_correlation(correlation)
}

#[cfg(test)]
mod tests {
    use super::*;

    const DAY: (f64, f64) = (MOCK_DAY_START, MOCK_DAY_START + DAY_MS);
    const MIDDAY: f64 = MOCK_DAY_START + 43_200_000.0;

    /// Hides every channel except `channel`, optionally requiring a value of its field.
    fn isolate(engine: &mut Engine, channel: usize, value: Option<usize>) {
        engine.clear_filter();
        for other in (0..CHANNELS.len()).filter(|&other| other != channel) {
            engine.filter_exclude(other);
        }
        if let Some(value) = value {
            engine.filter_require(channel, 0, value);
        }
        engine.filter_apply();
    }

    #[test]
    fn bins_account_for_every_event_in_the_window() {
        let mut engine = Engine::mock(7);
        let total = engine.total() as u32;
        assert!(total > 1_000_000, "mock day should be large, got {total}");
        assert!(engine.first >= DAY.0 && engine.last < DAY.1);

        assert_eq!(engine.bin(DAY.0, DAY.1, 1000), total);
        assert_eq!(engine.out.chunks(2).map(|pair| pair[0]).sum::<u32>(), total);
        assert_eq!(engine.lanes.len(), CHANNELS.len() * 3);
        assert_eq!(engine.lanes.chunks(3).map(|lane| lane[0]).sum::<u32>(), total);
        assert!(engine.lanes.chunks(3).all(|lane| lane[1] <= lane[0] && lane[2] <= lane[0] && lane[2] > 0));

        // A window wider than the data still counts everything, once.
        assert_eq!(engine.bin(DAY.0 - DAY_MS, DAY.1 + DAY_MS, 333), total);

        // A narrower window splits the same way whatever the column count.
        let (t0, t1) = (DAY.0 + 36_000_000.0, DAY.0 + 36_600_000.0);
        let coarse = engine.bin(t0, t1, 10);
        assert_eq!(coarse, engine.bin(t0, t1, 1777));
        assert_eq!(coarse, engine.visible(t0, t1, usize::MAX));
    }

    #[test]
    fn violations_never_exceed_counts() {
        let mut engine = Engine::mock(7);
        engine.bin(DAY.0, DAY.1, 500);
        assert!(engine.out.chunks(2).all(|pair| pair[1] <= pair[0]));
        assert!(engine.out.chunks(2).any(|pair| pair[1] > 0));
    }

    #[test]
    fn an_order_can_be_found_and_followed() {
        let mut engine = Engine::mock(7);
        assert!(engine.pick(0, MIDDAY, 60_000.0, true));
        let (time, correlation, index) = (engine.fout[0], engine.fout[3] as u32, engine.fout[4]);

        let count = engine.follow(correlation) as usize;
        assert!((3..=6).contains(&count), "unexpected chain length {count}");
        assert_eq!(&engine.fout[..3], &[time, 0.0, index]);
        let times: Vec<f64> = engine.fout.chunks(3).map(|event| event[0]).collect();
        assert!(times.windows(2).all(|pair| pair[0] <= pair[1]));

        assert!(engine.find(correlation));
        assert_eq!((engine.fout[0], engine.fout[1], engine.fout[3] as u32), (time, 0.0, correlation));
        assert!(!engine.find(u32::MAX - 1));
        assert!(engine.event(0, index as usize));
        assert_eq!(engine.fout[0], time);
        let seq = engine.fout[5] as u32;
        assert!(engine.find_seq(seq));
        assert_eq!((engine.fout[0], engine.fout[1], engine.fout[4]), (time, 0.0, index));
        assert!(!engine.find_seq(u32::MAX));
    }

    #[test]
    fn flow_offsets_put_cause_before_effect() {
        let mut engine = Engine::mock(7);
        assert_eq!(engine.flow_offsets() as usize, CHANNELS.len());
        let offset = |name: &str| engine.fout[CHANNELS.iter().position(|info| info.event == name).unwrap()];
        let chain = ["orders.placed", "inventory.reserved", "payments.authorized", "payments.captured", "shipments.created", "notifications.sent"];
        assert_eq!(offset("orders.placed"), 0.0);
        assert!(chain.windows(2).all(|pair| offset(pair[0]) < offset(pair[1])), "{:?}", engine.fout);
        assert_eq!(offset("cart.updated"), -1.0);
    }

    #[test]
    fn pick_respects_the_tolerance() {
        let mut engine = Engine::mock(7);
        assert!(!engine.pick(0, DAY.0 - 10_000_000.0, 1.0, true));
        assert!(!engine.pick(99, MIDDAY, 1.0, true));
    }

    #[test]
    fn value_filters_partition_a_channel() {
        let mut engine = Engine::mock(7);
        let payments = 2;
        isolate(&mut engine, payments, None);
        let all = engine.bin(DAY.0, DAY.1, 800);
        let all_violations: u32 = engine.out.chunks(2).map(|pair| pair[1]).sum();
        assert!(all > 100_000);

        let (mut events, mut violations) = (0, 0);
        for value in 0..CHANNELS[payments].values.len() {
            isolate(&mut engine, payments, Some(value));
            let count = engine.bin(DAY.0, DAY.1, 800);
            assert!(count > all / 6, "value {value} should be common, got {count} of {all}");
            events += count;
            violations += engine.out.chunks(2).map(|pair| pair[1]).sum::<u32>();

            // The filtered count agrees at any resolution, and with the event list.
            let (t0, t1) = (DAY.0 + 36_000_000.5, DAY.0 + 36_090_000.25);
            let coarse = engine.bin(t0, t1, 7);
            assert_eq!(coarse, engine.bin(t0, t1, 1913));
            assert_eq!(coarse, engine.visible(t0, t1, usize::MAX));
            let listed: Vec<(usize, usize)> = engine.fout.chunks(6).map(|event| (event[1] as usize, event[4] as usize)).collect();
            assert!(listed.iter().all(|&(channel, index)| channel == payments && engine.value(channel, index, 0) == value as i32));
        }
        assert_eq!((events, violations), (all, all_violations));

        engine.clear_filter();
        assert_eq!(engine.bin(DAY.0, DAY.1, 800), engine.total() as u32);
    }

    #[test]
    fn matches_from_the_server_are_a_filter() {
        let mut engine = Engine::default();
        for channel in 0..2 {
            engine.add_channel(["orders", "payments"][channel], "", "", "");
        }
        // 4000 events in 400 seconds, by turns in the two channels. Each third event is a violation.
        let time = |n: usize| 1_000_000.0 + n as f64 * 100.0;
        let append = |engine: &mut Engine, n: usize| engine.append(n % 2, time(n), n as u32, NO_CORRELATION, n % 3 == 0, &[]);
        (0..4000).for_each(|n| append(&mut engine, n));
        let (t0, t1) = (time(0), time(100_000));

        // The server found each seventh event of the first channel, and three of the second one.
        let orders: Vec<u32> = (0..2000).step_by(7).collect();
        let mut blocks = vec![0, orders.len() as u32];
        blocks.extend(&orders);
        blocks.extend([1, 3, 5, 6, 1999]);
        engine.clear_filter();
        engine.filter_matches();
        engine.filter_apply();
        assert_eq!(engine.bin(t0, t1, 50), 0);
        engine.add_matches(&blocks);
        assert_eq!(engine.bin(t0, t1, 50), orders.len() as u32 + 3);
        assert_eq!(engine.bin(t0, t1, 50), engine.bin(t0, t1, 1913));
        // A part of the time: the events 1000..2000, which are the positions 500..1000.
        let part = orders.iter().filter(|&&position| (500..1000).contains(&position)).count() as u32;
        assert_eq!(engine.bin(time(1000), time(2000), 9), part);
        assert_eq!(engine.visible(time(1000), time(2000), usize::MAX), part);
        assert!(engine.fout.chunks(6).all(|event| event[1] == 0.0 && orders.contains(&(event[4] as u32))));

        // New events come. They do not show until the server says that they agree.
        (4000..4200).for_each(|n| append(&mut engine, n));
        assert_eq!(engine.bin(t0, t1, 50), orders.len() as u32 + 3);
        engine.add_matches(&[0, 2, 2050, 2099, 1, 1, 2010]);
        assert_eq!(engine.bin(t0, t1, 50), orders.len() as u32 + 6);
        assert_eq!(engine.bin(time(4000), t1, 3), 3);
        // The server can find an event before the engine has it.
        engine.add_matches(&[0, 1, 2100]);
        assert_eq!(engine.bin(t0, t1, 50), orders.len() as u32 + 6);
        append(&mut engine, 4200);
        assert_eq!(engine.bin(t0, t1, 50), orders.len() as u32 + 7);

        // With "violations only": the events that agree and that are violations.
        engine.clear_filter();
        engine.filter_violations();
        engine.filter_matches();
        engine.filter_apply();
        engine.add_matches(&blocks);
        let bad = orders.iter().filter(|&&position| position * 2 % 3 == 0).count() as u32 + [5, 6, 1999].iter().filter(|&&position| (position * 2 + 1) % 3 == 0).count() as u32;
        assert_eq!(engine.bin(t0, t1, 50), bad);

        engine.clear_filter();
        assert_eq!(engine.bin(t0, t1, 50), engine.total() as u32);
    }

    #[test]
    fn pick_skips_events_the_filter_hides() {
        let mut engine = Engine::mock(7);
        isolate(&mut engine, 2, Some(1));
        assert!(engine.pick(2, MIDDAY, 60_000.0, true));
        assert_eq!(engine.value(2, engine.fout[4] as usize, 0), 1);
        assert!(!engine.pick(0, MIDDAY, 60_000.0, true), "a hidden channel has nothing to pick");
        assert!(engine.pick(0, MIDDAY, 60_000.0, false), "unless the filter is ignored");
    }

    #[test]
    fn an_order_keeps_one_payment_method_across_channels() {
        let mut engine = Engine::mock(7);
        assert!(engine.pick(3, MIDDAY, 60_000.0, true)); // payments.captured
        let (correlation, method) = (engine.fout[3] as u32, engine.value(3, engine.fout[4] as usize, 0));
        engine.follow(correlation);
        let authorized = engine.fout.chunks(3).find(|event| event[1] == 2.0).expect("authorised before captured")[2] as usize;
        assert_eq!(engine.value(2, authorized, 0), method);
    }

    #[test]
    fn violations_only_keeps_exactly_the_violations() {
        let mut engine = Engine::mock(7);
        engine.bin(DAY.0, DAY.1, 700);
        let violations: u32 = engine.lanes.chunks(3).map(|lane| lane[1]).sum();
        assert!(violations > 1000);

        engine.filter_violations();
        engine.filter_apply();
        assert_eq!(engine.bin(DAY.0, DAY.1, 700), violations);
        assert!(engine.out.chunks(2).all(|pair| pair[0] == pair[1]));
        let (t0, t1) = (DAY.0 + 36_000_000.0, DAY.0 + 37_800_000.0); // inside the bad deploy
        let window = engine.bin(t0, t1, 333);
        assert!(window > 1000);
        assert_eq!(window, engine.visible(t0, t1, usize::MAX));
        assert!(engine.fout.chunks(6).all(|event| event[2] == 1.0));

        // Criteria combine: violations on one channel with one field value.
        isolate(&mut engine, 0, Some(0));
        engine.filter_violations();
        engine.filter_apply();
        let narrowed = engine.bin(t0, t1, 333);
        assert!(narrowed > 0 && narrowed < window);
        assert_eq!(narrowed, engine.visible(t0, t1, usize::MAX));
        assert!(engine.fout.chunks(6).all(|event| event[1] == 0.0 && event[2] == 1.0));
    }

    #[test]
    fn correlation_filter_shows_one_order_and_combines() {
        let mut engine = Engine::mock(7);
        assert!(engine.pick(0, MIDDAY, 60_000.0, true));
        let (time, correlation) = (engine.fout[0], engine.fout[3] as u32);
        let chain = engine.follow(correlation);

        engine.filter_correlation(correlation);
        assert_eq!(engine.bin(DAY.0, DAY.1, 640), chain);
        assert_eq!(engine.visible(DAY.0, DAY.1, usize::MAX), chain);
        assert!(engine.fout.chunks(6).all(|event| event[3] as u32 == correlation));
        assert!(engine.pick(0, time, 1.0, true));

        for other in 1..CHANNELS.len() {
            engine.filter_exclude(other);
        }
        assert_eq!(engine.bin(DAY.0, DAY.1, 640), 1);

        engine.clear_filter();
        engine.filter_correlation(u32::MAX - 1);
        assert_eq!(engine.bin(DAY.0, DAY.1, 640), 0);
    }

    /// A small live stream, built from frames the way the server sends them.
    fn stream() -> Vec<u8> {
        let mut bytes = frame::channel(0, "orders.placed", "kafka", "orders", "/orders");
        bytes.extend(frame::field(0, 0, "country"));
        bytes.extend(frame::value(0, 0, 0, "GB"));
        bytes.extend(frame::value(0, 0, 1, "IE"));
        bytes.extend(frame::channel(1, "payments.captured", "sqs", "payments", "/payments"));
        for i in 0..1000u32 {
            let time = 1_000_000.0 + i as f64 * 250.0;
            bytes.extend(frame::event(0, time, i * 2, i, i % 10 == 0, &[(i % 2) as u8]));
            bytes.extend(frame::event(1, time + 100.0, i * 2 + 1, i, false, &[]));
        }
        bytes
    }

    #[test]
    fn frames_build_the_same_store_however_they_are_split() {
        let bytes = stream();
        let mut whole = Engine::default();
        assert_eq!(whole.ingest(&bytes), 2000);

        let mut pieces = Engine::default();
        let appended: u32 = bytes.chunks(7).map(|chunk| pieces.ingest(chunk)).sum();
        assert_eq!(appended, 2000);

        for engine in [&mut whole, &mut pieces] {
            assert_eq!(engine.total(), 2000);
            assert_eq!((engine.first, engine.last), (1_000_000.0, 1_000_000.0 + 999.0 * 250.0 + 100.0));
            assert_eq!(engine.bin(0.0, 2_000_000.0, 100), 2000);
            assert_eq!(engine.lanes[..3], [1000, 100, engine.lanes[2]]);
            assert_eq!(engine.follow(500), 2);
            assert_eq!(engine.flow_offsets(), 2);
            assert_eq!(engine.fout, [0.0, 100.0]);
            assert!(engine.meta_json().contains("\"name\":\"country\",\"values\":[\"GB\",\"IE\"]"));
        }
    }

    #[test]
    fn a_filter_stays_correct_as_events_arrive() {
        let bytes = stream();
        let half = bytes.len() / 2;
        let mut live = Engine::default();
        live.ingest(&bytes[..half]);
        live.filter_exclude(1);
        live.filter_require(0, 0, 1);
        live.filter_violations();
        live.filter_apply();
        live.ingest(&bytes[half..]);

        let mut after = Engine::default();
        after.ingest(&bytes);
        after.filter_exclude(1);
        after.filter_require(0, 0, 1);
        after.filter_violations();
        after.filter_apply();

        // Odd orders are IE; none of those is a multiple of ten, so nothing violates.
        assert_eq!(live.bin(0.0, 2_000_000.0, 50), 0);
        live.clear_filter();
        live.filter_require(0, 0, 0);
        live.filter_violations();
        live.filter_apply();
        live.ingest(&frame::event(0, 1_500_000.0, 9000, 9000, true, &[0]));
        assert_eq!(live.bin(0.0, 2_000_000.0, 50), 101);
        assert_eq!(after.bin(0.0, 2_000_000.0, 50), 0);
        for width in [1, 13, 977] {
            assert_eq!(live.bin(1_100_000.0, 1_400_000.0, width), live.visible(1_100_000.0, 1_400_000.0, usize::MAX));
        }
    }
}
