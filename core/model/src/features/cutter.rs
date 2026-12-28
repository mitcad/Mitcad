// SPDX-License-Identifier: MIT
//! The tool a feature's cutter sizes were taken from (mitcad#7226): Router
//! Edge, Kerf Cuts, Dogbone and Mortise and Tenon keep the sizes
//! themselves and, beside them, which tool of the design's machines or of
//! the CAM libraries they came from, for their panels. The geometry never
//! reads it: a library that changes, or is not there, changes nothing.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

/// The tool chosen in a feature's panel, as it was then.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CutterOrigin {
    /// Its name, shown while the tool cannot be found.
    pub name: String,
    /// Where it was: `design/<machine>/<number>`, `user/machine/<id>/<number>`
    /// or `user/library/<file>/<tool id>` (`project/…` the same).
    pub key: String,
    /// Its kind (`flat`, `engraver`, `router`…).
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub kind: String,
    /// Its sizes by name (millimetres and degrees): another size in the
    /// library since is told in the panel.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub sizes: BTreeMap<String, f64>,
}

#[cfg(test)]
mod tests {
    use crate::features::{FeatureDef, ValueInput};

    const CUTTER: &str = r#""cutter":{"name":"6 mm flat","key":"user/library/shop/t-1","kind":"flat","sizes":{"diameter":6.0,"flute_length":22.0}}"#;

    /// Every feature with a cutter keeps its origin and has no value slot
    /// for it; one saved without it reads and writes as before.
    #[test]
    fn the_origin_stays_beside_the_sizes() {
        for body in [
            r#"{"type":"dogbone","body":"F2.b0","diameter":6.0"#,
            r#"{"type":"kerf_cuts","body":"F2.b0","face":"F2:top","from_face":"F2:side0","kerf_width":3.0"#,
            r#"{"type":"mortise_tenon","body":"F1.b0","face":"F1:top","mortise_body":"F2.b0","width":30.0,"thickness":10.0,"length":20.0,"corners":"rounded","tool_diameter":6.0"#,
            r#"{"type":"router_edge","body":"F2.b0","face":"F2:top","edges":["E{F2:side0|F2:top}"],"profile":"roundover","radius":6.0"#,
        ] {
            let slots = |json: &str| {
                let def: FeatureDef<ValueInput> = serde_json::from_str(json).unwrap();
                let mut slots = Vec::new();
                def.map_params(&mut |slot, _| {
                    slots.push(slot.to_owned());
                    Ok::<_, ()>(())
                })
                .unwrap();
                (serde_json::to_string(&def).unwrap(), slots)
            };
            let plain = format!("{body}}}");
            let with = format!("{body},{CUTTER}}}");
            let (plain_text, plain_slots) = slots(&plain);
            assert!(!plain_text.contains("cutter"), "{plain_text}");
            let (text, with_slots) = slots(&with);
            assert!(text.contains(CUTTER), "{text}");
            assert_eq!(with_slots, plain_slots);
        }
    }
}
