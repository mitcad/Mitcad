// SPDX-License-Identifier: MIT
//! The voxel solver's inner loops in the widest registers the processor has
//! (mitcad#6868). The programs are compiled for every x86-64 processor,
//! whose registers hold two numbers; nearly all have AVX's, which hold
//! four. The compiler makes the same additions and multiplications of both,
//! in the same order (AVX alone has none that round once for two steps), so
//! the results are the same to the bit on every processor.

/// Defines the function `name`, which does what `body` does, an
/// `#[inline(always)]` function of the same arguments: compiled a second
/// time for AVX, and that one is called where the processor has it.
macro_rules! widest {
    ($(#[$attribute:meta])* $visible:vis fn $name:ident($($argument:ident: $type:ty),* $(,)?) = $body:ident;) => {
        $(#[$attribute])*
        $visible fn $name($($argument: $type),*) {
            #[cfg(target_arch = "x86_64")]
            {
                #[target_feature(enable = "avx")]
                fn wide($($argument: $type),*) {
                    $body($($argument),*);
                }
                if std::arch::is_x86_feature_detected!("avx") {
                    // SAFETY: the processor has AVX.
                    unsafe { wide($($argument),*) };
                    return;
                }
            }
            $body($($argument),*);
        }
    };
}

pub(super) use widest;
