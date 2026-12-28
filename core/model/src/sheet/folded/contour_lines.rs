// SPDX-License-Identifier: MIT
//! The finished straights of a Contour Flange's lines (mitcad#7307): where
//! the view draws each while the panel is open, and which of them a refusal
//! of walls that meet is about. Both the sheet of its own ([`super::contour`])
//! and the section on an edge ([`super::contour_flange`]) use them.

use super::*;
use crate::features::bearing_sizes::short_number;
use crate::features::sheet_folded::SizeSpan;
use crate::notice::FeatureError;

/// The finished straights of the walls `walls` (the feature's panel slot and
/// the straight's length) as the feature built them: each along its wall's
/// front face from the bend before it, at the start of its width, or with
/// `middle` along its middle (a wall mitred at both ends).
pub(super) fn spans<S>(
    output: &FeatureOutput<S>,
    feature: FeatureUid,
    walls: &[(u32, f64)],
    middle: bool,
) -> Vec<SizeSpan> {
    let patch = |slot: u32| {
        let domain = SheetDomainRef::Panel(PanelId { feature, slot });
        output.sheets.values().find_map(|change| match change {
            SheetChange::Set(state) => state.charts.iter().find(|p| p.domain == domain),
            _ => None,
        })
    };
    walls
        .iter()
        .filter_map(|&(slot, length)| {
            let patch = patch(slot)?;
            let SheetEmbedding::Plane { front_frame, .. } = &patch.embedding else {
                return None;
            };
            let (min, max) = bounds(patch).ok()?;
            let along = if middle {
                (min[1] + max[1]) / 2.0
            } else {
                min[1]
            };
            Some(SizeSpan {
                origin: front_frame.point([0.0, along]),
                direction: front_frame.x_axis,
                length,
            })
        })
        .collect()
}

/// The walls (true) and bends (false) of the feature named `own` that a
/// refusal's text names, by their slots, as [`super::name_walls`] writes
/// them: `own`, `own (wall 2)`, `own (bend)`, `own (bend 2)`.
fn named_walls(message: &str, own: &str) -> Vec<(bool, u32)> {
    if own.is_empty() {
        return Vec::new();
    }
    let numbered = |rest: &str, word: &str| -> Option<u32> {
        let digits = rest.strip_prefix(word)?.split_once(')')?.0;
        digits.parse::<u32>().ok()?.checked_sub(1)
    };
    message
        .match_indices(own)
        .filter_map(|(at, _)| {
            let rest = &message[at + own.len()..];
            if let Some(slot) = numbered(rest, " (wall ") {
                Some((true, slot))
            } else if let Some(slot) = numbered(rest, " (bend ") {
                Some((false, slot))
            } else if rest.starts_with(" (bend)") {
                Some((false, 0))
            } else if [" and ", " pass", " touch"]
                .iter()
                .any(|w| rest.starts_with(w))
            {
                Some((true, 0))
            } else {
                None
            }
        })
        .collect()
}

/// A refusal of walls that meet with the section's lines it is about and
/// their straights after it, then `advice`. `line_of` gives the line (from 0)
/// of a wall (true) or a bend (false) of the feature named `own` by its slot,
/// `straights` each line's straight. Other refusals as they are.
pub(super) fn meeting(
    e: String,
    own: &str,
    straights: &[f64],
    line_of: &dyn Fn(bool, u32) -> usize,
    advice: &str,
) -> String {
    if !(e.contains("pass through each other") || e.contains("touch over a face")) {
        return e;
    }
    let error = FeatureError::from_text(&e);
    let mut lines: Vec<usize> = named_walls(&error.message, own)
        .into_iter()
        .map(|(wall, slot)| line_of(wall, slot))
        .filter(|line| *line < straights.len())
        .collect();
    lines.sort_unstable();
    lines.dedup();
    let straight = |line: usize| short_number(straights[line]);
    let said = match lines.as_slice() {
        [] => return e,
        [line] => format!(
            "Line {} of the section has a straight of {} mm.",
            line + 1,
            straight(*line)
        ),
        [first, second, ..] => format!(
            "Lines {} and {} of the section have straights of {} mm and {} mm.",
            first + 1,
            second + 1,
            straight(*first),
            straight(*second)
        ),
    };
    let stop = if error.message.ends_with('.') {
        " "
    } else {
        ". "
    };
    error.suffixed(&format!("{stop}{said}{advice}")).text()
}

#[cfg(test)]
#[path = "contour_lines_tests.rs"]
mod tests;
