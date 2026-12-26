# mitcad-ffi

The static library of the C++ bridges (the CMake target `mitcad_ffi`, which
the application, `mitcad-cli` and the C++ tests link). It has no code of its
own: it links `mitcad-ffi-bridges` (`core/ffi`), the document API for C++, and
with it the crates below it (the `Kernel` on OCCT, the queries, the commands
and the imports: [The bridges'
crates](../../docs/architecture.md#the-bridges-crates)) and every Rust library
they use. In a Linux debug build `mitcad-cli` and the tests take it through
the shared core, `libmitcad-core.so`
([docs/development.md](../../docs/development.md#the-shared-core-of-the-linux-debug-builds)).

The split (mitcad#792) is for build times. Cargo starts an rlib as soon as
its dependencies' metadata is ready, beside their code generation, but a
static library only after their code is complete. With the bridges in an
rlib, an edit in the model or an import crate no longer makes the bridges
wait for that crate's code generation; only this crate and the archive do.

The cxx bridges' C++ side is generated from `core/ffi/src` and
`core/ffi-kernel/src` (`corrosion_add_cxxbridge` in `core/CMakeLists.txt`,
through the targets `mitcad_ffi_bridges_sources` and
`mitcad_ffi_kernel_sources` that name the two manifests).
