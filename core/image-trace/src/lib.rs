// SPDX-License-Identifier: MIT
//! Image references traced into paths (mitcad#2674, Sketch › Trace Image):
//! the image's pixels decoded to brightness, and the paths a sketch's
//! curves are fitted to (the fitting is the sketch crate's `trace_fit`).
//! Everything works in the image's own pixels: `[0, 0]` is the image's top
//! left corner, `u` runs to the right and `v` down, and pixel `(i, j)`
//! covers `[i, i + 1] × [j, j + 1]` with its centre at `(i + 0.5, j + 0.5)`
//! (the image reference's frame, `core/model/src/document/image_references.rs`).
//!
//! - [`decode`]: PNG (every colour type, bit depth and interlacing), BMP
//!   (uncompressed 1 to 32 bits, RLE4 and RLE8) and JPEG (baseline and
//!   progressive) to
//!   [`Grey`] brightness, transparency laid over white paper. Our own
//!   decoders: the core takes no image library. [`decode_rgba`] gives the
//!   same files' colours, for the pictures `model_render` draws
//!   (mitcad#7204).
//! - [`edges`]: the image's edges after Canny (1986): Gaussian smoothing,
//!   the gradient by Sobel, thinning to the ridge of its strength
//!   (non-maximum suppression) and two thresholds of contrast with
//!   hysteresis; edges linked into chains at sub-pixel places.
//! - [`outline`]: for a dark-on-light or light-on-dark drawing, the
//!   outlines of the ink at a brightness level (Otsu's 1979 level by
//!   default), by marching squares between pixel centres: closed loops at
//!   sub-pixel places.
//! - [`centerline`]: the middle lines of thin ink strokes, by the thinning
//!   of Zhang and Suen (1984), linked into chains.
//! - [`livewire`]: the least-cost path along the strongest edge between
//!   two points (the live wire of Mortensen and Barrett, 1995: Dijkstra's
//!   shortest paths over the edge strength).
//! - [`corridor`]: the one edge, or the middle of one thin stroke, that runs
//!   inside a brushed corridor from its start to its end.
//! - [`trace`]: the modes together: the whole image or a region, magnetic
//!   points, a corridor; paths shorter than the least size left out.
//!
//! Published methods, implemented here; no outside tracing code is used.

pub mod centerline;
pub mod corridor;
pub mod decode;
pub mod edges;
pub mod grey;
pub mod livewire;
pub mod outline;
pub mod path;
pub mod trace;

#[cfg(test)]
mod tests;

pub use decode::{Rgba, decode, decode_rgba};
pub use grey::{Grey, Mask};
pub use path::Path;
pub use trace::{Detect, Region, TraceInput, TraceOptions, Traced, trace};
