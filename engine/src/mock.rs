//! Mock traffic: one day of an order system, about five million events.
//!
//! The day has a daily load curve plus three things worth finding on a timeline:
//! - 10:00-10:40  a bad deploy: 30% of `orders.placed` violate their schema
//! - 15:20-15:45  a payment outage: `payments.captured` stops, then drains its backlog,
//!                while `payments.failed` spikes
//! - 03:10-03:25  `search.performed` goes silent
//! `inventory.adjusted` also gets a batch-job burst every hour.

use crate::{CHANNELS, DAY_MS, NO_CORRELATION};
use std::f64::consts::PI;

pub struct Event {
    pub time: f64,
    pub correlation: u32,
    pub violation: bool,
}

const MINUTE: f64 = 60_000.0;
const HOUR: f64 = 3_600_000.0;

const BAD_DEPLOY: (f64, f64) = (10.0 * HOUR, 10.0 * HOUR + 40.0 * MINUTE);
const PAYMENT_OUTAGE: (f64, f64) = (15.0 * HOUR + 20.0 * MINUTE, 15.0 * HOUR + 45.0 * MINUTE);
const SEARCH_SILENCE: (f64, f64) = (3.0 * HOUR + 10.0 * MINUTE, 3.0 * HOUR + 25.0 * MINUTE);

const BASELINE_VIOLATION_RATE: f64 = 0.002;

fn within(time: f64, window: (f64, f64)) -> bool {
    time >= window.0 && time < window.1
}

struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        self.0.wrapping_mul(0x2545_F491_4F6C_DD1D)
    }

    /// Uniform in (0, 1).
    fn unit(&mut self) -> f64 {
        ((self.next() >> 11) as f64 + 0.5) / (1u64 << 53) as f64
    }

    fn between(&mut self, low: f64, high: f64) -> f64 {
        low + self.unit() * (high - low)
    }

    fn chance(&mut self, probability: f64) -> bool {
        self.unit() < probability
    }
}

/// Traffic multiplier over the day: quiet overnight, peaking mid-afternoon.
fn load(time: f64) -> f64 {
    let hour = time / HOUR;
    let daytime = if (6.0..23.0).contains(&hour) { (PI * (hour - 6.0) / 17.0).sin() } else { 0.0 };
    0.25 + 0.75 * daytime
}

/// Arrival times of a Poisson process whose rate follows the load curve.
fn arrivals(rng: &mut Rng, per_second: f64, mut each: impl FnMut(&mut Rng, f64)) {
    let mut time = 0.0;
    loop {
        time += -rng.unit().ln() * 1000.0 / (per_second * load(time));
        if time >= DAY_MS {
            return;
        }
        each(rng, time);
    }
}

pub fn generate(seed: u64) -> Vec<Vec<Event>> {
    let mut rng = Rng(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1);
    let mut channels: Vec<Vec<Event>> = CHANNELS.iter().map(|_| Vec::new()).collect();
    let channel = |name: &str| CHANNELS.iter().position(|candidate| candidate.event == name).unwrap();

    let mut emit = |rng: &mut Rng, channel: usize, time: f64, correlation: u32, violation_rate: f64| {
        if time < DAY_MS {
            channels[channel].push(Event { time, correlation, violation: rng.chance(violation_rate) });
        }
    };

    // The order chain: each order fans out into correlated events on six more channels.
    let (placed, reserved, authorized, captured, shipped, notified, failed) = (
        channel("orders.placed"),
        channel("inventory.reserved"),
        channel("payments.authorized"),
        channel("payments.captured"),
        channel("shipments.created"),
        channel("notifications.sent"),
        channel("payments.failed"),
    );
    let mut order = 0u32;
    arrivals(&mut rng, 7.0, |rng, time| {
        let id = order;
        order += 1;

        let placed_violations = if within(time, BAD_DEPLOY) { 0.30 } else { BASELINE_VIOLATION_RATE };
        emit(rng, placed, time, id, placed_violations);
        let reserved_at = time + rng.between(80.0, 600.0);
        emit(rng, reserved, reserved_at, id, BASELINE_VIOLATION_RATE);

        let authorized_at = time + rng.between(200.0, 1500.0);
        emit(rng, authorized, authorized_at, id, BASELINE_VIOLATION_RATE);

        let failure_rate = if within(authorized_at, PAYMENT_OUTAGE) { 0.35 } else { 0.04 };
        if rng.chance(failure_rate) {
            let failed_at = authorized_at + rng.between(100.0, 400.0);
            emit(rng, failed, failed_at, id, BASELINE_VIOLATION_RATE);
            return;
        }

        let mut captured_at = authorized_at + rng.between(800.0, 3000.0);
        if within(captured_at, PAYMENT_OUTAGE) {
            // Held until the outage ends, then drained over ninety seconds.
            captured_at = PAYMENT_OUTAGE.1 + rng.between(0.0, 90_000.0);
        }
        emit(rng, captured, captured_at, id, BASELINE_VIOLATION_RATE);

        let shipped_at = captured_at + rng.between(5_000.0, 60_000.0);
        emit(rng, shipped, shipped_at, id, BASELINE_VIOLATION_RATE);
        let notified_at = shipped_at + rng.between(300.0, 1500.0);
        emit(rng, notified, notified_at, id, BASELINE_VIOLATION_RATE);
    });

    // Independent channels.
    for (name, per_second) in [("cart.updated", 30.0), ("users.registered", 0.3), ("audit.logged", 9.0)] {
        let index = channel(name);
        arrivals(&mut rng, per_second, |rng, time| emit(rng, index, time, NO_CORRELATION, BASELINE_VIOLATION_RATE));
    }

    let search = channel("search.performed");
    arrivals(&mut rng, 18.0, |rng, time| {
        if !within(time, SEARCH_SILENCE) {
            emit(rng, search, time, NO_CORRELATION, BASELINE_VIOLATION_RATE);
        }
    });

    let adjusted = channel("inventory.adjusted");
    arrivals(&mut rng, 0.5, |rng, time| emit(rng, adjusted, time, NO_CORRELATION, BASELINE_VIOLATION_RATE));
    for hour in 0..24 {
        let start = hour as f64 * HOUR + 2.0 * MINUTE;
        for _ in 0..4000 {
            let time = start + rng.between(0.0, 20_000.0);
            emit(&mut rng, adjusted, time, NO_CORRELATION, BASELINE_VIOLATION_RATE);
        }
    }

    channels
}
