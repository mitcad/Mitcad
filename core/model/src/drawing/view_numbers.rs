// SPDX-License-Identifier: MIT
//! The numbers of a drawing's model space views (mitcad#6105): a model
//! space view (a base view of the drawing's 2D model space) is named Model
//! Space View N, N counted over the drawing's model space views alone,
//! whatever views of the 3D model the drawing has. The other views are named
//! by their ids.
//!
//! The number is kept on the view ([`DrawingView::model_space_number`]), so
//! that deleting, hiding or adding another view does not change it and undo
//! gives it back. It is given wherever a drawing is read or given to the
//! document ([`Drawing::upgrade_drafting`]): the views without one, in the
//! order of their ids, take the numbers after the largest in use, so the
//! views of a design written before it are 1, 2, … in that order.

use std::collections::{BTreeMap, BTreeSet};

use super::def::{Drawing, DrawingView, Subject};
use super::shared::Shared;

/// Numbers past it are not of a drawing's making: such a view is numbered
/// again, so that counting on never overflows.
const LARGEST: u32 = u32::MAX / 2;

impl DrawingView {
    /// Whether it is a model space view: a base view of the drawing's 2D
    /// model space.
    pub fn is_model_space(&self) -> bool {
        self.subject
            .as_ref()
            .and_then(Subject::model_space)
            .is_some()
    }
}

impl Drawing {
    /// The number the view of this id is named by when it is a model space
    /// view (mitcad#6105); None for every other view, which its id names.
    /// A view just made, not numbered yet, answers the number the document
    /// gives it (mitcad#6224: the name of the undo step that adds it).
    pub fn model_space_number(&self, view: u32) -> Option<u32> {
        let (_, found) = self.find_view(view)?;
        if !found.is_model_space() {
            return None;
        }
        found.model_space_number.or_else(|| {
            let mut numbered = self.clone();
            numbered.number_model_space_views();
            let (_, view) = numbered.find_view(view)?;
            view.model_space_number
        })
    }

    /// Gives every model space view a number of its own: one it has is
    /// kept (the first by id keeps one that two have), the others take the
    /// numbers after the largest in use in the order of their ids; a view
    /// that is no model space view has none. Only a sheet with a view to
    /// change is copied (mitcad#4828).
    pub(crate) fn number_model_space_views(&mut self) {
        // Each view of concern by its id and its place.
        let mut views: Vec<(u32, usize, usize)> = Vec::new();
        for (si, sheet) in self.sheets.iter().enumerate() {
            for (vi, view) in sheet.views.iter().enumerate() {
                if view.is_model_space() || view.model_space_number.is_some() {
                    views.push((view.id, si, vi));
                }
            }
        }
        views.sort_unstable();
        let mut used = BTreeSet::new();
        let mut changed: BTreeMap<(usize, usize), Option<u32>> = BTreeMap::new();
        let mut without = Vec::new();
        for &(_, si, vi) in &views {
            let view = &self.sheets[si].views[vi];
            if !view.is_model_space() {
                changed.insert((si, vi), None);
                continue;
            }
            let kept = view
                .model_space_number
                .is_some_and(|n| (1..=LARGEST).contains(&n) && used.insert(n));
            if !kept {
                without.push((si, vi));
            }
        }
        let first = used.last().map_or(1, |n| n + 1);
        changed.extend(without.into_iter().zip((first..).map(Some)));
        for ((si, vi), number) in changed {
            Shared::make_mut(&mut self.sheets[si]).views[vi].model_space_number = number;
        }
    }
}
