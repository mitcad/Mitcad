// SPDX-License-Identifier: MIT
use std::collections::HashMap;
use std::f64::consts::TAU;
use std::ops::{Add, Mul, Neg, Sub};

use crate::math::Affine;
use crate::units::Units;

/// A point or a vector in the drawing plane.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Point2 {
    pub x: f64,
    pub y: f64,
}

impl Point2 {
    pub const fn new(x: f64, y: f64) -> Self {
        Self { x, y }
    }

    pub fn length(self) -> f64 {
        self.x.hypot(self.y)
    }

    pub fn dot(self, other: Self) -> f64 {
        self.x * other.x + self.y * other.y
    }

    /// z component of the cross product.
    pub fn cross(self, other: Self) -> f64 {
        self.x * other.y - self.y * other.x
    }

    /// The vector rotated 90 degrees counter-clockwise.
    pub fn perp(self) -> Self {
        Self::new(-self.y, self.x)
    }

    /// Angle of the vector from the x axis, in (-pi, pi].
    pub fn angle(self) -> f64 {
        self.y.atan2(self.x)
    }

    pub fn distance(self, other: Self) -> f64 {
        (other - self).length()
    }

    /// Unit vector at `angle` radians from the x axis.
    pub fn polar(angle: f64) -> Self {
        Self::new(angle.cos(), angle.sin())
    }
}

impl Add for Point2 {
    type Output = Self;
    fn add(self, other: Self) -> Self {
        Self::new(self.x + other.x, self.y + other.y)
    }
}

impl Sub for Point2 {
    type Output = Self;
    fn sub(self, other: Self) -> Self {
        Self::new(self.x - other.x, self.y - other.y)
    }
}

impl Mul<f64> for Point2 {
    type Output = Self;
    fn mul(self, factor: f64) -> Self {
        Self::new(self.x * factor, self.y * factor)
    }
}

impl Neg for Point2 {
    type Output = Self;
    fn neg(self) -> Self {
        Self::new(-self.x, -self.y)
    }
}

/// A NURBS curve, or a curve given only by points it passes through.
///
/// A spline has control points and knots (`control_points.len() + degree + 1`
/// knots), or only fit points when the file did not store the control
/// polygon; the sketch then interpolates the fit points.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Spline {
    pub degree: u32,
    pub control_points: Vec<Point2>,
    pub knots: Vec<f64>,
    /// One weight per control point; empty for a non-rational spline.
    pub weights: Vec<f64>,
    pub fit_points: Vec<Point2>,
    /// The curve closes on itself (DXF flag 1).
    pub closed: bool,
    /// Periodic knot vector (DXF flag 2).
    pub periodic: bool,
}

impl Spline {
    pub fn is_rational(&self) -> bool {
        self.weights.iter().any(|&w| w != 1.0)
    }

    /// Weight of control point `i` (1 when non-rational).
    pub fn weight(&self, i: usize) -> f64 {
        self.weights.get(i).copied().unwrap_or(1.0)
    }

    /// Parameter range of a spline with control points.
    pub fn domain(&self) -> Option<(f64, f64)> {
        let p = self.degree as usize;
        let n = self.control_points.len();
        if n == 0 || self.knots.len() != n + p + 1 {
            return None;
        }
        Some((self.knots[p], self.knots[n]))
    }

    /// Point at parameter `t` (de Boor's algorithm, rational when weighted).
    /// `None` when the spline has no valid control polygon.
    pub fn point_at(&self, t: f64) -> Option<Point2> {
        let p = self.degree as usize;
        let n = self.control_points.len();
        let (start, end) = self.domain()?;
        let t = t.clamp(start, end);
        // Knot span k with knots[k] <= t < knots[k + 1], within [p, n - 1].
        let mut k = p;
        while k + 1 < n && self.knots[k + 1] <= t {
            k += 1;
        }
        // Homogeneous coordinates (w x, w y, w).
        let mut d: Vec<[f64; 3]> = (0..=p)
            .map(|j| {
                let i = j + k - p;
                let w = self.weight(i);
                let c = self.control_points[i];
                [c.x * w, c.y * w, w]
            })
            .collect();
        for r in 1..=p {
            for j in (r..=p).rev() {
                let i = j + k - p;
                let denominator = self.knots[i + p + 1 - r] - self.knots[i];
                let alpha = if denominator == 0.0 {
                    0.0
                } else {
                    (t - self.knots[i]) / denominator
                };
                let previous = d[j - 1];
                for (value, before) in d[j].iter_mut().zip(previous) {
                    *value = (1.0 - alpha) * before + alpha * *value;
                }
            }
        }
        let [x, y, w] = d[p];
        if w == 0.0 {
            return None;
        }
        Some(Point2::new(x / w, y / w))
    }
}

/// Single-line (`TEXT`) or multi-line (`MTEXT`) text, as plain text.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Text {
    /// Insertion point.
    pub position: Point2,
    pub height: f64,
    /// Direction of the baseline, radians from the x axis.
    pub rotation: f64,
    /// The text without formatting codes; lines separated by `\n`.
    pub content: String,
    /// Its letters (mitcad#5247): regular, bold, italic or both; written
    /// in a text style of that face ([`crate::TextStyle::of_text`]).
    pub face: TextFace,
}

/// A text's letters (mitcad#5247): regular, bold, italic or both. Bold
/// letters are wider than regular ones; an italic letter is as wide as its
/// upright one.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Hash)]
pub struct TextFace {
    pub bold: bool,
    pub italic: bool,
}

impl TextFace {
    /// Whether it is the regular face.
    pub fn is_regular(self) -> bool {
        self == Self::default()
    }
}

/// Neutral 2D geometry of one entity. Angles are radians, counter-clockwise.
#[derive(Debug, Clone, PartialEq)]
pub enum Geometry {
    Point(Point2),
    Line {
        start: Point2,
        end: Point2,
    },
    /// Counter-clockwise from `start_angle` to `end_angle`, with
    /// `start_angle` in [0, 2pi) and `end_angle` in (`start_angle`,
    /// `start_angle` + 2pi].
    Arc {
        center: Point2,
        radius: f64,
        start_angle: f64,
        end_angle: f64,
    },
    Circle {
        center: Point2,
        radius: f64,
    },
    /// Ellipse or elliptical arc: the point at parameter t is
    /// `center + major_axis * cos(t) + minor_axis * sin(t)`, where the minor
    /// axis is `major_axis.perp() * ratio`. The parameters run
    /// counter-clockwise like arc angles; a full ellipse runs from 0 to 2pi.
    Ellipse {
        center: Point2,
        /// From the centre to the end of the major axis.
        major_axis: Point2,
        /// Minor to major axis length, in (0, 1].
        ratio: f64,
        start_param: f64,
        end_param: f64,
    },
    Spline(Spline),
    Text(Text),
}

impl Geometry {
    /// An arc with normalised angles (see [`Geometry::Arc`]).
    pub fn arc(center: Point2, radius: f64, start_angle: f64, end_angle: f64) -> Self {
        let (start_angle, end_angle) = normalize_range(start_angle, end_angle);
        Self::Arc {
            center,
            radius,
            start_angle,
            end_angle,
        }
    }

    /// Points whose bounding box is the geometry's (closely sampled for
    /// arcs, ellipses and splines; a text's insertion point and height).
    pub fn extent_points(&self) -> Vec<Point2> {
        const SAMPLES: usize = 64;
        let sample = |from: f64, to: f64, at: &dyn Fn(f64) -> Option<Point2>| -> Vec<Point2> {
            (0..=SAMPLES)
                .filter_map(|i| at(from + (to - from) * i as f64 / SAMPLES as f64))
                .collect()
        };
        match self {
            Self::Point(p) => vec![*p],
            Self::Line { start, end } => vec![*start, *end],
            Self::Arc {
                center,
                radius,
                start_angle,
                end_angle,
            } => sample(*start_angle, *end_angle, &|a| {
                Some(*center + Point2::polar(a) * *radius)
            }),
            Self::Circle { center, radius } => vec![
                *center - Point2::new(*radius, *radius),
                *center + Point2::new(*radius, *radius),
            ],
            Self::Ellipse {
                center,
                major_axis,
                ratio,
                start_param,
                end_param,
            } => {
                let minor = major_axis.perp() * *ratio;
                sample(*start_param, *end_param, &|t| {
                    Some(*center + *major_axis * t.cos() + minor * t.sin())
                })
            }
            Self::Spline(spline) => match spline.domain() {
                Some((from, to)) => sample(from, to, &|t| spline.point_at(t)),
                None => spline.fit_points.clone(),
            },
            Self::Text(text) => vec![
                text.position,
                text.position + Point2::polar(text.rotation).perp() * text.height,
            ],
        }
    }

    /// True for an ellipse that is a whole closed curve.
    pub fn is_full_ellipse(&self) -> bool {
        matches!(self, Self::Ellipse { start_param, end_param, .. }
            if (end_param - start_param - TAU).abs() < 1e-12)
    }

    /// The geometry mapped by an affine transform: circles and arcs become
    /// ellipses under a non-uniform scale, and mirroring keeps arcs
    /// counter-clockwise.
    pub fn transformed(&self, transform: &Affine) -> Self {
        transform.apply_geometry(self)
    }
}

/// Normalises an angle range to start in [0, 2pi) and end in (start, start + 2pi].
pub(crate) fn normalize_range(start: f64, end: f64) -> (f64, f64) {
    let mut start_n = start.rem_euclid(TAU);
    if start_n > TAU - 1e-12 {
        // A start a rounding error below zero (or 2pi) is 0, not 2pi.
        start_n = 0.0;
    }
    let mut sweep = (end - start).rem_euclid(TAU);
    if sweep <= 1e-12 {
        // Equal angles mean a full turn, as in DXF arcs and ellipses.
        sweep = TAU;
    }
    (start_n, start_n + sweep)
}

/// A drawing entity with its layer.
#[derive(Debug, Clone, PartialEq)]
pub struct Entity {
    pub layer: String,
    pub geometry: Geometry,
    /// Its own linetype scale (group 48 of an R2000 file, mitcad#6007):
    /// its line type's dashes and gaps that many times as long; None: 1,
    /// written as before.
    pub linetype_scale: Option<f64>,
}

impl Entity {
    pub fn new(layer: impl Into<String>, geometry: Geometry) -> Self {
        Self {
            layer: layer.into(),
            geometry,
            linetype_scale: None,
        }
    }
}

/// A layer of the drawing (`LAYER` table entry).
#[derive(Debug, Clone, PartialEq)]
pub struct Layer {
    pub name: String,
    /// DXF colour index 1-255 (7 is white/black).
    pub color: i16,
    /// False when the layer is off (negative colour in the file).
    pub visible: bool,
    pub frozen: bool,
    pub linetype: String,
    /// Its lines' weight, hundredths of a millimetre (group 370 of an
    /// R2000 file: 13, 18, 35, 50, 70, …); None: the default (-3).
    pub lineweight: Option<i16>,
}

impl Layer {
    pub fn new(name: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            color: 7,
            visible: true,
            frozen: false,
            linetype: "CONTINUOUS".into(),
            lineweight: None,
        }
    }
}

/// A line type of the drawing (`LTYPE` table entry) other than the
/// standard ones (`ByBlock`, `ByLayer`, `Continuous`): its dashes in
/// drawing units, a dash positive, a gap negative, a dot 0.
#[derive(Debug, Clone, PartialEq)]
pub struct Linetype {
    pub name: String,
    pub description: String,
    pub elements: Vec<f64>,
}

impl Linetype {
    /// A line type of dashes and gaps in turn (both positive lengths, the
    /// first a dash), as a writer's pen gives them.
    pub fn of_dashes(
        name: impl Into<String>,
        description: impl Into<String>,
        dashes: &[f64],
    ) -> Self {
        Self {
            name: name.into(),
            description: description.into(),
            elements: dashes
                .iter()
                .enumerate()
                .map(|(i, d)| if i % 2 == 0 { d.abs() } else { -d.abs() })
                .collect(),
        }
    }

    /// The length of its pattern once through.
    pub fn length(&self) -> f64 {
        self.elements.iter().map(|e| e.abs()).sum()
    }
}

/// The 2D content of a DXF file: model space entities with block references
/// expanded.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Drawing {
    /// `$ACADVER` of a read file (`AC1009` = R12, `AC1015` = R2000, ...).
    pub version: Option<String>,
    pub units: Units,
    pub layers: Vec<Layer>,
    pub entities: Vec<Entity>,
    /// Things the reader skipped or approximated, for an import report.
    pub warnings: Vec<String>,
    /// Its own line types, which its layers name (mitcad#1546: a
    /// drawing's dashed, long dash dotted and long dash double dotted
    /// pens); the standard ones are always written.
    pub linetypes: Vec<Linetype>,
}

impl Drawing {
    pub fn new(units: Units) -> Self {
        Self {
            units,
            ..Self::default()
        }
    }

    pub fn push(&mut self, layer: impl Into<String>, geometry: Geometry) {
        self.entities.push(Entity::new(layer, geometry));
    }

    /// An entity with its own linetype scale (mitcad#6007); a scale of 1
    /// pushes it as [`Drawing::push`] does.
    pub fn push_scaled(&mut self, layer: impl Into<String>, geometry: Geometry, scale: f64) {
        let mut entity = Entity::new(layer, geometry);
        if scale != 1.0 {
            entity.linetype_scale = Some(scale);
        }
        self.entities.push(entity);
    }

    pub fn layer(&self, name: &str) -> Option<&Layer> {
        self.layers.iter().find(|layer| layer.name == name)
    }

    /// The lower left and upper right corners of the entities (in drawing
    /// units); `None` without entities.
    pub fn bounds(&self) -> Option<(Point2, Point2)> {
        bounds_of(self.entities.iter())
    }

    /// [`Drawing::bounds`] of the entities on `layer`, without copying
    /// them (mitcad#926: the Insert DXF dialog asks it per layer).
    pub fn layer_bounds(&self, layer: &str) -> Option<(Point2, Point2)> {
        bounds_of(self.entities.iter().filter(|entity| entity.layer == layer))
    }

    /// The layers that hold entities, in the order of the layer table (then
    /// of first use), with how many entities each holds.
    pub fn used_layers(&self) -> Vec<(String, usize)> {
        let mut used: Vec<(String, usize)> = Vec::new();
        // Where each name is in `used`: a drawing may hold a million
        // entities on many layers (mitcad#926).
        let mut index: HashMap<&str, usize> = HashMap::new();
        for entity in &self.entities {
            match index.get(entity.layer.as_str()) {
                Some(&i) => used[i].1 += 1,
                None => {
                    index.insert(&entity.layer, used.len());
                    used.push((entity.layer.clone(), 1));
                }
            }
        }
        let position = |name: &str| {
            self.layers
                .iter()
                .position(|layer| layer.name == name)
                .unwrap_or(usize::MAX)
        };
        // Stable: layers missing from the table keep their order at the end.
        used.sort_by_key(|(name, _)| position(name));
        used
    }

    /// A copy with only the entities on the given layers.
    pub fn on_layers(&self, layers: &[String]) -> Self {
        Self {
            entities: self
                .entities
                .iter()
                .filter(|entity| layers.contains(&entity.layer))
                .cloned()
                .collect(),
            ..self.without_entities()
        }
    }

    /// A copy per layer of `layers`, in their order, each with only the
    /// entities on that layer (mitcad#5748: Insert DXF's one sketch per
    /// layer). One pass over the entities, however many layers: a drawing
    /// may hold a million entities on many layers (mitcad#926). A layer
    /// named twice gets its entities in its first copy only.
    pub fn on_each_layer(&self, layers: &[String]) -> Vec<Self> {
        let mut index: HashMap<&str, usize> = HashMap::new();
        for (i, layer) in layers.iter().enumerate() {
            index.entry(layer.as_str()).or_insert(i);
        }
        let mut parts: Vec<Self> = layers.iter().map(|_| self.without_entities()).collect();
        for entity in &self.entities {
            if let Some(&i) = index.get(entity.layer.as_str()) {
                parts[i].entities.push(entity.clone());
            }
        }
        parts
    }

    /// A copy with every entity mapped by `transform`.
    pub fn transformed(&self, transform: &Affine) -> Self {
        // Line types' dashes are lengths of the drawing: scaled with it
        // (by the transform's mean scale), as the entities are.
        let scale = transform.determinant().abs().sqrt();
        let linetypes = self
            .linetypes
            .iter()
            .map(|l| Linetype {
                elements: l.elements.iter().map(|e| e * scale).collect(),
                ..l.clone()
            })
            .collect();
        Self {
            entities: self
                .entities
                .iter()
                .map(|entity| {
                    Entity::new(entity.layer.clone(), entity.geometry.transformed(transform))
                })
                .collect(),
            linetypes,
            ..self.without_entities()
        }
    }

    /// A copy without the entities: the copies above make their own, so
    /// the drawing's are not copied first (mitcad#926).
    fn without_entities(&self) -> Self {
        Self {
            version: self.version.clone(),
            units: self.units,
            layers: self.layers.clone(),
            entities: Vec::new(),
            warnings: self.warnings.clone(),
            linetypes: self.linetypes.clone(),
        }
    }

    /// A copy in millimetres. A unitless drawing is taken to be in
    /// `unitless_as` (millimetres when that is unitless too).
    pub fn to_millimeters(&self, unitless_as: Units) -> Self {
        let factor = self
            .units
            .millimeters()
            .or_else(|| unitless_as.millimeters())
            .unwrap_or(1.0);
        let mut drawing = if factor == 1.0 {
            self.clone()
        } else {
            self.transformed(&Affine::scale(factor, factor))
        };
        drawing.units = Units::Millimeters;
        drawing
    }
}

/// The lower left and upper right corners of `entities`; `None` without
/// any.
fn bounds_of<'a>(entities: impl Iterator<Item = &'a Entity>) -> Option<(Point2, Point2)> {
    let mut points = entities
        .flat_map(|entity| entity.geometry.extent_points())
        .filter(|p| p.x.is_finite() && p.y.is_finite());
    let first = points.next()?;
    Some(points.fold((first, first), |(lo, hi), p| {
        (
            Point2::new(lo.x.min(p.x), lo.y.min(p.y)),
            Point2::new(hi.x.max(p.x), hi.y.max(p.y)),
        )
    }))
}

#[cfg(test)]
mod on_each_layer_5748_tests {
    use super::{Drawing, Geometry, Point2, Units};

    #[test]
    fn each_layer_gets_its_own_entities_in_one_copy() {
        let mut drawing = Drawing::new(Units::Millimeters);
        drawing.warnings.push("one skipped".to_owned());
        let point = |x: f64| Geometry::Point(Point2::new(x, 0.0));
        drawing.push("Outline", point(1.0));
        drawing.push("Holes", point(2.0));
        drawing.push("Outline", point(3.0));
        drawing.push("Notes", point(4.0));
        let layers = ["Notes", "Outline", "Notes"].map(str::to_owned);
        let parts = drawing.on_each_layer(&layers);
        assert_eq!(parts.len(), 3);
        let xs = |d: &Drawing| -> Vec<f64> {
            d.entities
                .iter()
                .map(|e| match e.geometry {
                    Geometry::Point(p) => p.x,
                    _ => f64::NAN,
                })
                .collect()
        };
        assert_eq!(xs(&parts[0]), [4.0]);
        assert_eq!(xs(&parts[1]), [1.0, 3.0]);
        // Named twice: the first copy has them.
        assert!(parts[2].entities.is_empty());
        // The unit and the reader's warnings stay with every copy.
        assert!(parts.iter().all(|p| p.units == Units::Millimeters));
        assert_eq!(parts[1].warnings, ["one skipped"]);
    }
}
