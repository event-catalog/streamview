//! `streamview mock`: prints a made-up order system as CloudEvents, one JSON object per
//! line. It first prints a stretch of the recent past as fast as it can, then keeps
//! going in real time. Every ten minutes it has a bad deploy (minute 3: `orders.placed`
//! sends `total` as a string) and a payment outage (minutes 6 to 7.5: captures are held
//! and failures rise), so there is something to find.

use crate::time;
use serde_json::{json, Value};
use std::cmp::Ordering;
use std::collections::BinaryHeap;
use std::io::{self, BufWriter, Write};
use std::thread;
use std::time::Duration;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
    Placed,
    Reserved,
    Authorized,
    Captured,
    Failed,
    Shipped,
    Notified,
    Cart,
    Search,
    Registered,
    Adjusted,
    Audit,
}

/// (type suffix, broker, channel, source) for each kind.
fn route(kind: Kind) -> (&'static str, &'static str, &'static str, &'static str) {
    match kind {
        Kind::Placed => ("orders.placed", "kafka", "orders.placed", "/services/orders"),
        Kind::Reserved => ("inventory.reserved", "kafka", "inventory.reserved", "/services/inventory"),
        Kind::Authorized => ("payments.authorized", "eventbridge", "payments-bus", "/services/payments"),
        Kind::Captured => ("payments.captured", "eventbridge", "payments-bus", "/services/payments"),
        Kind::Failed => ("payments.failed", "eventbridge", "payments-bus", "/services/payments"),
        Kind::Shipped => ("shipments.created", "sns", "shipments-topic", "/services/shipping"),
        Kind::Notified => ("notifications.sent", "sqs", "notifications-queue", "/services/notifications"),
        Kind::Cart => ("cart.updated", "kafka", "cart.updated", "/services/storefront"),
        Kind::Search => ("search.performed", "kafka", "search.performed", "/services/search"),
        Kind::Registered => ("users.registered", "sns", "user-lifecycle-topic", "/services/identity"),
        Kind::Adjusted => ("inventory.adjusted", "sqs", "inventory-batch-queue", "/services/inventory"),
        Kind::Audit => ("audit.logged", "kafka", "audit.log", "/services/gateway"),
    }
}

struct Emit {
    time: f64,
    kind: Kind,
    /// The order this event belongs to, or a counter for events that belong to none.
    order: u64,
}

// Ordered so that a max-heap pops the earliest time first.
impl Ord for Emit {
    fn cmp(&self, other: &Emit) -> Ordering {
        other.time.total_cmp(&self.time).then(other.order.cmp(&self.order))
    }
}
impl PartialOrd for Emit {
    fn partial_cmp(&self, other: &Emit) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}
impl PartialEq for Emit {
    fn eq(&self, other: &Emit) -> bool {
        self.cmp(other) == Ordering::Equal
    }
}
impl Eq for Emit {}

struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        self.0.wrapping_mul(0x2545_F491_4F6C_DD1D)
    }
    fn unit(&mut self) -> f64 {
        ((self.next() >> 11) as f64 + 0.5) / (1u64 << 53) as f64
    }
    fn between(&mut self, low: f64, high: f64) -> f64 {
        low + self.unit() * (high - low)
    }
    /// Milliseconds until the next arrival of something that happens `per_second`.
    fn gap(&mut self, per_second: f64) -> f64 {
        -self.unit().ln() * 1000.0 / per_second
    }
}

fn mix(mut x: u64) -> u64 {
    x = (x ^ (x >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    x = (x ^ (x >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    x ^ (x >> 31)
}

/// A stable choice for one order, so its events agree with each other.
fn choose<'a>(order: u64, salt: u64, options: &[&'a str]) -> &'a str {
    options[(mix(order ^ salt.wrapping_mul(0x9E37_79B9)) % options.len() as u64) as usize]
}

fn minute_of_cycle(time: f64) -> f64 {
    (time / 60_000.0) % 10.0
}
fn bad_deploy(time: f64) -> bool {
    (3.0..4.0).contains(&minute_of_cycle(time))
}
fn payment_outage(time: f64) -> bool {
    (6.0..7.5).contains(&minute_of_cycle(time))
}

fn cloud_event(emit: &Emit, serial: u64, rng: &mut Rng) -> Value {
    let (name, broker, channel, source) = route(emit.kind);
    let order = emit.order;
    let order_id = format!("ord_{order:07}");
    let amount = ((5.0 + (mix(order) % 24_000) as f64 / 100.0) * 100.0).round() / 100.0;
    let method = choose(order, 1, &["card", "paypal", "apple_pay"]);
    let sku = format!("SKU-{}", 1000 + rng.next() % 9000);

    let data = match emit.kind {
        Kind::Placed => {
            // The bad deploy: a third of orders send the total as text.
            let total = if bad_deploy(emit.time) && rng.unit() < 0.33 { json!(format!("{amount:.2}")) } else { json!(amount) };
            json!({ "orderId": order_id, "customerId": format!("cus_{}", 10_000 + mix(order ^ 7) % 90_000), "total": total, "currency": "GBP",
                    "country": choose(order, 2, &["GB", "IE", "FR", "DE"]), "items": 1 + mix(order ^ 9) % 4 })
        }
        Kind::Reserved => json!({ "orderId": order_id, "warehouse": choose(order, 3, &["LHR-1", "MAN-2", "EDI-1"]), "lines": 1 + mix(order ^ 9) % 4 }),
        Kind::Authorized | Kind::Captured => json!({ "orderId": order_id, "paymentId": format!("pay_{:08}", mix(order ^ 11) % 100_000_000), "amount": amount, "method": method }),
        Kind::Failed => json!({ "orderId": order_id, "paymentId": format!("pay_{:08}", mix(order ^ 11) % 100_000_000), "amount": amount, "method": method,
                                "reason": choose(order, 4, &["insufficient_funds", "gateway_timeout", "card_declined"]) }),
        Kind::Shipped => json!({ "orderId": order_id, "shipmentId": format!("shp_{:07}", mix(order ^ 13) % 10_000_000), "carrier": choose(order, 5, &["royal-mail", "dpd", "evri"]) }),
        Kind::Notified => json!({ "orderId": order_id, "medium": choose(order, 6, &["email", "sms", "push"]), "template": "order-shipped" }),
        Kind::Cart => json!({ "cartId": format!("crt_{:07}", rng.next() % 10_000_000), "action": choose(rng.next(), 0, &["add", "remove", "quantity"]), "sku": sku }),
        Kind::Search => json!({ "sessionId": format!("ses_{:08}", rng.next() % 100_000_000), "device": choose(rng.next(), 0, &["mobile", "desktop", "tablet"]),
                                "results": rng.next() % 200, "latencyMs": 20 + rng.next() % 180 }),
        Kind::Registered => json!({ "userId": format!("usr_{:07}", rng.next() % 10_000_000), "acquisition": choose(rng.next(), 0, &["organic", "referral", "campaign"]) }),
        Kind::Adjusted => json!({ "sku": sku, "delta": (rng.next() % 40) as i64 - 10, "reason": choose(rng.next(), 0, &["batch-sync", "manual", "return"]) }),
        Kind::Audit => json!({ "actor": choose(rng.next(), 0, &["svc-orders", "svc-billing", "svc-gateway"]), "action": choose(rng.next(), 0, &["read", "write", "login"]) }),
    };

    let mut event = json!({
        "specversion": "1.0",
        "id": format!("evt_{:016x}", mix(serial)),
        "source": source,
        "type": format!("com.example.{name}"),
        "time": time::format_rfc3339(emit.time),
        "datacontenttype": "application/json",
        "dataschema": format!("https://schemas.example.com/{name}/1.0.0.json"),
        "broker": broker,
        "channel": channel,
        "data": data,
    });
    let in_an_order = !matches!(emit.kind, Kind::Cart | Kind::Search | Kind::Registered | Kind::Adjusted | Kind::Audit);
    if in_an_order {
        event["subject"] = json!(order_id);
        event["correlationid"] = json!(order_id);
        event["traceparent"] = json!(format!("00-{:016x}{:016x}-{:016x}-01", mix(order), mix(order ^ 21), mix(serial ^ 33)));
    }
    event
}

/// The made-up order system: hands out its events one at a time, in time order.
/// `streamview mock` prints them; the browser demo makes them inside the page.
pub struct Mock {
    rng: Rng,
    heap: BinaryHeap<Emit>,
    rate: f64,
    next_order: u64,
    serial: u64,
    /// When the batch job next touches inventory.
    next_batch: f64,
}

/// The steady streams, and the share of `rate` that each one has.
const STREAMS: [(Kind, f64); 6] = [(Kind::Placed, 1.0), (Kind::Cart, 4.0), (Kind::Search, 2.5), (Kind::Audit, 1.2), (Kind::Registered, 0.05), (Kind::Adjusted, 0.08)];

impl Mock {
    /// `rate` is orders per second; other traffic scales with it. The first events are at `start`.
    pub fn new(rate: f64, start: f64) -> Mock {
        let mut rng = Rng(0x5EED_0000_0000_0001 ^ time::now_ms() as u64);
        let mut heap = BinaryHeap::new();
        for (kind, share) in STREAMS {
            heap.push(Emit { time: start + rng.gap(rate * share), kind, order: 0 });
        }
        Mock {
            rng,
            heap,
            rate,
            // First order id: seconds since the start of the day, so restarts do not reuse ids soon.
            next_order: (start / 1000.0) as u64 % 86_400 * 100,
            serial: 0,
            // A batch job touches inventory every five minutes.
            next_batch: (start / 300_000.0).ceil() * 300_000.0,
        }
    }

    /// The time of the next event.
    pub fn next_time(&self) -> Option<f64> {
        self.heap.peek().map(|emit| emit.time)
    }

    /// Takes the next event as a CloudEvent, and schedules what it leads to.
    pub fn next_event(&mut self) -> Option<Value> {
        let (rng, heap, rate) = (&mut self.rng, &mut self.heap, self.rate);
        let mut emit = heap.pop()?;
        if emit.time >= self.next_batch {
            for _ in 0..(rate * 40.0) as u32 {
                heap.push(Emit { time: self.next_batch + rng.between(0.0, 8000.0), kind: Kind::Adjusted, order: 1 });
            }
            self.next_batch += 300_000.0;
        }

        // Schedule whatever this event leads to.
        if let Some(&(_, share)) = STREAMS.iter().find(|(kind, _)| *kind == emit.kind && emit.order == 0) {
            heap.push(Emit { time: emit.time + rng.gap(rate * share), kind: emit.kind, order: 0 });
        }
        match emit.kind {
            Kind::Placed => {
                self.next_order += 1;
                emit.order = self.next_order;
                heap.push(Emit { time: emit.time + rng.between(80.0, 600.0), kind: Kind::Reserved, order: emit.order });
                heap.push(Emit { time: emit.time + rng.between(200.0, 1500.0), kind: Kind::Authorized, order: emit.order });
            }
            Kind::Authorized => {
                if rng.unit() < if payment_outage(emit.time) { 0.35 } else { 0.04 } {
                    heap.push(Emit { time: emit.time + rng.between(100.0, 400.0), kind: Kind::Failed, order: emit.order });
                } else {
                    let mut captured = emit.time + rng.between(800.0, 3000.0);
                    if payment_outage(captured) {
                        // Held until the outage ends, then drained over fifteen seconds.
                        let outage_end = ((captured / 600_000.0).floor() * 10.0 + 7.5) * 60_000.0;
                        captured = outage_end + rng.between(0.0, 15_000.0);
                    }
                    heap.push(Emit { time: captured, kind: Kind::Captured, order: emit.order });
                }
            }
            Kind::Captured => heap.push(Emit { time: emit.time + rng.between(3000.0, 20_000.0), kind: Kind::Shipped, order: emit.order }),
            Kind::Shipped => heap.push(Emit { time: emit.time + rng.between(300.0, 1500.0), kind: Kind::Notified, order: emit.order }),
            _ => {}
        }

        self.serial += 1;
        Some(cloud_event(&emit, self.serial, rng))
    }
}

/// `rate` is orders per second; other traffic scales with it. `backfill` is how many
/// seconds of the past to print first. With `once`, it stops when it reaches the present.
pub fn run(rate: f64, backfill: f64, once: bool) {
    let mut mock = Mock::new(rate, time::now_ms() - backfill * 1000.0);
    let mut out = BufWriter::new(io::stdout().lock());
    while let Some(at) = mock.next_time() {
        // Past events print at once; future ones wait for their moment.
        let wait = at - time::now_ms();
        if wait > 0.0 {
            if once || out.flush().is_err() {
                return;
            }
            thread::sleep(Duration::from_secs_f64(wait / 1000.0));
        }
        let Some(event) = mock.next_event() else { return };
        let live = wait > -50.0;
        if writeln!(out, "{event}").is_err() || (live && out.flush().is_err()) {
            return; // the reader went away
        }
    }
}
