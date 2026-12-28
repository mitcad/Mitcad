// SPDX-License-Identifier: MIT
//! A weld's picked edges under the first part's own names (mitcad#7373):
//! where a face lies in pieces (one a round part's closing line crosses), a
//! name of the whole face finds its edges too, but the weld and a drawing
//! tell edges apart by their own names.

use mitcad_vec3::distance;

use super::{Part, SAME_POINT, V3};
use crate::features::renamed;
use crate::kernel::Kernel;
use crate::topo::EdgeName;

impl<S> Part<S> {
    /// Picked `edges` under the names the part's own list of edges has them
    /// by. A name whose edge is not found there stays as it is.
    pub(super) fn own_names<K: Kernel<Shape = S>>(
        &self,
        k: &K,
        edges: Vec<EdgeName>,
    ) -> Vec<EdgeName> {
        let listed: Vec<EdgeName> = k
            .edges(&self.shape)
            .unwrap_or_default()
            .into_iter()
            .filter_map(|info| info.name?.parse().ok())
            .collect();
        if edges.iter().all(|edge| listed.contains(edge)) {
            return edges;
        }
        let middles: Vec<(EdgeName, V3)> = k
            .edge_middles(&self.shape)
            .unwrap_or_default()
            .into_iter()
            .filter_map(|middle| Some((middle.name.parse().ok()?, middle.point)))
            .collect();
        edges
            .into_iter()
            .map(|edge| {
                if listed.contains(&edge) {
                    return edge;
                }
                renamed::edge_middle(k, &self.shape, &edge)
                    .and_then(|at| own_name(&edge, at, &middles))
                    .unwrap_or(edge)
            })
            .collect()
    }
}

/// The own name of the edge `edge` finds, its middle at `at`: of `listed`
/// (a part's edges by their own names, with their middles) the one with its
/// middle there; of several, the one between the faces `edge` names or
/// pieces of them. None without one.
fn own_name(edge: &EdgeName, at: V3, listed: &[(EdgeName, V3)]) -> Option<EdgeName> {
    let there: Vec<&EdgeName> = listed
        .iter()
        .filter(|(_, middle)| distance(*middle, at) < SAME_POINT)
        .map(|(name, _)| name)
        .collect();
    if let [only] = there[..] {
        return Some(only.clone());
    }
    let [a, b] = edge.faces();
    there
        .into_iter()
        .find(|name| {
            let [c, d] = name.faces();
            (c.matches(a) && d.matches(b)) || (c.matches(b) && d.matches(a))
        })
        .cloned()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_picked_edge_goes_by_the_parts_own_name() {
        // A branch's round end in two pieces, where the main pipe's closing
        // line crosses it: its edges by the pieces, picked by the whole end.
        let name = |text: &str| text.parse::<EdgeName>().unwrap();
        let listed = [
            (name("E{F1:end(r{c1})#0|F1:side(c1)}#0"), [1.0, 0.0, 0.0]),
            (name("E{F1:end(r{c1})#1|F1:side(c1)}#1"), [2.0, 0.0, 0.0]),
            (name("E{F1:end(r{c1})#1|F1:side(c2)}"), [2.0, 0.0, 0.0]),
        ];
        let picked = name("E{F1:end(r{c1})|F1:side(c1)}#0");
        assert_eq!(
            own_name(&picked, [1.0, 1e-7, 0.0], &listed),
            Some(listed[0].0.clone())
        );
        // Of two edges in one place, the one between the faces picked.
        assert_eq!(
            own_name(
                &name("E{F1:end(r{c1})|F1:side(c2)}"),
                [2.0, 0.0, 0.0],
                &listed
            ),
            Some(listed[2].0.clone())
        );
        assert_eq!(own_name(&picked, [3.0, 0.0, 0.0], &listed), None);
    }
}
