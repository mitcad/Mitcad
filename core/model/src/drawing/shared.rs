// SPDX-License-Identifier: MIT
//! A drawing held shared (mitcad#4731), and each of its sheets
//! (mitcad#4828): the document keeps its drawings behind reference-counted
//! pointers, and a drawing keeps its sheets so, so that an undo step, a redo
//! step, a clone of the definition state and a clone of a drawing copy
//! pointers, not the sheets' views and annotations.
//!
//! A drawing or a sheet is changed copy-on-write ([`Shared::make_mut`],
//! also what `DerefMut` does): one no other state holds is changed in
//! place, one an undo step still holds is copied first, so that every state
//! keeps what it had. Code that changes drawings only under a condition
//! asks for the mutable value only then, or changes a copy and keeps it
//! only when something changed ([`Shared::change`]), so that what it leaves
//! alone stays shared.
//!
//! The pointer is the content's token: two shared values are equal at once
//! when they are the same pointer, and a drawing command that changed one
//! sheet hands over a drawing whose other sheets are the very pointers it
//! had, so that `Document::set_drawing` neither compares nor checks them
//! again. Only values held apart (one a command replaced, or states built
//! apart such as a design read again) have their content compared
//! ([`PartialEq`]); the undo, redo and Recompute All paths compare the
//! drawings by pointer only ([`same_drawings`]). A design file stores the
//! drawing itself: the pointer is not written.

use std::fmt;
use std::ops::{Deref, DerefMut};
use std::sync::Arc;

use serde::{Deserialize, Deserializer, Serialize, Serializer};

use super::def::{Drawing, DrawingSheet};

/// A value of the document shared between the states that hold it: a
/// drawing ([`SharedDrawing`]) or a sheet of one ([`SharedSheet`]).
pub struct Shared<T>(Arc<T>);

/// A drawing of the document, shared between the states that hold it.
pub type SharedDrawing = Shared<Drawing>;

/// A sheet of a drawing, shared between the drawings that hold it
/// (mitcad#4828).
pub type SharedSheet = Shared<DrawingSheet>;

impl<T> Shared<T> {
    /// A value of its own.
    pub fn new(value: T) -> Self {
        Self(Arc::new(value))
    }

    /// Whether the two are the same value, held by both, not compared.
    pub fn ptr_eq(a: &Self, b: &Self) -> bool {
        Arc::ptr_eq(&a.0, &b.0)
    }
}

impl<T: Clone> Shared<T> {
    /// The value to change: copied first when another state holds it too.
    pub fn make_mut(this: &mut Self) -> &mut T {
        Arc::make_mut(&mut this.0)
    }

    /// The value itself: taken when nothing else holds it, else copied.
    pub fn into_inner(this: Self) -> T {
        Arc::unwrap_or_clone(this.0)
    }

    /// Changes the value with `edit`, which says whether it changed
    /// anything (mitcad#4828): a value held by another state too is changed
    /// on a copy, kept only when `edit` changed it, so that a value it
    /// leaves alone stays the same pointer; one nothing else holds is
    /// changed in place. Returns what `edit` said.
    pub fn change(this: &mut Self, edit: impl FnOnce(&mut T) -> bool) -> bool {
        if let Some(own) = Arc::get_mut(&mut this.0) {
            return edit(own);
        }
        let mut copy = T::clone(&this.0);
        let changed = edit(&mut copy);
        if changed {
            this.0 = Arc::new(copy);
        }
        changed
    }
}

/// Whether the two lists hold the same drawings at the same places, each
/// the same pointer (mitcad#4828): what the undo, redo and Recompute All
/// paths take as the drawings unchanged, without reading any of them.
pub fn same_drawings(a: &[SharedDrawing], b: &[SharedDrawing]) -> bool {
    a.len() == b.len() && a.iter().zip(b).all(|(a, b)| Shared::ptr_eq(a, b))
}

impl<T> Clone for Shared<T> {
    fn clone(&self) -> Self {
        Self(Arc::clone(&self.0))
    }
}

impl<T> Deref for Shared<T> {
    type Target = T;

    fn deref(&self) -> &T {
        &self.0
    }
}

impl<T: Clone> DerefMut for Shared<T> {
    fn deref_mut(&mut self) -> &mut T {
        Self::make_mut(self)
    }
}

impl<T> AsRef<T> for Shared<T> {
    fn as_ref(&self) -> &T {
        &self.0
    }
}

impl<T> std::borrow::Borrow<T> for Shared<T> {
    fn borrow(&self) -> &T {
        &self.0
    }
}

impl<T> From<T> for Shared<T> {
    fn from(value: T) -> Self {
        Self::new(value)
    }
}

impl<T: PartialEq> PartialEq for Shared<T> {
    fn eq(&self, other: &Self) -> bool {
        Self::ptr_eq(self, other) || *self.0 == *other.0
    }
}

impl<T: fmt::Debug> fmt::Debug for Shared<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.fmt(f)
    }
}

impl<T: Serialize> Serialize for Shared<T> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        self.0.serialize(serializer)
    }
}

impl<'de> Deserialize<'de> for SharedDrawing {
    /// A drawing as read; one written before mitcad#4734 brought up to
    /// date ([`Drawing::upgrade_drafting`]: its sheets' items into their
    /// paper spaces). That cannot fail but for a drafting whose chunk files
    /// are not read yet, which a file of the older form does not have; the
    /// items then stay as they were read, written back the same way.
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let mut drawing = Drawing::deserialize(deserializer)?;
        let _ = drawing.upgrade_drafting();
        Ok(Self::new(drawing))
    }
}

impl<'de> Deserialize<'de> for SharedSheet {
    /// A sheet as read (mitcad#4828); its items of before go into its
    /// paper space with its drawing's upgrade above.
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        DrawingSheet::deserialize(deserializer).map(Self::new)
    }
}

/// What a shared value of this kind reads, compares and is written as.
macro_rules! plain {
    ($t:ty) => {
        impl From<Shared<$t>> for $t {
            fn from(shared: Shared<$t>) -> Self {
                Shared::into_inner(shared)
            }
        }

        impl PartialEq<$t> for Shared<$t> {
            fn eq(&self, other: &$t) -> bool {
                *self.0 == *other
            }
        }

        impl PartialEq<Shared<$t>> for $t {
            fn eq(&self, other: &Shared<$t>) -> bool {
                *self == *other.0
            }
        }
    };
}

plain!(Drawing);
plain!(DrawingSheet);

#[cfg(test)]
mod tests {
    use super::*;

    /// The first 9 made 0: whether there was one.
    fn no_nines(list: &mut impl AsMut<[i32]>) -> bool {
        match list.as_mut().iter_mut().find(|x| **x == 9) {
            Some(x) => {
                *x = 0;
                true
            }
            None => false,
        }
    }

    #[test]
    fn a_change_keeps_its_copy_only_when_something_changed() {
        let mut held = Shared::new(vec![1, 2, 3]);
        let step = held.clone();
        // Nothing to change: the same pointer, shared with the step.
        assert!(!Shared::change(&mut held, no_nines));
        assert!(Shared::ptr_eq(&held, &step));

        // A change: the copy is kept, the step keeps what it had.
        let mut held = Shared::new(vec![1, 9, 3]);
        let step = held.clone();
        assert!(Shared::change(&mut held, no_nines));
        assert!(!Shared::ptr_eq(&held, &step));
        assert_eq!(*held, [1, 0, 3]);
        assert_eq!(*step, [1, 9, 3]);

        // A value nothing else holds is changed in place.
        let mut own = Shared::new(vec![9]);
        let at: *const Vec<i32> = &*own;
        assert!(Shared::change(&mut own, no_nines));
        assert!(std::ptr::eq(at, &*own));
        assert_eq!(*own, [0]);
    }
}
