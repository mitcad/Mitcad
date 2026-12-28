// SPDX-License-Identifier: MIT
//! Occurrences moved by typed expressions (formats 56 and 57,
//! `expressed_moves`; mitcad#7141).
//!
//! SolidCraft keeps such a move beside the occurrence's placement: per
//! axis the expression, and what it gave when the placement was last
//! worked out (`ExpressedMove` in its `crates/doc/src/assembly.rs`). When a
//! parameter changes, the occurrence moves on by the difference, in the
//! axes the move was typed in, a turn's origin counting by the part of it
//! the turn leaves behind (`o - R o`).
//!
//! The import places the occurrence where the file saved it and adds, before
//! the file's first feature, a `move_occurrence` by those differences: zero
//! as saved, and following the parameters after it.

use mitcad_model::Kernel;
use mitcad_solidcraft::document::{IDENTITY, Mat, Occurrence};
use mitcad_solidcraft::inputs::Kind;
use serde_json::{Value, json};

use super::Importer;
use super::params::Reads;
use super::positions::Linear;

/// Sums turned by a matrix (the images of the axes are its rows).
fn turned(m: &Mat, v: &[Linear; 3]) -> [Linear; 3] {
    std::array::from_fn(|i| (0..3).fold(Linear::default(), |sum, k| sum.plus(&v[k].times(m[k][i]))))
}

fn matrix(v: &Value) -> Result<Mat, String> {
    if v.is_null() {
        return Ok(IDENTITY);
    }
    serde_json::from_value(v.clone()).map_err(|_| "its axes are no placement".to_owned())
}

impl<K: Kernel> Importer<'_, '_, K> {
    /// Adds the moves of every occurrence that has some; the names of those
    /// whose moves are not kept, with the reason.
    pub(super) fn expressed_moves(&mut self) -> Vec<(String, String)> {
        let occurrences: Vec<Occurrence> = self
            .design
            .occurrences
            .iter()
            .filter(|o| !o.expressed_moves.is_empty())
            .cloned()
            .collect();
        let mut left = Vec::new();
        for o in &occurrences {
            if let Err(why) = self.expressed_move(o) {
                self.params.forget_pending();
                left.push((o.name.clone(), why));
            }
        }
        left
    }

    fn expressed_move(&mut self, o: &Occurrence) -> Result<(), String> {
        // Captured positions place the occurrences along the timeline
        // ([`super::captures`]).
        if !matches!(self.poses.replay, Ok(false)) {
            return Err("captured positions place it along the timeline".to_owned());
        }
        let mut shift: [Linear; 3] = Default::default();
        for m in &o.expressed_moves {
            let grounded_ok = m["grounded_ok"].as_bool().unwrap_or(false);
            // A grounded occurrence stays where it is in the file too.
            if o.grounded && !grounded_ok {
                continue;
            }
            let translate = self.differences(&m["translate"], &m["at"])?;
            let origin = self.differences(&m["origin"], &m["origin_at"])?;
            let round = turned(&matrix(&m["rotation"])?, &origin);
            let by: [Linear; 3] =
                std::array::from_fn(|i| translate[i].plus(&origin[i]).minus(&round[i]));
            let by = turned(&matrix(&m["frame"])?, &by);
            shift = std::array::from_fn(|i| shift[i].plus(&by[i]));
        }
        if shift.iter().all(Linear::is_number) {
            return Ok(());
        }
        if o.grounded {
            return Err("it is grounded, and MitCad moves no grounded occurrence".to_owned());
        }
        let uid = self
            .occurrences
            .get(&o.id)
            .ok_or("it did not come in")?
            .to_string();
        let parent = self.component_of(o.parent);
        let [x, y, z] =
            std::array::from_fn(|i| self.params.unnamed(self.doc, &shift[i].expression()));
        self.add(
            &json!({"type": "move_occurrence", "occurrences": [uid],
                "transform": {"type": "translate_xyz", "x": x, "y": y, "z": z}}),
            Some(&format!("{} (move)", o.name)),
            parent,
        )?;
        Ok(())
    }

    /// Per axis, how far its expression is now from what it gave (`at`);
    /// an axis typed as a number never changes.
    fn differences(&mut self, exprs: &Value, at: &Value) -> Result<[Linear; 3], String> {
        let mut out: [Linear; 3] = Default::default();
        for (i, sum) in out.iter_mut().enumerate() {
            let Some(e) = exprs.get(i).and_then(Value::as_str) else {
                continue;
            };
            let was = at.get(i).and_then(Value::as_f64).unwrap_or(0.0);
            // (An expression that does not work out keeps the occurrence
            // where it is, as in the file.)
            let reads = Reads::Assembly(Kind::Length);
            self.params.value_in(self.doc, e, Kind::Length, &reads)?;
            let now = self.linear_in(e, &reads)?;
            if !now.is_number() {
                *sum = now.minus(&Linear::number(was));
            }
        }
        Ok(out)
    }
}
