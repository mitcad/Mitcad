// SPDX-License-Identifier: MIT
//! Infill Zones (mitcad#6068): parts of a solid or mesh body printed with an
//! infill density of their own, each a closed mesh in the body's component.
//! The body stays as it is. A 3MF export with a slicer's settings writes the
//! zones as the slicer's modifier volumes (`exchange/infill_zones.rs`), the
//! print's estimate counts them, and a print strength study that gives no
//! infill density of its own analyses the part with them. A print strength
//! study's infill optimisation makes them
//! (`document/infill_zones.rs`).
//!
//! The zones are in the order the slicers apply them: where two overlap the
//! later one counts, so that nested zones go from the lowest density to the
//! highest. Outside every zone the body's own infill density stays. A
//! zone's `share` is its part of the infill's volume, for the estimate; left
//! out, it is worked out from the zones' volumes. The last Infill Zones
//! feature of a body before the timeline marker counts.
//!
//! The feature shows its zones denser than the first as contour lines when
//! it is selected, as Support Regions shows its regions' outlines.

use std::collections::{BTreeMap, HashMap};
use std::marker::PhantomData;

use serde::{Deserialize, Serialize};

use super::mapping::map_params;
use super::{
    ChangedBodies, CheckContext, EvalContext, Evaluate, FeatureInfo, FeatureInputs, FeatureOutput,
    References,
};
use crate::exchange::BodyKind;
use crate::ids::BodyUid;
use crate::kernel::Kernel;
use crate::parameters::ParamId;

/// The most zones one feature has.
pub const MAX_ZONES: usize = 20;
/// The most triangles all its zones have together.
pub const MAX_TRIANGLES: usize = 2_000_000;
/// The contours drawn of a zone along the component's Z.
const CONTOURS: usize = 12;

/// A zone: its infill density (percent, as the print settings give it), its
/// share of the infill's volume (0 to 1) and its closed mesh, the triangles
/// counter-clockwise seen from outside, in the component's coordinates
/// (mm).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct InfillZone {
    pub density: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub share: Option<f64>,
    pub vertices: Vec<[f64; 3]>,
    pub triangles: Vec<[u32; 3]>,
}

impl InfillZone {
    /// The volume its mesh encloses, mm³.
    pub fn volume(&self) -> f64 {
        let six: f64 = self
            .triangles
            .iter()
            .map(|t| {
                let [a, b, c] = t.map(|i| self.vertices[i as usize]);
                a[0] * (b[1] * c[2] - b[2] * c[1]) - a[1] * (b[0] * c[2] - b[2] * c[0])
                    + a[2] * (b[0] * c[1] - b[1] * c[0])
            })
            .sum();
        six / 6.0
    }

    /// Why its mesh bounds no volume, if it does not: an index out of
    /// range, an edge that is not two triangles' in opposite directions,
    /// or triangles facing inwards.
    fn check_mesh(&self) -> Result<(), &'static str> {
        if self.triangles.is_empty() {
            return Err("its mesh has no triangles");
        }
        if !self.vertices.iter().flatten().all(|v| v.is_finite()) {
            return Err("its mesh's points must be numbers");
        }
        let count = self.vertices.len();
        let mut edges: HashMap<(u32, u32), u32> = HashMap::with_capacity(self.triangles.len() * 3);
        for t in &self.triangles {
            if t.iter().any(|&v| v as usize >= count) {
                return Err("its mesh has a triangle of a point that is not there");
            }
            for k in 0..3 {
                *edges.entry((t[k], t[(k + 1) % 3])).or_default() += 1;
            }
        }
        if edges
            .iter()
            .any(|(&(a, b), &uses)| uses != 1 || edges.get(&(b, a)) != Some(&1))
        {
            return Err("its mesh is not closed");
        }
        if self.volume() <= 0.0 {
            return Err("its mesh faces inwards");
        }
        Ok(())
    }

    /// Its mesh's sections with [`CONTOURS`] planes across Z, spread over
    /// its height, as polylines.
    fn contours(&self) -> Vec<Vec<[f64; 3]>> {
        let (low, high) = self
            .vertices
            .iter()
            .fold((f64::INFINITY, f64::NEG_INFINITY), |(l, h), v| {
                (l.min(v[2]), h.max(v[2]))
            });
        let mut out = Vec::new();
        for k in 0..CONTOURS {
            // Never through a point: a plane between two of them.
            let mut z = low + (high - low) * (k as f64 + 0.5) / CONTOURS as f64;
            while self.vertices.iter().any(|v| v[2] == z) {
                z += (high - low) * 1.234_567e-7;
            }
            // Each triangle the plane cuts joins two of its edges' points;
            // round a closed mesh they chain into loops.
            let mut next: BTreeMap<(u32, u32), (u32, u32)> = BTreeMap::new();
            for t in &self.triangles {
                let (mut enters, mut leaves) = (None, None);
                for i in 0..3 {
                    let (a, b) = (t[i], t[(i + 1) % 3]);
                    let (za, zb) = (self.vertices[a as usize][2], self.vertices[b as usize][2]);
                    let edge = (a.min(b), a.max(b));
                    if za < z && zb > z {
                        enters = Some(edge);
                    } else if za > z && zb < z {
                        leaves = Some(edge);
                    }
                }
                if let (Some(from), Some(to)) = (enters, leaves) {
                    next.insert(from, to);
                }
            }
            let point = |(a, b): (u32, u32)| {
                let (p, q) = (self.vertices[a as usize], self.vertices[b as usize]);
                let t = (z - p[2]) / (q[2] - p[2]);
                std::array::from_fn(|d| p[d] + t * (q[d] - p[d]))
            };
            while let Some((&start, _)) = next.iter().next() {
                let mut line = vec![point(start)];
                let mut at = start;
                while let Some(to) = next.remove(&at) {
                    line.push(point(to));
                    at = to;
                }
                out.push(line);
            }
        }
        out
    }
}

/// Zones of a solid or mesh body with infill densities of their own (see
/// the module docs). Has no values; `P` only matches the other feature
/// types.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct InfillZonesDef<P = ParamId> {
    pub body: BodyUid,
    pub zones: Vec<InfillZone>,
    #[serde(skip)]
    pub values: PhantomData<P>,
}

impl<P> InfillZonesDef<P> {
    pub const TYPE: &'static str = "infill_zones";
    pub const BASE_NAME: &'static str = "InfillZones";

    map_params! {
        InfillZonesDef {
            body: copy,
            zones: clone,
            values: phantom,
        }
    }
}

/// What is wrong with the zones as written, in words.
fn check_zones(zones: &[InfillZone]) -> Result<(), String> {
    if zones.is_empty() {
        return Err("Infill Zones needs a zone".to_owned());
    }
    if zones.len() > MAX_ZONES {
        return Err(format!(
            "Infill Zones takes at most {MAX_ZONES} zones, got {}",
            zones.len()
        ));
    }
    let triangles: usize = zones.iter().map(|z| z.triangles.len()).sum();
    if triangles > MAX_TRIANGLES {
        return Err(format!(
            "Infill Zones takes at most {MAX_TRIANGLES} triangles, got {triangles}"
        ));
    }
    let mut shares = 0.0;
    for (k, zone) in zones.iter().enumerate() {
        let number = k + 1;
        if !(zone.density.is_finite() && (0.0..=100.0).contains(&zone.density)) {
            return Err(format!(
                "zone {number}: the infill density must be from 0 to 100 %"
            ));
        }
        if let Some(share) = zone.share {
            if !(share.is_finite() && (0.0..=1.0).contains(&share)) {
                return Err(format!(
                    "zone {number}: its share of the infill must be from 0 to 1"
                ));
            }
            shares += share;
        }
        if let Err(why) = zone.check_mesh() {
            return Err(format!("zone {number}: {why}"));
        }
    }
    if shares > 1.0 + 1e-6 {
        return Err("the zones' shares of the infill are more than the whole".to_owned());
    }
    Ok(())
}

impl FeatureInfo for InfillZonesDef {
    fn references(&self) -> References {
        let mut references = References::default();
        references.body(self.body);
        references
    }

    fn check(&self, ctx: &CheckContext<'_>) -> Result<(), String> {
        ctx.body(self.body)?;
        check_zones(&self.zones)
    }

    fn changed_bodies(&self) -> ChangedBodies {
        ChangedBodies::uses([self.body])
    }

    fn stored(&self) -> bool {
        true
    }
}

impl<K: Kernel> Evaluate<K> for InfillZonesDef {
    fn evaluate(&self, ctx: &mut EvalContext<'_, K>) -> Result<FeatureOutput<K::Shape>, String> {
        let shape = ctx.body(self.body)?;
        let kind = ctx
            .kernel
            .body_kind(&shape)
            .map_err(|e| format!("the body's kind: {e}"))?;
        if !matches!(kind, BodyKind::Mesh | BodyKind::Solid) {
            let from = ctx.feature_name(self.body.feature);
            return Err(crate::notice::said(
                "Infill Zones works on solid and mesh bodies; the body picked is neither",
                format!(
                    "body {} (from {from}) is neither a solid nor a mesh body",
                    self.body
                ),
            ));
        }
        let mut output = FeatureOutput::default();
        // The first zone of several is most often the whole part: its lines
        // would hide the others'.
        let first = usize::from(self.zones.len() > 1);
        let lines: Vec<_> = self.zones[first..]
            .iter()
            .flat_map(InfillZone::contours)
            .collect();
        if !lines.is_empty() {
            output.inputs = Some(FeatureInputs {
                edges: lines,
                ..FeatureInputs::default()
            });
        }
        // A line for each count, each a whole message for one and for
        // several (mitcad#3077).
        let plural_count = self.zones.len();
        ctx.inform(if plural_count == 1 {
            "1 zone of the body prints with its own infill density".to_owned()
        } else {
            format!("{plural_count} zones of the body print with their own infill densities")
        });
        Ok(output)
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// A closed box as a zone.
    pub(crate) fn box_zone(density: f64, low: [f64; 3], high: [f64; 3]) -> InfillZone {
        let vertices = (0..8)
            .map(|i| std::array::from_fn(|d| if (i >> d) & 1 == 1 { high[d] } else { low[d] }))
            .collect();
        let quads: [[u32; 4]; 6] = [
            [0, 2, 3, 1],
            [4, 5, 7, 6],
            [0, 1, 5, 4],
            [2, 6, 7, 3],
            [0, 4, 6, 2],
            [1, 3, 7, 5],
        ];
        InfillZone {
            density,
            share: None,
            vertices,
            triangles: quads
                .iter()
                .flat_map(|q| [[q[0], q[1], q[2]], [q[0], q[2], q[3]]])
                .collect(),
        }
    }

    #[test]
    fn the_zones_are_checked_in_words() {
        let zone = box_zone(40.0, [0.0; 3], [2.0, 3.0, 4.0]);
        assert!((zone.volume() - 24.0).abs() < 1e-12);
        assert!(check_zones(std::slice::from_ref(&zone)).is_ok());
        assert_eq!(check_zones(&[]).unwrap_err(), "Infill Zones needs a zone");
        let changed = |change: &dyn Fn(&mut InfillZone)| {
            let mut other = zone.clone();
            change(&mut other);
            check_zones(&[zone.clone(), other]).unwrap_err()
        };
        assert_eq!(
            changed(&|z| z.density = 120.0),
            "zone 2: the infill density must be from 0 to 100 %"
        );
        assert_eq!(
            changed(&|z| {
                z.triangles.pop();
            }),
            "zone 2: its mesh is not closed"
        );
        assert_eq!(
            changed(&|z| z.triangles.iter_mut().for_each(|t| t.swap(1, 2))),
            "zone 2: its mesh faces inwards"
        );
        assert_eq!(
            changed(&|z| z.triangles[0][0] = 99),
            "zone 2: its mesh has a triangle of a point that is not there"
        );
    }

    #[test]
    fn the_contours_run_round_the_zone() {
        let zone = box_zone(40.0, [0.0; 3], [2.0, 3.0, 12.0]);
        let lines = zone.contours();
        assert_eq!(lines.len(), CONTOURS);
        for line in &lines {
            assert_eq!(line.first(), line.last());
            let length: f64 = line
                .windows(2)
                .map(|p| {
                    (0..3)
                        .map(|d| (p[1][d] - p[0][d]).powi(2))
                        .sum::<f64>()
                        .sqrt()
                })
                .sum();
            assert!((length - 10.0).abs() < 1e-9, "{length}");
        }
        assert!((lines[0][0][2] - 0.5).abs() < 1e-3);
    }

    #[test]
    fn the_file_form_reads_and_writes_back() {
        let zone = box_zone(40.0, [0.0; 3], [1.0; 3]);
        let value = serde_json::json!({
            "type": "infill_zones",
            "body": "F2.b0",
            "zones": [{"density": 40.0, "share": 0.25, "vertices": zone.vertices,
                "triangles": zone.triangles}]
        });
        let def: super::super::FeatureDef<String> = serde_json::from_value(value.clone()).unwrap();
        assert_eq!(def.type_name(), "infill_zones");
        assert_eq!(serde_json::to_value(&def).unwrap(), value);
    }
}
