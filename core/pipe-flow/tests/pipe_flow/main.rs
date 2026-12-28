// SPDX-License-Identifier: MIT
//! The ten cases of the flow data format (mitcad#7193), each solved from
//! evaluated blocks alone and compared with a value worked out by hand or a
//! published one; how each was found stands with it. The pumps' curves have
//! a point where the circuit's loss, worked out apart from this code, meets
//! them, so the flow there is known exactly.

mod cases;
mod parts;
mod refusals;
