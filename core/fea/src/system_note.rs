// SPDX-License-Identifier: MIT
//! What a solve tells of its system while it runs (mitcad#7364): the mesh
//! assembled, the method chosen with the memory it needs, and the device its
//! iterations run on. A solve that ends with the program leaves no other
//! trace of them; the application writes each into its session log.

use std::fmt;

use crate::solver::Method;

/// A text for the log, as `format!` makes it. (By this name the
/// translations' message scan passes its text by: no one reads it in the
/// user interface.)
macro_rules! log {
    ($($text:tt)*) => {
        format!($($text)*)
    };
}

/// One thing known of the system, told as soon as it is.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SystemNote {
    /// The mesh whose stiffness is assembled.
    Mesh { nodes: usize, elements: usize },
    /// The method chosen for the matrix: its unknowns and stored entries, the
    /// bytes the method needs and the bytes it may use.
    Method {
        method: Method,
        unknowns: usize,
        entries: usize,
        needed: u64,
        allowed: u64,
    },
    /// Where the iterative solver computes, the multigrid's levels made: the
    /// bytes they hold, those of their copy on a GPU, and whether the GPU
    /// uses the computer's own memory.
    Device {
        name: String,
        held: u64,
        copied: u64,
        shared: bool,
    },
}

/// In MiB, as the log gives sizes.
fn size(bytes: u64) -> String {
    log!("{} MiB", bytes.div_ceil(1 << 20))
}

/// For the log, in English: no one reads it in the user interface.
impl fmt::Display for SystemNote {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let text = match self {
            Self::Mesh { nodes, elements } => {
                log!("mesh of {elements} elements, {nodes} nodes")
            }
            Self::Method {
                method,
                unknowns,
                entries,
                needed,
                allowed,
            } => log!(
                "{} solver, {unknowns} unknowns, {entries} entries, {} needed of {} allowed",
                match method {
                    Method::Direct => "direct",
                    Method::Iterative => "iterative",
                },
                size(*needed),
                size(*allowed),
            ),
            Self::Device {
                name,
                held,
                copied,
                shared,
            } => {
                let mut text = log!("solved on {name}, {} held", size(*held));
                if *copied > 0 {
                    text += &log!(", {} copied", size(*copied));
                }
                if *shared {
                    text += &log!(" in the computer's own memory");
                }
                text
            }
        };
        f.write_str(&text)
    }
}
