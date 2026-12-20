// SPDX-License-Identifier: MIT
//! Handles: the stable number of every entity and table entry of a
//! drafting drawing (a DXF file's group 5), unique in the drawing and
//! written as hexadecimal digits, as DXF writes them.

use std::fmt;

use serde::{Deserialize, Deserializer, Serialize, Serializer};

/// The handle of an entity or a table entry, unique in its drawing. Zero
/// is no handle (DXF's "no owner").
#[derive(Clone, Copy, Default, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Handle(pub u64);

impl Handle {
    /// No handle.
    pub const NONE: Handle = Handle(0);

    /// Whether this is no handle.
    pub fn is_none(self) -> bool {
        self.0 == 0
    }

    /// Uppercase hexadecimal digits without leading zeros, as DXF writes
    /// handles (`1F`).
    pub fn hex(self) -> String {
        format!("{:X}", self.0)
    }

    /// A handle from hexadecimal digits (either case); None for anything
    /// else, an empty text or more than 16 digits.
    pub fn parse_hex(text: &str) -> Option<Handle> {
        let text = text.trim();
        if text.is_empty() || text.len() > 16 || !text.bytes().all(|b| b.is_ascii_hexdigit()) {
            return None;
        }
        u64::from_str_radix(text, 16).ok().map(Handle)
    }
}

impl fmt::Display for Handle {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{:X}", self.0)
    }
}

impl fmt::Debug for Handle {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Handle({:X})", self.0)
    }
}

impl Serialize for Handle {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(&self.hex())
    }
}

impl<'de> Deserialize<'de> for Handle {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let text = String::deserialize(deserializer)?;
        Handle::parse_hex(&text).ok_or_else(|| {
            serde::de::Error::custom(format!("“{text}” is not a handle (hexadecimal digits)"))
        })
    }
}

/// Where a drawing's new handles come from (DXF's `$HANDSEED`): the next
/// handle not yet given out.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct HandleSeed(Handle);

impl Default for HandleSeed {
    fn default() -> Self {
        HandleSeed(Handle(1))
    }
}

impl HandleSeed {
    /// A seed that gives out `next` first (at least 1).
    pub fn starting_at(next: Handle) -> Self {
        HandleSeed(Handle(next.0.max(1)))
    }

    /// The handle [`HandleSeed::next`] gives out next.
    pub fn peek(self) -> Handle {
        self.0
    }

    /// A new handle, never given out before by this seed.
    pub fn next_handle(&mut self) -> Handle {
        let handle = self.0;
        self.0 = Handle(handle.0.saturating_add(1));
        handle
    }

    /// Makes sure that `used`, a handle read from a file, is never given
    /// out again.
    pub fn reserve(&mut self, used: Handle) {
        if used.0 >= self.0.0 {
            self.0 = Handle(used.0.saturating_add(1));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn handles_are_written_and_read_as_hexadecimal_digits() {
        assert_eq!(Handle(0x1F).hex(), "1F");
        assert_eq!(Handle::parse_hex("1f"), Some(Handle(0x1F)));
        assert_eq!(Handle::parse_hex(" 2A "), Some(Handle(0x2A)));
        assert_eq!(Handle::parse_hex(""), None);
        assert_eq!(Handle::parse_hex("G1"), None);
        assert_eq!(Handle::parse_hex("11112222333344445"), None);
        let json = serde_json::to_string(&Handle(0xABC)).unwrap();
        assert_eq!(json, "\"ABC\"");
        assert_eq!(
            serde_json::from_str::<Handle>(&json).unwrap(),
            Handle(0xABC)
        );
        assert!(serde_json::from_str::<Handle>("\"xyz\"").is_err());
    }

    #[test]
    fn a_seed_never_gives_out_a_reserved_handle() {
        let mut seed = HandleSeed::default();
        assert_eq!(seed.next_handle(), Handle(1));
        seed.reserve(Handle(0x40));
        assert_eq!(seed.next_handle(), Handle(0x41));
        seed.reserve(Handle(3));
        assert_eq!(seed.peek(), Handle(0x42));
    }
}
