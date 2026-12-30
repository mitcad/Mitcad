// SPDX-License-Identifier: MIT
//! Memory that may be refused (mitcad#7364): the solvers' largest arrays, a
//! number or more for each stored entry of the system's matrix, are asked for
//! before they are made. The standard library's own way ends the program when
//! the system has no more, and with it the user's design; asked for, the
//! analysis ends with [`FeaError::NoMemory`] and the design stays open.

use crate::error::FeaError;

/// An empty vector with room for `count` items.
pub(crate) fn with_room<T>(count: usize) -> Result<Vec<T>, FeaError> {
    let mut made = Vec::new();
    made.try_reserve_exact(count)
        .map_err(|_| FeaError::NoMemory)?;
    Ok(made)
}

/// `count` items of the default value.
pub(crate) fn filled<T: Clone + Default>(count: usize) -> Result<Vec<T>, FeaError> {
    let mut made = with_room(count)?;
    made.resize(count, T::default());
    Ok(made)
}

/// Whether there is room for `count` items, for what is made without a way to
/// say that there is none: asked for and given back. The compiler may leave
/// out memory nothing uses, and with it the question, so it is shown a use.
pub(crate) fn check_room<T>(count: usize) -> Result<(), FeaError> {
    let asked = with_room::<T>(count)?;
    std::hint::black_box(asked.as_ptr());
    Ok(())
}

/// `count` zeros the system clears as they are first written, by the threads
/// that write them.
pub(crate) fn zeros(count: usize) -> Result<Vec<f64>, FeaError> {
    check_room::<f64>(count)?;
    Ok(vec![0.0; count])
}

#[cfg(test)]
mod tests {
    use super::*;

    /// More than any computer can address.
    #[test]
    fn what_the_system_does_not_have_is_an_error() {
        let most = usize::MAX / 16;
        assert_eq!(with_room::<u32>(most * 8), Err(FeaError::NoMemory));
        assert_eq!(filled::<usize>(most), Err(FeaError::NoMemory));
        assert_eq!(zeros(most), Err(FeaError::NoMemory));
        assert_eq!(zeros(3), Ok(vec![0.0; 3]));
    }
}
