// SPDX-License-Identifier: MIT
//! A section's lift, drag and moment by a trained model: a small network of
//! published numbers (`third_party/airfoil-model`, whose README names their
//! source), read here from the outline's shape values ([`crate::kulfan`]),
//! the angle of attack and the Reynolds number. Only the numbers are others'
//! work; the evaluation is written here.
//!
//! The model is asked twice, for the section as it is and turned upside
//! down, and the mean counts: so a symmetric section lifts nothing at 0°.
//! It answers for a smooth surface in calm air (an amplification exponent
//! of 9 before the flow turns turbulent by itself).
//!
//! It holds near the angles without stall. So its curves are kept from the
//! negative to the positive stall and go on past them as every other
//! source's ([`crate::polar`]).

use std::sync::OnceLock;

use crate::kulfan::{SIDE, Shape};
use crate::outline::Outline;
use crate::polar::{Curve, Point, Polar};

/// The Reynolds numbers between which the model was held against
/// measurements or is close to them; below them it is less sure.
pub const TRUSTED: (f64, f64) = (60_000.0, 10_000_000.0);
/// Below this confidence the model does not know outlines like this one.
/// Closed sections 2 to 50 % thick with up to 15 % camber have 0.4 and
/// more, an outline read backwards or with a kinked rear 0.2 and less.
pub const SOUND: f64 = 0.3;

/// The Reynolds numbers a curve is made for. Between them the lift is
/// within 0.005 and the drag within 1 % of the model's own above 100,000.
const REYNOLDS: [f64; 14] = [
    2.0e4, 3.0e4, 4.5e4, 6.0e4, 8.0e4, 1.1e5, 1.5e5, 2.0e5, 3.0e5, 5.0e5, 1.0e6, 2.0e6, 4.0e6,
    8.0e6,
];
/// The curve the slope of the attached flow is read from: at small Reynolds
/// numbers the lift near 0 does not follow a line.
const ATTACHED: usize = 12;
/// How far from the angle without lift that slope is read (degrees).
const ATTACHED_WITHIN: f64 = 4.0;
/// The angles asked: this many steps to both sides of 0°.
const STEPS: i32 = 50;
/// Their distance (degrees).
const STEP: f64 = 0.5;
/// The flow stalls where the next so many steps add less than [`GAIN`] to
/// the highest lift so far.
const AHEAD: usize = 6;
const GAIN: f64 = 0.02;
/// The angles (degrees) and the Reynolds number the confidence is read at.
const ASKED_AT: [f64; 4] = [0.0, 2.0, 4.0, 6.0];
const ASKED_REYNOLDS: f64 = 2.0e5;

const INPUTS: usize = 2 * SIDE + 9;
const WIDTH: usize = 128;
const OUTPUTS: usize = 4;
/// The inputs and outputs of each layer.
const LAYERS: [(usize, usize); 6] = [
    (INPUTS, WIDTH),
    (WIDTH, WIDTH),
    (WIDTH, WIDTH),
    (WIDTH, WIDTH),
    (WIDTH, WIDTH),
    (WIDTH, OUTPUTS),
];
/// The layers' numbers one after another, each layer's weights output by
/// output and then what it adds, as 32-bit numbers; the mean of the inputs
/// it was trained with and the inverse of their covariance as 64-bit ones.
/// Little-endian.
const NUMBERS: &[u8] = include_bytes!("../../../third_party/airfoil-model/weights.bin");
const _: () = assert!(NUMBERS.len() == 284_768);

/// What the model says at an angle and a Reynolds number.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Answer {
    /// From 0 to 1, how well it knows such a section in such a flow.
    pub confidence: f64,
    pub cl: f64,
    pub cd: f64,
    /// About the quarter chord, positive nose up.
    pub cm: f64,
}

struct Layer {
    outputs: usize,
    /// Input by input, the share of each output.
    weights: Vec<f64>,
    adds: Vec<f64>,
}

struct Network {
    layers: Vec<Layer>,
    mean: Vec<f64>,
    /// Row by row.
    spread: Vec<f64>,
}

/// Takes the next `count` 32-bit numbers off the front.
fn singles(rest: &mut &'static [u8], count: usize) -> Vec<f64> {
    let (own, after) = rest.split_at(4 * count);
    *rest = after;
    own.as_chunks::<4>()
        .0
        .iter()
        .map(|b| f64::from(f32::from_le_bytes(*b)))
        .collect()
}

/// Takes the next `count` 64-bit numbers off the front.
fn doubles(rest: &mut &'static [u8], count: usize) -> Vec<f64> {
    let (own, after) = rest.split_at(8 * count);
    *rest = after;
    own.as_chunks::<8>()
        .0
        .iter()
        .map(|b| f64::from_le_bytes(*b))
        .collect()
}

fn network() -> &'static Network {
    static NETWORK: OnceLock<Network> = OnceLock::new();
    NETWORK.get_or_init(|| {
        let mut rest = NUMBERS;
        let layers = LAYERS
            .iter()
            .map(|&(inputs, outputs)| {
                let rows = singles(&mut rest, inputs * outputs);
                let mut weights = vec![0.0; inputs * outputs];
                for (i, row) in rows.chunks_exact(inputs).enumerate() {
                    for (j, &value) in row.iter().enumerate() {
                        weights[j * outputs + i] = value;
                    }
                }
                Layer {
                    outputs,
                    weights,
                    adds: singles(&mut rest, outputs),
                }
            })
            .collect();
        Network {
            layers,
            mean: doubles(&mut rest, INPUTS),
            spread: doubles(&mut rest, INPUTS * INPUTS),
        }
    })
}

impl Network {
    /// The network's four numbers for its inputs: the confidence before its
    /// S-curve, and lift, drag and moment before their scaling.
    fn raw(&self, inputs: &[f64; INPUTS]) -> [f64; OUTPUTS] {
        let mut values = inputs.to_vec();
        for (k, layer) in self.layers.iter().enumerate() {
            let mut next = layer.adds.clone();
            for (value, column) in values.iter().zip(layer.weights.chunks_exact(layer.outputs)) {
                for (sum, weight) in next.iter_mut().zip(column) {
                    *sum += weight * value;
                }
            }
            if k + 1 < self.layers.len() {
                for value in &mut next {
                    *value /= 1.0 + (-*value).exp();
                }
            }
            values = next;
        }
        let mut found = [0.0; OUTPUTS];
        found.copy_from_slice(&values);
        // The farther the inputs lie from those it was trained with, the
        // less it knows.
        let away: Vec<f64> = inputs.iter().zip(&self.mean).map(|(v, m)| v - m).collect();
        let distance: f64 = away
            .iter()
            .zip(self.spread.as_chunks::<INPUTS>().0)
            .map(|(a, row)| a * row.iter().zip(&away).map(|(s, b)| s * b).sum::<f64>())
            .sum();
        found[0] -= distance / 50.0;
        found
    }
}

/// The model's answer for a shape at an angle of attack (radians) and a
/// Reynolds number.
pub fn answer(shape: &Shape, alpha: f64, reynolds: f64) -> Answer {
    let (sin, cos) = alpha.sin_cos();
    let inputs = |upper: &[f64; SIDE], lower: &[f64; SIDE], sign: f64| {
        let mut row = [0.0; INPUTS];
        row[..SIDE].copy_from_slice(upper);
        row[SIDE..2 * SIDE].copy_from_slice(lower);
        row[2 * SIDE..].copy_from_slice(&[
            sign * shape.nose,
            50.0 * shape.trailing,
            sign * 2.0 * sin * cos,
            cos,
            sin * sin,
            (reynolds.ln() - 12.5) / 3.5,
            // Calm air, and no edge that makes the flow turbulent sooner
            // on the upper and the lower side.
            0.0,
            1.0,
            1.0,
        ]);
        row
    };
    let network = network();
    let own = network.raw(&inputs(&shape.upper, &shape.lower, 1.0));
    let turned = network.raw(&inputs(
        &shape.lower.map(|v| -v),
        &shape.upper.map(|v| -v),
        -1.0,
    ));
    Answer {
        confidence: 1.0 / (1.0 + (-0.5 * (own[0] + turned[0])).exp()),
        cl: 0.25 * (own[1] - turned[1]),
        cd: (own[2] + turned[2] - 4.0).exp(),
        cm: (own[3] - turned[3]) / 40.0,
    }
}

/// How well the model knows sections of this outline, from 0 to 1: the
/// middle of its confidence at a few small angles.
pub fn confidence(outline: &Outline) -> Result<f64, String> {
    let shape = Shape::of(outline)?;
    let mut found = ASKED_AT.map(|a| answer(&shape, a.to_radians(), ASKED_REYNOLDS).confidence);
    found.sort_by(f64::total_cmp);
    Ok(0.5 * (found[1] + found[2]))
}

/// The point before the angle without lift: of several the one nearest 0°.
fn before_no_lift(points: &[Point]) -> Option<usize> {
    (0..points.len() - 1)
        .filter(|&i| points[i].cl <= 0.0 && points[i + 1].cl > 0.0)
        .min_by(|&i, &j| points[i].alpha.abs().total_cmp(&points[j].alpha.abs()))
}

/// The highest lift on the way outward along `order`, of the side `sign`:
/// where the next steps add too little to it.
fn outward(points: &[Point], order: &[usize], sign: f64) -> usize {
    let lift = |k: usize| sign * points[k].cl;
    let mut best = order[0];
    for (at, &j) in order.iter().enumerate() {
        if lift(j) > lift(best) {
            best = j;
        }
        let ahead: Vec<usize> = order[at + 1..].iter().copied().take(AHEAD).collect();
        if sign * points[j].alpha > 0.0
            && ahead.len() == AHEAD
            && ahead.iter().all(|&k| lift(k) < lift(best) + GAIN)
        {
            break;
        }
    }
    best
}

/// The points of the negative and the positive stall; none when the section
/// does not lift to both sides of 0°.
fn stalls(points: &[Point]) -> Option<(usize, usize)> {
    let start = before_no_lift(points)?;
    let below: Vec<usize> = (0..=start).rev().collect();
    let above: Vec<usize> = (start + 1..points.len()).collect();
    let (low, high) = (outward(points, &below, -1.0), outward(points, &above, 1.0));
    let (first, last) = (points[low], points[high]);
    let sound = first.alpha < 0.0 && first.cl < 0.0 && last.alpha > 0.0 && last.cl > 0.0;
    sound.then_some((low, high))
}

/// The slope of the lift about the angle without lift (per radian), least
/// squares.
fn attached_slope(points: &[Point]) -> Option<f64> {
    let (a, b) = before_no_lift(points).map(|i| (points[i], points[i + 1]))?;
    let zero = a.alpha - a.cl * (b.alpha - a.alpha) / (b.cl - a.cl);
    let within = ATTACHED_WITHIN.to_radians();
    let (mut top, mut bottom) = (0.0, 0.0);
    for p in points.iter().filter(|p| (p.alpha - zero).abs() <= within) {
        top += p.cl * (p.alpha - zero);
        bottom += (p.alpha - zero).powi(2);
    }
    (top > 0.0 && bottom > 0.0).then(|| top / bottom)
}

/// The curves of a section on a blade or wing of an aspect ratio by the
/// model. What it cannot tell is refused in words; only below the Reynolds
/// numbers it is trusted at a curve is left out, and the next one read.
pub fn polar(outline: &Outline, aspect: f64) -> Result<Polar, String> {
    outline.check_airfoil()?;
    let shape = Shape::of(outline)?;
    let unknown = || "the trained section model finds no lift on both sides of 0°".to_owned();
    let asked: Vec<Vec<Point>> = REYNOLDS
        .iter()
        .map(|&reynolds| {
            (-STEPS..=STEPS)
                .map(|k| {
                    let alpha = (STEP * f64::from(k)).to_radians();
                    let Answer { cl, cd, cm, .. } = answer(&shape, alpha, reynolds);
                    Point { alpha, cl, cd, cm }
                })
                .collect()
        })
        .collect();
    let slope = attached_slope(&asked[ATTACHED]).ok_or_else(unknown)?;
    let mut curves = Vec::with_capacity(REYNOLDS.len());
    for (&reynolds, points) in REYNOLDS.iter().zip(&asked) {
        let curve = stalls(points)
            .ok_or_else(unknown)
            .and_then(|(low, high)| Curve::from_points(&points[low..=high], aspect));
        match curve {
            Ok(curve) => curves.push((reynolds, curve.with_slope(slope))),
            Err(_) if reynolds < TRUSTED.0 => {}
            Err(why) => return Err(why),
        }
    }
    Polar::new(curves, TRUSTED)
}
