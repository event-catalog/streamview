//! Webhooks: `POST /webhooks/NAME` takes whatever a service sends and makes a CloudEvent
//! of it, so that it shows on the timeline as any other event.
//!
//! A webhook has no common format. Each service says what happened in its own place: a
//! header (GitHub, Shopify), a field of the body (Stripe, Slack), or nowhere. This module
//! looks in the usual places. The address can also give the type, with `?type=`.
//!
//! streamview does not check signatures: it does not have the secrets. It shows what
//! arrives.

use crate::time;
use serde_json::{json, Map, Value};
use std::sync::atomic::{AtomicU64, Ordering};

/// One request to `/webhooks/NAME`.
pub struct Delivery<'a> {
    /// The NAME in the address: where the webhook comes from.
    pub name: &'a str,
    pub query: &'a str,
    /// Header names are in lower case.
    pub headers: &'a [(String, String)],
    pub body: &'a [u8],
    /// From `--correlation-field`: the fields of the body that connect events.
    pub correlation_fields: &'a [String],
}

/// Headers that give the kind of event, most specific first.
const TYPE_HEADERS: [&str; 8] = ["x-github-event", "x-gitlab-event", "x-shopify-topic", "x-event-key", "x-event-type", "x-webhook-event", "x-webhook-topic", "x-event-name"];
/// Fields of the body that give the kind of event.
const TYPE_FIELDS: [&str; 10] = ["type", "event_type", "eventType", "event", "event_name", "eventName", "detail-type", "topic", "object_kind", "action"];
/// Headers that give each delivery an ID of its own. A service sends the same ID again
/// when it sends the same webhook again, and streamview then keeps one copy.
const ID_HEADERS: [&str; 7] = ["webhook-id", "svix-id", "x-github-delivery", "x-gitlab-event-uuid", "x-shopify-webhook-id", "x-event-id", "idempotency-key"];

static COUNTER: AtomicU64 = AtomicU64::new(0);

/// Is this a name that an address can have? It becomes the channel and part of the type.
pub fn valid_name(name: &str) -> bool {
    !name.is_empty() && name.len() <= 64 && name.bytes().all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'.' | b'_' | b'-'))
}

fn header<'a>(delivery: &'a Delivery, name: &str) -> Option<&'a str> {
    delivery.headers.iter().find(|(key, _)| key == name).map(|(_, value)| value.trim()).filter(|value| !value.is_empty())
}

/// Decodes `%41` and `+` in a part of an address or of a form.
pub fn percent_decode(raw: &str) -> String {
    let bytes = raw.as_bytes();
    let (mut out, mut at) = (Vec::with_capacity(bytes.len()), 0);
    while at < bytes.len() {
        let hex = (bytes[at] == b'%').then(|| raw.get(at + 1..at + 3).and_then(|pair| u8::from_str_radix(pair, 16).ok())).flatten();
        match (bytes[at], hex) {
            (_, Some(byte)) => {
                out.push(byte);
                at += 3;
                continue;
            }
            (b'+', _) => out.push(b' '),
            (byte, _) => out.push(byte),
        }
        at += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn query_value(query: &str, name: &str) -> Option<String> {
    query.split('&').filter_map(|pair| pair.split_once('=')).find(|(key, _)| *key == name).map(|(_, value)| percent_decode(value)).filter(|value| !value.is_empty())
}

/// A form (`a=1&b=two`) as an object of texts.
fn form(text: &str) -> Value {
    let fields: Map<String, Value> = text
        .split('&')
        .filter(|pair| !pair.is_empty())
        .map(|pair| pair.split_once('=').unwrap_or((pair, "")))
        .map(|(key, value)| (percent_decode(key), Value::String(percent_decode(value))))
        .collect();
    // GitHub and Slack can send the JSON as one form field with the name `payload`.
    if fields.len() == 1 {
        if let Some(Ok(payload @ Value::Object(_))) = fields.get("payload").and_then(Value::as_str).map(serde_json::from_str::<Value>) {
            return payload;
        }
    }
    Value::Object(fields)
}

/// The body as JSON data: JSON as it is, a form as an object, other text as text.
fn parse_body(delivery: &Delivery) -> Result<Option<Value>, String> {
    let text = std::str::from_utf8(delivery.body).map_err(|_| "the body is not UTF-8 text".to_string())?.trim();
    if text.is_empty() {
        return Ok(None);
    }
    if let Ok(value) = serde_json::from_str::<Value>(text) {
        return Ok(Some(value));
    }
    let kind = header(delivery, "content-type").unwrap_or("").to_ascii_lowercase();
    Ok(Some(if kind.starts_with("application/x-www-form-urlencoded") { form(text) } else { Value::String(text.to_string()) }))
}

/// Follows `a.b.c` into the body. A text or a number at the end is the answer.
pub fn dig(body: &Value, path: &str) -> Option<String> {
    let found = path.split('.').try_fold(body, |at, key| at.get(key))?;
    match found {
        Value::String(text) if !text.is_empty() => Some(text.clone()),
        Value::Number(number) => Some(number.to_string()),
        _ => None,
    }
}

/// Makes a name from what a service calls its event: `orders/create` and `Push Hook`
/// become `orders.create` and `push_hook`.
fn tidy(text: &str) -> String {
    let lower = text.trim().to_lowercase();
    lower.split_whitespace().collect::<Vec<_>>().join("_").replace(['/', ':'], ".")
}

/// What kind of event the webhook is, in the words of the service, if it says.
fn detect_type(delivery: &Delivery, body: Option<&Value>) -> Option<String> {
    let action = |body: Option<&Value>| body.and_then(|body| body.get("action")).and_then(Value::as_str).map(tidy).filter(|action| !action.is_empty());
    if let Some(event) = header(delivery, "x-github-event") {
        // GitHub names the thing in the header and what happened to it in the body.
        return Some(match action(body) {
            Some(action) => format!("{}.{action}", tidy(event)),
            None => tidy(event),
        });
    }
    if let Some(found) = TYPE_HEADERS.iter().find_map(|name| header(delivery, name)) {
        return Some(tidy(found));
    }
    body_type(body?)
}

/// What kind of event a JSON body is, from the fields that usually say it.
pub fn body_type(body: &Value) -> Option<String> {
    // Slack and others put the event in an object of its own, with the type inside.
    if let Some(inner) = body.get("event").filter(|event| event.is_object()).and_then(|event| event.get("type")).and_then(Value::as_str) {
        return Some(tidy(inner));
    }
    TYPE_FIELDS.iter().find_map(|name| body.get(name).and_then(Value::as_str)).map(tidy).filter(|found| !found.is_empty() && found.len() <= 120)
}

/// A CloudEvent in the body (structured mode), with the lane that it goes on.
fn structured(delivery: &Delivery, body: &Value) -> Option<Value> {
    let event = body.as_object()?;
    let text = |key: &str| event.get(key).and_then(Value::as_str).filter(|value| !value.is_empty());
    (text("specversion").is_some() && text("id").is_some() && text("source").is_some() && text("type").is_some()).then(|| {
        let mut event = event.clone();
        event.entry("broker").or_insert_with(|| json!("webhook"));
        event.entry("channel").or_insert_with(|| json!(delivery.name));
        Value::Object(event)
    })
}

/// Turns one delivery into a CloudEvent, as JSON text.
pub fn to_cloudevent(delivery: &Delivery) -> Result<String, String> {
    let body = parse_body(delivery)?;
    if let Some(event) = body.as_ref().and_then(|body| structured(delivery, body)) {
        return Ok(event.to_string());
    }

    // A CloudEvent in the headers (binary mode) says its own type, source and ID.
    let binary = header(delivery, "ce-specversion").is_some();
    let ce = |name: &str| binary.then(|| header(delivery, name)).flatten().map(String::from);

    let kind = query_value(delivery.query, "type").or_else(|| ce("ce-type")).unwrap_or_else(|| match detect_type(delivery, body.as_ref()) {
        Some(found) => format!("{}.{found}", delivery.name),
        None => delivery.name.to_string(),
    });
    let now = time::now_ms();
    // Stripe gives each event an ID in the body. In other bodies, `id` is often the ID of
    // the order or the customer, which many webhooks share, so only Stripe's is used.
    let stripe_id = body.as_ref().filter(|body| body.get("object").and_then(Value::as_str) == Some("event")).and_then(|body| body.get("id")).and_then(Value::as_str);
    let id = ce("ce-id")
        .or_else(|| ID_HEADERS.iter().find_map(|name| header(delivery, name)).map(String::from))
        .or_else(|| stripe_id.map(String::from))
        .unwrap_or_else(|| format!("wh-{:x}-{:x}", now as u64, COUNTER.fetch_add(1, Ordering::Relaxed)));

    let mut event = Map::new();
    event.insert("specversion".into(), json!("1.0"));
    event.insert("id".into(), json!(id));
    event.insert("source".into(), json!(ce("ce-source").unwrap_or_else(|| format!("/webhooks/{}", delivery.name))));
    event.insert("type".into(), json!(kind));
    // The time is when streamview got the webhook. A CloudEvent in the headers can give its own.
    event.insert("time".into(), json!(ce("ce-time").filter(|text| time::parse_rfc3339(text).is_some()).unwrap_or_else(|| time::format_rfc3339(now))));
    event.insert("broker".into(), json!("webhook"));
    event.insert("channel".into(), json!(delivery.name));

    let from_query = query_value(delivery.query, "correlation-field");
    let fields = from_query.iter().flat_map(|list| list.split(',')).chain(delivery.correlation_fields.iter().map(String::as_str));
    let correlation = ce("ce-correlationid").or_else(|| body.as_ref().and_then(|body| fields.map(str::trim).find_map(|path| dig(body, path))));
    if let Some(correlation) = correlation {
        event.insert("correlationid".into(), json!(correlation));
    }
    // `?icon=` in the address gives the lane of this webhook an icon.
    if let Some(icon) = query_value(delivery.query, "icon") {
        event.insert("icon".into(), json!(icon));
    }
    if let Some(trace) = header(delivery, "traceparent").or_else(|| header(delivery, "ce-traceparent")) {
        event.insert("traceparent".into(), json!(trace));
    }
    match body {
        Some(Value::String(text)) => {
            event.insert("datacontenttype".into(), json!("text/plain"));
            event.insert("data".into(), json!(text));
        }
        Some(data) => {
            event.insert("datacontenttype".into(), json!("application/json"));
            event.insert("data".into(), data);
        }
        None => {}
    }
    Ok(Value::Object(event).to_string())
}

/// Some services first ask the address to prove that it is there, and do not send
/// webhooks until it answers. Returns the text to answer with, if this is such a request.
pub fn challenge(method: &str, query: &str, body: &[u8]) -> Option<String> {
    if method == "GET" {
        // Meta and others: `?hub.challenge=TEXT`. Dropbox and others: `?challenge=TEXT`.
        return query_value(query, "hub.challenge").or_else(|| query_value(query, "challenge"));
    }
    // Slack: a JSON body with the type `url_verification`.
    let body: Value = serde_json::from_slice(body).ok()?;
    (body.get("type").and_then(Value::as_str) == Some("url_verification")).then(|| body.get("challenge").and_then(Value::as_str).map(String::from)).flatten()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn event(name: &str, query: &str, headers: &[(&str, &str)], body: &str, fields: &[&str]) -> Value {
        let headers: Vec<(String, String)> = headers.iter().map(|(key, value)| (key.to_string(), value.to_string())).collect();
        let fields: Vec<String> = fields.iter().map(|field| field.to_string()).collect();
        let delivery = Delivery { name, query, headers: &headers, body: body.as_bytes(), correlation_fields: &fields };
        serde_json::from_str(&to_cloudevent(&delivery).unwrap()).unwrap()
    }

    #[test]
    fn a_stripe_webhook_takes_its_type_and_id_from_the_body() {
        let made = event("stripe", "", &[("content-type", "application/json")], r#"{"id":"evt_1","object":"event","type":"payment_intent.succeeded","data":{"object":{"metadata":{"order":"ord_7"}}}}"#, &["data.object.metadata.order"]);
        assert_eq!(made["type"], "stripe.payment_intent.succeeded");
        assert_eq!(made["id"], "evt_1");
        assert_eq!(made["source"], "/webhooks/stripe");
        assert_eq!((&made["broker"], &made["channel"]), (&json!("webhook"), &json!("stripe")));
        assert_eq!(made["correlationid"], "ord_7");
        assert_eq!(made["data"]["type"], "payment_intent.succeeded");
        assert!(time::parse_rfc3339(made["time"].as_str().unwrap()).is_some());
    }

    #[test]
    fn a_github_webhook_takes_its_type_from_the_header_and_the_action() {
        let headers = [("x-github-event", "pull_request"), ("x-github-delivery", "72d3162e")];
        let made = event("github", "", &headers, r#"{"action":"opened","number":12}"#, &[]);
        assert_eq!(made["type"], "github.pull_request.opened");
        assert_eq!(made["id"], "72d3162e");
        assert_eq!(event("github", "", &[("x-github-event", "push")], r#"{"ref":"refs/heads/main"}"#, &[])["type"], "github.push");
        // The same JSON in a form field.
        let form = event("github", "", &[("x-github-event", "push"), ("content-type", "application/x-www-form-urlencoded")], "payload=%7B%22ref%22%3A%22main%22%7D", &[]);
        assert_eq!(form["data"]["ref"], "main");
    }

    #[test]
    fn other_services_are_read_in_the_usual_places() {
        assert_eq!(event("shop", "", &[("x-shopify-topic", "orders/create")], r#"{"id":820982911946154508}"#, &[])["type"], "shop.orders.create");
        assert_eq!(event("gitlab", "", &[("x-gitlab-event", "Push Hook")], "{}", &[])["type"], "gitlab.push_hook");
        assert_eq!(event("slack", "", &[], r#"{"type":"event_callback","event":{"type":"message"}}"#, &[])["type"], "slack.message");
        assert_eq!(event("crm", "", &[], r#"{"event":"contact.created"}"#, &[])["type"], "crm.contact.created");
        // Nothing says what it is: the name is the type.
        let plain = event("builds", "", &[], r#"{"ok":true}"#, &[]);
        assert_eq!(plain["type"], "builds");
        assert!(plain["id"].as_str().unwrap().starts_with("wh-"));
        // An `id` in the body is not the ID of the event, except from Stripe.
        assert_ne!(event("shop", "", &[], r#"{"id":"order-1"}"#, &[])["id"], "order-1");
    }

    #[test]
    fn the_address_can_give_the_type_and_the_correlation_field() {
        let made = event("billing", "type=invoice.paid&correlation-field=missing,invoice.order", &[], r#"{"type":"ignored","invoice":{"order":42}}"#, &[]);
        assert_eq!(made["type"], "invoice.paid");
        assert_eq!(made["correlationid"], "42");
    }

    #[test]
    fn a_form_and_plain_text_become_data() {
        let form = event("sms", "", &[("content-type", "application/x-www-form-urlencoded; charset=utf-8")], "From=%2B15551234567&Body=Hello+there", &["From"]);
        assert_eq!(form["data"]["Body"], "Hello there");
        assert_eq!(form["correlationid"], "+15551234567");
        let text = event("ping", "", &[("content-type", "text/plain")], "it works", &[]);
        assert_eq!((&text["data"], &text["datacontenttype"]), (&json!("it works"), &json!("text/plain")));
        assert!(event("ping", "", &[], "", &[]).get("data").is_none());
    }

    #[test]
    fn a_cloudevent_stays_as_it_is() {
        let structured = event("partner", "", &[], r#"{"specversion":"1.0","id":"a1","source":"/partner","type":"order.created","data":{"n":1}}"#, &[]);
        assert_eq!((&structured["type"], &structured["source"], &structured["id"]), (&json!("order.created"), &json!("/partner"), &json!("a1")));
        assert_eq!((&structured["broker"], &structured["channel"]), (&json!("webhook"), &json!("partner")));
        let headers = [("ce-specversion", "1.0"), ("ce-type", "order.shipped"), ("ce-source", "/partner"), ("ce-id", "b2"), ("ce-time", "2026-12-01T10:00:00Z")];
        let binary = event("partner", "", &headers, r#"{"n":2}"#, &[]);
        assert_eq!((&binary["type"], &binary["source"], &binary["id"], &binary["time"]), (&json!("order.shipped"), &json!("/partner"), &json!("b2"), &json!("2026-12-01T10:00:00Z")));
        assert_eq!(binary["data"]["n"], 2);
    }

    #[test]
    fn names_and_challenges() {
        assert!(valid_name("stripe") && valid_name("billing-eu.v2") && !valid_name("") && !valid_name("a/b") && !valid_name("a b"));
        assert_eq!(challenge("GET", "hub.mode=subscribe&hub.challenge=1158201444", b""), Some("1158201444".into()));
        assert_eq!(challenge("POST", "", br#"{"type":"url_verification","challenge":"3eZbrw1a"}"#), Some("3eZbrw1a".into()));
        assert_eq!(challenge("POST", "", br#"{"type":"event_callback"}"#), None);
    }
}
