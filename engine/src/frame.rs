//! The binary frames the server streams to the engine.
//!
//! Each frame is a little-endian `u32` length, then one kind byte and its fields.
//! Strings are a `u16` length and UTF-8 bytes. Channels, fields and values are
//! numbered by the server in the order it defines them.
//!
//! | kind | fields                                                            |
//! |------|-------------------------------------------------------------------|
//! | 1    | channel `u16`, name, broker, address, source                      |
//! | 2    | channel `u16`, field `u8`, name                                   |
//! | 3    | channel `u16`, field `u8`, value `u8`, text                       |
//! | 4    | channel `u16`, time `f64`, seq `u32`, correlation `u32`,          |
//! |      | violation `u8`, count `u8`, then `count` value indexes (`u8`)     |
//! | 5    | channel `u16`, field `u8` (the field is no longer worth showing)  |
//! | 6    | channel `u16`, icon: the icon that the events of the channel ask  |
//! |      | for (an address of an image, a name, or one or two characters)    |

use crate::Engine;

const CHANNEL: u8 = 1;
const FIELD: u8 = 2;
const VALUE: u8 = 3;
const EVENT: u8 = 4;
const HIDE_FIELD: u8 = 5;
const ICON: u8 = 6;

struct Writer(Vec<u8>);

impl Writer {
    fn new(kind: u8) -> Writer {
        Writer(vec![0, 0, 0, 0, kind])
    }
    fn u8(mut self, value: u8) -> Writer {
        self.0.push(value);
        self
    }
    fn u16(mut self, value: u16) -> Writer {
        self.0.extend(value.to_le_bytes());
        self
    }
    fn u32(mut self, value: u32) -> Writer {
        self.0.extend(value.to_le_bytes());
        self
    }
    fn f64(mut self, value: f64) -> Writer {
        self.0.extend(value.to_le_bytes());
        self
    }
    fn text(mut self, text: &str) -> Writer {
        let bytes = &text.as_bytes()[..text.len().min(u16::MAX as usize)];
        self.0.extend((bytes.len() as u16).to_le_bytes());
        self.0.extend(bytes);
        self
    }
    fn finish(mut self) -> Vec<u8> {
        let length = (self.0.len() - 4) as u32;
        self.0[..4].copy_from_slice(&length.to_le_bytes());
        self.0
    }
}

pub fn channel(index: u16, name: &str, broker: &str, address: &str, source: &str) -> Vec<u8> {
    Writer::new(CHANNEL).u16(index).text(name).text(broker).text(address).text(source).finish()
}

pub fn field(channel: u16, index: u8, name: &str) -> Vec<u8> {
    Writer::new(FIELD).u16(channel).u8(index).text(name).finish()
}

pub fn value(channel: u16, field: u8, index: u8, text: &str) -> Vec<u8> {
    Writer::new(VALUE).u16(channel).u8(field).u8(index).text(text).finish()
}

pub fn icon(channel: u16, icon: &str) -> Vec<u8> {
    Writer::new(ICON).u16(channel).text(icon).finish()
}

pub fn hide_field(channel: u16, field: u8) -> Vec<u8> {
    Writer::new(HIDE_FIELD).u16(channel).u8(field).finish()
}

pub fn event(channel: u16, time: f64, seq: u32, correlation: u32, violation: bool, values: &[u8]) -> Vec<u8> {
    let mut writer = Writer::new(EVENT).u16(channel).f64(time).u32(seq).u32(correlation).u8(violation as u8).u8(values.len() as u8);
    writer.0.extend(values);
    writer.finish()
}

struct Reader<'a>(&'a [u8]);

impl<'a> Reader<'a> {
    fn take(&mut self, count: usize) -> Option<&'a [u8]> {
        if self.0.len() < count {
            return None;
        }
        let (head, rest) = self.0.split_at(count);
        self.0 = rest;
        Some(head)
    }
    fn u8(&mut self) -> Option<u8> {
        self.take(1).map(|bytes| bytes[0])
    }
    fn u16(&mut self) -> Option<u16> {
        self.take(2).map(|bytes| u16::from_le_bytes([bytes[0], bytes[1]]))
    }
    fn u32(&mut self) -> Option<u32> {
        self.take(4).map(|bytes| u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]))
    }
    fn f64(&mut self) -> Option<f64> {
        self.take(8).map(|bytes| f64::from_le_bytes(bytes.try_into().unwrap()))
    }
    fn text(&mut self) -> Option<&'a str> {
        let length = self.u16()? as usize;
        std::str::from_utf8(self.take(length)?).ok()
    }
}

/// Applies one frame (without its length prefix). Returns true if it appended an event.
/// A frame that is malformed, or that refers to something not yet defined, is skipped.
pub(crate) fn apply(engine: &mut Engine, bytes: &[u8]) -> bool {
    apply_checked(engine, bytes).unwrap_or(false)
}

fn apply_checked(engine: &mut Engine, bytes: &[u8]) -> Option<bool> {
    let mut reader = Reader(bytes);
    let kind = reader.u8()?;
    let channel = reader.u16()? as usize;
    match kind {
        CHANNEL => {
            let (name, broker, address, source) = (reader.text()?, reader.text()?, reader.text()?, reader.text()?);
            if channel == engine.channels.len() {
                engine.add_channel(name, broker, address, source);
            }
        }
        FIELD => {
            let (field, name) = (reader.u8()? as usize, reader.text()?);
            if field == engine.channels.get(channel)?.fields.len() {
                engine.add_field(channel, name);
            }
        }
        VALUE => {
            let (field, value, text) = (reader.u8()? as usize, reader.u8()? as usize, reader.text()?);
            if value == engine.channels.get(channel)?.fields.get(field)?.values.len() {
                engine.add_value(channel, field, text);
            }
        }
        ICON => {
            let icon = reader.text()?;
            engine.channels.get(channel)?;
            engine.set_icon(channel, icon);
        }
        HIDE_FIELD => {
            let field = reader.u8()? as usize;
            engine.channels.get(channel)?.fields.get(field)?;
            engine.hide_field(channel, field);
        }
        EVENT => {
            let (time, seq, correlation, violation, count) = (reader.f64()?, reader.u32()?, reader.u32()?, reader.u8()?, reader.u8()?);
            let values = reader.take(count as usize)?;
            engine.channels.get(channel)?;
            engine.append(channel, time, seq, correlation, violation != 0, values);
            return Some(true);
        }
        _ => {}
    }
    Some(false)
}
