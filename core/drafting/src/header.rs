// SPDX-License-Identifier: MIT
//! A drafting drawing's header (mitcad#4900): DXF's `HEADER` section as
//! MitCad keeps it. The variables MitCad uses are fields: the drawing's
//! units and formats ([`DrawingUnits`]), `$MEASUREMENT`, the line type
//! scales (`$LTSCALE`, `$PSLTSCALE`, `$MSLTSCALE`, `$CELTSCALE`), the
//! annotation scale (`$CANNOSCALE`), the points' look (`$PDMODE`,
//! `$PDSIZE`) and `$LWDISPLAY`; every other variable a file has is kept as
//! it has it ([`HeaderVar`]), in its order. `$HANDSEED` is the drawing's
//! handle seed ([`crate::Drafting::seed`]); `$CLAYER`, `$TEXTSTYLE` and
//! `$DIMSTYLE` are the tables' current entries.
//!
//! What the renderer and the plot take of it: the scale of a line type's
//! dashes ([`Header::dash_scale`]), the size of a point's figure
//! ([`Header::point_size`]) and whether line weights are drawn
//! ([`Header::lwdisplay`]).

use serde::{Deserialize, Serialize};

use crate::constraint::marks::ConstraintDisplay;
use crate::entity::{Transparency, is_default, is_one, is_true, one, yes};
use crate::raw::RawGroup;
use crate::snap::SnapSettings;
use crate::ucs::{UCS_HEADER_VARS, UcsState};
use crate::units::{AngleFormat, DrawingUnits, LengthFormat, Units};

/// DXF `$MEASUREMENT`: which set of line types and hatch patterns a
/// drawing takes.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Measurement {
    /// 0: the imperial set (inches).
    Imperial,
    /// 1: the ISO set (millimetres).
    #[default]
    Metric,
}

impl Measurement {
    /// The set a drawing in this unit takes: metric for a metric unit or
    /// none, imperial for an imperial one.
    pub fn of(unit: Units) -> Measurement {
        if unit.is_metric() || unit == Units::Unitless {
            Measurement::Metric
        } else {
            Measurement::Imperial
        }
    }
}

/// A header variable kept as a file has it: its name (`$ACADVER`) and its
/// groups.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct HeaderVar {
    pub name: String,
    pub groups: Vec<RawGroup>,
}

fn is_metric(m: &Measurement) -> bool {
    *m == Measurement::Metric
}

fn full_scale() -> String {
    "1:1".to_string()
}

fn is_full_scale(name: &str) -> bool {
    name == "1:1"
}

/// A drawing's header.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Header {
    /// The unit and its formats, flat in the JSON (`unit`,
    /// `length_format`, …).
    #[serde(flatten)]
    pub units: DrawingUnits,
    /// `$MEASUREMENT`.
    #[serde(default, skip_serializing_if = "is_metric")]
    pub measurement: Measurement,
    /// `$LTSCALE`: every line type's dashes are this much longer.
    #[serde(default = "one", skip_serializing_if = "is_one")]
    pub ltscale: f64,
    /// `$PSLTSCALE`: in a model space viewport, dashes have their paper
    /// length whatever the viewport's scale.
    #[serde(default = "yes", skip_serializing_if = "is_true")]
    pub psltscale: bool,
    /// `$MSLTSCALE`: in the model space, dashes follow the annotation
    /// scale.
    #[serde(default = "yes", skip_serializing_if = "is_true")]
    pub msltscale: bool,
    /// `$CELTSCALE`: the line type scale new entities take.
    #[serde(default = "one", skip_serializing_if = "is_one")]
    pub celtscale: f64,
    /// `$CANNOSCALE`: the annotation scale's name (`1:50`).
    #[serde(default = "full_scale", skip_serializing_if = "is_full_scale")]
    pub cannoscale: String,
    /// `$PDMODE`: the figure a point is drawn with.
    #[serde(default, skip_serializing_if = "is_default")]
    pub pdmode: i32,
    /// `$PDSIZE`: a point figure's size: positive, in the drawing's unit;
    /// 0, 5 % of the view's height; negative, that percentage of it.
    #[serde(default, skip_serializing_if = "is_default")]
    pub pdsize: f64,
    /// `$LWDISPLAY`: line weights are drawn in the model space.
    #[serde(default, skip_serializing_if = "is_default")]
    pub lwdisplay: bool,
    /// The drawing's snaps, tracking, polar tracking, ortho and grid
    /// (mitcad#4738): MitCad's own, not written to a DXF file.
    #[serde(default, skip_serializing_if = "SnapSettings::is_default")]
    pub snaps: SnapSettings,
    /// The other variables, as the file has them, in its order.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub others: Vec<HeaderVar>,
    /// The current user coordinate system of each space and model space
    /// viewport, the ones before for Previous, and the UCS icon's setting
    /// (mitcad#4902); the model space's is DXF's `$UCSORG`, `$UCSXDIR`,
    /// `$UCSYDIR` and `$UCSNAME`.
    #[serde(default, skip_serializing_if = "UcsState::is_default")]
    pub ucs: UcsState,
    /// Which constraint marks are shown (mitcad#4753, Constraint Bar and
    /// Dynamic Constraint Display): MitCad's own, not written to a DXF
    /// file.
    #[serde(default, skip_serializing_if = "ConstraintDisplay::is_default")]
    pub constraint_display: ConstraintDisplay,
    /// `IMAGEFRAME` (mitcad#5219): the images' frames 0 not shown, 1
    /// shown and plotted, 2 shown and not plotted; a file's
    /// `RASTERVARIABLES` object keeps it.
    #[serde(default = "frame_shown", skip_serializing_if = "is_frame_shown")]
    pub image_frame: u8,
    /// `CETRANSPARENCY`: the transparency new entities take (mitcad#5543):
    /// MitCad's own, not written to a DXF file (its header has no such
    /// variable).
    #[serde(default, skip_serializing_if = "is_default")]
    pub cetransparency: Transparency,
}

fn frame_shown() -> u8 {
    1
}

fn is_frame_shown(v: &u8) -> bool {
    *v == 1
}

impl Default for Header {
    /// A new metric drawing's header: millimetres.
    fn default() -> Self {
        Header::of(DrawingUnits::default())
    }
}

/// The variables [`Header`] holds as fields, by name; read and written by
/// [`Header::read_var`] and [`Header::to_dxf`].
pub const FIELD_VARS: [&str; 16] = [
    "$INSUNITS",
    "$LUNITS",
    "$LUPREC",
    "$AUNITS",
    "$AUPREC",
    "$ANGBASE",
    "$ANGDIR",
    "$MEASUREMENT",
    "$LTSCALE",
    "$PSLTSCALE",
    "$MSLTSCALE",
    "$CELTSCALE",
    "$CANNOSCALE",
    "$PDMODE",
    "$PDSIZE",
    "$LWDISPLAY",
];

impl Header {
    /// A new drawing's header in these units: the line type set of the
    /// unit's measurement.
    pub fn of(units: DrawingUnits) -> Header {
        Header {
            units,
            measurement: Measurement::of(units.unit),
            ltscale: 1.0,
            psltscale: true,
            msltscale: true,
            celtscale: 1.0,
            cannoscale: full_scale(),
            pdmode: 0,
            pdsize: 0.0,
            lwdisplay: false,
            snaps: SnapSettings::default(),
            others: Vec::new(),
            ucs: UcsState::default(),
            constraint_display: ConstraintDisplay::default(),
            image_frame: 1,
            cetransparency: Transparency::ByLayer,
        }
    }

    /// The header a file without a `HEADER` section has: no unit, the
    /// metric set.
    pub fn unitless() -> Header {
        Header::of(DrawingUnits::of(Units::Unitless))
    }

    /// The other variable of this name (any case), if the header keeps
    /// one.
    pub fn other(&self, name: &str) -> Option<&HeaderVar> {
        self.others
            .iter()
            .find(|v| v.name.eq_ignore_ascii_case(name))
    }

    /// Takes a variable as a file has it: a field when it is one MitCad
    /// keeps and its value reads, otherwise kept as it is. `$HANDSEED`,
    /// `$CLAYER`, `$TEXTSTYLE` and `$DIMSTYLE` are the caller's.
    pub fn read_var(&mut self, name: &str, groups: &[RawGroup]) {
        let name = name.trim().to_ascii_uppercase();
        if !self.take_field(&name, groups) {
            self.others.push(HeaderVar {
                name,
                groups: groups.to_vec(),
            });
        }
    }

    /// Sets a field from a variable's groups; false when the variable is
    /// not a field or its value does not read.
    fn take_field(&mut self, name: &str, groups: &[RawGroup]) -> bool {
        // The model space's current UCS (mitcad#4902).
        if UCS_HEADER_VARS.contains(&name) {
            return self.ucs.read_header_var(name, groups);
        }
        let text = |code: i32| groups.iter().find(|g| g.0 == code).map(|g| g.1.trim());
        let int = |code: i32| text(code).and_then(|t| t.parse::<i64>().ok());
        let real = |code: i32| {
            text(code)
                .and_then(|t| t.parse::<f64>().ok())
                .filter(|v| v.is_finite())
        };
        let flag = |code: i32| int(code).map(|v| v != 0);
        let byte = |code: i32| int(code).and_then(|v| u8::try_from(v).ok());
        let u = &mut self.units;
        match name {
            "$INSUNITS" => {
                let Some(unit) = int(70)
                    .and_then(|c| i32::try_from(c).ok())
                    .and_then(Units::from_code)
                else {
                    return false;
                };
                u.unit = unit;
            }
            "$LUNITS" => match int(70).and_then(LengthFormat::from_code) {
                Some(f) => u.length_format = f,
                None => return false,
            },
            "$LUPREC" => match byte(70).filter(|p| *p <= 8) {
                Some(p) => u.length_precision = p,
                None => return false,
            },
            "$AUNITS" => match int(70).and_then(AngleFormat::from_code) {
                Some(f) => u.angle_format = f,
                None => return false,
            },
            "$AUPREC" => match byte(70).filter(|p| *p <= 8) {
                Some(p) => u.angle_precision = p,
                None => return false,
            },
            "$ANGBASE" => match real(50) {
                Some(deg) => u.angle_base = deg.to_radians(),
                None => return false,
            },
            "$ANGDIR" => match flag(70) {
                Some(cw) => u.angle_clockwise = cw,
                None => return false,
            },
            "$MEASUREMENT" => match int(70) {
                Some(0) => self.measurement = Measurement::Imperial,
                Some(1) => self.measurement = Measurement::Metric,
                _ => return false,
            },
            "$LTSCALE" => match real(40).filter(|s| *s > 0.0) {
                Some(s) => self.ltscale = s,
                None => return false,
            },
            "$PSLTSCALE" => match flag(70) {
                Some(f) => self.psltscale = f,
                None => return false,
            },
            "$MSLTSCALE" => match flag(70) {
                Some(f) => self.msltscale = f,
                None => return false,
            },
            "$CELTSCALE" => match real(40).filter(|s| *s > 0.0) {
                Some(s) => self.celtscale = s,
                None => return false,
            },
            "$CANNOSCALE" => match text(2) {
                Some(t) => self.cannoscale = t.to_string(),
                None => return false,
            },
            "$PDMODE" => match int(70).and_then(|v| i32::try_from(v).ok()) {
                Some(m) => self.pdmode = m,
                None => return false,
            },
            "$PDSIZE" => match real(40) {
                Some(s) => self.pdsize = s,
                None => return false,
            },
            "$LWDISPLAY" => match flag(290).or_else(|| flag(70)) {
                Some(f) => self.lwdisplay = f,
                None => return false,
            },
            _ => return false,
        }
        true
    }

    /// The header as a DXF `HEADER` section's variables, in order: the
    /// fields MitCad keeps (but one also kept as a file had it), then the
    /// others as they were read. Numbers are written as Rust writes them,
    /// which reads back to the same value.
    pub fn to_dxf(&self) -> Vec<HeaderVar> {
        let u = &self.units;
        let var = |name: &str, code: i32, value: String| HeaderVar {
            name: name.to_string(),
            groups: vec![RawGroup(code, value)],
        };
        let flag = |v: bool| if v { "1" } else { "0" }.to_string();
        let fields = [
            var("$INSUNITS", 70, u.unit.code().to_string()),
            var("$LUNITS", 70, u.length_format.code().to_string()),
            var("$LUPREC", 70, u.length_precision.to_string()),
            var("$AUNITS", 70, u.angle_format.code().to_string()),
            var("$AUPREC", 70, u.angle_precision.to_string()),
            var("$ANGBASE", 50, u.angle_base.to_degrees().to_string()),
            var("$ANGDIR", 70, flag(u.angle_clockwise)),
            var(
                "$MEASUREMENT",
                70,
                match self.measurement {
                    Measurement::Imperial => "0",
                    Measurement::Metric => "1",
                }
                .to_string(),
            ),
            var("$LTSCALE", 40, self.ltscale.to_string()),
            var("$PSLTSCALE", 70, flag(self.psltscale)),
            var("$MSLTSCALE", 70, flag(self.msltscale)),
            var("$CELTSCALE", 40, self.celtscale.to_string()),
            var("$CANNOSCALE", 2, self.cannoscale.clone()),
            var("$PDMODE", 70, self.pdmode.to_string()),
            var("$PDSIZE", 40, self.pdsize.to_string()),
            var("$LWDISPLAY", 290, flag(self.lwdisplay)),
        ];
        let mut out: Vec<HeaderVar> = fields
            .into_iter()
            .filter(|f| self.other(&f.name).is_none())
            .collect();
        // The model space's current UCS (mitcad#4902).
        out.extend(self.ucs.header_vars(|name| self.other(name).is_some()));
        out.extend(self.others.iter().cloned());
        out
    }

    /// How much longer than its pattern a line type's dashes are drawn:
    /// `$LTSCALE` times the entity's own scale; in a model space viewport
    /// with `$PSLTSCALE` divided by the viewport's scale (paper length per
    /// model length, both in millimetres), so that its dashes have their
    /// paper length; in the model space with `$MSLTSCALE` times the
    /// annotation scale's factor (`1:50` is 50).
    pub fn dash_scale(&self, entity_scale: f64, viewport_scale: Option<f64>) -> f64 {
        self.dash_scale_with(entity_scale, viewport_scale, self.annotation_factor())
    }

    /// [`Header::dash_scale`] with the annotation scale's factor given:
    /// the drawing's scale list's (mitcad#4901,
    /// `Drafting::annotation_factor`), which reads a feet-and-inches
    /// scale's name too.
    pub fn dash_scale_with(
        &self,
        entity_scale: f64,
        viewport_scale: Option<f64>,
        annotation_factor: f64,
    ) -> f64 {
        let mut scale = self.ltscale * entity_scale;
        match viewport_scale {
            Some(vs) if self.psltscale && vs.is_finite() && vs > 0.0 => {
                scale /= vs;
            }
            Some(_) => {}
            None => {
                if self.msltscale && annotation_factor.is_finite() && annotation_factor > 0.0 {
                    scale *= annotation_factor;
                }
            }
        }
        scale
    }

    /// The factor of the annotation scale `$CANNOSCALE`: `1:50` is 50,
    /// `2:1` is 0.5, a name it cannot read 1.
    pub fn annotation_factor(&self) -> f64 {
        let Some((paper, drawing)) = self.cannoscale.split_once(':') else {
            return 1.0;
        };
        match (
            paper.trim().parse::<f64>().ok(),
            drawing.trim().parse::<f64>().ok(),
        ) {
            (Some(p), Some(d)) if p > 0.0 && d > 0.0 && p.is_finite() && d.is_finite() => d / p,
            _ => 1.0,
        }
    }

    /// The size of a point's figure in the drawing's unit, in a view of
    /// this height (`$PDSIZE`: positive, as it is; 0, 5 % of the height;
    /// negative, that percentage of it).
    pub fn point_size(&self, view_height: f64) -> f64 {
        if self.pdsize > 0.0 {
            self.pdsize
        } else if self.pdsize < 0.0 {
            -self.pdsize / 100.0 * view_height
        } else {
            0.05 * view_height
        }
    }
}

#[cfg(test)]
mod tests;
