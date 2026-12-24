// SPDX-License-Identifier: MIT
//! Infill Zones in the document (mitcad#6068; the feature in
//! `features/infill_zones.rs`): the one that counts for a body, its zones'
//! shares of the infill and their mean density, the zones where a study
//! places the body, and Use in Print Settings of a print strength study's
//! optimised infill: the study's print values and the wall loops chosen
//! into the body's print settings, and its zones as the body's Infill Zones
//! feature, in one undo step.

use serde_json::{Value, json};

use mitcad_fea::topology::grid::Surface;

use super::{Document, ModelError, PrintOrientation, invalid};
use crate::features::{FeatureDef, InfillZone, InfillZonesDef, ValueInput};
use crate::ids::{BodyUid, FeatureUid};
use crate::kernel::Kernel;
use crate::properties::{PropertyOwner, Source};
use crate::simulation::topology::coarsened;
use crate::simulation::{StudyBody, StudyKind};
use crate::transform::Transform;

/// The property set and key the wall loops are written to.
const PROCESS_SET: &str = "Print Process";
const WALLS_KEY: &str = "perimeters";
/// The columns across the zones' box over which their shares are measured.
const COLUMNS: usize = 96;

/// A zone of what [`Document::use_simulation_infill`] made.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct UsedZone {
    /// Percent.
    pub density: f64,
    /// Of the infill's volume, 0 to 1.
    pub share: f64,
    pub triangles: usize,
}

/// What [`Document::use_simulation_infill`] did.
#[derive(Debug, Clone, PartialEq)]
pub struct UsedInfill {
    pub feature: FeatureUid,
    pub feature_name: String,
    /// Whether the body had an Infill Zones feature, which was changed.
    pub replaced: bool,
    pub body: BodyUid,
    pub wall_loops: u32,
    pub zones: Vec<UsedZone>,
}

/// A body's Infill Zones as its print settings show them.
#[derive(Debug, Clone, PartialEq)]
pub struct EffectiveZones {
    pub feature: FeatureUid,
    pub name: String,
    /// Each zone's density (percent) and share of the infill's volume.
    pub zones: Vec<(f64, f64)>,
}

impl EffectiveZones {
    /// The infill's mean density where `own` is the density outside the
    /// zones, in the densities' unit.
    pub fn mean(&self, own: f64) -> f64 {
        let covered: f64 = self.zones.iter().map(|z| z.1).sum();
        let within: f64 = self.zones.iter().map(|z| z.0 * z.1).sum();
        within + (1.0 - covered).max(0.0) * own
    }

    /// As `print_settings` and `print_estimate` give them.
    pub fn to_json(&self) -> Value {
        json!({
            "feature": self.feature,
            "name": self.name,
            "zones": self
                .zones
                .iter()
                .map(|(density, share)| json!({"density": density, "share": share}))
                .collect::<Vec<_>>(),
        })
    }
}

/// Each zone's own volume, mm³: what the zones after it leave of it,
/// integrated along Z over [`COLUMNS`] columns of the zones' box.
fn own_volumes(zones: &[InfillZone]) -> Vec<f64> {
    let mut out = vec![0.0; zones.len()];
    let points = zones.iter().flat_map(|z| &z.vertices);
    let (mut low, mut high) = ([f64::INFINITY; 2], [f64::NEG_INFINITY; 2]);
    for p in points {
        for d in 0..2 {
            low[d] = low[d].min(p[d]);
            high[d] = high[d].max(p[d]);
        }
    }
    let longest = (high[0] - low[0]).max(high[1] - low[1]);
    if longest.is_nan() || longest <= 0.0 {
        return out;
    }
    let step = longest / COLUMNS as f64;
    let counts = [0, 1].map(|d| (((high[d] - low[d]) / step).ceil() as usize).max(1));
    let steps: [f64; 2] = std::array::from_fn(|d| (high[d] - low[d]) / counts[d] as f64);
    // The columns' middles, off the round values a mesh's edges lie on, and
    // by another amount along each axis: with the same one the middles on a
    // square's diagonal would lie on the edge its two triangles share, be
    // counted for both and so not at all.
    let off = [1.234_567e-4, 2.718_282e-4];
    let at = |d: usize, i: usize| low[d] + (i as f64 + 0.5 + off[d]) * steps[d];
    // Each column's crossings of each zone's surface.
    let mut crossings: Vec<Vec<(f64, usize)>> = vec![Vec::new(); counts[0] * counts[1]];
    for (k, zone) in zones.iter().enumerate() {
        for t in &zone.triangles {
            let [a, b, c] = t.map(|i| zone.vertices[i as usize]);
            let area = (b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0]);
            if area == 0.0 {
                continue;
            }
            let range = |d: usize| {
                let (l, h) = (a[d].min(b[d]).min(c[d]), a[d].max(b[d]).max(c[d]));
                let first = ((l - low[d]) / steps[d] - 1.0).floor().max(0.0) as usize;
                let last = ((h - low[d]) / steps[d] + 1.0).ceil().max(0.0) as usize;
                first..last.min(counts[d])
            };
            for i in range(0) {
                let x = at(0, i);
                for j in range(1) {
                    let y = at(1, j);
                    let side = |p: [f64; 3], q: [f64; 3]| {
                        ((q[0] - p[0]) * (y - p[1]) - (q[1] - p[1]) * (x - p[0])) / area
                    };
                    let (u, v, w) = (side(b, c), side(c, a), side(a, b));
                    if u >= 0.0 && v >= 0.0 && w >= 0.0 {
                        let z = u * a[2] + v * b[2] + w * c[2];
                        crossings[j * counts[0] + i].push((z, k));
                    }
                }
            }
        }
    }
    let mut inside = vec![false; zones.len()];
    for column in &mut crossings {
        column.sort_by(|a, b| a.0.total_cmp(&b.0));
        inside.fill(false);
        let mut before = 0.0;
        for &(z, k) in column.iter() {
            if let Some(last) = inside.iter().rposition(|&i| i) {
                out[last] += (z - before) * steps[0] * steps[1];
            }
            inside[k] = !inside[k];
            before = z;
        }
    }
    out
}

impl<K: Kernel> Document<K> {
    /// The Infill Zones feature that counts for a body: the last one of it
    /// that is built and before the timeline marker.
    pub fn infill_zones_on(&self, body: BodyUid) -> Option<(FeatureUid, &InfillZonesDef)> {
        self.features()
            .filter_map(|entry| {
                let FeatureDef::InfillZones(def) = &entry.def else {
                    return None;
                };
                if def.body != body {
                    return None;
                }
                let output = self.feature_result(entry.uid)?.output.as_deref()?;
                output.result.is_ok().then_some((entry.uid, def))
            })
            .last()
    }

    /// Each zone's share of the infill's volume (0 to 1): as written, else
    /// from the zones' volumes against the body's.
    pub fn infill_zone_shares(&self, def: &InfillZonesDef) -> Vec<f64> {
        if def.zones.iter().all(|z| z.share.is_some()) {
            return def.zones.iter().map(|z| z.share.unwrap_or(0.0)).collect();
        }
        let own = own_volumes(&def.zones);
        let body = self
            .body_shape(def.body)
            .and_then(|shape| self.kernel().physical_properties(shape, 1.0).ok())
            .map_or(0.0, |p| p.volume);
        let whole = own.iter().sum::<f64>().max(body);
        let mut shares: Vec<f64> = def
            .zones
            .iter()
            .zip(own)
            .map(|(zone, own)| {
                zone.share
                    .unwrap_or(if whole > 0.0 { own / whole } else { 0.0 })
            })
            .collect();
        // Written ones with measured ones beside them: never above the
        // whole.
        let sum: f64 = shares.iter().sum();
        if sum > 1.0 {
            shares.iter_mut().for_each(|s| *s /= sum);
        }
        shares
    }

    /// The Infill Zones a body prints with, none without any.
    pub fn effective_infill_zones(&self, body: BodyUid) -> Option<EffectiveZones> {
        let (feature, def) = self.infill_zones_on(body)?;
        let shares = self.infill_zone_shares(def);
        Some(EffectiveZones {
            feature,
            name: self
                .feature(feature)
                .map(|f| f.name.clone())
                .unwrap_or_default(),
            zones: def.zones.iter().map(|z| z.density).zip(shares).collect(),
        })
    }

    /// The infill's mean density of a body with its Infill Zones, `own`
    /// its density outside them (percent both); none without any.
    pub fn infill_zones_mean(&self, body: BodyUid, own: f64) -> Option<f64> {
        self.effective_infill_zones(body).map(|z| z.mean(own))
    }

    /// A study body's zones where the study places it: each one's density
    /// (0 to 1) and closed surface in the design's coordinates.
    pub(super) fn simulation_body_zones(&self, body: &StudyBody) -> Vec<(f64, Surface)> {
        let Some((_, def)) = self.infill_zones_on(body.body) else {
            return Vec::new();
        };
        let placement = self.simulation_body_placement(body);
        def.zones
            .iter()
            .map(|zone| {
                let points: Vec<[f64; 3]> = zone
                    .vertices
                    .iter()
                    .map(|&p| placement.apply_point(p))
                    .collect();
                let surface = zone
                    .triangles
                    .iter()
                    .map(|t| t.map(|i| points[i as usize]))
                    .collect();
                (zone.density / 100.0, surface)
            })
            .collect()
    }

    /// Use in Print Settings of a print strength study's optimised infill
    /// (mitcad#6068), one undo step: the study's own print values and the
    /// wall loops chosen into its body's print settings, and the zones as
    /// the body's Infill Zones feature, in the body's component. A body
    /// that has one gets the new zones in it. The study keeps the wall
    /// loops it was solved with as its own value, so its results stay
    /// current. Refused in words without current results.
    pub fn use_simulation_infill(&mut self, name: &str) -> Result<UsedInfill, ModelError> {
        let study = self.simulation_study(name)?.clone();
        if study.kind != StudyKind::PrintStrength || study.infill.is_none() {
            return Err(invalid(format!("{name} does not optimize its infill")));
        }
        let key = self.simulation_key(name)?;
        let results = self
            .simulation_results(name)
            .filter(|r| r.key == key)
            .ok_or_else(|| invalid(format!("{name} has no current results: solve it first")))?;
        let found = results
            .printed
            .as_ref()
            .and_then(|p| p.optimised.as_deref())
            .ok_or_else(|| invalid(format!("{name}'s results have no optimized infill")))?;
        let target = study
            .bodies
            .first()
            .cloned()
            .ok_or_else(|| invalid(format!("{name} has no body")))?;
        let body = target.body;
        let component = self
            .body_component(body)
            .ok_or_else(|| invalid(format!("{name}: its body is gone")))?;
        let own_loops = self
            .simulation_print(&study)
            .wall_loops
            .value
            .ok_or_else(|| invalid(format!("{name}: no wall loops are given")))?;

        // The zones' meshes in the component's coordinates.
        let back = rigid_inverse(&self.simulation_body_placement(&target))
            .ok_or_else(|| invalid(format!("{name}: its body is placed scaled or mirrored")))?;
        let tolerance = found.grid.size / 20.0;
        let zones: Vec<InfillZone> = found
            .zones
            .iter()
            .zip(found.zone_surfaces())
            .map(|(zone, surface)| {
                let surface = coarsened(surface, tolerance);
                InfillZone {
                    density: rounded(100.0 * zone.density),
                    share: Some(zone.share),
                    vertices: surface
                        .points
                        .iter()
                        .map(|&p| back.apply_point(p))
                        .collect(),
                    triangles: surface.triangles,
                }
            })
            .collect();
        let used: Vec<UsedZone> = zones
            .iter()
            .map(|z| UsedZone {
                density: z.density,
                share: z.share.unwrap_or(0.0),
                triangles: z.triangles.len(),
            })
            .collect();
        let wall_loops = found.wall_loops;
        let def = FeatureDef::<ValueInput>::InfillZones(InfillZonesDef {
            body,
            zones,
            values: std::marker::PhantomData,
        });

        let depth = self.undo_depth();
        let done = (|| {
            // The study's own values, the wall loops the ones chosen.
            let print = &study.print;
            let mut values: Vec<(&str, Value)> = vec![(WALLS_KEY, json!(wall_loops))];
            for (key, value) in [
                ("layer_height", print.layer_height.map(|v| json!(v))),
                ("extrusion_width", print.line_width.map(|v| json!(v))),
                ("top_solid_layers", print.top_layers.map(|v| json!(v))),
                ("bottom_solid_layers", print.bottom_layers.map(|v| json!(v))),
                ("fill_density", print.infill_density.map(|v| json!(v))),
                (
                    "fill_pattern",
                    print.infill_pattern.as_ref().map(|v| json!(v)),
                ),
            ] {
                values.extend(value.map(|v| (key, v)));
            }
            for (key, value) in &values {
                self.set_property(
                    PropertyOwner::Body(body),
                    PROCESS_SET,
                    key,
                    None,
                    Some(value),
                    None,
                    Source::User,
                    None,
                )?;
            }
            if let Some(build) = print.build_direction {
                let down = back.apply_vector(build.map(|v| -v));
                self.set_print_orientation(body, Some(PrintOrientation::Down(down)))?;
            }
            // The study is of its own wall loops still: the budget and the
            // counts tried come from them.
            if study.print.wall_loops.is_none() {
                let mut kept = study.clone();
                kept.print.wall_loops = Some(own_loops);
                self.edit_simulation_study(name, kept)?;
            }
            let before = self.infill_zones_on(body).map(|(uid, _)| uid);
            let feature = match before {
                Some(uid) => {
                    self.edit_feature(uid, &def)?;
                    uid
                }
                None => self.add_feature_to(&def, None, Some(component))?.uid,
            };
            // A feature that could not be built says why.
            if let Some(Err(why)) = self
                .feature_result(feature)
                .and_then(|r| r.output.as_deref())
                .map(|o| o.result.as_ref())
            {
                return Err(invalid(format!("{name}: the zones: {why}")));
            }
            Ok((feature, before.is_some()))
        })();
        let (feature, replaced) = match done {
            Ok(done) => done,
            Err(e) => {
                // Nothing stays of the command.
                self.undo_back_to(depth);
                return Err(e);
            }
        };
        self.merge_undo(depth, &format!("Use {name} in Print Settings"));
        Ok(UsedInfill {
            feature,
            feature_name: self
                .feature(feature)
                .map(|f| f.name.clone())
                .unwrap_or_default(),
            replaced,
            body,
            wall_loops,
            zones: used,
        })
    }
}

/// A density in percent to a tenth.
fn rounded(percent: f64) -> f64 {
    (percent * 10.0).round() / 10.0
}

/// The inverse of a rotation and a move; none for any other transform.
fn rigid_inverse(t: &Transform) -> Option<Transform> {
    if !t.is_rigid() {
        return None;
    }
    Some(crate::assembly::inverse(t))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::features::infill_zones::tests::box_zone;

    #[test]
    fn a_later_zone_takes_its_volume_from_the_ones_it_lies_over() {
        let zones = [
            box_zone(10.0, [0.0; 3], [10.0, 10.0, 10.0]),
            box_zone(40.0, [0.0; 3], [5.0, 10.0, 10.0]),
            box_zone(70.0, [2.5, 0.0, 0.0], [7.5, 10.0, 2.0]),
        ];
        let own = own_volumes(&zones);
        // 70 %: 5·10·2 = 100; 40 %: 500 − 50; 10 %: 1000 − 500 − 50.
        for (found, exact) in own.iter().zip([450.0, 450.0, 100.0]) {
            assert!((found - exact).abs() < 12.0, "{own:?}");
        }
        let whole: f64 = own.iter().sum();
        assert!((whole - 1000.0).abs() < 1.0, "{whole}");
    }

    #[test]
    fn the_mean_counts_the_infill_outside_the_zones() {
        let zones = EffectiveZones {
            feature: FeatureUid(3),
            name: "InfillZones1".to_owned(),
            zones: vec![(40.0, 0.25), (60.0, 0.25)],
        };
        assert!((zones.mean(20.0) - 35.0).abs() < 1e-12);
        let whole = EffectiveZones {
            zones: vec![(10.0, 0.5), (70.0, 0.5)],
            ..zones
        };
        assert!((whole.mean(99.0) - 40.0).abs() < 1e-12);
    }

    #[test]
    fn a_placement_and_back_is_where_it_was() {
        let turn = Transform::rotation([1.0, 2.0, 3.0], [1.0, 1.0, 0.0], 0.7).expect("an axis");
        let placed = Transform::translation([5.0, -4.0, 2.0]).after(&turn);
        let back = rigid_inverse(&placed).expect("rigid");
        let p = [3.0, -7.0, 11.0];
        let again = back.apply_point(placed.apply_point(p));
        for d in 0..3 {
            assert!((again[d] - p[d]).abs() < 1e-12);
        }
        assert!(rigid_inverse(&Transform::scale([0.0; 3], [2.0; 3])).is_none());
    }
}
