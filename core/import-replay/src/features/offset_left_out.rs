// SPDX-License-Identifier: MIT
//! The note of a sketch whose derived offsets are left out (mitcad#5581).

/// The note of a sketch that came in only without its derived offsets
/// (offsets MitCad computes from their chains after every solve: round
/// corners, chains with splines): left out, with how the solves that kept
/// them missed the file's geometry, so that an import's report (a corpus
/// run's log among them) says why without a traced run of its own. `miss`
/// is the least distance one of those solves moved the sketch's points
/// from the file's (mm), `refused` whether the model refused one of them.
pub(super) fn derived_left_out(miss: Option<f64>, refused: bool) -> String {
    match (miss, refused) {
        (Some(miss), _) => format!(
            "left out: an offset whose corners MitCad's offset does not make as the file's \
             (with it, the closest solve moved points up to {miss:.1e} mm from the file's)"
        ),
        (None, true) => "left out: an offset whose corners MitCad's offset does not make as the \
                         file's (with it, the sketch was not made)"
            .to_owned(),
        (None, false) => {
            "left out: an offset whose corners MitCad's offset does not make as the file's"
                .to_owned()
        }
    }
}
