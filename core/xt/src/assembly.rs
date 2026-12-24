// SPDX-License-Identifier: MIT
//! The structure of a part transmit (mitcad#5979): its root a body, or an
//! assembly whose instances place parts (bodies or assemblies) by their
//! transforms; and the names the file gives its nodes.
//!
//! An ASSEMBLY lists its instances from its `sub_instance` along each
//! INSTANCE's `next_in_part`; an instance places its `part` (a BODY or an
//! ASSEMBLY) by its TRANSFORM (none: where the part is). A part instanced
//! several times is one part with several instances.
//!
//! A TRANSFORM's `rotation_matrix` holds its 3 × 3 part row by row
//! (`double[3][3]`) and its `translation_vector` the translation; the
//! format reference gives its action as `x' = (rotation_matrix . x +
//! translation_vector) * scale`, a column vector multiplied by the matrix.

use crate::read::{NodeRef, Value, XtFile};
use crate::schema::node;

/// The name attribute's definition (a string of characters or of Unicode
/// characters).
pub const NAME: &str = "SDL/TYSA_NAME";

/// How deep assemblies may nest (deeper ones are left out).
const MAX_DEPTH: usize = 64;

/// A part of the transmit: a body, or an assembly of instances.
#[derive(Clone, Debug, PartialEq)]
pub struct Part {
    /// The BODY or ASSEMBLY node's index.
    pub node: u32,
    /// The file's name for it, when it gives one.
    pub name: Option<String>,
    /// An assembly's instances (empty for a body).
    pub instances: Vec<Instance>,
    pub assembly: bool,
}

/// An instance: a part placed in an assembly.
#[derive(Clone, Debug, PartialEq)]
pub struct Instance {
    /// The part placed (an index into [`Structure::parts`]).
    pub part: usize,
    /// The file's name for the instance, when it gives one.
    pub name: Option<String>,
    /// The placement in column form, rows of `[m0, m1, m2, t]` in model
    /// units (metres): `p' = M p + t`.
    pub rows: [[f64; 4]; 3],
}

/// The structure of an assembly transmit.
#[derive(Clone, Debug, PartialEq)]
pub struct Structure {
    /// Every part, each once, in the order the tree meets them; the root
    /// first.
    pub parts: Vec<Part>,
    /// What could not be followed, in words.
    pub issues: Vec<String>,
}

/// The identity placement.
pub const IDENTITY: [[f64; 4]; 3] = [
    [1.0, 0.0, 0.0, 0.0],
    [0.0, 1.0, 0.0, 0.0],
    [0.0, 0.0, 1.0, 0.0],
];

/// The structure of a transmit whose root is an assembly (None when its
/// root is not one: a body, or a partition's world).
pub fn structure(file: &XtFile) -> Option<Structure> {
    let root = file.root()?;
    if root.node_type() != node::ASSEMBLY {
        return None;
    }
    let mut s = Structure {
        parts: Vec::new(),
        issues: Vec::new(),
    };
    part_of(file, root, &mut s, 0);
    Some(s)
}

/// The index of a part in the structure, added (with its instances) when
/// it is new.
fn part_of(file: &XtFile, n: NodeRef<'_>, s: &mut Structure, depth: usize) -> Option<usize> {
    if let Some(i) = s.parts.iter().position(|p| p.node == n.index()) {
        return Some(i);
    }
    let assembly = n.node_type() == node::ASSEMBLY;
    if !assembly && n.node_type() != node::BODY {
        s.issues
            .push("an instance places something that is neither a body nor an assembly".into());
        return None;
    }
    let at = s.parts.len();
    s.parts.push(Part {
        node: n.index(),
        name: name_of(n),
        instances: Vec::new(),
        assembly,
    });
    if !assembly {
        return Some(at);
    }
    if depth >= MAX_DEPTH {
        s.issues
            .push("assemblies nest too deep: the deepest are left out".into());
        return Some(at);
    }
    let mut instances = Vec::new();
    let mut seen = std::collections::HashSet::new();
    let mut next = n.ptr("sub_instance");
    while let Some(i) = next {
        if !seen.insert(i) {
            break;
        }
        let Some(instance) = file.node(i).filter(|x| x.node_type() == node::INSTANCE) else {
            s.issues
                .push("an assembly's list of instances is damaged".into());
            break;
        };
        next = instance.ptr("next_in_part");
        let Some(part) = instance.to("part") else {
            s.issues.push("an instance places no part".into());
            continue;
        };
        // An assembly that holds itself, at any depth, is not followed.
        if part.node_type() == node::ASSEMBLY && holds(file, part, n.index(), depth) {
            s.issues.push("an assembly holds itself".into());
            continue;
        }
        let Some(p) = part_of(file, part, s, depth + 1) else {
            continue;
        };
        let rows = match instance.to("transform") {
            None => IDENTITY,
            Some(t) => match placement(t) {
                Ok(rows) => rows,
                Err(why) => {
                    s.issues.push(format!("an instance's placement: {why}"));
                    continue;
                }
            },
        };
        instances.push(Instance {
            part: p,
            name: name_of(instance),
            rows,
        });
    }
    s.parts[at].instances = instances;
    Some(at)
}

/// Whether the assembly `a` holds the assembly node `target` somewhere in
/// its tree (or is it).
fn holds(file: &XtFile, a: NodeRef<'_>, target: u32, depth: usize) -> bool {
    if a.index() == target {
        return true;
    }
    if depth >= MAX_DEPTH {
        return false;
    }
    let mut seen = std::collections::HashSet::new();
    let mut next = a.ptr("sub_instance");
    while let Some(i) = next {
        if !seen.insert(i) {
            break;
        }
        let Some(instance) = file.node(i) else { break };
        next = instance.ptr("next_in_part");
        if let Some(part) = instance.to("part")
            && part.node_type() == node::ASSEMBLY
            && holds(file, part, target, depth + 1)
        {
            return true;
        }
    }
    false
}

/// A TRANSFORM node's placement in column form ([`Instance::rows`]).
pub fn placement(t: NodeRef<'_>) -> Result<[[f64; 4]; 3], String> {
    let r = t.reals("rotation_matrix");
    if r.len() != 9 {
        return Err("its matrix is not three by three".into());
    }
    let tr = t.vector("translation_vector").unwrap_or([0.0; 3]);
    let scale = t.real("scale").unwrap_or(1.0);
    if !scale.is_finite() || scale.abs() < 1e-12 {
        return Err("its scale is zero".into());
    }
    if let Some(p) = t.vector("perspective_vector")
        && p.iter().any(|c| c.abs() > 1e-12)
    {
        return Err("it is a perspective transform".into());
    }
    let mut rows = [[0.0; 4]; 3];
    for (i, row) in rows.iter_mut().enumerate() {
        for (j, m) in row.iter_mut().take(3).enumerate() {
            *m = r[3 * i + j] * scale;
        }
        row[3] = tr[i] * scale;
    }
    if rows.iter().flatten().any(|v| !v.is_finite()) {
        return Err("it is not finite".into());
    }
    Ok(rows)
}

/// The name a node's name attribute gives it (trimmed; None when it has
/// none or an empty one).
pub fn name_of(n: NodeRef<'_>) -> Option<String> {
    let file = n.file;
    let mut at = n.ptr("attributes_groups");
    let mut steps = 0;
    while let Some(i) = at {
        steps += 1;
        if steps > 10_000 {
            break;
        }
        let a = file.node(i)?;
        if a.node_type() == node::ATTRIBUTE {
            let named = a
                .to("definition")
                .and_then(|d| d.to("identifier"))
                .and_then(|id| id.text("string"))
                == Some(NAME);
            if named {
                for v in a.ptrs("fields").into_iter().filter_map(|p| file.node(p)) {
                    let text = match v.get("values") {
                        Some(Value::Text(t)) => Some(t.clone()),
                        Some(Value::Ints(codes)) if v.node_type() == node::UNICODE_VALUES => Some(
                            char::decode_utf16(
                                codes
                                    .iter()
                                    .map(|&c| u16::try_from(c & 0xffff).unwrap_or(0)),
                            )
                            .map(|c| c.unwrap_or(char::REPLACEMENT_CHARACTER))
                            .collect(),
                        ),
                        _ => None,
                    };
                    let text = text.map(|t| t.trim_end_matches('\0').trim().to_owned());
                    if let Some(t) = text.filter(|t| !t.is_empty()) {
                        return Some(t);
                    }
                }
            }
        }
        at = a.ptr("next");
    }
    None
}
