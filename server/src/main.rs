//! streamview: one binary with the page and the WASM engine compiled in.
//!
//!   streamview                      the built-in mock day, no data needed
//!   streamview demo                 a made-up order system, live, no setup
//!   streamview kafka                read Kafka topics and show them live
//!   streamview nats                 listen to NATS subjects and streams, and show them live
//!   streamview serve [FILE|-]       ingest CloudEvents, store them in SQLite, show them live
//!   streamview mock                 print a made-up order system as CloudEvents
//!
//! `cargo build --release -p streamview` builds everything: build.rs builds the engine.

mod docs;
mod index;
mod ingest;
mod producer;
mod record;
mod telemetry;
mod time;
mod update;
mod webhook;

use ingest::{Ingest, Released, Stored};
use rusqlite::{params, Connection, OpenFlags};
use std::io::{self, BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::PathBuf;
use std::process::{Command, ExitCode, Stdio};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{self, RecvTimeoutError, Sender};
use std::sync::{Arc, Condvar, Mutex, Once, OnceLock};
use std::thread;
use std::time::{Duration, Instant};

use serde_json::json;

const PAGE: &str = include_str!("../ui/index.html");
const ENGINE: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/streamview_engine.wasm"));
/// The page and the engine, compressed with gzip when the program was built.
const PAGE_GZ: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/index.html.gz"));
const ENGINE_GZ: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/streamview_engine.wasm.gz"));

/// A source adapter: a Node.js program that reads a broker and prints CloudEvents. It
/// travels inside the binary, and `streamview kafka` or `streamview nats` unpacks it on
/// first use.
struct Adapter {
    name: &'static str,
    /// The npm package it needs; its directory shows that the install is done.
    package: &'static str,
    files: [(&'static str, &'static str); 3],
}

const ADAPTERS: [Adapter; 3] = [
    Adapter {
        name: "kafka",
        package: "kafkajs",
        files: [
            ("index.mjs", include_str!("../../adapters/kafka/index.mjs")),
            ("package.json", include_str!("../../adapters/kafka/package.json")),
            ("package-lock.json", include_str!("../../adapters/kafka/package-lock.json")),
        ],
    },
    Adapter {
        name: "nats",
        package: "nats",
        files: [
            ("index.mjs", include_str!("../../adapters/nats/index.mjs")),
            ("package.json", include_str!("../../adapters/nats/package.json")),
            ("package-lock.json", include_str!("../../adapters/nats/package-lock.json")),
        ],
    },
    Adapter {
        name: "rabbitmq",
        package: "amqplib",
        files: [
            ("index.mjs", include_str!("../../adapters/rabbitmq/index.mjs")),
            ("package.json", include_str!("../../adapters/rabbitmq/package.json")),
            ("package-lock.json", include_str!("../../adapters/rabbitmq/package-lock.json")),
        ],
    },
];

// Geist and Geist Mono, under the SIL Open Font License (see ui/fonts/OFL-LICENSE.txt).
const FONT_SANS: &[u8] = include_bytes!("../ui/fonts/Geist.woff2");
const FONT_MONO: &[u8] = include_bytes!("../ui/fonts/GeistMono.woff2");

const USAGE: &str = "streamview: see what is happening on your event streams

START HERE
  streamview demo
      A made-up order system, live. No data and no setup. Opens the browser.
      Add --public to host it for other people: read-only, the last hour only,
      and reachable from other computers.

  streamview kafka [--brokers HOST:PORT[,...]]
      Read your Kafka topics and show them live. Needs Node.js. Opens the browser.
      Without --brokers: localhost:9092.
      Options: --topics REGEX  --include-internal  --latest  --group NAME
               --correlation-field NAME  --correlation-key  --type-prefix TEXT  --db PATH
      For a broker that needs TLS or a login:
               --tls  --ca FILE  --cert FILE --key FILE
               --user NAME --password TEXT  --mechanism plain|scram-sha-256|scram-sha-512
               The password can also be in STREAMVIEW_KAFKA_PASSWORD.

  streamview nats [--servers HOST:PORT[,...]]
      Listen to your NATS subjects and JetStream streams. Needs Node.js. Opens the browser.
      Without --servers: localhost:4222.
      Options: --subjects SUBJECT[,...]  --depth N  --latest  --no-jetstream
               --correlation-field NAME  --type-prefix TEXT  --db PATH
               --user NAME --password TEXT, or --token TEXT, or --creds FILE

  streamview rabbitmq [--url amqp://USER:PASSWORD@HOST:5672]
      Listen to your RabbitMQ exchanges. Needs Node.js. Opens the browser.
      Without --url: amqp://localhost.
      It makes a queue of its own, so your consumers still get every message.
      Options: --exchanges NAME[,...]  --routing-keys KEY[,...]  --trace  --depth N
               --management URL  --no-management
               --correlation-field NAME  --type-prefix TEXT  --db PATH

  streamview webhooks
      Show the webhooks that other services send to you. Opens the browser.
      Give each service its own address:  POST /webhooks/NAME  (for example /webhooks/stripe).
      streamview makes one event of each webhook, with the type from its headers or body.
      Options: --correlation-field NAME[,NAME]  --db PATH
      A service on the internet needs a public address: use a tunnel, or --host 0.0.0.0.
      streamview does not check signatures. Each server that stores events takes webhooks.

OTHER COMMANDS
  streamview day
      One full mock day (about 5 million events), not live.

  streamview serve [FILE|-] [--db PATH]
      Ingest events (one JSON object per line) from FILE or standard input (-),
      and from HTTP:  POST /events  with one event, a JSON array, or one per line.
      A line can be a CloudEvent or a plain JSON record, as in an archive from an S3
      bucket. FILE can be a gzip file. For plain records, name the fields:
      Options: --type-field NAME  --type TEXT  --time-field NAME
               --correlation-field NAME   (NAME can be a.b.c, or a list: one,two)
               --sort   hold all events to the end of the input, then put them in time order
      Events are stored in SQLite (default ./streamview.db) and reloaded on restart.
      kafka, nats, rabbitmq and webhooks store their events in the same way.

  streamview mock [--rate ORDERS_PER_SECOND] [--backfill SECONDS] [--once]
      Print a made-up order system as CloudEvents.

  streamview docs [NAME | --all | --search TEXT]
      The documentation of this version, as Markdown. It is in the program, so it needs
      no network. With no argument: the list of pages. AI agents: read this first.

  streamview update
      Get the latest version. It replaces this program.

  streamview telemetry [on | off | status]
      Turn the anonymous usage data on or off, or show if it is on. See TELEMETRY below.

  streamview --version
      Print the version.

  streamview COMMAND --help, or streamview help COMMAND
      What one command does, and all of its options.

FOR ALL COMMANDS THAT SHOW A PAGE
  --port N      default 4747
  --host ADDR   default 127.0.0.1 (this computer only)
  --title TEXT  the name at the top of the page. Default: the address of the server.
  --open        open the browser      --no-open   do not open the browser

FOR demo, kafka, nats, rabbitmq, webhooks AND serve
  --keep SECONDS   delete events older than this (by event time). Default: keep all.
  --read-only      visitors cannot send events, or save sets, colours, pins or notes;
                   the page keeps those in each visitor's own browser instead.
  --icon VALUE     the icon of each lane whose events do not ask for one: a file with an
                   image, an http(s) address of an image, the name of an icon of the page
                   (kafka, nats, rabbitmq, sns, sqs, eventbridge, webhook), or an emoji.
                   An event asks for an icon with an `icon` attribute. For plain JSON
                   records: --icon-field NAME. For a webhook: ?icon=VALUE in its address.
  --no-index       do not keep an index of all values. The page can then filter only on
                   the fields that have few different values. The index is in memory.

NEW VERSIONS
  One time each day, streamview asks GitHub for the number of the latest version, and
  prints one line if there is a newer one. It sends nothing about you or your events.
  To turn this off, set STREAMVIEW_NO_UPDATE_CHECK=1.

TELEMETRY
  streamview sends anonymous usage data to EventCatalog: the command, the names of the
  flags (not their values), counts of events and lanes, and the features of the page that
  you use. It never sends your events, their types, or names, addresses or paths. Each
  computer has a random ID. To turn it off: streamview telemetry off, or set
  DO_NOT_TRACK=1 or STREAMVIEW_TELEMETRY_DISABLED=1. What it sends:
  https://www.eventcatalog.dev/tools/streamview/docs/reference/telemetry
";

// ---- HTTP -----------------------------------------------------------------------

struct Request {
    method: String,
    path: String,
    query: String,
    /// All headers, with the names in lower case. A webhook says what it is in them.
    headers: Vec<(String, String)>,
    body: Vec<u8>,
    /// Does the browser accept a gzip answer?
    gzip: bool,
    /// The tag of the copy that the browser has, if it has one.
    if_none_match: Option<String>,
}

const MAX_BODY: usize = 64 << 20;

/// With --read-only, visitors can look but not change anything: no events in, no settings saved.
static READ_ONLY: AtomicBool = AtomicBool::new(false);
/// Set by `demo`, so the page can say that the data is made up.
static DEMO: AtomicBool = AtomicBool::new(false);
/// `--title`: the name that the page shows at the top, in place of the address of the server.
static TITLE: OnceLock<String> = OnceLock::new();
/// From `--type-field`, `--time-field` and `--correlation-field`: where a plain JSON record
/// or the body of a webhook says what it is. See record.rs and webhook.rs.
static MAPPING: OnceLock<record::Mapping> = OnceLock::new();
/// For telemetry: when the program started, and how many times the page was loaded.
static STARTED: OnceLock<Instant> = OnceLock::new();
static PAGE_LOADS: AtomicU64 = AtomicU64::new(0);
static FIRST_EVENT: Once = Once::new();

/// Reads a body that comes in pieces, each with its length before it (`Transfer-Encoding:
/// chunked`). Some programs send a webhook this way.
fn read_chunked(reader: &mut impl BufRead) -> Option<Vec<u8>> {
    let mut body = Vec::new();
    loop {
        let mut line = String::new();
        reader.read_line(&mut line).ok()?;
        let size = usize::from_str_radix(line.trim().split(';').next()?.trim(), 16).ok()?;
        if body.len() + size > MAX_BODY {
            return None;
        }
        let mut piece = vec![0; size + 2];   // the piece, and the line end after it
        reader.read_exact(&mut piece).ok()?;
        if size == 0 {
            return Some(body);
        }
        body.extend_from_slice(&piece[..size]);
    }
}

fn read_request(stream: &TcpStream) -> Option<Request> {
    let mut reader = BufReader::new(stream.try_clone().ok()?);
    let mut line = String::new();
    reader.read_line(&mut line).ok()?;
    let mut parts = line.split_whitespace();
    let (method, target) = (parts.next()?.to_string(), parts.next()?.to_string());

    let (mut length, mut gzip, mut if_none_match) = (0, false, None);
    let (mut headers, mut chunked, mut waits) = (Vec::new(), false, false);
    loop {
        let mut header = String::new();
        if reader.read_line(&mut header).ok()? <= 2 {
            break;
        }
        if let Some((name, value)) = header.split_once(':') {
            if name.eq_ignore_ascii_case("content-length") {
                length = value.trim().parse().ok()?;
            } else if name.eq_ignore_ascii_case("accept-encoding") {
                gzip = value.split(',').any(|part| part.trim().split(';').next() == Some("gzip"));
            } else if name.eq_ignore_ascii_case("if-none-match") {
                if_none_match = Some(value.trim().to_string());
            } else if name.eq_ignore_ascii_case("transfer-encoding") {
                chunked = value.to_ascii_lowercase().contains("chunked");
            } else if name.eq_ignore_ascii_case("expect") {
                waits = value.trim().eq_ignore_ascii_case("100-continue");
            }
            headers.push((name.trim().to_ascii_lowercase(), value.trim().to_string()));
        }
    }
    if length > MAX_BODY {
        return None;
    }
    let (path, query) = target.split_once('?').unwrap_or((&target, ""));
    // A read-only server refuses every request that has a body, so it does not read one.
    // The one exception is an export: its body is a list of numbers, of a limited length.
    let export = path == "/api/export" && length <= EXPORT_MAX * 12;
    let refuses = READ_ONLY.load(Ordering::Relaxed) && !export;
    if waits && !refuses && (length > 0 || chunked) {
        // The sender waits for a sign before it sends a large body.
        let _ = (&*stream).write_all(b"HTTP/1.1 100 Continue\r\n\r\n");
    }
    let body = if refuses {
        Vec::new()
    } else if chunked {
        read_chunked(&mut reader)?
    } else {
        let mut body = vec![0; length];
        reader.read_exact(&mut body).ok()?;
        body
    };

    Some(Request { method, path: path.to_string(), query: query.to_string(), headers, body, gzip, if_none_match })
}

fn respond(stream: &mut TcpStream, status: &str, content_type: &str, body: &[u8]) {
    let head = format!(
        "HTTP/1.1 {status}\r\nContent-Type: {content_type}\r\nContent-Length: {}\r\nCache-Control: no-store\r\nConnection: close\r\n\r\n",
        body.len()
    );
    let _ = stream.write_all(head.as_bytes()).and_then(|_| stream.write_all(body));
}

/// Sends one of the files that are in the program: the page, the engine, or a font.
/// These files change only with a new version of the program. So each has a tag, and a
/// browser that has the same copy gets a short "not modified" answer and no file.
/// `packed` is the same file compressed with gzip, for a browser that accepts it.
fn respond_file(stream: &mut TcpStream, request: &Request, content_type: &str, plain: &[u8], packed: Option<&[u8]>) {
    use std::hash::{Hash, Hasher};
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    plain.hash(&mut hasher);
    let tag = format!("\"{}-{:x}\"", env!("CARGO_PKG_VERSION"), hasher.finish());
    if request.if_none_match.as_deref() == Some(tag.as_str()) {
        let head = format!("HTTP/1.1 304 Not Modified\r\nETag: {tag}\r\nCache-Control: no-cache\r\nVary: Accept-Encoding\r\nConnection: close\r\n\r\n");
        let _ = stream.write_all(head.as_bytes());
        return;
    }
    let (body, encoding) = match packed.filter(|_| request.gzip) {
        Some(packed) => (packed, "Content-Encoding: gzip\r\n"),
        None => (plain, ""),
    };
    // no-cache: the browser keeps the file, and asks each time if it is still current.
    let head = format!(
        "HTTP/1.1 200 OK\r\nContent-Type: {content_type}\r\n{encoding}Content-Length: {}\r\nETag: {tag}\r\nCache-Control: no-cache\r\nVary: Accept-Encoding\r\nConnection: close\r\n\r\n",
        body.len()
    );
    let _ = stream.write_all(head.as_bytes()).and_then(|_| stream.write_all(body));
}

fn json(stream: &mut TcpStream, status: &str, body: String) {
    respond(stream, status, "application/json", body.as_bytes());
}

/// `--icon VALUE`: a file with an image becomes a `data:` address, so that the page needs
/// nothing but the server. Each other value stays as it is.
fn icon_option(value: &str) -> Result<String, String> {
    let path = std::path::Path::new(value);
    if !path.is_file() {
        return ingest::icon_value(value).map(String::from).ok_or_else(|| format!("--icon: `{value}` is not a file, an http(s) or data:image address, the name of an icon, or one or two characters"));
    }
    let kind = match path.extension().and_then(|extension| extension.to_str()).map(str::to_ascii_lowercase).as_deref() {
        Some("svg") => "image/svg+xml",
        Some("png") => "image/png",
        Some("jpg" | "jpeg") => "image/jpeg",
        Some("gif") => "image/gif",
        Some("webp") => "image/webp",
        Some("ico") => "image/x-icon",
        _ => return Err(format!("--icon: {value} must be an svg, png, jpg, gif, webp, or ico file")),
    };
    let bytes = std::fs::read(path).map_err(|error| format!("--icon: cannot read {value}: {error}"))?;
    const LETTERS: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut text = format!("data:{kind};base64,");
    for chunk in bytes.chunks(3) {
        let group = (chunk[0] as u32) << 16 | (*chunk.get(1).unwrap_or(&0) as u32) << 8 | *chunk.get(2).unwrap_or(&0) as u32;
        for position in 0..4 {
            text.push(if position <= chunk.len() { LETTERS[(group >> (18 - 6 * position) & 63) as usize] as char } else { '=' });
        }
    }
    ingest::icon_value(&text).map(String::from).ok_or_else(|| format!("--icon: {value} is too large. The limit is approximately 44 KB"))
}

/// The value of one query parameter, with %XX and + decoded.
fn query_value(query: &str, name: &str) -> Option<String> {
    let raw = query.split('&').find_map(|pair| pair.split_once('=').filter(|(key, _)| *key == name).map(|(_, value)| value))?;
    let bytes = raw.as_bytes();
    let (mut out, mut at) = (Vec::with_capacity(bytes.len()), 0);
    while at < bytes.len() {
        match bytes[at] {
            b'%' if at + 2 < bytes.len() + 0 && raw.is_char_boundary(at + 1) => {
                let hex = raw.get(at + 1..at + 3).and_then(|pair| u8::from_str_radix(pair, 16).ok())?;
                out.push(hex);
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

// ---- live mode ------------------------------------------------------------------

/// Everything `serve` shares between its threads.
struct Live {
    ingest: Mutex<Ingest>,
    /// Every frame sent so far. A browser gets all of it, then follows it as it grows.
    log: Mutex<Log>,
    grew: Condvar,
    rows: Mutex<Sender<Stored>>,
    db_path: String,
    /// One connection for all requests that only read. To open a connection for each
    /// request costs more than the read itself.
    reader: Mutex<Connection>,
    /// How many times each plain record was seen, by a hash of its text. See record.rs.
    records: Mutex<std::collections::HashMap<u64, u32>>,
}

/// The frames, and how many times old events were dropped from them. After a drop the
/// frames start again from the first kept event, so every browser must load them afresh.
#[derive(Default)]
struct Log {
    bytes: Vec<u8>,
    epoch: u64,
}

impl Live {
    fn publish(&self, released: Released) {
        if !released.frames.is_empty() {
            self.log.lock().unwrap().bytes.extend(released.frames);
            self.grew.notify_all();
        }
        let rows = self.rows.lock().unwrap();
        for row in released.rows {
            let _ = rows.send(row);
        }
    }

    /// Takes one event, a JSON array of events, or one event per line.
    /// Returns (accepted, rejected).
    fn take(&self, text: &str) -> (u32, u32) {
        self.take_from(text, None)
    }

    /// As `take`. With an `origin` (a file name, `stdin` or `events`), a line that is JSON
    /// but not a CloudEvent is a plain record, and becomes an event: see record.rs.
    fn take_from(&self, text: &str, origin: Option<&str>) -> (u32, u32) {
        let text = text.trim();
        let mut ingest = self.ingest.lock().unwrap();
        let (mut accepted, mut rejected) = (0, 0);
        let mut accept = |ingest: &mut Ingest, event: &str| {
            if ingest.accept(event).is_ok() {
                accepted += 1;
                return;
            }
            let wrapped = origin.and_then(|origin| record::wrap(event, origin, MAPPING.get_or_init(record::Mapping::default), &mut self.records.lock().unwrap()));
            match wrapped {
                Some(events) => {
                    // The line was counted as one event that was refused. It is neither.
                    ingest.stats.received -= 1;
                    ingest.stats.rejected -= 1;
                    for event in &events {
                        match ingest.accept(event) {
                            Ok(()) => accepted += 1,
                            Err(_) => rejected += 1,
                        }
                    }
                }
                None => rejected += 1,
            }
        };
        match serde_json::from_str::<Vec<serde_json::Value>>(text) {
            Ok(events) if text.starts_with('[') => events.iter().for_each(|event| accept(&mut ingest, &event.to_string())),
            _ => text.lines().map(str::trim).filter(|line| !line.is_empty()).for_each(|line| accept(&mut ingest, line)),
        }
        let released = ingest.release(false);
        self.publish(released);
        if accepted > 0 {
            FIRST_EVENT.call_once(|| telemetry::capture("source_first_event", json!({ "via": via(origin), "seconds": seconds_up() })));
        }
        (accepted, rejected)
    }

    fn flush(&self) {
        // Publish while holding the ingest lock, as `take` does: the store writer relies on
        // that to know that no rows are on their way when it drops old events.
        let mut ingest = self.ingest.lock().unwrap();
        let released = ingest.release(true);
        self.publish(released);
    }
}

fn open_store(path: &str) -> rusqlite::Result<Connection> {
    let connection = Connection::open(path)?;
    connection.execute_batch(
        "PRAGMA journal_mode = WAL;
         PRAGMA synchronous = NORMAL;
         CREATE TABLE IF NOT EXISTS events (
             seq       INTEGER PRIMARY KEY,
             time      REAL NOT NULL,
             type      TEXT NOT NULL,
             violation TEXT,
             body      TEXT NOT NULL
         );
         CREATE TABLE IF NOT EXISTS settings (key TEXT PRIMARY KEY, value TEXT NOT NULL);",
    )?;
    Ok(connection)
}

/// Writes rows in batches: a transaction per hundred milliseconds, or per two thousand rows.
fn store_writer(mut connection: Connection, rows: mpsc::Receiver<Stored>, live: Arc<Live>, keep: Option<f64>) {
    let mut batch: Vec<Stored> = Vec::new();
    // Dropping old events makes every browser load again, so do it only now and then.
    let every = Duration::from_secs_f64(keep.map_or(0.0, |keep| (keep / 4000.0).clamp(10.0, 900.0)));
    let mut dropped_at = std::time::Instant::now();
    let mut batch_began = std::time::Instant::now();
    loop {
        if let Some(keep) = keep.filter(|_| dropped_at.elapsed() >= every) {
            dropped_at = std::time::Instant::now();
            drop_old(&mut connection, &rows, &live, keep);
        }
        let closed = match rows.recv_timeout(Duration::from_millis(100)) {
            Ok(row) => {
                if batch.is_empty() {
                    batch_began = std::time::Instant::now();
                }
                batch.push(row);
                // A steady flow never leaves a pause of a hundred milliseconds, so the age
                // of the batch decides too. If not, a new event would wait for two thousand
                // others before the page could open it or export it.
                if batch.len() < 2000 && batch_began.elapsed() < Duration::from_millis(100) {
                    continue;
                }
                false
            }
            Err(RecvTimeoutError::Timeout) => false,
            Err(RecvTimeoutError::Disconnected) => true,
        };
        if !batch.is_empty() {
            if let Err(error) = write_rows(&mut connection, &batch) {
                eprintln!("error: could not store {} events: {error}", batch.len());
            }
            batch.clear();
        }
        if closed {
            return;
        }
    }
}

fn write_rows(connection: &mut Connection, batch: &[Stored]) -> rusqlite::Result<()> {
    let transaction = connection.transaction()?;
    {
        let mut insert = transaction.prepare_cached("INSERT OR REPLACE INTO events (seq, time, type, violation, body) VALUES (?1, ?2, ?3, ?4, ?5)")?;
        for row in batch {
            insert.execute(params![row.seq, row.time, row.kind, row.violation, row.body])?;
        }
    }
    transaction.commit()
}

/// Replays every stored event into `ingest`, and returns the frames.
fn replay_store(connection: &Connection, ingest: &mut Ingest) -> rusqlite::Result<Vec<u8>> {
    let mut frames = Vec::new();
    let mut select = connection.prepare("SELECT seq, time, body FROM events ORDER BY seq")?;
    let rows = select.query_map([], |row| Ok((row.get::<_, u32>(0)?, row.get::<_, f64>(1)?, row.get::<_, String>(2)?)))?;
    for (seq, time, body) in rows.flatten() {
        frames.extend(ingest.replay(seq, time, body));
    }
    Ok(frames)
}

/// Deletes events older than `keep` milliseconds, from the store and from memory. Memory
/// is rebuilt from the store, and the browsers are told to load again.
fn drop_old(connection: &mut Connection, rows: &mpsc::Receiver<Stored>, live: &Live, keep: f64) {
    // Nothing is released or published while this lock is held, so after the channel is
    // empty the store holds every event that the browsers have seen.
    let mut ingest = live.ingest.lock().unwrap();
    let waiting: Vec<Stored> = rows.try_iter().collect();
    let result = write_rows(connection, &waiting).and_then(|_| connection.execute("DELETE FROM events WHERE time < ?1", params![time::now_ms() - keep])).and_then(|deleted| {
        if deleted == 0 {
            return Ok(0);
        }
        ingest.forget();
        let frames = replay_store(connection, &mut ingest)?;
        let mut log = live.log.lock().unwrap();
        log.bytes = frames;
        log.epoch += 1;
        live.grew.notify_all();
        Ok(deleted)
    });
    match result {
        Ok(0) => {}
        Ok(deleted) => println!("dropped {deleted} events older than {} seconds", keep / 1000.0),
        Err(error) => eprintln!("error: could not drop old events: {error}"),
    }
}

/// Sends the whole frame log, then keeps sending as it grows, as a chunked response.
fn stream_frames(live: &Live, stream: &mut TcpStream) {
    let head = "HTTP/1.1 200 OK\r\nContent-Type: application/octet-stream\r\nTransfer-Encoding: chunked\r\nCache-Control: no-store\r\nConnection: close\r\n\r\n";
    if stream.write_all(head.as_bytes()).is_err() {
        return;
    }
    let mut sent = 0;
    let epoch = live.log.lock().unwrap().epoch;
    loop {
        let chunk = {
            let mut log = live.log.lock().unwrap();
            while log.bytes.len() == sent && log.epoch == epoch {
                log = live.grew.wait_timeout(log, Duration::from_secs(20)).unwrap().0;
            }
            if log.epoch != epoch {
                // Old events were dropped. End the response cleanly; the page asks again
                // and gets the shorter log from its start.
                let _ = stream.write_all(b"0\r\n\r\n");
                return;
            }
            log.bytes[sent..log.bytes.len().min(sent + (1 << 20))].to_vec()
        };
        let sending = stream
            .write_all(format!("{:x}\r\n", chunk.len()).as_bytes())
            .and_then(|_| stream.write_all(&chunk))
            .and_then(|_| stream.write_all(b"\r\n"))
            .and_then(|_| stream.flush());
        if sending.is_err() {
            return; // the browser went away
        }
        sent += chunk.len();
    }
}

/// The events where each given field has the given value: see index.rs. `q` is a JSON
/// list of `{"path": [...], "value": ...}`. With `since`, only events with that sequence
/// number or a higher one. The answer is 32-bit numbers, the low byte first: how many times
/// the server dropped old events, the sequence number to give as `since` the next time,
/// and then the list that `Index::matches` gives.
fn matching_events(live: &Live, query: &str) -> Option<Vec<u8>> {
    if !index::enabled() {
        return None;
    }
    let wanted: Vec<serde_json::Value> = serde_json::from_str(&query_value(query, "q")?).ok()?;
    let criteria: Vec<index::Criterion> = wanted.iter().map(|one| index::Criterion::new(one.get("path")?.as_array()?, one.get("value")?)).collect::<Option<_>>()?;
    if criteria.is_empty() || criteria.len() > 16 {
        return None;
    }
    let since = query_value(query, "since").and_then(|text| text.parse().ok()).unwrap_or(0);
    // The lock on `ingest` is held for the epoch too: old events are dropped under it.
    let ingest = live.ingest.lock().unwrap();
    let found = ingest.index.matches(&criteria, since);
    let head = [live.log.lock().unwrap().epoch as u32, ingest.stored()];
    drop(ingest);
    Some(head.iter().chain(&found).flat_map(|number| number.to_le_bytes()).collect())
}

/// The fields that have the text that a person typed, each with its number of events:
/// see `Index::find`. The text is a value as text, and also as a number or as `true` or
/// `false` if it reads as one. With `path`, a JSON list, it looks in that field only.
fn find_value(live: &Live, query: &str) -> Option<String> {
    if !index::enabled() {
        return None;
    }
    let text = query_value(query, "value").filter(|text| !text.is_empty() && text.len() <= 4096)?;
    let mut values = vec![serde_json::Value::String(text.clone())];
    if let Ok(other @ (serde_json::Value::Number(_) | serde_json::Value::Bool(_))) = serde_json::from_str(text.trim()) {
        values.push(other);
    }
    let only: Option<Vec<serde_json::Value>> = match query_value(query, "path") {
        Some(path) => Some(serde_json::from_str(&path).ok()?),
        None => None,
    };
    let found = live.ingest.lock().unwrap().index.find(&values, only.as_deref(), 12);
    Some(serde_json::Value::from(found.into_iter().map(|one| serde_json::json!({ "path": one.path, "value": one.value, "events": one.events })).collect::<Vec<_>>()).to_string())
}

fn stored_event(live: &Live, seq: &str) -> Option<String> {
    let seq: u32 = seq.parse().ok()?;
    let connection = live.reader.lock().unwrap();
    let (violation, body): (Option<String>, String) = connection
        .query_row("SELECT violation, body FROM events WHERE seq = ?1", params![seq], |row| Ok((row.get(0)?, row.get(1)?)))
        .ok()?;
    Some(format!("{{\"seq\":{seq},\"violation\":{},\"event\":{body}}}", serde_json::json!(violation)))
}

/// The most events that one export gives. The page asks for the events that are in view,
/// and a view of more than this is not something to replay or to attach to a bug.
const EXPORT_MAX: usize = 100_000;

/// The stored events with the given sequence numbers, one JSON object per line and in the
/// order asked for. That is the format that `streamview serve` and `POST /events` read, so
/// an export can be played into another streamview, or into a service of your own.
/// A number that is not in the store (the event was deleted since) is left out.
fn export_events(live: &Live, body: &[u8]) -> Result<(String, usize), String> {
    let seqs: Vec<u32> = serde_json::from_slice(body).map_err(|_| "the body must be a JSON array of sequence numbers".to_string())?;
    if seqs.len() > EXPORT_MAX {
        return Err(format!("too many events: {} asked for, and the maximum is {EXPORT_MAX}", seqs.len()));
    }
    // A connection of its own: an export can wait and can take long, and the other
    // requests must not wait for it.
    let connection = Connection::open_with_flags(&live.db_path, OpenFlags::SQLITE_OPEN_READ_ONLY).map_err(|error| error.to_string())?;
    // The page gets a new event a moment before the store has it. Wait for the store to
    // have the newest event that was asked for, so that a live view is exported whole.
    if let Some(newest) = seqs.iter().max() {
        for _ in 0..30 {
            let stored: Option<u32> = connection.query_row("SELECT max(seq) FROM events", [], |row| row.get(0)).unwrap_or(None);
            if stored.is_some_and(|stored| stored >= *newest) {
                break;
            }
            thread::sleep(Duration::from_millis(100));
        }
    }
    let (mut lines, mut count) = (String::new(), 0);
    // SQLite takes a limited number of values in one statement, so ask in pieces.
    for piece in seqs.chunks(500) {
        let marks = vec!["?"; piece.len()].join(",");
        // All pieces but the last have the same text, so SQLite prepares the statement one time.
        let mut statement = connection.prepare_cached(&format!("SELECT seq, body FROM events WHERE seq IN ({marks})")).map_err(|error| error.to_string())?;
        let found: std::collections::HashMap<u32, String> = statement
            .query_map(rusqlite::params_from_iter(piece.iter()), |row| Ok((row.get(0)?, row.get(1)?)))
            .and_then(|rows| rows.collect())
            .map_err(|error| error.to_string())?;
        for seq in piece {
            if let Some(event) = found.get(seq) {
                lines.push_str(event);
                lines.push('\n');
                count += 1;
            }
        }
    }
    Ok((lines, count))
}

/// What people have configured, stored as one JSON value per key: `sets` is an array,
/// `colors` an object from event type to colour, `pins` an array of event types, `order`
/// an array of lanes in the order that a person dragged them into, and
/// `notes` an array of the notes people have left on the timeline.
fn read_setting(live: &Live, key: &str, empty: &str) -> String {
    live.reader
        .lock()
        .unwrap()
        .query_row("SELECT value FROM settings WHERE key = ?1", params![key], |row| row.get(0))
        .unwrap_or_else(|_| empty.to_string())
}

fn write_setting(live: &Live, key: &str, body: &[u8]) -> Result<(), String> {
    let value: serde_json::Value = serde_json::from_slice(body).map_err(|error| format!("not JSON: {error}"))?;
    let wants_array = key != "colors";   // sets, pins and notes are lists; colours map a type to a colour
    let right_shape = if wants_array { value.is_array() } else { value.is_object() };
    if !right_shape || body.len() > 256 * 1024 {
        return Err(format!("{key} must be a JSON {} of at most 256 KB", if wants_array { "array" } else { "object" }));
    }
    let connection = Connection::open(&live.db_path).map_err(|error| error.to_string())?;
    // The event writer may hold the database for a moment.
    connection.busy_timeout(Duration::from_secs(3)).map_err(|error| error.to_string())?;
    connection
        .execute("INSERT INTO settings (key, value) VALUES (?1, ?2) ON CONFLICT(key) DO UPDATE SET value = excluded.value", params![key, value.to_string()])
        .map(|_| ())
        .map_err(|error| error.to_string())
}

fn handle_live(live: &Live, request: &Request, stream: &mut TcpStream) {
    // An export only reads. It is a POST because the list of events is too long for an address.
    let reads = request.method == "GET" || (request.method == "POST" && request.path == "/api/export");
    if !reads && READ_ONLY.load(Ordering::Relaxed) {
        return json(stream, "403 Forbidden", "{\"error\":\"this streamview is read-only\"}".into());
    }
    match (request.method.as_str(), request.path.as_str()) {
        ("GET", "/api/stream") => stream_frames(live, stream),
        ("GET", "/api/correlation") => {
            let found = query_value(&request.query, "value").and_then(|value| live.ingest.lock().unwrap().correlation_id(&value));
            match found {
                Some(id) => json(stream, "200 OK", format!("{{\"id\":{id}}}")),
                // Not an error: the page asks this while a person types, to see if the text is an ID.
                None => json(stream, "200 OK", "{\"id\":null}".into()),
            }
        }
        ("GET", "/api/match") => match matching_events(live, &request.query) {
            Some(answer) => respond(stream, "200 OK", "application/octet-stream", &answer),
            None => json(stream, "400 Bad Request", "{\"error\":\"q must be a JSON list of {path, value}, and the index must be on\"}".into()),
        },
        ("GET", "/api/find") => match find_value(live, &request.query) {
            Some(answer) => json(stream, "200 OK", answer),
            None => json(stream, "400 Bad Request", "{\"error\":\"give a value, and the index must be on\"}".into()),
        },
        ("GET", "/api/paths") => {
            let paths = live.ingest.lock().unwrap().index.paths();
            json(stream, "200 OK", serde_json::Value::from(paths.into_iter().map(|(path, lanes)| serde_json::json!({ "path": path, "lanes": lanes })).collect::<Vec<_>>()).to_string());
        }
        ("GET", "/api/sets") => json(stream, "200 OK", read_setting(live, "sets", "[]")),
        ("GET", "/api/colors") => json(stream, "200 OK", read_setting(live, "colors", "{}")),
        ("GET", "/api/pins") => json(stream, "200 OK", read_setting(live, "pins", "[]")),
        ("GET", "/api/order") => json(stream, "200 OK", read_setting(live, "order", "[]")),
        ("GET", "/api/notes") => json(stream, "200 OK", read_setting(live, "notes", "[]")),
        ("PUT", "/api/sets" | "/api/colors" | "/api/pins" | "/api/order" | "/api/notes") => match write_setting(live, &request.path["/api/".len()..], &request.body) {
            Ok(()) => json(stream, "200 OK", "{\"saved\":true}".into()),
            Err(error) => json(stream, "400 Bad Request", serde_json::json!({ "error": error }).to_string()),
        },
        ("GET", "/api/stats") => {
            let ingest = live.ingest.lock().unwrap();
            let stats = ingest.stats;
            json(stream, "200 OK", format!("{{\"received\":{},\"stored\":{},\"rejected\":{},\"late\":{},\"future\":{},\"duplicates\":{},\"indexBytes\":{}}}", stats.received, ingest.stored(), stats.rejected, stats.late, stats.future, stats.duplicates, ingest.index.bytes()));
        }
        ("GET", path) if path.starts_with("/api/event/") => match stored_event(live, &path["/api/event/".len()..]) {
            Some(body) => json(stream, "200 OK", body),
            None => json(stream, "404 Not Found", "{\"error\":\"no such event\"}".into()),
        },
        ("POST", "/api/export") => match export_events(live, &request.body) {
            Ok((lines, count)) => {
                let head = format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: application/x-ndjson\r\nX-Streamview-Events: {count}\r\nContent-Disposition: attachment; filename=\"streamview-export.ndjson\"\r\nContent-Length: {}\r\nCache-Control: no-store\r\nConnection: close\r\n\r\n",
                    lines.len()
                );
                let _ = stream.write_all(head.as_bytes()).and_then(|_| stream.write_all(lines.as_bytes()));
            }
            Err(error) => json(stream, "400 Bad Request", serde_json::json!({ "error": error }).to_string()),
        },
        ("POST", "/events") => match std::str::from_utf8(&request.body) {
            Ok(text) => {
                let (accepted, rejected) = live.take_from(text, Some("events"));
                json(stream, "202 Accepted", format!("{{\"accepted\":{accepted},\"rejected\":{rejected}}}"));
            }
            Err(_) => json(stream, "400 Bad Request", "{\"error\":\"body is not UTF-8\"}".into()),
        },
        ("GET" | "POST", path) if path.starts_with("/webhooks/") => handle_webhook(live, request, &path["/webhooks/".len()..], stream),
        _ => respond(stream, "404 Not Found", "text/plain", b"not found"),
    }
}

/// `POST /webhooks/NAME`: makes an event of what a service sends. See webhook.rs.
fn handle_webhook(live: &Live, request: &Request, name: &str, stream: &mut TcpStream) {
    let name = name.trim_end_matches('/');
    if !webhook::valid_name(name) {
        return json(stream, "404 Not Found", "{\"error\":\"the address of a webhook is /webhooks/NAME, where NAME has letters, digits, and . _ -\"}".into());
    }
    // A service that asks the address to prove itself gets its text back, and makes no event.
    if let Some(answer) = webhook::challenge(&request.method, &request.query, &request.body) {
        return respond(stream, "200 OK", "text/plain", answer.as_bytes());
    }
    if request.method != "POST" {
        return json(stream, "405 Method Not Allowed", "{\"error\":\"send a webhook with POST\"}".into());
    }
    let delivery = webhook::Delivery { name, query: &request.query, headers: &request.headers, body: &request.body, correlation_fields: MAPPING.get().map_or(&[], |mapping| mapping.correlation_fields.as_slice()) };
    match webhook::to_cloudevent(&delivery) {
        Ok(event) => {
            let (accepted, _) = live.take(&event);
            let made: serde_json::Value = serde_json::from_str(&event).unwrap_or_default();
            json(stream, "200 OK", serde_json::json!({ "accepted": accepted == 1, "type": made["type"], "id": made["id"] }).to_string());
        }
        Err(error) => json(stream, "400 Bad Request", serde_json::json!({ "error": error }).to_string()),
    }
}

fn handle(live: Option<&Live>, mut stream: TcpStream) {
    let Some(request) = read_request(&stream) else { return };
    match (request.method.as_str(), request.path.as_str()) {
        ("GET", "/" | "/index.html") => {
            PAGE_LOADS.fetch_add(1, Ordering::Relaxed);
            respond_file(&mut stream, &request, "text/html; charset=utf-8", PAGE.as_bytes(), Some(PAGE_GZ))
        }
        // What the page reports for telemetry. Only known events and properties pass: see telemetry.rs.
        ("POST", "/api/usage") => {
            if let Some((event, properties)) = telemetry::page_event(&request.body) {
                telemetry::capture(&event, properties);
            }
            respond(&mut stream, "204 No Content", "text/plain", b"");
        }
        ("GET", "/engine.wasm") => respond_file(&mut stream, &request, "application/wasm", ENGINE, Some(ENGINE_GZ)),
        ("GET", "/fonts/Geist.woff2") => respond_file(&mut stream, &request, "font/woff2", FONT_SANS, None),
        ("GET", "/fonts/GeistMono.woff2") => respond_file(&mut stream, &request, "font/woff2", FONT_MONO, None),
        ("GET", path) if path == "/llms.txt" || path == "/llms-full.txt" || path.starts_with("/docs/") => match docs::served(path) {
            Some(text) => respond(&mut stream, "200 OK", "text/markdown; charset=utf-8", text.as_bytes()),
            None => respond(&mut stream, "404 Not Found", "text/plain", b"not found"),
        },
        ("GET", "/api/mode") => json(
            &mut stream,
            "200 OK",
            format!(
                "{{\"mode\":\"{}\",\"index\":{},\"readOnly\":{},\"demo\":{},\"latest\":{},\"telemetry\":{},\"title\":{}}}",
                if live.is_some() { "live" } else { "mock" },
                live.is_some() && index::enabled(),
                READ_ONLY.load(Ordering::Relaxed),
                DEMO.load(Ordering::Relaxed),
                live.map_or(0.0, |live| live.ingest.lock().unwrap().latest()),
                telemetry::enabled(),
                serde_json::Value::from(TITLE.get().map(String::as_str))
            ),
        ),
        _ => match live {
            Some(live) => handle_live(live, &request, &mut stream),
            None => respond(&mut stream, "404 Not Found", "text/plain", b"not found"),
        },
    }
}

/// Opens the store, replays what it holds, and starts the background threads.
fn start_live(db_path: &str, input: Option<Input>, keep: Option<f64>) -> Result<Arc<Live>, String> {
    let connection = open_store(db_path).map_err(|error| format!("{db_path}: {error}"))?;
    if let Some(keep) = keep {
        connection.execute("DELETE FROM events WHERE time < ?1", params![time::now_ms() - keep]).map_err(|error| error.to_string())?;
    }
    let mut ingest = Ingest::default();
    let log = replay_store(&connection, &mut ingest).map_err(|error| error.to_string())?;
    if ingest.stored() > 0 {
        println!("reloaded {} events from {db_path}", ingest.stored());
    }

    let (sender, receiver) = mpsc::channel();
    let reader = Connection::open_with_flags(db_path, OpenFlags::SQLITE_OPEN_READ_ONLY).map_err(|error| format!("{db_path}: {error}"))?;
    let _ = reader.busy_timeout(Duration::from_secs(3));
    let live = Arc::new(Live { ingest: Mutex::new(ingest), log: Mutex::new(Log { bytes: log, epoch: 0 }), grew: Condvar::new(), rows: Mutex::new(sender), db_path: db_path.to_string(), reader: Mutex::new(reader), records: Mutex::default() });
    let writer = live.clone();
    thread::spawn(move || store_writer(connection, receiver, writer, keep));

    // When traffic stops, the last events would otherwise wait in the reorder buffer forever.
    let ticker = live.clone();
    thread::spawn(move || loop {
        thread::sleep(Duration::from_millis(250));
        if ticker.ingest.lock().unwrap().is_idle_with_backlog() {
            ticker.flush();
        }
    });

    if let Some(Input { name: path, reader, origin, sort }) = input {
        let source = live.clone();
        // With --sort, no event comes out before the end of the input. Then all come out in
        // time order, however the input had them.
        source.ingest.lock().unwrap().hold = sort;
        thread::spawn(move || {
            let (mut accepted, mut rejected) = (0u64, 0u64);
            let reader = if origin.is_some() { unzip(reader) } else { reader };
            for line in reader.lines().map_while(Result::ok) {
                let (ok, bad) = source.take_from(&line, origin.as_deref());
                accepted += ok as u64;
                rejected += bad as u64;
            }
            source.ingest.lock().unwrap().hold = false;
            source.flush();
            println!("{path}: end of input, {accepted} events accepted, {rejected} rejected");
            // For an adapter or the demo, an end is a stop: often a connection that failed.
            telemetry::capture("input_ended", json!({ "via": via(origin.as_deref()), "seconds": seconds_up(), "accepted": accepted, "rejected": rejected }));
        });
    }
    Ok(live)
}

/// Where events come from: a name for messages, and the lines to read.
struct Input {
    name: String,
    reader: Box<dyn BufRead + Send>,
    /// Set for a file or standard input: a line that is not a CloudEvent is then a plain
    /// record, and this is where it says it came from.
    origin: Option<String>,
    /// Hold all events until the end of the input, then release them in time order.
    sort: bool,
}

fn file_input(path: &str, sort: bool) -> Result<Input, String> {
    let reader: Box<dyn BufRead + Send> = if path == "-" {
        Box::new(BufReader::new(io::stdin()))
    } else {
        Box::new(BufReader::new(std::fs::File::open(path).map_err(|error| format!("{path}: {error}"))?))
    };
    let origin = if path == "-" { "stdin".to_string() } else { path.rsplit(['/', '\\']).next().unwrap_or(path).to_string() };
    Ok(Input { name: path.to_string(), reader, origin: Some(origin), sort })
}

/// A gzip file starts with two known bytes. Archives are often compressed, and one input
/// can be many gzip files one after the other. This waits for the first bytes of the
/// input, so it runs on the thread that reads, not at the start.
fn unzip(mut reader: Box<dyn BufRead + Send>) -> Box<dyn BufRead + Send> {
    if reader.fill_buf().map_or(false, |start| start.starts_with(&[0x1f, 0x8b])) {
        return Box::new(BufReader::new(flate2::bufread::MultiGzDecoder::new(reader)));
    }
    reader
}

/// Runs a program and reads events from its standard output. Its messages go to our stderr.
fn child_input(name: &str, command: &mut Command) -> Result<Input, String> {
    // The child gets a pipe as its standard input that we never write to and never close.
    // The system closes it when this process ends, in whatever way, and that tells the
    // child to stop too.
    let mut child = command.env("STREAMVIEW_CHILD", "1").stdin(Stdio::piped()).stdout(Stdio::piped()).spawn().map_err(|error| format!("cannot start {name}: {error}"))?;
    std::mem::forget(child.stdin.take());
    let output = child.stdout.take().expect("the child has a piped stdout");
    Ok(Input { name: name.to_string(), reader: Box::new(BufReader::new(output)), origin: None, sort: false })
}

/// The made-up order system, from this same binary.
fn demo_input(args: &[String]) -> Result<Input, String> {
    let exe = std::env::current_exe().map_err(|error| error.to_string())?;
    let rate: f64 = number(args, "--rate", 5.0)?;
    child_input("demo", Command::new(exe).args(["mock", "--backfill", "900", "--rate", &rate.to_string()]))
}

/// Unpacks an adapter to a cache directory, and installs its one dependency there the
/// first time. Returns the directory.
fn prepare_adapter(adapter: &Adapter) -> Result<PathBuf, String> {
    let name = adapter.name;
    let base = std::env::var_os("HOME").map(|home| PathBuf::from(home).join(".cache")).unwrap_or_else(std::env::temp_dir);
    let dir = base.join("streamview").join(format!("{name}-adapter-{}", env!("CARGO_PKG_VERSION")));
    std::fs::create_dir_all(&dir).map_err(|error| format!("{}: {error}", dir.display()))?;
    for (file, text) in adapter.files {
        let path = dir.join(file);
        if std::fs::read_to_string(&path).ok().as_deref() != Some(text) {
            std::fs::write(&path, text).map_err(|error| format!("{}: {error}", path.display()))?;
        }
    }
    if !dir.join("node_modules").join(adapter.package).exists() {
        eprintln!("first run: installing the {name} adapter in {}", dir.display());
        let installed = Command::new("npm").args(["ci", "--omit=dev", "--no-audit", "--no-fund", "--loglevel=error"]).current_dir(&dir).stdout(Stdio::null()).status();
        match installed {
            Ok(status) if status.success() => {}
            Ok(_) => return Err(format!("npm could not install the {name} adapter (see the messages above)")),
            Err(_) => return Err(format!("`streamview {name}` needs Node.js and npm. Install Node.js from https://nodejs.org, then run the command again")),
        }
    }
    Ok(dir)
}

fn adapter_input(adapter: &Adapter, args: &[String]) -> Result<Input, String> {
    let dir = prepare_adapter(adapter)?;
    // The adapter looks up the flags it knows and ignores the rest, so it can have them all.
    child_input(adapter.name, Command::new("node").arg(dir.join("index.mjs")).args(&args[1..]).env("NODE_NO_WARNINGS", "1"))
        .map_err(|error| format!("{error}. `streamview {}` needs Node.js: https://nodejs.org", adapter.name))
}

fn flag<'a>(args: &'a [String], name: &str) -> Option<&'a str> {
    let index = args.iter().position(|arg| arg == name)?;
    args.get(index + 1).map(String::as_str)
}

fn number<T: std::str::FromStr>(args: &[String], name: &str, default: T) -> Result<T, String> {
    match flag(args, name) {
        Some(text) => text.parse().map_err(|_| format!("{name}: not a number: {text}")),
        None => Ok(default),
    }
}

// ---- help ------------------------------------------------------------------------

/// Every command. A first argument that is not one of these is an error.
const COMMANDS: [&str; 12] = ["demo", "kafka", "nats", "rabbitmq", "webhooks", "day", "serve", "mock", "docs", "update", "telemetry", "help"];
/// The commands that show a page, and the commands that also store events.
const PAGE_COMMANDS: [&str; 7] = ["demo", "kafka", "nats", "rabbitmq", "webhooks", "day", "serve"];
const LIVE_COMMANDS: [&str; 6] = ["demo", "kafka", "nats", "rabbitmq", "webhooks", "serve"];

/// The part of USAGE about one command: its first line and the lines under it.
fn usage_block(command: &str) -> Option<String> {
    let head = format!("  streamview {command}");
    let mut lines = USAGE.lines().skip_while(|line| !(line.starts_with(&head) && matches!(line[head.len()..].chars().next(), None | Some(' '))));
    let mut block = format!("{}\n", lines.next()?);
    for line in lines.take_while(|line| line.starts_with("      ")) {
        block.push_str(line);
        block.push('\n');
    }
    Some(block)
}

/// One section of USAGE: its heading, and the lines up to the next heading.
fn usage_section(heading: &str) -> String {
    let mut lines = USAGE.lines().skip_while(|line| *line != heading);
    let mut section = lines.next().map(|line| format!("{line}\n")).unwrap_or_default();
    for line in lines.take_while(|line| line.is_empty() || line.starts_with(' ')) {
        section.push_str(line);
        section.push('\n');
    }
    format!("{}\n", section.trim_end())
}

/// All the options of an adapter: the text that its own --help prints, taken from its source,
/// so that this help needs no Node.js and cannot become different from the adapter.
fn adapter_options(adapter: &Adapter) -> Option<&'static str> {
    let source = adapter.files[0].1;
    let start = source.find("console.error(`")? + "console.error(`".len();
    let text = &source[start..start + source[start..].find("`);")?];
    // The first line is the name of the adapter program.
    Some(text.split_once('\n').map_or("", |(_, options)| options).trim_start_matches('\n'))
}

/// `streamview COMMAND --help`: what one command does, and all of its options.
fn command_help(command: &str) -> String {
    let Some(block) = usage_block(command) else { return USAGE.to_string() };
    let mut help = block;
    if let Some(options) = ADAPTERS.iter().find(|adapter| adapter.name == command).and_then(adapter_options) {
        help.push_str(&format!("\nALL OPTIONS OF THE {} ADAPTER\n{}\n", command.to_uppercase(), options.trim_end()));
    }
    if PAGE_COMMANDS.contains(&command) {
        help.push('\n');
        help.push_str(&usage_section("FOR ALL COMMANDS THAT SHOW A PAGE"));
    }
    if LIVE_COMMANDS.contains(&command) {
        help.push('\n');
        help.push_str(&usage_section("FOR demo, kafka, nats, rabbitmq, webhooks AND serve"));
    }
    if command == "telemetry" {
        help.push('\n');
        help.push_str(&usage_section("TELEMETRY"));
    }
    help
}

/// The number of single-letter changes that make `a` into `b`.
fn edit_distance(a: &str, b: &str) -> usize {
    let b: Vec<char> = b.chars().collect();
    let mut row: Vec<usize> = (0..=b.len()).collect();
    for (i, ca) in a.chars().enumerate() {
        let mut diagonal = row[0];
        row[0] = i + 1;
        for (j, cb) in b.iter().enumerate() {
            let next = (row[j + 1] + 1).min(row[j] + 1).min(diagonal + usize::from(ca != *cb));
            diagonal = row[j + 1];
            row[j + 1] = next;
        }
    }
    row[b.len()]
}

/// The choice that is nearest to a word that is not correct, if one is near enough.
fn closest<'a>(word: &str, choices: &[&'a str]) -> Option<&'a str> {
    choices.iter().map(|choice| (edit_distance(word, choice), *choice)).filter(|(distance, choice)| *distance <= 2 && *distance < choice.len()).min_by_key(|(distance, _)| *distance).map(|(_, choice)| choice)
}

fn unknown_command(name: &str) -> String {
    match closest(name, &COMMANDS) {
        Some(near) => format!("unknown command `{name}`. Did you mean `streamview {near}`? Run `streamview --help` for all commands"),
        None => format!("unknown command `{name}`. Run `streamview --help` for all commands"),
    }
}

fn run(args: &[String]) -> Result<(), String> {
    if args.iter().any(|arg| arg == "--version" || arg == "-V") {
        println!("streamview {}", env!("CARGO_PKG_VERSION"));
        return Ok(());
    }
    let command = args.first().map(String::as_str).filter(|arg| !arg.starts_with('-'));
    let has = |name: &str| args.iter().any(|arg| arg == name);
    let _ = STARTED.set(Instant::now());
    // Not for `telemetry`, which turns it on or off, nor for the programs that streamview
    // starts itself (`mock` for the demo) or runs while an image is built (`--prepare`).
    if !matches!(command, Some("telemetry" | "mock")) && !has("--prepare") {
        start_telemetry(command, args);
    }
    let Some(name) = command else {
        // No command: the list of all commands.
        print!("{USAGE}");
        return Ok(());
    };
    if !COMMANDS.contains(&name) {
        return Err(unknown_command(name));
    }
    // `streamview help` and `streamview help kafka`
    if name == "help" {
        return match args.get(1) {
            None => Ok(print!("{USAGE}")),
            Some(topic) if COMMANDS.contains(&topic.as_str()) => Ok(print!("{}", command_help(topic))),
            Some(topic) => Err(unknown_command(topic)),
        };
    }
    if args.iter().any(|arg| arg == "--help" || arg == "-h") {
        print!("{}", command_help(name));
        return Ok(());
    }
    if command == Some("update") {
        return update::run();
    }
    if command == Some("telemetry") {
        return telemetry::run(args);
    }
    if command == Some("docs") {
        return docs::run(args);
    }
    if command == Some("mock") {
        producer::run(number(args, "--rate", 5.0)?, number(args, "--backfill", 600.0)?, args.iter().any(|arg| arg == "--once"));
        return Ok(());
    }
    let adapter = ADAPTERS.iter().find(|adapter| Some(adapter.name) == command);
    if let Some(adapter) = adapter.filter(|_| has("--prepare")) {
        // For container images: install the adapter at build time, not at first start.
        return prepare_adapter(adapter).map(|_| ());
    }

    // `demo --public` is the demo as you would host it for other people.
    let public = command == Some("demo") && has("--public");
    READ_ONLY.store(public || has("--read-only"), Ordering::Relaxed);
    index::ENABLED.store(!has("--no-index"), Ordering::Relaxed);
    DEMO.store(command == Some("demo"), Ordering::Relaxed);
    if has("--title") {
        let title: String = flag(args, "--title").unwrap_or("").trim().chars().take(60).collect();
        if title.is_empty() || title.starts_with("--") {
            return Err("--title: give the name to show at the top of the page, for example --title \"Orders, production\"".into());
        }
        let _ = TITLE.set(title);
    }
    let _ = MAPPING.set(record::Mapping {
        fixed_type: flag(args, "--type").map(String::from),
        type_fields: record::list(flag(args, "--type-field")),
        time_fields: record::list(flag(args, "--time-field")),
        correlation_fields: record::list(flag(args, "--correlation-field")),
        icon_fields: record::list(flag(args, "--icon-field")),
    });
    if let Some(icon) = flag(args, "--icon") {
        let _ = ingest::DEFAULT_ICON.set(icon_option(icon)?);
    }
    let keep_seconds: f64 = number(args, "--keep", if public { 3600.0 } else { 0.0 })?;
    let keep = (keep_seconds > 0.0).then_some(keep_seconds * 1000.0);

    // Listen first: a port that is in use must stop us before we start anything else.
    let port: u16 = number(args, "--port", 4747)?;
    let host = flag(args, "--host").map(String::from).or_else(|| std::env::var("STREAMVIEW_HOST").ok()).unwrap_or_else(|| if public { "0.0.0.0".into() } else { "127.0.0.1".into() });
    let listener = TcpListener::bind((host.as_str(), port))
        .map_err(|error| format!("cannot listen on {host}:{port}: {error}. If streamview already runs there, stop it or add --port with a different number"))?;

    // Where serve, webhooks and the adapters keep their events. The demo keeps none.
    let db = flag(args, "--db").unwrap_or("streamview.db");
    let live = match command {
        Some("serve") => {
            // The input is the argument after `serve`, unless that is a flag or a flag's value.
            let input = args.get(1).filter(|arg| !arg.starts_with("--")).map(|path| file_input(path, has("--sort"))).transpose()?;
            Some(start_live(db, input, keep)?)
        }
        // Webhooks come in over HTTP, so there is nothing to read at the start.
        Some("webhooks") => Some(start_live(db, None, keep)?),
        Some("demo") => {
            // The demo starts clean each time: its events are made up, so there is nothing to keep.
            let db = std::env::temp_dir().join(format!("streamview-demo-{}.db", std::process::id()));
            Some(start_live(&db.to_string_lossy(), Some(demo_input(args)?), keep)?)
        }
        _ => match adapter {
            Some(adapter) => Some(start_live(db, Some(adapter_input(adapter, args)?), keep)?),
            None => None,
        },
    };

    let url = format!("http://localhost:{port}");
    match command {
        Some("demo") => println!("streamview is live at {url} with a made-up order system  (Ctrl-C to stop)"),
        Some("kafka") => println!("streamview is live at {url}, reading Kafka  (Ctrl-C to stop)"),
        Some("nats") => println!("streamview is live at {url}, listening to NATS  (Ctrl-C to stop)"),
        Some("rabbitmq") => println!("streamview is live at {url}, listening to RabbitMQ  (Ctrl-C to stop)"),
        Some("webhooks") => println!("streamview is live at {url}  ·  send webhooks to POST {url}/webhooks/NAME  (Ctrl-C to stop)"),
        Some("serve") => println!("streamview is live at {url}  ·  send events to POST {url}/events  (Ctrl-C to stop)"),
        _ => println!("streamview is running at {url} with mock data  ·  for live data, try: streamview demo  (Ctrl-C to stop)"),
    }
    if live.is_some() && command != Some("demo") {
        let path = std::fs::canonicalize(db).unwrap_or_else(|_| PathBuf::from(db));
        println!("events are stored in {}  ·  a different file: --db PATH", path.display());
    }
    // One line if a newer version exists. See update.rs for what it asks, and how to turn it off.
    update::notice_in_background();
    // The two start-here commands open the browser unless told not to.
    let opens = has("--open") || (matches!(command, Some("demo" | "webhooks" | "kafka" | "nats" | "rabbitmq")) && !has("--no-open") && host == "127.0.0.1");
    if opens {
        let opener = if cfg!(target_os = "macos") { "open" } else { "xdg-open" };
        // On a server or in a container there is often no browser. Then say what to open.
        let no_browser = format!("cannot open a browser here. Open {url} in a browser, or add --no-open");
        match Command::new(opener).arg(&url).stdout(Stdio::null()).stderr(Stdio::null()).spawn() {
            Ok(mut child) => {
                thread::spawn(move || {
                    if !child.wait().is_ok_and(|status| status.success()) {
                        eprintln!("{no_browser}");
                    }
                });
            }
            Err(_) => eprintln!("{no_browser}"),
        }
    }

    telemetry::send_in_background();
    if let Some(live) = live.clone().filter(|_| telemetry::enabled()) {
        thread::spawn(move || report_alive(&live, keep.is_some()));
    }

    for stream in listener.incoming().flatten() {
        let live = live.clone();
        thread::spawn(move || handle(live.as_deref(), stream));
    }
    Ok(())
}

// ---- telemetry --------------------------------------------------------------------
// What is sent, and why: telemetry.rs, and docs/reference/telemetry.md.

/// Starts telemetry, and reports the command: its name, the names of its flags, and the
/// kind of input. Never a value, a path or an address.
fn start_telemetry(command: Option<&str>, args: &[String]) {
    telemetry::init();
    if !telemetry::enabled() {
        return;
    }
    let known = command.filter(|command| COMMANDS.contains(command));
    telemetry::set_command(match (command, known) {
        (None, _) => "none",
        (_, Some(known)) => known,
        // The error event reports it. The word that was typed is not sent.
        _ => return telemetry::set_command("unknown"),
    });
    let input = (command == Some("serve")).then(|| match args.get(1).filter(|arg| !arg.starts_with("--")).map(String::as_str) {
        Some("-") => "stdin",
        Some(_) => "file",
        None => "http",
    });
    let topic = args.get(1).map(String::as_str).filter(|topic| command == Some("help") && COMMANDS.contains(topic));
    let help = command == Some("help") || args.iter().any(|arg| arg == "--help" || arg == "-h");
    telemetry::capture("cli_command", json!({ "flags": telemetry::flag_names(args), "first_run": telemetry::first_run(), "help": help, "help_topic": topic, "input": input }));
}

fn seconds_up() -> u64 {
    STARTED.get().map_or(0, |started| started.elapsed().as_secs())
}

/// How events come in, by the origin that `take_from` gets.
fn via(origin: Option<&str>) -> &'static str {
    match origin {
        None => "stream",
        Some("events") => "http",
        Some("stdin") => "stdin",
        Some(_) => "file",
    }
}

/// Reports, at 1, 5, 15, 30 and 60 minutes and then each hour, that the server still runs,
/// with the size of what it shows. The last report gives the length of the session.
fn report_alive(live: &Live, keep: bool) {
    for minutes in telemetry::alive_minutes() {
        let at = Duration::from_secs(minutes * 60);
        thread::sleep(at.saturating_sub(STARTED.get().map_or(at, |started| started.elapsed())));
        let (stats, stored, lanes, types) = {
            let ingest = live.ingest.lock().unwrap();
            (ingest.stats, ingest.stored(), ingest.lanes(), ingest.types())
        };
        telemetry::capture(
            "server_alive",
            json!({
                "minutes": minutes,
                "events_received": stats.received,
                "events_rejected": stats.rejected,
                "events_stored": stored,
                "lanes": lanes,
                "event_types": types,
                "page_loads": PAGE_LOADS.load(Ordering::Relaxed),
                "read_only": READ_ONLY.load(Ordering::Relaxed),
                "index": index::enabled(),
                "keep": keep,
            }),
        );
    }
}

/// An error, as its kind only. For a wrong command, the command that streamview suggests.
fn report_error(error: &str) {
    let near = COMMANDS.iter().find(|command| error.contains(&format!("`streamview {command}`")));
    telemetry::capture("cli_error", json!({ "kind": telemetry::error_kind(error), "near": near }));
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let result = run(&args);
    if let Err(error) = &result {
        report_error(error);
    }
    telemetry::finish();
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("error: {error}");
            ExitCode::from(2)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_command_has_its_own_help() {
        for command in COMMANDS.iter().filter(|command| **command != "help") {
            let help = command_help(command);
            assert!(help.starts_with(&format!("  streamview {command}")), "{command}: {help}");
            assert_ne!(help, USAGE, "{command}");
        }
    }

    #[test]
    fn adapter_help_has_all_options_of_the_adapter() {
        let kafka = command_help("kafka");
        for option in ["--include-internal", "--correlation-key", "--tls-no-verify", "default localhost:9092", "--keep SECONDS", "--port N"] {
            assert!(kafka.contains(option), "{option}");
        }
        assert!(!kafka.contains("streamview-source-kafka"));
        assert!(command_help("nats").contains("--no-jetstream"));
        assert!(command_help("rabbitmq").contains("--no-management"));
    }

    #[test]
    fn help_of_a_command_without_a_page_has_no_page_options() {
        assert!(!command_help("mock").contains("--port"));
        assert!(command_help("day").contains("--port"));
        assert!(!command_help("day").contains("--keep"));
    }

    #[test]
    fn a_wrong_name_gets_the_nearest_command() {
        assert_eq!(closest("sreve", &COMMANDS), Some("serve"));
        assert_eq!(closest("kafak", &COMMANDS), Some("kafka"));
        assert_eq!(closest("bogus", &COMMANDS), None);
        assert!(run(&["bogus".to_string()]).unwrap_err().contains("unknown command `bogus`"));
        assert!(run(&["nast".to_string()]).unwrap_err().contains("streamview nats"));
    }
}
