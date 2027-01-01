// SPDX-License-Identifier: MIT
//! Where the generic code for a kernel is compiled (W-156).
//!
//! The model and its JSON api are generic over the [`Kernel`], so a crate
//! that calls them compiles all they reach. For the application's kernel
//! that is more than one compile can hold, and it is split over crates
//! that stand side by side. Code of one that needs a function another
//! compiles calls it through a [`Table`] of function pointers: a call by
//! name would compile the function a second time.
//!
//! A kernel says with [`Kernel::Instances`] which way its tables go:
//! [`Here`], every function compiled where it is used (the mock kernel and
//! the kernels of tests), or [`Elsewhere`], the table that the program
//! keeps ([`keep`]). The choice is made by the type, and [`Elsewhere`] never
//! calls the function that makes a table, so that nothing of it is compiled
//! for a kernel of the second kind.
//!
//! [`Kernel`]: crate::Kernel
//! [`Kernel::Instances`]: crate::Kernel::Instances

use std::any::Any;
use std::sync::{PoisonError, RwLock};

/// Functions of the generic code compiled for one kernel.
pub trait Table: Copy + Send + Sync + 'static {
    /// Has the program keep its tables ([`crate::Kernel::keep_instances`]).
    fn keep_all();
}

/// Where a kernel's tables come from.
pub trait Instances: 'static {
    /// The table: what `here` makes, its functions compiled in the calling
    /// crate, or the one kept.
    fn table<T: Table>(here: impl FnOnce() -> T) -> T;
}

/// Every function is compiled where it is used.
pub struct Here;

impl Instances for Here {
    fn table<T: Table>(here: impl FnOnce() -> T) -> T {
        here()
    }
}

/// The program's crates compile the functions and it keeps their tables.
pub struct Elsewhere;

impl Instances for Elsewhere {
    fn table<T: Table>(_: impl FnOnce() -> T) -> T {
        kept()
            .or_else(|| {
                T::keep_all();
                kept()
            })
            .unwrap_or_else(|| {
                panic!(
                    "the program keeps no {}: Kernel::keep_instances has to",
                    std::any::type_name::<T>()
                )
            })
    }
}

/// The tables kept, one of a type: two for each kernel compiled elsewhere.
static KEPT: RwLock<Vec<Box<dyn Any + Send + Sync>>> = RwLock::new(Vec::new());

fn kept<T: Table>() -> Option<T> {
    let tables = KEPT.read().unwrap_or_else(PoisonError::into_inner);
    tables
        .iter()
        .find_map(|table| table.downcast_ref::<T>())
        .copied()
}

/// Keeps a table for [`Elsewhere`]; a second of its type changes nothing.
pub fn keep<T: Table>(table: T) {
    let mut tables = KEPT.write().unwrap_or_else(PoisonError::into_inner);
    if !tables.iter().any(|kept| kept.is::<T>()) {
        tables.push(Box::new(table));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Clone, Copy)]
    struct Sums {
        add: fn(i32, i32) -> i32,
    }

    impl Table for Sums {
        fn keep_all() {
            keep(Self { add: |a, b| a + b });
            keep(Self { add: |_, _| 0 });
        }
    }

    /// The first call has the tables kept, and the first one kept stays.
    #[test]
    fn a_table_elsewhere_is_kept_at_its_first_use() {
        let sums = || Elsewhere::table(|| -> Sums { panic!("made here") });
        assert_eq!((sums().add)(2, 3), 5);
        assert_eq!((sums().add)(1, 1), 2);
    }
}
