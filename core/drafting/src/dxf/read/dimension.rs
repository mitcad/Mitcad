// SPDX-License-Identifier: MIT
//! The DXF reader's dimensions (mitcad#4745): `DIMENSION` of every kind
//! (rotated, horizontal and vertical linear, aligned, angular by two
//! lines and by three points, diameter, radius, ordinate) and
//! `ARC_DIMENSION`. Each keeps the anonymous block (`*D…`) the file drew
//! it with, which the renderer draws until the dimension is edited, its
//! dimension style (DXF 3) and its overrides as the file has them (the
//! `ACAD` extended data's `DSTYLE`, read by [`crate::dimension::style`]).
//! The defining points the blocks put on `Defpoints` are the blocks'
//! points; the layer is made not to plot when a file does not have it.
//! Groups MitCad does not use are kept in the dimension's `extra`.

use mitcad_geom2d::geometry::P2;

use super::{Ocs, Reader, Skip, entity_groups, key, ocs};
use crate::entity::{DimKind, Dimension, EntityKind};
use crate::kinds::ArcDimension;
use crate::raw::RawGroup;

/// A dimension's groups, as read.
#[derive(Default)]
struct DimGroups {
    /// Points 10 to 17.
    points: [Option<P2>; 8],
    flags: i64,
    block: Option<String>,
    style: Option<String>,
    text: String,
    measurement: Option<f64>,
    leader_length: f64,
    rotation: f64,
    oblique: f64,
    text_rotation: f64,
    /// `AcDbArcDimension`'s.
    arc_start: f64,
    arc_end: f64,
    partial: bool,
    has_leader: bool,
    extra: Vec<RawGroup>,
}

fn number(g: &RawGroup) -> Result<f64, Skip> {
    g.1.trim()
        .parse::<f64>()
        .ok()
        .filter(|v| v.is_finite())
        .ok_or_else(|| Skip::Defect(format!("group {} is no number: “{}”", g.0, g.1.trim())))
}

fn whole(g: &RawGroup) -> Result<i64, Skip> {
    let t = g.1.trim();
    t.parse::<i64>()
        .ok()
        .or_else(|| {
            t.parse::<f64>()
                .ok()
                .filter(|v| v.fract() == 0.0)
                .map(|v| v as i64)
        })
        .ok_or_else(|| Skip::Defect(format!("group {} is no whole number: “{t}”", g.0)))
}

impl DimGroups {
    /// Reads a dimension's groups (but its common ones): those of
    /// `AcDbArcDimension` by their own meaning.
    fn read(groups: &[RawGroup]) -> Result<DimGroups, Skip> {
        let mut out = DimGroups::default();
        let mut in_arc = false;
        for g in groups {
            let code = g.0;
            match code {
                100 => in_arc = g.1.trim().eq_ignore_ascii_case("AcDbArcDimension"),
                10..=17 => {
                    let i = (code - 10) as usize;
                    let y = out.points[i].map_or(0.0, |p| p[1]);
                    out.points[i] = Some([number(g)?, y]);
                }
                20..=27 => {
                    let i = (code - 20) as usize;
                    let x = out.points[i].map_or(0.0, |p| p[0]);
                    out.points[i] = Some([x, number(g)?]);
                }
                30..=37 | 210 | 220 | 230 => {}
                70 if in_arc => out.partial = whole(g)? != 0,
                71 if in_arc => out.has_leader = whole(g)? != 0,
                40 if in_arc => out.arc_start = number(g)?,
                41 if in_arc => out.arc_end = number(g)?,
                70 => out.flags = whole(g)?,
                1 => out.text = g.1.clone(),
                2 => out.block = Some(g.1.trim().to_string()).filter(|n| !n.is_empty()),
                3 => out.style = Some(g.1.clone()),
                40 => out.leader_length = number(g)?,
                42 => out.measurement = Some(number(g)?),
                50 => out.rotation = number(g)?.to_radians(),
                52 => out.oblique = number(g)?.to_radians(),
                53 => out.text_rotation = number(g)?.to_radians(),
                _ => out.extra.push(g.clone()),
            }
        }
        Ok(out)
    }

    fn point(&self, code: usize) -> Option<P2> {
        self.points[code - 10]
    }
}

/// A dimension's kind by DXF 70's lowest three bits.
fn kind_of(flags: i64) -> Option<DimKind> {
    Some(match flags & 7 {
        0 => DimKind::Linear,
        1 => DimKind::Aligned,
        2 => DimKind::Angular,
        3 => DimKind::Diameter,
        4 => DimKind::Radius,
        5 => DimKind::Angular3Point,
        6 => DimKind::Ordinate,
        _ => return None,
    })
}

/// The points a kind cannot be drawn without.
fn needed(kind: DimKind) -> &'static [usize] {
    match kind {
        DimKind::Linear | DimKind::Aligned | DimKind::Ordinate => &[13, 14],
        DimKind::Angular => &[13, 14, 15],
        DimKind::Angular3Point => &[13, 14, 15],
        DimKind::Diameter | DimKind::Radius => &[15],
    }
}

impl Reader {
    /// A dimension of a `DIMENSION` or an `ARC_DIMENSION` record.
    fn dimension_from(
        &mut self,
        g: &DimGroups,
        kind: DimKind,
        what: &str,
    ) -> Result<Dimension, Skip> {
        for code in needed(kind) {
            if g.point(*code).is_none() {
                return Err(Skip::Defect(format!("{what} without its point {code}")));
            }
        }
        let block = g
            .block
            .as_deref()
            .and_then(|name| self.blocks.get(&key(name)).copied());
        let style = self.dim_style_named(g.style.as_deref());
        let definition = g.point(10).unwrap_or([0.0, 0.0]);
        Ok(Dimension {
            kind,
            definition,
            text_at: g.point(11).unwrap_or(definition),
            p13: g.point(13),
            p14: g.point(14),
            p15: g.point(15),
            p16: g.point(16),
            rotation: g.rotation,
            oblique: g.oblique,
            text_rotation: g.text_rotation,
            text: g.text.clone(),
            style,
            block,
            measurement: g.measurement,
            leader_length: g.leader_length,
            ordinate_x: g.flags & 64 != 0,
            text_moved: g.flags & 128 != 0,
            extra: g.extra.clone(),
            links: Vec::new(),
        })
    }

    /// A `DIMENSION`.
    pub(super) fn dimension(
        &mut self,
        record: &mitcad_dxf::Record<'_>,
        rest: &[RawGroup],
    ) -> Result<EntityKind, Skip> {
        if ocs(record, "DIMENSION")? == Ocs::Mirrored {
            return Err(Skip::NotRead("DIMENSION seen from below".to_string()));
        }
        let g = DimGroups::read(&entity_groups(rest))?;
        let kind = kind_of(g.flags)
            .ok_or_else(|| Skip::Defect(format!("a dimension of type {}", g.flags & 7)))?;
        let d = self.dimension_from(&g, kind, "a dimension")?;
        Ok(EntityKind::Dimension(Box::new(d)))
    }

    /// An `ARC_DIMENSION`: its ends (13, 14) and center (15), its leader's
    /// points (16, 17) and its arc's angles.
    pub(super) fn arc_dimension(
        &mut self,
        record: &mitcad_dxf::Record<'_>,
        rest: &[RawGroup],
    ) -> Result<EntityKind, Skip> {
        if ocs(record, "ARC_DIMENSION")? == Ocs::Mirrored {
            return Err(Skip::NotRead("ARC_DIMENSION seen from below".to_string()));
        }
        let g = DimGroups::read(&entity_groups(rest))?;
        let kind = kind_of(g.flags).unwrap_or(DimKind::Linear);
        let mut d = self.dimension_from(&g, DimKind::Linear, "an arc length dimension")?;
        if [13, 14, 15].iter().any(|c| g.point(*c).is_none()) {
            return Err(Skip::Defect(
                "an arc length dimension without its arc's ends and center".to_string(),
            ));
        }
        d.kind = kind;
        Ok(EntityKind::ArcDimension(Box::new(ArcDimension {
            dimension: d,
            start_angle: g.arc_start,
            end_angle: g.arc_end,
            partial: g.partial,
            has_leader: g.has_leader,
            p17: g.point(17),
        })))
    }
}
