// SPDX-License-Identifier: MIT
//! Multiline texts laid out once per change (mitcad#5321): the layout of
//! a multiline text kept by what it depends on (the text itself, its
//! style's font metrics and look), so that a view that asks again for a
//! text it drew before (a pan past the window it holds, another pixel
//! size, an edit of another entity of its chunk) and a pick over it do
//! not lay it out again. A text changed in any of its fields is another
//! text: it is laid out once, and its old layout ages out.
//!
//! The layout is a pure function of `(MText, metrics, Look)` (`layout`,
//! `paragraphs`); the metrics are the shared ones of the sheets' font and
//! of the font library's shape fonts (`fonts::sheet_metrics`,
//! `fonts::shape_metrics`), compared by identity and held by the entry so
//! that an identity is never reused while it is kept.
//!
//! The kept layouts are bounded by about [`MOST_KEPT`] bytes; past it the
//! least recently used half goes. [`layouts_made`] counts the layouts made
//! on the calling thread, which a view's answer reports (`drafting_view`'s
//! `laid_out`) and the tests count.

use std::cell::Cell;
use std::collections::HashMap;
use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock, PoisonError};

use crate::entity::MText;

use super::fonts::FontMetrics;
use super::layout::{Laid, Look, Run, lay_out_mtext};

/// About how many bytes of texts and their layouts are kept.
pub const MOST_KEPT: usize = 32 << 20;

/// A text laid out, with what it was laid out from.
struct Entry {
    text: MText,
    metrics: Arc<dyn FontMetrics>,
    look: Look,
    laid: Option<Arc<Laid>>,
    /// The clock when it was last asked for.
    used: u64,
    /// About how many bytes it keeps.
    weight: usize,
}

impl Entry {
    fn is_of(&self, m: &MText, metrics: &Arc<dyn FontMetrics>, look: &Look) -> bool {
        Arc::ptr_eq(&self.metrics, metrics) && self.look == *look && self.text == *m
    }
}

/// The kept layouts by a hash of their text; a hash's entries are told
/// apart by their whole text.
#[derive(Default)]
struct Kept {
    entries: HashMap<u64, Vec<Entry>>,
    clock: u64,
    weight: usize,
}

impl Kept {
    /// Drops the least recently used half of the entries.
    fn age(&mut self) {
        let mut stamps: Vec<u64> = self.entries.values().flatten().map(|e| e.used).collect();
        if stamps.is_empty() {
            self.weight = 0;
            return;
        }
        stamps.sort_unstable();
        let cut = stamps[(stamps.len() - 1) / 2];
        self.entries.retain(|_, list| {
            list.retain(|e| e.used > cut);
            !list.is_empty()
        });
        self.weight = self.entries.values().flatten().map(|e| e.weight).sum();
    }
}

thread_local! {
    /// The layouts made on this thread.
    static MADE_HERE: Cell<u64> = const { Cell::new(0) };
}

fn kept() -> MutexGuard<'static, Kept> {
    static KEPT: OnceLock<Mutex<Kept>> = OnceLock::new();
    KEPT.get_or_init(Default::default)
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
}

/// A hash of what a text's layout depends on but its metrics.
fn key_of(m: &MText, look: &Look) -> u64 {
    let mut h = DefaultHasher::new();
    m.text.hash(&mut h);
    for v in [
        m.at[0],
        m.at[1],
        m.height,
        m.width,
        m.rotation,
        m.line_spacing,
        m.defined_height,
        look.width_factor,
        look.oblique,
    ] {
        v.to_bits().hash(&mut h);
    }
    (m.attachment, m.style, m.spacing_style).hash(&mut h);
    h.finish()
}

/// About how many bytes an entry keeps.
fn weight_of(m: &MText, laid: Option<&Laid>) -> usize {
    let own = std::mem::size_of::<Entry>() + m.text.len();
    own + laid.map_or(0, |l| {
        std::mem::size_of::<Laid>()
            + l.runs
                .iter()
                .map(|r| std::mem::size_of::<Run>() + r.text.len())
                .sum::<usize>()
            + l.bars.len() * std::mem::size_of::<[[f64; 2]; 2]>()
            + l.column_starts.len() * std::mem::size_of::<(usize, bool)>()
    })
}

/// A multiline text laid out in `metrics` and `look` ([`lay_out_mtext`]):
/// the layout kept from the last time the same text was laid out in the
/// same metrics and look, else laid out now (counted by
/// [`layouts_made`]) and kept. None when it has no letters or no height.
pub fn laid_mtext(m: &MText, metrics: &Arc<dyn FontMetrics>, look: &Look) -> Option<Arc<Laid>> {
    let key = key_of(m, look);
    {
        let mut kept = kept();
        let kept = &mut *kept;
        kept.clock += 1;
        let clock = kept.clock;
        if let Some(entry) = kept
            .entries
            .get_mut(&key)
            .and_then(|list| list.iter_mut().find(|e| e.is_of(m, metrics, look)))
        {
            entry.used = clock;
            return entry.laid.clone();
        }
    }
    // Laid out without holding the others back.
    let laid = lay_out_mtext(m, &**metrics, look).map(Arc::new);
    MADE_HERE.with(|made| made.set(made.get() + 1));
    let weight = weight_of(m, laid.as_deref());
    let mut kept = kept();
    let kept = &mut *kept;
    kept.clock += 1;
    let entry = Entry {
        text: m.clone(),
        metrics: Arc::clone(metrics),
        look: *look,
        laid: laid.clone(),
        used: kept.clock,
        weight,
    };
    let list = kept.entries.entry(key).or_default();
    // Another thread may have laid out the same text meanwhile.
    if !list.iter().any(|e| e.is_of(m, metrics, look)) {
        list.push(entry);
        kept.weight += weight;
    }
    if kept.weight > MOST_KEPT {
        kept.age();
    }
    laid
}

/// How many multiline text layouts [`laid_mtext`] has made on the calling
/// thread (the layouts found kept not counted): what a view's answer
/// reports as the texts it laid out.
pub fn layouts_made() -> u64 {
    MADE_HERE.with(Cell::get)
}
