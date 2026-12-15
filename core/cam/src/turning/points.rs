// SPDX-License-Identifier: MIT
//! A turning profile from a table of points (as lathe CAM programs give
//! "coordinate" geometry): each row a point in the part's coordinates (X a
//! radius here, Z from the work zero), the profile running through them in
//! order with straight lines, and a radius or a chamfer at a row's corner.
//!
//! A row may leave out one coordinate and give the angle of the line from
//! the row before instead (degrees from +Z, counterclockwise with X up:
//! 180 runs along the axis towards the chuck, 90 straight out, 270 straight
//! in); the missing coordinate is where that line reaches the one given.
//! The first row gives both.

use serde::{Deserialize, Serialize};

use super::profile::PV;

/// A row of the table.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct ProfilePoint {
    /// The radius (X); none: from the angle and Z.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub x: Option<f64>,
    /// Z; none: from the angle and X.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub z: Option<f64>,
    /// The line's angle from the row before (degrees), when a coordinate is
    /// left out; unused when both are given.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub angle: Option<f64>,
    /// A radius or a chamfer at this row's corner (not the first or last).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub corner: Option<Corner>,
}

/// A corner of the profile.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", content = "size", rename_all = "snake_case")]
pub enum Corner {
    /// Rounded: the arc tangent to both lines.
    Radius(f64),
    /// Cut off: the same distance back along both lines.
    Chamfer(f64),
}

/// How far (degrees) an angle given with both coordinates may be off the
/// line they make: the rounding of a typed angle.
const ANGLE_TOLERANCE: f64 = 0.01;

/// The rows' points, the missing coordinates worked out from the angles.
pub fn resolve_points(points: &[ProfilePoint]) -> Result<Vec<[f64; 2]>, String> {
    let mut out: Vec<[f64; 2]> = Vec::with_capacity(points.len());
    for (i, p) in points.iter().enumerate() {
        let row = i + 1;
        let at = match (p.x, p.z, out.last()) {
            // Both given: an angle given too must be the line's, never
            // one of the two guessed (mitcad#2766).
            (Some(x), Some(z), Some(&[x0, z0])) => {
                if let Some(angle) = p.angle {
                    let line = (x - x0).atan2(z - z0).to_degrees();
                    let off = (line - angle).rem_euclid(360.0);
                    if off.min(360.0 - off) > ANGLE_TOLERANCE {
                        return Err(format!(
                            "Point {row}: the angle given is not the angle of the line from the point before: leave X, Z or the angle empty."
                        ));
                    }
                }
                [x, z]
            }
            (Some(x), Some(z), _) => [x, z],
            (_, _, None) => {
                return Err("The first point needs both X and Z.".to_owned());
            }
            (x, z, Some(&[x0, z0])) => {
                let Some(angle) = p.angle else {
                    return Err(format!(
                        "Point {row} needs X and Z, or one of them and the angle of the line to it."
                    ));
                };
                let a = angle.to_radians();
                let (dx, dz) = (a.sin(), a.cos());
                let t = match (x, z) {
                    (Some(x), None) if dx.abs() > 1e-9 => (x - x0) / dx,
                    (None, Some(z)) if dz.abs() > 1e-9 => (z - z0) / dz,
                    (Some(_), None) | (None, Some(_)) => {
                        return Err(format!(
                            "Point {row}: a line at {angle} degrees never reaches the coordinate given."
                        ));
                    }
                    _ => {
                        return Err(format!("Point {row} needs X or Z with its angle."));
                    }
                };
                if t <= 1e-9 {
                    return Err(format!(
                        "Point {row}: a line at {angle} degrees runs away from the coordinate given."
                    ));
                }
                [x0 + t * dx, z0 + t * dz]
            }
        };
        if !(at[0].is_finite() && at[1].is_finite()) {
            return Err(format!("Point {row} must be numbers."));
        }
        if at[0] < -1e-9 {
            return Err(format!("Point {row}: X must not be below the axis."));
        }
        if let Some(&prev) = out.last()
            && (prev[0] - at[0]).hypot(prev[1] - at[1]) < 1e-6
        {
            return Err(format!("Point {row} is the same as the point before it."));
        }
        out.push(at);
    }
    if out.len() < 2 {
        return Err("A points profile needs two points at least.".to_owned());
    }
    // A corner joins two lines: the first and last points have one only.
    for i in [0, out.len() - 1] {
        if points[i].corner.is_some() {
            return Err(format!(
                "Point {}: the first and last points have no corner to round or cut off.",
                i + 1
            ));
        }
    }
    Ok(out)
}

/// The profile through the rows' points (`x` radii), with its corners.
pub fn points_chain(points: &[ProfilePoint]) -> Result<Vec<PV>, String> {
    let at = resolve_points(points)?;
    let n = at.len();
    let mut out = vec![PV::new(at[0][0], at[0][1])];
    for i in 1..n {
        let p = at[i];
        let corner = points[i].corner.filter(|_| i + 1 < n);
        let Some(corner) = corner else {
            out.push(PV::new(p[0], p[1]));
            continue;
        };
        let (a, b) = (at[i - 1], at[i + 1]);
        // The two lines' unit directions, in (x, z).
        let unit = |from: [f64; 2], to: [f64; 2]| {
            let (dx, dz) = (to[0] - from[0], to[1] - from[1]);
            let l = dx.hypot(dz);
            ([dx / l, dz / l], l)
        };
        let (u, la) = unit(a, p);
        let (v, lb) = unit(p, b);
        // The turn from the line in to the line out, counterclockwise in
        // (z, x) positive.
        let cross = u[1] * v[0] - u[0] * v[1];
        let dot = u[0] * v[0] + u[1] * v[1];
        let turn = cross.atan2(dot);
        if turn.abs() < 1e-9 {
            // No corner on a straight run.
            out.push(PV::new(p[0], p[1]));
            continue;
        }
        let round = matches!(corner, Corner::Radius(_));
        let (back, bulge, size) = match corner {
            Corner::Radius(r) => (r * (turn.abs() / 2.0).tan(), (turn / 4.0).tan(), r),
            Corner::Chamfer(c) => (c, 0.0, c),
        };
        // A radius or a chamfer refused in whole messages of their own
        // (mitcad#4798).
        if size.is_nan() || size <= 0.0 {
            let n = i + 1;
            return Err(if round {
                format!("Point {n}: the corner's radius must be more than zero.")
            } else {
                format!("Point {n}: the corner's chamfer must be more than zero.")
            });
        }
        // The previous corner may have used part of the line in already.
        let before = out.last().map_or(la, |q| (q.x - p[0]).hypot(q.z - p[1]));
        if back > before + 1e-9 || back > lb + 1e-9 {
            let n = i + 1;
            return Err(if round {
                format!("Point {n}: the corner's radius ({size}) does not fit on its lines.")
            } else {
                format!("Point {n}: the corner's chamfer ({size}) does not fit on its lines.")
            });
        }
        let start = PV::arc(p[0] - u[0] * back, p[1] - u[1] * back, bulge);
        out.push(start);
        out.push(PV::new(p[0] + v[0] * back, p[1] + v[1] * back));
    }
    Ok(out)
}

#[cfg(test)]
mod points_tests {
    use super::*;

    fn pt(x: f64, z: f64) -> ProfilePoint {
        ProfilePoint {
            x: Some(x),
            z: Some(z),
            ..ProfilePoint::default()
        }
    }

    fn near(a: f64, b: f64) -> bool {
        (a - b).abs() < 1e-9
    }

    #[test]
    fn rows_give_points_and_angles_fill_in_a_coordinate() {
        // A 20 mm radius along to -30, then out at 135 degrees (a 45
        // degree taper outwards towards the chuck) to the radius 25, then
        // along to -50.
        let rows = [
            pt(20.0, 0.0),
            pt(20.0, -30.0),
            ProfilePoint {
                x: Some(25.0),
                angle: Some(135.0),
                ..ProfilePoint::default()
            },
            ProfilePoint {
                z: Some(-50.0),
                angle: Some(180.0),
                ..ProfilePoint::default()
            },
        ];
        let at = resolve_points(&rows).unwrap();
        assert!(near(at[2][0], 25.0) && near(at[2][1], -35.0), "{at:?}");
        assert!(near(at[3][0], 25.0) && near(at[3][1], -50.0), "{at:?}");
        let chain = points_chain(&rows).unwrap();
        assert_eq!(chain.len(), 4);
        assert!(chain.iter().all(|v| v.bulge == 0.0));
    }

    #[test]
    fn corners_become_arcs_and_chamfers() {
        // A shoulder: 10 along to -20, up to 15, along to -40; a radius 2 in
        // the inner corner, a chamfer 1 on the outer one.
        let mut rows = [
            pt(10.0, 0.0),
            pt(10.0, -20.0),
            pt(15.0, -20.0),
            pt(15.0, -40.0),
        ];
        rows[1].corner = Some(Corner::Radius(2.0));
        rows[2].corner = Some(Corner::Chamfer(1.0));
        let chain = points_chain(&rows).unwrap();
        // 10,0 / arc from 10,-18 to 12,-20 / 14,-20 / 15,-21 / 15,-40.
        let xz: Vec<(f64, f64)> = chain.iter().map(|v| (v.x, v.z)).collect();
        assert_eq!(chain.len(), 6, "{xz:?}");
        assert!(near(chain[1].x, 10.0) && near(chain[1].z, -18.0), "{xz:?}");
        assert!(near(chain[2].x, 12.0) && near(chain[2].z, -20.0), "{xz:?}");
        // A quarter arc: running towards the chuck and turning out (X up)
        // turns clockwise with Z to the right: a negative bulge.
        assert!(near(
            chain[1].bulge,
            -(std::f64::consts::FRAC_PI_2 / 4.0).tan()
        ));
        assert!(near(chain[3].x, 14.0) && near(chain[3].z, -20.0), "{xz:?}");
        assert!(near(chain[4].x, 15.0) && near(chain[4].z, -21.0), "{xz:?}");
        assert_eq!(chain[3].bulge, 0.0);
    }

    #[test]
    fn what_cannot_be_made_is_refused_in_words() {
        let err = |rows: &[ProfilePoint]| points_chain(rows).unwrap_err();
        assert_eq!(
            err(&[ProfilePoint {
                x: Some(1.0),
                ..ProfilePoint::default()
            }]),
            "The first point needs both X and Z."
        );
        assert_eq!(
            err(&[pt(1.0, 0.0)]),
            "A points profile needs two points at least."
        );
        assert_eq!(
            err(&[
                pt(10.0, 0.0),
                ProfilePoint {
                    x: Some(12.0),
                    ..ProfilePoint::default()
                }
            ]),
            "Point 2 needs X and Z, or one of them and the angle of the line to it."
        );
        assert_eq!(
            err(&[
                pt(10.0, 0.0),
                ProfilePoint {
                    x: Some(12.0),
                    angle: Some(180.0),
                    ..ProfilePoint::default()
                }
            ]),
            "Point 2: a line at 180 degrees never reaches the coordinate given."
        );
        assert_eq!(
            err(&[
                pt(10.0, 0.0),
                ProfilePoint {
                    z: Some(5.0),
                    angle: Some(180.0),
                    ..ProfilePoint::default()
                }
            ]),
            "Point 2: a line at 180 degrees runs away from the coordinate given."
        );
        let mut tight = [pt(10.0, 0.0), pt(10.0, -2.0), pt(15.0, -2.0)];
        tight[1].corner = Some(Corner::Radius(3.0));
        assert_eq!(
            err(&tight),
            "Point 2: the corner's radius (3) does not fit on its lines."
        );
        assert_eq!(
            err(&[pt(10.0, 0.0), pt(10.0, 0.0)]),
            "Point 2 is the same as the point before it."
        );
        // A corner at either end, and an angle that is not the line's,
        // are refused, not dropped or guessed (mitcad#2766).
        let mut ends = [pt(10.0, 0.0), pt(10.0, -5.0)];
        ends[1].corner = Some(Corner::Chamfer(1.0));
        assert_eq!(
            err(&ends),
            "Point 2: the first and last points have no corner to round or cut off."
        );
        let mut both = [pt(10.0, 0.0), pt(10.0, -5.0)];
        both[1].angle = Some(90.0);
        assert_eq!(
            err(&both),
            "Point 2: the angle given is not the angle of the line from the point before: leave X, Z or the angle empty."
        );
        // The line's own angle with both coordinates is accepted.
        both[1].angle = Some(180.0);
        assert_eq!(points_chain(&both).unwrap().len(), 2);
    }

    #[test]
    fn a_step_with_a_chamfer_and_an_outward_line_by_its_angle() {
        // The ticket's case: Ø36 from the face to -6, C1 at the step, out
        // to Ø40 at 90 degrees (Z from the angle), along to -10 at 180.
        let mut rows = [
            pt(18.0, 0.0),
            pt(18.0, -6.0),
            ProfilePoint {
                x: Some(20.0),
                angle: Some(90.0),
                ..ProfilePoint::default()
            },
            ProfilePoint {
                z: Some(-10.0),
                angle: Some(180.0),
                ..ProfilePoint::default()
            },
        ];
        rows[2].corner = Some(Corner::Chamfer(1.0));
        let at = resolve_points(&rows).unwrap();
        assert!(near(at[2][0], 20.0) && near(at[2][1], -6.0), "{at:?}");
        assert!(near(at[3][0], 20.0) && near(at[3][1], -10.0), "{at:?}");
        let chain = points_chain(&rows).unwrap();
        let xz: Vec<(f64, f64)> = chain.iter().map(|v| (v.x, v.z)).collect();
        // 18,0 / 18,-6 / 19,-6 / 20,-7 / 20,-10: the chamfer cuts the
        // outer corner 1 mm back along both lines.
        assert_eq!(chain.len(), 5, "{xz:?}");
        assert!(near(chain[2].x, 19.0) && near(chain[2].z, -6.0), "{xz:?}");
        assert!(near(chain[3].x, 20.0) && near(chain[3].z, -7.0), "{xz:?}");
        assert!(chain.iter().all(|v| v.bulge == 0.0));
    }
}
