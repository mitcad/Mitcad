# Developing MitCad

## Isolated builds

Dependency build scripts (Cargo, vcpkg, pip) run third-party code, so
MitCad is built and tested only in isolated environments. Source and git
stay on the host; the working tree is mirrored one way into the build
environment before each build.

- Windows host: a **WSL distro** (no interop, no Windows drives) for
  Linux, a **Hyper-V VM** over SSH for Windows.
- Linux host: any Ubuntu 24.04 container or VM; `install-packages.sh` and
  `setup-user.sh` work there. A host with a newer system builds releases
  in an Ubuntu 24.04 build root
  ([Linux on a newer host](#linux-on-a-newer-host)).
- Mac host (Apple Silicon): a **macOS guest VM** over SSH for macOS
  ([macOS: the build VM](#macos-the-build-vm)).

## Linux: the WSL distro

One-time setup (`<repo>` is the checkout as seen from the distro):

```bat
wsl --install Ubuntu-24.04 --name mitcad-dev
wsl -d mitcad-dev -u root -e sh -c "cp '/mnt/c/<repo>/tools/dev-env/wsl.conf' /etc/wsl.conf"
wsl --terminate mitcad-dev
```

Then, from Git Bash:

```bash
tools/dev-env/sync-to-wsl.sh
wsl -d mitcad-dev --cd "~/src/mitcad" -- sudo tools/dev-env/install-packages.sh
wsl -d mitcad-dev --cd "~/src/mitcad" -- bash -lc "tools/dev-env/setup-user.sh"
wsl -d mitcad-dev --cd "~/src/mitcad" -- bash -lc "cmake --preset dev && cmake --build --preset dev && ctest --preset dev"
```

| Script (`tools/dev-env`) | Use |
|---|---|
| `sync-to-wsl.sh [distro] [dir]` | Mirrors tracked and non-ignored untracked files into the distro (default `mitcad-dev`, `~/src/mitcad`). Only files whose content differs are replaced and get the sync time, so switching branches rebuilds exactly what changed. Deletes removed files; keeps `build/` and `CMakeUserPresets.json`. |
| `install-packages.sh` | System packages (compilers, CMake, Ninja, ccache, rsync, X11/OpenGL headers, gdb, Xvfb, xdotool, xprop, openbox for the floated panels' window manager test, rsvg-convert, ImageMagick; mosquitto for the live updates' tests, its service disabled; libsecret's headers for QtKeychain and GNOME's keyring for the keychain's test; the system libraries CEF's runtime loads, for the web browser component). Run as root. |
| `setup-user.sh` | Pinned per-user toolchain: Rust from `rust-toolchain.toml`, cargo-deny, vcpkg at `vcpkg.json`'s `builtin-baseline`, Qt via aqtinstall (with its qtimageformats and qtpdf modules, mitcad#3550; added to an existing installation too, and a build configured without them configures again by itself at its next build, mitcad#5560), sccache, mold (`install-mold.sh`, [the linker of the test builds](#the-crates-test-builds-sweep-jobs-debug-information-linker)), the pinned CEF distribution (`fetch-cef.sh`, `MITCAD_CEF_ROOT` in `~/.profile`; [the web browser component](#the-web-browser-component)), the render worker's Cycles with its CUDA, HIP and oneAPI devices and Open Image Denoise (`build-cycles.sh --cuda --hip --oneapi`, once; `MITCAD_RENDER_CUDA=0` without GPU devices, `MITCAD_RENDER_HIP=0` or `MITCAD_RENDER_ONEAPI=0` without that one); sets ccache's size limit to 20G where the user set none ([the compiler cache of the vcpkg ports](#the-compiler-cache-of-the-vcpkg-ports)); writes `CMakeUserPresets.json` (`dev` = Linux debug). Under WSLg sets `GALLIUM_DRIVER=d3d12`; `MITCAD_GPU_ADAPTER=NVIDIA` picks a GPU. |
| `install-appimage-tools.sh` | AppImage tools into `~/appimage-tools` (`MITCAD_APPIMAGE_TOOLS`), see [below](#tools-downloaded-from-releases). |
| `install-mold.sh` | mold, the linker of the crates' test builds, into `~/.local/opt/mold` (`setup-user.sh` runs it; alone it adds mold to an environment set up before it; then configure again), see [below](#tools-downloaded-from-releases). |
| `build-root.sh` | An Ubuntu 24.04 build root on a newer Linux host, entered with bubblewrap, see [below](#linux-on-a-newer-host). |

Parallel checkouts: `sync-to-wsl.sh mitcad-dev src/mitcad-<name>` and copy
`CMakeUserPresets.json` from the first one.

Gotchas:

- Use a login shell (`bash -lc`, `bash -l -s`) so cargo is on `PATH`.
- `wsl.exe` expands `$` on the Windows side. In Git Bash set
  `MSYS_NO_PATHCONV=1` and pipe anything non-trivial as a script:
  `wsl -d mitcad-dev -- bash -l -s < script.sh`. From PowerShell use
  `cmd /c 'wsl ... < script.sh'` (a PowerShell pipe adds a BOM and `\r`).
- `/tmp` in WSL can be emptied mid-session; keep files in `~`.
- Keep `sudo` password-protected; install as root with
  `wsl -d mitcad-dev -u root ...`.

## Linux on a newer host

The Linux AppImage takes glibc and libstdc++ from the user's system, so it
needs those of the system it was built on
([Linux AppImage](#linux-appimage)). A Linux host newer than Ubuntu 24.04
builds the release in an **Ubuntu 24.04 build root**
(`tools/dev-env/build-root.sh`): a debootstrapped noble file system that
bubblewrap (`bwrap`, with unprivileged user namespaces) enters as the
host's own user, with a home folder of its own that holds the toolchain
built against the root's glibc. Builds and tests run there unchanged:
`check-all.sh`, the presets and `appimage-test.sh` see an Ubuntu 24.04
system.

```bash
# As root, once (again later to update the root's packages):
tools/dev-env/build-root.sh create <root>
# As the user, once: Rust, vcpkg, Qt, the render worker's libraries (with
# its GPU devices) and the AppImage tools into <home>; CMakeUserPresets.json in
# <home>/src/mitcad
tools/dev-env/build-root.sh setup --bind <data folder> <root> <home> <checkout>
# Any command in the root (default: a login shell)
tools/dev-env/build-root.sh run --bind <data folder> <root> <home> bash -lc 'cmake --preset dev && ...'
```

`run` mounts the root's `/usr`, `/etc` and `/var` read-only and binds
`<home>`, each `--bind` folder (at the same path), `/tmp` (shared, so
Xvfb display numbers do not clash with the host's), the user's runtime
folder (so `check-all.sh` gets its memory-capped `systemd-run --user`
scope) and the network. The test runner's history (`<home>/.mitcad`, the
time and memory of each test, [tools/testrun](../tools/testrun/README.md))
is the user's own `~/.mitcad`, shared both ways: a new root schedules from
what the host's runs learnt, its runs add to it, and neither side falls
back to an older copy. The environment is cleared but for the `MITCAD_*`
variables (corpora, test slots) and the build parallelism
(`CMAKE_BUILD_PARALLEL_LEVEL`, `CARGO_BUILD_JOBS`,
`VCPKG_MAX_CONCURRENCY`); a `MITCAD_*` path outside the bound folders is
reported, since the root cannot see it. The user's `/etc/passwd` entry
names `<home>` as the home folder. Copy the checkout's
`CMakeUserPresets.json` from `<home>/src/mitcad`, not from the host,
whose render prefix and toolchain are the host's.

On such a host, `check-all.sh` also compiles the C++ files a change
touches, and the OCCT files its port patches touch, with the root's GCC
(the `root-compile` row of [the check script](#the-check-script)) when `MITCAD_LINUX_BUILD_ROOT` names
the root, so that code only the host's newer compiler accepts fails before
a merge rather than in the release.

`build-root.sh create --plain <root>` makes a second root with only what an
Ubuntu 24.04 desktop has for running MitCad (glibc, libstdc++, X11/xcb,
Mesa, GLVND's `libOpenGL`, fontconfig, D-Bus, GLib) plus Xvfb and
xdotool: a clean 24.04 to start an AppImage on once, on a hidden display.

Memory: the root's GCC 13 and `ld` need more than a newer toolchain
(about 2.5 GB per AVX-512 compile of a render library and per link of a
debug test executable). Under a memory cap, lower `VCPKG_MAX_CONCURRENCY`
and `MITCAD_RENDER_JOBS` for `setup`, and `CMAKE_BUILD_PARALLEL_LEVEL`
(or a link job pool, `-DCMAKE_JOB_POOLS=link=1
-DCMAKE_JOB_POOL_LINK=link`) for a fresh build.

## Windows: the build VM

A Hyper-V VM with Visual Studio 2022+ (C++ desktop tools) and OpenSSH:

```bash
tools/dev-env/sync-to-vm.sh <user>@<vm-host>
ssh -i <key> <user>@<vm-host> "powershell -ExecutionPolicy Bypass -File C:\dev\src\mitcad\tools\dev-env\setup-windows.ps1"
ssh -i <key> <user>@<vm-host> "cd /d C:\dev\src\mitcad && tools\dev-env\msvc.cmd cmake --preset dev -DMITCAD_MESA_DIR=C:/dev/mesa/bin && tools\dev-env\msvc.cmd cmake --build --preset dev && tools\dev-env\msvc.cmd ctest --preset dev"
```

| Script | Use |
|---|---|
| `sync-to-vm.sh [user@host] [dir]` | Like `sync-to-wsl.sh`, over SSH. Defaults: `MITCAD_VM`, `MITCAD_VM_DIR` (`C:/dev/src/mitcad`), `MITCAD_VM_KEY` (`~/.ssh/mitcad_vm`). |
| `setup-windows.ps1 [-Repo <dir>] [-Root <dir>]` | Installs Git, CMake, Ninja, Rustup, Python, NSIS (winget), ccache, the pinned Rust toolchain, cargo-deny, vcpkg, Qt and the pinned CEF distribution (`fetch-cef.ps1`, the user's `MITCAD_CEF_ROOT`) under `-Root` (default `C:\dev`; [another drive](#another-drive)), the render worker's libraries (`build-cycles.ps1 -Cuda -Hip -OneApi`, once; `MITCAD_RENDER_CUDA=0` without GPU devices, `MITCAD_RENDER_HIP=0` or `MITCAD_RENDER_ONEAPI=0` without that one); writes `CMakeUserPresets.json` (`dev` = Windows release) into `-Repo` (default `<Root>\src\mitcad`) where there is none. Run as administrator. |
| `setup-ccache-windows.ps1 [-Dir] [-MaxSize] [-CacheDir]` | ccache into `-Dir` (default `C:\dev\ccache`), on the machine `PATH` before any other ccache; `-CacheDir` moves the cache from `%LOCALAPPDATA%\ccache` (`cache_dir` in the user's ccache configuration); cache limit 20G (a build with the render worker and OCCT's objects from vcpkg's port builds; 2G was cleaned over and over). |
| `setup-mesa-windows.ps1 [-Out] [-Vcpkg] [-Jobs]` | Builds Mesa's llvmpipe (~20 min) into `<Out>\bin` (default `C:\dev\mesa`). Needed in a VM without a GPU (Windows offers only OpenGL 1.1). |
| `msvc.cmd <command>` | Runs a command in the VS x64 environment, rebuilding `PATH` from the registry first (SSH sessions keep a stale one). |

`-DMITCAD_MESA_DIR=<dir>/bin` copies Mesa's DLLs next to `mitcad.exe`
(development only, never in a release) and enables the Windows UI tests.
A second checkout in the VM needs its own directory and preset file.

### Another drive

`setup-windows.ps1 -Root` puts the toolchain and the caches on another
drive than the system's (mitcad#7301):

```bat
powershell -ExecutionPolicy Bypass -File tools\dev-env\setup-windows.ps1 -Root D:\dev -Repo D:\dev\src\mitcad
```

`-Repo` is independent of `-Root`: the checkout may be anywhere, and
without `-Repo` it is `<Root>\src\mitcad`. The folders:

| What | Without `-Root` | With `-Root <Root>` |
|---|---|---|
| ccache, vcpkg, Qt, aqt, CEF | `C:\dev\ccache`, `vcpkg`, `Qt`, `tools\aqt`, `cef` | the same folders in `<Root>` |
| The renderer's libraries | `MITCAD_RENDER_DEPS`, else `C:\dev\mitcad-render-deps` | `<Root>\mitcad-render-deps` |
| ccache's cache | as set, else `%LOCALAPPDATA%\ccache` | `<Root>\ccache-cache` |
| vcpkg's binary cache | `VCPKG_DEFAULT_BINARY_CACHE`, else `%LOCALAPPDATA%\vcpkg\archives` | `<Root>\vcpkg-cache` |

- **For the whole user.** A `-Root` that is given, `C:\dev` too, sets the
  user's `VCPKG_DEFAULT_BINARY_CACHE` and `MITCAD_RENDER_DEPS` and
  `cache_dir` in the user's ccache configuration, so every checkout and
  every vcpkg of the user takes them, in shells opened afterwards. A later
  run without `-Root` keeps them. The old caches stay where they were;
  nothing reads them any more. The environment variable `CCACHE_DIR` goes
  before `cache_dir`; the script warns when it is set to another folder.
- **`MITCAD_CEF_ROOT`** (the user's) and ccache's folder on the machine's
  `PATH` are set with and without `-Root`.
- **The preset.** A new `CMakeUserPresets.json` names `VCPKG_ROOT`,
  `QT_ROOT_DIR` and `MITCAD_RENDER_DEPS`, which go before the environment's.
  An existing one is never changed: the script prints the three folders,
  to be written into its `environment` by hand when the root has changed.
  A build folder configured before keeps its old paths; configure into a
  new one.
- **Without `-Root`**, `VCPKG_ROOT`, `QT_ROOT_DIR` and `MITCAD_RENDER_DEPS`
  of the environment are what the renderer's libraries are built with and
  what a new preset names (Visual Studio's own vcpkg, which its developer
  shells may name, does not count).
- **Not under `-Root`**: the winget packages (Git, CMake, Ninja, Python,
  NSIS, Mosquitto, Rustup) are where their installers put them, and Rust's
  toolchains and cargo's files, cargo-deny among them, in the user's
  profile unless `RUSTUP_HOME` and `CARGO_HOME` say otherwise. Downloads
  pass through `%TEMP%`.
- `setup-mesa-windows.ps1` and `build-cycles.ps1 -Optix` keep defaults of
  their own under `C:\dev`: give the first `-Out` and `-Vcpkg` (the setup
  prints them), the second `-Prefix` and `-VcpkgRoot`.

The Windows ctest `repo.setup_windows_root` runs both setup scripts with
stand-ins for what they install and checks these folders.

## macOS: the build VM

An arm64 macOS guest on Apple's Virtualization.framework, e.g. with
[lume](https://github.com/trycua/lume) (MIT) or UTM; nothing is built on
the host:

```bash
brew install lume
lume config telemetry disable
lume create mitcad-mac --cpu 8 --memory 16 --disk-size 150 \
    --display 2880x1800 --ipsw latest --unattended tahoe
lume run mitcad-mac --detach --display none --vnc disabled
lume get mitcad-mac                      # the guest's IP address
```

No shared folders or clipboard; turn on Remote Login and install the Xcode
Command Line Tools with the macOS 27 SDK or newer, including the Metal SDK
headers and frameworks. The deployment target remains macOS 14.4; newer
AppKit APIs use runtime availability checks. The
CPU and Metal dependency builds use those tools. Open Image Denoise's
Metal device additionally needs Apple's offline `metal` and `metallib`
tools, supplied by Xcode or a separately installed Metal toolchain. Check
`xcrun --sdk macosx metal --version` in the build environment; the dependency
builder stops with setup instructions if the tools are missing. Cycles
compiles its own Metal kernels through the system's runtime compiler. Metal rendering still
needs a device and driver that can compile and execute those kernels;
see [rendering.md](rendering.md#macos). The UI tests need a user
logged in at the console (the unattended setup logs in `lume`) and a
screen of at least 2880 x 1800, or macOS shrinks their 1280 x 800 window.
Without a GPU, OpenGL runs on Apple's software renderer: enough for the
tests, but slow.

```bash
export MITCAD_MAC=<user>@<guest>
tools/dev-env/sync-to-mac.sh
ssh -i ~/.ssh/mitcad_mac $MITCAD_MAC "~/src/mitcad/tools/dev-env/setup-macos.sh"
ssh -i ~/.ssh/mitcad_mac $MITCAD_MAC "cd ~/src/mitcad && cmake --preset dev && cmake --build --preset dev && ctest --preset dev"
```

| Script | Use |
|---|---|
| `sync-to-mac.sh [user@host] [dir]` | Like `sync-to-vm.sh`: stages the archive, compares contents and replaces only changed files with the sync time; unchanged files keep their times, and deleted files disappear. Keeps `build/` and `CMakeUserPresets.json`; no `._*` files or extended attributes. Defaults: `MITCAD_MAC`, `MITCAD_MAC_DIR` (`~/src/mitcad`), `MITCAD_MAC_KEY` (`~/.ssh/mitcad_mac`). |
| `setup-macos.sh [--compiler-caches-only \| --toolchain-only]` | CMake, Ninja, ccache (universal) and sccache (arm64, or x86_64 on an Intel Mac) release archives into `~/.local` (not Homebrew), the pinned Rust toolchain, cargo-deny, vcpkg at `vcpkg.json`'s baseline, Qt via aqtinstall (`~/Qt/<version>/macos`), the pinned CEF distribution (`fetch-cef.sh`), the render worker's libraries (`build-cycles-macos.sh`, once); writes `CMakeUserPresets.json` (`dev` = `macos-debug`). Downloads are checked against the SHA-256 pins in `versions.sh`; an empty pin stops it unless `MITCAD_SKIP_HASH=1`. `--compiler-caches-only` installs only the two compiler caches, leaving other dependencies, shell files and presets alone; `--toolchain-only` stops after Qt (no cargo-deny, CEF, render libraries, shell profile entry or presets), for the jobs of the Intel Mac build ([below](#macos-on-intel-x86_64)). On an Intel Mac it takes the x86_64 archives and writes `dev` = `macos-x64-debug`. Both set ccache's size limit to 20G where the user set none. |

`tools/dev-env/versions.sh` holds the pins `setup-user.sh` and
`setup-macos.sh` share; the Windows script mirrors them by hand. The
presets `macos-debug` and `macos-release` build for arm64 with deployment
target 14.4 (the Qt 6.12 minimum) and the overlay triplet
`triplets/arm64-osx-dynamic.cmake` (OCCT as dylibs, the same deployment
target for vcpkg's libraries).

The Darwin arm64 target of AppleClang 21.0.0 and Rust 1.99.0 (LLVM 23.1.1)
already selects `apple-m1`. The former's driver command and the latter's
target specification were inspected with a macOS 14.4 deployment target;
Rust also enables `dotprod`, `fp16` and `lse`. An absent explicit `-mcpu`
or `target-cpu` flag therefore does not imply generic AArch64 code in
this toolchain. OCCT and the renderer use the same AppleClang arm64
default. Adding the same flag would not change that CPU baseline and
does not justify rebuilding the dependency prefix. Never use `native`
for shipped binaries; recheck the compiler defaults when changing tools.

`MITCAD_MACOS_THIN_LTO` defaults to `ON` for arm64-only Mac builds and
affects their Release and RelWithDebInfo configurations. CMake IPO uses
ThinLTO for C++; explicit release-only compile/link options cover
Objective-C++, since CMake 3.31 does not emit IPO flags for its objects.
The option requires a successful C++ IPO link probe and both languages'
ThinLTO support; an unsupported compiler stops configuration instead of
silently dropping LTO. Set `MITCAD_MACOS_THIN_LTO=OFF` to disable it.
Debug, Rust profiles, Linux and Windows remain unchanged. Neither vcpkg
nor the Cycles/OIDN build inputs change, so the existing compatible
dependency prefix remains usable. Inspect generated compile commands,
including Objective-C++, when changing this configuration.

A controlled release comparison on the physical M1 Max with the toolchain
above used one synthetic 17-feature design and the CPU renderer's built-in
640 x 360, 32-sample scene. Five alternating CLI/render observations per
configuration gave these medians:

| Workload | Baseline | ThinLTO candidate |
|---|---:|---:|
| CLI recompute | 551.9 ms | 551.8 ms |
| CLI process wall time | 0.71 s | 0.71 s |
| CPU render, including denoising | 1.804 s | 1.758 s |
| Render-worker process wall time | 1.93 s | 1.89 s |

The candidate included an experimental Rust release profile with ThinLTO
and four codegen units. It did not improve this geometry-dominated CLI
fixture, so that Rust change was rejected. The render worker does not link
Rust: its 2.55% render-time improvement supports retaining C++/Objective-C++
ThinLTO independently. This is a narrow CPU result, not a general CAD or
Metal speedup. Repeated C++ and Objective-C++ compiler commands hit ccache.
The combined experimental rebuild took 518.85 s plus 11.17 s for the
explicit Objective-C++ correction; those include the discarded Rust
experiment and are not a clean build-time comparison of the retained setting.
The candidate geometry CTest passed in 194.27 s. Application and packaging
acceptance are separate checks; this measurement alone does not establish
them.

Final validation of the retained C++/Objective-C++ setting used a
warning-free native arm64 Qt Release-configuration application build with
the original Rust profile restored. Its render-worker SHA-256 stayed
identical to the measured candidate, confirming that the renderer gain
does not depend on the rejected Rust experiment. The geometry binary
also stayed identical to the one that passed the geometry CTest.
Application unit tests, CLI rendering, the 36-case IOSurface shader test,
SPDX checks and the complete Qt modelling/version-history workflow passed.
Required physical-Metal/OIDN preview, orbit, zoom, picking, resize and
shutdown passed without fallback or capability skips. Generated Debug
commands contain no LTO flags and no Cargo profile override; Qt remains
the default frontend. This scoped validation does not claim a new signed
release or package acceptance.

Compiler caches persist outside checkouts and build folders. ccache uses
`~/Library/Caches/ccache` by default (`ccache --show-config` shows any user
override); CMake enables its launcher for both C++ and Objective-C++,
including the macOS sources built with `-fobjc-arc`, unless that language
already has a launcher. `MITCAD_COMPILER_CACHE=OFF` disables these automatic
launchers. Linking, bundle assembly and hardened-runtime signing still run
normally; no cache executable is installed into the application bundle.

`MITCAD_RUST_COMPILER_CACHE` defaults to `ON` on macOS and `OFF` elsewhere.
When sccache is found, both Corrosion's Rust targets and the Cargo test-build
fixtures (debug and release, plus doctests) use it through `RUSTC_WRAPPER`,
with `CARGO_INCREMENTAL=0` and the cache in
`~/Library/Caches/Mozilla.sccache`. A missing tool is reported at configure;
a wrapper/server failure fails the build, even if the shell sets
`SCCACHE_IGNORE_SERVER_IO_ERROR=1`. A different explicit `RUSTC_WRAPPER`
requires disabling the option. Direct `cargo` commands retain the shell's
configuration. After changing a running sccache server's cache directory,
stop it once with `sccache --stop-server` before the next build.

Use `ccache --show-stats` and `sccache --show-stats` to inspect cache use.
sccache caches eligible library compilations; binaries, test harnesses,
procedural macros and other compilations that call the linker still run.
The pinned sccache's Rust keys also include the working directory and
Cargo's manifest paths: workspace crates in a different checkout may miss
even when registry dependencies hit. Its `SCCACHE_BASEDIRS` setting does
not normalize those Rust keys. Cache hits across checkouts therefore need
actual validation and are not guaranteed for every crate; see upstream's
[Rust limitations](https://github.com/mozilla/sccache/blob/v0.18.0/docs/Rust.md)
and [Rust key implementation](https://github.com/mozilla/sccache/blob/v0.18.0/src/compiler/rust.rs).

`MITCAD_CARGO_TARGET_DIR` (a path; empty by default) keeps cargo's builds
outside the build folder, so that a new build folder reuses the Rust
crates built before while its C++ tree starts clean (release builds:
a fresh build folder, a persistent cargo folder). Empty, Corrosion builds
the library in `<build>/cargo` and the crates' test fixtures in
`<build>/core/cargo-test`. Set, they go to separate subfolders:

| Folder | What |
|---|---|
| `<dir>/lib` | the library build (Corrosion: `mitcad_ffi`, `mitcad-release`) |
| `<dir>/test-debug` | `core.cargo_build` and `core.doctests` |
| `<dir>/test-release` | `core.cargo_build_release` and `core.doctests_release` |

Corrosion always gives cargo a `--target-dir` inside the build folder, so
configure makes `<build>/cargo` a link to `<dir>/lib`: a symbolic link, or
a directory junction on Windows (no privilege needed). Delete such a build
folder with a tool that does not follow links (`rmdir /s /q` on Windows,
not Windows PowerShell 5.1's `Remove-Item -Recurse`, which descends into
junctions). Configure refuses a real `<build>/cargo` folder left by a build
without the variable, needs a single-configuration generator (the Ninja
presets), and removes the link again when the variable is cleared. The
lists of test binaries stay in `<build>/core/cargo-test`. Builds sharing
the folder wait for each other on cargo's lock. cargo's fingerprints and
Corrosion's folder name (`<dir>/lib/core_<hash>`, a hash of the manifest's
path) depend on the checkout's path: reuse needs the same source path, or
everything builds again beside the old builds. The test builds' folders
are swept after each build (below); the library's folder only grows, and
its owner trims it (e.g. deletes it when it passes a size limit or when
`rust-toolchain.toml` changes).

### The crates' test builds: sweep, jobs, debug information, linker

cargo keeps every unit it has built in its target folder: each change of a
dependency's version, of the selected packages' features, of flags or
environment, of the toolchain or of the checkout's path builds the units
again under new hashes (`<name>-<hash>` in `deps/`, `.fingerprint/`,
`build/`) beside the old ones, and the test folder grew to tens of GB
(mitcad#796). Three things keep `<build>/core/cargo-test` (or
`<dir>/test-debug`, `<dir>/test-release`) near the size of one build:

- **Sweep.** After a successful `core.cargo_build` /
  `core.cargo_build_release`, `core/cargo-tests.cmake` reads the units the
  build named in its JSON messages (every `compiler-artifact`, built or
  fresh, and `build-script-executed`) and removes from that profile's
  folder (`debug/` or `release/` under `CARGO_TARGET_DIR`) what they do not
  name: `deps/` files and folders `<name>-<hash>.*` of other hashes,
  `.fingerprint/` and `build/` folders of other hashes, and the
  `incremental/` sessions of crates no longer built (and a crate's oldest
  sessions beyond its number of units). It logs the count and size by
  kind. Programs' files and fingerprints stay (cargo's messages name a
  program only by its copy outside `deps/`), as does anything written after
  the build started. Nothing the build used is removed, so the next build
  of the same sources compiles nothing. A build that compiled nothing and
  named the same units as the last sweep (`swept-<profile>.txt` in
  `CARGO_TARGET_DIR`) is not swept again: in a bundle check the crates'
  tests are built on a node first, and `core.cargo_build` then read the
  whole folder for nothing (mitcad#7417). `MITCAD_CARGO_SWEEP=0` in the
  environment turns the sweep off; do that when several checkouts share
  one `MITCAD_CARGO_TARGET_DIR`, as each build would otherwise remove the
  others' units.
- **Jobs by memory.** Unless `CARGO_BUILD_JOBS` is set, the test builds
  run one cargo job per 2.5 GiB of the memory available when the build
  starts (at least one, at most the logical cores;
  `MITCAD_CARGO_JOB_MIB` changes the 2.5 GiB): a rustc job of these builds
  (a large crate, or a test binary's link) takes up to about 2.5 GiB, and
  a job per core ran a Windows VM of 10-19 GB out of memory once the
  crates were split. On Linux a memory limit of the build's cgroup
  (check-all's slice, mitcad-testrun's scopes) counts as well.
  `check-all.sh` sets `CARGO_BUILD_JOBS` itself unless the caller did
  (mitcad#2844): half the cores, at most 8, and at most one per 3 GiB of
  the memory available when the check starts (MemAvailable, or the
  check's memory limit when that is smaller; `MITCAD_CARGO_JOB_MIB`
  changes the 3 GiB), at least one; its log's head prints the count
  (`== cargo jobs <n>`). A caller that fixes `CARGO_BUILD_JOBS` (a release
  script, a job queue) overrides both counts, so leave it unset there
  unless the machine needs fewer: 12 fixed jobs peaked at 21.6 GB and
  were killed for memory beside the machine's other work.
- **Fixed incremental setting.** `CARGO_INCREMENTAL` is part of the units'
  hashes, so one inherited from the shell built every MitCad crate a second
  time. The test builds and doctests set it themselves: on for debug, off
  for release (cargo's defaults), off for debug too with
  `-DMITCAD_CARGO_TEST_INCREMENTAL=OFF` (smaller folder, slower rebuilds of
  a changed crate) or with the Rust compiler cache. A `CARGO_INCREMENTAL`
  in the shell no longer affects them. Other variables that change the
  hashes, `RUSTFLAGS` and `CARGO_PROFILE_*` / `CARGO_BUILD_*` among them,
  are still taken from the environment: keep them the same between runs.
- **Optimisation.** The debug test builds compile Mitcad's crates at the
  dev profile's `opt-level = 1`, but the model at 0 (mitcad#3754) and
  `mitcad-cam` at 3 (mitcad#6058: its tests and the model's CAM tests plan
  and measure toolpaths), each a `[profile.test.package.<crate>]` of
  `core/Cargo.toml`, and `mitcad-fea` (mitcad#6549), `mitcad-flow` and
  `mitcad-airfoil` at 3, in the Debug application too
  (`[profile.dev.package.<crate>]`). For a crate that computes a lot and that the model or
  its tests are built on, this is cheaper than `RELEASE` in
  `mitcad_cargo_test`: it keeps the overflow checks and debug assertions
  and compiles nothing a second time, while `RELEASE` builds everything
  the crate's tests depend on again in the release profile.
- **Debug information.** `[profile.test]` in `core/Cargo.toml` keeps line
  tables only (`debug = "line-tables-only"`): panics and backtraces still
  show files and lines, while the test binaries, their `.pdb` files and
  their links shrink. The application's builds keep full debug information
  for the crash reports. `CARGO_PROFILE_TEST_DEBUG=true` builds the tests
  with full debug information for a debugger (as a second build; the
  sweep removes it after the next normal build). On Linux the debug
  builds split Rust's debug information into `.dwo` files
  (`CARGO_PROFILE_DEV_SPLIT_DEBUGINFO=unpacked`, top-level
  `CMakeLists.txt`), but the test builds do not
  (`CARGO_PROFILE_TEST_SPLIT_DEBUGINFO=off`, same place, mitcad#4765):
  with the split, each incremental session hard-links the reused codegen
  units' `.dwo` files into `deps/` under a new per-session name while the
  binaries keep referencing the first one, so a check folder's
  `core/cargo-test` piled up about 100,000 `.dwo` names that nothing
  removed. The test binaries carry their debug information inline instead
  (about 43 MB larger each); gdb and backtraces keep files and lines. The
  crates' examples and the programs that integration tests run are built
  by the same cargo run on the `dev` profile, and they kept
  piling up `.dwo` names in `examples/` (hundreds to over a thousand a
  day); the test build's environment (`core.cargo_build` and
  `core.doctests` in `core/CMakeLists.txt`) therefore sets
  `CARGO_PROFILE_DEV_SPLIT_DEBUGINFO=off` too, for the test build folder
  only (mitcad#4907): the library build keeps `unpacked`. The
  setting is not in `core/Cargo.toml` because rustc on Windows accepts
  only `packed` there; Windows and macOS keep their defaults. The first
  test build after the change builds every unit once more (the profile
  setting is part of the units' hashes), and the sweep removes the old
  units with their `.dwo` files from `deps/`; it does not look into
  `examples/`, where the `.dwo` files from before the change stay until
  someone removes them by hand.
- **Linker (Linux, mitcad#2844).** The test binaries (about 40, a few
  hundred MB each, each linked with all its dependencies) and the
  doctests link with mold when the configure finds `ld.mold`
  (`~/.local/opt/mold/bin`, which `tools/dev-env/install-mold.sh` and
  `setup-user.sh` fill with the version pinned in `versions.sh`, or on
  `PATH`), else with the system's `ld.lld`, else with the toolchain's
  default (rust-lld on x86-64 since Rust 1.90, GNU ld on aarch64).
  `-DMITCAD_RUST_TEST_LINKER=auto|mold|lld|default` chooses (default
  `auto`); the configure prints "Rust test builds link with …". It goes to
  the test builds and doctests only, as `-C link-arg=-fuse-ld=<kind>`
  (and `-B<folder>` where that folder is not on `PATH`) in their
  `RUSTFLAGS` and `RUSTDOCFLAGS`, after a `RUSTFLAGS` of the configure's
  environment; `core.cargo_build`'s log prints them. The C compiler rustc
  links through needs `-fuse-ld=mold`, which GCC has from 12.1 (Ubuntu
  24.04: GCC 13). The release packages are unchanged: Corrosion builds
  the Rust code as static libraries, which the C++ linker links, so a
  Rust linker would not change them. A changed choice builds the test
  units again once (`RUSTFLAGS` is part of their fingerprints).
  A machine set up before mold came in gets it with
  `tools/dev-env/install-mold.sh` run as the user (a Linux build root:
  `build-root.sh run --bind <checkout> <root> <home>
  <checkout>/tools/dev-env/install-mold.sh`, which installs it into the
  root's `<home>`), on every machine that builds the tests, then a
  configure; a configure that found no linker looks again each time, so
  the next check's configure takes it. Compare `core.cargo_build`'s time
  and peak in the test runner's table only on a warm build after that
  first full one.

### Links of the Rust library (Linux builds)

The C++ programs link the Rust code as one static library,
`<build>/core/libmitcad_ffi.a`. In a Linux debug build it is about
2.1 GB: with split-debuginfo `unpacked` each crate's rlib carries its
`.dwo` files as members, the static library takes them all (about 4,200
`.dwo` members, 1.2 GB, which the linker never reads; debuggers read the
`.dwo` files in cargo's `deps/` folder), and the 4,500 object members are
about 0.9 GB. Fourteen programs link it (the application, `mitcad-cli` and
twelve tests), and all of them become ready the moment the library is
built.

Each of those links with GNU `ld` charges about 1.5 GB to the build's
cgroup (`test_bridge`: 26-30 s, 1.8 GB peak RSS, of which 1.5 GB charged;
the application 62 s, 2.9 GB peak RSS). In mitcad#1441 two builds under systemd memory
limits started 22 such links at once; the memory went past the limits'
`MemoryHigh` with little swap allowed, and the kernel throttled every
`ld` in its reclaim instead of failing it: they ran at about 90 % CPU,
read nothing more and never finished. The same link of `test_bridge` in a
scope with `MemoryHigh=1200M` and no swap made no progress in 5 minutes;
with `MemoryHigh=1600M` it finished in 26 s. The library's size was not
the cause: GNU ld 2.46 links `test_bridge` against a copy of the library
padded to 3.2 GB (150,000 of its 267,000 symbol-table offsets past 2^31)
in the same 30 s, and without its `.dwo` members (0.93 GB) with the same
memory and 4 s faster.

In a release build (`linux-release`, `RelWithDebInfo`) the library is
1.5 GB, and each GNU `ld` takes about 4.5 GB. In mitcad#7109 eight of the
14 links ran at once beside the check script's tests, 33 GB together, and
the kernel killed one at the jobs' memory limit of 36 GB, which ended the
release build.

So a Linux Ninja build runs these links in a job pool of their own,
`mitcad_rust_link` (`cmake/RustLinkPool.cmake`; configure prints
"Links with the Rust library: 14 programs, 3 at once"). A debug build runs
three at a time, at most about 7 GB together (the application and two
tests), whatever the build's parallelism, instead of about 25 GB for all
fourteen. A fresh
`dev` build (`CMAKE_BUILD_PARALLEL_LEVEL=8`, in a 10 GB scope) linked all
fourteen against a 2.143 GB library in about 4 minutes after the library
was built.

Every other build type runs two at a time, about 9 GB together: a quarter
of the 36 GB that the release build, its compiles beside the links and the
check script's tests share. Three would take 13.5 GB, and the application's
link, the largest in a debug build, was not among those measured.

The other links and the compiles keep the build's parallelism: Ninja starts
them while a link waits for the pool.
`-DMITCAD_RUST_LINK_JOBS=<n>` changes the depth in either (0: no pool, every
link at once). Windows, macOS and other generators are unchanged.
`repo.rust_link_pool_rules` checks the numbers. The pool finds the programs
by their links (directly or through a library that links `mitcad_ffi`),
whatever the linker, so a new program that links the bridge joins it without
a change here. With the shared core (below) only two links take the library:
the shared core's and the application's.

The library in `<build>/core` is a hard link to the file cargo built in
`<build>/cargo` (mitcad#7757, `cmake/RustLibraryLink.cmake`; Linux and macOS
hosts with a single-configuration generator). Corrosion copies it there,
which wrote the whole library a second time in every build that changed Rust
code: 6.8 GB in a debug build of December 2026. When such a copy ran beside a
bundle check's UI tests, the shared file server held them: twice on
28.12.2026 nine and twelve tests on several hosts came 69 to 79 s late
(`ui-fillet-mid-radii`, 10 s, took 101 s), and went on when the copy and the
link after it had ended. `cmake/LinkOrCopy.cmake` makes the link: a library
with the same contents stays as it is, a new one gets the time of now, so that
the programs are linked again, and where the file system has no hard links
(cargo's folder on another disk) it is copied as before.
`repo.rust_library_link` checks it.

### The shared core of the Linux debug builds

With `MITCAD_SHARED_CORE` (mitcad#2042, `cmake/SharedCore.cmake`) the Rust
library, the bridge and the geometry layers are linked once, into
`<build>/core/libmitcad-core.so`, and `mitcad-cli`, the test programs and the
tools over the geometry link that library instead of a copy of their own. It
is on in the `linux-debug` preset, and so in `dev`. The application is linked
statically in every build, as it is released. No release has the shared core:
the option is off by default, and a configure stops when it is on for Windows,
macOS, a build type other than `Debug` or a release
(`MITCAD_RENDER_REQUIRED_DEVICES` naming CUDA).
`-DMITCAD_SHARED_CORE=OFF` gives the static programs back.

- **A program's CMake lists do not change.** It names `mitcad_ffi`,
  `mitcad_geometry`, `mitcad_geometry_io` or `mitcad_geometry_analysis` as in
  a release build. At the end of the configure each name is replaced by its
  `<name>_shared`: the same headers and OCCT toolkits, and the shared library.
  A header of a library the program does not name is not found in either
  build. Configure prints how many programs link the library, and stops when
  one would link a static part of the core beside it (through a static library
  of its own): two copies in one process would have two states.
- **What it exports** is the bridge and the geometry facade, by the list
  `cmake/shared-core.map`: the C++ namespaces `mitcad` and `rust` (cxx) and
  the Rust library's own C functions (`mitcad_*`). The Rust crates and the C
  libraries they carry stay inside. C++ that a program calls therefore belongs
  in the namespace `mitcad`; a function outside it is an undefined symbol at
  the program's link. A new C function of `core/ffi` that C++ calls without
  the bridge is also named at the library's link options (`-u`).
- **A change inside the core** (a `.cpp` file or a crate) links the library
  again and of the programs only `mitcad-cli`, whose file so stays newer than
  the sources it was built from (`LINK_DEPENDS_NO_SHARED` on the others). A
  file copied out of the build folder needs the library beside it
  (`LD_LIBRARY_PATH`), as it needs OCCT's. A changed header compiles,
  and so links, the programs that include it. A function that is declared but
  no longer defined shows as `undefined symbol` when the program starts.
- **The scoped check** still knows what each program is built from: the
  program keeps a dependency on every library it names, and the selection does
  not go through the shared library ([the check script](#the-check-script)).

`repo.shared_core_rules` checks the refusals and the replacing on made-up
values, `repo.shared_core` the built files: the programs hold no copy of the
core, the application does not need the library, nothing else is exported.
`tools/link-report.py <build folder>` prints the links' times and the
programs' sizes of a build folder, for a comparison before and after.

### macOS allocator experiments

The pinned OCCT 8.0.1 defaults to `USE_MMGR_TYPE=NATIVE`. In this build,
`Standard::Allocate` calls `calloc`, and `Standard::AllocateOptimal` calls
`malloc`; `MMGT_OPT` does **not** select an allocator. Its environment
variable is read only when OCCT is compiled with `USE_MMGR_TYPE=FLEXIBLE`.
That configuration maps `MMGT_OPT=0` to the system allocator, `1` to OCCT's
pool and `2` to the scalable allocator. The last option requires `USE_TBB`:
without it, OCCT's scalable-allocation calls fall back to the system
allocator. Inspect the actual build cache and
[`Standard.cxx`](https://github.com/Open-Cascade-SAS/OCCT/blob/V8_0_1/src/FoundationClasses/TKernel/Standard/Standard.cxx)
before comparing settings. A changed environment variable alone is not
evidence that the allocator changed.

Keep experimental libraries in a separate prefix. Verify the loaded
`TKernel` and `Standard::GetAllocatorType()` after the first OCCT allocation.
A process-wide malloc replacement is a different experiment: inspect
`malloc_zone_from_ptr`/`malloc_get_zone_name` on ordinary and OCCT allocations
as well as the loaded libraries. For mimalloc, also check heap membership
with `mi_is_in_heap_region`. Its upstream
[macOS override instructions](https://github.com/microsoft/mimalloc/blob/v3.5.3/readme.md#dynamic-override-on-macos)
use a shared library; loading it successfully alone does not prove that
allocations reached it.

Use a fixed optimized CLI and one synthetic design, for example the saved
`tools/cli/tests/perf_join_pattern.json` fixture. Run each candidate in a
fresh process with `info <design> --timings`, without a result store. Report
the feature recompute times separately from process wall time and peak
resident memory (`/usr/bin/time -l` on macOS reports the latter in bytes).
The CLI's `--timings` report does not measure viewport meshing or display.
`MITCAD_TEST_ONLY` selects `guarded` geometry tests by a name substring,
and in the geometry's bundled tests (`test_geometry_<bundle> <test>`) the
test functions by their whole names (`geometry/tests/test_only.hpp`, a
comma-separated list, mitcad#2310);
`test_geometry --part <name>` runs one part of the suite (`--list` names
them; each is the ctest `geometry.suite.<name>`, mitcad#832). The long
thread and sweep groups are numbered parts of about equal time
(`thread.1`-`thread.3`, `sweeps.1`-`sweeps.5`, mitcad#870); a test of a
second or more prints its time, for moving a test between them.
Legacy groups that call their cases directly still run, so inspect the
test entry point before treating a filtered invocation as one isolated
case. Keep workload, compiler flags, thread
limits and successful assertions equal across candidates. No allocator is
adopted merely from these setup checks; timings, memory and allocation
failure handling decide whether a replacement is worth shipping.

The bounded comparison on 24 October 2026 used a physical M1 Max
(10 CPU cores, 32 GiB), macOS 27.0.1 (26A434), AppleClang 21.0.0 and
the optimized 0.26.0 CLI/geometry binaries at `378aec0c`. Each row is the
median of five fresh processes; the candidate order rotated between
repetitions and no build ran concurrently. The design was the synthetic
90-pin join fixture above. The geometry workload was `test_geometry` with
`MITCAD_TEST_ONLY=test_the_check_where_changed_gives_the_whole_checks_answer`:
the perforated-plate case from `test_large_bodies.cpp` plus the legacy
groups that do not use `guarded` (996 input-checked operations in total).
Its time and RSS include those groups, not just the plate. RSS is the median of
each process's maximum resident size, in MiB.

| Allocator | Recompute ms | CLI wall s | CLI RSS MiB | Geometry wall s | Geometry RSS MiB |
| --- | ---: | ---: | ---: | ---: | ---: |
| Shipped native/system | 547.9 | 0.71 | 75.38 | 7.02 | 185.48 |
| Native + mimalloc 3.5.3 override | 526.0 | 0.70 | 77.98 | 6.74 | 190.34 |
| FLEXIBLE, system (`0`) | 562.0 | 0.73 | 77.41 | 7.07 | 185.41 |
| FLEXIBLE, OCCT pool (`1`) | 855.9 | 1.04 | 91.47 | 11.04 | 217.27 |
| FLEXIBLE, TBB (`2`) | 553.2 | 0.72 | 79.84 | 7.06 | 182.59 |

The separate FLEXIBLE TKernel used the same patched OCCT 8.0.1 source,
arm64, deployment target 14.4 and `-O3`, with TBB 2023.1.0 enabled.
Only that uninstalled TKernel was substituted; the three FLEXIBLE rows
share the identical binary. Enabling TBB also changes OCCT's parallel
runtime, so comparisons with the shipped non-TBB binary are not solely
allocator comparisons. Loaded-library and allocator-type probes verified
all three selections. The mimalloc override was pinned to the existing
vcpkg baseline and its source hash; probes of ordinary, aligned and OCCT
allocations verified the mimalloc zone and heap membership in the actual
CLI process. Diagnostic probes were absent from the timed runs.

The pinned TBB malloc proxy loaded and registered a `tbbmalloc` zone on
this OS, but ordinary and OCCT allocations still used `DefaultMallocZone`.
That ineffective process-wide override is excluded from the table; it is
different from the verified FLEXIBLE/TBB row.

Decision: retain the system allocator. The pool is slower and larger;
TBB brings no speed gain here. Mimalloc improves feature recompute and
the geometry case by about 4%, but CLI wall time changes by only 0.01 s
and median RSS increases in both workloads. The geometry maximum RSS
across the five runs rises from 187.95 to 200.28 MiB. This narrow benefit
does not justify adding a process-wide shipped allocator and its
packaging/failure-handling obligations. All 50 timed workload invocations
completed successfully. No dependency, allocator, out-of-memory policy
or package signature was changed. These are synthetic workload results,
not a corpus, viewport-meshing or rendering speedup claim.

## macOS: bundle and UI

- macOS uses the shared Qt UI only (owner 6.11.2026,
  [macos-shared-qt.md](macos-shared-qt.md)): the macOS presets
  (`macos-debug`, so the VM's `dev`, and `macos-release`) set
  `MITCAD_MACOS_SHARED_QT_UI=ON`, and `MITCAD_MACOS_NATIVE_UI=ON` is a
  configure error: the AppKit frontend is not built until native UI work
  resumes ([native-macos-ui.md](native-macos-ui.md) keeps its design and
  state). `#ifdef Q_OS_MACOS` is for behaviour the system or the keyboard
  needs; the 0.48 macOS presentation is under `MITCAD_MAC_UI`, built only
  with `-DMITCAD_MACOS_SHARED_QT_UI=OFF` for comparison.
- The macOS UI tests (`app.ui-macos*`) run the Qt frontend; run GUI tests
  in the isolated VM, where `macos_desktop` lets one at a time hold the
  window server. The macOS release check is `tools/release-check-macos.sh`
  ([macos-shared-qt.md](macos-shared-qt.md#release-check)).
- The app is a `MACOSX_BUNDLE` (`mitcad.app`) with
  `app/packaging/macos/Info.plist.in`. `MITCAD_BUNDLE_ID` (default
  `fi.nocodo.mitcad`) is a placeholder that a later release changes to
  `org.mitcad.Mitcad`; the updater accepts that one already. The settings
  are in the domain `org.mitcad.Mitcad`, brought over from the earlier one
  at the first start (`app/platform/StoredSettingsMove.hpp`). A settings
  domain and a bundle identifier must never differ only in case: they
  share one file and lose settings. `Mitcad.icns` is built
  by `mitcad-iconset` and `iconutil` from the shared artwork in `app/branding/`.
  The icon uses `mitcad-small.svg` below 64 physical pixels and `mitcad.svg`
  at 64 pixels and up.
- `cmake --install <build> --prefix <dir>` deploys Qt with `macdeployqt`,
  copies the vcpkg dylibs into `Contents/Frameworks` and the licence texts
  into `Contents/Resources/licenses`.
  It also installs the render worker `mitcad-render` (every build has it)
  in `Contents/MacOS`, its dependencies and Open Image Denoise's
  runtime-loaded CPU/BNNS and Metal modules in `Contents/Frameworks`, and their licence
  texts. The complete Cycles Metal runtime source tree is installed in
  `Contents/Resources/cycles/source`. `setup-macos.sh` prepares the pinned
  CPU and Metal rendering and denoising dependencies using
  `tools/dev-env/build-cycles-macos.sh` in the guest;
  see [rendering.md](rendering.md#macos).
- `tools/package-macos.sh [build dir]` installs, signs ad hoc, checks and
  makes a `.dmg`. Developer ID signing (`MITCAD_SIGN_IDENTITY`) and
  notarisation (`MITCAD_NOTARY_PROFILE`) need an Apple Developer account.
  The Finder's Quick Look thumbnail extension
  (`Contents/PlugIns/MitCadThumbnails.appex`, mitcad#1696) is signed again
  after the deep signature with its own entitlements (the App Sandbox,
  `app/packaging/macos/QuickLookThumbnails.entitlements`), then the
  application around it.
- `tools/check-bundle-macos.sh <Mitcad.app>`: only system and bundled
  libraries linked, relative rpaths, arm64 everywhere, and `Info.plist`,
  icon, licence texts, the complete Metal source manifest, the
  `libqmacstyle` style plug-in
  (without it Qt falls back to its own cross-platform style) and the
  sandboxed Quick Look thumbnail extension for `.mitcad` present, and
  the bundle's program reading the chat's WebP and PDF references
  (`mitcad --chat-references`, mitcad#5480) and gamepads
  (`mitcad --gamepads`, mitcad#7318).
- `app/platform/macos/*.mm` is Objective-C++ with ARC, linked with AppKit,
  as warning-free as C++ (`mitcad_warnings`); AppKit calls newer than 14.4
  are guarded with `@available`.
- `--chrome=docked|floating` tries both layouts; the log's
  start-up lines say which was chosen. In the VM, look with the test
  driver (`MITCAD_TEST_INPUT`, `TestDriver.hpp`): `screenshot` and
  `screenshot-dialog` grab widgets, `screenshot-tooltip` the tooltip on
  show (after `tooltip-logged`; its text logged as `Tooltip shown: …`,
  which `wait-log` reads), `screenshot-screen` the composed windows;
  `screenshot-screen` saves the app's own windows as the window server
  shows them (no Screen Recording permission; software GL may be blank
  there, so glass is checked on hardware:
  [checklist](macos-trackpad-checklist.md)). `screencapture` and
  `osascript` do not work over SSH. Check both appearances
  (`defaults write -g AppleInterfaceStyle Dark`, `defaults delete -g
  AppleInterfaceStyle`) and restore light.

## Tools downloaded from releases

Build tools that are neither Ubuntu nor winget packages are downloaded
from a pinned GitHub release and checked against GitHub's published
SHA-256 digest. None is linked into MitCad; only the AppImage runtime is
shipped.

| Tool | Script, folder | Release asset | SHA-256 |
|---|---|---|---|
| ccache 4.14.1 for Windows | `setup-ccache-windows.ps1`, `C:\dev\ccache` (`-Dir`) | https://github.com/ccache/ccache/releases/download/v4.14.1/ccache-4.14.1-windows-x86_64.zip | `6219f3865ca59aec41ee4b678df171d5d35855ecb2b6dbbbd20690b3a68af7b4` |
| ccache 4.14.2 for macOS (universal) | `setup-macos.sh`, `~/.local/bin` | https://github.com/ccache/ccache/releases/download/v4.14.2/ccache-4.14.2-darwin.tar.gz | `cf240009630b605b775c7c5c7b7105a3b196c79f31af322c1557969aa28003fc` |
| sccache 0.18.0 for Apple Silicon | `setup-macos.sh`, `~/.local/bin` | https://github.com/mozilla/sccache/releases/download/v0.18.0/sccache-v0.18.0-aarch64-apple-darwin.tar.gz | `308184519b646f5125289e8515b36f6ca65a13a041923994aebe702348674e8e` |
| linuxdeploy 1-alpha-20251107-1 | `install-appimage-tools.sh`, `~/appimage-tools` | https://github.com/linuxdeploy/linuxdeploy/releases/download/1-alpha-20251107-1/linuxdeploy-x86_64.AppImage | `c20cd71e3a4e3b80c3483cef793cda3f4e990aca14014d23c544ca3ce1270b4d` |
| linuxdeploy-plugin-qt, continuous build of 22 August 2026 | `install-appimage-tools.sh`, `~/appimage-tools` | https://github.com/linuxdeploy/linuxdeploy-plugin-qt/releases/download/continuous/linuxdeploy-plugin-qt-x86_64.AppImage | `cfc1055b2b9dbc08412b579f20990b7b41a17b61beaa5847dc9477c96c9e9617` |
| appimagetool 1.9.1 | `install-appimage-tools.sh`, `~/appimage-tools` | https://github.com/AppImage/appimagetool/releases/download/1.9.1/appimagetool-x86_64.AppImage | `ed4ce84f0d9caff66f50bcca6ff6f35aae54ce8135408b3fa33abfc3cb384eb0` |
| ISPC 1.31.0 (compiles Open Image Denoise) | `build-cycles.sh`, `<prefix>/src` | https://github.com/ispc/ispc/releases/download/v1.31.0/ispc-v1.31.0-linux.tar.gz | `d74089c835e10fd7e2c4b9225ced38b87d1fb53d35c7ceabd48cdf035da11b11` |
| ISPC 1.31.0 for Apple Silicon (compiles Open Image Denoise) | `build-cycles-macos.sh`, `<prefix>/src` | https://github.com/ispc/ispc/releases/download/v1.31.0/ispc-v1.31.0-macOS.arm64.tar.gz | `eac8009da38d41074d0adcf1fad4a3412fc9644a81ee5a49efeb07eac505b6ec` |
| sccache 0.18.0 for Linux aarch64 | `setup-user.sh`, `~/.local/bin` | https://github.com/mozilla/sccache/releases/download/v0.18.0/sccache-v0.18.0-aarch64-unknown-linux-musl.tar.gz | `2b3284d5da3b46a47dc4229e75bb7b88ac4aa99c8d754fb7d2f84997e5a4354a` |
| linuxdeploy 1-alpha-20251107-1 for aarch64 | `install-appimage-tools.sh`, `~/appimage-tools` | https://github.com/linuxdeploy/linuxdeploy/releases/download/1-alpha-20251107-1/linuxdeploy-aarch64.AppImage | `620095110d693282b8ebeb244a95b5e911cf8f65f76c88b4b47d16ae6346fcff` |
| linuxdeploy-plugin-qt for aarch64, continuous build of 22 August 2026 | `install-appimage-tools.sh`, `~/appimage-tools` | https://github.com/linuxdeploy/linuxdeploy-plugin-qt/releases/download/continuous/linuxdeploy-plugin-qt-aarch64.AppImage | `d5b5a9020065cefda8c7af7c9500f686b23640eac50c88201a81752c6ee2e49c` |
| appimagetool 1.9.1 for aarch64 | `install-appimage-tools.sh`, `~/appimage-tools` | https://github.com/AppImage/appimagetool/releases/download/1.9.1/appimagetool-aarch64.AppImage | `f0837e7448a0c1e4e650a93bb3e85802546e60654ef287576f46c71c126a9158` |
| ISPC 1.31.0 for Linux aarch64 (compiles Open Image Denoise) | `build-cycles.sh`, `<prefix>/src` | https://github.com/ispc/ispc/releases/download/v1.31.0/ispc-v1.31.0-linux.aarch64.tar.gz | `660ccac47ff7e0980b89b00a3ebd70201acf55f9e816c127fc28e868ab456193` |
| mold 3.0.0 (links the crates' test builds) | `install-mold.sh`, `~/.local/opt/mold` | https://github.com/rui314/mold/releases/download/v3.0.0/mold-3.0.0-x86_64-linux.tar.gz | `6c90d4a474c7c0409dfb575be03a5345878ac14fdba18de8b40fa58c60121189` |
| mold 3.0.0 for Linux aarch64 (links the crates' test builds) | `install-mold.sh`, `~/.local/opt/mold` | https://github.com/rui314/mold/releases/download/v3.0.0/mold-3.0.0-aarch64-linux.tar.gz | `52c759d3689babaea4c42af2f31062a74ab83e17ffb5a8090232534c67b70577` |

The aarch64 rows are for [Linux on 64-bit ARM](#linux-on-64-bit-arm-aarch64);
the scripts pick the row of the machine's architecture (`uname -m`).

`build-cycles.sh --cuda` (mitcad#50; `setup-user.sh` passes it unless
`MITCAD_RENDER_CUDA=0`) fetches the CUDA compiler's
components (`cuda_nvcc` 12.9.86, `cuda_cudart` 12.9.79, `cuda_cccl`
12.9.27 of CUDA 12.9.1) from
https://developer.download.nvidia.com/compute/cuda/redist/ and checks
them against the SHA-256 digests NVIDIA lists in `redistrib_12.9.1.json`
there (pins in `versions.sh`); when no GCC of version 14 or older is
installed, it unpacks the distribution's `g++-14` packages
(`apt-get download`). `build-cycles.ps1 -Cuda` (mitcad#202;
`setup-windows.ps1` likewise) fetches the same components' Windows
archives (`CUDA_*_WINDOWS_SHA256`, from the same JSON) and uses MSVC as
the host compiler. All are build tools only; see
[rendering.md](rendering.md#building).

`--hip` and `--oneapi` (`-Hip`, `-OneApi`; mitcad#7165, passed likewise)
fetch AMD's compiler and the open source DPC++, pinned in `versions.sh`:
the ROCm 7.2.1 packages `rocm-llvm`, `rocm-device-libs`, `hipcc` and
`hip-dev` from https://repo.radeon.com/rocm/apt/7.2.1/ (the digests of its
package list), on Windows AMD's wheel `rocm_sdk_core` 7.11.0 from
https://repo.amd.com/rocm/whl/ (no published digest; the pin is of the file
as fetched); DPC++ 6.3.0 from https://github.com/intel/llvm/releases and
Level Zero 1.32.0 from https://github.com/oneapi-src/level-zero/releases
(GitHub's digests). AMD's are build tools only; of DPC++ the SYCL runtime
ships with MitCad ([licence policy](#licence-policy)).

QtKeychain (BSD-3-Clause; the live updates' credentials in the system's
keychain, mitcad#89) is built by CMake on every platform from its release's
source archive (`cmake/Keychain.cmake`, FetchContent as for Corrosion),
pinned in `versions.sh` (`QTKEYCHAIN_VERSION` 0.17.0, `QTKEYCHAIN_SHA256` of
https://github.com/frankosterfeld/qtkeychain/archive/refs/tags/0.17.0.tar.gz),
as a static library against the build's Qt: the packages carry no library
of its own, only its licence text. On Linux it needs Qt's D-Bus module and
libsecret's headers (`libsecret-1-dev`); libsecret itself is loaded at run
time when the system has it, so MitCad starts without it.

`build-cycles.sh` also builds the render worker's libraries from pinned
sources (`versions.sh`): Open Image Denoise 2.5.1's source release
(SHA-256 `e71fd043…c36`) and Cycles at tag v5.2.0 (commit `3b97e190…`);
see [rendering.md](rendering.md#building). Those are linked; ISPC is not.
On Windows `build-cycles.ps1` does the same with MSVC and reads the pins
of `versions.sh`; it takes ISPC's Windows release (SHA-256
`9a187938…140a`, `ISPC_WINDOWS_SHA256`); see
[rendering.md](rendering.md#windows).

linuxdeploy-plugin-qt publishes digests only for its continuous build, so
the check fails whenever it is rebuilt; update the digest in the script.
The tools are extracted (`--appimage-extract`, no FUSE). The AppImage
runtime is taken from the start of appimagetool's own AppImage (with its
update-information and signature sections cleared), so packing downloads
nothing.

An internal test build of the MitCad Cloud branch (version marked
`-cloud-test` with `MITCAD_VERSION_SUFFIX`, never published) is made with
these packaging tools as [tools/cloud-test-build.md](../tools/cloud-test-build.md)
describes.

## Windows installer

Built in the VM from a release build with CPack
([cmake/Packaging.cmake](../cmake/Packaging.cmake)):

```bat
tools\dev-env\msvc.cmd cmake --build --preset dev --target package
powershell -ExecutionPolicy Bypass -File tools\installer-windows-test.ps1 -MesaDir C:\dev\mesa\bin
```

`package` writes `mitcad-<version>-windows-x64.exe` (NSIS 3) and the same
files as a `.zip`. The installer script is our own,
[packaging/windows/NSIS.template.in](../packaging/windows/NSIS.template.in)
(CPack finds it through `CPACK_MODULE_PATH`). It runs as the user
(`RequestExecutionLevel user`) and installs either

- **just for me** (the default): into `%LOCALAPPDATA%\Programs\Mitcad`,
  with the Start menu shortcut, the `.mitcad` file type with Explorer's
  thumbnail handler (mitcad#1695) and preview handler (mitcad#7908), both in
  `mitcad-thumbnails.dll`
  ([filetype.nsh](../packaging/windows/filetype.nsh): their COM classes in
  the 64-bit view), MitCad under Open with for the files it imports
  (`OpenWithProgids` naming `Mitcad.Import`, mitcad#2527; their defaults
  stay), the crash module `mitcad-crash.dll` for Windows Error Reporting
  (mitcad#7060) and the uninstall entry under `HKCU`; no administrator
  rights, so no UAC prompt;
- **for all users:** into `Program Files\Mitcad`, registered under `HKLM`
  (32-bit view, as earlier releases). Only this choice asks for elevation:
  the installer starts itself again elevated (`runas`) with `/AllUsers
  /Elevated`.

The page *Choose Users* after the licence offers the choice; it starts on
*For all users* only when MitCad is installed for all users and not for
the current user.
An earlier version in the same scope is uninstalled first (its own
uninstaller, silently, in place). Silent installs: `/S` installs just for
the current user, `/S /AllUsers` for all users (`/CurrentUser` says the
default explicitly), and `/D=<dir>` (last, without quotes) sets the folder
in both. A silent install whose `/D` is the folder of the installation
for all users, which is what the updater of an earlier release runs,
stays for all users. The installer writes the scope into
`<dir>\installation.ini` (`[Installation]`, `Scope=user` or `all`), which
the uninstaller and the [automatic updates](updates.md) read; an
installation without it is an earlier release's, which was for all users.
The uninstaller removes the files and the keys of its own scope only;
for all users it elevates as the installer does.

No file is replaced while a program from the installation runs
(mitcad#1454). A running program keeps its executable and its DLLs
locked, and an update that skipped them once left a new `mitcad.exe` with
the previous release's OCCT DLLs (an MCP bridge, `mitcad-cli mcp
--connect`, loads all of OCCT and ran for days). Before the earlier
version is uninstalled, the installer lists the processes whose program
is in the installation folder (`K32EnumProcesses`,
`QueryFullProcessImageNameW` through the System plugin), asks the MCP
bridges among them to end (each waits on the event
`Local\MitcadBridgeQuit-<pid>`, [app/update/RunningPrograms.hpp](../app/update/RunningPrograms.hpp))
and gives everything up to five seconds. With pages, what still runs is
named in a task dialog (`XPStyle on` for the common controls 6; a message
box with *Yes*, *No* and *Cancel* without them), with *End Them*, *Retry*
and *Cancel* (back to the folder page), mitcad#1584: *End Them* ends the
programs from `bin` of the installer's session except `mitcad.exe`
(`TerminateProcess`) and asks each MitCad to close as quitting it does
(`WM_CLOSE` to its first design window, titled `<design> - MitCad
<version>`), so that MitCad asks about unsaved changes; a MitCad that
still runs then is named with *End Anyway*, which ends it too. A silent
install ends with exit code 3 and changes no file, and ends no program,
unless `/EndPrograms` is given: the updater passes it only after the
person chose *End Them and Install* ([updates.md](updates.md)), and the
installer then ends the programs from `bin` of its session except
`mitcad.exe` first, with its own rights (elevated for all users; the
elevation passes the switch on). `AllowSkipFiles off`:
a file that cannot be written is never skipped (*Retry* or *Cancel*; a
silent install aborts). Exit codes: 0 done, 1 cancelled, 2 aborted (also
when the earlier version could not be uninstalled or a file could not be
written), 3 programs from the installation are running (silent; nothing
changed; with `/EndPrograms`, programs it could not end, such as a
MitCad or another session's program), 4 `/AllUsers` given to an installer
that installs only for the current user (a trial's,
[A trial package](#a-trial-package); nothing changed), 740 elevated but still without
administrator rights, 1223 elevation refused.

Explorer's processes are no programs from `bin`, but they may hold
`mitcad-thumbnails.dll` and the Visual C++ runtime DLLs it loads from `bin`
(`msvcp140.dll`, `vcruntime140.dll`, `vcruntime140_1.dll`). The installer and
the uninstaller move each held one aside first
(`MitcadThumbnailsMoveAside`, mitcad#7908): renamed to `.old`, or to the next
free of `.old1`, `.old2` and so on while an earlier one is held too, and
deleted at the next install or uninstall that finds it free. Left in place,
such a file would stop a silent install (exit code 2) after the earlier
version was uninstalled and before the file type is registered.

`mitcad.exe` and `mitcad-cli.exe` check at start-up that the OCCT DLLs
they loaded are the ones they were built with
([app/update/InstallationCheck.cpp](../app/update/InstallationCheck.cpp)):
the build ([cmake/OcctBuildStamp.cmake](../cmake/OcctBuildStamp.cmake))
records the link time stamp and image size from each OCCT DLL's PE
header, and the loaded modules' headers must match. On a mismatch MitCad
names the DLLs and the programs still running from `bin`, asks to close
them and install again, and starts nothing else (exit code 3);
`mitcad-cli` prints the same and exits with 4. `MITCAD_SKIP_INSTALLATION_CHECK=1`
turns the check off, should it ever be wrong about an installation.

Contents: `bin` (executables, Qt, vcpkg DLLs,
VC++ runtime, `qt.conf`), `plugins` (via `windeployqt`), licences
(`LICENSE`, `THIRD-PARTY-NOTICES.txt`, `licenses\` with the font and every
vcpkg port's `copyright`), uninstaller. Never included: Mesa, Qt's
software OpenGL, PDBs. The render worker
`mitcad-render.exe` is installed with its DLLs (Open Image Denoise's too, its
CUDA device with `-Cuda`),
its CUDA and HIP kernels in `bin\cycles\lib` (a render prefix built with
`-Cuda -Hip`), the oneAPI kernels and the SYCL runtime in `bin` (`-OneApi`)
and the licences of Cycles (with cuew's, hipew's and the SYCL runtime's)
and Open Image Denoise
([rendering.md](rendering.md#windows)).

`tools/installer-windows-test.ps1` (ctest `app.installer-windows` once
the installer exists) checks that the installer asks for no elevation,
then in each scope (`-Scope both|user|all`) installs silently into a
folder of the test's own and checks the scope's registration (uninstall
entry, `installation.ini`, file type, the thumbnail and preview handlers'
registration with `test_thumbnail_handler --registered` getting thumbnails
and previews through it,
Start menu shortcut, nothing in the other scope). Just for the current user it checks the files, runs
`mitcad-cli`, `mitcad.exe --version`, `mitcad.exe --chat-references` (WebP
and PDF readable, mitcad#5480), `mitcad.exe --gamepads` (SDL 3 loads,
mitcad#7318) and the render worker (a test render,
`--list-devices`; the build's GPU kernels installed) with a system-only `PATH`,
checks that the installed `mitcad-updater.exe` does not run an installer
whose SHA-256 is not the given `--sha256`, or without one (mitcad#603),
checks files in use (mitcad#1454: with a `mitcad-cli mcp` from `bin`
running, the silent installer ends with code 3, ends nothing and no file
of `bin` changes; the updater asks whether to end it, and on *Cancel*
changes nothing and its log names `mitcad-cli.exe`; a running
`mitcad-cli mcp --connect` is asked to end and the install replaces every
file with the package's; mitcad#1584: the silent installer with
`/EndPrograms` ends a `mitcad-cli mcp` and installs, and the updater's
*End Them and Install* ends it and installs every file of the package;
the test answers the updater's task dialog by posting `TDM_CLICK_BUTTON`),
checks two updates in a row while other processes hold the handlers' DLL
(mitcad#7908: every file replaced, the handlers registered),
and, with `-MesaDir`, renders a screenshot and checks that *End Them and
Install* asks a MitCad with an unsaved design to close, which asks to
save and is not ended (*Cancel* then changes nothing); for all users it reinstalls with
only `/D=` as an earlier release's updater does. With `-MesaDir` it tests
the automatic update in both scopes ([updates.md](updates.md#tests);
`-NoUpdate` skips it) in a build configured with
`-DMITCAD_UPDATE_TEST_HOOKS=ON`; a build without it (the `dev` preset that
inherits `windows-release`) is checked to ignore the update tests'
variables ([updates.md](updates.md#the-test-hooks)). Then it uninstalls and checks that no key of that
scope is left. It changes the `.mitcad` file type under `HKCU` and `HKLM`
and replaces an installation of either scope: run it only in the VM.
Session 0 cannot show a UAC prompt, so the test runs with administrator
rights and the elevation itself is not exercised.

`app.ui-windows-tutorials-installed-scopes` (`tools/ui-tutorials-test.py
installed-scopes`, mitcad#3504; once the installer exists, with
`MITCAD_MESA_DIR` and the web browser component) installs this build's
installer silently in each scope in the installer's own folder, starts the
installed `mitcad.exe` as the installer's last page and as the Start menu
shortcut start it, opens the example tutorial, starts it again after it was
left and opens Component from Web in each run, prints each run's Windows
version read and its run line (a failed run's too, so that a refusal shows
which read failed), and uninstalls. Every run, and the installer just for
the current user, is started without administrator rights (Safer's normal
user level at medium integrity, `run_unelevated`), as a person's start is
by either route, also in the VM's elevated session; each started
process must be at medium integrity. In a build with `MITCAD_UPDATE_TEST_HOOKS` one more
run of each scope has no web browser component: it accepts the download
(the build's component, packaged, signed with a key made for the run and
served by `tools/update-test-server.py`; needs `openssl`) and opens the
tutorial right after it. It shares a
`RESOURCE_LOCK` with `app.installer-windows`. The elevated installer's
start through `explorer.exe` needs a desktop session and stays a check by
hand.

Signing a release: [updates.md](updates.md#signing-a-release).

### winget

The winget manifests of a stable release (mitcad#3301; package identifier
`MitCad.MitCad`, multi-file manifest: version, default locale, installer)
are generated from the templates in
[packaging/windows/winget](../packaging/windows/winget), never written by
hand per version:

```sh
python3 packaging/windows/winget/make-manifests.py --version <X.Y.Z> \
  --installer mitcad-<X.Y.Z>-windows-x64.exe --out build/winget
```

(`--sha256 <hex>` instead of `--installer` when the file is not at hand;
`--url` overrides the installer's address, which defaults to the GitHub
release's asset `.../releases/download/v<X.Y.Z>/mitcad-<X.Y.Z>-windows-x64.exe`;
`--release-date` defaults to today.) It writes
`build/winget/manifests/m/MitCad/MitCad/<X.Y.Z>/`, the layout of the winget
package repository, and refuses a pre-release version. ctest
`repo.winget-manifests` tests it. Submitting the manifests to the winget
package repository, and whether an installer without an Authenticode
signature goes there, is the owner's step.

What the manifests rest on (this section's installer above):

- `InstallerType: nullsoft`: winget passes `/S` and, when asked for a
  location, `/D=<dir>` itself. The two installer entries differ only in
  scope: `user` with `/CurrentUser`, `machine` with `/AllUsers` and
  `ElevationRequirement: elevatesSelf`, since the installer runs as the
  user and starts itself again elevated.
- `ProductCode: Mitcad` is the uninstall entry's key,
  `Software\Microsoft\Windows\CurrentVersion\Uninstall\Mitcad`
  (`CPACK_PACKAGE_INSTALL_REGISTRY_KEY` follows
  `CPACK_PACKAGE_INSTALL_DIRECTORY`), under `HKCU` for the current user and
  `HKLM` for all users, with `DisplayVersion` the version, `DisplayName`
  `MitCad <version>` and `Publisher` `MitCad developers`. winget matches
  an installation by that key and reads its version from `DisplayVersion`,
  so it finds an installation made by the installer by hand as well as
  one made by winget, and the scope from the hive.
- Exit codes: 1 and 1223 (elevation refused) are cancellations, 3 means
  programs from the installation are running and nothing was changed.

**MitCad's own updates and winget see the same installation.** The
updater ([updates.md](updates.md)) downloads the same installer asset,
checks its SHA-256 against the signed manifest and runs it with
`/S /CurrentUser /D=<dir>` or `/S /AllUsers /D=<dir>`, the folder and scope
of the running installation (`installation.ini`). The installer
uninstalls the earlier version of that scope and writes the same
uninstall entry again, so after an in-app update `winget list` shows the
new version and `winget upgrade` offers nothing. `winget upgrade` runs the
installer in the scope it found the entry in; without `/D` the installer
takes the folder registered in that scope, so it updates the same folder
the in-app updater would. The in-app update checks stay on in a
winget installation: both install the same signed release.

Icons: edit `app/branding/mitcad.svg` (64 px and up) and
`mitcad-small.svg` (below 64 px), then run `tools/make-icons.sh` in the
distro; the PNGs and `mitcad.ico` it writes are committed.

Not done yet: Authenticode signing (SmartScreen warns) and bundling the
licence texts of compiled-in Rust crates.

## Linux AppImage

`Mitcad-<version>-x86_64.AppImage` (`Mitcad-<version>-aarch64.AppImage`
on [64-bit ARM](#linux-on-64-bit-arm-aarch64)), built in the distro:

```bash
tools/dev-env/install-appimage-tools.sh            # once
cmake --build --preset dev --target appimage
```

The target ([cmake/AppImage.cmake](../cmake/AppImage.cmake),
[packaging/linux/make-appimage.sh](../packaging/linux/make-appimage.sh))
installs into `build/dev/appimage/AppDir` (executables, desktop file,
icons, licences incl. `packaging/linux/THIRD-PARTY-NOTICES.txt`), then:

- linuxdeploy copies needed libraries into `usr/lib` and gives every
  executable in `usr/bin` and every library an `$ORIGIN` RUNPATH, so
  none of them loads a system's Qt; its Qt plugin adds the X11 platform (GLX and EGL
  integrations), the Wayland platform with its shell, EGL and decoration plugins
  (`EXTRA_PLATFORM_PLUGINS`, mitcad#2031; `make-appimage.sh` copies the Wayland folders
  from Qt when the plugin leaves them out), image formats, SVG
  icons and TLS backends. glibc, libstdc++, X11/xcb, OpenGL and EGL, fontconfig
  and FreeType stay the system's, and so do GLib, libcups, Wayland's client libraries and the GPU
  drivers (`make-appimage.sh` excludes them for the Qt plugin too, through
  `LINUXDEPLOY_EXCLUDED_LIBRARIES`, and fails when one is in `usr/lib`).
  GLib (mitcad#1654): Insert › Component from Web's web browser component,
  loaded at run time from the user's data folder, takes libgobject and
  libgio from the system; with the build root's GLib 2.80 bundled, the
  system's libgobject ran on the bundled libglib, and on GLib 2.86 or newer
  the module did not load (`undefined symbol: g_string_copy`). Libraries
  nothing in the AppDir needs (those an excluded library needs, such as
  libmount of libgio) are removed; what is loaded by name (`--library`:
  libssl, Open Image Denoise's device modules) stays. `appimage-test.sh`
  loads the component in the running AppImage (`--browser`, or the build's
  `browser-component`).
- OpenSSL comes as a pair of one build (mitcad#954): the render worker
  links vcpkg's `libcrypto.so.3` (minizip-ng's), so `libssl.so.3` from
  the same folder goes in too, and Qt's OpenSSL TLS backend, which loads
  both by name at run time, finds them in `usr/lib` (libQt6Core's
  `$ORIGIN` RUNPATH) before the system's. With libcrypto alone it took the
  system's libssl on top of the bundled libcrypto, two OpenSSL builds in
  one process, and on some distributions no TLS at all. The bundled
  libcrypto's `ENGINESDIR` and `MODULESDIR`, vcpkg's install folder on the
  build machine (they follow the install prefix), are rewritten to
  `/nonexistent/…`, so no other OpenSSL's modules load into it;
  `OPENSSLDIR` stays `/etc/ssl` (the system's `openssl.cnf`), and Qt reads
  the system's CA certificates itself (Fedora's
  `/etc/pki/tls/certs/ca-bundle.crt` among them). Where the system's
  `openssl.cnf` does not load in the bundled OpenSSL (mitcad#1208: an
  option only the distribution's patched OpenSSL knows, such as
  openSUSE's `rh-allow-sha1-signatures`), MitCad loads the AppImage's own
  minimal configuration in its place (`usr/share/mitcad/openssl.cnf`,
  from `packaging/linux/openssl.cnf`; TLS 1.2 or newer) and logs
  `TLS: the system's OpenSSL configuration failed to load (<first
  error>); using the AppImage's own`; a configuration that loads is used
  as before ([app/update/OpenSslConfiguration.hpp](../app/update/OpenSslConfiguration.hpp)).
  The header of `make-appimage.sh` gives the reasons.
- The render worker `mitcad-render` goes in
  with its libraries (and Open Image Denoise's CPU device module) and
  their licences ([rendering.md](rendering.md#appimage)).
- ELF files are stripped
  ([packaging/linux/strip-elf-files.sh](../packaging/linux/strip-elf-files.sh)):
  each one with `.symtab` or `.debug_info`. The step stops with the file's
  name when `strip` leaves either (mitcad#7769); the ctest
  `repo.strip-elf-files` runs it with stand-ins for `readelf` and `strip`.
- appimagetool packs it with the pinned runtime. No AppImage update
  information and no GPG signature: MitCad's own manifest signature is
  what counts.

Release AppImages come from a `linux-release`-based preset, built on
**Ubuntu 24.04** (a 24.04 distro, VM or container: glibc 2.39), the
oldest supported system. The AppImage needs the glibc of the system it
was built on, so a release built on a newer distribution does not start
on 24.04 or the distributions based on it (mitcad#789); a newer Linux
host builds it in an Ubuntu 24.04 build root
([Linux on a newer host](#linux-on-a-newer-host)). Without FUSE run
it with `--appimage-extract-and-run`.

At each start the AppImage writes its desktop file (`Exec` = the
AppImage with `%f`, `MimeType=` with the types of the files MitCad opens
so that file managers offer it for them, mitcad#2527,
`StartupWMClass=Mitcad`, `TryExec`, `X-AppImage-Name` and
`X-AppImage-Version` for AppImage managers, merged into an entry already
there so that a manager's own keys stay, mitcad#2413) and icons into
`$XDG_DATA_HOME` if they differ, so docks show the icon, and with them
the file managers' thumbnails of designs (mitcad#1539): the bundled
`mitcad-thumbnailer`
copied to `$XDG_DATA_HOME/mitcad/bin`, its entry
(`thumbnailers/mitcad.thumbnailer`, from
[packaging/linux/mitcad.thumbnailer](../packaging/linux/mitcad.thumbnailer))
running that copy and the MIME type `application/x-mitcad` with the
import types shared-mime-info lacks
(`mime/packages/mitcad.xml`, then `update-mime-database`)
([app/framework/DesktopEntry.cpp](../app/framework/DesktopEntry.cpp)). No
GTK is bundled, so it uses the `xdgdesktopportal` platform theme unless
`QT_QPA_PLATFORMTHEME` is set.

The AppImage's entry point is
[packaging/linux/AppRun](../packaging/linux/AppRun) (mitcad#1170), in place
of linuxdeploy's link to `usr/bin/mitcad`: `MitCad.AppImage cli
<arguments>` runs the bundled `mitcad-cli`, anything else MitCad. AI
assistants register the AppImage file that way (`"$APPIMAGE" cli mcp
--connect`), since the mount folder changes on each start; inside MitCad
the bundled executables are found from `/proc/self/exe`
(`executableDirectory()` in
[app/mcp/AssistantSetup.cpp](../app/mcp/AssistantSetup.cpp)), as Qt names
the AppImage file's folder as the application's.

`tools/appimage-test.sh` (ctest `app.appimage` once the AppImage exists)
checks that every ELF resolves its libraries inside the AppImage or from
system folders (an ELF on which `ldd` fails fails the test) and that none
has debug information (`.debug_info`, mitcad#7769), then two
static checks of seconds: no ELF needs a `GLIBC_`, `GLIBCXX_` or
`CXXABI_` symbol version newer than `GLIBC_FLOOR` (2.39),
`GLIBCXX_FLOOR` (3.4.33) and `CXXABI_FLOOR` (1.3.15): Ubuntu 24.04's
glibc and the libstdc++ of its `libstdc++6` package (GCC 14's), and every ELF that links Qt finds each `libQt6*` inside the AppImage,
through its own `$ORIGIN` RUNPATH and in `ldd`'s view without
`LD_LIBRARY_PATH`, never the system's Qt; it names the ELF that fails.
Each bundled OCCT library must call its own copies of the functions it
defines, not the executables' (`tools/occt-own-functions-test.sh`, also
the ctest `geometry.occt-own-functions` on the build's libraries): OCCT's
release build leaves the argument checks of its header functions out and
MitCad's code compiles them in, so a library bound to the executable's
copy could throw where its code expects no exception and end the process
(mitcad#2881; the port links OCCT with `-Bsymbolic-functions`,
[third_party/vcpkg-ports/README.md](../third_party/vcpkg-ports/README.md)).
When `MITCAD_MITCAD_REPORTED` has the reported outlines of that case
(`github-811/`), the AppImage's own `cli run` previews and adds their
tapered Extrudes too (`tools/cli/taper-many-edges-reported-test.py
--packaged`): valid solids or the taper's error in words, the cli exiting
normally.
`libssl.so.3` and `libcrypto.so.3` must be bundled both or neither, and
no file may name a library folder of the build machine (vcpkg's install
trees, the render libraries' prefix, the built executables' RUNPATHs).
Then it runs the AppImage with an empty environment (`--chat-references`
must say WebP and PDF readable, mitcad#5480), renders with its
render worker when it has one, checks the bundled `mitcad-cli` as
assistants start it (`cli --version`; the chat panel's bridge; the
command Connect AI Assistant registers, run with `mcp --list-instances`,
lists the running window), checks that the built-in woods and panels
show their textures (mitcad#2358: `cli run` lists each look with its
three images, those of `core/model-base/textures`, and the AppImage's
view draws a board in Wood - Birch with its texture; the extracted
`mitcad-cli` reads them from `usr/share/mitcad/textures`, shown by an
image changed there, not from the source tree the build machine also
has), and updates it to itself from a locally
signed manifest, over the bundled OpenSSL: the log line
`Update check: TLS OpenSSL <version> …` names the bundled libcrypto's
version, and the running MitCad has loaded libssl and libcrypto from the
AppImage only. That last step needs a build with the update test hooks
(`-DMITCAD_UPDATE_TEST_HOOKS=ON`, on in the debug presets); a release's
AppImage, without them, is checked to ignore the update tests' variables
instead ([updates.md](updates.md#the-test-hooks)).

### Linux system packages (prototype)

`cmake --build --preset <preset> --target linux-packages`, after
`appimage`, makes a `.deb` (Debian 13, Ubuntu 24.04 and newer) and an
`.rpm` (Fedora, openSUSE Leap 16.0 and Tumbleweed) from the AppDir that
`appimage` left, with no second build:
[packaging/linux/make-linux-packages.sh](../packaging/linux/make-linux-packages.sh),
tested by `tools/linux-packages-test.sh` (the target itself and the
ctest `app.linux-packages` read their contents; the script installs,
starts, upgrades and removes them on clean systems in containers, whose
steps the ctest `repo.linux-packages-clean-system` runs with stand-ins).
[linux-packages.md](linux-packages.md)
has the feasibility result (mitcad#5282). The release's Linux step runs
the clean systems with `tools/linux-packages-release-check.sh` on the
packages it made (rootless podman), which writes the timing and results
record ([In the release](linux-packages.md#in-the-release), mitcad#5340).

### Linux on 64-bit ARM (aarch64)

The same tree builds on an aarch64 Linux machine (Ubuntu 24.04 for arm64,
glibc 2.39, the same floor as x86-64), natively: there is no cross
build. The release's `Mitcad-<version>-aarch64.AppImage` is built on
GitHub's `ubuntu-24.04-arm` runners
([below](#the-releases-arm-package)). What differs from x86-64, each
picked by the machine's architecture (`uname -m`, CMake's
`CMAKE_SYSTEM_PROCESSOR`); x86-64 builds are unchanged:

- vcpkg's triplet `arm64-linux-dynamic` (vcpkg's community triplet, the
  same settings as `x64-linux-dynamic`): the Linux presets name
  `x64-linux-dynamic`, and `CMakeLists.txt` takes the arm64 one on an
  aarch64 machine, so `linux-debug`, `linux-release` and the `dev` preset
  of `setup-user.sh` build there unchanged. vcpkg's tool uses the system's
  CMake and Ninja there (`VCPKG_FORCE_SYSTEM_BINARIES`, set by
  `CMakeLists.txt`, `setup-user.sh` and `build-cycles.sh` when unset).
- The render worker's libraries (`build-cycles.sh`): Cycles' CPU device
  only (`--cuda`, `--hip`, `--oneapi` and `--optix` are refused;
  `setup-user.sh` leaves them out), Cycles' SSE code through sse2neon (`vcpkg.json`'s dependency on
  arm64, `SSE2NEON_INCLUDE_DIR`), ISPC's `linux.aarch64` release for Open
  Image Denoise.
- Qt's `linux_arm64` build (`~/Qt/<version>/gcc_arm64`), sccache's and
  mold's aarch64 builds.
- CEF's `linuxarm64` distribution (`fetch-cef.sh`, `CEF_LINUXARM64_SHA1`);
  `app/webbrowser/CMakeLists.txt` sets CEF's `PROJECT_ARCH` to `arm64`,
  which CEF's CMake files would otherwise take for x86-64 (`-m64
  -march=x86-64`). The web browser component's platform is `linux-arm64`.
- The AppImage tools' aarch64 builds and runtime
  (`install-appimage-tools.sh`, `~/appimage-tools/runtime-aarch64`);
  `make-appimage.sh` packs with `ARCH=aarch64`.
- The automatic updates name the platform `linux-arm64`
  ([app/update/UpdatePlatform.hpp](../app/update/UpdatePlatform.hpp)), and
  `appimage-test.sh` signs and expects the aarch64 AppImage so on aarch64.
  The release's manifest does not name it, because the package is made after
  the manifest is signed and the signing key is not on GitHub.

#### The release's ARM package

`.github/workflows/release-linux-arm64.yml` starts when a release's source
comes to GitHub's `main`. It builds the AppImage from that source, runs the
package's own check (`tools/appimage-test.sh`) and adds the package to the
GitHub release, labelled as an untested automatic build. None of the
application's tests run there. The release does not wait for the package:
when a job fails, only the package is missing. *Re-run failed jobs*
continues from the failed job. To build a release again, start the workflow
by hand from the release's tag.

- The libraries and the application are built in jobs of their own, because
  a job may take 6 hours. The libraries are kept in the actions cache.
- The application links with mold (`MITCAD_CXX_LINKER=mold`). GNU ld fails
  with `relocation truncated to fit: R_AARCH64_CALL26`: the program is
  larger than the 128 MB range of an AArch64 branch.
- Only the target `appimage` is built, with one link of the Rust library at a
  time (`MITCAD_RUST_LINK_JOBS=1`) and 16 GB of swap, because the runner has
  16 GB of memory.
- The package renders with the CPU only and has no Component from Web
  (`MITCAD_BROWSER_COMPONENT=OFF`).

### macOS on Intel (x86_64)

Intel Macs get a separate build (mitcad#2994, GitHub mitcad/Mitcad#753),
not a universal one: an Intel Mac builds it natively, as Apple Silicon
builds its own, and its disk image is a release asset of its own. Its
prototype runs on GitHub's Intel macOS runners
(`.github/workflows/macos-intel.yml`, started by hand). What differs from
the Apple Silicon build, each picked by the presets or `uname -m`; the
Apple Silicon build is unchanged:

- The presets `macos-x64-debug` and `macos-x64-release`
  (`CMAKE_OSX_ARCHITECTURES` `x86_64`, deployment target 14.4) and the
  overlay triplet `triplets/x64-osx-dynamic.cmake` (vcpkg's `x64-osx`
  with dylibs). OCCT, Embree, oneTBB and the other ports build for it
  unchanged; ThinLTO stays off (`cmake/MacOptimization.cmake` turns it on
  for arm64 only).
- The linker's ad hoc signature (mitcad#6949): Apple's linker signs arm64
  executables ad hoc by itself, x86_64 ones only with `-adhoc_codesign`,
  and the `codesign` that seals a bundle after linking refuses one with an
  unsigned helper in it ("code object is not signed at all").
  `cmake/MacLinkerSignature.cmake` adds the option for every target of an
  x86_64 build, also of a configure on an Intel Mac without
  `CMAKE_OSX_ARCHITECTURES`; an arm64 build's link commands stay as they
  are. `package-macos.sh` replaces these signatures as it does the arm64
  ones. `repo.mac_linker_signature` checks which configures get the
  option, and `ci-macos-intel.sh build` verifies the built bundle's
  signature.
- Qt: the same `clang_64` binaries, which are universal;
  `setup-macos.sh` checks that QtCore has the Mac's slice.
- `setup-macos.sh`: sccache's and Python's `x86_64-apple-darwin`
  archives (`SCCACHE_MACOS_X86_64_SHA256`, `PYTHON_MAC_X86_64_SHA256`),
  and `CMakeUserPresets.json`'s `dev` inherits `macos-x64-debug`.
- The render worker: CPU only. `build-cycles-macos.sh` builds Cycles' CPU
  device and Open Image Denoise's CPU device (ISPC's `macOS.x86_64`
  release, `ISPC_MACOS_X86_64_SHA256`); no Metal and no BNNS, which the
  pinned Cycles and Open Image Denoise build for Apple Silicon only
  ([rendering.md](rendering.md#macos)). `cmake/Render.cmake` accepts only
  an x86_64 CPU prefix in an x86_64 build.
- The disk image `Mitcad-<version>-macos-x64.dmg` (`package-macos.sh` names
  it after the executable's architecture); `check-bundle-macos.sh` requires
  the executable's architecture, x86_64 here, in every Mach-O file, and no
  Metal module of Open Image Denoise and no sse2neon.
- The automatic updates name the platform `macos-x64`
  ([app/update/UpdatePlatform.hpp](../app/update/UpdatePlatform.hpp)): an
  Intel build installs that asset and never the Apple Silicon one, and the
  other way round ([updates.md](updates.md#the-manifest)).
- The web browser component: CEF's `macosx64` distribution
  (`fetch-cef.sh`, `CEF_MACOSX64_SHA1`) and the component's platform
  `macos-x64` (`app/webbrowser/CMakeLists.txt`, `browser-package.sh`).

**Intel feature limits.** Rendering is on the CPU (no GPU device: Metal
is built for Apple Silicon only, and Open Image Denoise denoises on the
CPU without BNNS); the macOS presentation and every other feature are the
same shared Qt code.

**The workflow.** The dependency builds are jobs apart from the app's,
each within one runner's limits (the job time of 6 hours on GitHub's
hosted runners, the runner's disk and memory), and a later job takes what
an earlier one made from its artifacts:

| Job | Makes | Takes |
|---|---|---|
| `preflight` | the toolchain (`setup-macos.sh --toolchain-only`, kept in GitHub's cache), the pins and the runner in the summary, vcpkg's plan for `x64-osx-dynamic` (a port that does not support it stops here) | |
| `vcpkg` | the binary cache of `vcpkg.json`'s libraries, as the artifact `vcpkg-x64-osx-dynamic`, uploaded even when the job stops | with the input `resume_run_id`, that run's binary cache, so that a second run continues from the ports the first finished |
| `render` | Cycles and Open Image Denoise (`build-cycles-macos.sh`), as `render-deps-x86_64` | the binary cache |
| `app` | the build (`macos-x64-release`, without the web browser component), the smoke tests (`app.unit`, the CPU render worker and denoiser), three UI tests on the runner's desktop (a new design saved, a CPU render, the updater naming `macos-x64`; recorded, never stopping the package), the disk image `mitcad-macos-x64` | the binary cache, the render libraries, the compiler cache of earlier runs (so a build stopped by the time limit continues in the next run) |
| `browser` | optional (input `browser`): the Component from Web package for `macos-x64` (`browser-package.sh`) | the binary cache, the render libraries |
| `summary` | one table of every stage with its outcome | the measurements of every job |

Every stage runs through `tools/ci-macos-intel.sh run <stage> <minutes>`:
it records its time against its limit, the least free disk, the largest
process (`/usr/bin/time -l`) and the swap, stops a stage that reaches its
time or leaves less than 512 MB of disk, and writes the outcome (`ok`,
`failed` with its error line, `time-limit`, `disk-limit` or `killed`) to
the job's summary and to `limits.tsv` in the job's `limits-<job>`
artifact. The `summary` job lists every stage and, under Blockers, each
one that did not fit or failed: the stage, the limit or the failed check.
A dependency stage that does not fit is split further where the summary
shows it.

The disk image is signed ad hoc unless the repository has the signing
secrets (`MACOS_SIGN_P12_BASE64`, `MACOS_SIGN_P12_PASSWORD`,
`MACOS_SIGN_IDENTITY`; for notarisation `MACOS_NOTARY_KEY_BASE64`,
`MACOS_NOTARY_KEY_ID`, `MACOS_NOTARY_ISSUER`), which
`tools/ci-macos-intel.sh signing` puts in a temporary keychain for
`package-macos.sh`'s Developer ID signature and notarisation.

## The web browser component

Insert › Component from Web (mitcad#1579, [app/COMMANDS.md](../app/COMMANDS-3.md#component-from-web-mitcad1579))
runs its browser on the Chromium Embedded Framework (CEF), in a component
that MitCad downloads on first use and that no installer, AppImage or disk
image carries: the module `mitcad-webbrowser` (the window), CEF's
subprocess helper and CEF's runtime.

- **CEF.** The official binary distribution, pinned in
  `tools/dev-env/versions.sh` (`CEF_VERSION`, the "minimal" distribution,
  its SHA-1 per platform), fetched and unpacked by
  `tools/dev-env/fetch-cef.sh` (Linux, macOS: `~/cef/<version>/…`) or
  `tools/dev-env/fetch-cef.ps1` (Windows: `C:\dev\cef\<version>\…`); the
  setup scripts run them. The build takes `MITCAD_CEF_ROOT` (the
  environment's, else that folder). `libcef_dll_wrapper` is built from the
  distribution's sources with its own CMake files, with the DLL runtime on
  Windows and with `USE_SANDBOX` on macOS only (the sandbox: below).
- **The build** (`app/webbrowser/CMakeLists.txt`, a directory scope of its own: CEF's CMake files change their directory's compiler flags, which reach neither MitCad's other targets nor the module):
  `MITCAD_BROWSER_COMPONENT` `AUTO` (default) builds the component where
  the distribution is, `ON` requires it, `OFF` leaves it out. Built, it is
  staged in `<build>/browser-component` as the package unpacks it
  (`component.json`, the module, the helper, CEF's runtime, its resources
  and locales, the notices `packaging/browser/THIRD-PARTY-NOTICES.txt` and
  CEF's licence); `MITCAD_BROWSER_COMPONENT_DIR=<build>/browser-component`
  makes a build's MitCad use it without a download (the UI test
  `app.ui-<platform>-component-web` does). The UI tests that need it
  (`component-web*`, of which `component-web-update` and
  `component-web-install` also need `MITCAD_UPDATE_TEST_HOOKS`, `tutorials`, `tutorials-start-page`, `tutorials-quit`, `tutorials-hold`) are registered
  only in a build that makes it: a Linux build or check machine without
  `~/cef/<version>/` runs none of them until `tools/dev-env/fetch-cef.sh`
  has run once as its user and the build is configured again.
  `tools/ui-cloud-tutorial-links-test.sh` needs it too and is no ctest:
  without the component it exits 77 and counts as skipped, not passed.
  The target `browser-package`
  zips it as `mitcad-browser-<MITCAD_BROWSER_VERSION>-<platform>.zip`. The
  module's own code is C++17, compiled as C++20 for CEF's headers, which
  are included as system headers.
- **Its interface.** `kComponentBrowserAbi` in
  `app/webbrowser/ComponentBrowserHost.hpp` is the module's interface
  version and the package's (`component.json`'s `abi`, the manifest's):
  raise it with every change of that header. A MitCad loads only its own.
- **A release** builds the package only when what it is built from
  changed: `tools/browser-package.sh <build> <latest update-manifest.json>
  <release public key>` (Linux, macOS; `tools/browser-package.ps1` on
  Windows in the MSVC environment) compares the fingerprint (the CEF
  version, the interface, the module's sources) with the latest
  manifest's package (`mitcad-release browser`), and either keeps it
  (`unchanged`) or builds a new package versioned by the build's time
  (YYYY.MDD.HMM), signed on macOS, and writes the line that
  `mitcad-release manifest --browser … <url>` takes ([updates.md](updates.md#the-web-browser-component)).
- **No build machine's folders in the package** (mitcad#1658). Before it
  signs and zips, `browser-package.sh` strips the module's and the
  helpers' debug information (`strip --strip-unneeded` on Linux, as
  `make-appimage.sh` strips the AppImage; `strip -S -x` on macOS, whose
  app has no dSYM either: no release keeps symbols aside), then fails if
  `strings` over them finds the source tree, the build folder or CEF's
  distribution. The file names CEF's logging macros compile in
  (`__FILE__`, `__builtin_FILE()`), which stripping leaves, are relative:
  `app/webbrowser/CMakeLists.txt` maps CEF's folder to `cef/` for
  `libcef_dll_wrapper` (`-ffile-prefix-map`) and the source tree and CEF's
  folder for the module's and the helpers' macros only
  (`-fmacro-prefix-map`; their debug information keeps the real paths for
  a debugger in a build). A build's `browser-component` is not stripped.
  `tools/appimage-test.sh --browser <package zip> <AppImage> <built mitcad>`
  checks a package the same way before it loads it (section 2d). Windows
  keeps its paths in the PDBs, which are not packaged.
- **Licences.** CEF and Chromium are BSD-3-Clause with Chromium's bundled
  components under their own (FFmpeg's LGPL-2.1 inside libcef, a shared
  library of its own in the package); the package carries its notices and
  CEF's licence. Nothing of CEF is linked into `mitcad`.
- **The helper's `main` has no stack guard** (mitcad#6810,
  `NO_STACK_PROTECTOR` in `app/webbrowser/cef/CefHelper.cpp`, as in CEF's
  own sample programs). On Linux Chromium forks most helpers from one that
  waits inside `CefExecuteProcess` and gives each fork a new guard value;
  a function that was already running must then not check the value it
  saved at its start, or the helper ends on SIGABRT ("stack smashing
  detected") as it returns. A function put between `main` and
  `CefExecuteProcess` needs the same. The UI tests that open a tutorial
  page (`tools/ui-tutorials-test.py`, `tools/ui-tutorial-lessons-test.py`,
  the tutorial run of `tools/ui-component-web-test.py`) fail when a helper
  ended on a signal (`tools/ui_web_helpers.py`): by the run's log and, on
  Linux, by the core dumps that carry the test's tag.
- **The sandbox** (mitcad#2679, `app/webbrowser/BrowserSandbox.hpp`). CEF's
  helper processes (renderers, GPU, network, utility) run in Chromium's
  sandbox where the platform and the system give one; the module decides
  once, before CEF starts, and logs it as CEF starts
  (`Component browser: sandbox on (user namespaces)`,
  `… on (the setuid helper <path>)` or `… off (<why>)`). CEF is never
  asked for a sandbox the system cannot give: Chromium then ends the whole
  process ("No usable sandbox!").
  - *Linux:* the sandbox is libcef's own and needs nothing built. User
    namespaces where the system lets an unprivileged process make them
    (a child process tries what Chromium's zygote does: a user namespace,
    its uid and gid maps, new PID and network namespaces); else the setuid
    helper `chrome-sandbox` where Chromium looks for it: beside MitCad's
    own executable, or `CHROME_DEVEL_SANDBOX` when MitCad's executable
    belongs to the user running it (a build), owned by root with mode 4755;
    else none, and the helpers run without it. Systems that restrict
    unprivileged user namespaces (Ubuntu 23.10 and later, through
    AppArmor's `apparmor_restrict_unprivileged_userns`) give the sandbox
    only to a program an AppArmor profile allows `userns` (as the
    browsers' packages install), or through the root-owned helper. The
    AppImage can carry neither: the `chrome-sandbox` in the component's
    package is not root's and is not where Chromium looks, so on such a
    system the AppImage's browser runs without the sandbox. A check or test
    machine of that kind gets the sandbox for a build's MitCad with a
    root-owned copy of the CEF distribution's `Release/chrome-sandbox`
    (`install -o root -g root -m 4755`) named by `CHROME_DEVEL_SANDBOX`.
    The tutorials' UI tests (`tools/ui-tutorials-test.py`) check the log
    line, and with `MITCAD_TEST_EXPECT_SANDBOX=1` that it is on.
  - *Windows:* not built yet. CEF's sandbox needs its bootstrap
    executable (`bootstrap.exe`, CEF's `USE_SANDBOX`) as the browser
    process, with the client's code in a DLL it loads; MitCad's browser
    process is `mitcad.exe` itself, which links nothing of CEF, so this
    means a browser process of its own (the module in a launcher of CEF's
    bootstrap, drawing into MitCad's window from another process).
  - *macOS:* the helper apps put themselves in the sandbox before they
    load the framework (`app/webbrowser/cef/CefHelper.cpp`: CEF's
    `CefScopedSandboxContext`, which loads the framework's
    `libcef_sandbox.dylib` and applies the profile the browser process
    sends); a helper that cannot ends rather than run without it. The
    system always gives the sandbox, so the module asks CEF for it
    wherever the helpers are built with it (`MITCAD_BROWSER_SANDBOXED_HELPERS`,
    defined for the module and the helpers; `USE_SANDBOX` on for the
    wrapper) and logs `… on (the helper apps sandbox themselves before CEF
    loads)`. They are built so only with `-DMITCAD_MACOS_BROWSER_SANDBOX=ON`,
    off by default: the profile Chromium gives a helper lets it read only
    the application's own bundle (its `bundle-path`), while the component,
    and CEF's framework with it, lives outside `mitcad.app`, so a
    sandboxed helper cannot load the framework (`file system sandbox
    blocked open()`), the GPU process never starts and MitCad ends
    ("GPU process isn't usable"; seen in the macOS VM on 2.12.2026). Until
    the component sits where the profile allows, macOS logs `… off (the
    helper apps are built without it)` and refuses tutorials of other
    sources. The package (`tools/browser-package.sh`) requires the
    framework's `libcef_sandbox.dylib` and signs the framework's libraries
    before the framework, the helper apps and the module, so that a helper
    signed with the hardened runtime may load them.
  - Where there is none, tutorials of other sources than MitCad's public
    repository open only from a source the user trusts after a warning
    (mitcad#2679, [docs/tutorials.md](tutorials.md#trusted-sources));
    others are refused. The sandbox's state no longer decides trust; the
    Windows bootstrap process, a separate macOS browser app and Linux
    packages with an AppArmor profile or the setuid helper are optional
    hardening. A test run allows sources not trusted with
    `MITCAD_TEST_UNSANDBOXED_TUTORIALS=1` (honoured only with
    `MITCAD_TEST_INPUT`; the tutorials' UI tests set it, and check in a
    run without it that the source is asked about with the warning,
    refused on Cancel and opened after Trust and Open).
- **WebGL in software** (`enable-unsafe-swiftshader`, mitcad#2679) only in
  a CEF started for Component from Web; a CEF started for a tutorial has
  none for the rest of the run, and a tutorial of another source is not
  opened in a CEF that has it.
## Tests

**Tolerance:** every geometric comparison in a test (lengths, positions,
distances, areas and volumes by their length scale) allows at least
0.000 001 mm (1e-6) unless the test says why it needs a tighter one. A
deviation within that, on any platform, is fixed by relaxing the test to
it; a larger one is a fault to fix or a case to agree on, not a reason to
relax silently. UI tests are not relaxed for one platform: the interface
differs by platform, and a failure there is a fault.

**Memory:** a test of the regular suite needs at most about 3 GB at its
peak (a check's `results.tsv` gives each test's peak; the nodes of the
test cluster have 16 GB, mitcad#2845). A test that needs more is split
without losing what it checks: a C++ test of many cases into ctests of
groups of them through its own case argument (`geometry.io.<group>`:
`test_geometry_base geometry_io <folder> <group>`, the groups in
`kIoCases` of `geometry/io/tests/test_io.cpp`), a CLI script of many
features into scripts of small models (`tools/cli/tests/gears*.json`, one
per kind of gear). A whole large design imported and checked body by body
is a diagnosis script run by hand, not a ctest
(`tools/cli/f3d-reported-house-test.py`, `f3d-reported-package-test.py`,
mitcad#2738; the `.iam` assembly of `iam-history-reported-test.py`,
mitcad#6045); the import's facts it follows have narrow tests of their own.
A test that still peaks near 4 GiB or above, and a new part split off it, declares its peak, `MITCAD_TEST_PEAK=3600M` in its `ENVIRONMENT`:
a new name has no history, and the test runner would limit it to 4 GiB
([the runner's rules](../tools/testrun/README.md#the-profile-file)).

**Narrow tests:** a reported package (a whole project or archive) imported
with count limits is likewise a diagnosis script, not a test. A fix gets a
narrow test of the case it fixes (the affected file, a few files, or a
synthetic fixture). Tests and issues do not ask for before/after runs over
a whole corpus. To find when a regression started, run the released
packages of earlier versions; do not build old versions or bisect with
builds.

Run in the isolated environments:

- `ctest --preset dev`: geometry, bridge, model, solver, import,
  `mitcad-cli` scripts (`tools/cli/tests`), SPDX headers, dependency
  licences. `core.vcs.*` and `cli.remote` use a bare repository in a temp
  folder and a fake `ssh`; no network; skipped without git. A test that
  runs a script it wrote (a fake git, `ssh-keyscan` or hook) writes it
  with `write_executable` (`core/vcs/src/tests.rs`): a shell of its own
  writes the file, as a write descriptor held by the test binary can be
  inherited by a program another test thread starts at that moment, and
  running the script then fails with "Text file busy" (mitcad#2416).
  `cli.library`
  makes a small parts library of fasteners with
  `tools/libraries/make-fastener-library.py` in the build tree, and
  `cli.library_every_size` one of every size with the smallest and largest
  rows inserted (both need git and Python 3; skipped without them), whose
  library `cli.library_every_size_threads` then places with Modeled
  Threads (mitcad#7715: no thread of a component's smallest, middle and
  largest row stays cosmetic);
  `cli.fastener-tables` checks that
  generator's dimension tables (sizes, pitches, length series, each
  standard's rows, the earlier versions' rows kept), the materials and
  each supplier's article on the rows of its own (Python 3 only);
  `cli.profile-library` likewise one
  of BUILD parts with `tools/libraries/make-profile-library.py` from
  sections it makes, and one part of every machine element kind;
  `cli.parts-from-standards` compares the group files' machine elements
  with a list of its own (Python 3 only); `cli.library-previews` renders three fasteners'
  previews with both generators and the render worker (skipped where it
  cannot render); `cli.butt_hinge_library` makes the butt hinge, a design of
  two components with a joint, checks its four sizes, turns and mounts it,
  and updates a design with the hinge as it was (git and Python 3);
  `cli.butt_hinge_look` renders its preview.
- The crates' tests (`core.model`, `core.vcs.*`, ...): the fixtures
  `core.cargo_build` and `core.cargo_build_release` build every crate's
  test binaries in one cargo run (`cargo build --profile test --tests
  --examples --keep-going`: what `cargo test --no-run` builds, but it goes
  on after a crate that does not compile; one lock on the
  target directory, the crates compiled in parallel), and the tests run
  the binaries directly, at the same time (`core/cargo-tests.cmake`;
  an integration test binary, a group of test files, runs each of its
  tests in a process of its own, [adding a Rust test](#adding-a-rust-test);
  on Windows each run has `TMP` and `TEMP` in a folder of its own under
  `%LOCALAPPDATA%\mitcad-tests`, removed when it passes, as Storage Sense
  deletes the empty folders of git repositories just made in the
  system's temporary folder; the folder is named after the ctest, the
  package and the arguments, so `core.model.assembly` and
  `core.model.assembly.workers`, the same binary at the same time, do not
  remove each other's, mitcad#1017);
  `core.doctests` and `core.doctests_release` run the documentation tests.
  The fixtures limit cargo's jobs by the memory available and sweep the
  stale units from their target folder after the build (see
  [the crates' test builds](#the-crates-test-builds-sweep-jobs-debug-information-linker)).
  A large crate's tests run in parts by module
  (`mitcad_cargo_test(... PARTS <part> <filter>...)` in
  `core/CMakeLists.txt`): `core.vcs.remote`, `.sync`, `.library` and
  `.rest` (everything else, so a new module is tested before it gets a
  part), and `core.vcs.parts` checks with the binaries' `--list` that the
  parts hold each test exactly once.
- `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings` in
  `core/`.
- `tools/check-dependencies.sh`: `cargo deny` with `core/deny.toml`,
  including RustSec advisories, and the licence texts of the native
  libraries the build fetches from source and links (QtKeychain's
  BSD-3-Clause, in `build/dev/_deps`; `MITCAD_BUILD_DIR` for another
  build).
- Performance: `UI_APP=build/rel/app/mitcad tools/perf-measure.sh
  design.mitcad d3 21 20` on a release build;
  `mitcad-cli info design.mitcad --timings [--result-store <dir>
  --diagnostics]`. `cli.perf_recompute`, `cli.perf_join_recompute` and
  `cli.perf_holes_recompute` guard against large slowdowns, and
  `cli.perf_holes_mesh` the display meshing of planes with many holes
  (`mitcad-cli mesh-compare` with each face's time in `--report`).
  `cli.perf_holes_recompute` (`tools/cli/perf-holes-recompute-test.py`)
  fails when the opening is over its wall limit (10 s in a debug build, 5 s
  else) and also over its processor time limit (22 s and 5 s), so that the
  waits for a processor on a loaded machine do not fail it (mitcad#7559).
  `mitcad-cli run script.json --timings` prints each step's time
  ("Timing steps[i] <command>: <ms> ms"); with `MITCAD_LOG_TIMING=1`
  the script also writes "Timing script steps: started" on standard
  error and each step a line as it ends, after the "Timing evaluate"
  lines of the features it evaluated: "Timing script steps[i] <command>:
  <ms> ms, processor <ms> ms", the processor time of all the process's
  threads during the step (mitcad#5512). It also writes each stage of a
  run as it ends ("Timing run <stage>: <ms> ms, processor <ms> ms",
  mitcad#6112, mitcad#7559), of `info` too: `read`,
  `links`, `recompute` and `connectors` of the design's opening, `script`,
  `query <file>` for each query, `save` and `report`.
  `cli.dense_dxf_timing` times
  its stages by the smaller of the two, so that the waits for a
  processor in a loaded test run do not count, and prints what each
  stage evaluated. `cli.dense_dxf_raise_timing_reported` (its script's
  `--raises-1836`, mitcad#5889; twice a day in `tools/test-categories.tsv`,
  node-only) times GitHub #1836's drawing inserted and raised once on a
  plate by Extrude Join within TIMEOUT 100 s: a timeout means the raise is
  too slow and leads to a ticket that makes the program faster, never to a
  relaxed limit or a simpler drawing. The `--raises-1836-all` mode, the
  Emboss raise and the raises' edits too, is minutes of work, as the head
  comment of `tools/cli/dense-dxf-timing-test.py` says.
  `cli.dressup_blend_remnants_reported` holds two roundings of a reported
  design to 10 s each, by the clock less what the rounding waited for a
  processor (its time by the clock past the processor time of all threads,
  W-794). It also has its node to itself (RUN_SERIAL, labels `timing` and
  node-only, W-783).
  `cli.perf_sketch_pattern_20` runs it on a sketch with a 20 x 20 circle
  pattern
  (`tools/cli/tests/perf_sketch_pattern_{5,10,20}.json`, mitcad#670).
  `UI_APP=build/rel/app/mitcad tools/sketch-drag-timing.sh --platform
  both --check` times a sketch curve's drag on xcb and on native Wayland
  (a headless Weston) and fails on a title update above 1 ms or a drag
  step above 5 ms (mitcad#4367, app/COMMANDS.md). The regions of
  400 disjoint circles are guarded in the model's tests (`sketch::regions_tests`, mitcad#678); `cargo test
  --release -p mitcad-model regions_timings -- --ignored --nocapture`
  prints the times of 25, 100 and 400 circles.
  `mitcad-cli info design.mitcad --names` prints the names of every
  body's faces and edges, to compare the topology two builds (or one
  build with and without `MITCAD_NO_FAR_FEATURES=1`) give a design.
- Display meshing (mitcad#644): `mitcad-cli mesh-compare design
  --report report.json [--a variant] [--b variant]` meshes every body of
  a design (opened, or imported as the application imports it) twice as
  the view's final tier does, each time with one variant of the planes'
  triangulation (`default`: the default insertion, the final tier before
  mitcad#644; `delabella`: Delabella unchecked, the interactive tier;
  `checked`: Delabella checked, the final tier now; (a) `default` and (b)
  `delabella` unless given), and compares them face by face
  (triangles, deviation, area against the face's own, folds, faces left
  without a triangulation, time); `mitcad-cli mesh-compare --summary
  <folder>...` totals the reports of many designs
  ([performance.md](performance.md#display-meshing-planes-through-delabella-mitcad644)).
- `tools/repo-growth.sh <work dir> design.mitcad...` measures git
  repository growth of the design file formats over 50 saves.
- Live updates (mitcad#89): `core.vcs` runs the MQTT client's scenarios
  against a broker inside the test and against mosquitto when it is
  installed (`install-packages.sh`; `setup-macos.sh` with Homebrew,
  `setup-windows.ps1` with winget; skipped without it), each test with its
  own broker on free ports; the TLS test makes its certificate authority
  with `openssl` (skipped without it). Fuzz targets of the packet decoder
  and the message readers (cargo-fuzz, nightly Rust; by hand, not in the
  check script): in `core/vcs/fuzz`, `cargo +nightly fuzz run
  mqtt_packets` and `mqtt_messages` (its `Cargo.toml` has the steps); the
  normal tests run a seeded random sample of the same input. The
  application's side is `tools/ui-live-test.sh` (skipped without
  mosquitto): the trust question, Live and Live offline, two instances
  (who has a design open, a version arriving at once), Preferences'
  switch and Forget, signing in to a TLS broker of the test's own
  (`openssl`, `MITCAD_TEST_LIVE_CA`) without a keychain and, when GNOME's
  keyring and `dbus-daemon` are installed, with one in a D-Bus session of
  the test's own.

### Fuzz targets of the file readers

`core/fuzz` (mitcad#939) holds cargo-fuzz targets for every reader of a
file MitCad opens or imports, one per entry point, each on arbitrary
bytes. Like `core/vcs/fuzz` it is a workspace of its own, outside
`core/Cargo.toml`, `core/Cargo.lock` and cargo-deny, and nothing of it is
built into MitCad. Each target asserts that an input is read, refused or
reported within a budget of 10 s (`core/fuzz/src/lib.rs`) and that it
never panics; a panic, an overflow (the fuzz build keeps debug
assertions), an allocation over libFuzzer's limit or a timeout is a
finding.

| Target | Entry point |
|---|---|
| `zip_archive` | `mitcad_zip::Archive::new` and `read` of every entry |
| `cfb_compound` | `mitcad_cfb::CompoundFile::parse` and `read` of every stream |
| `dxf_read` | `mitcad_dxf::read` (bytes) |
| `package_3mf` | `mitcad_3mf::read_package` and `mitcad_3mf::read` |
| `design_file` | `Document::from_json` (the mock kernel, nothing evaluated) |
| `project_settings` | `SharedSettings::from_json` and `LocalSettings::from_json` |
| `rvt_schema` | `mitcad_rvt::schema::Schema::parse` |
| `rvt_walk` | `mitcad_rvt::walk` of one record (the first byte picks the schema of a synthetic project, family or building file) |
| `rvt_file` | `RvtFile::parse`, the schema and `elements::Model::read` |
| `asm_blob` | `AsmFile::parse`, its history and `convert::convert_file` |
| `ipt_file` | `IptFile::parse` and what the `.ipt`/`.iam` worker reads before it builds geometry |
| `dwg_file` | `mitcad_dwg::read`, the scene and its plan, the solids' ASM bodies |
| `ifc_text` | `IfcFile::read`, `model::Model::read` and the decoder's items |
| `freecad_document` | `Document::parse` and `GuiDocument::parse`, sketches, sheets and expressions |
| `freecad_file` | `FcstdFile::from_bytes` and each object's shape data |
| `f3d_file` | `F3dFile::from_bytes`, its segments and body blobs, nested documents |
| `solidcraft_file` | `SolidcraftFile::from_bytes` and each feature's inputs |
| `model_3dm` | `File3dm::read`, each object's conversion to the neutral B-rep model, the render meshes (mitcad#1715) |

The `.ipt`, `.dwg`, `.3dm`, IFC and FreeCAD targets stop where the import workers
hand the data to OCCT: the geometry built from it is the kernel's.

They need a nightly toolchain and cargo-fuzz. The full check
(`tools/check-all.sh --full`, [the check script](#the-check-script))
runs each target for 60 s (`MITCAD_FUZZ_SECONDS`) after its other steps
when both are installed, each target a row of the table, and skips them
with a note when they are not; the scoped check never runs them. By
hand, from `core/` (`--fuzz-dir fuzz`: cargo-fuzz does not take the core
workspace's manifest as the project whose `fuzz/` it looks for):

```bash
rustup toolchain install nightly --profile minimal
cargo install cargo-fuzz
cd core
cargo run --manifest-path fuzz/Cargo.toml --example write_seeds
cargo +nightly fuzz list --fuzz-dir fuzz
cargo +nightly fuzz run --fuzz-dir fuzz -O zip_archive -- -max_total_time=60 -timeout=20 -rss_limit_mb=2048
```

`-max_total_time=60` runs a target for 60 seconds; `-timeout` stops an
input that never returns and `-rss_limit_mb` (also the largest single
allocation) one that takes too much memory. A finding is saved under
`core/fuzz/artifacts/<target>/`; `cargo +nightly fuzz run --fuzz-dir fuzz
<target> <file>` runs it again, and a fix gets a unit test of the reader
with the same input made small or built from the reader's own synthetic
files (the first findings: a `.dwg` data storage record sliced past the
section's end, `every_cut_of_a_data_storage_is_refused_or_read`; a broker
address whose scheme's length ended inside a character,
`broker_addresses_cut_inside_a_character_are_refused`).

The seed corpora are synthetic: `core/fuzz/examples/write_seeds.rs`
writes them with the readers' own writers and the crates' test builders
(`mitcad_zip::Writer`, `mitcad_cfb::Writer`, `mitcad_3mf::write`, the
DXF writer, the model's `test_support` fixtures and the documented
version 1 example, `mitcad_rvt::testfile`, `mitcad_asm::testdata`,
`mitcad_ipt::testdata` and `testassembly`, `mitcad_dwg::testfile`,
`mitcad_ifc::testdata`, the FreeCAD reader's `tests/data` documents and
the `.solidcraft` reader's `tests/designs`), never model files. They go
to `core/fuzz/corpus/<target>/seed-*`, the corpus cargo-fuzz reads and
adds what it finds to; the folder is git-ignored, so neither the seeds
nor what a run adds are committed (the gate refuses model files and files
over 3 MB anyway). `write_seeds` takes another folder as its argument.

Beside the fuzz targets, the readers have unit tests of damaged input:
every cut of a synthetic file, a wrong signature, and lengths or counts
declared beyond what the file holds, in the test module `malformed.rs`
(`tests/<group>/malformed.rs`) of the
`zip`, `cfb`, `dxf`, `rvt`, `ipt`, `dwg`, `ifc`, `freecad` and
`solidcraft` crates; the design file's are
`model-tests/files` (`malformed_files_are_rejected`, `limits_tests.rs`).

### Adding a test without a shared list

Parallel branches used to append to the same lists and conflict at every
merge. These tests now register themselves, each in a file of its own
(mitcad#1925); a new test adds files and edits none of the lists:

- **A Windows UI test** (`app.ui-windows-<name>`): its `add_test` and
  `set_tests_properties`, with the comment that says what it checks, in
  `cmake/ui-tests/windows/ui-windows-<name>.cmake`.
  It is for what only Windows can break (its files, fonts, printing,
  processes, window manager, input, OpenGL driver) and for one walk of an
  area; the Linux test's own steps on shared code get no Windows or macOS
  copy, which could fail only with the Linux test.
  `cmake/MesaRuntime.cmake` includes every file there, in sorted order,
  where `MITCAD_MESA_DIR` and `BUILD_TESTING` are set; the file needs no
  condition of its own beyond its test's (an `if(TARGET …)` for a target it
  needs).
- **A macOS UI test** (`app.ui-macos-<name>`): likewise in
  `cmake/ui-tests/macos/ui-macos-<name>.cmake`, which
  `cmake/MacUiTests.cmake` includes in sorted order. Each file carries its
  own whole condition, as the existing ones do (`if(APPLE AND
  BUILD_TESTING AND MITCAD_MACOS_UI_TESTS AND TARGET mitcad AND TARGET
  mitcad-cli AND BASH_EXECUTABLE)`; `BASH_EXECUTABLE` and Python are found
  before the files are included). A test of the AppKit frontend goes in
  the same file as its Qt twin, under `if(MITCAD_MACOS_NATIVE_UI)`; the
  native labels and the harness scheduling run after every file.
- **A test on a reported or an owner's design** (`MITCAD_MITCAD_REPORTED`,
  `MITCAD_DESIGN_CORPUS`, the import corpora) is a Linux test alone: the
  Windows and macOS test machines have none of those files, so a copy there
  is skipped in every run and proves nothing. What only another platform
  can break gets a small design that `mitcad-cli` makes.
- **An app.unit test** (`test_app`, `app/tests/`): the test file
  `app/tests/<file>.cpp` ends its entry point with
  `MITCAD_UNIT_TEST(<entry point>);` (`#include "UnitTests.hpp"`; the
  entry point is `int <name>Tests()` and returns its failed checks), and
  its sources go in `app/tests/unit/<file>.cmake`
  (`target_sources(test_app PRIVATE tests/<file>.cpp …)` and anything it
  links), which `app/CMakeLists.txt` includes at its end. `test_app.cpp`
  runs the registered entry points in the order of their names, so an
  entry point must not depend on another one having run before it. Every
  failed check prints `<file>.cpp:<line>: check failed: …` (a `CHECK`
  macro passing `__LINE__`; a check lambda without the line is not
  enough), and `test_app.cpp` names an entry point that returns failures
  with its count. The application's own sources still go in
  `app/CMakeLists.txt`. app.unit runs in parts (mitcad#5182): the ctests
  `app.unit-1` … `app.unit-8` each run `test_app --part K/8`, the entry
  points whose name hashes into part K (`app/tests/UnitTestRun.hpp`), so
  that the runner places the parts side by side; a new entry point lands
  in a part by its name and edits no list. Each run has a settings file of
  its own (an INI file in a temporary folder), so parts share no settings.
  `test_app --test <entry point>` runs one entry point alone (any part).
  Every entry point that takes 500 ms or more prints
  `time: <entry point> <n> ms, <n> ms CPU`, and each part ends with its
  own total (`part K/N: …`); with `MITCAD_UNIT_TEST_TIMES` set every
  entry point prints its time. A test that waits for something waits for
  its condition (a loop over the events with a limit), not for a fixed
  time, unless the time itself is what it checks. Where the time is what
  it checks, the test sets it short rather than waiting the app's own: a
  timer's length given to the class (a design lock's clock), or a style's
  hint on the widget (the step buttons' repeat delay and rate, read from
  their own `style()`, see `app/tests/step_button_hold.cpp`); a "nothing
  happens" window lasts a few of those times, not seconds.
- **A mitcad-cli test** (`cli.<name>`, mitcad#3439): its `add_test` and
  properties, with the comment that says what it checks, in
  `tools/cli/ctests/<name>.cmake` (its script in `tools/cli/tests/`, a
  `-P` script of its own beside the CMakeLists as before). The end of
  `tools/cli/CMakeLists.txt` includes every file there, in sorted order,
  inside its `BUILD_TESTING` block and before the Windows `PATH` setting
  that every cli test gets; paths in the file are relative to `tools/cli`
  (`CMAKE_CURRENT_SOURCE_DIR`). The older cli tests stay where they are
  in the CMakeLists.
- **A C++ test of a test bundle** (mitcad#2497,
  `cmake/TestBundles.cmake`): the C++ tests that used to be programs of
  their own are linked a few tens at a time into one program per subject,
  over the application's libraries (`mitcad_geometry` and the rest; in a
  Linux debug build [the shared core](#the-shared-core-of-the-linux-debug-builds)),
  and each ctest runs one test of it in a process of its own:
  `test_geometry_<bundle> <test> [arguments]`. The geometry's bundles are
  `sheet`, `surfaces`, `base`, `booleans`, `loft_shell`, `chamfer` and the
  fillets' `fillet_a_e`, `fillet_f_n`, `fillet_o_s` and `fillet_t_z` (by
  the first letter after `fillet_`), listed with their subjects in
  `geometry/CMakeLists.txt`; the app has `test_app_view` and
  `test_app_services`, the bridge `test_core_bridge`. A new test is the
  file `geometry/tests/test_<name>.cpp` whose entry point is
  `MITCAD_BUNDLED_TEST(<name>) { … return status; }` (or
  `MITCAD_BUNDLED_TEST_ARGS(<name>)` with main's `argc` and `argv`;
  `#include "bundled_test.hpp"`, `tools/test-bundle/`) in place of `main`,
  and its registration `geometry/tests/bundled/test_<name>.cmake`:
  `target_sources(test_geometry_<bundle> PRIVATE tests/test_<name>.cpp)`,
  any library it needs beyond the bundle's with `target_link_libraries`,
  and its `add_test(NAME geometry.<name> COMMAND test_geometry_<bundle>
  <name> …)` with its properties; likewise `app/tests/bundled/<stem>.cmake`
  and `core/tests/bundled/<stem>.cmake`. The name is unique in its bundle
  (a C++ identifier); `<bundle> --list` lists a bundle's tests and a ctest
  whose name the bundle lacks fails. A test that starts itself again in a
  child process passes its name first (`preview_meshing` does). Programs
  that tools or UI test scripts run by name (`test_exchange`,
  `test_f3d_import`, `test_brep_import`, `test_face_profiles`,
  `test_gltf_export`, `test_chat_agent`, `test_assistant_client`) and the
  platforms' own tests stay programs of their own. A bundle that grows past
  about 30 tests is split, to stay well within the Windows linker's limits
  (LNK1140).

A file name is the test's name (without `app.`) or the test file's stem,
so a test is found by its name. Linux UI tests are scripts
(`tools/ui-*-test.sh`) and need no registration. A UI test that one
registration serves on Linux, Windows and macOS alike (the selection
card, chat, Component from Web and tutorial tests, whose steps are one
Python script) is `cmake/ui-tests/shared/ui-<name>.cmake`, named
`app.ui-${selection_ui_platform}-<name>`; `cmake/SelectionUiTests.cmake`
includes every file there, in sorted order, after it has set what they
share: the platform's name, its lock (`selection_ui_alone`), the command's
prefix (`selection_ui_command_prefix(<display>)`, a hidden X server on
Linux, whose display number is the test's own) and the built web browser
component. Each file carries its own whole condition.

**What a geometry test includes** (mitcad#6631): its own headers, not the
whole geometry, so that a change in one header of
`geometry/include/mitcad/geometry/` compiles the tests that use it and not
nearly every one.
- A test of MitCad's geometry includes `check.hpp` (the checks, the regions
  and names; it brings `profile.hpp`, `shape.hpp` and `naming.hpp`; its
  helpers are defined in `check.cpp`, which `test_geometry` and every
  bundle link, so a test needs none of its own) and, after it, the
  `mitcad/geometry/…` header of every operation it calls and every type it
  names: `boolean.hpp` for `boolean`, `query.hpp` for
  `volume`.
- A test that needs only the checks (`CHECK*`, `kPi`, `near`, `guarded`,
  `throws_with`, `fillet_loss`) includes `check_core.hpp`, which has no
  header of MitCad's.
- A test of an OCCT port patch includes `port_test.hpp`, which brings
  `check_core.hpp` only; the few that use MitCad's geometry include its
  headers themselves.
- Not `mitcad/geometry/geometry.hpp`, which includes them all. The light
  check `geometry-test-headers` refuses it in the shared headers of
  `geometry/tests`, and any MitCad header in `check_core.hpp` and
  `port_test.hpp`.

A missing include is a compile error. After a merge that brings tests
written when `check.hpp` still included everything,
`python3 -I tools/geometry-test-includes.py` puts in what they lack; it
compiles nothing, reads OCCT's headers from a configured build
(`--occt <…/include/opencascade>` for one elsewhere), changes nothing in a
file that has what it uses, and with `--check` only lists what is missing.

**Known failures in geometry tests** (mitcad#2273): a case the geometry
kernel or MitCad's dressup does not build right yet can stay in its test
as a known failure, as in `geometry/tests/test_fillet_bench_cases.cpp`
(the helper and its rules are in the file's header): it says why in one
line, naming the open ticket that covers it where one does, runs and prints its result without failing the
ctest, and fails the ctest as an "unexpected pass" once it builds the
right answer, so that the change that fixes it moves it to the expected
passes. A known failure that waits for the kernel's time limit
(`MITCAD_KERNEL_TIME_LIMIT`) sets that limit far below the operation's
time on the fastest machine that runs the checks, not near its time on
the machine where it was written: otherwise it passes or fails by where it
runs (`cli.gear_end_face_fillet` until port patch 5452, mitcad#5513).

**A slow mitcad-cli test's steps** (mitcad#4855): a `-P` script of a
test of a reported or imported design has
`cmake_minimum_required(VERSION 3.24)` at its top (without it the build
root's CMake 3.28 fails on the file's `IN_LIST`; the light check
`slow-steps-cmake` looks for it, mitcad#6315), includes
`tools/cli/slow-steps.cmake` and runs mitcad-cli under
`mitcad_slow_steps_env` (`MITCAD_LOG_TIMING`, `MITCAD_DRESSUP_TRIES`,
`MITCAD_DRESSUP_TRACE`, and for an import `MITCAD_IMPORT_TRACE`; none of
them changes a result). It writes the command's standard error to
`steps.log` in its work folder, kept until its next run, and prints the
wall-clock time, the import's items of 1 s or more by the report's
`seconds` (`mitcad_slow_items`) and the features, fillet and chamfer
tries, searches past the narrow faces (with their steps' times) and
import definitions of 1 s or more (`mitcad_slow_steps`). Every
run, the bundle checks' included, then says where the test's time went,
with no run of its own to measure it. `cli.chamfer_remnants_reported` does
this. `cli.fillet_wrapped_text_reported` does it for each design's two
runs (mitcad#4916), with `run --timings` too: each run's log
(`steps-<script>.log`) holds its output as well, so the script's steps of
1 s or more are printed beside its features (the `Timing steps[i]` lines),
with the run's wall-clock time, its features' evaluations taken together
and the slowest, and at the end the runs' total and the slowest run. Each
run's line and the end also split its fillets' time into the kernel's
roundings, putting the walked faces on their surfaces and the results'
joins and check (in bundle-dev-971 about two fifths, two fifths and a
sixth). The Python tests of reported designs run mitcad-cli through
`timed_run` (`tools/cli/reported_designs.py`), which times each line of
standard error as it comes and prints, besides the features of 1 s or
more, the steps of a kernel trace the test turns on that took 1 s or more
(`TRACED_STEPS`: the tapered extrusion's `taper-trace:` lines, from one
line to the next; mitcad#4915), the tries and steps whose own line
gives their time (`OWN_TIMES`: `dressup-tries:` with
`MITCAD_DRESSUP_TRIES`, `shell trace: step …` with `MITCAD_SHELL_TRACE`;
mitcad#6054), and every traced line that says why a
step was refused (`TRACE_CAUSE`, `: rejected: `, `: not built: `, printed as
`  cause …` however long it took, mitcad#5995). `cli.taper_many_edges_reported.<case>`
runs with `MITCAD_TAPER_TRACE`, and `core.board_layers.reported` prints the
board insert's steps (`Timing board <step>`, with `MITCAD_LOG_TIMING`;
each layer's parts too, `Timing board copper_top.union` and the rest,
mitcad#5043) and keeps its whole standard error in `steps.log`.
`cli.bend_board` runs with `MITCAD_LOG_TIMING` and `MITCAD_UNION_TRACE`
(`tools/cli/ctests/bend-board-steps.cmake`, mitcad#7177): of each Bend Board
a `Timing bend board F30: 54 hinges, 109 united: hinges … ms, splits … ms,
sides … ms, moves … ms, wedges … ms, union … ms, rest … ms` line says which
part of it took the time (`features/bend_board/timing.rs`).

**A test that ends on a signal** (mitcad#5169, mitcad#7741): a damaged heap
ends a program long after the write that damaged it, in whatever asks for
memory next, and only in some runs. `trace_signal`
(`tools/cli/crash_trace.py`) runs a mitcad-cli command that ended so once
more under valgrind and gdb and prints valgrind's first invalid accesses and
the backtrace into the check's log
(`cli.fillet_letter_pockets_reported`, `cli.revolve_join_swept_ring_reported`).
The second also runs with glibc's own checks on (`HEAP_CHECKS` in its
script), which make a use of freed memory go wrong at once.
`geometry.swept_ring_ball_memory` runs a geometry test under valgrind every
time, on Linux where valgrind is installed
(`geometry/tests/bundled/test_swept_ring_ball.cmake`): an invalid access fails
it also when the plain run goes well.

**One opening for many cases** (mitcad#6052): opening a design evaluates every
feature, so a test of a reported design opens it once and makes its changes
in turn in one `mitcad-cli run`, each taken back with `undo` before the
next, with a query step (`{"query": {"query": "report"}}`) after each and
`--answers` for the answers. `tools/cli/parameter_changes.py` does it for
parameter changes of an imported design and prints each change's time; its
import hands its results over (`import-f3d --result-store`), as the
application's does, and the opening takes them from there. What does not fit
in 100 s goes into a test of its own in the `twice-daily` category.
`cli.sldprt_history_older_blends` does this;
`cli.fillet_wrapped_text_reported` joins its letters' scripts, and opens
each design it saved with the result store of the first opening
(`run --open --result-store`), so that only the features the script added
are evaluated again, which it asserts from the `Timing evaluate` lines; its
two designs run side by side, with `PROCESSORS` for the runner's booking
(mitcad#6576). `mitcad_join_scripts` (`tools/cli/join-scripts.cmake`) joins
the cases of a `-P` script with the `undo` steps between them
(`cli.fillet_slot_notch_reported`). A new
script that only an opened design can run, or that makes an imported body
of a result (a topology study's, a 3MF read back), goes into
`tools/cli/tests/opened-design/`: every script directly in `tests/` is
exported and replayed on the mock kernel (`script_export_tests.rs`), which
says nothing about such a script.
`cli.script_round_trip.<script>` does the same with the geometry kernel for
one script of each feature type
(`tools/cli/script-round-trip-tests.cmake`; a new feature type adds its
script with `mitcad_script_round_trip(<script>)` in its own ctests file).
Every round trip has the same time limit, 400 s (times
`MITCAD_TEST_TIME_SCALE`), with no exceptions: a slower one is a regression
or a design to make smaller.

**Extra slow tests** (mitcad#5264): a test too long for every run (many
minutes of a bundle check) and seldom what a change breaks goes into the
category `extra-slow`, which runs only on request. One line moves a test
there: `LABELS extra-slow` in its `set_tests_properties` (or
`set_property(TEST <name> APPEND PROPERTY LABELS extra-slow)` beside a
test that has labels already), with a note in its comment. No check runs
such a test of its own accord: `tools/check-all.sh` leaves it out in
every mode (scoped, `--full`, `--fresh`, the release gates'), and a
scoped check whose changed files would have selected it says so in one
line, `== ctest: left out: extra-slow <name> (changed); …`; the test
runner (`mitcad-testrun`, so also `tools/test-macos.sh`,
`tools/release-check-macos.sh` and the Windows runs through
`mitcad-testrun.exe`) leaves it out of its selection, names it in one
line (`testrun: left out: extra-slow …`) and never counts it among the
tests that did not run. To run them: `tools/check-all.sh --extra-slow`
(planned with the other ctests: run when their sources changed, every
one with `--full`), `tools/check-all.sh --only-extra-slow` (only they,
whatever changed; without `--only` the configure, build and ctest steps
only), `mitcad-testrun … --extra-slow` or `--only-extra-slow`, or plain
ctest: `ctest --test-dir build/dev -L extra-slow` (`-N` lists them).
`cli.export_large_design_reported` (about 20 minutes) is the first.

**Node-only tests** (mitcad#5268): a test that must never run on the
machine of the check runs (heavy enough that it runs there at about twice
its time on a node while that machine compiles the next bundle) gets the
label `node-only`: `LABELS node-only` in its `set_tests_properties`, or
beside other labels (`LABELS "cli;node-only"`, also with `extra-slow`),
with a note in its comment. In a run with cluster nodes the test runner
(`mitcad-testrun`) makes it wait for a node over the whole run, through the
cluster's queue or by its own placement; a test no node could take (larger
than any node's room) still runs, on the machine of the run, and the run
says so in one line (`testrun: <name> is labelled node-only but runs on
this machine: …`). A run without nodes (a developer's machine, the Windows
and macOS runs, plain ctest) runs it as any other test. The label is not a
place for a test that is merely slow: it waits for a node without a time
limit. `cli.f3d_relationship_contexts` (about 3.3 GiB) was the first (its
checks are a part of `f3d.corpus_designs` since mitcad#6053);
`cli.f3d_edit_reported` and `cli.f3d_mirrored_assembly` (mitcad#4946, about
twice their node time there) followed, and the UI test
`app.ui-linux-tutorials-hold` (mitcad#7279: 35 and 56 s there, 18 s on a
node)
([the runner's rules](../tools/testrun/README.md#tests-labelled-node-only-mitcad5268)).

**Translations:** a branch that adds or changes texts does not refresh
`app/translations/*.ts` itself. The catalogues are refreshed once at the
merge into the target branch (`tools/translations-update.cmake`, the
target `update_translations`, [translations.md](translations.md)), so that
two branches' new texts do not conflict in the same files; only a
translation's own work (filling in `<translation>` entries) edits them.

### Adding a Rust test

A crate's integration tests are a few test binaries grouped by subject,
not one binary per file (mitcad#2496): every binary links the crate with
all its dependencies and their debug information, and a binary per file
took tens of gigabytes and relinked them all at each change. A group is a
folder `tests/<group>/` whose `main.rs` declares the folder's files as
modules (`mod <file>;`, in the order of the names); Cargo builds it as the
test binary `<group>` (`cargo test -p <crate> --test <group> -- <file>::`
runs one file's tests). The groups are subjects: `read` (a reader on its
corpus and on damaged files), the solver's `planar`, `rigid` and
`spatial`, the DXF crate's `files`, and `limits` apart, as it counts the
memory with an allocator of its own.

- **A new test in a file that exists:** nothing to register.
- **A new test file:** put it into the group of its subject and add its
  `mod <file>;` to the group's `main.rs`. A group that grows large (a few
  thousand lines and more of slow-compiling tests) is split into two by
  subject. A new group is a new folder with its `main.rs`; Cargo finds it
  without an entry in `Cargo.toml`.
- Not `tests/<name>.rs`: Cargo builds it as a binary of its own.
  `repo.rust-test-groups` (`tools/rust-test-groups`) fails on such a file,
  and on a file in a `tests` folder (also a library's `src/.../tests/`)
  or anywhere else under `src/` that no `mod` declaration reaches, which
  Cargo would never build or run without a word. Helpers shared by a group's files are a module of the
  group (`crate::common` in the solver's `planar`).
- **Each test stands alone.** The ctests run every test of an integration
  test binary in a process of its own (`core/cargo-tests.cmake`: the
  binary's `--list`, then each test by its exact name), so a test may not
  rely on another test's setup, and its environment, working folder and
  statics are its own. Under plain `cargo test` the files of a group share
  one process, so a test that changes the process's state (an environment
  variable, the working folder, a global allocator) belongs in a group of
  its own. Scratch files go to a folder named after the test
  (`CARGO_TARGET_TMPDIR`, or the system's temporary folder with the
  process id).

The ctest names stay one per crate (`core.<crate>`, parts as
`core.vcs.<part>`), whatever its binaries are. To compare two builds'
tests (a regrouping must keep every test): `cmake -DLIST=<build>/core/cargo-test/tests-debug.tsv
-P core/cargo-tests.cmake -- names <file>` writes a build's tests, and
`tools/rust-test-groups/check-rust-test-groups.py --compare <before>
<after>` matches a test `<test>` of a former binary `<file>` with the
test `<file>::<test>` of its group, and a test its crate no longer has
with the same test in a crate new after (a crate split by topic,
mitcad#2867), and prints the binaries' counts.

### The test runner (mitcad-testrun)

`mitcad-testrun` (`tools/testrun`, mitcad#790; built with the project
beside its other programs: `build\dev\mitcad-testrun.exe` on Windows,
`build/dev/core/mitcad-testrun` on Linux and macOS) runs a build tree's ctests, each as
its own `ctest -R ^name$`, measures each (wall and CPU time, peak memory of
the process tree, the kind of result) and keeps the machine's profiles and
failure scores in `~/.mitcad/test-profiles.json` (`MITCAD_TEST_PROFILES`,
`--profiles`), outside the build trees and mirrors so that they survive
fresh builds. On Linux `tools/check-all.sh` runs its ctests and its corpus
group through it ([the check script](#the-check-script)); macOS merge and
release checks use `tools/test-macos.sh`. The Windows release script takes
it into use on its machine.

- `--measure` (the default): a fixed number of tests at once (`-j`, by
  default the cores / 2), recording only.
- `--schedule`: a memory budget (85 % of the memory) as the hard limit
  with a floor of real available memory (1.5 GiB), a CPU gate (no start
  above 90 % load), longest first with complementary pairing, a priority
  lane for the tests with the highest failure scores (a test predicted to
  run at least 240 s (300 s until mitcad#4054), in the lane or outside it, goes ahead of the lane
  and keeps its first claim on memory, mitcad#3963, mitcad#4038; with
  cluster nodes such a test waits for a node while the machine of the run
  is above its CPU gate, and while no node takes it one is held for it,
  at most half of them; every test that its own runs predict at 5 s or more
  waits for a node that will take it, mitcad#7329, mitcad#7417; through the
  cluster's test queue one of 3 s or more too while this machine's cores are
  busy and a node will take it, mitcad#7469, mitcad#7512), timing-sensitive
  tests only on a calm machine, a hard memory limit per test of at least
  4 GiB and twice its history's peak (none for RUN_SERIAL tests or a
  widely spread history; one rerun alone without a limit after it), a
  disk floor. Tests
  with no history borrow the median of their fixture or label siblings,
  else a guess by kind (UI 1 GiB, corpus 2 GiB, others 512 MiB), and
  while most tests have no history at most the cores / 2 run at once.
- `--changed FILE`: the changed files, a path a line as `git diff
  --name-only <base>` prints them; the tests related to them (the files
  and folders their commands name, the areas their scripts declare in
  `# check-all sources:` lines, a changed crate's tests, a test program's
  own sources) join the priority lane with a failure's raised place.
  The check script gives what the checked tree changes since its merge base
  with the test categories' ref (`MITCAD_TEST_CATEGORIES_REF`, default
  `origin/dev`; `origin/main` only without it, mitcad#6474).
- **UI entries at once** (the ctests `app.ui-*` or labelled `ui`) are
  learnt from the same runs, without a measuring run: each UI entry's run
  records how many other UI entries ran beside it. A failure beside others
  that passes alone is a contention failure (+2 to the failure score, not
  +10): it halves that test's room (the UI entries it may have beside it),
  and three passes with the room full grow it by one. Contention lowers
  only the test's own room, never the machine's cap (mitcad#872,
  mitcad#2124: a few tests sensitive to load held a 12-core VM at 2 of
  its 6): the machine's cap is the bound, `--ui-max` or `MITCAD_UI_JOBS`
  (the scheduler admits a UI entry, as any test, only while its
  predicted memory fits the budget). A cap that an older runner learnt
  lower into the profile file is not read, and the file's next save
  drops it. A machine opts in by giving the bound: then the scheduler
  holds UI entries to it and to their rooms, and reruns a UI entry that
  failed beside others alone after them. Without a bound there is no UI
  cap (the report says `no cap (memory budget)`): the memory budget and
  the CPU rules admit UI entries as every test, and the runs only record
  and learn the rooms (mitcad#2260). Do not change how many UI entries
  run at once (the default without a bound, the bound's handling,
  `MITCAD_UI_JOBS`) without the owner's explicit permission. For the Linux UI tests that `tools/check-all.sh` runs itself,
  `mitcad-testrun --ui-cap` prints the cap to run at, `--ui-rooms` the
  tests' rooms, which it keeps as the scheduler does, and `--record-ui
  FILE` takes the runs back (name, exit status, seconds, UI entries beside
  it).
- `--dry-run` lists the tests in their starting order with predictions.

The budget's basis is `MITCAD_TEST_MEMORY` when set, else the larger of
the physical memory (on Linux the lowest memory limit on the runner's
cgroup path where lower) and, on Windows, the commit limit. **A VM with
dynamic memory** (the Hyper-V Windows VM) reports only its current
assignment as physical memory: run it with `--memory-budget 24G` (a size
is used as given) or `MITCAD_TEST_MEMORY` set to the VM's maximum memory.
**On bare metal** `--memory-budget free` (mitcad#872; `tools/check-all.sh`
gives it there) follows the free memory instead: a test starts while the
memory available exceeds a reserve (`--memory-reserve`, default the larger
of 4G and a tenth of the memory) by its prediction and the running tests'
growth still to come, read again before each start, at most 85 % of the
basis above; the end report gives the budget's range over the run.

macOS merge checks and the release gate use `tools/test-macos.sh`:

```sh
tools/test-macos.sh --build build/macos-release -R '^(app.unit-[0-9]+|app.ui-macos)$'
# First take-up: profile the checks already needed, at serial parallelism.
tools/test-macos.sh --build build/macos-release --measure -R '^tools.testrun$'
```

The default is `--schedule --memory-budget free --corpus-children`, with
history-based concurrency, a 90% CPU gate and current available memory
less a desktop reserve (at least 4 GiB). macOS samples process-group and
descendant RSS; this is accounting rather than a kernel memory limit.
Profiles remain outside the disposable build tree, by default in
`~/.mitcad/test-profiles.json`. `--measure` still defaults to one test.

Qt component workflows that inspect controls, model values and saved
files run on Qt's `offscreen` platform with `MITCAD_TEST_HEADLESS=1`.
They keep the real document/model and widget event handlers, but never
render the OpenGL viewport. Their captures show Qt components, not native
window chrome or the 3D scene. The driver verifies the offscreen platform,
Qt frontend and absence of an OpenGL context. These tests have the `macos_headless`
label: they do not acquire Aqua's lock, consume a desktop/UI lane or
inherit old desktop-contention restrictions. Normal memory and CPU
admission still apply. Each harness owns its settings, files and a virtual
screen configuration. Every headless launch runs a byte-identical copy of
the executable outside the `.app` (`tools/ui-macos-lib.sh`;
`headless_executable` in `tools/ui_macos_lock.py` for the Python
harnesses): the bundled executable starts with AppKit's Regular policy,
can already be active when `main` prohibits activation beside the desktop
tests, and the app's isolation check then refuses to start
(`policy=2 active=1`). `MITCAD_MACOS_HEADLESS_TESTS=OFF` at configure time
runs these same commands and assertions in the normal GUI for comparison.
The hidden view still logs its laid-out `View area`, so scripts that wait
for the window's layout run; any pointer step in the view fails there.
`screenshot-screen` composes the visible Qt windows instead of asking the
window server. The list is `mitcad_macos_headless_tests()` in
`cmake/MacTestScheduling.cmake`: a Qt workflow joins it once it passes
unchanged headless. What still needs the desktop does so for a reason the
offscreen platform cannot give: the 3D view (`expect-viewport`, picks,
sketch and profile hits), or window-server bounds (two Projects cases keep these).

The remaining Aqua tests share `macos_desktop` and the shell's per-user
GUI lock, protecting focus, menus and native input across checkouts.
Audited `macos_gui_harness` workflows may prepare fixtures or verify files
in parallel, acquiring Aqua only for each application lifetime. The scheduler
runs these harnesses apart from tests holding `macos_desktop`, so those tests
do not spend their CTest deadline waiting for Aqua. Viewport
pixels/picking, native controls, system dialogs and physical input retain
their actual platform tests. Headless XPC and offscreen unit tests need no
desktop exclusion. Cargo test builds share `cargo_build`, reserve compiler
memory and allow at most two compiler jobs; timed Metal checks remain
serial. `repo.macos-test-resources` checks the actual registrations and
`repo.macos-ui-lock` checks both desktop exclusion and headless overlap.

Windows (the VM, from the build's folder, `ctest` on `PATH` through
`tools\dev-env\msvc.cmd`): a Job Object per test.
`tools\dev-env\msvc.cmd build\dev\mitcad-testrun.exe --build build\dev
--schedule`. Linux: a systemd user scope per test where the user's systemd
runs (cgroup v2: the working set, `memory.max`), else rusage, the scopes in
the slice the runner itself runs in and the budget a share of the lowest
memory limit on its cgroup path;
`build/dev/core/mitcad-testrun --build build/dev --schedule`. macOS:
rusage. Failures are printed at once and appended to
`<build>/testrun/status.txt`; the end report (`report.txt`: totals,
resource use, the critical path, failures by kind, profiles that changed
much), `results.tsv` and `failures.tsv` (the lines of each failed test's
log that name its failures) go to the same folder; each test's log
(`logs/<test>.log`) holds every line the test wrote (ctest `-V`,
mitcad#2614). Details, the profile
file's format and what is left: [tools/testrun/README.md](../tools/testrun/README.md).

### Environment variables and options for tests

| Variable | Effect |
|---|---|
| `MITCAD_LOG_PICKS=1`, `MITCAD_LOG_VOLUMES=1`, `MITCAD_LOG_TIMING=1` | Log pick positions, body volumes after changes, step durations. With `MITCAD_LOG_VOLUMES` the Build tab's commands also log what they placed as the model measures it (`Joints by component: …`, `Timber fastener …`, `Fastener shaft …`, mitcad#6088; no query for them runs without it). With `MITCAD_LOG_TIMING` the model also writes, on standard error, each evaluated feature's time (`Timing evaluate F4 SheetFlange1: 85.20 ms`, in the app and `mitcad-cli`; each line written at once, so the app's lines of other threads stay whole, mitcad#2673), the time of the material a cut's preview marks red with its parts (`Timing removed material: 84.20 ms, Extrude2, 1 bodies: amounts …, share of the tool …, around the changed faces …, cut of the whole bodies …`, each part with how many bodies it was tried on and gave; the kernel's own `Timing removed material in the kernel: …` before it where the changed faces were looked at, mitcad#6499) and each sheet construction's phases (`Timing sheet chart shape: 9 charts, 58 faces, faces …, sew …, valid …, collisions …, names …, fuse …, apart …, total … ms`, mitcad#2444). With `MITCAD_LOG_TIMING` the 3D view logs each presented frame that drew pointer moves (`Timing pointer to frame: 21.40 ms, drawn after 4.10 ms, 3 move(s)`, mitcad#2997, `app/COMMANDS.md`) and, in sketch mode, each time the places the UI tests read are worked out after a frame (`Timing sketch view places: 0.40 ms`; none for a tool preview's frames). The window title's update at each refresh says what went to the window system (`Timing title: 0.08 ms, unchanged`, or `…, title, modified mark`; mitcad#4322, `app/COMMANDS.md`); a set mark logs its own time and, in a frame of tabs, the frame's parts (`Timing frame tab: 0.05 ms`, `Timing frame title: 0.02 ms, modified mark`, mitcad#4899). Each model job logs the worker's own time apart from the window's wait for it (`Timing worker: 1.10 ms, sketch.drag (began after 0.02 ms)`, mitcad#4603, `app/COMMANDS.md`). Reading or inserting a circuit board logs each of its steps as it ends (`Timing board copper_top: 1234.56 ms`; `file_read`, `outline_and_holes`, each layer's key, `components_and_models`, and in Insert Board `design_built` and `placed`; mitcad#4915, `core/model/src/document/board_design.rs` `BoardSteps`), and each layer's parts before its own line (`Timing board copper_top.union: 1234.56 ms`; `.sweeps`, `.cuts`, `.union_in_plane` (the outlines' caps united in the layer's plane and swept once, mitcad#5994), `.union` (only where that could not be done: the union of the solids), `.inside_check`, `.brep`; mitcad#5043; the two copper sides are built beside each other, so `copper_top` times both sides' building and `copper_bottom` only the adding of its body). The refresh's sketch entities line says what it built of the edited sketch and, in a held drag's step, how many of the other sketches' entities it kept (`Timing refresh sketch entities: 0.31 ms, F2 5 of 8 built, held drag: 8 of other sketches kept`, mitcad#4813, `app/COMMANDS.md`). |
| `MITCAD_LOG_BODY_LOOKS=1` | Logs the appearance and colour the 3D view draws each body of the design in, when they change (`View body looks: F1.b0@O1 finish_steel #cc3333, 1 faces mark_paint #9933cc; …`, mitcad#6717, `app/COMMANDS.md`), how many bodies each change kept as drawn (`View bodies drawn: 10 kept, 0 placed elsewhere, 0 shown again, 2 anew`), and a body whose object is in another look than it asks for (`View drawn look differs: …`, mitcad#6848). The looks are read after every change of the scene, also without a change of the bodies, and what is drawn over them is logged when it changes (`View over the bodies: a preview #95c3f9, 50% see-through; 2 highlights`, mitcad#6924). |
| `MITCAD_LOG_REFUSED_PICKS=0` | With `MITCAD_LOG_PICKS`, leaves out the `Pick refused …` lines of a command input with a refused-pick hint (mitcad#4686, `app/COMMANDS-3.md`): their search tries every face, edge and vertex shown twice, minutes on a large design under a software renderer; for a UI test that reads none of them. |
| `MITCAD_LOG_DATUM_PLACES=0` | With `MITCAD_LOG_PICKS`, leaves out where a click picks the origin's and the construction features' planes, axes and points (`Datum xy at x,y`, `Curve F4 at x,y`, `Drawn joint …`, `Eye origin …`; mitcad#5721): about a hundred picks in the view each time the camera rests or what is shown changes, which a user's window does not make. For a UI test of a large design that reads none of them and measures how the view answers. |
| `MITCAD_LOG_HOVER=1` | Logs the item the 3D view's hover highlights, each time it changes, with and without a command (`View hover: sketch curve c8 of F3`, `View hover: nothing`; mitcad#7716, `app/command-notes/own-geometry-over-axes.md`). |
| `MITCAD_TEST_DENSE_LEAST=<count>` | From how many entities, regions and faces of a feature on the view treats a sketch or a feature as dense (`app/view/DenseSketch.hpp`, `app/command-notes/dense-sketch-picks.md`, mitcad#6402), instead of its own counts: a UI test sees with a small sketch what a drawing of tens of thousands of curves gets. |
| `MITCAD_LOG_PICKS_ONLY=<regular expression>` | With `MITCAD_LOG_PICKS`, a command input's and the idle selection's pick places (and the `Pick refused …` places) are searched and logged only for the items whose line, up to its ` at ` (`Pick face F23.b0/<face> at `, `Pick occurrence face F23.b0/<face> in O14/O8 at `), the expression matches; the places of those are the same as without it (mitcad#5736, `app/COMMANDS-3.md`). For a UI test of a large assembly that clicks a few items: searching every face, edge and vertex of about 50 bodies took 26 s and more at each input's activation and each `click-pick`. Every search logs its cost before its `Pick places:` (`Searched pick places: 3 found, 16000 items, 40 wanted, 40 taken; 120 ms, 90 view picks in 80 ms, 30 pixels again, item tests 2 ms (only …)`). |
| `MITCAD_LOG_PLACES=1` | Logs where things are in the window (`Drawing annotation 3 at x,y`, `Ribbon SOLID/CREATE at x,y`, `View area x y w h`), the lines the UI tests click by, in a run that is no UI test, to debug (mitcad#6626). `MITCAD_TEST_SYNC=1` and `MITCAD_TEST_INPUT` have them logged too, so a UI test sets nothing more; without any of the three they are neither worked out nor logged (`uiPlacesLogged()`, `app/framework/Diagnostics.hpp`; [app/COMMANDS-2.md](../app/COMMANDS-2.md#logs-that-ui-tests-read)). A new function that only makes places starts with that question, after any layout it settles for the user. |
| `MITCAD_VIEWPORT_SCALE=0.5` | For a UI test that reads no pixels of the 3D view (mitcad#7624, `app/view/ViewportSamples.hpp`): the scene is drawn at this part of the view's width and height (0.1 to 1) and stretched to the view, without multisampling. The view's size, its picks and the places it logs stay the same. In the Floating layout the view is as large as the window, about 2.5 times the Docked view's pixels, and a software renderer's frames cost that much more; the UI test library sets it by its rule (`UI_VIEW_SAMPLES`, mitcad#7633, [Linux UI tests](#linux-ui-tests)). |
| `MITCAD_VIEWPORT_DEPTH=drawn` or `copied` | How the 3D view puts its depth back within a frame (mitcad#8086, `app/view/ViewportDepth.hpp`): by drawing it, the default on Linux with NVIDIA's driver 470 or older, or by a copy, the default elsewhere. For a test of the drawn way on a renderer that copies, and to compare the two on one computer. |
| `MITCAD_VIEWPORT_LAYER_UPLOAD=whole` | Diagnostic override (mitcad#2997, `app/view/ViewPaintLayer.hpp`): the view's paint layers (sketch mode's overlay, the dimensions shown) upload their whole picture at every paint instead of the changed parts alone, to compare the two with `MITCAD_LOG_TIMING`'s `Timing pointer to frame` on one build and setup. |
| `MITCAD_TEST_FRAME_HOLD_MS=<ms>` | Every frame the 3D view presents holds the window's thread that much longer, as a slow swap does; read at each frame, so that the test step `set-env` begins it in a running application (mitcad#8159, `app/command-notes/pointer-frames.md`): for a test of what the view shows while pointer moves come faster than frames (the test step `pointer-frames`). |
| `MITCAD_VIEWPORT_MOTION=full`, `one-pass` or `no-edges` | Diagnostic override (mitcad#7385, `app/view/MotionRelief.hpp`): every frame that moves the 3D view's camera is drawn as at rest, with each body's faces and edges once, or without the edges, to compare them by the `View navigation cost` lines on one machine; unset or `auto`, the view decides. |
| `MITCAD_MESH_TRACE=1` | Log the view's display meshings (faces kept, reused, meshed, BRepMesh's phases, the slowest faces, planes the final tier triangulated again after Delabella, mitcad#644) and, on standard error, any meshing a presentation does on the UI thread (mitcad#635; also `test_app_view preview_meshing --bench`). |
| `MITCAD_SETTINGS_DIR` | Settings as an INI file in this folder. |
| `MITCAD_AUTOSAVE_DIR`, `MITCAD_TEST_AUTOSAVE_SECONDS` | Recovery folder and autosave interval. |
| `MITCAD_TEST_RECOMPUTE_DELAY_MS=n[,job=m...]` | Every feature computed in a job takes n ms longer (`400,undo=800`), to exercise the progress dialog. A live MCP query run as a job (mitcad#2540) is its job by the query's name: `interference=15000` makes the interference check, `assembly_path=…` each probe of an assembly path that long, ending early on a cancel. `selection card=6000` makes each measurement of the selection card that long, ending early when it gives way (mitcad#7910). A live `model_render` (mitcad#5519) is the job `model_render`: `model_render=8000` makes each picture that long, ending early on a cancel. |
| `MITCAD_COMPUTE_INLINE=1` | Jobs on the UI thread, for a debugger. |
| `MITCAD_TEST_OCCT_CRASH=<operation>` | That kernel operation (e.g. `fillet`, or Section Analysis' `clip` and `section`) crashes like an access violation in OCCT; also in `mitcad-cli`. |
| `MITCAD_TEST_KERNEL_HANG=<seconds>` | Every kernel call that may not return (fillets, chamfers, shells and offsets, sweeps, lofts, modelled threads, healing, Move Face: `core/ffi-kernel/src/kernel/abandon.rs`, mitcad#1922) first waits that long, deaf to any cancel and limit, as a call that does not return; with `MITCAD_KERNEL_TIME_LIMIT=<seconds>` (0: none, 300 by default) it is given up at that limit (not Move Face and tapered extrusions, which only a cancel gives up; mitcad#1917; `cli.kernel_time_limit`, `tools/ui-kernel-cancel-test.sh`). |
| `MITCAD_TEST_BOOLEAN_HANG=<seconds>` | Every boolean of the geometry kernel (join, cut, intersect, unions, the joins of a pattern's copies: `core/ffi-kernel/src/kernel/abandon.rs`, mitcad#6181) first waits that long, deaf to any cancel, as one in a stretch that asks nothing. Apart from `MITCAD_TEST_KERNEL_HANG`, which leaves the booleans as they are; a boolean is given up on a cancel only, so `MITCAD_KERNEL_TIME_LIMIT` does not end it (`test_booleans_given_up` in `core/tests/test_bridge.cpp` sets it with `set_test_boolean_hang`). |
| `MITCAD_TEST_COMPARE_LIMIT=<seconds>` | The seconds, on the import's clock, after which the `.f3d` import gives up its comparison of one final body (without it 20 past the comparison's own; `core/import-replay/src/refs.rs`), so that a test of a comparison that does not return ends soon (`core.f3d_import`, mitcad#6827) |
| `MITCAD_TEST_CONTINUED_HANG=<seconds>` | Every kernel call that goes on past a cancel (a body's section for the sketch's section snaps, mitcad#4163, and a body's triangulation for a simulation study's glyphs, mitcad#8221: `core/ffi-kernel/src/kernel/abandon.rs`) first waits that long, deaf to any cancel, as one slow face of a large assembly: the read gives way to the next edit at once and the next read takes the section. |
| `MITCAD_TEST_OCCT_OUT_OF_MEMORY=<operation>` | An allocation in that kernel operation (e.g. `extrude`), or in that step of a fillet or chamfer (e.g. `narrow face radius`), fails with `std::bad_alloc`: the operation fails "out of memory" (mitcad#80). |
| `MITCAD_TEST_OCCT_ALLOCATION_FAILS=<operation>` | An allocation of OCCT's collections fails in that kernel operation (e.g. `extrude`) or in the healing of a body built from B-rep data (`heal`), and is caught there as OCCT's checker catches its failures: only OCCT's count of failed allocations tells, and the operation or the body's build fails "out of memory" (mitcad#132). `face join`: in the join of faces on one surface, which is then not made; `face join group`: in the merge of one group of such faces, which stays apart; `fillet check`, `left sharp check`, `crossing bevel check`, `ridge check`, `remnants check`, `dressup side` and `dressup check`: in one of the checks round a fillet or chamfer, outside the kernel's operations, and that feature fails "out of memory" (W-1024). `seam move`: in the search for a seam to move before a shell, which fails the same way (W-1030). Under a command's memory guard each of these but the two of the join refuses the whole command. |
| `MITCAD_DRAWING_TRACE=1` | Print a line per drawing view projected, sheet drawn and view added on standard error, with the phases of the hidden-line removal (`compare` and `parts` also time the other algorithm and each body alone, `phases` prints each phase as it ends, for a projection that does not finish, `exact` takes the exact algorithm where the quick path would be taken, mitcad#5633, `drawn` prints the lines each sheet drawn or exported draws, mitcad#6056; [performance](performance.md#drawing-views-mitcad962), mitcad#962). |
| `MITCAD_CHECK_INPUTS=1` | Report operations that modify their input shapes ([architecture](architecture.md#geometry-kernel)). |
| `MITCAD_CLOUD_AVAILABLE=1` | MitCad Cloud available for the run (mitcad#2988, `app/cloud/CloudConsent.hpp`): its commands, the start page card, Send Feedback's offer, the account indicator and its Preferences pages shown; `0` hides them whatever the preference `cloud/available` says. Without it the preference decides (on by default since mitcad#3094; `false` hides the Cloud); a UI test that sets `MITCAD_TEST_CLOUD_ENABLED` has the Cloud available. |
| `MITCAD_NO_FAR_FEATURES=1` | Booleans on perforated bodies work on the whole body and cut a pattern's copies at once ([architecture](architecture.md#geometry-kernel)), for comparisons. |
| `MITCAD_NO_PATTERN_RUNS=1` | Patterns of features join or cut each feature's copies on their own instead of a run of features in one boolean ([architecture](architecture.md#geometry-kernel), mitcad#855), for comparisons. |
| `MITCAD_NO_NEAR_COPIES=1` | A mirror's `combine` joins every image with its body whole, also a near copy of it ([reference/solid-features.md](../core/model-api/src/reference/solid-features.md#mirror)), for comparisons. |
| `MITCAD_THREAD_JOIN_ARCS=0` | A modelled thread with `whole_faces` leaves a rounded profile's arcs (rational surfaces) a face a turn; by default it joins them into whole faces too since mitcad#5517 ([reference/holes-machine-elements.md](../core/model-api/src/reference/holes-machine-elements.md#modelled-threads-traces-and-switches)), for comparisons. |
| `MITCAD_THREAD_PLACE=0` | Every hole's or boss's modelled thread is cut on its own; by default those alike take the faces the first one's cut made, moved ([architecture](architecture.md#geometry-kernel), mitcad#6079), for comparisons. |
| `MITCAD_THREAD_WHOLE=0` | Every modelled thread is left a face a turn, also one with `whole_faces` (the `.f3d` import's) ([architecture](architecture.md#geometry-kernel), mitcad#4987), for comparisons. |
| `MITCAD_RESULT_STORE` | Result store folder; `off` disables it. |
| `MITCAD_RESULT_STORE_MIN_MS` | Store results that took at least this long (default 100); quicker ones only when cheaper to restore than to evaluate (mitcad#882). |
| `MITCAD_STORE_QUICK=0` | Store no quicker results than `MITCAD_RESULT_STORE_MIN_MS` (also in `mitcad-cli`), for comparisons. |
| `MITCAD_MESH_WALL_FACTOR` | The analysis mesher's thin-wall sizing: an element along a wall at most this many times its thickness (default 0: none; 1: the thickness), for comparisons (`core/tetmesh/README.md`, mitcad#5585). |
| `MITCAD_MESH_INSERTIONS` | The analysis mesher's improvement inserts at most this many vertices (default: half the constrained tetrahedralisation's tetrahedra, at least 1 000, at most 50 000), for comparisons (mitcad#5585). |
| `MITCAD_MESH_IMPROVE_PASSES` | The analysis mesher's improvement makes at most this many passes (default FieldCraft's 10; 200 tries the later FieldCraft's own end of the schedule), for comparisons (mitcad#5842). |
| `MITCAD_MESH_STAGES=1` | The analysis mesher says on standard error how long each part of a body's meshing took, as it ends (`mesh stage: volume-mesh 41.3 s`); the comparison with the reference meshes sets it and prints each body's `stages:` line, also for a body stopped at the time limit (mitcad#5949). |
| `MITCAD_SOLVE_STAGES=1` | A simulation study's solve says on standard error how long each of its stages took, as it ends, and what came between two of them (`solve stage: Assembly 2.1 s`, `solve stage: before Factorisation 3.0 s`). A nonlinear study adds a line per load increment with the time of its elements and of its linear solver (`solve stage: increment to 0.1250 % of the load, 5 iterations: elements 1.2 s, linear solver 3.5 s (stiffnesses 4 in 1.5 s, inner iterations 210)`: the stiffnesses made ready and the iterative solver's own iterations, mitcad#7338) and, when it did not converge, one with the reason (`solve stage: increment given up: …`), which `cli.simulation_nonlinear_whole_steps_reported` prints. A search for the lightest shape also says what each body it analysed gave (`solve stage: body 3, 2.1 s: factor 1.990, …`; mitcad#6645). A study that used the direct solver ends with its factorisations' and its solves' number and time (`solve stage: direct solver: factorisations 2 in 1.20 s, solves 33 in 0.90 s`), which `cli.simulation_modal_large` prints (mitcad#7084). |
| `MITCAD_FLOW_BENCHMARKS` | The airflow solver's published cases at the sizes a study uses, minutes to hours each: `all`, or one of `cavity`, `cylinder`, `sphere`, `sphere-fast`, `plates`, `car` (`core.flow`, `core/flow/README.md`, mitcad#6076); unset, they are passed over. |
| `MITCAD_SIMULATION_CACHE` | The simulation studies' results folder of a design outside a project, instead of `simulation` in the user's cache folder: the Windows and macOS UI tests give each run an empty one of its own (`tools/ui-windows-lib.ps1`, `tools/ui-macos-lib.sh`), as `XDG_CACHE_HOME` does on Linux (mitcad#1335). |
| `MITCAD_DISPLAY_MESH_WRITER=0` | An open stores its display meshes in its own job instead of after the open on the writer's thread (mitcad#880). |
| `MITCAD_MESH_DURING_RECOMPUTE=0` | An open meshes its bodies for display only after its recompute, not each body once no later feature changes it (mitcad#881). |
| `MITCAD_PROJECTS_DIR` | Where New Project creates projects instead of Documents/Mitcad. |
| `MITCAD_GIT` | git program for remotes when Preferences chooses none (the app never sets it: Preferences' choice is held under a lock in `core/vcs`, mitcad#6034). |
| `GIT_AUTHOR_*`, `GIT_COMMITTER_*` | Not to be exported before `check-all.sh` or `ctest`: the version-control tests (`core.vcs.rest`, `cli.remote`) then fail. |
| `MITCAD_LIBRARIES_DIR` | Where fetched component libraries are kept (default: `libraries` in the user's local data folder). |
| `MITCAD_TEXTURES_DIR` | The texture cache of Edit Appearances' texture sources: thumbnails and fetched maps (default: `textures` in the user's local data folder; mitcad#315). |
| `MITCAD_TEXTURE_FIXTURES` | The online texture sources' requests answered by files of this folder (`<folder>/<host>/<path>`, the query left out; a missing file is HTTP 404) instead of the network: UI tests (`tools/ui-appearance-polyhaven-test.sh`, mitcad#313). |
| `MITCAD_TEST_LIBRARY_TEXTURES` | `1`: a library look set in a UI test run may ask whether its texture may be fetched from the internet, as outside tests (mitcad#4092, `app/materials/LibraryTextures.hpp`); without it a test run never asks by itself. |
| `MITCAD_TEST_REMOTE_RETRY_SECONDS` | First push retry delay instead of a minute. |
| `MITCAD_TEST_REMOTE_CHANGE_CHECK_SECONDS` | Age of the last fetch after which the first change refetches (default two minutes). |
| `MITCAD_TEST_LIVE_RETRY_MS` | The live updates' first delay before connecting again to a broker (default one second, doubling up to five minutes; with this, up to 20 times it). |
| `MITCAD_MOSQUITTO` | The mosquitto program for the live updates' tests, when it is not on `PATH` or in the usual places. |
| `MITCAD_TEST_LIVE_CA` | A PEM file of certificate authorities the app's live updates trust besides the system's (the test broker's, `tools/ui-live-test.sh`). |
| `MITCAD_NO_UPDATE_CHECK=1` | No update checks; update test variables, read only by a build with `MITCAD_UPDATE_TEST_HOOKS`: [updates.md](updates.md#the-test-hooks). |
| `MITCAD_TEST_PREFERENCES_SHOTS` | A folder where the Preferences pages whose list takes the page's height (Navigation, Cloud) save a picture of their window each time they log their layout, `navigation-<area height>.png`, `cloud-<area height>.png` (mitcad#1394, `tools/ui-preferences-test.sh`, `app.ui-windows-preferences`). |
| `MITCAD_SKETCH_FIRST_DIMENSION_SCALE=0` | Preferences › Sketch › *Scale the sketch to its first dimension* is off until it is saved (mitcad#860); the UI test libraries set it, so that their drawn sketches keep their sizes. |
| `MITCAD_SKETCH_PROJECT_FACE=0` | Preferences › Sketch › *Project the face's edges into a sketch on a face* is off until it is saved (mitcad#2051); the UI test libraries set it, so that their sketches on faces start empty. |
| `MITCAD_REMEMBER_PANEL_VALUES=0` | Command panels start from their definitions' defaults and keep nothing on OK: no remembered Fillet Radius or Chamfer Distance (mitcad#1028, [app/COMMANDS.md](../app/COMMANDS-3.md#remembered-values)), and no Thread starting from the last thread's settings on a face of its size (mitcad#1298); the UI test libraries set it, so that a value one step gives never changes where a later step's panel starts. |
| `MITCAD_TEST_WHEEL_CHOOSES=1` | The wheel over a command panel's closed drop-down steps its choice, as before mitcad#3593, instead of scrolling the panel or card under it ([wheel handling](ui-reference/states.md)); the Windows UI test library sets it, as a drop-down's list closes as soon as it opens in session 0 and its tests choose with the wheel (`Ui-WheelLogged`). A picker's drop-down (mitcad#2924) still never steps. |
| `MITCAD_TEST_INPUT_STATE=<command id>:<input>=disabled\|folded[;...]` | That command's value input has its field disabled (as `InputDef::enabled` saying no does) or starts a section of the panel folded at the start (`Test section`), logged `Test input state: <command id> <input> <state>`: for UI tests of a handle whose field is disabled or folded away, which no command has of its own (mitcad#3917, `tools/ui-handle-field-focus-cases-test.sh`). Read when the commands are registered (`CommandRegistry::add`). |
| `MITCAD_START_PAGE=0`, `MITCAD_START_PAGE=1` | `0`: MitCad never starts on the Start tab (mitcad#1258, [app/COMMANDS.md](../app/COMMANDS-3.md#the-start-tab)); the UI test libraries set it, so that every test starts on an empty design. `1`: the Start tab at launch by its *Show start page at launch*, also in a UI test script's run (`MITCAD_TEST_INPUT`), which without the variable starts without it. |
| `MITCAD_TEST_NEW_DESIGN_TIME=2026-12-27T15:30:00` | The local time that new designs are named by, instead of the clock's (mitcad#8218, [app/command-notes/new-design-names.md](../app/command-notes/new-design-names.md)). |
| `MITCAD_TEST_SPLASH=1` | A test's run shows the splash screen where a person's start would (mitcad#8097, [app/command-notes/start-up.md](../app/command-notes/start-up.md)); without it no test run shows one. |
| `MITCAD_TEST_START_HOLD=1` | The start stands still before its first window shows until a later start handed over to it, at most 30 s (mitcad#8097, `tools/ui-start-splash-test.sh`). |
| `MITCAD_NEW_DESIGN_VIEW=0` | A new design opens as before mitcad#1683, in the exact isometric view with its origin hidden, not looking at Top with the origin shown and centred, and a design opened at the start stays in that view instead of the default view of mitcad#1698 ([app/COMMANDS.md](../app/COMMANDS.md)); the UI test libraries and the Python UI tests set it, as their tests were written for; `tools/ui-new-design-start-test.sh` sets `1`. |
| `MITCAD_LANGUAGE=en\|fi\|hu\|xx` | The interface language, over Preferences › General › Language; `--language` comes first (mitcad#1460, [translations.md](translations.md)). The UI test libraries and the Python UI tests set `en`, so that every test reads English texts whatever the machine's language; `xx` is a test build's pseudo-language. |
| `MITCAD_LOG_UNTRANSLATED=1` | Every text no catalogue translated is logged once, `Untranslated: <context>: <text>`, and every text found only without its context, `Fallback: <context>: <text>` (in a language other than English; [translations.md](translations.md#the-pseudo-language)). |
| `MITCAD_TEST_LOG_URLS=1` | Addresses the app would open in the browser (a report's issue form) are logged, not opened; the UI test library sets it. |
| `MITCAD_FEEDBACK_REGION_DUMP=<path.png>` | Send Feedback on a Region writes each region picture as a PNG there (the second of a run to `<path>-2.png`, and so on) and logs `Feedback region image written: <path>` (mitcad#3961; `tools/ui-feedback-region-test.sh` checks the two written pictures when it is set), to look at the picture after a visible run. |
| `MITCAD_LOG_TYPED_TEXT=1` | Text fields are logged as they change: `File dialog <title>: <text>` (Qt's file dialog's file name), `Dialog field <title>: <text>` and `Panel field <input>: <text>` (typed into another dialog's field or a command panel's input; never a password); the UI test libraries set it (`app/framework/TypedTextLog.hpp`). |
| `MITCAD_TEST_CRASH=app\|app-exception\|model-worker\|import-worker\|render-worker` | That process (or the model's worker thread) crashes as an access violation would (`app-exception`: the application throws an exception nothing catches, mitcad#773); on Windows `app-<end>`, `import-worker-<end>` and `render-worker-<end>` end that process by `fast-fail`, `heap-corruption`, `invalid-parameter`, `pure-call`, `stack-overflow`, `abort` or `heap-fault` (mitcad#7060, mitcad#7667), for the crash reports' tests ([app/COMMANDS.md](../app/COMMANDS-2.md#feedback-and-error-reports)). |
| `MITCAD_TEST_PARSER_PANIC=<file name or path>` | The reader of that file panics as a parser bug would (mitcad#922; `core/model-base/src/reader_guard.rs`): in the application's guarded readers (`dxf_info`, `svg_info`, the DXF and SVG inserts, the print settings' read) the panic becomes their error; in the import process's listings (`--list-references`, `--list-links`) it ends that process (`core.bridge`, `tools/ui-import-listing-test.sh`). |
| `MITCAD_CRASH_DIR` | Where crash reports go instead of `crashes` in the local app data (the app sets it for its workers, with `MITCAD_CRASH_PARENT`). |
| `MITCAD_CORE_DUMPS=1` | Linux: `mitcad-cli`, `mitcad_run_parallel` and the corpus tests may leave core dumps (see *Core dumps* below). |
| `MITCAD_RENDER_SAMPLES`, `MITCAD_RENDER_SCALE=0.5`, `MITCAD_RENDER_TEST_SCENE=1`, `MITCAD_RENDER_WORKER` | The rendered view's samples per pixel; the part of the view's width and height it is rendered at, for a UI test that reads colours and not sharpness (mitcad#7669: in the Floating layout the view is as large as the window, about 2.5 times the Docked view's pixels, each of them rendered, denoised and converted on the processor); the fixed test scene instead of the document; another render worker than `mitcad-render` next to the app, also over the one picked in Preferences ([rendering.md](rendering.md)). |
| `MITCAD_CARGO_SWEEP=0`, `MITCAD_CARGO_JOB_MIB` | The crates' test builds (`core.cargo_build*`): no sweep of stale units after the build; MiB of available memory per cargo job instead of 2560 (in `check-all.sh`'s default `CARGO_BUILD_JOBS`, instead of 3072, and for its crates' test build beside the build step, instead of 7168) ([the crates' test builds](#the-crates-test-builds-sweep-jobs-debug-information-linker)). |
| `MITCAD_TEST_PRINT_PDF=<file>` | File › Print (mitcad#1089) shows no system print dialog: it prints to this PDF file through `QPrinter` (`printing::askPrinter`, logged `Print dialog skipped (test): printing to <file>`): `tools/ui-paper-print-test.sh`, `app.ui-windows-paper-print`, the print steps of `tools/ui-drawings-test.sh` and `tools/ui-build-test.sh`. |
| `MITCAD_TEST_PRINTER=<printer name>` | File › Print (mitcad#5532) shows no system print dialog: it prints to that system printer (`printing::askPrinter`, logged `Print dialog skipped (test): printing to printer <name> as job <job name>`; `Print dialog skipped (test): no printer <name>` and nothing printed when there is no such printer). `MITCAD_TEST_PRINT_PDF` comes first. `app.ui-windows-print-pdf-name` prints drawings to Microsoft Print to PDF and records the file name its save dialog offers. |
| `MITCAD_TEST_BUILD_UPGRADE_REFUSED=1` | `build_upgrade` refuses a design with BUILD connectors of the first placing rule, as a refused edit would: opening such a design still works, with a warning (`cli.build_upgrade_refused`, mitcad#1151). |
| `MITCAD_TEST_PAINT_LAYER_FAILURE=gl-error\|slow-frame` | The 3D view's overlay layer fails (mitcad#2406, `app/view/ViewPaintLayer.hpp`): `gl-error` reports `GL_OUT_OF_MEMORY` after every texture upload of a paint layer (the BGRA one, then the RGBA one), `slow-frame` counts every upload and draw as taking 5 s; the paint layers (sketch mode's overlay, the dimensions shown outside sketch mode) are then widgets over the view for the session, and every widget paint whose drawing changed logs the pixels it drew (`tools/ui-paint-layer-fallback-test.sh`). |
| `MITCAD_TEST_GL_FAILURE=init\|reconnect\|throw\|framebuffer\|lost-context` | The 3D view's attach to the graphics card fails (mitcad#2125, `OcctViewer::initializeGL`): `init` its first attach sees a driver that answers no GL version, as after a driver reset; `reconnect` the attaches after it; `throw` makes those throw `Standard_NullObject` where OCCT's `OpenGl_Context::Init` did. While it is set, a move of the view to another window, or a screen change of its window (the TestDriver's `screen-change`, which tells every shown window that its screen changed), counts as Qt making its surface again on every platform; `throw` also makes Component from Web's screen change (`CefView::screenChanged`) throw, which it catches and logs once. It is read at every attach: the TestDriver's `unset-env MITCAD_TEST_GL_FAILURE` (or `set-env NAME VALUE`, for `MITCAD_TEST_*` variables only) ends the failure while the app runs (`tools/ui-gl-failure-test.sh`, `app.ui-windows-gl-failure`). On Linux through EGL, `start` makes the first start's graphics check fail for every EGL context of Qt's (mitcad#2292, `framework/GraphicsStart.hpp`): MitCad then starts again in the same process on X11 with GLX, where the window draws and the 3D view draws in its own EGL context, read back into the window; `start-view` does the same and makes the 3D view's own EGL context fail in every start, so that the window draws and the 3D view says it cannot start (`tools/ui-gl-start-failure-test.sh`). On Windows (mitcad#3418) `framebuffer` unbinds Qt's framebuffer before each frame's check of it (`OcctViewer::qtFramebufferProblem`), so that the frame fails as one that would not reach the window; `lost-context` releases the thread's context after every attach, as a failing `wglMakeCurrent` inside OCCT does, and Qt's is made current again (`OcctViewer::restoreQtGlContext`; both runs of `app.ui-windows-gl-failure`). |
| `MITCAD_TEST_GL_RESET=<value>` | A graphics driver reset (mitcad#3319, `OcctViewer::paintView`): each new value, also one set while the app runs with the TestDriver's `set-env MITCAD_TEST_GL_RESET <value>`, makes the 3D view's next frame find its context reset, with the context left working. The view lets go of OCCT's resources (`OpenGl_GraphicDriver::ReleaseContext`), attaches again through `initializeGL`'s reconnect path and logs `Graphics reset detected: simulated by MITCAD_TEST_GL_RESET=<value>; view rebuilt` (`tools/ui-gl-reset-test.sh`, `app.ui-windows-gl-reset`). A value that starts with `lost` (`lost-1`) takes the branch the view cannot recover from (mitcad#5587, `OcctViewer::releaseLostGl`): OCCT's context is taken as one that cannot be made current, so the view is lost until MitCad restarts (`OcctViewer::loseGlForGood`: the message once, the view hidden, no later OpenGL call of the view's) (`tools/ui-gl-reset-lost-test.sh`). |
| `MITCAD_SHELL_TRACE=1` | Shell prints `shell trace:` lines on standard error (mitcad#2050, `geometry/src/shell_cavity.cpp`): why the geometry kernel's offset failed, what the cavity it falls back on found (the plates, thin faces and faces under removed ones), each step of it that failed (an inward offset with its `BRepOffset_Error` code, a thin part or rounding that could not be taken away, a kept face the cavity cut into) and a refused result, for a design whose Shell fails. Since mitcad#3628 also the body's face count and the time of each step (`geometry/src/faceops.cpp`, `shell trace: step <what>: <s> s`, or `failed after`): the outward and inward offsets, the inward offset's checks that its faces do not cross and that it meets no face of the body, the hollow body, the thick solid, the result's check, the walls' notes, the cavity and the whole shell, for a shell that takes long (a modelled thread's body). Since mitcad#6054 also the stretches of the cavity (`CavityLaps` in `geometry/src/shell_cavity.cpp`, `shell trace: step cavity: <what>: <s> s`): each inward offset, its check and its crossings, the thin parts and tight roundings taken away and the body measured without them, and the cavity's cut out of the body and its checks; one that ends in `, whole` holds the offset's own lines before it. Since mitcad#6070 also `step whether Rounded builds the wall`, asked by a refused Sharp shell, the ways of the cavity after the body as it is (the cuts along cylinders filled, the balls the body lies in, the body's faces on one plane made one, the parts narrower than the wall taken away at once, the kernel's wall without them and, where that stands, whether those parts alone were taken away), before the last of them the largest tolerance of the cavity's body after its offsets and of the body as it came, which that way starts from, and at the end what the shell worked out once and was asked for again (`shell trace: kept in this shell: <n> bodies without faces (<n> asked for again), <n> moved corners (<n> asked for again)`). Since mitcad#4046, where the wall follows a modelled thread (`threaded_shell` in `geometry/src/thread.cpp`), the grooves', the plain inside's, the solid's reach and the cut spans' extents along the thread's axis, and the step that failed (`shell trace: the wall along the thread failed: <step>`) before "the shell's wall could not be made to follow the thread", which does not tell the steps apart. Since mitcad#4422, where the cavity fills the cuts along cylinders (`shell_by_filled_cuts`), each cut it found (the cylinder's radius, its walls and the angle they span, its extent along the axis and the floors that close it); whether a cut fills exactly is traced by mitcad#4370's line, with the fuzzy value of its second measure (mitcad#4422: 0 first, then a millionth of the body's size). Also the walls of cuts that go with their cut rather than as thin parts, and the body's faces on one plane made one (`cavity: the body's faces on one plane made one: <n> faces of <m>`) where the cavity of the body as it is built nothing. Since mitcad#4486, the closed offset's merge of neighbouring faces on one plane (`merged_on_planes`: how many faces were merged, or that the merge failed), and the faces the walls' notes find without an offset named after them, with the names the inside of the wall has. Since mitcad#5467 also a line as each timed step begins (`shell trace: step <what>: begins`), so that a shell that never ends shows the step it runs in: the steps begun with no end after them (`tools/cli/hang_watch.py` lists them, with the shell's trace, when a watched test with MITCAD_SHELL_TRACE stalls), and the kernel's offset of the shell (the thick solid and the inward offset) traced by its steps as the import's offset is since mitcad#5517 (`shell trace: the kernel's offset: ...`: each step it reports its progress from as it enters it, pieces of a quarter of a second or more, and at its end the steps that took longest). Since mitcad#6070 each of the cavity's own offsets is traced so too (`shell trace: the cavity's offset: ...`, `kernel_offset_ran` in `geometry/src/shell_cavity.cpp`). |
| `MITCAD_STEP_TIMES=1` | The times alone of the steps `MITCAD_SHELL_TRACE` times (`TracedStep` in `geometry/src/shell_cavity.hpp`, `shell trace: step <what>: <s> s`), without the rest of that trace, whose checks of each step's shape lengthen the run (mitcad#6822). Beside the shell's steps those of the region Replace Face and a draft from a parting line trim with (`region: ...`: space divided, each cell's volume, whether it lies on one side of the body's surface, its share inside the body, the join, the cut, their faces merged, the result's check), those of the check of a shell's wall for crossing faces (`the wall's faces: ...`, its beginning and its end too, by which `cli.shell_sharp_reported` tells that it did not run out of its time) and of that draft (`parting: ...`: the drafted surfaces, the faces drafted at once or one chain alone, the checks); a step's time holds that of the steps inside it. |
| `MITCAD_SHELL_DUMP=<folder>` | Shell writes the geometry kernel's thick-solid input and result as `shell-<stamp>-<n>-thick-input.brep` and `shell-<stamp>-<n>-thick-result.brep` (the stamp per process) into the folder (mitcad#2462, `geometry/src/shell_cavity.cpp`), and where it falls back on the cavity, that route's input and its result before the result's check as `…-cavity-input.brep` and `…-cavity-result.brep` (mitcad#2494, `geometry/src/faceops.cpp`), the input of each of the cavity's offsets as `…-cavity-offset-input.brep` and, with `MITCAD_SHELL_TRACE`, an offset that comes out invalid, or that the kernel refuses once it is built (mitcad#6807), as `…-cavity-offset.brep` (mitcad#2968), so that a failing or invalid result can be taken apart in DRAW or the OCCT lab; with `MITCAD_SHELL_TRACE` the trace names the files. |
| `MITCAD_TEST_3DXWARE=1` | Windows: the 3DxWare runtime's stand-in (mitcad#2152, `app/platform/windows/SpaceMouse3DxWare.cpp`) loads in place of the installed `siappdll.dll` and reports one device, `Test 3D mouse`, so the 3D mouse's backend asks for MitCad's window at the moment a real driver start does; it opens the device only for a window and sends no events (`app.ui-windows-space-mouse-3dxware`). The test driver's `space-mouse-test-driver driver-stopped|device-closed|device-gone|back` stops its driver, closes or removes its device and brings it back (mitcad#5138); it logs its initialization, `SiTerminate`, its unloading and any call on a closed or lost session, which the test counts. |
| `MITCAD_TEST_LINK_SCHEME=<name or folder>` | In a run of a UI test script (`MITCAD_TEST_INPUT`): where the `mitcad://` scheme is checked and registered (mitcad#2450, `app/cloud/LinkScheme.hpp`) instead of the system: on Windows the key `HKEY_CURRENT_USER\Software\MitcadTest\<name>\Classes` (a name of letters, digits, `-` and `_`), on Linux the folders `<folder>/data`, `config`, `data-dirs` and `config-dirs` as the XDG folders, on macOS the file `<folder>/handler` in place of NSWorkspace. It also lets the start ask about the links in a test run (`tools/ui-link-scheme-test.sh`, `app.ui-windows-link-scheme`, `app.ui-macos-link-scheme`). |
| `MITCAD_TEST_TIME_SCALE=<n>` | A slower machine (mitcad#2683): every ctest timeout (when the build is configured), the corpus children's and the `.f3d` designs' limits, the check script's UI test limit and the tests' own speed checks `n` times as long (a whole number from 1 to 100, default 1); see [A slower machine](#a-slower-machine). |
| `MITCAD_BOOLEAN_TRACE=1`, `MITCAD_BOOLEAN_TRACE=steps` | Every boolean prints a `boolean-trace:` line on standard error as it ends: the seconds of each phase (`PhaseTrace` in `geometry/src/boolean.cpp`, [performance.md](performance.md#booleans-mitcad247)) and, where the geometry kernel's own boolean took a second or more, its steps by their time (mitcad#6179); `warning=` names each warning the kernel gave (mitcad#7254). A join's `join-check` line names what refused each fuzzy value, and for a lost part of the tool two points that no piece holds (`not-held=`) and each piece's volume (`holds=`). `steps` also prints a `boolean-trace-step:` line at once as each phase ends and as the kernel's boolean enters each step, for a run that does not return. With `MITCAD_IMPORT_TRACE` alone only a boolean that a cancel or a time limit was to stop, and that ran for a second or more, prints its line. |
| `MITCAD_PROPELLER_DATA=<folder>` | Wind tunnel measurements of propellers (mitcad#6074), not in the repository: `core.propeller` holds the calculation to them; the folder's form is in `core/propeller/tests/propeller/measured.rs`. Without it that test says so and passes. |
| `MITCAD_BOOLEAN_DUMP=<folder>` | Every join, cut and intersection (`boolean` in `geometry/src/boolean.cpp`) writes its operands and its result as `boolean-<stamp>-<n>-<operation>-target<i>.brep`, `…-tool.brep` and `…-result.brep` (the stamp per process, the result the pieces as one compound; none when the operation fails) into the folder (mitcad#4015), so that a wrong result of an import's replay can be made again in DRAW or the OCCT lab; with `MITCAD_BOOLEAN_TRACE` the trace names the files. |
| `MITCAD_TEST_KEEP_DOCUMENT_WINDOWS=1\|0` | `1`: emptied document windows are kept hidden and used again for the next window, and the run ends without destroying them, as on native Wayland with NVIDIA's EGL (mitcad#4344, `keepsDocumentWindows` in `app/framework/DisplayPlatform.hpp`), on Linux's X11 too (`tools/ui-kept-document-windows-test.sh`); `0`: never, there too. Read at start on Linux only. |
| `MITCAD_OFFSET_DUMP=<folder>` | Offset Face's and Move Face's offset of the body (`move_faces` in `geometry/src/faceops.cpp`) writes the geometry kernel's exact input, after MitCad's own preparation of it (seams as lines, creases lowered or split), as `offset-<stamp>-<n>-input.brep` (the stamp per process) into the folder (mitcad#4470), and prints `offset faces trace: wrote <path>, moved faces (explode f, distance): <number> <distance> …` on standard error, each moved face numbered as DRAW's `explode <shape> f` numbers it, so that the offset can be run alone in DRAW (`offsetparameter 1e-6 p i`, `offsetload <shape> 0`, `offsetonface`, `offsetperform`). The same input is also written in the binary format as `offset-<stamp>-<n>-input.bin`, with an `offset faces trace: wrote <path> (the same input, every number exact: DRAW's binrestore)` line: the text format writes the edges' and their curves' ranges and the tolerances with 15 digits, and an offset of a body read back from it can fail in its first steps where MitCad's went on (mitcad#5517); read it with `binrestore <path> <shape>`. An offset carrying its tangent chain also writes the body each removal of its roundings starts from as `rounds-<stamp>-<n>-input.brep` and traces the removed faces' numbers the same way, each with its first name up to its parenthesis (`offset faces trace: carrying the tangent chain: wrote <path>, the roundings of F<k> (explode f): 12=F24:fillet …`), so that the removal can be run alone with `removefeatures` (mitcad#4600). |
| `MITCAD_TEST_DISPLAY_MESH_FAIL=cylinder` | The view's display meshing (`meshForView` in `app/framework/DisplayMeshes.cpp`) leaves every face on a cylinder without a triangulation, as OCCT's mesher leaves a face it fails on: the body is drawn without those faces and the view never meshes them itself, highlights included (mitcad#4562, `tools/ui-highlight-unmeshed-faces-test.sh`). |
| `MITCAD_TEST_DISPLAY_FACE_SECONDS=<preview>[,<final>]` | How long the view's display meshing gives one face in a preview and in the final tier, in place of 5 s and 60 s (`meshForDisplay` in `app/framework/DisplayMeshes.cpp`, read at each meshing; a value missing or not above zero leaves the app's own): a slow face is given up without waiting (mitcad#7825, `app/tests/preview_meshing.cpp`, `tools/ui-helix-side-reported-test.sh`). |
| `MITCAD_DRESSUP_TRIES=1` | Every fillet and chamfer prints a `dressup-tries:` line on standard error as each of its tries ends (`TryTime` in `geometry/src/dressup.cpp`, mitcad#4855): the whole outermost fillet or chamfer, each way `dress` takes (as asked, tight, edge pieces merged, faces of one surface joined, narrow strips collapsed, narrow faces sewn into edges), each kernel rounding (defaults, walked finer or tight, with how the kernel's build ended and when) and bevel, and the result's joins, piece removal and check, indented by how deep each runs inside the others, with whether it returned or was left by an exception, its processor time (its own thread's and all threads' of the process, not on Windows) and its time by the clock; a mark in the line has both too. The clock's time past the processor time is a wait; the processor time itself also grows on a busy machine (2.5 times for one step of a rounding, with one build), so compare it only between runs on a quiet one. A fillet's search past the narrow faces, its groups of edges apart, its rings and its build over the cut-outs are tries of their own, and so is the fillet run again at its exact size without the ways round a failure (no rings, smaller retry, ways past narrow faces or over cut-outs), after every other way failed, on the body with its chains turned (`chains from their other ends`: the selected edges rebuilt on their curves running the other way, so the kernel starts the contours from their other ends, first with only those edges rebuilt and, where that does not build, with the skewed edges of their faces also rebuilt with their parameter along their length, mitcad#5706; with `MITCAD_DRESSUP_TRACE` `chains from their other ends:` lines say for each of the two whether the body was turned, or why not, and how the fillet on it ended), and so is putting a fillet's walked faces on their analytic surfaces after its build (`fillet's faces put on their surfaces`, mitcad#4916) and the checks of its result (`fillet's checks: edges left sharp, a clean result`, mitcad#6753). The whole fillet's line marks when its edges' groups the kernel rounds apart were found, the end of what comes before the first rounding (`the edges' groups found`, mitcad#7266). Helpers without a try of their own mark the end of each step, with its time, in the line of the try they run in (`mark_try`): ending a rounding where it ran past a chain's end (the end planes found, whether it ran past one, each extent), each way past the narrow faces, the walked faces put on their surfaces, the kernel's removal of the strips a rounding leaves, with how it ended (mitcad#7245), and the steps of the patches that close a dressup's left pieces (`patch_remnants`: the sections, the split, each patch, the sewing, the check; from there to `pieces removed` the volumes before and after are compared and the faces named). A way a fillet leaves out because it would only build again what failed before is marked too (mitcad#5445): in the groups of edges apart, `a group's way past the narrow faces left out: run with all the edges` for the only group beside narrow faces; with `MITCAD_DRESSUP_TRACE`, a try past the narrow faces with walls whose search took no wall says `left out: no wall, the body filled is the one try N built on`; and a kernel rounding whose same contours, at the same radii and tolerances, failed in the same fillet on the same body before says `the kernel's build left out: the same contours failed on this body before` (mitcad#6069). With `MITCAD_LOG_TIMING` it says which tries of which feature take a slow design's time. A try left while its operation's cancel was asked for says `left by an exception (canceled)`, and a kernel rounding stopped by a cancel marks how the kernel took it (mitcad#5376): when its build last asked for a user break and was answered no, when it first was answered yes, where its progress stood each time (in which contour, in its corners, in its reconstruction or after it, the rounding over slot mouths) and when it came back; a long time between the last no and the yes, or between the yes and the return, is a stretch of the build that asks nothing. Nothing is timed without it. With `MITCAD_DRESSUP_TRIES=starts` a `dressup-tries-start:` line is also written at once as each try begins, and a `dressup-tries-step:` line at a kernel rounding's steps (corners that meet, foot corners, the contours set up, the kernel's build started and how it ended or was stopped by a cancel), so that a try that never ends still shows where it runs (mitcad#5380; `tools/cli/hang_watch.py` sets it and lists the tries still running when a watched test stalls). |
| `MITCAD_TAPER_TRACE=1` | A tapered extrusion (`tapered` in `geometry/src/sweep.cpp`) prints a `taper-trace:` line on standard error as it enters each of its steps, with the seconds since it began: the closing routes, the profile's near cap (its loops, each edge's curve type and length), the taper of a profile of lines from its moving front (`front taper`, then `front taper: <n> walls, <n> events on the way` and `front taper: built`, or `front taper: not built: <why>`, mitcad#5995), the vanishing-edge check, the event check, the resolved taper and the draft, and after a draft that failed or came out invalid the taper built from its leaned planes and the explanation of the failure (mitcad#4778, mitcad#4915: which step a slow taper is in). The explanation's parts (`closure: …`, `explanation: its words and places`, `draft failed: explained, thrown`) and the resolved taper's (`resolved taper: the bands and miters`, each boolean, `its result checked`, `the points inside the bands`) have lines of their own, counted from the first traced line (`taper_trace` in `geometry/src/taper_events.hpp`, mitcad#5043). Each of the resolved taper's refusals says why in a line `resolved taper (<n> loops): rejected: <why>` (the boolean that threw, with its text; gave no shape or no solid; the checker's first finding on an invalid result; how many points inside the bands the result does not hold and where the first lies; how far the result reaches of the extrusion's height; a band, mitre or piece not built or not valid; `every attempt` when nothing was taken), `<n>` telling the outline's own resolved taper from the holed profile's made beside it (mitcad#5995). A holed profile's taper whose draft fails or is skipped has `outline's taper less the holes', the resolved taper beside it` and `…: done` around the two made beside each other (mitcad#5043), their lines mixed between them. Each tapered extrusion's own steps count from its own start (the outline's and the holes' tapers of a holed profile too); `timed_run` in `tools/cli/reported_designs.py` times the lines as they come. |
| `MITCAD_DRESSUP_DUMP=<folder>` | Every outermost fillet (`fillet` in `geometry/src/dressup.cpp`) writes its input body as `fillet-<stamp>-<n>-<feature>.brep` (the stamp per process), with a DRAW script of the same name (`.tcl`) beside it. The script restores the body, numbers its edges (`explode b e`) and rounds each constant set's edges with the geometry kernel's own fillet (`blend`, then `checkshape`). Sets of other sizes are listed in comments. A `dressup-dump:` line on standard error names the files (mitcad#4993: a rounding of an import's replay run again in the OCCT lab on the body it was given). `MITCAD_DRESSUP_DUMP_ONLY=<ids>` (feature ids separated by commas, e.g. `F152`) writes only those features' fillets. A fillet whose sets are all weighted tangent ones also writes its rolling ball result before the re-cut with the conics as `fillet-rolled-<stamp>-<n>-<feature>.brep` (mitcad#5074). Where the space past a narrow face is filled and the kernel fails to split a wall's continuation under that face off by all its faces at once, that split is written as `wall-<stamp>-<n>-<feature>.brep` (the material first, then the faces that split it), with a DRAW script that runs it again (mitcad#6423). |
| `MITCAD_TEST_CHAT_POLL_MS=<ms>` | How often the chat panel looks for a missing agent (one installed, a custom command set or a local model's server started meanwhile), instead of every 3 s; 50 ms at least (`pollMs` in `app/agent/ChatPanel.cpp`). The chat's UI test uses 250 ms (mitcad#5330). |
| `MITCAD_TEST_STEP_PARTS=1` | The UI test driver logs `TestDriver: parts of line <n> (<step>): <part> <ms> ms[, <n> times]; …` at each step's end: all its timed parts, however short the step and they are, where a slow step's line names only those of 50 ms or more ([Slow steps](#slow-steps-mitcad5740), mitcad#6552). |
| `MITCAD_TEST_STEP_TIMES=1` | The UI test driver logs `TestDriver: time <s> s`, the seconds since it started, before each step's echo and before `TestDriver: done`; the echo itself is unchanged (`app/framework/TestDriver.hpp`). The chat's UI test sets it and prints, and writes to `run-times.txt` beside its logs, each run's seconds from start to exit (its steps, the application's start and exit, its slowest step) and each part of the test (its runs and the harness's own time between them) (mitcad#5330). |
| `MITCAD_PATTERN_TRACE=1` | A pattern's or mirror's copies of features print `pattern-trace: <pattern> place <feature> [<thread>]: …` lines on standard error (mitcad#4911, `pattern_trace_on` in `core/model/src/features/pattern.rs`): each place's compute option, operation and definition (an extrusion's start, extents and participants), each copy Adjust built again at its place or moved there, the copies of a moved tool or of a run of cuts, each shape by its box, volume and face count, the participant bodies, how many copies were kept as near a participant and whether the operation reached a body, each fillet's or chamfer's copies with their outcome, a pattern that goes on element by element after its places failed, and the place whose copies reached no body. An `.f3d` import tries a pattern on the replay's state and again on the file's: the lines of the two tries show where a "no copy of … reaches a body" parts from the file. `cli.f3d_cusp_profile_rounding_chain` prints C-Pattern11's lines where that pattern is not verified on the replay's own state. Nothing is measured without it. |
| `MITCAD_DRESSUP_DUMP_BUILDS=<seconds>` | With `MITCAD_DRESSUP_DUMP` (and `MITCAD_DRESSUP_DUMP_ONLY`): each of the fillet's kernel builds that took at least that many seconds (`round_edges` in `geometry/src/dressup.cpp`: a foot corners' pass, a retry in the body's order; built, failed or stopped by a cancel) writes, once it ends, the body it was given as `build-<stamp>-<n>-<feature>-<edges>.brep`, with a DRAW script of the same name (`.tcl`, restoring the body from its own folder) that builds that very rounding with `mitcadblend` (the edges in the order they were added, the contours stopped at their turns and carried across notches) and times it (`dchrono`). Its first line says how the build ended and how long it took. What `mitcadblend` does not set (tight or finer walks, the kernel's ends, vanishing ends, slivers, edges of other sizes) is listed in the script's comments. A `dressup-dump:` line on standard error names the files (mitcad#5461: a slow build of an import timed and profiled alone in the OCCT lab; `cli.f3d_edit_reported` writes Fillet1's builds of 5 s or more into its work folder's `dump`). |
| `MITCAD_IMPORT_TRACE=1` (the offset of the body's steps) | Offset Face's and Move Face's offset of the body (`move_faces` in `geometry/src/faceops.cpp`, mitcad#5517) prints, besides its `offset faces trace:` lines, where the geometry kernel's offset spends its time: `the kernel's offset takes the faces in this order …` (each item `<i>: #<face's number> <surface>`, a B-spline's degrees and poles, the order its step `Making offset faces` takes them), then `the kernel's offset: at <s> s (<p> % of its range): <step>, item <i> of <n>, <s> s since the progress before` as it enters each step it reports its progress from (the chain of its progress scopes by name, `-` for one without a name) and for each piece of its work of a quarter of a second or more (at most 80 lines), and at its end `built`, `not done (BRepOffset_Error <n>)` or `stopped (<why>)` with the seconds, its six longest steps and its last progress (`detail::StepWatch` in `geometry/src/util.hpp`). A run that never ends within its definition's time still shows the step it went into. The ways of an offset that fail with an exception without words name its kind (`the kernel threw <type> without words`). |
| `MITCAD_IMPORT_TRACE=1` (the split of a body's steps) | Split Body's split (`split_body` in `geometry/src/split.cpp`, mitcad#5920) of a second or more prints one `split body trace:` line on standard error: how the geometry kernel's split ended with its seconds, its six longest steps and its last progress (`detail::StepWatch`), and the seconds that making the cutter before it, naming the pieces and the rest (their check) took. |
| `MITCAD_DEFEATURING_DUMP=<folder>` | A fillet's or chamfer's removal of its strips or remnants by the geometry kernel's defeaturing (`without_strips` and the remnants' removal in `geometry/src/dressup.cpp`) writes its body and the faces it removes as `defeaturing-<stamp>-<n>-strips-body.brep` and `…-faces.brep` (`remnants` for the remnants; the stamp per process) into the folder before it runs, and names them in a `defeaturing-dump:` line on standard error (mitcad#4956), so that a removal that fails or does not end can be run again in DRAW (`removefeatures`) or the OCCT lab. |
| `MITCAD_UNION_TRACE=1` | The shared union of Combine Join, the joined copies of patterns and mirrors and the multi-tool Cut and Intersect (`united` in `geometry/src/pattern.cpp`, mitcad#5744) prints `union-trace:` lines on standard error: the shapes of each union it makes (their solids, shells, faces, volumes and whether the geometry kernel's checker found them valid), each union at its fuzzy value (its solids, shells and faces, the kernel's warnings, each kind once with its count, whether pieces were left unused (edges or faces, or only acquired self-intersections) or it came out empty, how many shapes lie outside it) and which union is taken, or why none is, and which fuzzy values two of the shapes (mitcad#6112), or a few faces at a place where parts of one shape met in the exact union (mitcad#7337), told wrong without a union of all. For an exact union it says where the kernel's alerts are (the faces, edges and vertices each lists, with their boxes, tolerances and lengths), and for one refused as invalid every refused face with its refused edges and which of the shapes are not valid themselves (mitcad#6829). Each line is written as its step ends or, for `making the union, fuzzy value ...`, begins; where half a second or more went by between two lines of a thread, a line `<s> s since the line before` stands between them. |
| `MITCAD_UNION_DUMP=<folder>` | A shared union that fails (`unite` in `geometry/src/pattern.cpp`, mitcad#5744) writes its shapes as `union-<stamp>-<k>-input-<i>.brep` (the stamp per process, k counting the failures) into the folder and names them in `union-trace:` lines on standard error, so that the union can be run again in DRAW (`bfuse`, `bop`) or the OCCT lab. A union refused as invalid is written too, as `union-<stamp>-refused-<k>.brep` (mitcad#6829). |
| `MITCAD_UNION_DUMP_ALL=1` | With `MITCAD_UNION_DUMP`: every shared union writes its shapes so, the ones taken too, and its result beside them as `union-<stamp>-<k>-result.brep` (mitcad#5793): a union taken with seams that are not clean can then be run again as well. |
| `MITCAD_TEST_SLOW_LOG=<file>`, `MITCAD_TEST_LAUNCHED_MS=<ms>`, `MITCAD_TEST_LEFT_FILE=<file>`, `MITCAD_TEST_STEP_FILE=<file>` | Set by `tools/ui-test-lib.sh` for the UI tests' slow steps (mitcad#5740, [Slow steps](#slow-steps-mitcad5740)): the test driver and `mitcad-cli` append each step or command over 1 s to the first as `<source><TAB><place><TAB><seconds><TAB><step>`; the driver notes a first step that began over 1 s after the second (when the harness started the application, in milliseconds since the epoch), writes into the third when it ends the application and keeps its step in progress in the fourth. The last three are given to one start only, and the driver takes them out of its environment (a restarted application has none). The driver's `TestDriver: slow step` lines in the app's log need none of them. |
| `MITCAD_JOIN_SPLINE_PIECES_SAME_U=1` | For comparisons (mitcad#5884): the face join puts a rounding face's pieces on B-spline surfaces of their own onto one surface only where their ranges of u are the same (`spline_goes_on` in `geometry/src/face_join.cpp`), as before mitcad#5334 and mitcad#5267 mapped other ranges onto each other. Changes results; no test sets it. |
| `MITCAD_DRESSUP_TRACE=contours` | Besides the lines of `MITCAD_DRESSUP_TRACE=1` (mitcad#6944, `trace_contours` in `geometry/src/dressup.cpp`): the selected edges with their tangent chains, the edges of each group rounded apart, each contour the geometry kernel is given (the edge that began it, the ends it is walked between, its edges in that order with their lengths along it), how each contour's build ended, and `step:` lines that name the ways past a failure and the one taken. For two sides that should come out alike and do not. The results are the same. |
| `MITCAD_DRESSUP_TRACE=1` (a failed corner) | A fillet or chamfer whose corner fails prints `dressup-trace: corner at <vertex>:` lines once for each vertex and message (`trace_failed_corner` in `geometry/src/dressup.cpp`): the kernel's message, each edge at the vertex with its length, tolerance, faces and their continuity across it, and each face there with its surface, its edges at the vertex, the vertex's parameters on it and, on a B-spline surface, the knots inside its range where it is only continuous. |
| `MITCAD_DRESSUP_TRACE=contours` (a refused result) | A fillet or chamfer the kernel built but the checker rejects, or that is left open, prints `fault:` lines (mitcad#8064, `trace_fault` in `geometry/src/dressup.cpp`): the checker's finding with the names of its face, that face's wires with each edge's ends in the face's parameters and in space and their tolerances, and the edges that one face alone uses. |
| `MITCAD_TEST_SLOW_PROJECT=<folder name>=<ms>` | Every read of the project whose folder has that name (`readProjects`' `readOne`, `app/projects/ProjectsTree.cpp`: the Start page's, the Projects panel's, the project picker's) waits that long on its thread before it reads, as a large or slow project would (mitcad#5750); with a file's path in place of the milliseconds it waits while that file exists, at most 120 s, so that the test says when the read ends (mitcad#6064): the Start page shows the project it shows before the whole read ends (`tools/ui-start-open-project-test.sh`). |
| `MITCAD_SWEEP_TRACE=1` | A Sweep, Pipe or Surface Sweep (mitcad#5971) along a path in no plane prints a `sweep-trace:` line on standard error for each side along a line or an arc of the path that stays a B-spline surface instead of going on its exact cylinder, torus, plane, cone, extrusion or revolution surface (mitcad#5958, `exact_piece_sides` in `geometry/src/exact_pipe_sides.cpp`): that it runs along more than one piece of the path, how far it lies from the surface its profile edge sweeps there and how far is allowed, that it closes on itself otherwise than that surface, or that the body with it on that surface does not check valid. A Helix or Coil whose flat ends overlap the turn beside them prints one where its sides along the axis stay as swept instead of going on their exact cylinders (`with_axial_sides` in `geometry/src/path_sweep.cpp`): that no face lies near enough to its cylinder, or why the geometry kernel refused them there. |
| `MITCAD_IMPORT_DRESSUPS_STATES=1` | With `MITCAD_IMPORT_DRESSUPS=<folder>` and `MITCAD_IMPORT_DRESSUPS_ITEMS=<items>`: an `.f3d` import writes only the stored bodies of the states those items made (`I<item>-stored-<k>.shape`), one line for each item on standard error, and replays nothing (mitcad#6053, `dump_states_alone` in `core/import-replay/src/dressups.rs`). A test that needs one stored body late on a long timeline does not wait for the items before it (`cli.offset_across_seams_rib_state`). |
| `MITCAD_TEST_DOUBLE_CLICK_MS=<ms>` | The application's double-click interval instead of the system's, set at its start (`app/main.cpp`, mitcad#6063) and logged as `Double-click interval: <ms> ms`. A UI test makes it short where it waits longer than a double-click, so that those waits are short too (`tools/ui-timeline-slow-rename-test.sh`'s input scripts: 200 ms, waits of 600 ms; the in-process driver sends a double-click as one, whatever the interval), and long where two clicks of a real pointer must both arrive within it on a loaded machine (its Timeline window: 1200 ms). |
| `MITCAD_FEA_REQUIRE_GPU=hardware`, `=1` or `=0`, `MITCAD_FEA_GPU_RECORD=<file>` | The simulation solver's GPU comparisons (mitcad#5694, `core/fea/src/test_gpu.rs`): `hardware` requires a hardware GPU, any other value some adapter, one emulated on the CPU counting, and `0` skips them; unset, they run where an adapter is. With the record's file named, each comparison appends a table row with its adapter and largest relative difference. `core.fea_gpu` sets both ([The GPU comparison on a real adapter](#the-gpu-comparison-on-a-real-adapter)). |
| `MITCAD_WORK_TIME_SCALE=<factor>` | The clock of a design's Open time and Active time (Design Properties, `app/files/MainWindowWorkTime.cpp`, mitcad#6378) runs that many times as fast, 1 to 10000 (`tools/ui-work-time-test.sh`: 10, so that Idle after 1 minute is 6 s). The edit locks' clock is `MITCAD_LOCK_TIME_SCALE`'s. |
| `MITCAD_DRAW_CASES=<folder>`, `MITCAD_DRAW_OCCT_TESTS=<folder>`, `MITCAD_DRAW_JOBS=<n>` | The folders of DRAW scripts that the ctests `geometry.draw_shared.*` and `geometry.draw_occt.*` run on the port's DRAWEXE and compare with the table stored beside them, and how many cases at once (8); only in a build with `MITCAD_OCCT_DRAW=ON` ([DRAW cases on the built port](#draw-cases-on-the-built-port), mitcad#7077). |
| `MITCAD_DRAFT_TRACE=1` | Draft prints `draft features:` lines on standard error: where its ways past cut-outs, features and roundings stop (`geometry/src/draft_cutouts.cpp`), and for each draft the geometry kernel could not make, or made invalid (mitcad#6526, `trace_failed_draft`), the kernel's status or the checker's finding with the face, edge or vertex it is about, the faces that hold it, the pull direction, the angle and each drafted face with its fixed plane, numbered as DRAW's `explode <shape> f` numbers it. |
| `MITCAD_DRAFT_DUMP=<folder>` | With `MITCAD_DRAFT_TRACE`: each such draft writes its body as `draft-<stamp>-<n>-input.brep` (the stamp per process), and an invalid result as `draft-<stamp>-<n>-result.brep`, into the folder and names them in the trace (mitcad#6526), so that the draft can be made again alone in DRAW (`depouille`) or the OCCT lab. A failing `sldprt.nist_*` test writes its drafts into `<model>.drafts` beside its trace. |
| `MITCAD_GPU_TEST_FAULT=<kind>:<buffer>[:<skipped>][,...]`, `MITCAD_GPU_TEST_ANY=1` | Faults of a simulation's GPU that a test plans (mitcad#7295, `core/gpu/src/testing.rs`), each met once: `memory` (the device's memory is full at that buffer, the first of its name or the one after `<skipped>` of them), `lost` (the same, and the device is lost with it) or `validation` (the device refuses the buffer for another reason); `memory:cpu` is the computer's memory, asked for when the CPU takes the GPU's place. `MITCAD_GPU_TEST_ANY=1`: the automatic choice takes any adapter, an emulated one too, for a system of any size. `cli.simulation_gpu_full` and `ui-simulate-gpu-full-test.sh` set them. |

App options for tests: `--demo` (a ready block), `--screenshot <png>`,
`--no-recovery`, `--no-native-dialogs` (Qt's file dialogs, so paths can
be typed), `--open <file>`, `--set d3=35`, `--language en|fi|hu|xx`.

### Linux UI tests

`tools/ui-*-test.sh` start the app on a hidden Xvfb display and drive it
with real input (xdotool), checking the app's log and screenshots
([tools/ui-test-lib.sh](../tools/ui-test-lib.sh)). Each test takes its own
display, so they run in parallel. `MITCAD_UI_VISIBLE=1` shows a run on the
current display, `UI_APP` picks another build. On the hidden display they
draw on Mesa's software renderer, also on a machine with a graphics card
(`LIBGL_ALWAYS_SOFTWARE=1`, set by `ui_start_display`; without it MitCad
would start again to draw on the card, mitcad#8086). Never start the app
visibly on a desktop in use.

- **No fixed sleeps.** `ui_sync` sends Pause; the app (started with
  `MITCAD_TEST_SYNC=1`) answers `Sync <n>` once preceding input and
  delayed logs are handled; the variable also has the places logged that
  the tests click by, which a user's run does not work out (mitcad#6626)
  ([app/COMMANDS-2.md](../app/COMMANDS-2.md#logs-that-ui-tests-read),
  `app/framework/TestSync.hpp`); with `MITCAD_LOG_TIMING=1` it also logs
  how long after the key the answer came (`Sync waited: …`, mitcad#6088),
  which a test that times a step takes off. A sync asked for while a mouse
  button is down does not wait for the camera's rest, which is logged only
  after the release (mitcad#7669). Fixed pauses only where a test
  checks that nothing happens, lets a long operation start before
  cancelling, paces drags, or avoids a double-click (`ui_apart`).
- **Typed text is confirmed.** A path or a value typed into a dialog goes
  through `ui_type_path "<title>" <path>` (focus the dialog, select all,
  type, Enter) or `ui_type_field "<title>" <text>` / `ui_type_text <text>`
  (the dialog `ui_focus_dialog` focused last), a command panel's input
  through `ui_type_in`: they wait until the app has logged exactly the
  typed text for the field (`MITCAD_LOG_TYPED_TEXT`), and type once more
  if a character was lost or the field had not taken the keyboard
  (mitcad#102).
- **A drawing sheet's points come from its exact place.** `ui_sheet_at x y`
  gives a sheet point (mm) on the screen and `ui_sheet_from x y dx dy` a
  point some mm from a logged place, from the app's `Drawing sheet origin`
  line (`Ui-SheetAt` on Windows; a `.mitcad-ui` script's
  `drawing-sheet-click` and Windows' `Ui-SheetClick`, which read it again
  right before the press: in the Floating layout a fading hint gives its
  room back to the sheet). The points of `Drawing sheet view` are whole
  pixels: a click worked out from them can land a millimetre or more off,
  past a grid's midpoint (mitcad#6207).
- **The in-process driver's input has the X server's time.** A script's
  key or click (`MITCAD_TEST_INPUT`) is Qt's own event, without the
  server's time that real input brings, and Xvfb has no window manager:
  a window the app activates after a focus change it did not make
  (`xdotool windowfocus`, a closed window's focus reverting) would ask
  with an older time, which the server ignores. After each focus change
  the driver therefore has the app fetch the server's time and its next
  input waits for it (mitcad#4381, `TestInputTime` in
  `app/framework/TestSync.hpp`). Where the app activates a window of its
  own for the keys (a value field's, the value editor's, the 3D view's
  back), the driver's run also asks the server to focus that window at
  the server's current time (`TestInputTime::activated`).
  `MITCAD_LOG_X_FOCUS=1` logs the server's focus and time beside the
  app's at each focus change and activation (`X focus` lines).
- **A list that closes with the application's focus.** Qt closes every
  popup when the application loses the focus. When that closes the list a
  script's `qt-choice` has open before its row is pressed, the driver opens
  it once more and logs `Qt choice: the list of '<field>' closed with the
  application's focus; opened again`. A list that closes for any other
  reason fails the step, and the message says what had the focus
  (mitcad#6104).
- **A searchable picker early in a driver script.** `ui_start_app` gives
  the main window the keyboard while the driver already runs its first
  steps. A picker that is a window of its own closes when it loses the
  activation, so a script that opens one soon after the start waits until
  `ui_start_app` has returned: the test writes a file then, and the script
  starts with `expect-file` for it (`tools/ui-new-design-material-test.sh`,
  mitcad#6570).
- **The view's samples: `UI_VIEW_SAMPLES`** (mitcad#7583). The hidden display
  draws on a software renderer, where a user's four samples a pixel are most
  of a frame's cost, and in the Floating layout the view is the whole window.
  So the library starts the app without multisampling
  (`MITCAD_VIEWPORT_AA=off`) for a test that reads no pixel of the 3D view,
  and keeps the four samples for a test of how the view looks. A test needs
  no line for this: the library reads the test's script and the libraries,
  driver scripts and Python scripts it names, without their comments, and
  keeps the samples when
  - the test's name says `look` or `picture`;
  - one of them has a step or a tool that reads the view's pixels or compares
    pictures (`expect-view-pixel`, `expect-view-image`, `look-picture`, `xwd`,
    `tools/ui-image-stats.py`, `compare -metric`, …), or is about the
    anti-aliasing itself: the list is `UI_VIEW_SAMPLE_WORDS`, and a new step
    that reads the view's pixels goes into it;
  - it runs with a picture or a folder to save for a person
    (`tools/ui-<name>-test.sh shot.png`, `MITCAD_TEST_SHOTS`,
    `MITCAD_TEST_PICTURES`).

  A picture that only a person looks at, or a dialog's or a drawing sheet's,
  does not keep them.

  A test without the samples also draws the view at half its width and height
  (`MITCAD_VIEWPORT_SCALE=0.5`, mitcad#7633): a quarter of the pixels, where
  the Floating layout has about 2.5 times the Docked view's. The view's size,
  its picks and the logged places are the same. It keeps the view's own size
  when it saves a picture of the view that no check reads (`screenshot`,
  `screenshot-view`, `ui_capture`, a `.png`; not on a line that asks whether
  `"$SHOT"` was given), makes a rendered view, or is about the drawing itself
  (the list is `UI_VIEW_PICTURE_WORDS`), and when its name says what the view
  looks like (`render`, `appearance`, `texture`, `color`, `highlight`,
  `shading`).

  A test that the lists read wrongly says `4` (keep the samples), `off`
  (without them, at the view's size) or `half` on a line before it sources the
  library, `UI_VIEW_SAMPLES=${UI_VIEW_SAMPLES:-half}`, with its reason:
  `tools/ui-sketch-idle-memory-test.sh` measures the memory the view's
  pictures take, and where a variable names the driver script, as in
  `tools/ui-wood-lib.sh`, the rule also reads each driver script whose name is
  a word of the test's, and may hold it for another test's pictures.
  `UI_VIEW_SAMPLES=4 tools/ui-<name>-test.sh` chooses for one run. A `MITCAD_VIEWPORT_AA` that the test exports itself, or that is set
  outside, decides over all of this, and a `MITCAD_VIEWPORT_SCALE` over the
  half.
  `tools/check-ui-view-samples.sh --list` prints what each test gets, and
  without `--list` it checks the rule without the app (the ctest
  `repo.ui-view-samples`).
- `ui_step` waits until no job runs (`ui_wait_idle`), since the window
  takes no input while the progress dialog shows; a test that cancels a
  job sends Esc without a step.
- **Idle is not done** (mitcad#7138). `ui_wait_idle` also returns before the
  first of several queued commands and between two of them. Before a test
  counts lines or reads the last one, it waits for the lines themselves
  (`ui_expect_new`). A check of how something is at the end reads the state
  logged last (after `ui_sync`), not any line since the mark: a slow
  machine also logs the states in between (`timeline_features` in
  `tools/ui-browser-test.sh`; `repo.ui-browser-waits` runs both checks on
  such logs).
- **A shortcut after a dialog the app closed itself: `ui_key_ready`.**
  Without a window manager the keyboard can be left with no active window
  when a dialog closes, a job's progress dialog too (an OK that takes over
  0.4 s): the app still answers the sync key, but no window shortcut
  matches. `ui_key_ready` gives the main window the keyboard and waits
  until the app, no longer busy (it answers a sync key sent after that),
  says in its log that it is active; the test exports
  `MITCAD_LOG_SHORTCUTS=1`, which logs that and the way of each key.
- **A key after a library fetch: `ui_library_fetched`.** The Fetch
  Libraries progress window is modal to the dialog that asked and takes the
  keyboard; when it closes, no window has it, and the dialog's Alt keys
  start nothing (Alt+C leaves the dialog open). After Fetch All or Update,
  `ui_library_fetched '<dialog title regex>'` waits until the fetch is over
  and gives that dialog the keyboard.
- **No multisampling where no pixel is read** (mitcad#5989, mitcad#7581).
  The hidden display draws on a software renderer, so a frame costs CPU time
  by its pixels and samples. A test that reads logged places, values and
  files, never the view's pixels or a picture of it, sets
  `export MITCAD_VIEWPORT_AA=off` before `ui_start_app`. A test of how the
  view looks keeps the four samples a user gets.
- Isolation: each test has its own `XDG_CONFIG_HOME`, `XDG_DATA_HOME`
  (autosave folder) and git config (`GIT_CONFIG_GLOBAL`,
  `GIT_CONFIG_NOSYSTEM`). Tests start the app with `--no-recovery`;
  `UI_RECOVERY=1` re-enables the recovery prompt.
- The application's log (`UI_LOG`, `/tmp/mitcad-ui.log.*`, one per
  instance) lasts as long as the test (mitcad#3612): `ui_cleanup` removes
  it when the test passed, with the test's settings, data and cache
  folders, since on the test nodes `/tmp` is in memory. A failed test
  keeps it: copied into `MITCAD_UI_LOG_DIR` as `ui-<name>.app.log` when
  check-all gives that folder, else left in `/tmp`, its path printed.
  The library notes the exit status for this whatever the test's own
  EXIT trap runs before `ui_cleanup` (it wraps `trap`), and a TERM, HUP
  or INT ends the test with a failure's status. `ui-*-look.sh` scripts
  that want the log copy it in their trap before `ui_cleanup`, as they do.
  `tools/check-ui-test-logs.sh` (the ctest `repo.ui-test-logs`) checks
  this without the app.
- A failure ends the test at its own step, also inside a command
  substitution (mitcad#3688): `xdotool mousemove $(ui_pick_at "face …")
  click 1` used to end only the subshell, and the test went on as if the
  pick had worked. In a subshell `ui_fail` prints its report on stderr and
  ends the test's shell too (a USR1 signal the library traps). Helpers
  that read a place through a substitution stop on its status at once
  (`at=$(ui_pick_at "$1") || ui_failed_within "$at"`), as `ui_click_pick`,
  `ui_click_logged`, `ui_view_click` and `ui_sketch_click` do. A test's
  own `ui_fail` starts with `ui_fail_begin` and ends with `ui_fail_end`
  instead of `exit 1`. `tools/check-ui-test-fail.sh` (the ctest
  `repo.ui-test-fail`) checks this without the app.
- A Sketch Palette box is clicked by its logged place
  (`ui_click_logged "Palette palette3dSketch"`), and `ui_logged_at` first
  wheels it into the palette's view (`ui_palette_reveal`, mitcad#6078):
  the palette scrolls in the command card, and a box's place is logged
  also when it has scrolled away under Finish Sketch. A new row in the
  palette or a shorter card then needs no change in the tests. A driver
  script (`.mitcad-ui`) says `reveal-widget <objectName>` itself.
  `tools/check-ui-palette-reveal.sh` (the ctest `repo.ui-palette-reveal`)
  checks this without the app.
- An input of a command panel (`ui_click_logged "Panel <command> input
  <id>"`, `ui_type_in`) is wheeled into the panel's view first
  (`ui_panel_reveal`). The first notch tells how far a notch scrolls, and
  the notches still missing go at once: each round waits for the panel's
  places logged whole, about 0.4 s, and one notch a round took 6 s for a
  check box far down Rectangular Pattern's panel (mitcad#6805). A row of
  Place Component's options (`Placing options <label>`, `Placing options
  articles`) too: the Floating card can be lower than its rows.
  `tools/check-ui-panel-reveal.sh` (the ctest `repo.ui-panel-reveal`)
  checks this without the app.
- A failure leaves a picture of the screen at that moment beside the
  test's log (mitcad#5742), so that what the screen showed can be read
  without running the test again. With `MITCAD_UI_LOG_DIR` (check-all
  gives every UI test one; never with `MITCAD_UI_VISIBLE=1`) the library
  sets `MITCAD_TEST_FAILURE_PICTURE` to `<that folder>/ui-<name>`. The
  app's test driver then saves `ui-<name>.fail-<script line>.png` at a
  failed step before the app leaves (the display's whole screen, or every
  visible top-level window at its place where the screen cannot be read)
  and logs `TestDriver: the screen at the failure (…): <path>` after its
  `FAIL` line. `ui_fail` (a test's own too, through `ui_fail_begin`) saves
  `ui-<name>.fail-<line>.png` with `ui_failure_picture` (not `ui_capture`,
  a test's own picture of a step) while the app is still up and its driver
  took none, `<line>` being the test script's line of
  the call that failed, from `xwd -root` through `tools/xwd2png.py
  --max-bytes`. It prints `the screen at the failure: <path>`. Each is a
  PNG of at most about 300 kB (made smaller in steps to fit). A passing
  test takes none and does no extra work. Tests on the cluster's nodes
  write them into the same shared `check-logs` folder as their logs.
  The check names them under the failure line (`tools/ui-failure-line.py`,
  `the screen at the failure: check-logs/…`, and the `pictures` column of
  `ui-failures.tsv`), and a rerun moves the first run's aside as
  `ui-<name>.failed.fail-<line>.png`. `tools/ui-failure-picture-test.sh`
  checks both with the app, and `repo.ui-test-fail` checks the library's
  side without it.
- A failed `expect-view-image` also keeps what it compared, each at the
  view's own size, beside that picture (W-224):
  `<prefix>.fail-<line>.expected.png` (the picture taken before),
  `.view.png` (the view's frame) and `.changed.png` (the frame in pale gray,
  each clearly different pixel red). Each is logged as `TestDriver: the view
  image's pictures at the failure (<w> x <h>): <path>`.
- The Windows and macOS libraries set `MITCAD_TEST_FAILURE_PICTURE` to
  `<the test's output folder>/screen`, so the shared test driver takes
  its picture there too, and so do their own failures while the app is up
  (mitcad#5743): `Ui-Fail` on Windows, and on macOS the first failure of
  each run of the app (`ui_fail` counts failures and goes on), an app over
  its time before it is stopped. The library first asks the app's test
  driver: it writes the script's line into `screen.request`, and the driver
  answers with its picture of the app's windows, which needs no screen
  (Windows' session 0 has none) and no Screen Recording permission
  (macOS). Without a driver's answer in 10 s it reads the screen:
  `CopyFromScreen` where the app's windows are, `screencapture` where the
  session may record the screen (asked with
  `CGPreflightScreenCaptureAccess`, so the system shows no question).
  It prints `the screen at the failure: <path>` or, in one line, why there
  is none, and never fails the test. `mitcad-testrun` names the pictures
  after the test's failure lines. `tools/check-ui-macos-fail.sh` (the ctest
  `repo.macos-ui-fail-picture`) checks the macOS side without the app.
- A crash (the app, mitcad-cli or another program of the test ending on
  SIGSEGV, SIGABRT, SIGBUS or SIGFPE) leaves the backtrace of every thread
  beside the test's log, `ui-<name>.crash-<n>.txt` (mitcad#5742). gdb
  reads it from the core dump on the host where the test ran, with no
  second run. When check-all runs the test on this machine, the library
  tags the test's processes (`MITCAD_TEST_CORE_TAG`) and raises its core
  limit, and `ui_keep_backtraces` calls `mitcad-testrun --crash-backtraces`
  when the test fails. A test the test runner starts (on a node, or as a
  ctest) has the runner's tag, and the runner does the same there
  ([tools/testrun/README.md](../tools/testrun/README.md#a-crashs-backtrace-mitcad5742)).
  The file of a large program, or of a program that loads a large library
  (the geometry tests and `libmitcad-core.so`, mitcad#6809), names every
  frame, the large ones' without lines and arguments;
  the full backtrace of the first crash of each kind in a check is
  `ui-<name>.crash-full-<kind>.txt`, where its memory (7.7 GiB for the
  application) can be had, and the other crashes' files name it
  ([tools/testrun/README.md](../tools/testrun/README.md#the-memory-of-a-crashs-backtrace)).
  The check names the files under the failure line and in the
  `backtraces` column of `ui-failures.tsv`. The ctest
  `repo.crash-backtraces` (`tools/check-crash-backtraces.sh`,
  mitcad#5782) proves it the whole way: a child that crashes on purpose
  runs as a ctest and as a UI test, on this machine and on each cluster
  node, and each run must leave its file with both threads' backtraces,
  named by its failure line. `repo.crash-backtraces-library` proves it
  for a small program that loads the kernel's large library. A node that
  keeps no dump fails the first, with
  the node and what is missing there. On a machine whose plain
  `core_pattern` cannot write a dump into the source tree (the nodes'
  `core`, which the folder `core/` blocks), `ui_start_app` starts the app
  in the folder where the runner reads the test's dumps
  (`MITCAD_TEST_CORE_DIR`, `ui_exec_app`), with relative file arguments
  made absolute
  ([tools/testrun/README.md](../tools/testrun/README.md#the-crash-self-test-mitcad5782)).
- `ui_ribbon_menu_choose ENTRY TAB/GROUP` chooses a toolbar group menu's
  entry with the Down key, by its row in the menu as logged ("Ribbon menu
  SOLID/MODIFY: Press Pull | Mirror > [Plane | Line] | Fillet"). A
  submenu is one row (mitcad#4010): `ui_ribbon_menu_rows` splits the
  line on " | " outside the bracketed entries of a submenu (nested ones
  too) and names the submenu without them, and the disabled rows logged
  just before the menu, which the keys pass over, are matched by the
  same names. `tools/check-ui-ribbon-menu.sh` (the ctest
  `repo.ui-ribbon-menu`) checks the counting without the app. The
  Windows library has the twin (mitcad#4017): `Ui-RibbonMenuRows` in
  `tools/ui-windows-lib.ps1` splits the line the same way, and
  `Ui-RibbonMenuSkipped` and the drawing tests' `Drawing-Tool` count
  their rows with it; `tools/check-ui-windows-ribbon-menu.ps1` (the
  Windows ctest `repo.ui-windows-ribbon-menu`, registered with the
  Windows UI tests) checks it without the app.
- The layout (mitcad#5991, mitcad#7356): `ui_start_app` starts the app in
  its own default layout, Floating (mitcad#429), the layout users get,
  unless the test's arguments choose one (`--chrome…`); a test whose
  subject is the Docked layout chooses `--chrome=docked`. In the Floating
  layout the cards lie over the 3D view, so a test takes its places from
  the layout's own log, not from fixed coordinates: `ui_free_area` is the
  room the cards leave (pixel reads, crops, zooms); `ui_view_at` and the
  input scripts' percent points take a point under a card in percent of
  that room; a pick place, a `Body` or `Sketch entity` place or a
  `click-view-point` that lies under a command's card opened after the fit
  gets the view fitted once (F6), as a user would, with a line in the log.
  A test that also has Docked passes
  runs them as a test of its own, `ui-<name>-docked`
  (`tools/ui-<name>-docked-test.sh`), in the `twice-daily` category of
  `tools/test-categories.tsv` (owner 22.12.2026): so they run in two
  bundle checks a day and in the full and release checks, and a Docked
  fault is fixed before a release. The test library tells the runs apart by
  the test's name (`UI_LAYOUT_PASS`: `docked` when the name has the word
  "docked", which a value from outside overrides, so that
  `UI_LAYOUT_PASS=docked tools/ui-<name>-test.sh` runs the Docked passes
  too). The Docked run starts the app Docked with the toolbar's icons only
  where the test leaves the layout to the default, as all tests did
  before, unless `UI_DEFAULT_CHROME=1` leaves it to the preference
  (`ui-chrome-layout-test.sh`, `ui-browser-rows-test.sh`). In the script,
  `ui_layout_pass ITEM || continue` heads a loop over the layouts alone
  (`for layout in floating docked`): one pass in each run, so a pass
  makes, saves and opens itself what the test compares (the light check
  `ui-layout-passes`, mitcad#7620);
  `ui_layout_part ITEM` heads any other Docked part (`if ui_layout_part
  docked; then … fi`, a loop over `light:floating dark:docked`): the
  test's own run leaves it out, the Docked run makes every part, as the
  test did before, so that a Docked part that builds on an earlier one
  still has it (a loop whose items have become the layouts alone since,
  `light:floating dark:docked` made `floating docked`, needs
  `ui_layout_pass`, which the tool's `--write` puts in: with
  `ui_layout_part` the Docked run makes the Floating pass again,
  mitcad#7727); `ui_layout_only docked "why"` right after the library
  makes a test about the Docked layout alone pass at once in its own run,
  and is enough for the tool to give it its twin.
  Where no pass builds on another, one line by hand, `ui_layout_pass
  "$name" || return 0` in the function that makes a pass, keeps the Docked
  run from repeating the Floating ones (`ui-fillet-mid-radii-test.sh`).
  Parts that start the app with `--chrome=floating` are the same in both
  runs: where no Docked part builds on them, put them by hand in
  `if ui_layout_pass floating; then … fi`, so that the Docked run does not
  repeat them (`ui-projects-duplicate-test.sh`, mitcad#7588). Where a
  Docked part does build on one (`ui-sketch-hide-used-test.sh`: a
  preference that the Floating pass saved), it stays in both runs, and a
  comment there says what the Docked part uses (mitcad#7777).
  The twins and the other lines are written by `tools/ui-docked-split.py`,
  never by hand: it finds a script's Docked passes (a loop over layouts; a
  top-level call given `--chrome=docked`, `chrome=docked` or `Docked` as
  its first argument, with the steps and log checks that follow it), wraps
  them, writes the twin (and a line in the categories only where that
  file would give the test another category than `twice-daily`, its
  default), and gives a twin
  to a language test and to a test of the chrome (its name names the
  Browser, Timeline, panels, cards, toolbars, tabs or menus) that leaves
  a start's layout to the default, also beside a `--chrome=floating`
  start. Its warnings name the Docked starts it left
  in a test (a pass whose app later parts go on using, or that sets what
  later steps read). It leaves alone a script that made its own
  split (one that reads `$UI_LAYOUT_PASS` itself, with a hand-written
  twin that sets `UI_LAYOUT_PASS=docked`), the scripts whose later
  Floating part checks what a Docked part left (`LEAVE`), and keeps the twin of a script that
  chooses its Docked work by the run's name (`OWN_TWIN`: `keyboard-shortcuts-open`). A run on
  a newer tree changes only what new tests add; `--check` (the ctest
  `repo.ui-docked-split`) fails when a run would rewrite a twin (twins are
  never changed by hand), and names a split not made yet as pending, with
  file and line: a branch's new or changed test with a
  Docked pass keeps running it in the plain test until
  `tools/ui-docked-split.py --write` runs (best before its commit).
  `--twins` writes only the twins of the scripts that need no change, and
  no other file: for a build that makes the twins itself. A script that is
  not split yet is named as pending and gets no twin until its author adds
  `ui_layout_pass`, `ui_layout_part` or `ui_layout_only`, and
  `${UI_PASS_SUFFIX-}` after a fixed work folder; a twin that is
  not wanted any more is not written, nor deleted. It prints the same
  warnings as a plain run of the tool. A twin
  sources its script, so its log, pictures and fixed
  work folders (`build/ui-<name>${UI_PASS_SUFFIX-}`) are its own, and
  check-all takes the script's declared sources, time limit and own files
  for it (its `# check-all docked pass of: <name>` line). A twin whose
  script has no Docked pass any more is retired by `--write`: it keeps
  that line and exits 77 (a `skipped` row) with a `skipped:` line that asks
  for it and its category line to be deleted, so that it no longer runs
  the plain test a second time.
- The result store is off (`MITCAD_RESULT_STORE=off`) because stored
  results would change how many features later steps compute; tests of it
  set `MITCAD_RESULT_STORE=<dir>` and `MITCAD_RESULT_STORE_MIN_MS=0`.
- No network: update checks are off (`MITCAD_NO_UPDATE_CHECK=1`);
  `ui-update-test.sh` uses its own local HTTPS server.
- Xvfb runs with `-noreset` so a restarted app finds the display at once.
  The screen is 1600 x 1000 logical pixels; a test of a tall dialog sets
  `UI_SCREEN_HEIGHT` before `ui_start_display`, a test of two screens
  `UI_SCREEN_WIDTH` and splits the display with `xrandr --setmonitor`
  (`ui-orbit-screens-test.sh`; where xrandr is not installed it prints
  `skipped: xrandr missing` and counts as skipped).
- A window manager (mitcad#4368): the tests run on Xvfb without one,
  except `ui-floating-panel-owner-test.sh`, which starts openbox on its
  display (installed by `install-packages.sh` as a test tool) and reads
  the floated panels' X11 properties with `xprop` as the window manager
  keeps them; without openbox it notes so and reads them with no window
  manager, and without `xprop` (x11-utils, also in `install-packages.sh`)
  it notes so and keeps the test driver's own read of the same properties.
- Native Wayland (mitcad#2489): `ui-sketch-idle-memory-wayland-test.sh`
  starts a headless Weston of its own (`weston --backend=headless`, its
  socket in the test's folder under `build/`, no `DISPLAY`) and the app
  with `MITCAD_WAYLAND=1` and Mesa's software renderer. A headless
  compositor has no input devices, so the in-process test driver
  (`MITCAD_TEST_INPUT`, `app/framework/TestDriver.hpp`) gives the input;
  xdotool does not reach a Wayland client. Without `weston` the test
  notes so and passes. `--trace` runs its long trace, the RSS and the
  system's available memory sampled into `build/sketch-idle-wayland-*.tsv`.
  `ui-start-page-wayland-repaint-test.sh` (mitcad#4388) starts the app
  several times on one such Weston: no pointer can hover the title bar
  there, so the driver's `window-repaint` step asks the window for the
  frame a hover asks for, and the paint watch's `Paint check after a
  repaint of the whole window:` line is checked (both layouts, scale 1 and
  1.5, the Start page and a design open; `--chrome=`, `--scale=`,
  `--design` or `--no-design` keep only those runs).
  `ui-timeline-tooltip-place-wayland-test.sh` (mitcad#6192) reads where the
  compositor put a tooltip from the app's protocol trace
  (`WAYLAND_DEBUG=1`): the `configure` event of its `xdg_popup`, as a
  widget's own geometry does not prove a popup's place there. It runs the
  kiosk shell, where the app's window fills the output, and without Qt's
  window decoration, so that places in the window and in the trace start at
  the same corner.
- A new UI test on a reported design exits 77, after a line
  `skipped: <why>`, where its design is missing (mitcad#6245): a pass is kept for the test's
  sources, so a skip that counts as a pass also keeps the test from running once the
  design is there. The check script counts an older test that exits 0 after
  `skipped: <why>` or `PASS: <title> (skipped)` as one that exits 77; a test
  that only leaves out a part writes `skip the <part>`, without a colon.
- Real keyboard layouts on native Wayland (mitcad#5001):
  `ui-key-position-wayland-test.sh` runs Weston with its X11 backend as a
  window on the test's own Xvfb display instead of headless, since a
  headless Weston has no keyboard: the display's XKB layout is set
  (`setxkbmap`, Russian, then Ukrainian) before Weston starts, Weston takes
  it as its keymap, and the keys xdotool types reach MitCad
  (`MITCAD_WAYLAND=1`, no `DISPLAY`) through `wl_keyboard` with their XKB
  keycodes, as a person's keyboard's do. The kiosk shell gives the app's
  window the keyboard (`UI_WESTON_SHELL` another). The Wayland platform has
  no sync key (`app/framework/TestSync.cpp`), so each step waits for its
  own log line. A key that opens a popup (the command search) is held down
  until the popup has opened (`xdotool keydown`, then `keyup`): Weston
  grants a popup's grab only to the newest input event's serial, and an
  `xdotool key` releases the key before the app asks, so Weston closed the
  popup at once. Without Weston, its X11 backend or `setxkbmap` the test
  notes so and passes.
- The system's own keyboard layouts on every platform (mitcad#5001): the
  UI script step `key-layout <us|ru|ua|de> <keys…>` types Latin letter or
  digit keys (`altgr+e`: with AltGr held, mitcad#5457; Windows holds it in
  the GUI thread's key state, macOS sends Option, X11 and Wayland the group
  switch) at their places as the system's own layout data types them
  (`app/platform/KeyboardLayoutInput.hpp`, sources and links in
  `cmake/KeyboardLayoutInput.cmake`). The place is where the system's US
  layout has the letter, the letter there comes from the named layout.
  Windows activates the layout for the app's GUI thread and posts
  `WM_KEYDOWN`/`WM_KEYUP`, which Qt's event loop translates with it
  (posted messages, as the Windows UI test library's, since `SendInput` is
  refused in the build VM's session 0). That session's window station has
  no keyboard layouts at all (none listed, `LoadKeyboardLayout` gives
  nothing): there Windows reads the layouts' own files (the registry's
  `Layout File`, e.g. `KBDRU.DLL`, through its `KbdLayerDescriptor`
  tables) and the driver sends the key with their codes; macOS
  sends key-down and key-up `NSEvent`s with the layout's characters
  (`UCKeyTranslate`) and leaves the user's input source alone; X11 and
  Wayland read the XKB data with xkbcommon and the driver sends the key,
  as their events come from the server or the compositor (the real ones:
  `ui_keyboard_layout` and the Wayland test above). Each key logs
  `Key layout ru: the place of G (native scan code …, native virtual key
  …) types U+041F (п)`. The unit test `keyboard_layout_input` checks
  `framework/KeyPosition.cpp`'s tables against the same data.
- Popups and grabs on native Wayland (mitcad#4208, mitcad#4215): headless
  Weston's simulated keys carry no serials, so a popup there never takes a
  grab. `tools/wayland-menu-probe/menu-probe.sh keys|drag <name> <mitcad>
  <mitcad-cli> <output root>` is a diagnosis tool, not a test: it runs a
  headless GNOME Shell with PipeWire and WirePlumber in a session bus of
  its own (all its files under `<output root>/<name>`), gives real
  keyboard and pointer input through mutter's remote desktop linked to a
  screen-cast stream, and records the app's `WAYLAND_DEBUG=1` trace. It
  prints the menus by the keys, the popup grabs, `popup_done` and
  `wl_display.error` counts, and the first protocol error with the
  requests before it. `keys` is the key sequence of the menus by the keys;
  `drag` drags a sketch line and a point and places Printable Circle with
  Alt pressed during each (the drags with the button held), then opens
  the ☰ menu by Alt alone. It compiles nothing: `<mitcad>` and
  `<mitcad-cli>` may be a worktree's `build/dev` binaries or a stored
  release's extracted `usr/bin/mitcad` and `usr/bin/mitcad-cli`
  (mitcad#4229 ran both cases on a release cut from dev that had
  mitcad#4208's fix). It always exits 0; read its counts.
- The app runs without gdb: gdb loads the debug build's symbols (about
  1 GB) at every start, and the app's crash handler logs a crash's signal
  and stack itself. `UI_GDB=1` starts it under gdb for gdb's backtrace.
- Logged places are clicked as logged, so log a place a click really
  takes: a check box stretched over its row takes clicks only on its box
  and label, so its logged place is its box, not the row's middle; a tab
  bar squeezed by its neighbours hides tabs under its scroll arrows.
  Log places again when the layout or the camera moves them, and wait for
  the settled place after a change of layout (a `settled` helper that
  sees the last place stay across a sync), not the first line logged.
- Leave a mode by its own control when Esc does several things in turn:
  in a drawing Esc ends the tool, then clears the selection, then closes
  the drawing, so the tests close it with Close Drawing.
- Under `set -o pipefail`, never pipe a program's output into `grep -q`:
  grep leaves at its first match, the program's next write meets the
  closed pipe, it dies of SIGPIPE and the check fails although the line
  is there. `git log` writes each commit as it goes, and git 2.43 (the
  Linux release build's) lost this race about every second run
  (mitcad#2601). Read the output whole and search it afterwards:
  `subjects=$(git -C "$dir" log --format=%s)`, then
  `grep -qxF "$subject" <<< "$subjects"`.

#### Slow steps (mitcad#5740)

Every UI test step over 1 s is logged without a switch, so a slow test's
check log shows where its time went:

- The test driver logs `TestDriver: slow step <script>:<line> (<s> s):
  <step>` in the app's log for each script step that took over 1 s, from
  its start to the next step's start (the wait for the work it set going
  counts to it); a wait or expect step that ran out of its time adds
  ` (reached its limit of <n> s)`, and so do the waits that run out
  without failing (the next input step's wait for the app still computing
  after 60 s, noted on the step that set the work going; a sketch's places
  not settled; a walk's dialog not closed). The line comes before
  `TestDriver: done` and `TestDriver: FAIL`, which stay the driver's last
  lines (`app/framework/TestDriver.hpp`). A script that counts the
  driver's lines of a step matches `TestDriver: line <n>: …`, not
  `TestDriver:.*…`, which the slow line matches too.
- [tools/ui-test-lib.sh](../tools/ui-test-lib.sh) times what happens
  outside the driver: the application's start (with a driver up to its
  first step, `<script>:start`; without one, `ui_start_app` until the
  window is shown and the app idle), its exit after the driver's end
  (`wait "$UI_RUNNER"`, which the library wraps as it wraps `trap`), its
  stop (`ui_stop_app`), the driver's step still in progress when the test
  stopped the application (a test over its time) or when it ended without
  the driver (a crash), the test's own time while no application of it
  runs (mitcad#7439, `ui_alone_note`: before a start, where it makes its
  designs and its display, and after the last application's end; not in a
  test of several instances), and each `mitcad-cli` command over 1 s (the
  designs the tests make; mitcad-cli notes itself when
  `MITCAD_TEST_SLOW_LOG` is set, but not `mcp`, `live` or the cloud's test
  server, which serve until stopped). All of them go into the test's
  `MITCAD_TEST_SLOW_LOG` (in its settings folder), and the test's end
  prints each once: `slow step <place> (<s> s, <source>): <step>`, the
  source `TestDriver`, `ui-test-lib` (the place the test script's line)
  or `mitcad-cli` (the place the command). A failed test's tail in the
  check's log and its failure line (`tools/ui-failure-line.py`) leave
  them out. A test much slower than usual whose lines do not add up to it
  waited outside its script, on the way to the node and back. A pause of
  the shared file system shows as every test running at that moment, on
  every host, late by about the same time: compare them in the check
  history before looking for a commit. A test keeps clear of such pauses,
  as far as its own files go, with its work folder in the machine's
  temporary folder (`mktemp -d "${TMPDIR:-$root/build}/ui-<name>.XXXXXX"`,
  removed by its EXIT trap) instead of under `build/`, which on a check's
  node is that file system; the light check `ui-work-folders` names one that
  does not ([Temporary folders](../tools/testrun/README.md#temporary-folders)).
- The check's runner (`mitcad-testrun --record-ui`,
  [tools/testrun/README.md](../tools/testrun/README.md#the-ui-tests-slow-steps-mitcad5740))
  gathers them from the UI tests' logs into `check-logs/ui-slow-steps.tsv`
  (`name`, `source`, `place`, `seconds`, `step`, slowest first), the check's
  log names how many and the 10 slowest, and the check history keeps the
  table. A wrapper that passes the app's log through (the Windows and
  macOS ones) has the driver's own lines, which the runner reads when a
  log has none of the library's.
- A driver step's text ends with the pick place searches it ran
  (mitcad#5766, `app/framework/PickSearchNotes.hpp`): ` (pick place
  searches: <n>, <ms> ms in all; the costliest, <ms> ms: <kinds> of all
  shown|only those asked for: <items> items, <wanted> wanted, <taken>
  taken, <found> found; <picks> view picks in <ms> ms (the selector's
  picks <ms> ms, of them <n> search trees built in <ms> ms and the order of
  the items <ms> ms, up to <n> items under a pixel, <n> edge sight tests in
  <ms> ms[, <n> pixels from the first search]), <n> pixels again, item tests <ms> ms)`, every
  `OcctViewer::pickPoints` search counted
  (the inputs' and the idle selection's pick places, the refused places
  searched twice, Create Sketch's faces, the driver's own pick steps); the
  searches before the first step go on the application's start. So
  `ui-slow-steps.tsv` tells for every UI test whether a slow step is the
  search of every item shown (`MITCAD_LOG_PICKS` without
  `MITCAD_LOG_PICKS_ONLY`) and how large it was. The view picks' part in
  brackets (mitcad#5772) splits their time between OCCT's selector and
  the edges' sight tests (which part of an edge a pick hit, a line of
  sight through the bodies). A selector's pick costs by the items under
  its pixel (mitcad#5877): a detailed part a few pixels wide in a fitted
  view puts hundreds of its faces, edges and vertices under each. Of the
  selector's time the note gives two parts apart (mitcad#5877): the search
  trees built in the picks, first-time work that a search made again does
  not have, and the rules that order what a pick found
  (`EdgeFirstSelector` in `app/PickContext.cpp`); what is left is OCCT's own
  search. Trees built ahead of the picks are the timed part `pick trees`
  of the step they fall in.
- The rest of a slow step (mitcad#5772): a click step's text says when its
  click went out (` (the click sent after <s> s)`, after waiting for its
  place), and the text ends with its timed parts (` (timed: <part> <ms>
  ms[, <n> times]; …)`, `app/framework/StepTimings.hpp`): every
  `ScopedTiming` of the UI thread adds its time under its name while a
  driver runs, whether or not `MITCAD_LOG_TIMING` logs it (the design's
  opening `open`, `display`, a command panel's `command pick` up to the
  pick going in or a question about it, `joint holder query` and `joint
  holder question`, a pick's `pick waited for the model`); parts under
  50 ms in all are left out, at most six, the costliest first. A new
  `ScopedTiming` is all it takes to name another part.
- The queries of the design's snapshot (mitcad#6624,
  `DocumentSnapshot::read`), about 28 at a refresh, follow the timed parts
  when they took over 20 ms on the window's thread, each by its name:
  ` (snapshot queries: sheet_bodies 822 ms; profiles 69 ms)`. The part
  `refresh snapshot` is their sum.
- A frame's part (mitcad#5877) says what it drew: `frame of the whole
  scene` (the view invalidated: a display, a camera move, `sceneChanged`)
  or `frame over the kept scene` (a hover's highlight, an immediate
  layer); the log's `Timing frame:` line keeps its name
  (`ScopedTiming::setStepPart`). The view is asked after its redraw
  (mitcad#6552, `BodyStencilView::lastFullRedraw`), as a drag's pan, zoom
  or orbit moves the camera only while the frame handles its events; a
  frame that drew nothing stays `frame`. A pick place search
  no longer asks for a
  frame of the whole scene: it changes nothing drawn, and asks for one
  only when it cleared a hover's highlight (the context's detection, which
  its picks leave stale).
- What a script does between its `ui_step`s is in no slow step
  (mitcad#6239), such as `ui-image-stats.py`, whose full statistics decode
  and class every pixel of the view, four times as many at device pixel
  ratio 2 (`ui-pick` ran them at every hover). A test that only
  asks how many pixels a highlight changed uses `ui-image-stats.py
  --changed`, which decodes only those that differ.

#### The driver's tick (mitcad#5993)

The UI tests run on the test driver's default tick, `MITCAD_TEST_STEP_MS`
50 ms (10 ms headless, `app/framework/TestDriver.hpp`). Every step, every
event of a gesture and every poll of a wait waits for one tick, so a
slower tick makes the whole script slower. `MITCAD_TEST_STEP_MS=100` had
been copied from one script into the next without a reason;
`tools/default-ui-tick.py` removes it from `tools/ui-*.sh` (the tests,
their libraries and the look scripts) and is run again at a merge, like a
generated file, so that a branch cut before the change cannot bring it
back. What it changes depends on every script of the tree, so where only
some of the merged branches go on to dev, it is run on that tree and its
whole result committed; another tree's result is not carried over file by
file (mitcad#6537). A test that really needs the slower tick keeps it with a comment
that names the tick (on the same line or in the comment lines directly
above), saying why: an xdotool gesture that comes too fast under load, an
app timer the steps must not outrun. Waiting for a state (`wait-log`,
`wait-idle`, `ui_expect_new`) is better than a slower tick. The check
`repo.ui-default-tick` runs the script's own cases and fails on a script
with the copied value (`--check` lists them; without it the script
rewrites them, and `--syntax` then parses each rewritten script with
`bash -n`).

### Windows UI tests

ctest `app.ui-windows` and `app.ui-windows-workflow` (configured with
`MITCAD_MESA_DIR`), with their own `MITCAD_SETTINGS_DIR` and
`MITCAD_AUTOSAVE_DIR`. An SSH session runs in session 0 without an input
desktop: `SendInput` and UI Automation do not work, so the tests post
window messages, and popups (command search, menus) are unavailable, so
commands go through shortcuts. As on Linux, a step waits for the app's
answer to the sync key (`MITCAD_TEST_SYNC`; the library posts Pause), and
a key's modifiers stay in the keyboard state until the app logs that it
took the key (`MITCAD_LOG_KEYS`): while a model job runs, Qt keeps the
input for later. As on Linux, `Ui-StartApp` starts the app in its own
default layout, Floating (mitcad#429, mitcad#7356), unless the arguments
choose a layout or `MITCAD_TEST_LOOK_CHROME` names one (`-DefaultChrome`,
from when the tests started Docked, changes nothing now); `-Docked` asks
for the Docked one with the toolbar's icons only, for a test about that
layout. `Ui-FreeArea`,
`Ui-ViewAt`, `Ui-PickAt` and `Ui-LoggedAt` keep clear of the cards as
their Linux twins do (mitcad#7356). See
[tools/ui-windows-lib.ps1](../tools/ui-windows-lib.ps1).

The keys a test saves for the commands it needs (`Ui-Init`'s table, a
Linux test's `[shortcuts]` lines) must not be another command's default:
a default wins, and the saved key is disabled with a "Conflicting saved
shortcuts" warning that fails the test. F2, F4 (held: orbit), F6 and F9
(Send Feedback on a Region, mitcad#2616) are taken; the tests use F3,
F5, F7, F8, F11, F12 and Shift with them.

Not a test: `tools/ui-windows-window-shots.ps1 -App <mitcad.exe> -Out <dir>`
saves screenshots of the whole main window in the Docked chrome on the light
and the dark theme (the demo block, a feature selected, Extrude's panel
open), through the test driver in the same session, for comparing the
window's look before and after a change. Likewise
`tools/ui-windows-print-settings-shots.ps1 -App <mitcad.exe> -Out <dir>`
saves screenshots of the print settings UI (mitcad#655): 3D Print after
Import from Slicer…, Import Details, the profile editors, Materials,
Property Sets' print settings and an update bar, on data it makes with
mitcad-cli.

Not a test either: `tools/ui-windows-place-shots.ps1 -App <mitcad.exe> -Out <dir>`
saves screenshots of placement by picked geometry (mitcad#656): Box and Hole
on a face with their in-view dimensions and value boxes, a pulley on a shaft
and its Check Belt, a cylinder at a sketch point, Gear Pair and Belt Drive
with their candidate lists, an earlier version's gear opened for editing,
and Gear Pair in the Docked chrome, on data it makes with mitcad-cli.

### macOS UI tests

ctest `app.ui-macos` (`cmake/MacUiTests.cmake`, option
`MITCAD_MACOS_UI_TESTS`) runs the bundle's binary with `--demo`, `--open`
and `--screenshot` and checks the screenshots with
`tools/ui-image-stats.py --shot`, as `app.ui-windows` does. The app renders
offscreen and nothing is clicked, so no Accessibility or Screen Recording
permission is needed, but a window server is: without one the test exits
with 77 and is skipped (`MITCAD_UI_REQUIRE_GUI=1` fails instead). Settings,
recovery, projects and thumbnails go to a temp folder, and
`QT_FORCE_STDERR_LOGGING=1` brings Qt's log to the test's logs.
Every UI test redirects the app's stderr to a file or a pipe: a stderr
that is a terminal gets only warnings and worse (mitcad#2213;
`MITCAD_LOG_STDERR=1` brings every line to a terminal too, and the test
driver's runs, `MITCAD_TEST_INPUT`, always get every line).
`MITCAD_UI_LLDB=1` runs the app under `lldb --batch` for a crash's stack.
`app.ui-macos-workflow` runs step scripts (`tools/ui-scripts/*.mitcad-ui`)
through the in-process test driver (`MITCAD_TEST_INPUT`), so it works over
SSH. Helpers: [tools/ui-macos-lib.sh](../tools/ui-macos-lib.sh) (bash 3.2,
BSD userland).

`app.ui-macos-native-print-managers` exercises Materials, Printers and
Processes by place (mitcad#1158). Its macOS wrapper creates a synthetic box
in a project, separate project and user print items, and a local base
library fetched from a temporary Git repository. It needs neither the
network nor an installed component library. The native input checks both
profile windows at once, place counts and search, the project's editing
line, F2 name selection and Return, settings edits, Copy to, New, Use in
this design, and the built-in read-only state with Duplicate's destination
menu. Materials additionally checks actual appearance swatches, Default,
and Delete/Backspace. Three fixed-size Printer captures show the divider
before and after a genuine pointer drag and after choosing a library
printer whose dialect rebuilds the settings rows. The orchestrator
visually compares the divider positions; this is evidence for manual
review, not an automated width assertion. The wrapper verifies the written
library files, then starts a fresh application without a design and checks the remaining
library groups and editing. Screenshots and logs stay in the test output;
the shared macOS harness owns the Aqua lock for each application run.

Before `focus-widget` attempts focus, its diagnostics record Qt's active
popup, active window, target and lookup window. Every matching named field
reports visibility, enabled state, geometry, its actual window, GlassCard
host and parent chain. This distinguishes an open popup or a hidden
duplicate from a command field that the presenter has not shown. The
diagnostics do not dismiss popups, change visibility or bypass the existing
visible/enabled checks.

`focus-widget` makes the widget's window the target of the next keys: with
several designs in tabs, the frame of them all. A `key` step runs only the
shortcuts of widgets that are shown, as Qt does
(`app/framework/ShortcutShown.hpp`, mitcad#6770), so a hidden tab's design
never takes one. An action counts as shown while one of the widgets that
have it is, or while the menu it is in is reached from a shown one. When only
something that is not shown has the key, the log says so (`TestDriver: key
F7: only what is not shown has it (…)`) and the key goes to the widget with
the keyboard.

`focus-widget` presses no key, so it does not give the keyboard to a button
that takes it from the user's Tab only (`app/framework/KeyboardStop.hpp`: a
card's settings button, a choice's tile; mitcad#7863). A script reaches one
with `key Tab` or `key backtab` from the stop beside it, and
`expect-focus-widget` says that it has the keyboard.

`qt-choice` sends real pointer move, press and release events to a populated
combo popup. A combo below its panel's fold is first scrolled into the
panel's view, as little as it takes, as a person scrolls to it: its popup
opens at the combo, and from one out of sight it can lie off the screen. Each phase resolves the persistent item's current visual
rectangle and screen point again: selecting a motion type can resize its
floating command card during the press. Before opening and before each
phase it waits, within six seconds, until the popup is visible and the
active popup and the row is laid out, inside its viewport and hit there:
under load a popup can be visible to Qt while it is still being shown or
its rows lack their geometry. A row that stays unavailable fails with the
phase and each of those conditions, plus the window's exposure, which is
reported only (a Windows service session never reports it). The log records each phase's
rectangle, screen point, popup visibility and current caption. The driver
then requires the original popup's actual closure within six seconds before
advancing. It logs the resulting caption without assuming that an action
such as New Printer keeps its temporary menu label. It never selects the model item or
hides the popup directly; a dialog opened by the selected action remains
available to subsequent script steps.

`app.ui-macos-print-occurrences` and its native counterpart (in both
appearances) exercise 3MF occurrence selection and Send (mitcad#856, #857): one
selected placement, two placements independently put on their print bed
faces, and a selected parent component sent as assembled by its button or
turned together onto a picked green face. Escape ends only the question,
sends nothing and leaves the panel open; a second Escape cancels it.
Nothing is exported or launched before the face choice is answered. A local
recording program stands in for the external slicer. The checks read its actual 3MF
ZIP/XML, placements, normals and build objects, verify visible status text
and unchanged model/undo state, and retain a capture per case. No external
GUI or network is opened.

All `ui_run_app` launches share the per-user kernel advisory lock at
`~/.mitcad/macos-ui.lock`, across checkouts and independent CTest runs.
The reserved shell descriptor 9 and the actual application share ownership;
no PID file, stale-lock removal or environment opt-out is involved. The
lock is acquired before the per-application `UI_TIMEOUT` clock starts and
released after that application is reaped. An interrupted waiter is
cleaned up; if its shell is killed, a still-running application retains
the lock until it exits. The application remains `UI_PID`, so existing
cancellation and crash handling keep targeting the real child.
Coordinate **whole GUI queues one at a time**: this per-application lock
is a backstop, and an outer CTest deadline still includes time queued for
it. Each `app.ui-macos*` test gets its ctest `TIMEOUT` as
`MITCAD_TEST_TIMEOUT`: `ui_run_app` ends the application 30 s before it
when that comes before `UI_TIMEOUT`, so that a hang fails with its picture
and log instead of a script that ctest ended. Frozen older release checkouts
without this helper must finish their GUI queue before another starts.
`repo.macos-ui-lock` exercises the actual helper with processes that open
no windows: cross-process exclusion, queue time outside `UI_TIMEOUT`,
direct child identity, nonzero exit, interrupted waiting, a killed shell
with a live child, and application timeout cleanup. A real `TestDriver: FAIL`
line gives a lingering application up to one second to exit within its
existing deadline, then stops that
owned application and reports the assertion while preserving its actual
exit code and log. Script traces quoting that text do not trigger cleanup;
explicit LLDB runs retain their debugger lifecycle. The process regression
also covers this failure cleanup, trace exclusion and subsequent lock use.

The native slicer and table/configuration parity workflows also exercise
an actual `NSOpenPanel`. macOS hosts that chooser's editor in an XPC
service, so these workflows use the driver's `native-system-key` and
`native-system-type` steps for its Go to Folder field and Open action.
Those steps post real WindowServer keyboard/Unicode events and require
**Accessibility / event-posting permission for the Mitcad test app** in
System Settings, Privacy & Security. A missing permission fails clearly;
it is never treated as a successful import or replaced with a model API
call. An explicitly authorized local run can set
`MITCAD_TEST_REQUEST_EVENT_ACCESS=1` to request permission from Mitcad;
ordinary runs only preflight the existing grant. These input steps require
`MITCAD_TEST_INPUT`, an actual native file panel, and this app as the
active/frontmost key-window owner. A changed target stops the input.
`native-file-state [label]` records the panel's public selection and focus
state alongside the event-access and target-frame diagnostics.
The ordinary in-process UI and screenshot checks retain their existing
permission requirements.

`app.ui-macos-dialogs` checks the default Qt command search and parameter
sheet with real keyboard input in both light and dark appearance. It saves
focused captures, checks filtering and native shortcut text, and exercises
parameter creation, inline editing, validation and deletion. The colour
scheme request applies only to the test process. Set
`MITCAD_UI_REQUIRE_RETINA=1` to require a backing scale of at least 2 for
Retina acceptance; ordinary runs also support a 1x display.

### A UI test's design locks in a folder under the build

MitCad writes a lock file beside each design it has open
(`.<design file>.mitcad-lock`, `app/files/DesignOwner.cpp`) and removes it
when the design closes. A UI test whose design is at a fixed path in its
folder under the build (`${CMAKE_BINARY_DIR}/ui-<platform>-<test>`, the
same in every run) finds the lock of a run that was stopped while the
design was open; when the application cannot tell that the lock's writer is
gone (a run in another process id namespace, a reused process id), it takes
the design as open elsewhere and the test fails (mitcad#6030). Such a test
therefore removes the design locks under its folder before it opens the
design: Windows tests in `Ui-Init` (`tools/ui-windows-lib.ps1`) and macOS
ones in `ui_init` (`tools/ui-macos-lib.sh`), for their output folder; the
Python tests through `fresh_folder` (`tools/ui_design_locks.py`); a Linux
shell test with such a folder through `ui_clear_design_locks "$work"`
(`tools/ui-test-lib.sh`) right after its `mkdir -p "$work"`; the Linux shell
tests in `mktemp` folders need nothing. The folder is the test's own
(`build/ui-<test>`): the locks of every design under it are removed, so it
is never one that another test uses. The light check `ui-design-locks`
([tools/light-checks/README.md](../tools/light-checks/README.md)) names a
Linux shell test that has a design in such a folder and does not clear it
first (mitcad#6085); the ctest `repo.light-checks-ui-design-locks` runs it
on every one. `app.ui-linux-formula-builder` and
`app.ui-linux-timeline-inspection` leave such a lock themselves before it
(`leave_stopped_run_lock`), so every run of them is one after a stopped run.

### A test's session logs and libraries

The application writes a session log at every start and keeps the last 10 in
the folder, so a test that starts it in the user's data folder removes the
oldest logs of the user's own sessions (mitcad#7812). Every test that starts
it has a log folder (`MITCAD_DEBUG_LOG_DIR`) and component libraries
(`MITCAD_LIBRARIES_DIR`) of its own: the Linux shell tests through
`XDG_DATA_HOME` (`tools/ui-test-lib.sh`), the macOS and Windows ones through
their libraries (`tools/ui-macos-lib.sh`, `tools/ui-windows-lib.ps1`,
`tools/ui-windows-shots-lib.ps1`), the Python ones through `own_folders`
(`tools/ui_own_folders.py`), these three with the logs in `session-logs` of
the test's output folder. The ctest `repo.light-checks-ui-own-folders` names a
Python UI test, or a PowerShell script that starts the application itself,
without them. `app.default_shortcuts` and
`app.layout_coverage` start the application from `app/CMakeLists.txt`: the
logs of their last 10 runs are in `<build>/app/default-shortcuts-logs` and
`<build>/app/layout-coverage-logs`, with the time of each line, and the tests
fail when the application names the user's folders.

### The GPU comparison on a real adapter

The simulation solver's GPU backend against its CPU backend (criterion 4
of mitcad#1335: displacements within 1e-6 of the largest) on a machine
with a hardware GPU and its driver: Linux with Vulkan, Windows with DX12
or Vulkan, macOS with Metal. A virtual machine that is not given a GPU has
only an adapter emulated on the CPU, or none, and does not show it. The
check needs Rust with its platform's linker and CMake, but no Qt or OCCT
build: the first command builds the two crates' tests, the second runs
the comparisons and writes the record. `<repo>` is the checkout's absolute
path; `<work>` is a folder of the check's own, never the build's
`cargo-test`, which the first command would sweep of the other crates.

Linux and macOS (on macOS with `WGPU_BACKEND=metal`):

```bash
export CARGO_TARGET_DIR=<work>/target
cmake -DCARGO=cargo -DMANIFEST=<repo>/core/Cargo.toml -DLIST=<work>/tests.tsv \
  -P <repo>/core/cargo-tests.cmake -- build mitcad-fea mitcad-tetmesh
MITCAD_FEA_REQUIRE_GPU=hardware WGPU_BACKEND=vulkan \
  cmake -DLIST=<work>/tests.tsv -DRUNNER=<repo>/core/cargo-tests.cmake \
  -DRECORD=<work>/fea-gpu-record.md -P <repo>/core/fea/gpu-check.cmake
```

Windows, in PowerShell with the MSVC environment and forward slashes in
the paths (each graphics interface is a run with a record of its own; one
that passes shows the criterion):

```powershell
$env:CARGO_TARGET_DIR = "<work>/target"
cmake "-DCARGO=cargo" "-DMANIFEST=<repo>/core/Cargo.toml" "-DLIST=<work>/tests.tsv" `
  -P "<repo>/core/cargo-tests.cmake" -- build mitcad-fea mitcad-tetmesh
$env:MITCAD_FEA_REQUIRE_GPU = "hardware"
foreach ($interface in "dx12", "vulkan") {
  $env:WGPU_BACKEND = $interface
  cmake "-DLIST=<work>/tests.tsv" "-DRUNNER=<repo>/core/cargo-tests.cmake" `
    "-DRECORD=<work>/fea-gpu-record-$interface.md" -P "<repo>/core/fea/gpu-check.cmake"
}
```

In a full build the same check is the ctest `core.fea_gpu` with the same
variables in its environment; its record is `fea-gpu-record.md` in the
build's `core` folder. On Linux it runs without the variables on a machine
with a Vulkan driver.

The record's last line is the result. `criterion 4 on a hardware adapter:
passed on <adapter>, <n> comparisons, largest relative difference <value>`
is what the ticket needs: put the whole record there (its table names each
comparison's adapter, graphics interface and difference). `a check of the
GPU code, not criterion 4 on a real adapter` means that only an emulated
or virtual adapter was there; a failure names the crate whose comparisons
failed, with the reason above it in the log. On Linux the record also
names the versions of NVIDIA's kernel module and driver library: when they
differ, restart the machine first. The Windows and macOS runs are recorded
in mitcad#3882, the Linux one in mitcad#5694.

### .f3d corpus tests

Real `.f3d` designs are never committed. These tests read local data and
are skipped without it:

- `MITCAD_F3D_CORPUS` (default `~/f3d-corpus`): `.f3d`/`.f3z` files,
  searched recursively. ctests `f3d.corpus_occt`, `f3d.corpus_meshes`,
  `f3d.corpus_import` (every n-th file), `f3d.corpus_sections` (below),
  `core/f3d/tests/read/corpus.rs`, `design_corpus.rs`, and the
  `.f3d` part of `ui-import-formats-test.sh` (`MITCAD_F3D_UI_PART`, else
  the smallest part).
- `MITCAD_F3D_DESIGN_REF` (default `~/f3d-design-ref`): an independent
  decoder's JSON per design, compared field by field in
  `design_corpus.rs`.
- `MITCAD_F3D_MODELS` (default `~/f3d-models`): reference models
  `<id>/<id>.f3d` with external dumps `<id>/<id>.json`
  ([SCHEMA.md](../core/import/SCHEMA.md)). ctest `f3d.models_loft` and
  `core/f3d/tests/read/design_models.rs`.

`f3d.corpus_sections` and `core.sections_reported.1` to `.4` (mitcad#6330,
[core/tests/stored-sections-test.py](../core/tests/stored-sections-test.py))
section bodies stored in those files, and bodies of the smaller designs
under `MITCAD_MITCAD_REPORTED`, by six planes each. They print how many
sections met a pair of faces OCCT could not intersect, how many of those
only touch, and how many are refused, and fail when a refused section was
right by the body's triangles. The count is also in `count.json` in the
test's folder under the build's `stored-sections/`. A design over its time
is counted as such and fails nothing.

Full corpus runs need a release build: `test_f3d_import --corpus [dir]
[--reports DIR] [--time-limit S]` ([core/import/README.md](../core/import/README.md))
and `test_brep_import --corpus` ([core/f3d/CORPUS_REPORT.md](../core/f3d/CORPUS_REPORT.md)).

The corpus runs (`test_f3d_import --corpus` and `--models`,
`test_brep_import --corpus`, `test_exchange --corpus`, `freecad.corpus`,
`freecad.corpus_designs`, `ipt.corpus`)
import each file in a child process of its own, several at once, the
largest files first ([core/tests/parallel_runs.hpp](../core/tests/parallel_runs.hpp)).
OCCT's global state stays per file, and a crash, a hang or too much memory
ends only that file, which is reported and counted as failed. The lines
come in the files' order and the totals are those of a run in one
process, so outputs compare line by line (apart from the times, and a line
on standard error that sums up the children).

| Option | Environment | Default |
|---|---|---|
| `--jobs N` | `MITCAD_CORPUS_JOBS` | the cores / 4, at most the memory available / the limit; `1`: every file in the one process, as before |
| `--memory SIZE` | `MITCAD_CORPUS_MEMORY` | `4G` per child: what it may commit (`RLIMIT_DATA` on Linux, inherited by its children; a job object's process memory limit on Windows; not enforced on macOS); `none` |
| `--file-timeout S` | `MITCAD_CORPUS_TIMEOUT` | `3600` s per child; `0`: none |

A child that cannot allocate fails its file, or hangs in a thread that
could not allocate until its time is up: keep the limit well above what a
file needs (the line on standard error gives the largest peak).

#### The lab queue: files that fall back

A corpus test that knows a file falls back tests nothing (mitcad#2739). The
import corpus tests (`f3d.corpus_designs`, `f3d.models_loft`,
`ipt.corpus`, `freecad.corpus`, `freecad.corpus_designs`) therefore check
only files that come in fully parametric, and assert it for each file: no
item falls back, that is, comes in as the bodies stored in the file (the
file's own base features aside, which are stored bodies in the file too);
the per-file checks against references stay. No test allows a number of
fallbacks, per file or over the corpus.

A file that falls back is listed in its corpus folder's `lab-queue.txt`
(beside the corpus's index, kept with the files, never in the repository)
and skipped; the test prints one line, `N files in the lab queue (they fall
back to stored bodies), not checked: …`. A line per file, its fields
separated by tabs: the file as the test names it on its lines (an `.ipt`'s
or FreeCAD document's folder and name, a design's content id, a reference
model's id), its fallback items, the date it was queued, and one line of
what is known; lines starting with `#` are comments
([tools/cli/lab-queue.cmake](../tools/cli/lab-queue.cmake)).

- **Entering the queue.** A file whose import falls back, found in a
  release run's corpus logs (not a separate whole-corpus run), gets its
  line in the queue; the test fails on it until then.
- **Leaving the queue.** The file is fixed in the import lab (one file at a
  time, on a build of its own, until its import comes in fully
  parametric). The fix removes its line and brings the file's narrow
  test: that one file with its exact expectations (a row file in
  `tools/cli/f3d-designs/`, an entry of `fcstd-designs.cmake`, a model of
  `test_f3d_import --models`, or the corpus test's own check of the file).
  From then on the corpus test checks it again.

#### The `.f3d` designs' row files

`f3d.corpus_designs` (`tools/cli/f3d-designs.cmake`) checks single `.f3d`
designs item by item, each by its own row file
`tools/cli/f3d-designs/<id>.txt`, `<id>` the design's content id (the first
8 hex digits of its SHA-256; mitcad#4252, which replaced the one shared list
that parallel branches kept conflicting on). A row file holds comments
(`#` lines: what the design is and what its items needed, with the
tickets) and `<key>: <value>` lines: `parametric:` (required), `file size:`
(required: the design file's size in bytes, `stat -c %s`; the test reads
only the files of its designs' sizes for their content ids and stops
looking when each is found, and a design it does not find is named with
that size; mitcad#7556), `inferred:`,
`time limit:`, `volume tolerance:`, `retried:`, `replay matches: yes` (the
replay's own final bodies are the stored ones, face counts included;
mitcad#4313), `surface deviation:` (millimetres: every stored body's surface
and its import's lie within it of each other; mitcad#4677; without it every
distance measured lies within the import's geometric tolerance, 0.01 mm,
mitcad#4794; a body whose comparison ran out of time counts as measured
only when every face of both bodies had a point measured, mitcad#4992;
with it, the bodies of over 300 faces are measured by their points only,
`MITCAD_IMPORT_EVERY_BODY`, mitcad#5240; one of them left without a
deviation is named on a line, and so is the largest distance measured,
mitcad#5252),
`surface deviation at least:` (millimetres, with a `surface deviation:`
it does not exceed: the comparison finds that known difference, every
stored body measured completely and the largest distance at least this;
the test's output gives each body's reading and each side's time,
mitcad#4992),
`face difference:` (whole faces: the final bodies' face counts
differ from the stored ones' by at most this in all, 0 without it; a known
difference whose cause and ticket the row's comments name, mitcad#4794 and
[the final bodies' list](../core/import/docs/f3d-final-bodies.md); fewer
faces by no more than the file's splits and slivers, the report's
`file_split_faces`, are no difference, mitcad#4832),
`reference folder: yes`,
`out of the test: <why>`, `diagnosis: <why>` (imported, its findings
printed instead of failed; mitcad#5112) and `check time:` (whole seconds: the design's
known-good time in a bundle check, its child's wall time in a debug build
beside the other tests; 30 s when left out), `check memory:` (whole MiB:
the design's known-good peak, the largest of the 10.12.2026 checks, for a
design whose import needs over 2 GiB; a part's children may commit twice
its designs' largest, never less than 4 GiB), `carried:` (items, each
also named parametric, whose results the replay carries on: each verified
against the file's history, with no base feature of its component between
its feature and the next item's; the import saves the design for the check;
a base feature the report names as the next item's start is printed, not
failed; mitcad#5252, which replaced the separate test `f3d.sweep_carried`
that imported its design a second time for four items), `body trace: <why>`
(where the final bodies differ from the stored ones, each body's measures
and the import trace's lines telling where it leaves its history state are
printed, not failed: the bundle check's log is the measurement of a known
difference whose causes are being traced; mitcad#5255), `deviation
trace: yes` (the import traces each modelling item's bodies against its
history state and the test prints those lines, for a design whose first
departure from the file is not known; mitcad#4868), `fallback:` (items
known to come in as the file's stored bodies, each with its open ticket in
the row's comments: they may fall back, no other item may, and none is
also named parametric; with `replay matches: yes` the replay is then
"matching" or replaced by these items alone, no stored body brought in at
the end; one of them that comes in parametric is a note to move it to
`parametric:`; mitcad#5689), `broken in the design:` (items broken in the
source design itself, each with its cause in the row's comments: their
profile no longer closes after a later change, and the file's result of them
is from before it. They may fall back as `fallback:` items may, and the
import's note must say that they are broken in the design; there is nothing
in the import to fix for them; mitcad#5112), `accepted deviation: <mm> mm on the stored
body of <faces> faces: <why>` (one stored body's known deviation, accepted
by the owner with its cause: the import measures that body by its points
alone up to `<mm>`, with no boolean differences and no trace's cut, through
`MITCAD_IMPORT_ACCEPTED_DEVIATION`; the other bodies keep the import's 0.01
mm, and `<mm>` lies within the row's `surface deviation:`; mitcad#5907),
`check script: <file>.cmake` (a script of `tools/cli` that checks more of
the design's own run: it runs as a child `cmake -P` with `TEXT`, `REPORT`
and `TRACE`, the run's text, JSON report and standard error; its lines are
printed and its failure fails the design) with `check traces: <switches>`
(the trace switches that script reads, only ones that change no result)
and `check saved: yes` (the import also saves the design, which the script
gets as `SAVED`; mitcad#6053);
[tools/cli/f3d-design-rows.cmake](../tools/cli/f3d-design-rows.cmake)
says what each means.
A row may also give `after the replay:` (mitcad#5256): whole seconds, the
design's target on an idle machine for the time from the trace's
"comparing the final bodies" to its last time stamp, which covers the
final bodies' comparison and the trace's cuts (made only of bodies not
measured to lie within 0.01 mm of each other). Each cut that stopped or
failed must say why in words, else the design fails. A time over the
target, times the time scale, is a note naming the slowest comparisons
with their faces and the cuts, not a failure, as the comparison's and the
cuts' deadlines stretch with the machine's load. A line after every
design's time line gives that time.

A row with `own test: <why>` (mitcad#6060) takes its design out of the
parts below into a ctest of its own, `f3d.slow_designs.<id>`, with the same
checks: a design whose import takes over about 60 s in a bundle check, as
one import cannot be split and would hold its part over the 100 s a test
may take. These run in the `twice-daily` category
([the check script](#the-check-script)), each by a line of its own in
`tools/test-categories.tsv` (the test `cli.f3d_design_rows` fails when the
rows and the lines name different designs), and also in the bundle check of
a branch that changes the design's row file. Such a test's `TIMEOUT` is its
check time (twice that with a `probe:`) with half as much more, at least
240 s, and 60 s for its start. `f3d.slow_designs.0e1db50b` and
`f3d.slow_designs.6de035fa` have a cluster node to themselves (RUN_SERIAL,
labels `timing` and `node-only` beside `corpus`, W-789). To add one, add the
row's line and the
category's line; to bring a design back into the parts, once its import is
under about 60 s, take both out.

The other designs run in sixteen ctests, `f3d.corpus_designs.1` to `.16`
(mitcad#4782; eight until mitcad#6060, which took 166 to 346 s each, held
by one to three long designs), which the test runner spreads over the nodes and slots like
the other corpus tests. The split makes the test a sharper alarm, not a
looser one: one test of all the designs (61 of them, 1500 s timeout) had
grown from 240–360 s to 1300–1500 s under a check's load, and a slowed
design hid among the others until the whole test timed out. Now each part
has a limit from its own designs' known-good times, so a design that gets
slower fails its own part at once and the part names its designs. The
designs are dealt into the parts by their check times (`f3d_design_deal`:
the designs in the corpus folders' lab queue left out, as they are never
checked; the longest first, each into the part with the least time so
far; then a part left empty or with one design takes the shortest design
of the part with the most), the same way when the build is configured,
which sets each part's `TIMEOUT` (the row files and the lab queues
configure again when they change), and when a part runs, which checks
only its own designs and names a `TIMEOUT` that its designs no longer
make. The limits and measures of the eight parts below were taken with every
design in them. A part's
`TIMEOUT` is its longest design with half as much more for the load, or
its designs' summed time, whichever is longer, and 60 s for its start:
`max(ceil(1.5 × longest), sum) + 60`. With the row files at the end of
16.12.2026 the limits are 783 (a diagnosed design of 482 s with one short
one, mitcad#5112), 484 and six times 482 to 483 s (the parts' check times
483, 424 and 422 to 423 s), every one far under the single test's former
1500 s (the test `cli.f3d_design_rows` fails when one reaches it, or when
a part's limit does not hold its summed check time and the 60 s). The
part's first line gives its check time, the time its designs take two at
once (its longest design or half the sum) and its limit, for example
"423 s of check time, 212 s two at once (limit 483 s)". At least the
summed time (mitcad#4852): the limit was half
the sum with half as much more, on the ground that the test runner gives
a part at least two children, but it plans a part's children within the
smallest node's room (`corpus::fit_children`), which may hold one only,
and a check with `--corpus-jobs 1` runs a part's designs one after
another; in bundle-dev-977 parts 5 to 8 were dealt 310 s of check time
against limits of 293 s, and part 5, whose first design took 216 s
against its 118 s, ran out of its time with five designs left. A row
without a `check time:` counts 30 s, so a design added without one
shortens its part's limit: the four end cap and knob nut rows of
16.12.2026 took 6 to 105 s and have their measured times since
(mitcad#4837).

Each design's line names its time, its three slowest items and the items
falling back; a design with modelled threads has a second line,
`f3d designs: <id>: <n> threads in <t> cs, their whole faces <w> cs,
their checks <c> cs` (mitcad#5000): the sums of the threads' phases from
their `thread-trace:` lines, which the import's trace (the test runs with
`MITCAD_IMPORT_TRACE`) now gives too, so that the check's own log shows
what joining the threads' pieces into whole faces costs a design without
a run of its own. The trace the test keeps
(`<build>/tools/cli/f3d-designs/<id>.trace`) also has the pattern face
copy's steps with their seconds (`face-copy:` lines: the features'
changes found, the copies placed and found reaching the body, united and
cut) and the joins' `geometry: whole faces:` lines.

A row's `probe: <switches>` (mitcad#5261; switches such as
`MITCAD_THREAD_JOIN_ARCS=0` or `MITCAD_THREAD_WHOLE=0`, each
`MITCAD_<NAME>=<value>`, separated by spaces; a value is letters, digits
and `_.-`, or a comma separated list of such, as the items of
`MITCAD_IMPORT_DUMP_ITEMS`, mitcad#5600, and a folder is a name in the
build's `tools/cli`, the test's working folder) measures what one of the
import's switches costs a design in the bundle check, where no single run
is made: after the design's own run it is imported once more with the
switches, and nothing the probe finds fails the test. Both runs' times
are printed item by item: `f3d designs: <id> probe #<i> <type>: <outcome>
in <s> s; own run: <outcome> in <s> s` for each item that took half a
second or more or whose outcome differs (with the probe's note), each
run's threads' line, and `f3d designs: <id> own run #<i>: …` and `<id>
probe #<i>: …` for each definition evaluated ahead, each modelled
thread's phases and each face copy step with its seconds, under the
place of the item in whose part of the trace it stands (never its name).
The probe's trace, report and output are kept beside the design's as
`<id>.probe.trace`, `.probe.json` and `.probe.txt`. The deal of the parts
counts such a design twice its check time (the row's check time itself
stays). A probe also writes what a diagnosis needs and no bundle check
otherwise keeps (mitcad#5600): with `MITCAD_IMPORT_DRESSUPS=<folder>` the
inputs of the fillets and chamfers the geometry kernel failed, with the
history's stored bodies before and after them, and with
`MITCAD_IMPORT_DUMP=<folder>` and `MITCAD_IMPORT_DUMP_ITEMS=<items>` the
named items' bodies and states. The folders stay in the check's build;
the next run of the design writes their files again (the dressups' list,
`<design>.jsonl`, gets its lines added). A passing run's own trace is kept too,
as `<id>.trace` beside the row's work files, until the next check
overwrites it.

The rows' check times were measured again on 16.12.2026 (mitcad#4837),
from the bundle checks of 15.–16.12.2026 (bundle-dev-940 to -965, 24
checks), which run the checks of the final bodies (mitcad#4794, #4936,
#4992) that the earlier check times predate. Each design's check time is
the 75th percentile of its runs there (the median where it has fewer than
six, so that one slow run does not set it); a run cut short at its part's
deadline counts with the time it had. The dealt designs' check times went
from 1646 to 2298 s in all. With the earlier ones, parts 5, 7 and 8 ran to
their deadlines with designs not started (bundle-dev-959, -961 and -965):
57d68164 took 198 s against its 60 s, ebd77010 over 201 s against 36 s. A
design with no run there keeps its row's time. The designs out of the test
(their rows name their tickets) are not dealt and keep theirs.

And again on 27.12.2026 (mitcad#7375), by the same rule, from the runs of
18.–27.12.2026 in the test runner's profile. The dealt designs were imported
far faster by then: one row counted 94 s and took 22, another 90 and 47. The
parts were even by the rows and not in fact: when eight rows went out of the
test and the rest were dealt anew, part 6 went from 32 to 73 s and part 13
from 33 to 54 s, while others took 13 to 20 s. With the new times a part
plans about 52 s, 25 to 38 s two designs at once, but for the three with a
design longer than that. No check time was raised (one design takes 51 s
against its 41). Rows out of the test kept theirs.

Half as much more, not the first quarter (mitcad#5073): in the bundle
checks of 14.–15.12.2026 the designs without a slowed item took a median
1.39 times their check time (the parts share the cluster's nodes, and the
checks of the final bodies came after the check times were taken), and
the parts' deal replayed with each design's measured times (about 1000
child times from those checks, the parts ending 5 s before their
`TIMEOUT`) passed all eight parts in 27 % of the checks at a quarter
more, in 88 % at half as much more, with the designs that slowed for real
out of the test. Those still fail their parts at half as much more (half
of the replays failed with them in), so a slowed design stays a finding:
each is out of the test only with its ticket named in its row (`out of
the test: … until mitcad#N`), and that ticket's branch takes the line
out.

A part ends itself 5 s before its `TIMEOUT` (`mitcad_run_parallel
--deadline`, mitcad#5073): the runner ends the designs still running (with
the processes they started) and starts no more, and the part's failure
names each design that failed with its first problem, each one still
running with its time so far and its check time, and each one not
started. The time in which the designs waited for a processor does not
count, up to three times that deadline (W-145), so on a full node a part
ends for a slow design and not for the load. That its deadline came the
runner says by its exit status 3, not the part's seconds (W-627): a design
whose script ended by itself without a result is named as that. Ended by ctest's `TIMEOUT`
instead, a part showed only the
designs before the first one still running (the runner prints them in the
list's order) and "Timeout", which the check summaries took for dev's own
failure. A design that fails prints `f3d designs: FAILED <id>: <its first
problem>` before its CMake error, the first failing line of its part's
log, which the check summaries show.

The `check time:` values are known-good times at the level of 5.–8.12.2026
and are never raised to make a slowed design fit: a part over its limit is
a finding, its design traced and fixed. The check logs of 5.–8.12 keep only
the whole test's time (108–571 s, median 223 s in 177 checks), so the
values are the median of each design's child times in the seven bundle
checks of 10.12.2026, the earliest per-design times on record, which came
before the replay-against-stored-bodies check (11.12) and the surface
deviation check (13.12) that made the test slower. They are at the 5.–8.12
level, not above it: the 16 designs checked by 8.12 add up to 355 s of
children by them, whose wall time with three children at once (longest
first) is 121 s, under the 5.–8.12 whole-test times; the whole test grew
from 223 to 424 s (medians) by 10.12 because about 25 designs joined on
9.–10.12 (one of 233 s alone), not because the designs got slower (the 42
designs of 10.12 make 280 s that way). A design that joined later has no
time from before the slowdowns: 7b638e0c (12.12) takes its import-lab runs
of 11.–12.12 (the import alone, which those checks do not slow; median
191 s), scaled by 6de035fa's 10.12 check median over its import-lab run of
the same session (233 s over 231 s): 193 s; the others measured only on
13.12 take that time over 1.16, the median ratio of the 13.12 times to the
10.12 medians of the designs measured both times. A design not measured
yet counts 30 s; once measured in a check, its row gets that time brought
to the same level. A part's lines and its failure name it
(`f3d designs (part 3 of 8): …` and the list of the part's designs with
their check time); a row file that cannot be read, the rows out of the
test and the lab-queued designs are named by part 1. `ctest -R '^f3d\.(corpus|slow)_designs'` runs them
all. Items are comma separated, without spaces, by name or
by their place on the timeline (`#<index>`). A design whose same content is
also kept outside its reference folder can have its copy there checked by a
second row file `<id>-outside.txt` (mitcad#4243).

- **Adding a design**: add its row file, with its `check time:` once it
  has been measured in a check (its first time; until then it counts
  30 s); no list to edit (the test reads the folder each time
  it runs, and the build configures again by itself for the parts'
  timeouts). An item left out of `parametric:` is not allowed to fall
  back: the test fails on every item that falls back, so a design with a
  known fallback is added with `out of the test: <why>` naming the
  ticket it waits for (mitcad#5064), or, where the fallback's cause is
  known and the rest of the design should be held, with the item named
  `fallback:` and its ticket in the row's comments (mitcad#5689): the
  design is then a regression row, failing when another item falls back
  or its bodies leave the file's, and the item moves to `parametric:`
  when its ticket lands (the test's output asks for it).
- **Diagnosing a design** whose fallbacks' causes are not yet known
  (mitcad#5112): give its row `diagnosis: <why>` instead of `out of the
  test:`. The bundle check then imports it as any other design. What it
  finds does not fail the test: each problem is a line of its own. Each
  item that is not parametric, or whose inputs were not read, is printed
  with its outcome, report note, deviation and retry, each on one line. An
  item that falls back, is partial, or is skipped with something to build
  also gets its trace lines: those naming it, the decoder's about it, and
  its own part of the trace, from the line that starts it to the next
  item's. Of the lines listing the sketch's curves, regions and profile
  loops, only the first 10 of each kind are shown and the rest counted, so
  that a sketch of thousands of curves leaves room for the lines of the
  definitions tried. A deviation's trace also says where the material the replay
  changed is centred against the file's. The import of a diagnosed design
  also traces each item's first misses (`MITCAD_IMPORT_TRACE_MISS`): the
  faces a definition made that lie off the item's history state, and the
  file's own new faces that lie off the result, each with its area, how far
  off and where. An item whose every definition misses then shows which way
  and how far the file's result goes. How the replay ended is printed
  too. The row's `diagnosis:` goes when its items are parametric, or
  when the causes of those that are not are known: they are then named
  `fallback:` (mitcad#5689), or `broken in the design:` where the source
  design itself is broken there (mitcad#5112).
- **A design that fails only in some checks** (mitcad#5233): the test's
  work folder (`build/dev/tools/cli/f3d-designs/` of the check's
  worktree) keeps each design's last run as `<id>.trace`, `<id>.json` and
  `<id>.txt`. The next check overwrites them. A design whose check found
  problems also keeps that run as `<id>.failed.trace`, `.failed.json` and
  `.failed.txt`, which only its next failing run replaces; the failure
  output names them. Compare the failing run's trace with a passing
  one's to find the first item where the replay went another way. The
  failure lines already say why where the report does: an item the row
  names parametric that is not comes with its report note ("Fillet3
  fallback, not parametric (<note>)"), and an import that ran low on
  memory prints where, against which limit, and how many items took the
  file's bodies while it was low (the report's `low_memory`). The import
  cuts the definition it is evaluating short when the process gets low on
  memory, and that item falls back, so such a failure can follow the
  memory beside the test, not the design. The first item the row names
  parametric that is not also gets its own part of the trace in the
  output, as a diagnosed item's (lines starting `first item off <id>
  #<i>`), so the check's log alone shows where that item went another
  way; set it beside the same item in a passing run's `<id>.trace`.
- **Changing a design's expectations**: edit its row file only.
- **Removing a design**: remove its row file; to keep its row while it is
  out of the test, give it `out of the test: <why>` instead (the test
  prints one line naming it).

A row file that cannot be read (an unknown or repeated key, an item list
with spaces, a time limit that is not whole seconds, a file not named by a
content id) fails the test with the file and line named; the other designs
are still checked. `cli.f3d_design_rows` reads every row file of the
repository without the corpus, so a broken one fails on every platform.

#### Core dumps

On Linux, `mitcad-cli` (every command), `mitcad_run_parallel` and the
corpus tests that start themselves per file (`test_f3d_import`,
`test_brep_import`, `test_exchange`) make themselves non-dumpable at
start (`prctl(PR_SET_DUMPABLE, 0)`), unless `MITCAD_CORE_DUMPS=1`: a
child that runs out of its memory limit aborts (a Rust allocation that
fails ends the process with `SIGABRT`), and WSL captures core dumps
through a pipe in `core_pattern`, which `ulimit -c 0` does not stop. Each
dump was the size of the process (gigabytes), was written to the host,
and took the WSL service down with every distribution in it. The flag is
per process and `execve` sets it again, so each program clears it itself;
the crash and its report are as before. A process that is not dumpable
cannot be attached to with `gdb -p` either: start it under `gdb`, or set
`MITCAD_CORE_DUMPS=1` (only where core dumps go to a file).

#### A build with AddressSanitizer

For a crash whose stack shows memory that somebody else had already freed:
`-DMITCAD_ADDRESS_SANITIZER=ON` (mitcad#7809, `cmake/AddressSanitizer.cmake`;
off by default) builds MitCad's own C++, the geometry facade, the bridge, the
application, `mitcad-cli` and the test programs, with GCC's or Clang's
AddressSanitizer. A read or write of freed memory is then reported where it
happens, with the stacks of the use, the free and the allocation. A configure
for Windows or for a release stops, as does Clang with
`MITCAD_SHARED_CORE=ON`. GCC needs its sanitizer library (`libasan`).

Configure it in a build folder of its own, so that `build/dev` stays as it is,
without the web browser component, whose Chromium brings its own allocator:

```bash
cmake --preset dev -B build/asan -DMITCAD_ADDRESS_SANITIZER=ON -DMITCAD_BROWSER_COMPONENT=OFF
cmake --build build/asan --target mitcad mitcad-cli test_app
```

Tests run in it through `tools/asan/run.sh <build folder> <command>`, side by
side if you like:

```bash
tools/asan/run.sh build/asan tools/ui-selection-card-esc-test.sh
tools/asan/run.sh build/asan tools/ui-selection-card-esc-docked-test.sh
tools/asan/run.sh build/asan ctest --test-dir build/asan --output-on-failure -R '^app[.]unit-2$'
```

The script gives a Linux UI test the build's application and `mitcad-cli`,
lets the program go on after a report, so that one run gives them all, and
keeps the output (`run.log`) and the reports in
`<build folder>/asan-reports/<command>-<time>-<process>`. It ends with 1 and
the reports' summary lines when there are any, and with the command's own
status otherwise.

**Reports that are not MitCad's.** Qt, OCCT, the graphics driver and the Rust
crates are not built with the sanitizer. Their own reads and writes are not
looked at, only the C library's functions they call (`memcpy`, `strlen`) and
what they allocate and free.

- `tools/asan/default_options.cpp`, in every program of the build, turns the
  leak check off: these libraries keep memory until the process ends. It also
  leaves the crash handler its own signal stack, and passes over the same
  variable of the same size in the shared core and a program.
- `tools/asan/suppressions.txt` hides a fault known to be a library's own. A
  line hides every report with that function or library anywhere in the stack,
  and Qt's event loop is in nearly every stack: name the function, not the
  library, for Qt and OCCT. Its comments give the rules.
- `ASAN_OPTIONS` in the environment comes last and wins.
  `ASAN_OPTIONS=fast_unwind_on_malloc=0` gives whole stacks of the free and
  the allocation where they end in a library built without frame pointers;
  it is much slower.

A crash (`SIGSEGV`) in a library still goes to MitCad's own crash handler and
its report.

#### One import per design in the cli tests

A full import of a large design takes minutes. When a new test checks
items of a design that a cli test already imports, add its checks to that
test, and do not import the design again. Write the checks as a script of
their own that reads the import's outputs, and run it from the one test
that imports the design. `tools/cli/f3d-floor-loop-design-test.cmake`
(mitcad#5992) is an example. It imports each version of one design once,
with the traces that its parts read, and runs three check scripts on that
import, each as a child `cmake -P`. Each part keeps its own failure
message, and the test names the failing part and its ticket. Where the
design has a row in `tools/cli/f3d-designs/`, `f3d.corpus_designs`
imports it in every bundle: name the script in the row's `check script:`,
and no test imports the design for it (mitcad#6053). A part of the
`.sldprt` corpus is likewise imported by `sldprt.corpus.*` alone: its exact
expectations go into `tools/cli/sldprt-corpus-expected.txt`
([.sldprt corpus](#sldprt-corpus)). Use one
ctest, not a `FIXTURES_SETUP` test: the test runner always runs a
fixture's setup on the check machine and never on a node
(`tools/testrun/README.md`).

Where the whole import takes over the 100 s a test may take, replay only
what the checks read. `mitcad-cli import-f3d --last-item N` stops after an
item; `--replay-items 75-79,121` replays only those items, each stretch of
them from the file's own bodies before it, and the other modelling items
take the file's bodies untried. Start a stretch at the sketch its first item
uses, so that the sketch finds the faces and edges it lies on. Such an
import does not show that the items before a stretch replay as the file's:
keep the whole import, with every check, as a test of its own in the
`twice-daily` category (`cli.f3d_floor_loop_design_whole.<content id>` is
the example's).

### .ipt corpus

Real `.ipt` part files are never committed. `MITCAD_IPT_CORPUS` (a
`PATH`-like list of folders) points at them; without it the tests skip:
the ctest `ipt.corpus` (`tools/cli/ipt-corpus.cmake`: every file imported
with `mitcad-cli import-ipt`, compared with a STEP file of the same part
next to it, `<name>.stp`, within 1e-6 or the limit the folder's
`references.tsv` gives the file; no feature may fall back, a file that does
waits in the folder's [lab queue](#the-lab-queue-files-that-fall-back))
and a step
of `ui-import-formats-test.sh` (the smallest file). Files run as the other corpus
tests do (the options above). The assembly tests `iam.corpus`,
`iam.corpus_assembly.<id>` (three of the five longest assemblies, which
`iam.corpus` leaves out, mitcad#6060) and
`iam.corpus_reorient.<part>` (three parts, mitcad#4802, each a
design's import and some of its turns with a time limit from its
known-good time, `tools/cli/CMakeLists.txt`) read `MITCAD_IAM_CORPUS`, or `MITCAD_IPT_CORPUS` when
it is unset, so that the assemblies' folders (with the parts they refer
to) need not also be `ipt.corpus`'s parts. See
[core/import/docs/ipt.md](../core/import/docs/ipt.md#ipt-import).

### .dwg corpus

Real `.dwg` drawings are never committed. `MITCAD_DWG_CORPUS` points at a
folder; every `index.tsv` under it lists drawings (a header row naming the
columns: `file`, relative to the index, and data sheet values to check:
`length_mm`, `chord_distance_mm`, `tube_diameter_mm`, `tube_wall_mm`,
`mass_kg`, `density_kg_m3`, `volume_mm3`, `solids`, `components`; other
columns are notes). The ctest `dwg.corpus` (`tools/cli/dwg-corpus.cmake`)
imports each with `mitcad-cli import-dwg --check`: every body built and
valid, every 3D entity taken, the bodies within the drawing's extents,
and the row's values (see
[core/dwg/README.md](../core/dwg/README.md)); it skips without the
variable. Each drawing is imported in a child process of its own, several
at once, as the other corpus tests do (mitcad#875; the options above).

The 2D drawings (mitcad#4752) are a corpus of their own:
`MITCAD_DWG2D_CORPUS` points at `mitcad_testfiles/dwg-2d/` (subfolders
too), and may name more folders, separated as in `PATH` (`;` on
Windows, `:` elsewhere), such as `mitcad_testfiles/dwg/samples/` read
where it is (mitcad#5130). The cargo test `the_dwg_2d_corpus_reads` of `mitcad-drafting`
(`core/drafting/src/dwg/tests.rs`) reads each `.dwg` into a drawing and
reports what it read, left to the 3D import, drew flat or by proxy
graphics and kept as stored; a file that does not read, has objects that
do not read or defective entities must be listed in its folder's
`known.txt` (`<file>: <its defect>`, the path in that folder). It skips
without the variable.

Three more folders hold what the tests of 2D drafting and of the `.dwg`
reader read in place: `MITCAD_DXF2D_CORPUS` points at
`mitcad_testfiles/dxf-2d/`, `MITCAD_DWG_SAMPLES` at
`mitcad_testfiles/dwg/samples/` and `MITCAD_PLOT_STYLES` at a folder of
plot style tables (`.ctb`, `.stb`). These cargo tests are ignored tests,
left out of `core.drafting` and `core.dwg`; a ctest per variable and crate
runs them and shows as skipped without its variable:

| ctest | Variable |
|---|---|
| `core.dwg-samples`, `core.drafting-samples` | `MITCAD_DWG_SAMPLES` |
| `core.drafting-dwg2d` | `MITCAD_DWG2D_CORPUS` |
| `core.drafting-dxf2d` | `MITCAD_DXF2D_CORPUS` |
| `core.drafting-2d-versions` | `MITCAD_DXF2D_CORPUS` or `MITCAD_DWG2D_CORPUS` |
| `core.drafting-plot-styles` | `MITCAD_PLOT_STYLES` |

With its variable set, a folder without the files a test reads fails it.

### .3dm corpus

Real `.3dm` models are never committed. `MITCAD_3DM_CORPUS` points at a
folder of them (subfolders too): openly licensed sample models, each
with its source and licence in an `index.tsv` (mitcad#1715). The cargo
test `core.3dm` reads and converts each `.3dm` file without OCCT (every
object read, every B-rep's faces on a surface and its loops closed, every
SubD's net a Form's cage), and
the ctest `3dm.corpus` (`tools/cli/3dm-corpus.cmake`) imports each model
an `index.tsv` lists (column `file`; `check` `no` for a model with
objects left out on purpose) with `mitcad-cli import-3dm --check`, a
model a child process, several at once, as the `.dwg` corpus does: every
body built and valid, every solid, surface and mesh taken. A row may add
`expect`, a regular expression the import's text must match (no `;`, `[`
or `]`), and `edit`, a `mitcad-cli run` script beside the index run on
the imported design. Both skip without the variable.

The SubD model of the corpus (mitcad#1810; content id `98400d4d`, MIT,
written by the format's own application at archive version 80) uses
both: its row expects the Form line `8 vertices, 6 faces, 8 creased
edges, 1 corners, closed` (five edges creased for good, three semi-sharp,
one corner vertex), the note on its one edge whose sharpness changes
along it, and every check passing; its script checks the Form's stored
cage against the file (the vertices at their points in millimetres with
the file's ids, the six faces' ids, the corner, each crease and the
semi-sharp ones' sharpness 1, 3 and 1.5), the body (24 faces, its box
from the corner vertex at the origin to within the cage's box of 10 mm,
0.01 mm allowed), and that a vertex moved with `form.move` rebuilds it.

### glTF corpus

Real glTF files are never committed (the committed sample,
`core/gltf/samples`, is written for the tests). `MITCAD_GLTF_CORPUS`
points at a folder of openly licensed sample files (subfolders too),
each with its source and licence in an `index.tsv` and the attribution
in a licence file beside it (mitcad#1826). The ctest `gltf.corpus`
(`tools/cli/gltf-corpus.cmake`) imports each file an `index.tsv` lists
(column `file`) through OCCT with `mitcad-cli run`, in the index's
folder so that a `.gltf` file's buffers and images beside it are read.
The column `check` names the file's script of commands and expectations
beside the index: it imports the file and checks facts read from the
file itself (the `gltf_file` query's nodes, meshes, triangles, materials
and images; the bodies and components the import makes, their
placements, volumes and bounding boxes; the materials as appearances).
A row whose `check` is empty or `no` is only imported. Skipped without
the variable; not one of the release's required corpora.

### .serp corpus

Real `.serp` files are never committed (the import's test file is
written by `mitcad-cli serp-test-file`). `MITCAD_SERP_CORPUS` points at a
folder of the files' writer's published examples (subfolders too), each
with its source and licence in an `index.tsv` (mitcad#1870). The ctest
`serp.corpus` (`tools/cli/serp-corpus.cmake`) imports each file an
`index.tsv` lists (column `file`) through OCCT with `mitcad-cli run`, in
the index's folder. The column `check` names the file's script of
commands and expectations beside the index: it imports the file and
checks facts read from the file itself (as many bodies as it holds
solids, surfaces and meshes, their volumes and bounding boxes, the
components of its blocks). A row whose `check` is empty or `no` is only
imported. Skipped without the variable; not one of the release's
required corpora.

### .sldprt corpus

Real `.sldprt`, `.sldasm` and `.slddrw` files are never committed (the
import's test files are written by `mitcad-cli import-sldprt
--write-test`). `MITCAD_SLDPRT_CORPUS` points at folders of them
(subfolders too; several separated as `PATH` is), third-party designs
kept private (mitcad#2929). The ctests `sldprt.corpus_reads.1` to `.12`
(each every twelfth file, `MITCAD_SLDPRT_SHARD=i/12`) open every
part and assembly, read every XT body the parts keep without OCCT, every
part's feature history and every assembly's mates (mitcad#2930; the
`read` test group's ignored corpus tests, which `core.sldprt` leaves out:
together far longer than its time limit, so only the full check runs
them, `FULL_ONLY` in `tools/ctest-fingerprints.py`; each keeps the
histories' counts in `sldprt-corpus-reads/reader-census-<i>-of-12.txt`
of the build's `core` folder, mitcad#5774);
the ctests `sldprt.corpus.1` to `sldprt.corpus.48`
(`tools/cli/sldprt-corpus.cmake`) run beside each other, the parts dealt
by their known import times (`tools/cli/sldprt-corpus-times.txt`, the
parts of 3 s or more by content id; `sldprt-corpus-deal.cmake`,
mitcad#6059), so that each holds 24 to 40 s of imports, two or more at
once. The parts of 30 s or more are not theirs: `sldprt.corpus_slow.*`
import them, at most two each, in the `twice-daily` category
(`tools/test-categories.tsv`). The times file decides how many of those
tests there are (mitcad#6195; two now). Without a part that slow there is
none, and the two `sldprt.corpus_slow.*` lines (`family` and `twice-daily`)
leave `tools/test-categories.tsv`.
The dealing needs the hashes of about a fifth of the corpus's bytes. They
are kept with the files' sizes and times (no file names) in `hashes.txt` of
the tests' work folder (`hashes-listed.txt` for `sldprt.corpus.1`, which
also reads the listed parts), and only a new or changed file is read again
(mitcad#7417: the first of these tests on each node read them over the
network for 7 to 26 s, the later ones for 2 to 4 s).
In a test that the test runner started, each part's own files (its report,
outcome, notes) are in that test's temporary folder, not in the work folder
(mitcad#7568: while the file server was busy, three files of a few bytes took
2 to 8 s for a part). The work folder keeps what is read after a check: the
reports of each test's parts in one archive (`reports-<k>-of-48.tar`,
`<content id>.json` in it), the traces, `<id>.traced.txt`, the
`listed-census` files, and the ids of the parts of 30 s or more
(`slow-parts-<k>-of-48.txt`), which the next run traces.
Each test prints its step times (dealing, imports, counting) and where the
time of a part of 30 s or more went; such
a part, new or slower than before, gets its line in the times file, and a
part made faster its new time.
They import their parts with `mitcad-cli import-sldprt --check`, a
part a child process, several at once, as the `.dwg` corpus does. Each
part has a time limit (`MITCAD_SLDPRT_FILE_TIMEOUT`, 360 s by default,
times `MITCAD_TEST_TIME_SCALE`); one over it is counted as "over its time
limit". Each prints how many of its parts pass and the others by their
first failing check (no file names). It fails when an import ends
without a report otherwise (a crash), when a part listed with its expected
outcome does not come in so (below), or when fewer pass than the share
`MITCAD_SLDPRT_MIN_PASS` (0 to 1). Both skip without the variable; not
one of the release's required corpora. A part whose file holds the same
bytes as another's (a copy in another folder: about one part in six, 13 %
of the corpus's time in December 2026) is imported once and counted with
that one's outcome (mitcad#4853). Each also prints every part's
parametric sketches of those read and every sketch of a replayed history
that did not come in parametric, with the replay's notes of it, so that
two checks' logs name the parts whose counts moved (mitcad#5581).

`tools/cli/sldprt-corpus-expected.txt` lists single parts by content id and
size with what their import must show: the features read by kind, a full
replay to the stored bodies, lines its output must or must not have, a time
limit, a sketch that holds an offset MitCad computes (its head has the
format). The test that imports a listed part checks it on that import
(`sldprt-corpus-expected.cmake`). A miss fails the test, names the id and
prints the import's output with the trace of a second import; a part over
its time limit is a miss too. A new check of a corpus part is a line there,
not a test that imports the part again. `sldprt.corpus.1` prints a listed
part that the corpus does not hold as `not found <id>`, and keeps these
lines in `expected-not-found.txt` of the tests' work folder; that fails
nothing. A listed part of 30 s or more is checked by `sldprt.corpus_slow.*`,
so twice a day only. A part listed with `trace` is one whose history does
not replay yet: it is imported once, with the import's trace, and the test
prints the trace's telling lines (the regions chosen, the definitions
refused, the edges not found) and keeps
them in `<id>.traced.txt` of the work folder; that fails nothing. When the
part replays, its line becomes `replayed` (mitcad#7117).
### FreeCAD reference models and corpus

FreeCAD documents are never committed (they contain B-rep files, and
FreeCAD's examples are LGPL). Reference data is made with FreeCAD itself,
in the distro only:

- `tools/freecad-export/install-freecad.sh`: FreeCAD 0.21.2, 1.0.2 and
  1.1.4 AppImages, checksum-verified, extracted to `~/freecad/<version>/`.
- `tools/freecad-export/run_all.sh [--no-examples] [version...]` runs
  FreeCAD headless (`xvfb-run`): each script in
  `tools/freecad-export/models/` is saved as
  `~/fcstd-models/<version>/<id>.FCStd` with a dump `<id>.json`
  (`dump.py`: objects, enumerations, placements, stored shapes'
  properties, sketches as FreeCAD reads them, expression values). Model
  families: `sketch_*`, `pd_*`, `part_*`, `expr_*`. Script directives:
  `# Mitcad expects: no fallback` (since mitcad#2739 the corpus test
  holds every file to it; the line stays as the model's statement),
  `# Mitcad expects: parametric Ribbon` (objects, comma-separated, that
  `freecad.corpus` requires to come in parametric, not partial;
  mitcad#2896) and
  `# Mitcad change: Width = 60 mm` with a FreeCAD-made
  variant `<id>_changed.FCStd` (`variant()` in `_prelude.py`). FreeCAD's
  bundled examples go to `~/fcstd-examples/<version>/`. `enums.py` and
  `merge_enums.py` produce `~/fcstd-models/enums.json`, the source of
  `core/freecad/data/enums.json`.
- `MITCAD_FCSTD_CORPUS` (a `PATH`-like list): ctest `freecad.corpus`
  (`tools/cli/fcstd-corpus.cmake`) imports every file with `mitcad-cli
  import-fcstd`, compares with the dump (`--reference`) and replays
  variants (`--set`), each file in a child process of its own
  (`mitcad_run_parallel`, the options above through the environment;
  `MITCAD_CORPUS_JOBS=1` checks them in the script's process). The ctest
  `freecad.corpus_designs` (`tools/cli/fcstd-designs.cmake`) checks single
  documents, found by their content ids under those folders and their
  parent folders, against their expectations (no fallback, the volume, the
  outcomes of listed objects; of a document listed by its id alone only
  the listed objects' outcomes), each in a child process of its own too,
  the longest first.
  Neither lets an object or a history feature fall back otherwise; a file that
  does waits in the corpus folder's
  [lab queue](#the-lab-queue-files-that-fall-back) (`freecad.corpus` names
  it `<folder>/<name>`, `freecad.corpus_designs` by its content id).
  Example:
  `MITCAD_FCSTD_CORPUS=~/fcstd-models:~/fcstd-examples ctest -R freecad`.
- `MITCAD_GEOMETRY_CASES` (a folder): geometry kernel cases made of
  bodies cut from reported models, which are not committed, each in a
  folder of its own as B-rep files. `geometry/tests/test_boolean.cpp`
  reads `caliper-pad028/body.brep` and `pad.brep` (a join that lost
  volume, mitcad#964), and `test_chamfer_kernel.cpp` reads
  `chamfer-open-shell/body.brep` (a chamfer that healing made an open
  shell, mitcad#1182); skipped with a message without the variable. The
  ctest `cli.geometry_cases` (`tools/cli/geometry-cases-test.cmake`) opens
  designs of such cases with `mitcad-cli info` and checks that the
  features it lists build without a warning: in `fillet-corner-overhang/`,
  a three-fillet corner (`fillet-corner.mitcad` Fillet3, 0.057 mm on R3)
  and a rim rounding built as a ring (`fillet-corner-ring.mitcad` Fillet4),
  mitcad#1327; skipped without them.
- `MITCAD_OCCT_TEST_DATA` (folders separated by `:`): OCCT's published
  test data (its `data/` folders: `step/`, `brep/`, …), never committed.
  `geometry/tests/test_geometry_check_imported.cpp` (ctest
  `geometry.geometry_check_imported`) reads a single-face surface model
  from `step/` of one of them and checks Check Geometry's findings on it
  and the gap between two placements of it (mitcad#3307); skipped with a
  message without it.
- `MITCAD_STEP_REPORTED` (a folder): STEP files of parts from issue
  reports, never committed, named after their report
  (`github-<issue>-…`). `geometry/tests/test_fillet_step_corner.cpp`
  (ctest `geometry.fillet_step_corner`) reads the first body of
  `github-130-…` and checks the fillets of its corner edge and of what is
  left of it after the floor is rounded: one clean blend face at every
  radius, without a warning (mitcad#1253, port patch 1240 of mitcad#1256);
  skipped with a message without it. A synthetic body with the same corner
  in the same test covers patch 1240 without the file.
- `MITCAD_MITCAD_REPORTED` (a folder): MitCad designs from issue reports,
  never committed, named after their report (`github-<issue>-…`).
  `geometry/tests/test_join_many_bodies.cpp` (ctest
  `geometry.join_many_bodies`) reads bodies of the base feature of
  `github-133-…` (their B-rep data from the design file): a nut inside a
  threaded carriage, which OCCT's exact union gave without a solid
  (mitcad#1273), and two back plates, one a tenth of a micrometre aside. It
  checks their unions, the plates' also by sampled points, and the plates'
  Cut and Intersect (mitcad#1278); skipped with a message without it. A
  synthetic row of blocks with a near miss runs without the file.
  `geometry/tests/test_join_holds_inputs.cpp` (ctest
  `geometry.join_holds_inputs`) needs no file: it checks on synthetic
  bodies that a union holds every body, and which bodies lie inside
  others, a bare rod in a finned one too (mitcad#2053).
  A synthetic filleted block, a synthetic bent tube and a Y of two bent
  tubes with a free-form fillet at the crotch in `geometry.drawing` check
  that no line runs along a tangent edge or a seam with Tangent Edges off,
  seen or hidden, exact and polygonal, thin ones with it on, every other
  edge still drawn whole; `test_geometry_surfaces drawing --tangent-edges
  <file.brep>` runs the same checks on a body's file by hand (mitcad#1438,
  mitcad#2447, mitcad#2510). That Y with its shell is drawn there in one
  isometric view, where the polygonal algorithm pushed a point of a tangent
  edge aside next to the inner crotch face's tip (mitcad#7031); with Tangent
  Edges on, every line of a tangent edge lies within 0.02 mm of the edges
  there and in a second view (port patch 7426).
  ctest `cli.thread_fit_reported` (`tools/cli/thread-fit-reported-test.cmake`)
  finds a design by its content id in the folder's project subsets (the
  folder may hold them in subfolders, each with its `.mitcad/` store),
  runs Auto Fix on its thread on a bore too small for it and checks that
  it is refused as the design is (a chamfer on the step between the bore
  and the thread's crest would fail) and, with that chamfer suppressed,
  that the bore's radius dimension `72/2` becomes `73.835/2`, the wall
  dimension stays 3 mm and no feature newly fails (mitcad#1632); skipped
  with a message without it. The mock kernel's model tests
  (`thread_autofix_tests`) cover the same case without the file.
  ctest `cli.placements_reported` (`tools/cli/placements-reported-test.cmake`)
  finds two archives in `github-253/` by their content ids, unpacks each
  into the build folder and opens the jointed mechanism in it by its
  content id (the second one's linked parts, which the archive renamed
  with `_` for `#`, copied back to the names its links give): the first
  opens with nothing to straighten, the second, which older builds' drift
  had made unopenable, with six placements straightened and a warning
  each; saved, each opens again without a placement to straighten
  (mitcad#1664); skipped with a message without them. The mock kernel's
  model tests (`occurrence_placement_tests`, the many-drags test in
  `joint_solver_tests`) cover the same without the files.
  ctest `cli.assembly_context_reported`
  (`tools/cli/assembly-context-reported-test.cmake`) finds the archive in
  `github-253/` by its content id, unpacks it into the build folder and
  runs `assembly_context_reported.json` on the jointed mechanism in it:
  the two links' joints on their hole edges resolve, and the link bodies
  keep the volume and faces of their own design files through two drags of
  the primary lever, since the other links' and rods' automatic cuts leave
  alone what moves against them through joints (mitcad#1667); skipped with
  a message without it. The mock kernel's model tests
  (`joint_motion_cut_tests`, `inserted_cut_scope_tests`) cover the rule and
  inserted cuts without the file.
  ctest `cli.extend_slanted_plane_reported`
  (`tools/cli/extend-slanted-plane-reported-test.cmake`) finds the archive
  in `github-462/` by its content id, unpacks it into the build folder and
  runs `extend_slanted_plane_reported.json` on the design in it: its
  planar surface body's slanted edge extended by 26 is one face of four
  edges, its two long edges continued as one straight edge each and its
  new end edge parallel to the picked one (mitcad#2056); skipped with a
  message without it. `geometry.surface_modelling` covers the same
  outlines on synthetic faces without the file.
  ctest `cli.extend_rounded_rim_reported`
  (`tools/cli/extend-rounded-rim-reported-test.py`) finds the archive in
  `github-689/` by its content id, unpacks the design in it (a thin cover
  whose top, rounds, corners and walls drafted 15 degrees are offset 5 mm
  outwards into one surface body by OffsetSurface1) into the build folder,
  and extends that body Natural 5 mm with `mitcad-cli run` (the preview,
  then the command committed), at the end of OffsetSurface1: the whole
  rounded rim (Whole Opening on), one curved corner edge alone and one
  straight side alone. Read through `mitcad-cli mcp --read-only`, each is
  one surface body of the same faces whose area grows by its strips along
  the walls' rulings; the whole rim's eight free edges lie on the new level
  (the strips joined), and with one edge alone the other seven stay where
  they were (mitcad#2525); skipped with a message without it.
  `geometry.surface_modelling` covers rims trimmed inside their surfaces
  on synthetic faces, with OCCT's checker, without the file.
  ctest `cli.replace_face_tilted_round_reported`
  (`tools/cli/replace-face-tilted-round-reported-test.cmake`) finds the
  archive in `github-643/` by its content id, unpacks it into the build
  folder and runs `replace_face_tilted_round_reported.json` on the design
  in it: the round tops of two cylinders standing in a shelled box are
  replaced by the plane of a slanted surface strip, each new top the
  ellipse on that plane and the cylinder's highest point on it
  (mitcad#2382); skipped with a message without it.
  `geometry.suite.faceops` (`test_replace_tilted_round_top`) covers a pin's
  round top onto planes above, across and below it without the file.
  ctest `cli.replace_face_shell_rim_reported`
  (`tools/cli/replace-face-shell-rim-reported-test.cmake`) finds the
  archive in `github-717/` by its content id, unpacks it into the build
  folder and runs `replace_face_shell_rim_reported.json` and
  `replace_face_shell_rim_lifted_reported.json` on the design in it: a
  shelled cup's inner ceiling onto its rim 3 mm below, and the rim onto
  the ceiling, each previewed and built with the tangent chain, the wall
  between them gone and the two joined at the target's level
  (mitcad#2541); skipped with a message without it. When a script fails,
  the design's face and edge names (`mitcad-cli info --names`) are
  written to `names.txt` in that build folder, for a pick the design
  does not have.
  `geometry.suite.faceops` (`test_replace_past_a_wall`) covers a recess's
  ceiling and a block's rim, and a pocket's floor, without the file.
  ctest `cli.draft_neutral_plane_reported`
  (`tools/cli/draft-neutral-plane-reported-test.cmake`) finds the archive
  in `github-622/` by its content id, unpacks it into the build folder and
  runs `draft_neutral_plane_reported.json` on the design in it: with its
  Draft about an offset plane, as saved, every feature computes and the
  sketch on the drafted slot floor lies on it; the sketch follows the
  floor when the fixed plane goes back to the XZ plane and to the offset
  plane again, and Redefine Sketch Plane takes the drafted floor
  (mitcad#2408); skipped with a message without it. `core.bridge`
  (`test_sketch_on_a_drafted_face_follows_the_draft`) and
  `geometry.suite.faceops` (`test_draft_about_a_moved_plane`) cover the
  same on synthetic bodies without the file (mitcad#2351).
  ctest `core.bridge` (`core/tests/test_bridge.cpp`,
  `test_reported_screw_joint_keeps_earlier_joint`; alone:
  `test_core_bridge bridge screw-joint-530`) opens the design in `github-530/`
  (found by its size and its occurrences) and previews, then adds, a
  Rigid joint from an unjoined screw's mount frame to holes of the sled
  an earlier rigid joint holds a board on: the sled stays in the box,
  the board on the sled (to 1e-6 mm), and Joint1, Joint2 and the new
  joint hold at the marker (mitcad#2221); on a failure it prints the
  two earlier joints' frames before and after and the preview's
  `placements`. Skipped with a message without it. The mock kernel's
  `earlier_joint_kept` tests (`core/model-tests/joints`) cover the rule
  without the file.
  ctest `cli.turn_fillet_reported`
  (`tools/cli/turn-fillet-reported-test.py`) finds the archive in
  `github-668/` by its content id, unpacks the design in it into the
  build folder and opens it through `mitcad-cli mcp --read-only`: Setup
  1's turning profile has the shaft's R15 shoulder fillet as an arc on the
  CAD fillet (the body's torus face), concave; Turn Roughing 1 rounds it
  clockwise 14.2 about its centre (the 0.8 nose radius off it, moved by
  the stock to leave); the program writes that arc as
  `G2 X126.059 Z-439.701 I14.2 K0.`; and the simulated stock follows the
  fillet with the stock to leave within 0.03 mm (mitcad#2420); skipped with a message without it. The `turning` tests of
  `mitcad-model` (`split_profile`, an outside and a bore fillet, and a
  fillet roughed, finished, posted and simulated) cover it without the
  file.
  ctest `cli.turn_outline_chain_reported`
  (`tools/cli/turn-outline-chain-reported-test.py`) finds the archive in
  `github-704/` by its content id, unpacks the design in it (a revolved
  spear whose section samples a spline into pieces shorter than the CAM
  outlines' 0.001 mm join tolerance) into the build folder and opens it
  through `mitcad-cli mcp --read-only` (its lathe names a controller of
  the reporter's own build, which MitCad keeps and does not post for):
  Setup 1's turning profile, about
  its saved spindle axis, runs from the tip at work Z 0 to the base at
  Z -255 in one chain, and Turn Roughing 1's feed moves cover that whole
  span (mitcad#2531; with the first end found within the tolerance, before
  mitcad#2499, the profile ran only from Z -212.8 to -255); skipped with a
  message without it. The outline tests of `mitcad-model`
  (`core/model-cam/src/cam/outline.rs`, pieces shorter than the tolerance in
  reversed and shuffled order) cover the rule without the file.
  ctest `cli.cam_reported` (`tools/cli/cam-reported-test.py`) finds the
  archives in `github-745/` and `github-749/` by their content ids,
  unpacks the designs (and the second one's program of setup D) into the
  build folder and opens them through `mitcad-cli mcp`, editing them in
  memory only (mitcad#2592). The engraving design: a Contour on the line
  whose outline is the sketch text itself is refused with Explode Text
  named and adds nothing; after Explode Text a Contour on the line along
  every curve it made with the design's engraving cutter generates, one
  plunge per closed outline of the letters, its cut inside the box of the
  curves' control points and reaching their ends (mitcad#2588). The bull
  nose pocket (34 mm round, 3 mm deep): setup A (a flat end mill, the
  default stepover) and D (a flat end mill, 5.5 mm) keep their loops, D's
  moves line for line the reporter's program; B (a bull nose whose corner
  radius is its radius) is refused like a ball end mill and C (a bull nose
  with a 1 mm corner radius, 5.5 mm) for a stepover wider than the flat of
  its end; C with 4 mm generates, and the simulated floor of A, C and D
  stands nowhere within 15.5 mm of the middle more than 5 µm above the
  floor (mitcad#2591). Each design is skipped with a line without its
  archive, the test without both. The `core/cam` pocket tests and the
  `text_outline_2588_tests` of `core/model-tests/cam` cover the rules
  without the files.
  ctest `cli.profile_boundary_reported` (`tools/cli/profile-boundary-reported-test.py`)
  finds the archive in
  `github-712/` by its content id and copies the design in it (a plate
  with four bosses of 12 mm diameter; Sketch3 on its top face holds the
  face's automatic outline with the bosses' circles and the outline
  offset 2 mm inwards) into the build folder, once for each case, and
  works on the copies through `mitcad-cli mcp`, the Extrudes previewed and
  committed by `mitcad-cli run` (mitcad#2596): the four circles chosen with
  `sketch.set_profile_boundary`, the inset has four holes and each circle
  is a profile of its own (picked by a point, as a click does), and the
  inset's Extrude leaves the four footprints clear, a hole on each boss's
  axis; saved and opened again the choice holds, and d10 (the bosses'
  diameter) and d9 (the right pair's place) take the holes with them; two
  circles chosen leave two footprints clear; with the Offset's curves
  removed the face-bounded area is one profile with the same key and area
  before and after the choice; without a choice the inset's Extrude keeps
  its whole area, and Extrude1's and Extrude2's profiles theirs; skipped
  with a message without it. The model's tests
  (`core/sketch/src/boundary_2551_tests.rs`,
  `core/model-tests/sketch-refs/src/profile_boundary_2551_tests.rs`) cover
  it without the file.
  `app.ui-windows-wood-grain-reported` finds the archive in
  `github-663/` by its content id, unpacks it into its work folder and
  opens the design in it (two Pine plates joined along their long
  sides): each body is drawn with a grain offset of its own; seen from
  below, the stripes' direction differs across the joint clearly more
  than within a plate, in the shaded view, after a redraw and in the
  rendered view; after a move of one plate, a save and a reopen each
  body keeps its offset (mitcad#2624); skipped with a message without
  it. `tools/ui-wood-textures-test.sh` and the grain tests of
  `mitcad-model-base` and `app.unit` cover the offsets without the file.
  `core/tests/board-layers-reported-test.cmake` (ctest
  `core.board_layers.reported`) finds the archive in `github-940/` by its
  content id, unpacks it into its work folder and inserts the circuit
  board in it, found by its own id, with all holes and the copper
  (`test_core_bridge board_layers reported`): the board's 89 components
  (its four logos, only artwork on the solder mask, make none: mitcad#3192)
  and 88 holes come in, no layer is left out, and both copper bodies hold
  their ground pours (zone fills whose holes are joined to their outlines
  by cuts of no width) with the clearances in them (mitcad#3009); skipped
  with a message without it. The reader's tests (`core.pcb`) cover the
  cuts without the file.
- `MITCAD_LIBRARY_PACKAGES` (a folder): packages of component libraries,
  one library a subfolder with its `mitcad-library.json`, never committed;
  without the variable the folder `library-packages` under
  `MITCAD_MITCAD_REPORTED`. Skipped with a message without the folder.

### SolidCraft designs

SolidCraft designs are never committed except the import's own test
designs, written by hand (`core/solidcraft/tests/designs`, with their
expected values worked out from SolidCraft's definitions; SolidCraft is
not built or run for them). `MITCAD_SOLIDCRAFT_CORPUS` (a `PATH`-like
list of folders) points at real ones: ctest `solidcraft.corpus`
(`tools/cli/solidcraft-corpus.cmake`) imports every `.sc` and `.solidcraft` with
`mitcad-cli import-solidcraft` and checks one with `<name>.expected.json`
next to it (SolidCraft's `solidcraft-cli eval` of it) against it; a folder's
`known.txt` (file name, a tab, the reason) lists files allowed to fail
their check. Skipped without the variable.

### Designs of earlier versions

`MITCAD_DESIGN_CORPUS` (a `PATH`-like list) names folders of MitCad
projects saved by earlier versions (each design with its project's
`.mitcad/brep` store), never committed. ctest `designs.corpus`
(`tools/cli/designs-corpus.cmake`) opens every `.mitcad` with `mitcad-cli
info` and fails when any feature of one fails (mitcad#1613): a sketch
such as a linked projection whose source changed shape since (mitcad#249),
or a feature an earlier version built, such as a chamfer refused since. A
feature that legitimately fails (the design was saved with it failing) is
listed in a `known.txt` in the design's project folder or any folder of
the corpus: a line per feature with three tab-separated columns, the
design's path relative to the `known.txt`'s folder (forward slashes), the
feature's uid and the reason (`#` starts a comment). The test counts such
a feature as known, and reports a listed feature that builds again so
that its line is removed. Skipped without the corpus.

The reported designs under `MITCAD_MITCAD_REPORTED` are opened for the names
their features hold (W-768): `cli.saved_names_reported.<n>`
(`tools/cli/saved-names-reported-test.py`, sixteen parts divided by the reports'
folders and one for each design of its `ALONE`, which take long) evaluates each
one that names a face, an edge or a vertex after a feature that joins, and fails
for a name that is lost or fits two places. It prints the report's folder, the
design's content id, the feature, the name, what lies between the same faces now
and after which features those faces became others, never a name somebody gave. The
script knows such a name by the words of its error (`LOST`), both those of
`core.model` and the kernel's own ("the name means 2 edges; add #k to name one"),
and counts the names found again after a join by the words of the feature's notice
(`AGAIN`): who changes these words changes them there too. A
name lost for a reason of its own has a line in the script's `KNOWN`, a design too
slow for any part one in its `SLOW` with the test that opens it. A feature in
error for another reason, and a name of one, are said but not judged; B-rep data
that did not come with a report is the most frequent. Each such reason is printed
once for a design, with how many more of its features say the same. The script has no
time limit of its own, since a full machine would decide it (W-814): the ctest's
`TIMEOUT` stops a part, of which the test runner leaves the wait for a processor
out (`tools/testrun/README.md`, "A time limit under load"), and the output names
the designs still open with how far they are.

### 3MF print settings corpus

Real slicer projects are never committed. `MITCAD_3MF_CORPUS` (a
`PATH`-like list of folders) points at them; each folder's `index.tsv`
lists its projects (a header row naming the columns, then a row per
project; projects named by their content id). The ctest `3mf.corpus`
(`core/model-tests/print/src/print_files_corpus.rs`, a test ignored in
`core.model.print` and run with `--ignored`) imports each project's print
settings into a
fresh design as Import from Slicer... does (`import_print_profile`),
checks the row's columns where it gives them: `bytes`, `dialect`,
`printers`, `processes` and `materials` (how many came in), `printer`
and `process` (their names) and `problems` (the values not read as the
import's summary lists them, separated by ` | `; empty or `none` for
none), then exports a body of each material in the same dialect and
reads the export back: every value read into MitCad's keys must come
back alike (numbers within 1e-6). Each project's meshes are imported
too, as File › Import imports a 3MF file (mitcad#2156, `import_file`):
mesh bodies must come in, and when the package has a slicer's settings
file, none named `Object <id>` (the names are the settings file's). Other
columns are notes. Skipped without the variable. Example:
`MITCAD_3MF_CORPUS=~/3mf-corpus ctest --preset dev -R 3mf.corpus`.

### USDZ files

USDZ export (mitcad#123, [reference/import-export.md](../core/model-api/src/reference/import-export.md#usdz))
writes the binary USD layer with MitCad's own code; the tests read it back
with `mitcad-usdz`'s reader (the package's 64-byte alignment, the layer's
header and metadata, prims, points, indices, normals, materials, subsets,
texture coordinates and transforms). The format was checked once with
OpenUSD's own validators when the export was written (mitcad#123); no USD
library is needed to build or test.

Animated USDZ (mitcad#1597,
[reference/import-export.md](../core/model-api/src/reference/import-export.md#animated-usdz)) is read
back the same way (the time samples and the layer's time code range and
rate). OpenUSD's own reading of the samples is a manual check, run in an
isolated environment (the Linux distro or a VM, never the host) when the
writer's time samples change, with OpenUSD's Python package (`usd-core`,
in a virtual environment):

```
python3 -m venv ~/usd-check && ~/usd-check/bin/pip install usd-core
MITCAD_USDZ_ANIMATED_SAMPLE=$HOME/animated.usdz \
  cargo test --manifest-path core/Cargo.toml -p mitcad-usdz animated_sample_for_validators -- --ignored
~/usd-check/bin/python tools/usdz-check/check-animation.py \
  ~/animated.usdz tools/usdz-check/animated-sample.json
# The CLI's two-box design with OCCT (ctest cli.export_usdz_animation):
~/usd-check/bin/python tools/usdz-check/check-animation.py \
  build/dev/tools/cli/usdz-animation/two_boxes.usdz tools/usdz-check/two-boxes.json
```

The script opens the package with OpenUSD, checks the stage's time code
range and rate, reads each listed prim's `xformOp:transform` samples
(their count and times) and its local transform at the first, middle and
last samples against the expected poses (MitCad's layout), and runs
OpenUSD's validators on it (`usdchecker`'s: the `UsdValidation`
framework, all registered validators, as `usd-core` 26 has it; the
older `UsdUtils.ComplianceChecker` where that framework is missing); it
prints `OK` or each difference and exits non-zero on any.

## Branches

The development repository has three long-lived branches, so that fixes
reach releases without waiting for large work in progress:

```
any change ──────────────────────────► dev ──► main ──► release/X.Y.Z
large work started there ─► features ─► dev (when the maintainers decide)
release fix ─────────────────────────────────► main ──► dev ──► features
```

- **dev** takes every change: fixes, improvements, chores, documentation,
  tests and new capabilities. Start a branch from `dev` and open its pull
  request against `dev`, unless its issue names another branch.
- **features** holds large work that was started there. It is merged into
  `dev` when the maintainers decide, after it passes the full check.
- **main** is the last release plus its fixes. `dev` is merged into it
  when a release starts, and the release branch `release/X.Y.Z` is cut
  from it. A fix found while a release is being built goes to `main`
  first and then flows back into `dev` and from there into `features`.

**Merging.** Resolve conflicts per hunk; never take one side of a whole
file. A generated file (`app/framework/ModelMessageTemplates.cpp`, the
`app/translations/*.ts` files) is reset to the target's version and
generated again (`cmake --build <build> --target update_translations`
writes both), not merged by hand. Stage only the files you resolved.

Releases are published as before: one snapshot commit per version tag.

## Before a commit

For development and merges into `dev`, `features` or `main` the check is
scoped and fast; an occasional miss is accepted:

1. On Linux: `tools/check-all.sh` in its default mode (add `--fresh`
   when a cached CMake value has to be found again, see
   [a fresh configure](#a-fresh-configure); not for a changed OCCT port),
   e.g. in the distro after `sync-to-wsl.sh`:
   `wsl -d mitcad-dev --cd "~/src/mitcad" -- bash -lc tools/check-all.sh`.
   It runs only the ctests, UI tests and corpus the change affects.
2. Windows or macOS only when the change touches that platform's own
   code (`app/platform/`, `Q_OS_*` branches, packaging, its scripts):
   a warning-free build and `ctest` there.
3. Commit in steps that build and pass the tests.

Before a release build, the full check: `tools/check-all.sh --full` on
Linux, a warning-free build with `ctest` in the Windows VM (with
`MITCAD_MESA_DIR`), and `tools/release-check-macos.sh` on macOS (build,
no AppKit, every ctest, the package;
[macos-shared-qt.md](macos-shared-qt.md#release-check)).

### The check script

`tools/check-all.sh [--full] [--ui-jobs N] [--ui-retry-jobs N] [--ui auto|all] [--ctest auto|all] [--ctest-jobs N] [--testrun auto|off] [--corpus auto|always|never] [--corpus-tests N] [--corpus-jobs N] [--memory SIZE|auto] [--overlap auto|off] [--fresh] [--only STEP,...] [--release-passed DIR --release-tag X.Y.Z-rcN [--all-geometry]] [--extra-slow | --only-extra-slow] [--categories LIST]`

It checks at two depths:

- **By default** (development, and before a merge to `main` on a Linux
  machine; a Windows or macOS machine checks on its own platform) the check is
  scoped to the change and fast: a test runs only when what it depends on
  differs from every run in which it passed on the machine, a few long
  ctests that seldom catch anything are left out, and a UI test depends
  only on the areas it exercises (below). Now and then a fault slips
  through to the full check; that is accepted.
- **`--full`** (or `--release`), the check before a release build, runs
  everything: every ctest (`--ctest all`, with the release builds'
  doctests and `app.appimage`), the corpus (`--corpus always`) and every
  UI test (`--ui all`), and at the end each fuzz target of the file
  readers for 60 s (`MITCAD_FUZZ_SECONDS`; rows `fuzz-seeds`,
  `fuzz-build`, `fuzz:<target>`) when cargo-fuzz and a nightly toolchain
  are installed, a skipped `fuzz` row with a note otherwise
  ([the fuzz targets](#fuzz-targets-of-the-file-readers)). Release
  builds are checked only this way.

Neither depth runs the ctests labelled `extra-slow` (mitcad#5264,
[extra slow tests](#adding-a-test-without-a-shared-list)): the plan skips
them (`check-logs/ctest-plan.tsv`, reason `extra-slow (<what the plan
would have done>)`, an indented `ctest:<name>` row `skipped`) and the
ctest step names them in one line, `== ctest: left out: extra-slow
<name> (changed); on request: --extra-slow or --only-extra-slow`.
`--extra-slow` plans them as the other ctests, `--only-extra-slow` runs
only them (and without `--only` only the configure, build and ctest
steps); either passes through to the test runner, and ctest -j without
the runner gets `-LE extra-slow` (or `-L extra-slow`). A test named in
`--only ctest:<name>` runs whatever its label.

**Test categories** (mitcad#4909): `tools/test-categories.tsv` names
where a test runs, one line per test, numbered family or beginning of
names, `<name, stem.* or beginning*> TAB <category> TAB <since> TAB
<reason>`. A test's own line counts first (for a part of a family the
family's), then the longest `<beginning>*` that fits its name (`cli.*`,
`app.unit-*`), of which `*` fits every test: that line is the default, and
it says `twice-daily`. **So a test listed nowhere runs twice a day, not in
every bundle; the bundle's tests are the list**, and a new test needs no
line: the check of the bundle that brings it runs it, as its own files
changed. A test gets a `bundle` line when it has found faults of other
branches that no test of the bundle told, and it says so in its reason. The
beginnings with `bundle` are the kinds of tests that find most a second
(`app.unit-*`, `core.*`, `repo.*`, the short `cli.*` and `geometry.*`); a
test among them that takes over 15 s gets a `twice-daily` line of its own,
and `tools/test-categories.py long` names those that have none. (A file
without a `*` line keeps every test it does not name in `bundle`.)
`bundle` tests run in every check; `twice-daily` tests run in the two
bundle checks a day that carry them (the first full bundle check of dev
after 03:00 and after 15:00), in the full and release checks and in the integration lines' checks; the full check's own tier
(`FULL_ONLY`) and `extra-slow` are unchanged. Numbered groups
(`<stem>.<number>`, two or more members) are declared once, `<stem>.*`
with `family` (numbered parts of one test: they change category only as
a whole, by a `<stem>.*` line with the category) or `distinct` (distinct
tests that share a stem). `--categories bundle` (comma-separated; not with
`--full`) leaves the other categories out of the ctest and UI plans, before
`--ctest` and `--ui` ask their mode, so `--ctest all --ui all --categories
twice-daily` runs exactly that category. The file is read from
`MITCAD_TEST_CATEGORIES_REF` (default `origin/dev`), never from the checked
tree, so that a branch cannot move its own failing test out of its own
check, or from the file `MITCAD_TEST_CATEGORIES_FILE` names (a tree
without git). A tree that changes the file does not leave out the tests of
the lines it adds or removes, whatever category either side gives them: the
check appends each such name to its copy of `origin/dev`'s file, where a
name's last line wins, and names them (`== categories: N tests of changed
lines are not left out: …`; one that passed with these sources is still
skipped). A changed comment adds none; a changed `family` or
`distinct` declaration, the default or another beginning of names than
`<stem>.*`, a part of a family, or a line that does not parse
runs every category (`== categories: every category runs: …`). Without
a file every test is in `bundle`, so a run without `bundle` in
`--categories` is refused (exit 2) rather than running nothing. A test of a
left-out category still runs when `--only` names it or when the checked
tree changes its own files against that ref: for a ctest the files its
command and `REQUIRED_FILES` name, the folder of the crate whose tests it
runs, its registration (a changed line
naming it, or its `add_test` line) and the sources its registration file
of its own adds with `target_sources` (a bundled test's
`<folder>/tests/bundled/<stem>.cmake` and its test file, resolved against
the folder of the `CMakeLists.txt` that includes it; a directory's own
`CMakeLists.txt` serves every test it holds, so its sources do not count,
mitcad#5881), for a UI test its script, `tools/ui-scripts/<name>.*` and
the files of `tools/ui-scripts` that its script names and no UI test has
the name of (a part several tests run). A part of a program that holds many
test files (`app.unit-*`, `geometry.suite.*`: the command names only the
program and the part) has no own file that these tell, so it stays in
`bundle` whatever it takes. The log names the file it read
(`== categories: bundle (tools/test-categories.tsv of origin/dev at
<sha>); …`) and counts what each plan left out (`== ctest: categories:
N tests of another category left out, M run as their own files
changed`, `== ui: categories: …`); the plan's reason is `category
<name>` (an indented `skipped` row, as any planned skip), or `category
<name>, own files changed`. The corpus group has no category. A checked
tree whose own `tools/ctest-fingerprints.py` predates the option runs every
ctest category and says so. Which bundle checks pass the option, and how a
test moves between categories, is the check machine's orchestration,
reviewed before it is committed. The weekly proposal of
`tools/test-categories.py propose` was for the file that named what leaves
the bundle; it refuses one with a default.
The UI tests' Docked runs (`ui-<name>-docked` and the tests whose name says
"docked", [Linux UI tests](#linux-ui-tests)) are in `twice-daily` by the
owner's decision of 22.12.2026, without a proposal: by the file's default,
so they need no line (`tools/ui-docked-split.py --write` adds one only where
the file would say otherwise). Until mitcad#4909's mode is `on` they run in
every check, as before.
Every row must fit a test: `repo.test-categories` is red, and names the row,
when the test of a line, group or beginning of names was renamed, split or
removed. The configure writes the names of all its ctests to
`<build>/test-names.txt` for it, with their digest in the test's environment,
so that a changed list runs it again; the UI tests are found by their
scripts. A row whose test this build leaves out (another option, platform or
tool) is printed and is no fault: the test looks in the CMake files for the
place that registers it (`tools/test-categories.py check --names LIST
--source DIR`). Checks run on Linux only, so the test also asks this for a
build without any ctest and for one whose shared UI tests
(`cmake/ui-tests/shared`) have the other platforms' names. Neither is a real
list of Windows or macOS. There configuring is enough, nothing has to be
built: after `tools\dev-env\msvc.cmd cmake --preset windows-release` or
`cmake --preset macos-release`, where Python 3 is found, `ctest --test-dir
build/<preset> -R "^repo\.test-categories$" -V` asks that platform's own list;
or `tools/test-categories.py check --file tools/test-categories.tsv --names
<its test-names.txt> --source .` does it on any machine with the same
sources (exit 0: no row is red there). With the two made-up lists a row is
red on Linux too when the CMake file that registers its test does not show the
test's name, or, for `app.ui-linux-<name>`, the word `linux`. A test split
into parts takes `<name>.*`, or `<name>*` where
the parts' names go on otherwise.

**Dropped tests**: a test that stalls or fails every bundle check can be
dropped from every check at once, without a commit. The check pipeline
keeps a list of them and names it in `MITCAD_TEST_DROP_FILE`, a line per
test, `<name> TAB <ticket N> TAB <since epoch> TAB <dev's commit at the
drop> TAB <group> TAB lead|member TAB <proven: 0 or epoch:log> TAB
<reason>` (`<name>` a ctest's name or `ui-<name>`). `tools/check-all.sh`
reads it again at each point that selects tests (its start, the ctest plan
and the crates' test build's plan, the corpus step, the UI plan), so a drop
reaches checks that are already queued or running. A dropped test does not
run, also when `--only` names it: its ctest plan row is `skip`, reason
`dropped mitcad#N` (the log's line `== ctest: dropped: …`), the ctest
step's single runner call leaves it out with `--exclude-from-file`, a file
of the dropped names (`check-logs/test-drop-<point>.names`, any number of
them), beside the corpus group's `-E`, both with a plan and without one,
the corpus step the same way (and keeps no pass while one of its tests is
dropped; it runs nothing when all are), and a UI test is a `skipped` row.
A fixture's setup is dropped with every test that needs it, on the list or
not (`… drop (…; ctest: it needs <setup>, which is dropped)`): ctest adds a
required setup to any selection, so one such test left would run the
dropped setup. So a test whose group has returned waits while its setup is
still dropped; only a forced lead (below) runs, and its setup with it. A
test that only needs a fixture is dropped alone. The tests of one ticket form a
group with one lead (a mass regression is one group). The tree "has the
fix of N" when a merge subject since dev's commit at the drop is `Merge
branch '<b>' into …` (or `remote-tracking branch 'origin/<b>'`) with `<b>`
`fix-N`, `fix-N-*`, `intake-N-*` or `intake-red-N-*`: **carried** when that
merge is on none of `origin/dev`, `origin/features` and `origin/main` (the
bundle carries the fix), **published** otherwise. An unproven lead runs
forced (as if named in `--only`, whatever its fingerprint or category, in an
`--only` run too unless that names only `configure` and `build`) where the
fix is carried, and where it is published when `--only` names the lead
itself (`ctest:<lead>`, `ui-<lead>`, or `corpus`): the hand route to its
proof. Each forced lead prints `== test drop: <lead> ran: ok|FAIL|not run
(mitcad#N, carried|published, <branch> <commit>)`, read from its step's own
log (so a ctest under 10 s counts too); only `ok` proves it, and the
pipeline then marks the lead proven. The other tests of the group stay
dropped until then and return in trees that have the fix. Each decision is
a log line `== test drop: <name> drop|force|run (mitcad#N, lead|member,
group <g>, since …; <point>: <why>)` and a line of
`check-logs/test-drop.tsv`. Without the variable nothing is dropped (the
release, the idle dev check); `--no-test-drop` drops nothing and says so.
Merges of an `rc-fix-*` branch or of an intake without the ticket's number
do not count as the fix.

| Step | |
|---|---|
| configure, build | Compiler warnings fail the check (an incremental build only shows those of what it compiled). Beside the build step the crates' test build starts (`--overlap auto`, below; row `cargo-tests (beside the build)`, its time only, and below it the build's own row `cargo-tests build: peak …, working set …` with its time and memory, mitcad#3010), and with the cluster's test queue the ctest step too, whose crates' tests run on the nodes while the C++ build runs (mitcad#2964, below). |
| fmt, clippy, deps | Beside the ctest step (`--overlap auto`, below). clippy's target dir is `build/dev/clippy`, kept across syncs, or, where `build/dev/cargo` links into a persistent cargo folder (`MITCAD_CARGO_TARGET_DIR`, as in the release builds, whose build folder starts fresh), `clippy/` beside it there, so that a release does not check every crate from nothing. One run tells the lints of all crates: `tools/clippy-all.py` lets cargo go on after a lint, prints each as `error: <text>` with its ` --> <file>:<line>:<column>` below it, and fails afterwards when there was one in a crate of the workspace, as `-D warnings` does; cargo's own progress comes through it too, so that every line in the log is whole (tested by `repo.check-clippy-all`). |
| guide | The user guide's table of contents in its start `docs/user-guide.md` against the `##` and `###` headings of its chapter files `docs/user-guide/*.md` (`tools/check-guide-contents.py`, mitcad#1032, mitcad#5699): its self-test, then the guide; a table that differs, a heading in the start or a chapter file that does not begin with its `##` heading fails the step, which prints the expected table. After a heading changes or a chapter file is added, `tools/check-guide-contents.py --write` writes the table. Each guide file's size (under 500,000 bytes, so that GitHub shows it; `tools/user-guide/check-guide-size.py`, mitcad#5699) is the ctest `repo.guide-size`, and the self-test of `tools/user-guide/split-guide.py`, which splits a one-file guide into the chapter files, the ctest `repo.guide-split-self-test`. Beside the ctest step with fmt, clippy and deps. |
| root-compile | On a host whose GCC is newer than the Linux release's [build root](#linux-on-a-newer-host)'s, the C and C++ files the change touches compiled with the root's GCC, `-fsyntax-only` (`tools/check-root-compile.py`, mitcad#1551), so that code the host's compiler accepts and the release's refuses fails here rather than in the release (0.53.0-rc1 and 0.54.0-rc1 failed on an OCCT handle of a derived class copy-initialized or returned as a handle of its base, which GCC 15 accepts and GCC 13 refuses). The files: those that differ from the merge base with the nearest of `origin/dev`, `origin/features` and `origin/main` (committed or not) and have compile commands, and for a changed header the sources whose dependencies name it (`ninja -t deps`): all of them in a check by hand, and with `--categories bundle` only so many that each changed header is compiled once (`--header-users one`: a bundle changes some header nearly every file includes, and in 31 of the 33 checks the row failed in its first month the file was one the change itself touched); with `--full`, and in the check machine's checks of every test category (`MITCAD_PIPELINE_PHASE` named, no `--categories`: they tell what the bundles before them left out, which is on the target branch by then), every source file of `geometry/`, `core/cpp/` and `app/`. With them OCCT's own files that changed port patches touch (`tools/root_compile_port.py`, mitcad#7334), which the port's build compiles with the host's compiler only: for each patch of `third_party/vcpkg-ports/opencascade` that is new, changed or taken away, the sources it changes and the sources that include a header it changes, as far as the port's build compiles them; the files of every patch with `--full` and in those checks of every test category, when OCCT's version changes and when this check itself changes; none when no port patch changed. They are OCCT's archive from vcpkg's downloads with the whole patch chain applied, laid out in `<build>/root-compile/` (the archive is unpacked once) as the port's build has them: one whole patched tree, `port/src`, where each source is compiled at its place, so that a changed header wins for an unchanged source beside it and relative includes are found, and `port/include`, whose headers include those of the tree (mitcad#7617, mitcad#7682). They compile with the definitions of the installed OCCT; an error in them fails the row, a warning does not. The log names each such patch with its files (`+`: compiled itself) and, for a refused file, the patches that change it. Without the archive in the downloads the row fails and says so. When OCCT's files were compiled and all is well, the check then runs its own test with the root's GCC (`tools/test_check_root_compile.py BuildRootGcc`): a small port with a patch that copy-initializes such a handle must fail, and one whose unpatched sources use what a patch adds to a header must pass. The ctest `repo.root-compile-port` checks the choice of files, with a stand-in compiler, and that a file finds the includes the port's build finds, with the host's. The compilers run on this machine at the lowest priority (nice 19), at most its threads divided by the checks that may test at once (`MITCAD_TEST_SLOTS`, 2 unless set) of them, and fewer when `CMAKE_BUILD_PARALLEL_LEVEL` is less: that variable counts a distributed build's compilers too, and two checks with 32 each on 32 threads kept the test queue from answering (mitcad#7560); `--jobs N` sets the number by hand. Each runs in the root (`build-root.sh run`) with the dev build's `compile_commands.json` flags, so the tree, its generated headers and the build's packages are the same and only the compiler and its system headers are the root's; include folders outside `/usr`, `/etc` and `/var` (a Qt installation, the render prefix) are bound in at their real paths. An error or a warning fails the row (the release's build fails on warnings too) and its log, `check-logs/root-compile.log`, shows the compiler's output per file. The root is `MITCAD_LINUX_BUILD_ROOT`, the variable the release reads: export it in the login profile of a machine that has a root. The row is `skipped`, with the reason as its line, without that variable or root, when the build's compiler is not GCC or not newer than the root's (inside the root itself, as in the release's own check), or without `bwrap`. Beside the ctest step with fmt, clippy, deps and guide. `tools/check-root-compile.py --list` names the files without compiling; `--base REF` measures the change from another ref. |
| ctest | The tests whose sources changed (below), without the corpus group, through the test runner (below); `cli.perf_*` run serially. `core.cargo_build` and `core.cargo_build_release` find their build done beside the build step, or wait for the rest of it (below); a failure of that build shows in this row as before. The Linux UI ctests (`app.ui-linux-*`, each on a hidden X server of its own) run beside the others, within the runner's UI entries at once (mitcad#832). The geometry suite runs as one ctest per part (`geometry.suite.<part>`). |
| corpus | `f3d.corpus*`, `f3d.models_loft`, `freecad.corpus*`, `ipt.corpus`, `iam.corpus*`, `ifc.corpus`, `solidcraft.corpus`, several at once (`--corpus-tests`), each importing several files at once (`--corpus-jobs`, `MITCAD_CORPUS_JOBS`). By default the test runner gives each corpus test its files at once from its profile (`mitcad-testrun --corpus-children`, mitcad#832; [tools/testrun/README.md](../tools/testrun/README.md#corpus-tests)): every run records each file's time and peak, and the next starts the longest files first and shares the machine's cores and the run's memory budget among the corpus tests by their work, a long test more children and a short one fewer, each child's memory limit twice its test's largest file's peak, never below `MITCAD_CORPUS_MEMORY` (1536M). A test without that history yet, every test with `--corpus-jobs`, and ctest -j without the runner take the fixed plan: all their children together fit the run's memory limit less 1G at `MITCAD_CORPUS_MEMORY` each, and the cores of a test slot; about the square root of that many tests run at once (12G, 32 cores and three slots: two tests, three files each). Each child runs within 300 s (`MITCAD_CORPUS_TIMEOUT`); `f3d.corpus_designs` checks its designs one after another in one process since 0.32.0 (at once, under the full check's load in the Linux release's build root, an item ran out of its item time), and a debug build's imports try an item from its own start, the route tried first, three times as long (`--own-start-time-scale`, mitcad#847); the runner then plans it by its own history, not by children (mitcad#872). With the budget from the free memory (`--memory auto` on bare metal, below) a child beside others starts only while the memory available exceeds the reserve by the child's file's last peak (`MITCAD_CORPUS_RESERVE`). The corpus step runs beside the UI tests (`--overlap auto`). Every corpus test is a row of the table. `auto` runs them only when `CORPUS_SOURCES` or the corpus files differ from every passing run on the machine (`~/.cache/mitcad/corpus-passed`). `CORPUS_SOURCES`: the readers and the import, the bridges' kernel and import crates (`core/ffi-kernel/src`, `core/ffi-imports/src`, `core/cpp`; not `core/ffi`), the geometry, `mitcad-cli`'s imports (`tools/cli/import.cpp`, not `main.cpp`), the build files, the OCCT port, and the resolved dependencies of the import's crates (`cargo tree` of `CORPUS_CRATES`, instead of `Cargo.toml` and `Cargo.lock`, so a crate added for something else does not count). Every input of a corpus test counts (mitcad#5134): every script that registers or runs one and every repository file it reads (the reference models' scripts under `tools/freecad-export/models`, the time scale of `tools/test-bundle/test_time_scale.hpp` and `cmake/TestTimeScale.cmake`) is in `CORPUS_SOURCES`, and every folder of designs one reads is in `corpus_folders`, which the script's comment lists test by test: the folders of `MITCAD_F3D_CORPUS` (else `~/f3d-corpus`), `MITCAD_F3D_BACKUP` and the `*-reported` folders beside them, `MITCAD_F3D_MODELS` (else `~/f3d-models`), `MITCAD_F3D_DESIGN_REF`, `MITCAD_FCSTD_CORPUS` (and the FreeCAD documents under each folder's parent, where `freecad.corpus_designs` looks), `MITCAD_IPT_CORPUS`, `MITCAD_IAM_CORPUS`, `MITCAD_IFC_CORPUS` and `MITCAD_SOLIDCRAFT_CORPUS`, each once. Changes in `core/model` alone don't trigger it: use `--corpus always` when they may affect imports. |
| `ui-<name>` | The `tools/ui-*-test.sh` whose sources changed (below), `--ui-jobs` at a time (below), longest first, 30 min limit each (`UI_TIMEOUT`), or the smaller limit of a test's own header line `# check-all time limit: SECONDS` (mitcad#4802: from its known-good time, a quarter more and 60 s, times the time scale; on a cluster node the time in which the test waited for a processor does not count, up to three times the limit by the clock, W-540; a test stopped by it names the limit and its last `---` part); with the test runner `MITCAD_UI_JOBS` (the machine's cap, which contention failures never lower, mitcad#2124), and each test's learnt room (`mitcad-testrun --ui-rooms`: the most other UI tests it may have beside it after it failed beside more and passed with fewer) is kept: such a test waits until few enough run, while the others go on (mitcad#872). The tests' waits for a log line (`ui_expect_log`, `ui_expect_new`) do not count the time the application computes (a job logged `Computing ... started` and not its end), up to 60 s more, so that a preview that takes longer under load is not a failure. `ui-compute` runs alone at the end (flaky under load), after the corpus step that ran beside the others. With cluster nodes the UI tests run beside the ctest step (below). A test that fails among the others without crashing runs once more after them (and after `ui-compute`), with fewer UI tests beside it: the retries run `--ui-retry-jobs` at once (`MITCAD_UI_RETRY_JOBS`, else 3; 1 runs them one at a time as before mitcad#2177), longest first, each with fewer other UI tests beside it than its failure had (alone when that had none) and within its room, so that a pass still tells the test runner the failure came from the load; a pass shows as `ok-again` and counts, so load flakiness stays visible without failing the check; a second failure, or a crash, fails it (mitcad#657). The step's log names the round (`== UI tests failed among the others, again, 3 at once, ...`). The command walk runs in parts (`ui-command-walk-<part>`, mitcad#4802), which hand their translation lookups over (with `MITCAD_UI_LOG_DIR`, which check-all gives every UI test); once every part has passed, check-all refreshes the lookup list from all of them, and a list it wrote does not fail the step: the row `translation-lookups list` says `written` (it passes) and the step's log names the new lookups, the list to be committed with the change (mitcad#3036, docs/translations.md, "The lookup check"). A test whose header has the line `# check-all here only: <why>` runs only on the check's own machine, never on a cluster node, in the test queue too (mitcad#5171); one with the line `# check-all alone: <why>` runs with nothing beside it on its host, for a test whose pass depends on frame rates, on times compared with each other or on a limit of about a second or less (W-141; its Docked twin has the mark too); a test that exits 77 could not run (its last `skipped: …` line says why), nor could one that exits 0 after a line `skipped: …`, `SKIP: …`, `PASS: … (skipped)` or `PASS: … (not run here)`, which counts as 77, and its row says `skipped`, which passes and keeps no pass, so it runs again next time. |

ctests by what changed (`--ctest auto`, the default; mitcad#134): each
ctest has a fingerprint of what it depends on, and is skipped (an
indented `ctest:<name>` row, `skipped`) when it passed with that
fingerprint on the machine before (`~/.cache/mitcad/ctest-passed/<name>`,
shared by the checkouts). `tools/ctest-fingerprints.py` finds the
dependencies from the build itself, not from a list kept by hand: ctest's
own listing (`--show-only=json-v1`), CMake's file API (check-all asks for
it before configuring; the targets, their folders, sources and
dependencies) and `cargo metadata` (the crates' dependencies). A test's
fingerprint covers:

- its registration (command, properties), without the checkout's paths,
  so that the checkouts share the passes;
- the files its command names: a cli test's JSON script or design, a
  `cmake -P` script, a Python or shell script and the files beside it;
- the files and folders it declares it reads with ctest's `REQUIRED_FILES`
  property, for a test that reads more than its command names
  (mitcad#4815): `repo.translations` names `app/translations/languages.txt`
  and reads every catalogue beside it, so it declares `app/translations`
  and a change of a `.ts` file alone runs it; `repo.model-messages`, whose
  command names only the checkout's root, declares `core/` and the two
  generated template lists. A test that reads a folder its command does not
  name declares it in its registration (`set_tests_properties(... PROPERTIES
  REQUIRED_FILES ...)`, absolute paths); `repo.ctest-fingerprints` tests the
  rule. A crate's test that opens a file outside `core/` at run time
  (through `CARGO_MANIFEST_DIR`) names it after `READS` in its
  `mitcad_cargo_test` (`core/CMakeLists.txt`, paths from the repository's
  root, `<folder>/*.md` for Markdown documents), which sets the property;
  the light check `crate-reads` finds one that is missing (mitcad#6474);
- each program its command runs or names (the test executable,
  `mitcad-cli` as `-DCLI=...`): the CMake targets it is built from,
  through their dependencies. For each target its folder (less the
  folders of other CMake directories and of Rust crates, and less the
  files tests name, so that a cli test's JSON counts only for that test),
  its listed sources, and for a crate Corrosion builds (`mitcad_ffi`,
  `mitcad-release`) that crate's Rust closure. The bridge (`mitcad_bridge`)
  counts with the Rust closure of `mitcad_ffi` (`RUST_LINKED`): with mold
  it links the Rust library by its file (`MITCAD_RUST_LINK_ONLY`) and no
  target depends on the cargo build, yet every program with the bridge
  (`mitcad-cli`, the application, `test_core_bridge`, ...) is built from
  those crates, so a change in `core/model` runs the cli tests
  (mitcad#4428, tested by `repo.ctest-fingerprints`). A program over the
  shared core of a Linux debug build counts with the core's libraries it
  names (`SHARED_CORE`, mitcad#2042), so a change in `core/model` still runs
  no test of the geometry alone; with them the build files
  (the top-level CMake files, `cmake/`, `triplets/`, `third_party/` with
  the OCCT port, `vcpkg.json`, `rust-toolchain.toml`), the compiler and
  the build's options;
- for a crate's tests (`core.vcs.*`, `core.model`, ...; the fixtures
  `core.cargo_build*`; the doctests; `core.fea_gpu` and `core.flow_gpu`,
  whose script runs the tests of the crates its `-DPACKAGE=` names,
  mitcad#7063) the Rust closure of the package: the
  workspace crates it depends on (with its dev-dependencies), the files
  they `include_str!` (so `core.mcp` follows the API reference's topic
  files), the modules they take in from outside their folder with
  `#[path = "…"]` (so `core.solidcraft` and the crates above it follow
  `third_party/solidcraft/format.rs`, mitcad#6482), the external
  crates with their versions and features, `core/Cargo.toml` and
  `rust-toolchain.toml`;
- `core.dependencies` (cargo-deny): the manifests, `Cargo.lock` and
  `deny.toml`; `repo.spdx`: every file but documents;
- the fingerprints of the fixtures it requires (`cli.export` follows
  `cli.exchange`'s), but not of the fixtures that build the crates' test
  binaries.

A test whose program none of this recognises depends on the whole tree,
as does every test when the file API's reply is missing. Markdown
documents count only through an `include_str!`. So a documentation change
runs no ctest, one in `core/vcs` the vcs tests and what links the bridge
(`cli.*`, `core.bridge`, ...), one in `geometry/` the geometry tests and
what links it, and one in a cli test's JSON only that test (and the tests
whose fixtures it sets up). `FULL_ONLY` tests (`app.appimage`,
`core.doctests_release`) run only with `--ctest all`. A test labelled
`every-check` (`LABELS every-check`, mitcad#5411) is not skipped for
having passed with its fingerprint (reason `every check`): a test that
follows an open ticket's goal by what each run prints and writes, and
passes meanwhile (no test carries the label now: it comes off once the
test asks for the goal itself); its category and the extra-slow label still leave it out. A test named in
`--only` (`--only ctest:core.model`) always runs; `--only ctest:<name>`
without `ctest` runs only the tests named. ctest still brings in the
fixtures a test needs (`core.cargo_build` before a crate's test), and
the tests run in one call of the test runner (or ctest), in parallel,
named in a file rather than one expression (mitcad#2579). `check-logs/ctest-plan.tsv`
lists each test's decision, and the log names the skipped tests by
reason (`== ctest: skipped, passed with these sources: ...`), since the
slot's next check overwrites the plan; `tools/ctest-fingerprints.py plan ...
--explain <test>` prints what a fingerprint is made of, and
`tools/check-all.sh --dry-run` lists the ctests, the corpus and the UI
tests that would run for the working tree, building and running nothing.

The release gates' geometry tests (mitcad#1822): `--full` runs every
ctest, but the Linux release gate gives it `--release-passed DIR
--release-tag X.Y.Z-rcN`, and the ctest step's test runner then skips a
`geometry*` ctest whose fingerprint is one with which it passed in an
earlier release gate on Linux (an indented `ctest:<name>` row,
`skipped`), and keeps the fingerprints of this run's passes with the
release's name. The Windows and macOS release gates do the same in their
full ctest. The fingerprint is the one above, computed by `mitcad-testrun`
itself (in Rust, the same on every platform), with the release's version
left out of the files every release changes; the passes are kept per
platform outside the build folders, and the platforms' records never mix.
`--all-geometry` runs them all; a platform without records (the first
release with fingerprints) runs them all to record them, and every
release's report lists
the skipped tests with the release in which each last passed
([tools/testrun/README.md](../tools/testrun/README.md#release-fingerprints)).
Development checks never skip by release fingerprints, and no other test
group is skipped this way.

UI tests by what changed (`--ui auto`, the default): a UI test is skipped
(a `skipped` row) when its fingerprint is one it passed with on the
machine, kept in `~/.cache/mitcad/ui-passed/<name>` and shared by the
checkouts as the corpus's are. The fingerprint is of the files' contents
(Markdown documents left out, here and in the corpus's, since no UI test
or corpus test reads them: the READMEs, `docs/`, the OCCT port's
`third_party/vcpkg-ports/README.md` and its patch tests' documents, so a
change of Markdown only selects no UI test; and an OCCT port patch counts
by the part `patch` applies, from its first `diff `, `--- ` or `Index: `
line, not by its description, mitcad#4804; `tools/check-step-order.sh`'s
`step_order_files_digest`, whose self-test checks both):

- the areas the test exercises, which it declares in its header,
  `# check-all sources: app/sketch core/solver tools/cli` (several such
  lines add up), which must exist: the parts of `app/` it drives
  (`app/sketch`, `app/commands`, `app/files`, `app/render`, ...), the
  crates and bridge files of its family (`core/vcs`, the import's crates),
  `tools/cli` when it makes its designs with `mitcad-cli`. A declared
  `tools/cli` stands for the program as the UI tests use it (mitcad#2136):
  its own files and the lines of its `CMakeLists.txt` outside the
  `if(BUILD_TESTING ...)` blocks, and the fixtures of `tools/cli/tests/`
  that UI material names (`cli/tests/<name>` anywhere in `tools/ui-*`,
  the scripts, their helpers and `tools/ui-scripts/`; a `$variable` in the
  name stands for any text, and a reference to the folder itself counts
  all of it), not the ctests' `*.cmake` and `*.py` scripts and their
  fixtures, which nearly every geometry change adds to. A declared
  `app/framework/TestDriver.cpp` (the in-process UI test driver) stands
  for the driver as the test uses it (mitcad#2173): `TestDriver.cpp` (the
  script's parser, the input, the common steps: keys, clicks, menus,
  buttons, the log, `capture`, `wait-idle`, screenshots), its shared
  helpers' `TestDriverSupport.hpp`, and the area files
  (`app/framework/TestDriver<Area>.cpp`: the model and its jobs, the
  view's shapes, pixels and camera, sketches, picks, the pointer, widgets,
  the design windows, ...) whose steps the test's material names. A
  step belongs to the file whose spec table lists it (`{"step-name", min,
  max, TestDriver::k...}`); the material is the test's script and the
  files it names, followed through them (the scripts and fixtures of
  `tools/ui-scripts/`, a `$variable` in a name standing for any text and
  a reference to the folder itself counting all of it, and the files of
  `tools/` named by their name, such as a helper library or a Python
  test), together with the test library's code the test runs; a step name
  written with a variable (`expect-view-$kind`) counts every step it can
  stand for. A new step goes into the area file of its kind with its
  spec, its name with a hyphen (a plain word such as `workspace` is in
  most scripts' text: such a step stays in `TestDriver.cpp`;
  `repo.ui-test-deps` checks it); a step a test uses then counts for it
  without a change to its declaration. `TestDriver.hpp` counts only where
  a test declares it, as before;
- the build files (`UI_BASE`: `third_party/`, the top-level CMake files
  and `cmake/`, `triplets/`, `rust-toolchain.toml`, `vcpkg.json`) and the
  build's options (`MITCAD_*` switches such as `MITCAD_COMPILER_CACHE`,
  the build type), but for two parts (mitcad#2136): the Windows and macOS
  UI tests' registrations (`cmake/ui-tests/`, which only those platforms'
  builds include) count for no Linux UI test, and the OCCT port's patches
  whose every file lies in OCCT's modelling toolkits
  (`src/ModelingData/`, `src/ModelingAlgorithms/` but for `TKMesh` and
  `TKHLR`), with their lines of the portfile, count like `geometry/`: for
  the smoke set and the tests that declare `geometry`. The port's other
  patches (the OpenGL driver, `TKernel`) and the rest of its portfile stay
  in the base;
- its script and what it uses of the test library (`UI_LIBRARY`:
  `tools/ui-test-lib.sh`, `ui-image-stats.py`, `xwd2png.py`,
  `ui-visible-text-allow.txt`; mitcad#2173): the library's top-level code
  (which every test runs), the functions the test calls, directly or
  through other functions, and the library's other files that this code
  names. A function counts when its name is a word of the test's material
  (above), of the top-level code or of a function that counts, so one
  passed by name (`ui_step "..." ui_key l`) counts too; a comment right
  above a function is the function's. A function the library would call
  through a name it builds at run time would be missed, so the library
  calls its functions by their names. `tools/ui-test-deps.py` works out
  both narrowings once per check (`check-logs/ui-test-deps.tsv`: a line
  per test with its library digest and its driver files); when it fails,
  the whole library and every file of the driver count. Its time grows
  with the tree, not with the tests times the scripts (mitcad#5181): it
  lists each folder once, reads each file's words, step prefixes and
  suffixes once, and sums up the files a test reaches once per group of
  files that name each other; `plan --reference` prints the same lines
  from the first, slow implementation, which the self-test compares with.
  All the tests' fingerprints are made in one pass by
  `tools/ui-fingerprints.py` (each folder listed and each file digested
  once), byte for byte those of the script's `ui_fingerprint`, which made
  them a test at a time and now makes only what the helper left out, or all
  of them when it fails, takes over 60 s, or differs in one of the 20 tests
  that each check makes both ways. The log says which: `== ui:
  fingerprints: N from tools/ui-fingerprints.py in S s (20 compared with
  the loop's in S s, the same), M from the loop` (`repo.ui-fingerprints`).
  Both take the files in the order of `sort -z` in the check's locale; a
  sort that takes names as equal which differ only in punctuation (uutils
  0.8 in en_US.UTF-8, as on a node) can make them differ, and then the
  loop's count;
- the main window's layout as the built application lays it out:
  `tools/ui-layout.sh` starts MitCad with the demo design on a hidden Xvfb
  display once per check (also in a dry run, with the last build) and
  takes its `Window layout:` line, the window's size and minimum size and
  where the menu bar, the toolbars, the docks, the status bar and the 3D
  view are (kept as `check-logs/ui-layout.txt`). Every UI test clicks and
  takes screenshots in that window, so a change that moves or resizes any
  of it reruns every UI test, whichever files it was in (mitcad#412: a row
  added to the sketch palette made the window 9 px taller, and
  `ui-report`, which declares only `app/report`, was skipped until main
  failed). When the layout cannot be read, no UI test is skipped and no
  pass is kept;
- for the smoke set (`UI_SMOKE`: `ui-smoke`, `ui-workflow`, `ui-command`,
  `ui-file`) also everything the application is built from (`UI_COMMON`:
  `app/`, `geometry/`, `core/`).

So a change in `app/sketch` reruns the sketch tests and the smoke set, one
in `app/MainWindow.cpp`, `geometry/` or `core/model` the smoke set and
the tests that declare it (the full check runs the rest), an OCCT patch
to its fillets or Booleans the smoke set and the tests that declare
`geometry`, and one only in `core/vcs` the tests that
declare it and the smoke set; a change anywhere that alters the window's
layout reruns them all. A test that comes to exercise another area
must declare it, else changes there skip it until the full check. The
rule for what to declare: the areas whose behaviour the test checks (the
dialogs, panels and commands it drives, the crates behind them, the tools
that make its designs); what every test shares, the window and its
layout, is covered by the layout line, so a test does not declare
`app/MainWindow.cpp` only because it runs in the window. It does declare
it when it checks what that file does: the commands' start, finish and
repeat, the model commands and their recompute, the bodies shown, the
selection, sketch mode, undo and saving (`MainWindow::writeFile`), as
nearly every test that runs a command does; likewise `app/OcctViewer.cpp`
when it picks, drags or checks what the view draws (mitcad#2173 checked
the declarations against this: 155 of the 174 Linux tests that declare
`app/MainWindow.cpp` wait for or check lines that file writes, and the
others but one drive its commands, selection or saving). A panel or page
that is longer than its dock scrolls (command panels, the docked sketch
palette) rather than raising the window's minimum size, so adding rows to
it leaves the layout, and the other tests, as they were.
`--ui all` runs every UI test; a test named in `--only` (`--only
ui-sketch`) always runs. Passes of the ctests, the UI tests and the corpus
are kept only from runs that built (the build step ran), so a run on an
older build does not count for newer sources.

Results: `build/dev/check-timings.tsv` (plus ctest tests ≥ 10 s as
`ctest:<name>`, every corpus test, and the ctests skipped), history in `build/dev/check-timings-history.tsv` (the same rows with each run's start, so a corpus test's time can be compared between runs), logs in
`build/dev/check-logs/<step>.log`. Exit 0 only if all steps pass.
`--only ui-compute` or `--only build,ctest` reruns single steps. A UI
test that fails keeps the application's whole log there too
(`ui-<name>.app.log`, `MITCAD_UI_LOG_DIR`), and a rerun of a failed UI
test first renames its logs to `ui-<name>.failed.log` and
`ui-<name>.failed.app.log`, so the failure's logs stay for a look.
This is also where a test that failed among the others and passed on
its retry (`ok-again`) keeps its first failure: `ui-<name>.failed.log`
has the failing step (the TestDriver's `FAIL line N` or the wrapper's
`FAIL:` check, above the application log's tail that the step's log
shows), `ui-<name>[.<instance>].failed.app.log` the application's
log, and `check-logs/ui-runs.tsv` both runs with how many UI tests ran
beside each, the host each ran on (`local` or a node's address), its CPU
seconds and, on a node, the seconds it waited for a processor.
`check-logs/ui-starts.tsv` has a line for each run that ended, a run on a
node that was lost too: `ui-<name>`, which run of it in this step, the
host, its start and end (epoch seconds) and its exit status, for the check
history's `ui_runs` table; the log has the UI step's phases with their
clock times, `== pipeline: phase ui-first (HH:MM:SS)`, `ui-round-done`
and, when tests ran again, `ui-again` and `ui-again-done`. Nothing in a
check decides by either (`repo.ui-step`). The next failure of the same test replaces its logs; across
runs only the step's line `FAIL ui-<name> (N s, M beside it): again
after the others` stays, in the check's own output (mitcad#2189). A
UI test that crashed runs once more under gdb (`UI_GDB=1`), its log
`ui-<name>.gdb.log` and the app's in `ui-<name>.gdb/`; the test stays
failed whatever that run gives. These reruns come after the UI rounds
(`ui_gdb_reruns`), not inside them, where each held the round: only the
first test of each crash runs again (the same first frames of its crash
report, in `check-logs/ui-failures.tsv`, without their addresses, up to
and including MitCad's own first frame, at most five), the tests with
frames before those without, at most `MITCAD_UI_GDB_RERUNS` (default 3)
in all, and the step names the others, a line for each crash. A crash
that every UI test hit at the app's end so gives one rerun, not one per
test. The `ui-<name>.gdb.log` of a crashed test that did not run again
holds why (the same crash as another test's, the cap, or "not run again
under gdb yet" when the check ended first), never an earlier check's
backtrace; a rerun stopped at its time limit says so at its log's end. A failed UI test's crash reports, which
the app writes into the test's own data folder that the test removes at
its end, are copied beside its log as `ui-<name>.crash`
(`ui-<name>.<n>.crash`; `tools/ui-test-lib.sh`'s `ui_keep_crash_reports`,
mitcad#4881). Below each failed UI test's `FAIL` or `TIMEOUT` line the
check prints its failure line, `ui-<name> (FAIL): <line>`, and each crash
report's place with its first frames (`tools/ui-failure-line.py`): the
first `TestDriver: FAIL` line, else the test's first `FAIL` line, else
why it stopped (its time limit with the part it was in, the app's crash,
no window), else the first other line naming a failure, else its exit
status with its output's last line; the graphics driver's notices that
every test's app prints at its end (`Unhandled GL error`, a window without
an EGL surface, a replaced font) are never the line. The `goal: …` lines
of a UI test (its stages' times against their goals, such as
`tools/ui-dense-dxf-test.sh`'s) are in the check's output below the result
of each of its runs, a pass and a first run that a second one made good
too (`ui_goal_lines`, mitcad#6489): the next check in the slot overwrites
the test's own log. The tests that
failed in the end have a row each in `check-logs/ui-failures.tsv` (test,
result, line, crash reports, first frames, pictures of the screen at the
failure, crashes' backtraces), which the check history reads. Those
pictures, `ui-<name>.fail-<line>.png`, and the backtraces of every
thread that gdb read from a crash's core dump, `ui-<name>.crash-<n>.txt`
(mitcad#5742), are named under the failure line. UI tests run `--ui-jobs` at once, by
default `MITCAD_UI_JOBS`, else 4 (each takes about 0.5 G without gdb),
each within its learnt room; a test that fails beside others and passes
with fewer beside it lowers only its own room, never that number
(mitcad#2124).

The ctest and corpus steps run through the test runner
([mitcad-testrun](#the-test-runner-mitcad-testrun), `--schedule`) when it
is built (`build/dev/core/mitcad-testrun`; `--testrun off` or
`MITCAD_TESTRUN=off` turns it off): each test in a systemd scope of its
own, as many at once as the memory budget and the CPU gate allow (the
corpus group at most `--corpus-tests` at once), the longest first and the
tests that failed lately early. The test at the head of the longest chain
has the first claim on the memory that comes free (mitcad#2177): of the
tests that may start or that only memory keeps waiting, the one ranked
highest (in the ctest step `core.cargo_build`, which the Rust tests wait
for) holds the tests ranked below it to what leaves it room, unless they
are in the priority lane and it is not. Before, smaller tests took the
memory as it came free, and in bundle checks the cargo build (predicted at
22 to 26 GiB of a 28 GiB budget) waited 9 to 12 minutes and then ran
nearly alone for 14 to 20 minutes at the end of the step; the report names
the claim (`First claim on memory ...: core.cargo_build from 0:05, started
0:40 ...`). With cluster nodes (mitcad#2843: `MITCAD_CLUSTER` names the
cluster's folder, its switch file `enabled` is there and `nodes.txt` lists
nodes that answer) the runner also runs the tests that fit a node on the
nodes over ssh, in the same folder of the shared file system, and the UI
step runs `MITCAD_UI_JOBS` UI tests at once on each host; a node that stops
answering has its running tests run again here, once, and takes no more.
The nodes come first (mitcad#2870): this machine runs what cannot go to a
node and what no node takes now, and the UI tests go to the least busy node
first; reruns (after a memory limit or a lost node) go alone to idle nodes,
as many at once as nodes are idle (a UI test that failed beside others runs
again only on this machine, mitcad#2886; a test back from a lost node runs
here when no idle node takes it, mitcad#3517);
`MITCAD_CLUSTER_LOCAL_FIRST=1` keeps the old order, this machine first. The
report gives each host's tests, CPU time and busy share. Each test, on a node
and (on Linux) here, gets a temporary folder of its own (`TMPDIR`) that goes
when it ends, and a node's side sweeps what finished tests left in the node's
`/tmp`, a tmpfs (mitcad#4615,
[tools/testrun/README.md](../tools/testrun/README.md#temporary-folders)); the
corpus step takes a node with its tests' need on one host available beside
the node's 2G reserve (`mitcad-testrun --memory-need` by the nodes' profiles:
what ends them as early as all at once; 10G from an older runner;
`MITCAD_CORPUS_NODE_LEAST` fixes it) and keeps that reserve there
(`MITCAD_CORPUS_NODE_RESERVE`). Through the cluster's test queue the queue
holds a node for it until one has that room, and the step waits for a node
up to 300 s (`MITCAD_CORPUS_NODE_WAIT`) before it runs here, the reason in
its line (mitcad#4759,
[tools/testrun/README.md](../tools/testrun/README.md#a-checks-heavy-steps-on-nodes)).
A queue whose program does not name the node-only entries it keeps (built
before mitcad#4759) is left, and the nodes' readings decide; the need and
the run on the node read this machine's profiles beside the nodes', the
newer runs and corpus files of the two counting (`mitcad-testrun
--profiles-also`, a copy in the step's folder).
With a runner that has `--node-only` the corpus step's tests spread over the
nodes instead (mitcad#4802): its runner runs here and places each corpus test
through the queue as a node-only entry, its children within the smallest
node's room, each waiting for a node up to that 300 s, after which this
machine may take those left; a test no node could take, not even once the
tests there have ended, starts here at once (mitcad#4852), a test that
books at least half of a node's cores keeps a node held for it past that
time too, the node whose tests end first (mitcad#5544), a test predicted
75 s or more stays node-only over the whole run, so the queue keeps a node
held for it rather than leaving it to wait unheld on busy nodes
(mitcad#4897), a corpus test is
never held to a calm node by a timing-sensitive mark in its profile
(mitcad#5631: it fails by its designs, not by time), a node that runs
no entry while compiles reserve room there for a moment still takes the
tests (mitcad#5631, second round: such a reading is not what the node
gives once idle), and a test's
predicted memory counts its children's files each once (its largest files'
peaks, not its children times the largest), a dealt part's only the
designs it names (`MITCAD_CORPUS_KEYS`, each by its newest run in any
part), else those of its newest runs (`MITCAD_CORPUS_COUNT`), not those of
its older deals still in its profile (`MITCAD_CORPUS_SPREAD=0`: the whole step on one
node, [tools/testrun/README.md](../tools/testrun/README.md#the-corpus-tests-spread-over-the-nodes)).
Without the folder or with the switch off nothing changes
([tools/testrun/README.md](../tools/testrun/README.md#cluster-nodes)). Its output is the step's log, followed by
the output of each test that did not pass (lines marked `| `) and its
results in ctest's form (result lines, the summary, `The following tests
FAILED:`), which the table's `ctest:<name>` rows, the passes kept for
`--ctest auto` and the release scripts read as before. A failing step
prints its failed tests and, a line each, the lines of their logs that
name their failures (`ctest <test> (Failed): <line>`, from the runner's
`failures.tsv`, mitcad#2614). Its own report
(`report.txt`: resource use, the critical path, failures by kind),
`results.tsv`, `failures.tsv`, `status.txt` and each test's log are in
`build/dev/testrun/<step>/`, the machine's profiles in
`~/.mitcad/test-profiles.json`. When the runner is not built or does not
finish (it cannot list the tests, it stops), the step runs as
`ctest -j` in a test slot instead (its output kept as
`check-logs/<step>.testrun.log`); a runner that started and did not
finish is a failing row of its own (`ctest: mitcad-testrun`, `FAIL(exit
N)`) beside the fallback's, so the check never passes on it. The ctest
step gives the plan's tests by name, one a line in
`check-logs/ctest-run.txt`: the runner reads it with `--tests-from`, the
fallback with ctest's `--tests-from-file` (CMake 3.29 or later), never as
one `-R` expression, which ctest refuses past about 1400 names
(`Expression too big`; bundle-dev-175 and 176 ran none of their planned
tests that way and the step said `ok`, mitcad#2579). A ctest step with
tests to run that runs none fails: the runner refuses a list that names
none of the build tree's tests, an empty `results.tsv` is `FAIL(no tests
ran)`, and the fallback runs with `--no-tests=error`.

The UI tests, and the ctest and corpus steps without the runner, hold one
of two machine-wide slots (`flock` on `MITCAD_TEST_LOCK`, default
`~/.mitcad-test.lock` and `.2`; `MITCAD_TEST_SLOTS`), so at most two checks
test concurrently; the runner needs none, as it starts a test only within
the memory left. Each run has a memory limit (`--memory`,
`MITCAD_CHECK_MEMORY`, `none` to disable): the run goes into
a systemd slice of its own with that limit (no swap), made beneath the
slice the check was started in, so that a job slice's ceiling above it
holds too, and the runner's test scopes go into the same slice, so that
the limit covers the tests as well and the runner's budget is a share of
it (85 %). The slice goes when the run ends or is stopped. Without
`busctl` the run is a scope with the limit in the caller's slice, as
before.

The memory, by default (`--memory auto`, mitcad#872), depends on where
the check runs, and the run's first lines say which applied:

- **On bare metal** the budget follows the free memory: the runner runs
  with `--memory-budget free`, and starts a test only while the memory
  available (`MemAvailable`, or less where a slice above it, the job slice
  among them, is nearer its limit) exceeds a reserve for the desktop and
  the other jobs by what the test is predicted to take and the running
  tests are still predicted to grow into, read again before each start;
  the corpus tests' children do the same (`MITCAD_CORPUS_RESERVE`). So a
  check backs off while another job (an agent's build) takes memory and
  uses the room when it ends; the tests' own hard limits stay as the
  safety net. The reserve is `MITCAD_CHECK_RESERVE`, else the larger of
  4G and a tenth of the memory; the run's slice is limited to the memory
  less the reserve.
- **In a virtual machine** (`systemd-detect-virt --vm`, WSL, or the
  hypervisor flag in `/proc/cpuinfo`), whose free memory can read low
  until it asks for more (dynamic memory, ballooning), it is a fixed 12G
  as before.
- A size given with `--memory` or `MITCAD_CHECK_MEMORY` is used as given
  anywhere (the old behaviour).

The steps overlap (`--overlap auto`, `MITCAD_CHECK_OVERLAP`; mitcad#872)
when the test runner runs the tests: the lint steps run beside the ctest
step, and the corpus step beside the UI tests (before `ui-compute`, `ui-compute-kernel` and the
UI tests that run again alone, the run waits for it; a `wait for <group>`
row gives that wait). Each group runs in the background, its output
printed when it ends (`check-logs/<group>.out`) and its rows added to the
table. In 0.33.0's Linux release check the corpus step (8 min, 1.6 tests
at once, 18 % of the CPU) and the UI tests (10.5 min) ran one after the
other; beside each other they take the longer of the two. `--overlap off`
runs one step after another.

Two more overlaps since mitcad#2886 (`tools/check-step-order.sh` gives
the order and its self-test, the ctest `repo.check-step-order`). In
bundle-dev-200's check (4716 s: build 750, ctest 2955, UI tests 918 after
it) the cargo test build started only with the ctest step and took about
30 minutes, while the cluster's nodes, done with every other test within
minutes, idled; the UI tests then waited for the end of the ctest step,
though they need nothing it builds.

- **The crates' test build beside the build step.** Once configured, the
  check looks ahead at the ctest plan; when it runs `core.cargo_build`
  or `core.cargo_build_release`, those ctests themselves (the same
  command, arguments and environment, `core/cargo-tests.cmake build`)
  run in the background (group `cargo-tests`, `check-logs/cargo-tests.log`)
  beside the C++ build: the crates they build need only the configure (no
  build script, no bridge or OCCT linked; `mitcad-ffi` is not among their
  packages). Their cargo jobs are their own, `cargo_jobs_default` with the
  free budget's reserve left to the machine first and one job per 7 GiB
  (one rustc of `mitcad-model` takes about 7 GB; at 3 GiB a job the group
  took 13.2 GB beside the build's 19.5 and the check was killed for
  memory, mitcad#3025; `MITCAD_CARGO_JOB_MIB` sets it as it does the
  check's own jobs), and in the check's slice they run in a scope of their
  own whose memory limit is the jobs times that, so that going over it
  stops only them. On a cluster node they are at most one per 2 GiB of the
  step's memory limit there (6 jobs within 13 GiB; at the runner's 3 GiB
  it was 4 on 20 threads): nearly all of its units are the crates' tests,
  about 1 GiB each. The ctest step's `core.cargo_build` starts only once
  this group has ended (mitcad#3025; before, the ctest step started it
  again while the group still built, and the two builds together ran the
  machine out of memory): the test runner gets it as `--built-beside` with
  the group's state file (`--built-beside-phase
  check-logs/cargo-tests.phase`) and holds it while the file says
  `planning` or `running` (the crates' tests whose binaries the group has
  linked start meanwhile), and the fallback `ctest -j` waits for the
  group's end. It then finds the build done; the runner predicts it light
  (it claims no memory, and its run is not kept in its profile;
  [tools/testrun/README.md](../tools/testrun/README.md#scheduling---schedule)).
  A failure beside the build is no failure of its own (its row's result is
  `-`): the ctest step does not build again (2.12.2026: one owner per
  build), its row is not run and reports the failure. The tests of the
  crates it linked run all the same, the others' do not
  ([tools/testrun/README.md](../tools/testrun/README.md#the-crates-tests-by-crate)).
  A failed build step stops it.
  The build's time and memory (mitcad#3010): it runs through
  `tools/scope-memory.sh`, which writes `check-logs/cargo-tests-memory.txt`,
  and the table gets a row below `cargo-tests (beside the build)`,
  `cargo-tests build: peak 14.2G, working set 9.8G` for example, whose
  seconds are the build's own (from its start, without the planning before
  it). The peak is its scope's cgroup v2 `memory.peak`, the page cache of
  the files it wrote and read included (the kernel reclaims that cache
  under the scope's limit); the working set is `memory.current` less the
  page cache, its largest value sampled each second, as the test runner
  measures a test. A peak within 1 % of the scope's limit (its
  `memory.max`, the compile gate's budget on the check slots) reads
  `peak 24.0G (its limit)`: the page cache filled the scope, and the
  working set is then the figure to compare. The row ends with what the
  build compiled, counted from cargo's JSON messages
  (`check-logs/cargo-messages/`): `built 96 of 168 own units, 0 of 310
  dependencies`, own units being the workspace's packages and the rest
  fresh. Every own unit built is a full rebuild, the dependencies too a
  cold one; only such rows compare with each other, as a partial rebuild's
  time and memory depend on what the checked tree changed.
  Without the check's slice there is no scope of its own,
  and the row says that the memory was not measured. The ctest step's
  `ctest:core.cargo_build` row is only the rest it finds after the group's
  end (its peak in the test runner's report is the ctest's, not the
  build's), except with `--overlap off`, where that ctest builds and the
  test runner's scope measures it. The self-test is the ctest
  `repo.scope-memory`; it also checks that the check script takes
  `tools/scope-memory.sh` from the pipeline's checkout (`$PIPE`) or the
  checked tree (`$ROOT`), and that a missing `memory.peak` prints nothing.
- **The check pipeline on a machine with a cluster (2.12.2026).** The
  head of `tools/check-all.sh` lists the environment a machine's check
  slots set: the checkout to check apart from the pipeline's own
  (`MITCAD_CHECK_TREE`, `MITCAD_TESTRUN_BIN`), a memory gate every compile
  starts through (`MITCAD_COMPILE_GATE`: `RUSTC_WRAPPER` and the C++
  compile and link launchers), another gate for Rust alone
  (`MITCAD_RUSTC_GATE`: only `RUSTC_WRAPPER` changes, so a warm build
  folder keeps its C++ steps; the budget is still asked from
  `MITCAD_COMPILE_GATE`, neither gate is chained behind the other, and a
  path that is no executable file leaves Rust with `MITCAD_COMPILE_GATE`
  and a line that says so; tested by `repo.check-step-order`), a phase
  file that tells when the check
  compiles no more (`MITCAD_PIPELINE_PHASE`; since 20.12.2026 a crates'
  test build that a cluster node took counts as no compile here, the
  phase `rust-on-node`, so the slot's lock is freed at `links-done`, and
  a rebuild here after that node was lost runs at the gate's check
  priority with `MITCAD_GATE_PRIO=check MITCAD_GATE_HOLD_WAIT=1`; since
  22.12.2026 it never holds the lock:
  [below](#the-crates-tests-and-the-check-lock)), clippy on a node
  (`MITCAD_NODE_STEP`) and mold for the C++ links (`MITCAD_CXX_LINKER`;
  the Rust library is then linked by its file, so the C++ objects compile
  beside its cargo build). Without --full no documentation test runs
  (`MITCAD_DOCTEST_PACKAGES=none`, mitcad#3884): `cargo test --doc` over a
  subset of the workspace resolves other features than the crates' test
  build and compiled `mitcad_model` and about a hundred more units a
  second time, while the few doc examples are covered by their crates'
  own tests; `core.doctests` passes with the line "doctests: skipped".
  `--full` runs them for every crate, as does a scoped check whose
  `--only` names `ctest:core.doctests`. Each part prints its
  `== pipeline:` line.
- **The UI tests beside the ctest step, with cluster nodes.** When nodes
  take work (`MITCAD_CLUSTER`, `mitcad-testrun --cluster-nodes`) and there
  are UI tests to run, the UI tests are planned right after the build and
  the ctest step, then the corpus step, run in the background (group
  `ctest-corpus`). The nodes are split while that group runs: the UI tests
  start at once on half of them, rounded up (`MITCAD_UI_BESIDE_NODES` sets
  how many), and the test runner's runs of the group leave those out
  (`mitcad-testrun --no-node`), so that no test with a time limit shares a
  node's processors with a dozen UI tests (bundle-dev-205, the first check
  with this order, mixed them: `geometry.port.0007` got 8.5 s of CPU in
  12.3 s on such a node and ran past its 8 s limit). This machine takes UI
  tests once the ctest step has ended (it runs that step's own share of
  the tests, and with UI tests as well it would be oversubscribed), beside
  the corpus as before, and the other nodes once the group has ended. A UI
  test sensitive to load, whose learnt room is below the cap or that runs
  again after failing among the others, runs only on this machine, with
  or without this overlap: its room was learnt here and on a node does not
  count the node's other work (`ui-orbit-screens`, room 6, failed on nodes
  in both its runs in that check; through the test queue below a room
  below the cap no longer keeps a test here). `ui-compute`, `ui-compute-kernel` and the UI tests that run again wait
  for the group (and the lint) and run alone as before; the rooms, the
  reruns and the failed-beside-others rules are unchanged, as are the rows'
  names. `ui (all)` is the UI tests' own time, without that wait (its own
  row, `wait for ctest-corpus`). Without nodes the order is as before: the
  ctest step first, then the UI tests, since this machine alone would be
  oversubscribed.

One test queue for the cluster since mitcad#2906 (`--queue auto`, the
default, `MITCAD_CHECK_QUEUE`; [tools/testrun/README.md](../tools/testrun/README.md#one-queue-for-the-cluster)).
The steps above still left the nodes idle: the UI tests waited for a step
boundary or ran on a fixed half of the nodes, no Rust test started before
the whole crates' test build had ended, and the two check slots each ran a
runner that saw the other only as load on the nodes.

- **The queue.** A service on this machine (`mitcad-testrun --serve`, a
  user service; the orchestrator installs it) places the ready entries of
  every check that runs on the nodes and this machine, by the runner's
  rules over all of them, the older check's first, so that it finishes and
  publishes first; a newer check fills what is left. The rules are those
  built into the service's own program, not the check's runner: since
  mitcad#4054 every answer names the service's build of them (`rules …` in
  `check-logs/queue.log`, and a line in the run's head and report when they
  differ from the runner's), and `<the pinned runner> --queue-install`
  installs a runner as the service's program, which the service takes up
  once no check asks it ([tools/testrun/README.md](../tools/testrun/README.md#one-queue-for-the-cluster)).
  bundle-dev-695 and -696 ran mitcad#4038's runner through a service from
  1.12.2026 and kept its old placements. While this machine's I/O pressure
  is high, the service also writes what loads its disks to the cluster's
  activity log ([tools/testrun/README.md](../tools/testrun/README.md#what-loads-the-file-servers-disks-mitcad7575)). After the build the
  check asks whether it answers (`mitcad-testrun --queue-ping`,
  `check-logs/queue.log`); then the ctest step (group `ctest-corpus`), the
  corpus step (group `corpus`) and the UI tests start at once, the runners
  with `--queue` and the UI step through `mitcad-testrun --queue-ui`
  (`check-logs/ui-queue.tsv`, `ui-queue.log`), all as one check
  (`MITCAD_QUEUE_CHECK`, `MITCAD_QUEUE_SINCE`: the branch, the script's
  process and its start). The UI step asks the queue every second and
  whenever a test ends; each pass records every UI test whose process has
  ended, not only the one job its wait returned (mitcad#4569: when the wait
  returned the step's one-second sleep, ended UI tests stayed counted as
  running, and the queue kept the nodes' UI room for them for 40 minutes
  while the nodes idled). No split of the nodes: UI tests and
  timing-sensitive tests never share a node, as a rule of the queue. Since
  mitcad#2953 the entries sensitive to load go to the nodes too: a UI test
  whose room is below the cap to a node that then holds at most its room
  of UI tests, itself counted; a timing-sensitive test (the profile's mark,
  or a RUN_SERIAL test with the CTest label `timing`, such as the CLI's
  timings) to the least loaded node whose load is below the sensitive
  threshold, which then takes nothing else while it runs; at most two
  nodes hold one at once over all the checks (mitcad#2984), and a further
  one waits for them (mitcad#7460) or, below 5 s or without a history, runs on
  this machine when it is calm; only a UI test that runs again
  stays on this machine. A UI test whose room is 0 (mitcad#2965, such as
  `ui-command-walk`) is never started among other UI tests: the queue
  places it first, on a node with no UI test and no timing-sensitive test
  running, and none joins it there while it runs; while every node has
  one, the node with the fewest is held for it (it takes nothing else, of
  any check, until the test has started), and only without a node it runs
  on this machine, with no other UI test there. A pass is its run, so the
  step that runs the failed UI tests again does not run it; without the
  queue the UI step starts it first too, on a node with no other UI test.
  A UI test marked alone (its header line `# check-all alone: <why>`,
  W-141) has a room of 0 from its first run on and is a timing-sensitive
  entry too: it starts on a calm node that runs nothing, which then takes
  nothing else, and counts among the two nodes above.
  The queue tells the UI step how many UI tests of
  every check ran beside each on its host, so that the rooms learn from
  the nodes as well. While builds, tests or other jobs keep this
  machine's cores busy, a UI test a node could take waits for a node
  rather than starting here (mitcad#7341: here such tests took twice
  their time on a node), and so does a test predicted at 3 s or more that a
  node will take (mitcad#7469, mitcad#7512). `ui-compute`, `ui-compute-kernel` and
  the UI tests that run again wait for the groups and run alone as before.
  The rows, logs and results are those of a check without the queue
  (`build/dev/testrun/ctest`, `.../corpus`, `results.tsv`, `status.txt`,
  `report.txt`), so the summaries and send-backs read them as before.
- **The crates' tests by crate.** The crates' test build (beside the build
  step, and the ctest step's own) writes cargo's messages as cargo prints
  them (`MITCAD_CARGO_MESSAGES`, `check-logs/cargo-messages/`), and the
  ctest step's runner reads them (`--cargo-messages`): a crate's tests
  start as soon as its test binaries are linked, not after the whole build
  ([tools/testrun/README.md](../tools/testrun/README.md#the-crates-tests-by-crate)).
  This holds with or without the queue.
- **The ctest step beside the build step** (mitcad#2964). With the queue
  answering, the ctest step (group `ctest-corpus`) starts right after the
  configure, beside the build step, not after it: the test runner's own
  target is built first (`cmake --build --preset dev --target
  cargo-build_mitcad-testrun`, `check-logs/build-runner.log`), the queue is
  asked, and the step's runner gets the build step's state file
  (`--build-gate check-logs/build.phase`). While the C++ build runs, only
  the crates' tests whose test binaries the crates' test build beside has
  linked start, on the nodes through the queue, and only for crates that
  do not link the C++ bridge; every test that needs what the build step
  makes (C++ test programs, the bridge, `mitcad-cli`, the application,
  generated files, the cargo test builds' own ctests) waits for it to pass
  ([tools/testrun/README.md](../tools/testrun/README.md#tests-beside-the-build-step)).
  A failed build step stops the early tests (the runner is told and given
  30 seconds, then the group is stopped) and ends the run with `build
  failed` as before. A ctest step whose planning ends after the build step
  has failed runs no test (they would run an earlier build's binaries),
  and a stop reaches each process before its children, so the test runner
  ends before its ssh's and never takes their end for lost nodes
  (mitcad#3451). The corpus step and the UI tests start after the
  build as before; the rows, their names and the logs are unchanged. A
  release gate (`--release-passed`), a runner that does not build or a
  queue that does not answer start the ctest step after the build step as
  before.
- **Fallback.** With `--queue off`, `--overlap off`, without the test
  runner or when the queue does not answer, each step schedules its own
  tests in the order above, exactly as before; a queue that stops
  answering during the check leaves its runners and its UI step to go on
  by their own rules. One that is only too busy to answer in time is asked
  again for about two minutes first (mitcad#7560).

The heavy steps on the cluster's nodes since mitcad#2995 (`--node-steps
auto`, the default, `MITCAD_CHECK_NODE_STEPS`;
[tools/testrun/README.md](../tools/testrun/README.md#a-checks-heavy-steps-on-nodes)).
With the cluster switched on, the build step, clippy, the crates' test
build beside the build step and the corpus run each run on a free node of
their own (the least loaded node with at least 13 GB available and no other
step, `mitcad-testrun --step-on-node`), in the same folder over the shared
file system and with the same environment, in a systemd scope with a
memory limit there; their logs, status files and rows stay where they are.
Where the check pipeline names its own clippy step (`MITCAD_NODE_STEP`),
clippy goes through that instead.
The configure (with vcpkg's install), fmt, deps, guide, root-compile, the
ctest step's runner and the UI step stay on the machine of the check. A
step that no node takes, or whose node is lost, runs here as before, and
the check's output says why (`   build: ...: it runs here`).
With the check's tests through the cluster's test queue, every such step
books its node through the queue (`--queue`, waiting up to
`MITCAD_STEP_NODE_WAIT`, 60 s, for the node the queue holds for it; the
corpus step keeps its own wait), so the queue places no test where a step
needs the memory: the queue is asked right after the test runner is
built, before the crates' test build and the build step start
(mitcad_private#396; [tools/testrun/README.md](../tools/testrun/README.md#one-ledger-for-a-nodes-memory-mitcad_private396)).
A step whose compile the node's compile gate refuses for want of memory
there runs again here.
The build step alone runs here at once, without asking for a node, when
the machine says it has the memory (22.12.2026): `MITCAD_BUILD_ROOM` names
a command of the machine that the check script asks right before the step
(exit 0: here; 1: a node first; its first line is the reason). A node's
memory holds little beside the two largest crates, so a node's build step
lets most C++ compiles wait for them. Without the command, or when it
fails, a node is asked first as above. The check says where the step ran,
how long it took and what it compiled, so that builds can be compared
(tested by `repo.check-build-place`):

```
== pipeline: build step: here (room: 0 of 24576 MiB held by others), ok in 712.5 s from 1797956975; compiled 367 C++ objects, 41 crates
== pipeline: build step: on node-7 (taken: 10219 of 24576 MiB held by others), ok in 1022.0 s from 1797958123; compiled 355 C++ objects, 38 crates
```

Build and lint use half the cores unless
`CMAKE_BUILD_PARALLEL_LEVEL` / `CARGO_BUILD_JOBS` are set; cargo at most 8
jobs and one per 3 GiB of the memory available
([jobs by memory](#the-crates-test-builds-sweep-jobs-debug-information-linker)).

The timing alarm (mitcad#4803, `tools/check-timing-alarm.py`, tested by
`repo.check-timing-alarm` on a fixture history). A check machine that
records its bundle checks in a SQLite history (each check with its kind,
result, bundle, commit and tickets, and each test's passing rows with
their start, seconds, CPU time and host) runs it after each check, with the command that
files a ready ticket after `--` (`{title}` and `{body}`, the path of the
ticket's text, in its arguments):

```sh
python3 -I tools/check-timing-alarm.py --db <history.sqlite> --state <alarm-state.json> \
  -- <file a ticket> "{title}" "{body}"
```

Its rule: a test's runs are its passing rows in full checks (`full`,
`full-again`; not rechecks, nor checks that stopped, failed to build or
stayed unfinished). The median of its last three runs (the last within
three days of the newest check) is at least 30 % and 10 s above its
known-good median, that of its runs (at least five in all) in the 14 days
before them on the same host (see "The timing alarm and the hosts" below). A
run that left itself out, as a test on a private file that is missing, is a
`skipped` row and no run here. A
median of three is above only when two of the three runs are, so a
single slow run beside a busy test is no alarm. The ticket names the test,
its known-good and current seconds, its runs with their hosts, its medians
on each host and the commit window (the last good run where a slow one ran,
that slow one, and the checks in between with their tickets). Each test is filed
once (the state file keeps it; a filing that failed is tried again). More
than two tests slowed at once (`--flood`) are one ticket naming them all,
with the tests of each commit window together, as their causes may differ
(a test slowed by a stall, below, has the stall's words instead of a window);
of more than ten (`--many`) it says that the cause is the machines' or the
runner's. Without a command it prints what
it would file. Every limit is a flag (`--recent`, `--rise`,
`--min-seconds`, `--baseline-days`, `--baseline-min`, `--host-min`,
`--kind-min`, `--fresh-days`, `--flood`, `--many`, `--kinds`, and those of a
stall and of a run's own node below). A slower test is a finding to fix, never a reason
to loosen a limit.

`--reset` (mitcad#4883) starts the known-good afresh: it keeps the newest
check's start in the state file and files nothing, and from then on only
the runs of later checks count, so the alarm is quiet until a test has
eight of them (five known-good, three recent). It is for going live on a
history whose older drift would otherwise be filed with the commit window
of its last three checks, which did not cause it; such drift is filed by
hand with its real window. Tests filed before stay filed.

What ran beside each run (mitcad#4937). The 67 tests of the drift filed
by hand at the reset had mostly slowed by where they ran, not by their own
code. On a node (20 threads: six cores of two threads and eight of one) a
single-threaded test ran at its known-good time when it had the node to
itself. Beside 13 to 17 busy cores of other tests, its wall and CPU time
were two to three times as long. `geometry.port.3576`, for example, took
16 s alone and 43 s on a full node. Since 14.12.2026 most of those tests
run in the middle of a check, when the nodes are full. So each run in an
alarm's table carries its busy cores beside: the cores the other tests of
the same check kept busy on the same host while it ran (their CPU time
over their wall time, times their overlap with it), from the history's
start, wall, CPU and host columns. The ticket gives the medians of that
load over the known-good and the last runs. When the last runs' median is
at least `--busy-gap` (6) cores higher, it says to look at the placement
first. The flood ticket lists both medians for each test and counts the
tests where the gap holds. The load is reported, never subtracted. Rows
without a start time or host (the history before 13.12.2026, and the UI
tests) show `-`.

Reading an alarm of many tests (mitcad#7357). Sort its tests by what rose
before looking for one cause. Of the 17 tests of that alarm,

- 14 took their usual time on a calm node and were slow where they ran: on the
  check's machine beside the next bundle's build, which the test queue now
  avoids (mitcad#7329, mitcad#7341, mitcad#7512), or on a node busy at that
  moment. Two of them are fixture setups, which ran there in every check;
  heavy ones are labelled node-only (`tools/cli/ctests/fixture-setups-on-nodes.cmake`).
- Two did more: a step had moved into the test from another one, and two
  branches had added scenarios.
- One ran slower code of a branch in the bundle that was not on `dev`. An
  OCCT port patch shows in the lists of the slow and the fast checks'
  commits (`git ls-tree <commit> third_party/vcpkg-ports/opencascade/`).

In the alarm of mitcad#7469 (12 tests) the first question was which tests the
check's machine ran, before and after the queue's rules last changed
(`cache/pipeline-pin-queue.log`): it ran as many as before, but shorter ones.
Then the versions of each test, between a slow and a fast check
(`git rev-parse <commit>:<file>`): two of the twelve had only run their longer
version, from before `dev` cut it, in bundles whose base was older.

Another such alarm (mitcad#7460) named 11 tests with four causes:

- The queue placed them by older rules. The program that answers a check
  decides (`Placement: ... by other placement rules` in its log), and it is
  replaced only while no check asks it. A fix of the runner on `dev` counts
  from the first check without that line: here bundle-dev-1333, while
  bundle-dev-1329 and -1332 still ran by older ones.
- The rules still let them start on the check's machine: tests of 5 to 10 s,
  and a timing-sensitive one while two others had the two nodes for such
  tests.
- The test itself differed between the checks. Its good runs were of bundles
  with a branch that shortens it, the slow ones of bundles without it:
  compare the test's script at both checks' commits (`git diff <slow> <good>
  -- <script>`). Its known-good is reached when that branch is on `dev`.
- A branch in the slow bundles, not on `dev`, made it slower. `git rev-list
  --no-merges <slow> --not <good commits>` for each slow check, and what all
  those lists share, names it: 11 commits of one branch out of 138.

A stall across the hosts is not always the file server's (mitcad#7564).
`ui-build-connector-touch` (23 to 26 s on nodes) took 68 s and 121 s, with
its usual CPU time, in two stalls of different kinds:

- 68 s: 19 of the 87 UI tests beside it were late, mostly those with their
  work folder in the build tree (16 of 71, against 4 of 61 with it in the
  node's temporary folder). The file server's machine waited for its disks
  in those minutes. This test's folder is on the node since mitcad#7444.
- 121 s: all 57 were late, every step of the test was slower, and the disks were
  hardly waited for. Two checks had lost the test queue at the same time, so each
  filled every node without counting the other's tests: 135 UI tests started
  in one minute, and the nodes' processors were full. The queue had not
  answered in time because the two checks' root compiles kept every thread of
  its machine busy (mitcad#7560).

So when nearly every test beside a slow run is late, first look for `the
cluster's test queue did not answer` in the logs of all the checks that ran
then. The slow steps tell the two apart as well: a wait for the file server
is in a few steps or in the test's own work, full processors are in all of
them.

UI tests that stop for about 30 s at the same moment on several nodes, their
CPU time unchanged, are none of these. About 2 % of the runs on nodes do so,
in most checks since at least 23.12.2026, and two in a test's last three runs
are enough to name it. The cause is not known; the end of the next bundle's
links is not it (6 % of the late runs were near one, 3.5 % of all runs).

A UI test's CPU time tells whether it does more or waits more (mitcad#7525).
`app.ui-linux-tutorials-resume` rose from 28 to 43 and 47 s with the same
38 s of CPU time: in both slow runs it was the first UI test of its check on
that node, which then reads the newly linked application and the web browser
component over the network. In the 47 s run, whose output was kept, the
application took 9 s to come up instead of 2 s, and making the 600 small
files in the build tree took longer too. The cure was in the test: one start of the application instead of
two, and the small files in the test's temporary folder.

Being first on a node is slow only while the file server is busy
(mitcad#7810). `app.ui-linux-tutorial-lesson-assembly-hybrid` took 49 and
60 s instead of 31 s, with its usual 75 s of CPU time, as the first UI test
of its check on two nodes. But 92 of its runs were the first, with a median
of 34 s, one of them on the node of the 49 s run in the next check there
(28 s). In the minutes of the slow runs the file server's work waited for its
disks 26 to 53 % of the time (`io_some` in the cluster's activity log), in
those of a run of 26 s, also a first one just after the links, 8 to 12 %; the
node of the 60 s run had all its processors busy as well. The step times in
the logs of the 60 s and the 26 s run (`MITCAD_TEST_STEP_TIMES`), laid side by
side, showed that no step was the cause: all of the first half minute took
about three times as long, the application's start 9.7 s instead of 2.6 s, and
from then on each step took about its usual time. A commit that slows a test
does so at its own steps. What the test could spare were its writes: its
project, settings and git configuration are in its temporary folder now.

Six tests in one alarm had three causes (mitcad#7870), and the CPU time and the
slow steps told them apart:

- Four tutorial tests waited. Both slow checks had tests of every kind late in
  the same minutes, with their usual CPU time, and a check between the two had
  all four at their known-good times: no commit slowed them. Three of them
  still made their small files in the build tree.
- `cli.import_solidcraft` did more: its CPU time had doubled, as the branches
  of nine tickets had added 18 designs in two days, each with an import and a
  reopening. No branch did it alone. The designs run side by side now.
- `ui-make-tab` had a new part, and a step that had been there before rose from
  under 1 s to 2.4 s in the first check with that part. Steps that take the
  same round time everywhere (here 2.0 s, five times) are a wait that runs to
  its limit: the application waited for its window to be active, and the test
  gave it the focus only once the application was idle.

In the alarm of mitcad#7547 (`cli.gears_crown`, 7 s, then 38, 13 and 24 s)
the CPU time had not risen with the wall time: the runs waited. The
first started with eleven other tests on the check's machine as that filled
up (since mitcad#7469 such a test waits for a node). The last one fell on a
stall of the file server: of the 74 node tests started within the same minute
36 were clearly late, on several nodes, and hardly any a few minutes before
(`tests.start` counts from the same moment for all tests of a check's step,
so they can be compared by it). Such a run also spoiled the test's next
prediction, as the stalled node looked calm: see "The profile file" in
[tools/testrun/README.md](../tools/testrun/README.md#the-profile-file).

A UI test that uses little processor time for its length mostly waits, and
its slow steps show only the waits over 1 s. The driver's own pause after
every input (`MITCAD_TEST_SETTLE_MS`, 250 ms) is in none of them:
`ui-shortcut-one-key-start` makes 64 inputs and has a 60 ms pause now,
as its steps wait for what the app logs. A message that fades costs its whole
time when a script waits for it: `ui-loft-edit-inputs` waited 6 s twice for
the "Done." hint, which moves the rows it clicks, and now runs with the hints
kept out of the message band (`view/messageBandHints`).
The processor time does not always give the pause away (mitcad#7737):
`ui-sketch-snap-hold` rose from 22 to 46 s and from 24 to 43 s of CPU time
when its script got six more arcs, about 130 inputs instead of 55, whose
pauses come to 32 s instead of 14 s. So count a script's inputs before and
after the change that made it longer. `ui-sketch-point-alignment` was the same
(mitcad#7831): the steps of two tickets took its script from 61 inputs to 172
and the test from about 31 to 65 s; it has the short pause now too.
`ui-sketch-open-ends` and its Docked
pass rose alike from 17 to 27 s, and from 21 to 34 s of CPU time in the Docked
pass, when the script got the touching ends (mitcad#7832); they have the same
short tick and pause now. The pictures a test saves are dated files in its
folder under `build/`: they show which part of the script took the time.
`ui-fit-far-parts` rose from 12 to 27 s and then to 60 s (mitcad#7903) as the
branches of four tickets added turntables, pictures of the design and renders
to its script: 61 steps with 15 inputs became 132 with 50, then 251 with 94.
No product code was found slower: the slow checks ran longer versions of the
script (`git rev-parse <commit>:<script>`). The 27 s were mostly pauses. In
the 60 s run the CPU time had risen from about 30 to 417 s as well, with the
rendered view at the window's full size. The test has a 10 ms tick and a 20 ms
pause now, and renders the view at half its width and height; every check
stays, and its log names each step of 0.1 s or more
(`tools/ui-step-times.awk`). The short pauses let the script end while a
render worker was still starting, and so found a crash at quit: a faster test
can fail on a fault of the application, not of the test. It took 24 s then,
3.4 s of them in three waits for the rendered view. The application drew the
whole scene for each of the up to nine frames that refined a view, and spaces
those out now ([rendering.md](rendering.md#previews)); the test asks for 4
samples a pixel, not 16, as it reads where the parts are; and its rendered
scenarios, which need nothing of the others, are a script of their own
(`fit-far-parts-rendered.mitcad-ui`) that runs beside the first one, each with
its own display and application (`FIT_FAR_PARTS_HALF`).

An alarm of one test can have a different cause for each slow run
(mitcad#7567). `sldprt.corpus.12` took 51 s on the check's machine and 30 s on
a node, against 16 s, and nothing had slowed it. By its runs of five days:

| Where it ran | Runs | Median wall | Median CPU |
|---|---|---|---|
| a node, after another corpus test there | 124 | 17 s | 48 s |
| a node, as the first corpus test there | 11 | 28 s | 54 s |
| the check's machine | 8 | 31 s | 75 s |

The first of these tests on a node read the files the parts are dealt by over
the network; their hashes are kept since mitcad#7417. The check's machine was
99 % busy; the queue keeps such a test off it while it is busy since
mitcad#7469. Neither was in force in the slow run it concerns. So for a test
of a family that shares its input, also look at which of the family started
first on that host in that check (`tests.start` and `tests.host` in the
history).

In the alarm of mitcad#7589 (`ui-project-open`, 39 s, then 60, 42 and 52 s with
the same 35 s of CPU time) nothing pointed at a commit of the window: the run
of 42 s was at its usual time, and the two slow ones had causes of their own.
In the 60 s run the node was up to 99 % busy with a test on its first run that
had booked 4 cores and kept 10 busy (mitcad#7520, mended since). In the 52 s
run the node was half idle, but four of the UI tests beside it were 5 to 11 s
late, and the file server's processors were 99 % busy with a build. The nodes
read their programs from that server, so a shell test, which starts many short
ones, may wait for it; the history does not prove it. The cluster's activity
log (each host's load by the minute) told the two runs apart. The test then
lost a round that another one repeats, and `ui_focus_dialog` looks for its
dialog every 0.05 s in the first second instead of every 0.2 s.

In the alarm of mitcad#7675 (`app.ui-linux-component-web-install`, 16 s, then
31, 27 and 13 s with the same 7 to 8 s of CPU time) the runs waited, and
nothing pointed at a commit of the window. The 31 s run had its files in the
build tree. The 27 s run had them in the node's temporary folder (mitcad#7595)
and was slow all the same: it began a minute into its check, as the first test
on that node to start the application. In a later run whose log was kept, the
first of the test's two starts took 13 s and the second 6 s. The test now
starts the application once, for both of its dialogs, at the pacing of the
other tests of the web browser component, and prints its slow steps. So with a
test's own files on the node, look at how often it starts the application.

In the alarm of mitcad#7811 (`app.layout_coverage`, 5 s, then 18, 3 and 29 s on
the check's machine with the same 2 s of CPU time) no commit of the window
was the cause either: the test was the first there to start the application the check
had just linked. Its session log had no single long wait, but many short ones all
through the start, and `app.default_shortcuts`, started 11 s later, caught up
with it and then logged the same lines in the same milliseconds: both waited
for the same pages of the program. The check's machine has its files on ZFS,
which has no read-ahead for a program's pages (`read_ahead_kb` of its
`/sys/class/bdi/zfs-*` is 0; the nodes' network file system has one, and the
test takes 2 s there). So each page of 4 kB that is not in memory yet is
a wait of its own, and the application loads some 550 MB:

| The application linked on | Runs on the check's machine | Median | Longest |
|---|---|---|---|
| the check's machine | 24 | 5 s | 19 s |
| a node, so not in that machine's memory | 3 | 18 s | 29 s |

Both tests now start it through `tools/start-read-in.py`, which on ZFS first
reads the part of the program that is loaded into memory in one pass, and
prints how long that took. Two tests that end in the same instant, though they
did not start together, are the sign to look for. The machine's I/O pressure
is not: it is a mean over all processors, and one waiting process among 32
threads stayed under the 20 % from which the disks' load is recorded.

In the alarm of mitcad#7880 (`ui-extrude-face`, 30 s, then 32, 41 and 47 s with
the same 30 to 33 s of CPU time) no commit of the window was found to be the
cause: of its 103 runs on nodes in 14 days 11 took over 39 s, most of them before
the window. In both slow runs the node was at most half busy and the file
server's processors were 97 to 99 % busy. All 11 long runs had them at least 80 %
busy, and none of the 13 runs in calmer minutes was long; that fits a wait
for the server, but does not prove it. Most steps were a little slower, not
one. The test was a shell script with some forty steps, each of which starts
`grep`, `sed` and `xdotool` many times, and it started the application three
times. It is an input script of the application's test driver now, which starts
no programs, with one start for its three designs (`open-file`) and
`idle-pick-places` where it opened Offset Face only to have the faces' places
logged. So a shell test of many steps that is slow now and then, with its usual
CPU time, is better as an input script.

In the alarm of mitcad#7881 (`ui-solid-menus`, 31 s, then 48, 34 and 41 s with
the same 22 to 26 s of CPU time; a run of 110 s in between was not in the
alarm) the test had its files on the node already and waited all the same. No
step of the 48 and the 41 s run but the application's starts took over 1 s:
the time was lost in many small waits. What the file server's machine did in
those minutes (late: over 1.3 times the test's median of eleven checks):

| Run | UI tests started in the same minute, late | Processors busy | `cpu_some` | `io_full` | Load |
|---|---|---|---|---|---|
| 48 s | 8 of 35 | 88 to 97 % | 33 to 48 | 1 to 2 | 84 to 107 |
| 110 s | 76 of 79 | 98 to 99 % | 55 to 62 | 0 to 1 | 154 to 202 |
| 41 s | 8 of 38 | 98 to 99 % | 54 to 59 | 0 | 126 to 151 |
| 34 s (usual) | 7 of 106 | 96 to 100 % | 49 to 52 | 0 to 1 | 129 to 135 |
| 30 s (usual) | 0 of 70 | 91 % | 13 | 5 to 13 | 58 |

The disks alone do not explain it: they were waited for most in a run at its
usual time. Full processors were there in every slow run, but in a usual one
too, so they are the likely cause and not a proven one. In the 110 s run up to
58 of the server's 64 NFS threads also waited for the disks at once, while
searches over the whole file system ran there. The NFS threads were at the
normal priority (below, mitcad#7630).

What the test could spare was half of its work. Its first start left the
layout to the default, was named Docked, and had been Floating since the
default changed; the second asked for Floating: the same pass twice. A pass
that names a layout checks that it got it (`ui_expect_log "Chrome: floating"`).

The timing alarm and the hosts
(mitcad#7282). A test can take longer on one host than on another, so where
its last runs were placed must not look like a slowdown. Each of the last
runs is compared with the known-good runs on its own host when there are
three (`--host-min`), else with those on its kind of host when there are two
(`--kind-min`), else with all of them. A host's kind is its name without its
number: `node-3` and `node-7` are one kind. The last runs are ordered by how
far each is above its own known-good median, and the middle one decides; its
seconds and its known-good are the ticket's. A test that takes 78 s on the
nodes and 104 s on the check machine is therefore quiet when two of its last
three runs were on the check machine, and one that slowed on every host
still raises the alarm. When too few of the slow runs have known-good runs
on their kind of host, there is no ticket: the test may only take longer
there. The output has one line, once for each test ("no ticket: ... on
another host"; `noted` in the state file), and the test files its ticket when
it slows where it has known-good runs.

The timing alarm and the test's own script (mitcad#7405). A bundle runs the
test scripts of the branches it carries, also of those that are not on `dev`
yet. `ui-component-combine` took 11 s in the bundles with a branch that had
moved two of its three subjects into tests of their own, and 33 to 62 s in
the others, and the alarm took the first for its known-good time. So for a
UI test whose runs had more than one version of `tools/ui-<name>-test.sh`
the ticket has a table of the versions: each with a commit that has it, its
runs and their medians. When no last run had a version of the known-good
runs, or the two runs at the ends of the commit window had different ones, it
says to compare the versions first; the flood ticket names the tests where no
last run had a known-good version. The versions come from the checked commits in the
repository (`--repo`, by default the one the script is in). They are only
reported: a test that its own new steps made slower files its ticket too.

The timing alarm and a branch that is not on `dev` (mitcad#7554). The commit
window takes each bundle to have all of the one before it, but a bundle also
carries branches that are not on `dev` yet, and the next one may be without
them. `cli.cam_part_thread_holes` took about 6 s in the bundles with a branch
that made it fast and 21 to 55 s in the others, and the ticket named only the
tickets of the next bundles. So a ticket has a table of the branches (the
history's `checks.branches`) that the checks of at least two known-good runs
(`--branch-min`) carried and no slow last run's check did, when the runs
without the branch have a median above that of the runs with it by the alarm's
own limit. It says to look at them before the commit window. Whether a slow
run's commit has the branch all the same, because it had landed on `dev` or
another branch carried it, comes from the commits in the repository
(`--repo`): such a branch is left out. The last column says whether the branch
is on `dev` (`--dev`, `origin/dev`) now: one that landed after the slow runs
says yes, and one whose commits the repository does not have "not known".
The flood ticket lists the branches with their tests. Several branches often
come and go together, so the table shows where to look, not which one it was.

Tickets that are open already (mitcad#7554). `--open-tickets` takes a command
that prints the open tickets, one on a line, with the number first and the
title in it:

```sh
python3 -I tools/check-timing-alarm.py --db <history.sqlite> --state <alarm-state.json> \
  --open-tickets "<list the open tickets>" -- <file a ticket> "{title}" "{body}"
```

A ticket then names, near its start, the open ones with the test's whole name
in their title and says to read them first and to close the new one as a
duplicate when one of them has the same slowdown. It is filed all the same: an
open ticket with the test's name may be about something else. Without the flag,
or when its command fails, the ticket names none. A check machine that runs the
checked tree's own script passes the flag only when that script has it
(mitcad#7612): one from before it refuses the flag and files nothing.

The timing alarm and a geometry test's source file (mitcad#7572). A branch that
adds a case to a geometry test is in one bundle and not in the next too:
`geometry.fillet_narrow_face_tangent_beyond` took 10 and 13 s in the bundles
with a new case and 2 to 5 s in the others. So the ticket of a geometry test
has the same table for its source file. The file is found in the newest commit of
its last runs: for a test of a bundled program the one its registration names
(`geometry/tests/bundled/*.cmake`, `geometry/io/CMakeLists.txt`,
`geometry/analysis/CMakeLists.txt`), for `geometry.port.<number>`
`geometry/tests/port/p<number>-*.cpp`, and for `geometry.suite.<part>`
`geometry/tests/test_<part>.cpp`. Headers and stored shapes that the file
reads are not compared.

A run that only waited does not end the commit window. That test also took 23 s
once with the old file, at its usual CPU time of 1.4 s, and the window ended there,
before the commit with the new case. When another of the slow runs did compute
more (its CPU time rose by at least half as much as its wall time), the window
ends at such a run, and the ticket names the checks that only waited. Without such
a run, or where the CPU time is not known, as for a UI test, every slow run counts
as before.

The busy cores beside a run are those of its own check's tests only. The
history has a test's start from its own runner's start, not by the clock, so
the load of another check's tests during the run cannot be worked out. The
ticket says so, and the last column of its table names the other checks that
may have had work on the run's host while it ran: tests whose possible times
overlap the run's, UI runs by their clock times, and a build on that host at
any time of its check. A check that has not ended yet is not in the history.

The timing alarm and the dealt parts (mitcad#7464). A part of
`f3d.corpus_designs` holds the designs that the row files of its bundle deal
it, so one name stands for other designs in another bundle. The alarm reads
each run's designs from its check's log (`--logs`, by default the folder of
the history), from the part's line `f3d designs: part <k> of <n>: ...`. The
runs of one set of designs are then a series of their own: the last three,
the five or more known-good ones and the start of the commit window all had
the same designs. A new deal is therefore quiet until it has eight runs. The
ticket names the designs and the checks at which the part's designs changed
among its runs. A run whose log does not give its designs is not compared;
when that is a part's last run, the alarm says so in its output.

The load of the whole host (mitcad#7283). The busy cores beside a run are
the same check's tests only. The next bundle's build on the machine of the
check runs is not in them: in mitcad#7279 they had fallen from 15.2 to 13.2
while that host's 32 threads were 96 to 98 % busy and the test took 35 and
56 s instead of 23 s. So an alarm's table also has each run's host load, the
mean CPU load of its whole host (0 to 1) as the test runner measured it, and
its CPU seconds. The load comes from the runner's profile file
(`--profiles`, by default the runner's own: `MITCAD_TEST_PROFILES`, else
`~/.mitcad/test-profiles.json`). That file keeps a test's last ten runs at most (and up to nine far shorter ones), of which the table reads the last five and the shorter ones, so
each run of the alarm with a filing command copies their loads into
`host-load.sqlite` beside the state file (`--loads`) and drops the ones
older than its known-good time needs. The ticket says to look at the
placement first also when the last runs' median load is at least
`--load-gap` (0.25) higher; the flood ticket has the same medians for each
test. It names how many of the known-good and of the
last runs ran on the machine of the check runs (`--machine`, by default the
name of the machine the alarm runs on, as the history's host column has it)
and whether the CPU time rose with the wall time, by at least half of its
rise. The load is only reported here too. A run whose load is not known
shows `-`: a UI test's (the runner measures none for them), and a run that
had left the profile before the alarm first kept it.

UI tests held together by the file server (mitcad#7482). While the shared
file system pauses, every UI test that runs then waits, on every host, and
the commits of the window did not slow any of them. In mitcad#7476
`ui-gl-reset` (9 s) took 51 s in a check where ten other UI tests on four
hosts were 17 to 42 s late in the same minute, and its usual time in the
checks between. So for each last run of a UI test the ticket has a row with
how late the run was, how many other UI tests of the same check were late with
it, by how much, and on how many hosts. Another test counts when it ran at the
same time, for at least the shorter of the two delays, was at least 30 %
(`--rise`) above its own known-good median, and was late by a third to three
times as much (`--held-like`). The row's last column says how to read it:

- "held together with others": at least five others (`--held-min`) on at least
  three hosts with its own (`--held-hosts`). Look at the file server first: its
  I/O pressure in those minutes, and whether the test took its usual time in a
  check without a pause.
- "slow alone": no other test was late with it. Look at the test, its host and
  the commit window.
- "slow with too few others or hosts to tell": tests late on one host only
  point at that host's load, not at the file server.

When most of the slow runs were held, the ticket says to look at the file
server's pause first, before the commit window (none is given when the runs
fell on a stall or their nodes explain them, below), and the flood ticket
names the tests where that holds. The start of each run by the clock comes from the
history's `ui_runs`; only runs that passed count. It is only reported: the
alarm's rule and limits are the same.

A stall across the hosts (mitcad#7483). The hosts share a file server. When
it stalls, the UI tests running at that moment take longer on every host,
although no code made them slower: in mitcad#7477 a test of 7 s took 16 to
38 s while up to half of the tests beside it, on four hosts, were over their
usual time too. So the ticket of a UI test has a table with, for each of its
last runs, how many of the UI tests running at the same time on any host were
clearly over their own usual time, and the same share in the rest of that
check. The times are the clock times in the history's `ui_runs`. A test's
usual time is its median on that kind of host in the known-good days, and
clearly over it is 30 % (`--rise`) and 8 s (`--stall-seconds`) more. Tests that
were over it in most of the last runs' checks are left out: they are slower by
themselves, as the tests that one commit slowed are, which often run side by
side. A run fell on a stall when at least 5 % (`--stall-share`) of the tests
beside it were over, at least three (`--stall-tests`) on two hosts or more,
and at least three times (`--stall-times`) the share in the rest of the check.
When most of the slow runs did, the ticket says so first and gives no commit
window; look at the file server's load at the runs' start times. The flood
ticket counts each test's slow runs in a stall and names the tests where most
were. A test that is slow beside tests at their usual times is filed with its
commit window. Runs that were held together (above) are often in a stall too:
the ticket then gives no commit window here either, and its held table says
only to look at the file server's pause first.

A stall and the other kinds of tests (mitcad#7552, mitcad#7555). A ctest or a
corpus test that runs in a stall waits like a UI test. In check 2502 ctests of
0.6 s took 10 to 20 s on every host for some two minutes, and five of them were
filed at once as slowed or as slower on another host. So their tickets have the
same table and the same first paragraph. Read them with these differences:

- The history has no clock times for these tests, but the start of each counts
  from its runner's start, the same moment for all tests of one step. So the
  table compares the runs of the same step, and the rest is the rest of that
  step. It gives the earliest and the latest time by the clock the run can have
  started; the hosts' I/O pressure is to be looked at between the two.
- At least 20 % (`--stall-step-share`) of the tests beside the run have to be
  over their usual time, not 5 %. In many checks without a stall 5 to 15 % of
  the ctests beside a slow run are, by the load of busy nodes. Where it was
  20 % and more, their CPU time had hardly risen: they waited.
- Late tests on one full host (the check's own machine beside a build) are no
  stall, also when a test or two elsewhere were late: the limits must hold
  without the host that had the most late tests too.

When most of the slow runs fell on a stall, the ticket says so first and gives
no commit window, as for a UI test. When it was not most of them, but every
other slow run was on a kind of host with too few known-good runs, the stall and
the slower host explain them together: the ticket says that first, names which
run was which, and gives no commit window either. This holds for UI tests too.
In any other case a slow run in a stall is named under the table, and the commit
window is that of a slow run outside it. A test that is slow by itself, or only
on one full host, is filed as before. A run without a start in the history shows
`-`.

A run's own node is no stall (mitcad#7531). Late tests on several hosts do
not say by themselves why a run was slow. In mitcad#7520 `ui-render-image` was
slow in two checks beside late tests on three hosts each. In one of them a
ctest on its node kept 10 cores busy after booking 4.2: that node was full,
although three of the four late tests ran on other nodes. In the other the
file server paused, and five of the six late tests were on the run's own node,
which the pause held longest. So the table of the stalls has two more answers.
"No, its own node was full": a ctest that can have run on that node meanwhile
kept at least `--over-booking` (3) cores more busy than it had booked, as a
mean over the run, so that a test of a few seconds is not blamed for a long
run. "No, mostly its own node": without such a ctest, more than half of the
seconds the tests were late by are of tests on that node; look at what held
it, the file server too. When such runs and those on a stall are most of the
slow ones, the ticket says first which was which and gives no commit window.

A second table names those ctests for each slow run, of the same check and of
the other checks named beside the run. Their starts count from their runner's
start, so it says "yes" only where they overlapped the run wherever that start
lay, and else "may have".

Reading an alarm (mitcad#7329). The busy cores beside count only the same
check's tests, not the compiles on the check's own machine, so look at the
hosts and at the CPU time first. Runs that are slow on the check's machine
alone are a matter of placement: twice the wall and one and a half times the
CPU time of a node. A test whose CPU time rose on calm nodes too runs slower
code: the checks in which it did, against the tickets each of them held
(`checks.tickets` in the history), name the branch, which need not be on
`dev` yet. A test slow on one node alone may have shared it with the check's
UI tests, which the busy cores beside leave out: compare the history's
`ui_runs` on that node with the test's start, and read the placement line in
the run's `report.txt`, which says when the test queue did not answer
(mitcad#7521: a timed test took 46 s instead of 34 s beside seven UI tests).

When half of a check's UI tests took more CPU time, compare each test's CPU
time with its usual one over all checks: a few checks stand out, and what
they alone held is the cause. In mitcad#7581 it was the UI tests' start in
the Floating layout (mitcad#7356): the 3D view is the whole window, about 2.6
times the Docked view's pixels, and 729 of 1429 UI tests took over 1.4 times
their CPU time, `ui-fixed-plane` 64 to 74 s instead of 41 s. The
branch had been in two checks before the ticket's commit window, and the
median over the last three runs hid the rise in the one that had it. Such a
test draws without multisampling when it reads no pixels
([Linux UI tests](#linux-ui-tests)).

A change that raises many UI tests at once (mitcad#7583). When the UI tests'
start became Floating (mitcad#7356), their CPU time rose by a quarter to a
third in every check. Three things were in that number:

- Frames. The view has 2.6 times the Docked view's pixels, so a test that
  draws many frames rose most (`ui-orbit-style` 50 to 115 s of CPU time, a
  frame a drag move; `ui-drag` 30 to 74 s, `ui-print` 62 to 120 s,
  `ui-browser-hover` 94 to 162 s, `ui-sweep` 110 to 200 s, `ui-joint-holder`
  36 to 74 s). Without samples and at half the view's width and height
  (mitcad#7633) a frame costs less, and most of these tests now draw so
  ([Linux UI tests](#linux-ui-tests)).
- Other scripts. A median over the checks before and after mixes versions of
  a test when a branch that shortened it was in some of them only.
  `ui-component-combine` seemed to go from 17 to 88 s: 17 s was its script of
  one start, 88 s the older one of four, which took 50 to 60 s before.
  `ui-orbit-style` had five styles in the older script and three in the newer
  (31 s). Compare runs whose slow steps name the same script lines.
- Rendered views. Cycles traces every pixel of the view, whatever its samples
  for multisampling: `ui-render-lights` 240 to 570 s, and
  `ui-render-section-toggle`, whose render never ends, so that all cores trace
  as long as the test runs, 550 to 1100 s.

A test whose CPU time stayed the same waited (mitcad#7524). Look at its wall
less its CPU time in all its runs on the nodes, the rechecks too, which the
alarm leaves out: when earlier runs waited as long now and then, no commit of
the window made it slower. A test that saves and opens many files in the
build folder does so over the network on a node; its files belong in the
folder the runner makes for the test
([tools/testrun/README.md](../tools/testrun/README.md#temporary-folders)).

Look further back than the known-good runs too (mitcad#7530). After a
`--reset` the known-good time is that of the runs since then, slowed ones
among them. `app.unit-4` was filed for 36 s against 25 s, and that rise was
its hosts' load. But its CPU time had gone from 4 to 22 s two days earlier,
before the reset, in the first check with one ticket's branch. The
`time: <entry point>` lines in the test's log (`testrun/ctest/logs/` in the
check's build folder) named the entry point.

A stall of the file server without any disk wait (mitcad#7568). The check's
machine is also the nodes' file server. In check 2504 most tests on up to
eight nodes were late from 00:44 to 00:49 (87 to 100 % of them in each of
these minutes but the last), and `sldprt.corpus.*` tests of 20 s took 61 to
173 s with about their usual CPU time. The server's I/O pressure was low
(`io_full` 0.0) while its CPU was 99.6 to 99.9 % busy, mostly with the next
bundle's build (`cpu_some` 58 to 69). So look at the server's CPU pressure
in those minutes too, not only at its I/O. The more often a test asks the
file server, the later such minutes make it: fewer files opened, listed and
written in the build tree help it.

What had slowed the 21 tests of one alarm (mitcad#7375), as an example of
reading one:

- 13 ran on the check's machine beside other work and at their known-good
  time on a calm node. The test queue's placement is the cure for those.
- Two were corpus parts dealt anew by check times that no longer held.
- Two had taken over steps from tests that were taken out.
- One waited on the shared file system: its scratch git repositories lay in
  the build folder.
- One ran slower code: a single DRAW case of 99 in its part went from 30 to
  96 s with a new version of one port patch. `draw-seconds.tsv` in the
  test's work folder has every case's seconds, to hold against the stored
  ones beside the cases.
- One was at its usual time. Its known-good runs had been those of bundles
  with a branch that made it faster and was not on `dev` yet.
- One had waited in two checks without more CPU time, in one of them while
  the tests on every node stood still for some two minutes at the same moment,
  and was back at its time in the next two checks.

The files a test left in the build tree show where a slow run waited
(mitcad#7628). `cli.library_threads` took 20 s in one check slot and 7 s in the
other, both with 8 s of CPU time. In the slow run 4.5 s passed between writing
one small script and the design it saved, in the fast one 0.14 s
(`ls --time-style=full-iso` in its folder under `build/dev/tools/cli/`; the
next check overwrites it). Such waits came in earlier checks too (29 to 52 s),
so no commit of the window was the cause. Its files are in the test's temporary
folder now, and it starts `mitcad-cli` less often: a run's own report
(`run --json`) replaces opening the saved design again, and the sizes of one
design are checked in one run.

A busy server alone does not make the tests late (mitcad#7630). From 22 to 28
December 2026, 18,739 node tests ran in minutes with the server's CPU 99 %
busy or more and `io_full` under 1, and their median was 0.99 of the usual
time. Such minutes were stalls about as often as the others (11 of 657 against
23 of 1742). In check 2504 the late tests were held together and then went on
together, and two root compiles ran at once on the server (mitcad#7560). So
do not stop at "the CPU was busy": ask what else ran in those very minutes.

The server's NFS threads (`nfsd`) are meant to run at real-time priority 1, so
that no build makes a node's request wait for a processor (mitcad#7630):
`ps -C nfsd -o cls=,rtprio=` prints `RR 1` for each, `TS -` at the normal
priority. A lower CPU weight for the builds would not do it, since these
threads are outside the builds' control groups, nor a better nice value, since
a kernel with lazy preemption lets a woken thread of the normal class wait for
the next tick whatever its nice value. How long they waited is in the second
number of `/proc/<pid>/schedstat` (ns, since the thread started; the third is
the number of runs): two readings around a stall tell whether the file server
lacked processor time or waited for something else.

The numbers a test measures (mitcad#6366). A passed test's output is only
in its own log, which the next check in the same build folder overwrites. A
line that a test prints as `measured: <text>` (from CMake
`message(STATUS "measured: ...")`) also goes into the check's log at the
step's end, passed or not, as `   <test>: measured: <text>`
(`measured_lines` in the check script, tested by
`repo.check-measured-lines`; not when the step falls back to `ctest -j`).
`cli.library_every_size` prints the wall and the processor time of the answer
that the option choosers of a library part ask for, for ISO 4762's 4800 rows, and
fails when the smaller of the two is over 1500 ms;
a second line has the seconds at the end of each of its parts.
Only a number that someone reads later belongs there.

### The crates' tests and the check lock

A machine's check slots compile one at a time under a lock that the slot
frees when the check's phase file (`MITCAD_PIPELINE_PHASE`) says
`compile-done`. The crates' test build never holds that lock (22.12.2026;
before, in 20 of 34 checks no node took it within 60 s, so it compiled on
the check's machine for up to 20 minutes under the lock, though in 18 of
the 20 a node had the room later in the same build step):

- **A node is asked for as long as the build step runs** (`cargo_ask_node`
  in the check script): one request through the test queue, which keeps a
  node held for it, stopped when the build step ends. The node that takes
  it marks `rust-on-node`.
- **No node by the build step's end:** the check marks `rust-later` right
  after `links-done`, which gives `compile-done`: the lock is free. Only then
  is the crates' build told that the build step has passed (`build_passed`),
  so its `rust-done` never comes in the place of `rust-later`, and it runs on
  the check's machine at the compile gate's check
  priority (`MITCAD_GATE_PRIO=check`), so it yields to the next check's
  build, and starts nothing while a release holds the lock
  (`MITCAD_GATE_HOLD_WAIT=1`). A ctest plan still being made at the build
  step's end holds no lock either; a node is then asked for once.
- **A node lost in the middle:** built on the check's machine at once, at
  the same priority, before or after `links-done`.
- **The build step fails during the wait:** the request ends, nothing is
  built.
- **The ctest step's own crates' test build** (the plan names none, a
  test's fixture brings it) runs at the check priority too, since the lock
  is free by then.

A caller that keeps its lock (no phase file named: a release, a run by
hand) or a cluster switched off gets the older order: a node asked for
60 s, then the build beside the build step at its own priority.

The check says it in one line after its groups:

```
== pipeline: crates' tests: compiled on node-7, which took it after 143 s; the lock's end: compile-done at 17:01:19 (rust-on-node, links-done)
== pipeline: crates' tests: compiled here at the compile gate's check priority (no node took it in 612 s, until the build step had ended); the lock's end: compile-done at 17:01:19 (links-done, rust-later)
```

The self-test `repo.check-step-order` runs these functions of the check
script with stand-ins for the node and the build: no node, a node later in
the build step, a node lost before and after the lock was freed, a build
step that fails during the wait, a late plan, a caller that keeps its lock,
two checks side by side, and a build step whose marks come late. No case
waits for a time: each side goes on when the other has written that it got
there (a phase, a request, its next look at the build step's state), so a
busy machine does not change the order (mitcad#6847). Its files are in the
test's own temporary folder, on the machine it runs on, and not in the
build folder, which a check node reaches over the network (mitcad#7509).

### A slower machine

On a machine slower than the usual development machines (a laptop
processor of 12 threads beside a workstation's 32), tests fail on their
time limits alone, which hides the real failures of its full check. One
factor, `MITCAD_TEST_TIME_SCALE` (a whole number from 1 to 100; default 1,
e.g. 3), makes every time limit of the tests that many times as long
(mitcad#2683):

- **The ctests' timeouts**, set when the build is configured
  (`cmake/TestTimeScale.cmake`, last in the root `CMakeLists.txt`): every
  test's `TIMEOUT` times the factor, a test without one ctest's default of
  1500 s times it, `0` (no limit) as it is; `core.cargo_build`'s first build
  of a cold cargo folder among them. ctest has no factor of its own and a
  test's `TIMEOUT` wins over its defaults, so the factor must be in the
  environment of the configure: the check script's configure step runs
  every time, and a build configured by hand takes it the same way. The
  factor applied is written to `<build>/test-time-scale.txt`; scaling a
  test from another directory needs CMake 3.28 (an older one keeps the
  timeouts, with a warning).
- **The corpus tests' time limits**: each corpus child's limit
  (`MITCAD_CORPUS_TIMEOUT`, `--file-timeout`; `core/tests/parallel_runs.cpp`)
  and the `.f3d` designs' own limits and own-start time
  (`tools/cli/f3d-designs.cmake` with the `time limit:` of the designs' row
  files in `tools/cli/f3d-designs/`, its `SLOWER` times the factor), and
  each `f3d.corpus_designs` part's own deadline 5 s before its scaled
  TIMEOUT (the part's `-DTIMEOUT` times the factor; the runner's
  deadline is checked by `core.parallel_runs`). A design's own budget, its row's `check
  time:`, takes the factor as well: the "slowed" note names a design over
  twice its check time times the factor, and a part out of its time names
  each design's check time with the scaled one ("its check time 482 s,
  1446 s at the time scale 3"). A child that a corpus runner ends names
  its limit with the factor ("was ended after 900 s (--file-timeout: 300 s
  times the time scale 3 of MITCAD_TEST_TIME_SCALE)").
- **The product's own limits a test would run into on the machine's speed
  alone**, only under the variable (a user's environment never has it, so
  nothing changes for users; `mitcad_model::abandon::test_time_scale`):
  the geometry kernel's default time limit of 300 s
  (`abandon::default_time_limit`; a limit set by `MITCAD_KERNEL_TIME_LIMIT`
  or `set_kernel_time_limit` stays as set), and every time of an imported
  item (its 60 s, its own start, half of it, and a thread's sizing offset;
  the import's `Options::time_scale`, which the bridges give for the
  `.f3d`, `.ipt` and `.sldprt` history imports), and the comparison of the
  final bodies with the stored ones (its minute, each body's 10 s, and the
  bodies of the file's own measures' 2 s each and 10 s in all;
  `core/import-replay/src/refs.rs`). An import's
  `--own-start-time-scale` multiplies on top of it, so the `.f3d` designs
  give it their build's factor only. The import's `--hang-limit` stays as
  given: the watchdog's tests pair short limits with fixed stalls.
- **The tests that check their own speed** read it through one helper:
  `tools/test-bundle/test_time_scale.hpp` in C++
  (`CHECK(mitcad::test_time::within(seconds, 8.0, "what"))`, for the C++
  test bundles on their include path, other programs link
  `mitcad_test_time_scale`) and the crate `mitcad-test-time` in Rust
  (`mitcad_test_time::assert_within("what", took, Duration::from_secs(1))`,
  a dev-dependency), and `tools/cli/test_time_scale.py` for the cli
  tests in Python beside it (`import test_time_scale`;
  `test_time_scale.within(took, 1.0, "what")`; checked by
  `cli.test_time_scale` and `cli.test_time_scale_set`). A Python test's
  own timeout inside its ctest's (a run's `subprocess` timeout, an MCP
  reply's wait) is `TIMEOUT = test_time_scale.limit(600)`, so that it
  does not stop a run its scaled ctest timeout still allows
  (mitcad#2683). The cli tests' CMake scripts include
  `tools/cli/test-time-scale.cmake` (`test_time_scale_limit(limit_ms 20000
  limit_text UNIT " ms")`; checked by `cli.test_time_scale_cmake`). A
  limit that fails says which limit applied: "the
  topological check of a face of 40 000 edges took 9.512 s, over its limit
  of 8 s (8 s times the time scale 1 of MITCAD_TEST_TIME_SCALE)". A long
  speed check of work done on the test's own thread measures that thread's
  processor time, `mitcad_test_time::ThreadClock` (`start()`, `took()`,
  `describe()` with both times for the log; mitcad#4671), which leaves out
  the time the thread waits for a processor. It does not leave out a
  loaded processor's lower speed: when every core runs two threads at a
  lower clock, the processor time grows too (a `.sldprt` part's read took
  148 s of processor time and 171 s on the wall clock in a fully loaded
  check, 66 s on the wall clock in a lighter one), so a limit still needs
  room for a loaded machine. Work spread over threads keeps the wall
  time. A new
  speed check uses the helper; a check whose limit must stay below a
  fixed time the test sets up (a cancel that must not wait for a 3 s
  hang) keeps its plain comparison, with a comment that starts "Not
  times MITCAD_TEST_TIME_SCALE" and names that time, so that a search
  finds every limit the factor leaves as written.
- **A full machine** (W-145): with more tests on a node than processors a
  test waits for one, which says nothing of its code, so a test's own
  clock leaves that wait out. In C++ a speed check reads
  `mitcad::test_time::WorkClock` (`tools/test-bundle/test_time_scale.hpp`), a
  clock as those of `<chrono>`: the time between two of its instants is the
  smaller of the wall clock's and the process's processor time, so a limit
  written for the wall clock stays as it is. In Rust it is `ThreadClock`
  above. A cli test takes both times of each script step from the lines that
  `mitcad-cli run` logs with `MITCAD_LOG_TIMING=1` (`Timing script steps[1]
  expect configure: 771.20 ms, processor 760.10 ms`) and holds the smaller to
  the limit (`judge_choosers` in `tools/cli/library-every-size-test.cmake`,
  W-791). None of them counts sleep: how soon something ends that may sleep or
  waits for another thread is measured on the wall clock, and a test that
  hangs asleep is ended by its ctest's `TIMEOUT`. The deadline of
  `mitcad_run_parallel` leaves out the time in which its children waited for
  a processor (`DeadlineClock` in `core/tests/parallel_runs.hpp`, on Linux),
  up to three times the deadline on the wall clock; children asleep wait for
  none and are ended as before. The test runner counts a test's `TIMEOUT`
  alike (`tools/testrun/README.md`, "A time limit under load"); a plain
  `ctest` counts the wall clock. The processor time itself still grows on a
  full machine: by half where another process runs on the core's second
  thread, and threefold was seen on a full node. A check with
  less room than that holds its step against a control step of the same
  process, run before and after it, and leaves the factor out
  (`control_seconds` in `geometry/tests/test_fillet_consumed_strip.cpp`,
  W-655).
- **The check script's own limits**: the UI tests' `UI_TIMEOUT` and the
  layout probe (`tools/test-time-scale.sh`). The log's head names the
  factor when it is not 1:

  ```
  == time scale 3 (MITCAD_TEST_TIME_SCALE): the ctests' timeouts (set when the build is configured), the tests' own speed checks, the corpus children's limit (900 s) and the UI tests' (5400 s) 3 times as long
  ```

  and the test runner's report the same (`Time scale 3
  (MITCAD_TEST_TIME_SCALE): ...`), or that the build's timeouts were
  configured with another factor than its run's (configure again).
- **A UI test's own limits inside the check's**: a test that waits for
  its driver in parts gives each part a limit in wall-clock seconds times
  the factor (it sources `tools/test-time-scale.sh` and calls
  `test_time_scale_read`), not a count of short sleeps, whose real length
  grows with the machine's load. `wait_part` in
  `tools/ui-joint-lib.sh` (mitcad#4686; `tools/ui-joint-holder-test.sh` and
  `tools/ui-joint-holder-reported-test.sh`) is the example: a part over
  its limit prints the step it was in, its slowest driver steps and the
  app's threads.

Set it in the slower machine's environment (`~/.profile`), so that the
configure and the tests see the same factor:
`MITCAD_TEST_TIME_SCALE=3 tools/check-all.sh --full`. Unset, nothing
changes: no timeout is touched, and every limit is as written. A value
other than a whole number from 1 to 100 stops the check script, the
configure and the tests with the reason.

### A fresh configure

`--fresh` passes `--fresh` to the configure step (`cmake --preset dev
--fresh`): CMake drops `CMakeCache.txt` and the top-level `CMakeFiles/` and
configures again from scratch. The rest of the build folder stays: the
objects and Ninja's logs, cargo's builds (`<build>/cargo`,
`<build>/core/cargo-test`), `vcpkg_installed`. What it changes is the
cache: the compiler is detected again and every `find_*`, `check_*` and
`try_compile` result found again. Use it when such a value has to be found
again: the default of an `option()` or cache variable changed (an ordinary
configure keeps the cached value), a find module or a library's location
changed, or the compiler or toolchain did. An ordinary edit of a
`CMakeLists.txt` or `cmake/*.cmake` file needs no `--fresh`: the build
configures again by itself.

The first configure of an empty folder and the later ones have to give
cargo the same environment, or the next build compiles every crate again:
cargo counts the linker in each crate's fingerprint. Corrosion takes the
linker and the build scripts' C compiler from `CMAKE_C_COMPILER`, so the
top-level `project()` enables C beside C++. A language that is enabled only
in a directory after `core/` is known there from the second configure on,
through the cache. `repo.cargo-environment` checks it: a small project with
the same languages and Corrosion, configured twice.

A changed vcpkg port (OCCT's patches, its `portfile.cmake`, the triplets)
needs no `--fresh` either (mitcad#2134). Every configure runs vcpkg's
install (manifest mode): vcpkg hashes every file in the port's folder, so
a changed patch is a new package, which the install builds (through
[the compiler cache](#the-compiler-cache-of-the-vcpkg-ports)) or restores
from the binary cache and puts in place of the old one in
`vcpkg_installed`. The new headers and libraries then rebuild and relink
what uses them; the cached `OpenCASCADE_DIR` names the same folder, and
`find_package(OpenCASCADE)` reads its targets again in every configure.
The check script configures in every run, and `cmake/VcpkgPortDepends.cmake`
makes the overlay ports' files and the overlay triplets configure
dependencies, so that `cmake --build` alone, or `--only build`, configures
again after a port change too. The tests follow the port without it as
well: the test runner's fingerprints of the C++ tests include
`third_party` and `triplets` (`BUILD_FILES` in
`tools/testrun/src/fingerprint.rs`).

### The configure before the build lock

A machine's check slots compile one at a time, under a lock. The configure
compiles nothing when every vcpkg port is installed or in vcpkg's binary
cache, so a caller can run it before it takes that lock, and choose the
tests of a fix round from the new configure's list, before the lock too
(no CMake file registers a test while the build runs). Two options of the
check script are for that (22.12.2026):

- `--only configure --ports-cached`, before the lock: vcpkg's install gets
  `--only-binarycaching`, so it restores a port or fails, and never builds
  one. The option does not stay in `CMakeCache.txt`. After a failure the
  caller configures under its lock as before, where a port may be built.
- `--configured`, under the lock: the configure step is left out (a
  `skipped` row) when `check-logs/configured` names the commit that is
  checked out, else it runs as always. A list in `--only` cannot say this:
  it would switch the scoping of a whole check off.

The ctest `repo.check-configured` checks both with a stand-in cmake.

### Faster builds

- The Linux `dev` preset builds MitCad as Debug but links OCCT's release
  libraries (`MITCAD_OCCT_RELEASE_IN_DEBUG`, default on; not on Windows,
  where debug and release runtimes don't mix). Set it `OFF` to step into
  OCCT. vcpkg's debug OCCT has the same file names, so the release folder
  is also written first in every program's RUNPATH (`CMAKE_BUILD_RPATH`):
  CMake alone orders `lib` and `debug/lib` by the link order, and a library
  added to a test bundle once made its tests load the debug OCCT, three to
  eight times slower (mitcad#7017). The ctest `repo.occt_release_loaded`
  checks the built programs. Cargo's dev profile optimises dependencies at `opt-level = 2` and
  MitCad crates at 1 (`core/Cargo.toml`; the solvers `mitcad-fea` and
  `mitcad-flow`, the analysis mesher and the section model
  `mitcad-airfoil` at 3), with `lto = "off"` (mitcad#3010):
  without it rustc runs ThinLTO between the codegen units of each optimised
  crate, and an incremental build reuses a unit's post-LTO object while its
  imports look unchanged. On the check slots such reused objects named
  symbols that the crate's rebuilt units no longer defined, and test
  binaries and the static Rust library failed to link with undefined
  symbols (`anon.….llvm.…`, drop glue, generic functions of the crate's own
  types), with mold and with GNU ld alike. The release profile keeps its
  settings.
- Without LTO only `#[inline]` functions are inlined from one codegen unit
  into another, and an incremental build makes a unit or two of every module
  (path dependencies such as `third_party/fieldcraft` included). A crate
  that computes a lot over small functions of several modules then runs
  mostly calls: the analysis mesher took two minutes for a lid
  (mitcad#6539). Such a crate gets `opt-level = 3` in `core/Cargo.toml`, a
  vendored one also `codegen-units = 1` (one of ours would compile whole at
  every change), and small functions other crates call in their loops get
  `#[inline]`, as `mitcad-vec3`'s have.
- C++ and macOS Objective-C++ go through ccache when installed (`MITCAD_COMPILER_CACHE`, default
  on). Paths are hashed relative to the checkout, so side-by-side
  checkouts share the cache. MSVC uses `/Z7` (CMP0141) because ccache
  can't cache shared PDBs. vcpkg's port builds, OCCT's above all, go
  through it too ([below](#the-compiler-cache-of-the-vcpkg-ports)). Rust can use sccache with
  `MITCAD_RUST_COMPILER_CACHE` (default on for macOS, off elsewhere),
  disabling incremental compilation only while that cache is active;
  see the [macOS cache setup and limitations](#macos-the-build-vm).
- OCCT comes from the overlay port in `third_party/vcpkg-ports` (patched:
  speed-ups of booleans and the checker, and the fillet's edge overflow,
  mitcad#121, which changes results; see its README), so vcpkg builds it
  from source, debug and release, on
  the first configure of a machine and after every change to the port:
  about 15 min in the WSL distro and 19 min in the Windows VM (both at
  once, vcpkg limited to 12 jobs with `VCPKG_MAX_CONCURRENCY`), with build
  trees of about 5 GB in the distro and 14 GB in the VM. They go to
  `$VCPKG_ROOT/buildtrees` and `packages` unless
  `-DVCPKG_INSTALL_OPTIONS=--x-buildtrees-root=<dir>;--x-packages-root=<dir>`
  moves them (in the VM, under the checkout's `build` folder, which the
  sync keeps), and can be deleted afterwards: every later configure, in
  any checkout, restores OCCT from vcpkg's binary cache (an archive of
  0.3 GB on Linux, 0.55 GB on Windows). macOS builds it the same way.
  A changed patch is a new package, but its build takes most objects from
  ccache ([below](#the-compiler-cache-of-the-vcpkg-ports)).

### The compiler cache of the vcpkg ports

vcpkg's binary cache (`~/.cache/vcpkg/archives`, `%LOCALAPPDATA%\vcpkg\archives`, or
`VCPKG_DEFAULT_BINARY_CACHE`, as `setup-windows.ps1 -Root` sets it)
holds whole packages: a new or changed OCCT patch is a new package hash
and was built from scratch, all of OCCT's translation units, although the
patch changes a few. With `MITCAD_COMPILER_CACHE` on (the default) and
ccache installed, the port builds compile through ccache as well, in the
same cache as MitCad's own C++, so such a rebuild compiles only the files
the patch changed:

- `cmake/VcpkgCompilerCache.cmake`, before `project()` (where the vcpkg
  toolchain installs the manifest), sets the environment variables
  `CMAKE_C_COMPILER_LAUNCHER` and `CMAKE_CXX_COMPILER_LAUNCHER` to ccache.
  Every CMake-based port takes them as its default launcher; ports built
  with Meson or Make do not. vcpkg builds the ports in a clean environment
  on Windows: `VCPKG_KEEP_ENV_VARS` lets these and the `CCACHE_*` variables
  through. The variables are removed again after `project()`, so they do
  not change MitCad's own launcher. A launcher or `CCACHE_*` variable the
  caller set already is kept.
- The binary cache stays valid: vcpkg hashes the triplet, the port's files
  and the compiler, not the environment (only a triplet's
  `VCPKG_ENV_PASSTHROUGH` is hashed), so a package built through ccache has
  the same hash as one built without it, and either restores the other.
  The triplets are not changed.
- The cache key: `CCACHE_BASEDIR` is vcpkg's root, so the paths under it
  (the sources and the build folders in `buildtrees`) are hashed relative
  to the compile's folder, and `CCACHE_NOHASHDIR=1` keeps that folder out
  of the hash, which `-g` would otherwise put in. Every port's build
  folder under one vcpkg root is the same for every checkout, so the debug
  information of a cached object names the right paths.
- vcpkg names a port's extracted sources after the hash of its patch set
  (`buildtrees/opencascade/src/V8_0_1-<hash>.clean`): with a changed patch
  every file would be under a new path and nothing would hit. OCCT's
  portfile therefore moves the patched sources to a folder of a fixed name,
  `buildtrees/opencascade/src/occt`, and builds from there (the sources are
  extracted and patched afresh on every build all the same). Other ports
  keep vcpkg's naming: their patches do not change.
- Each checkout installs into its own `vcpkg_installed` folder, and the
  ports compile against the headers of their dependencies there, under a
  path outside vcpkg's root. A compile with such an include path misses
  ccache's direct mode in another checkout and then hits in its
  preprocessor mode, which leaves include paths out of the key; only a
  file that includes a dependency's header (FreeType and the like) can
  still miss.
- MSVC: vcpkg's Windows toolchain compiles the ports with `/Z7` already,
  which ccache needs, as MitCad's own build does.
- `MITCAD_COMPILER_CACHE=OFF` builds the ports without ccache too.
- Size: OCCT's debug and release objects take several GB of the cache.
  The setup scripts set ccache's limit to 20G where the user set none
  (`CCACHE_MAX_SIZE` in `tools/dev-env/versions.sh`;
  `setup-ccache-windows.ps1 -MaxSize`); `ccache --set-config max_size=20G`
  does it by hand, and `ccache -s` shows the hits.

Measured on a Linux VM (12 cores, ports at 6 jobs, beside another check;
mitcad#2106): OCCT's first build through an empty cache took 1.9 h
(11 139 compiles, 0.9 GB of cache). A second checkout at another path,
with a one-line change in one ChFi3d patch, then rebuilt OCCT in 3 min:
11 131 of the 11 139 compiles hit (99.9 %), 606 of them in ccache's
preprocessor mode, as its `vcpkg_installed` path differed. The other 43
packages were restored from the binary cache both times, as before.

### Building a port chain before the check

A configure whose OCCT port chain (the port folder with every patch) has
a package in vcpkg's binary cache restores it in about 10 s; one whose
chain is new builds OCCT's debug and release libraries first, about 4 min
through ccache on the check machine and longer while other builds run, so a
check of a branch or bundle with a new patch spent up to 504 s in its
configure step. `tools/port-prebuild.sh <checkout>` builds that package
before the check needs it (mitcad#4806): as soon as the chain is known (a
branch with a port patch is ready, a bundle is merged, or while the check
waits for its turn), run it on that checkout, at low priority; the check's
configure then restores the package.

- It is the checkout's own configure with the check's preset (`dev`;
  `--preset` names another), stopped after vcpkg's manifest install by
  `MITCAD_VCPKG_PORTS_ONLY` (`CMakeLists.txt`, right after `project()`):
  the same toolchain, triplet, manifest features and port-build compiler
  cache as a full configure, nothing of MitCad's build.
- Nothing stale can be used: vcpkg keys a package by its ABI hash, made of
  every file in the port folder, the dependencies' hashes, the triplet
  with the compiler's hash, CMake's version and vcpkg's scripts. A
  configure takes a package only when all of these are the same; a chain
  or toolchain that differs in anything builds as before and is then
  cached. So the prebuild must run in the environment the check runs in
  (the same compiler; the preset names the vcpkg root), or it is simply of
  no use.
- Its own vcpkg folders: the ports install into
  `~/.cache/mitcad/port-prebuild/installed` (`MITCAD_PORT_PREBUILD_DIR`),
  kept, so a later run installs only what changed, and vcpkg builds in
  `buildtrees/` and `packages/` there, never in the folders under vcpkg's
  root that a configure running at the same time uses. ccache's base folder
  is that folder, so the compiles have the same relative paths as under
  vcpkg's root and hit the same cache entries. One prebuild runs at a time
  (`lock` there, by `flock`; where there is no `flock`, as on macOS, the
  folder `lock.d`, taken over when the process holding it is gone;
  `--no-wait` exits with 3 instead of waiting). The CMake
  folder and the log are `<checkout>/build/port-prebuild/`.
- `--draw` turns `MITCAD_OCCT_DRAW` on
  ([DRAW cases on the built port](#draw-cases-on-the-built-port)), for a
  check whose configure has it on: the port with its feature `draw` is
  another package than the one without. A preset that sets the option needs
  no `--draw`. Its CMake folder and log are
  `<checkout>/build/port-prebuild-draw/`.
- Its last line says whether OCCT's chain was built and stored, restored
  from the binary cache or installed there already; the check's configure
  step prints the same for its own configure (`configure: OCCT's port chain
  built here (…)` or `… restored from vcpkg's binary cache`), so a log
  shows which checks still built a chain. The ctest `repo.port-prebuild`
  checks the configure it runs and these lines with a stand-in `cmake`.

### Light checks before the build

`tools/light-checks/run-all.sh <worktree> [--base REF]` (mitcad#5410) runs
scripts that read a branch's changed files against its base (`origin/dev`)
and find in seconds, with no build and no app, slips that otherwise fail
a scoped check an hour in: a merge's conflict markers, a key a CLI test
script's command does not take, C++ the release's older GCC refuses (with
`--compile-commands` and `--compiler` or `--build-root`), the API
reference's section names, links, sizes and command entries as
`model_reference` reads them, an external query without its purpose, an
external command without its JSON Schema (with a warning for a command
whose fields a branch changed without its schema), a UI
script's window size the test driver refuses, a Linux UI test that leaves an
earlier run's design locks in its fixed folder, a layout command without a
toolbar label source or an English short label wider than the room under
its icon, a design row that fails on purpose, a ticket named in a heading
or text of the API reference, and a translated toolbar label of a changed
catalogue wider than that room (measured in the interface font's own
metrics, as the label test draws it), a CMake script that uses
`IN_LIST` or includes `slow-steps.cmake` without a
`cmake_minimum_required`, a settings key of the application without a
class in the settings catalogue, a UI test's "this was not logged" check
that can pass although the line is there (`tail … | grep -q … && ui_fail`
under `pipefail`; `ui_expect_none` is the form to use), a file outside
`core/` that a crate's tests open without `READS` in their registration,
a geometry kernel of a test's own beside the mock kernel,
a shared header of the geometry tests that brings the whole geometry
API, or any MitCad header into the checks the port's tests include,
a `.rs` file below a crate's `src/` that no `mod` line names, whose
tests would never run, and a Linux UI test that makes a project or a
component library in the build folder, where each of its files waits for a
check node's file server.
Four of them (mitcad#6777, mitcad#6881, mitcad#7158) read what would not compile, link or
configure: a path that leads nowhere, a struct literal without a field, a name
or a test's name twice, a call in the old way, a missing header or `use`, a
`match` without a variant, a field or tuple in the shape it had before dev
changed it, a `#[path]` line without its module, the properties of a test that
is not there; in C++ also a helper beside a namespace of its name, a function
sought in the wrong namespace, a comma in braces that parts a macro's argument
and a raw string longer than MSVC takes; and a test that expects a plain space between a number and its
unit where the program shows U+00A0.
After the last merge of a bundle `run-all.sh <worktree> --merged [--head
REV]` reads the same on the merged tree and names the two branches of each
finding.
Each prints
`file:line: what is wrong` and exits 1 on a finding (3 and a `WARN` line
with warnings only, no failure); `--all` checks the whole tree. What each one reads and why:
[tools/light-checks/README.md](../tools/light-checks/README.md). Each has
its fixture test, the ctests `repo.light-checks-<name>`.
They run two at a time at the lowest priority. The slip checks keep
an index of the trees' words in `~/.cache/mitcad/light-checks`, for every
worktree of the machine, so that a run reads only what no run has read; it
may be deleted at any time.

## Code conventions

- Code, comments, UI texts, docs and commit messages in English.
- C++17, warning-free with MSVC `/W4` and GCC `-Wall -Wextra -Wpedantic`,
  no compiler-specific constructs, no Windows path assumptions; builds and
  runs on Windows, Linux and macOS.
- Every source file starts with an SPDX line (`// SPDX-License-Identifier:
  MIT` or `# ...`), checked by `tools/check-spdx.sh`.
- Narrow strings (`std::string`, `char*`, paths) are UTF-8 on every
  platform. On Windows a new executable gets the UTF-8 code page with
  `mitcad_utf8_code_page(<target>)` (`cmake/Utf8CodePage.cmake`), so that
  its `argv` and file names are UTF-8 too. `cli.non_ascii_paths` checks
  the command line tool's paths, `app.ui-windows-hangul-paths` the app's
  (open, save, Save As, Open… and the drawing's exports in a folder and
  under file names in Hangul, on the VM's non-Korean locale, mitcad#4011).
- A `QSettings` key never uses the group `general` (in any case): an INI
  file (the settings on Linux) writes it as Qt's `[%General]` section and
  reads it back as `General/...`, so the value is lost after a restart
  there (mitcad#1190). Give the setting a group of its own.
- Match the surrounding style and comment density.
- Terms (project, design, component, occurrence, body), the names of
  controls and the style of every user-facing text (capitalization,
  ellipsis, American spelling, messages, severity, colors) follow the
  [UI conventions](ui-conventions.md); the ctest `repo.ui-strings`
  checks what a pattern can (retired words, Title Case's short words,
  "×" and "°", AppKit texts through `tr()`, the core's `'{x}'` quoting,
  and British spellings, also in the model's message templates and in
  the string literals of the geometry's sources, mitcad#7228, and of
  `core/mcp/src`, mitcad#7233). It reads a dozen files at a time: the
  check nodes open them over a network file system (mitcad#7684). A
  tool's description in `core/mcp/src` names a stored value in quotes
  (`"mitre"`): a quoted word keeps its spelling there.
- The chrome's look (spacing on a 4 px grid, the two corner radii
  `kCardRadius` and `kControlRadius`, type sizes, the top bar, the toolbar
  panel's one height, cards, the bottom bar, buttons and states) follows
  the [UI conventions](ui-conventions.md) and [shared controls](ui/window.md).
  The standard and its appendices are read-only for feature and fix work.
  Report gaps separately. Update product documentation when behavior changes.
- An error, warning, refusal or notice a person reads never names
  topological names (`E{…}`, `V{…}`, `F3:side(…)`, `F1:top`), sketch
  region keys (`r{…}`), internal ids (`k5`, `p15`, `F57`, `F2.b0`, a
  component's `C2`, an occurrence's `O3` or path `O1/O4`) or
  coordinates ([Feedback](ui/feedback.md#explain-and-locate), mitcad#1612).
  Write it in words and put the place into the error's places and the names
  into its detail for agents:
  in the model `notice::FeatureError::new(message).at(place).with_detail(…)`
  (or `notice::placed`), in the geometry `placed_error(message, detail,
  places)` (`mitcad/geometry/user_error.hpp`). The application shows a
  notice's `message` or `userText(…)` of an error, never a model `error`
  string as it is. The model's tests assert it (`user_text_leaks`) and the
  ctest `geometry.user-text-scan` refuses thrown text in
  `geometry/src/*.cpp` that names an edge or a face, or prints a point,
  outside `placed_error`. The 3D sketches' sources (`core/sketch/src/spatial*.rs`,
  `core/model/src/features/spatial_*.rs`, their document and api files) are
  scanned likewise by `core/model-tests/api/src/sketch3d_user_text_tests.rs`
  (mitcad#1644): a message that puts an id or a source into its text is
  refused unless `notice::said`, `said_at`, `said_after` or
  `said_around` pairs it with plain words.
- A log line of the application that writes a design's, project's,
  component's or file's name marks it for the reports' masker:
  `logname::design(name)`, `project`, `component`, `file`
  (`app/mcp/LogNames.hpp`), in a statement with `noquote()`. The log shows
  the name as before; a report's log has `<file>`, `<project>` or
  `<component>` there. An error's words and a message shown to the user go
  into `logname::text`, as they can hold any of them, also when a function,
  a member or a parameter gave them back (`lastError()`, `result.error`,
  `e.what()`; mitcad#7045, mitcad#7046, mitcad#7048). The light check `log-names` finds a line without the mark
  ([log-names.md](../app/command-notes/log-names.md), mitcad#6885).
- A color the user sees is a role of the role table
  (`themeColor`, `viewColor` in `app/framework/Theme.hpp`), never a
  literal: the ctest `repo.ui-colors` (`tools/ui-colors-check`) fails on
  a hex color or a `QColor(r, g, b)` in `app/` outside the table and its
  recorded exceptions (`kAllowed`, each with its reason).
- A list or tree (`QTreeView`, `QTreeWidget`) takes its indentation from
  `panel::setCompactIndentation(view, kind)` in
  `app/framework/PanelTree.hpp` (a tree, a grouped list or a flat list),
  never the style's default or a number of its own: the ctest
  `repo.tree-indentation` (`tools/tree-indentation-check`) fails on a
  view made without it ([UI conventions](ui-reference/lists.md#6-lists-and-trees)).
- Every user-facing text goes through `tr()` (or
  `QCoreApplication::translate`, `QT_TRANSLATE_NOOP`), so that the
  interface languages can translate it; log lines, JSON keys, ids and file
  names stay `QStringLiteral`. A text is one whole sentence with
  placeholders (`tr("%1 of %2")`), never glued from translated pieces, and a
  count uses Qt's plural forms (`tr("%n body(s)", nullptr, n)`). The
  catalogues (`app/translations`, Qt's Linguist tools from the Qt the build
  uses) are refreshed with the target `update_translations`, and
  `repo.translations` checks them ([translations.md](translations.md)).
- A tooltip says in one short line what the control is or does: a
  command's (`CommandDef::tooltip`, the ribbon and the menus) at most 80
  characters, an input's or any other control's at most 100. No usage
  instructions, no parenthesised asides, no lists of exceptions; a short
  shortcut hint ("Place timber members (Enter places)") is allowed and
  counts. The detail goes into the [user guide](user-guide.md). The ctest
  `repo.tooltips` (`tools/tooltip-check`) checks the lengths in `app/`, also
  in the rows of an array of structs, that no range stands in parentheses
  ("from 0 inside to 1 outside", not "(0 to 1)"), that no key's name is
  written into one ("(%1)" with `QKeySequence::NativeText`, not "(Home)" or
  "(Shift+click places)", mitcad#7256;
  [Keys named in texts](../app/command-notes/key-names.md)), and in
  the files its `kKeptTogether` lists that no ordinary space stands between a
  number and its unit (`\u00a0` keeps them on one line, mitcad#6613).
  `repo.tooltips`, `repo.ui-colors` and `repo.tree-indentation` read a dozen
  files at a time: the check nodes open them over a network file system
  (mitcad#7692).
  Every command panel row has a tooltip (`InputDef::tooltip`): the ctest
  `repo.panel-tooltips` (`tools/panel-help`, mitcad#4943) lists the rows
  without one; its exceptions are in
  [the panel reference](ui-reference/field-actions.md#command-panels-the-title-rows-help-and-the-rows-tooltips).
- The user guide's table of contents is written by
  `tools/check-guide-contents.py --write`, never by hand: after adding,
  renaming or moving a `##` or `###` heading, run it; check-all's step
  `guide` fails until the table matches.
- The user guide is one file per chapter (mitcad#5699): GitHub shows no
  Markdown file above a size limit, and Help › User Guide and the command
  panels' Help buttons open the guide there. `docs/user-guide.md` is the
  start (the introduction and the table of contents, nothing else); each
  `##` chapter is a file `docs/user-guide/<chapter>.md` that begins with a
  line linking back to the start and then its `##` heading. A new chapter
  is a new file (the table of contents lists it at its end; move its row
  where it belongs, `--write` keeps the table's order). A link into the
  guide names the chapter's file: `user-guide/sketches.md#constraints`
  from `docs/`, `#anchor` within a chapter, `other-chapter.md#anchor`
  between chapters, and `../images/…`, `../cam.md` for what is beside the
  start. Each file stays under 500,000 bytes (`repo.guide-size`); split a
  chapter that grows past it. The panels' Help buttons find a section's
  chapter by themselves (the build's table of headings,
  `app/commands/guide-chapters.cmake`), so moving a section between
  chapters needs no change in the app. A branch made while the guide was
  still one file is carried over by
  `python3 -I tools/user-guide/split-guide.py`: when a merge conflicts in
  `docs/user-guide.md`, take that branch's one-file guide as
  `docs/user-guide.md` and run the script. It writes the chapter files, the
  start with its table and the links of other Markdown files into the
  chapters the same way every time, as the split was made, and refuses a
  guide that is split already (its self-test: the ctest
  `repo.guide-split-self-test`).
- Dialogs, message boxes and menus go through `app/framework/Dialogs.hpp`
  (`execDialog`, `openDialog`, `sheetWarning`, `execMenu`, ...), never Qt's
  own `exec()`, `open()` or static dialog functions. A design can close
  while its menu is open (mitcad#3341): `execMenu` then returns nullptr
  and `menuReleased` is true for it, the closing window no longer owns the
  menu, and code after `execMenu` leaves its owner alone (a `QPointer`
  check), which may be gone. A closed document window or frame is deleted
  with `deleteAfterMenus`, never `deleteLater` directly (mitcad#6568): it
  goes once every `execMenu` running for a menu of it has returned, not in
  the menu's own event loop, where the functions below still have stack
  objects that are the window's children. A design replaced in its window
  (`MainWindow::installDocument`) closes its open menus too. (With the AppKit frontend paused,
  `repo.native-coverage` and `native-coverage.txt` are not checked; they
  return with it, [coverage](native-macos-ui.md#coverage).)
- Metric defaults everywhere ([architecture](architecture.md#units)).
- A dialog that holds its form in a scroll area uses `FittingScrollArea`
  and sizes itself with `fitWindowToContents`
  (`app/framework/FitToScreen.hpp`): `QScrollArea`'s own size hint stops
  at 24 text lines and `QWidget::adjustSize` at two thirds of the screen,
  so the dialog would scroll although the screen has room. The scroll bar
  is for a screen too low for the form. A dialog that works out the size
  it wants itself (Send Feedback, as tall as its contents' minimum) caps
  it with `fitWindowToSize` instead of resizing to it directly.
- Vector arithmetic on `[f64; 3]` comes from `core/vec3` (`mitcad_vec3::{add, sub, dot, cross, norm, unit, …}`), never from a private copy in a module; where a caller must keep a cut-off or a division by the length it has always had, use the named variant (`unit_above`, `unit_div`, `unit_div_above`). The same holds for `[f64; 2]` with `mitcad_vec3::vec2` (`perp`, `lerp` and a scalar `cross` besides; the 2D length is `hypot`). The order of the floating-point operations there is part of the contract.
- Rust first for new code of our own: new logic we write ourselves goes
  in Rust (`core/`), on what the `Kernel` already gives (meshes, faces,
  edges, distances), rather than as new C++ code. Mesh analyses,
  classification, arithmetic and bookkeeping over shapes belong in Rust.
  What OCCT already provides (exact B-rep construction, booleans,
  fillets and blend surfaces, sweeps, exact intersections) is called
  through the C++ facade, not reimplemented in Rust; existing C++ is not
  rewritten just because it is C++. A port patch to OCCT
  (`third_party/vcpkg-ports/opencascade`) only when nothing else works.
- New geometry operation: a `Kernel` method with a default
  `Err(Unsupported)` in `core/model-base/src/kernel.rs`, grouped by family;
  bridges per family (`core/ffi-kernel/src/kernel/<family>.rs`,
  `core/cpp/bridge/<family>.{hpp,cpp}`, `geometry/src/<family>.cpp`).
  The trait and the data it takes and gives live below the model's core
  in `mitcad-model-base` (mitcad#777): a type a `Kernel` method uses goes
  there too (the model re-exports it at its usual path), and its methods
  that need the core stay in the model as an extension trait. The mock
  kernel's side goes into `core/model-testkit/src/lib.rs`.
- New plain data or helpers that need nothing of the model's core (ids,
  names, specifications, value types): into `core/model-base`, re-exported
  by the model; the rest into `core/model`.
- New calculations and tables that know no document and no feature (mesh
  and point cloud tools, materials, print profiles, standard parts' sizes,
  tooth and thread profiles): into `core/model-leaves` (mitcad#6408), at the
  path the module would have in the model, which re-exports it with one
  `pub use mitcad_model_leaves::...` line. Not on `mitcad-sketch`: plane
  curves come from `mitcad-geom2d`.
- A new command of the document that nothing in the model calls and that
  needs no private part of the document: into `core/model-commands`
  (`mitcad-model-commands`, above the model, below the api, mitcad#6410),
  so that an edit of it does not compile the model again. A file there is
  the document's methods as an extension trait, `<File>Commands` (public,
  one line in the crate's `prelude`) and `<File>Ops` (the crate's own, one
  line in `ops`), with `<File>StateCommands` and `<File>StateOps` for
  `DocState`; its unit tests stay beside it (`core.model_commands`). A new
  method needs its signature in the trait. The crate reads the model at the
  paths the model has (`crate::features::…`, `crate::document::…`): what is
  not the model's API is listed in
  `mitcad_model::internal::for_model_commands` and in the module of the
  same name in the crate. A command belongs in `core/model` when a feature,
  the recompute, the design file or another command there calls it, or when
  it keeps an invariant of the document that nothing outside may see: do
  not open a private part of the document only to write a command above it.
  When something in the model starts to need a command that is above it, its
  file moves back.
- Sketch code (2D geometry, constraints, the solve, regions, projections,
  offsets, patterns, texts, SVG, the sketch edits and the sketch
  definition `SketchDef`): into the crate `core/sketch` (`mitcad-sketch`,
  below the model's core, mitcad#780), which the model re-exports as
  `mitcad_model::sketch`; what needs the document (the sketch feature's
  references, checks against the timeline and evaluation) into
  `core/model/src/features/sketch.rs`. A type the sketch needs from the
  core moves down into `core/model-base`. A sketch command goes into the
  api's `sketch.rs`.
- New feature: a module in `core/model/src/features/`, registered in
  `features/mod.rs`, documented in the API reference's topic file of its
  subject (`core/model-api/src/reference/<topic>.md`, listed in
  [reference/README.md](../core/model-api/src/reference/README.md)): a new
  section at the end of that file (see
  [The API reference's topic files](#the-api-references-topic-files)). Its
  `map_params` comes from `map_params!` (`features/mapping.rs`) when every
  value maps under its field's name; the fields are listed in the order
  the values are visited ([Adding to the
  API](../core/model-api/src/reference/core.md#adding-to-the-api)). UI
  commands: a new section is a file of its own,
  `app/command-notes/<name>.md`, listed nowhere
  ([its README](../app/command-notes/README.md)), so that branches that
  each add one do not conflict (mitcad#6632). The older sections stay in
  [app/COMMANDS.md](../app/COMMANDS.md),
  [COMMANDS-2.md](../app/COMMANDS-2.md) and
  [COMMANDS-3.md](../app/COMMANDS-3.md), which change only where one of
  their sections is edited.
- New command or query: a variant of a `named_enum!` enum
  (`core/model-api/src/dispatch.rs`) with its name on the wire; a family
  with an enum of its own is one row of its subject's `families`, and a
  query of a subject with a file of its own is answered there
  (`core/model-api/src/parts/<subject>.rs`; [the bridges'
  crates](architecture.md#the-bridges-crates)).
  The api is a crate above the model (`mitcad-model-api`), so its methods
  on `Document` are extension traits: a file's methods go into its
  `<File>Api` (public), `<File>CrateOps`/`<File>Ops` (the crate's) or
  `<File>Local` (the file's own) trait; model items it needs are `pub`,
  and those that are not the model's API are re-exported by the model's
  `internal` module (`mitcad_model::internal::<module>`, mitcad#811),
  where the api names them; their definitions stay `#[doc(hidden)]` or
  in a private module. Every split crate does the same: what another
  Mitcad crate needs of it but is not its API is under its `internal`
  module, so that its root and documented modules show its API alone.
- BUILD: the planning of the BUILD commands (placing, connecting, timber,
  frames, junctions, the cut list) goes into `core/model-build`
  (`mitcad-model-build`, above the model, below the api), so that a
  planning edit does not recompile the model; its methods on `Document`
  are extension traits (`<Block>Build` public, `<Block>CrateOps` the
  crate's; `mitcad_model_build::prelude`). What the design file keeps of
  BUILD (sources, records, the libraries' `build` blocks) and what the
  features use stays in `core/model/src/build/`; the BUILD tests go
  into `core/model-tests/build-*`.
- CAM: a command or query of the document's CAM goes into
  `core/model-cam` (`mitcad-model-cam`, above the model, below the api,
  mitcad#6409), so that a change in it does not compile the model; its
  methods on `Document` are extension traits (`Cam<File>Commands` public,
  `Cam<File>Ops` the crate's; `mitcad_model_cam::prelude`), a new method
  in the trait and in its `impl`. What the design file keeps of CAM (a new
  field of `CamState`, an operation or a tool, and its check) goes into
  `core/model/src/cam/`, a toolpath or a post into `core/cam`. The light
  check `model-layers` finds a CAM command in the model. Tests through the
  api go into `core/model-tests/cam`, the crate's own beside the code
  (`core.model_cam`).
- Design comparison (`diff`): `core/model-diff` (`mitcad-model-diff`),
  above the model; model items it reads that are not the model's API
  come from `mitcad_model::internal`; its tests go into
  `core/model-tests/files-designs` (`diff_tests.rs`).
- Drawings: what a design file keeps of a drawing (a new stored field and
  its check) goes into the model's `core/model/src/drawing/` (`def.rs`,
  `annotate_def.rs`, `tables_def.rs`, `template_def.rs`); its layout on
  the sheet and the writers into the drawing crate `core/model-drawing`
  (`mitcad-model-drawing`, above the model, re-exporting the model's
  drawing types under the same paths); a drawing command into the api's
  `drawing*.rs`.
- New tests: a test that drives the model through the JSON api goes into
  the test crate of its area under `core/model-tests/` (a small crate per
  area, ctest `core.model.<area>`; [README](../core/model-tests/README.md)),
  so that adding it recompiles only that crate; a new area is a new crate
  there, a member in `core/Cargo.toml` and a `mitcad_cargo_test` in
  `core/CMakeLists.txt`. Tests of the model's own code that do not need the
  api stay in `core/model` (`core.model`), the api's unit tests in its
  files (`core.model_api`), the base's in its files (`core.model_base`),
  the drawing layout's in its files (`core.model_drawing`), the CAM
  commands' in theirs (`core.model_cam`), those of the commands above the
  model in theirs (`core.model_commands`), the sketch's
  in its files (`core.sketch`). The bridges' crates (`core/ffi`,
  `core/ffi-kernel`, `core/ffi-parts` with the crates in it,
  `core/ffi-queries`, `core/ffi-commands`, `core/ffi-imports`) have no test
  binary (mitcad#4433): their programs
  link only with the C++ bridge and OCCT, so a `#[test]` there never
  runs. Logic of the bridges that a unit test checks goes into a crate
  below them, with its test (the private file of `model_import`'s inline
  bytes is `mitcad_mcp::model_import`'s, tested in `core.mcp`); the
  bridges themselves are tested through the application build (the C++
  bridge tests, `cli.*`, the UI tests).
  Shared fixtures: the model's `testing` (the mock kernel, the crate
  `mitcad-model-testkit`) and `test_support` (the block document, feature
  definitions, face and edge names) under its `testing` feature, and
  BUILD's test library in `core/model-tests/support`. A test's own folder is
  `testing::TempFolder`, which removes itself; a test that inserts a point
  cloud with All Points holds a `test_support::PointDataFolder` (the point
  data folder is the process's, mitcad#7271).
- A test crate stays small enough to compile in parallel (mitcad#2867):
  a few thousand lines, split by topic into a new crate when it grows
  past that. rustc compiles one crate mostly on one core, so the Rust test
  build (`core.cargo_build`) ends when its largest crate is done; at its
  end only a few large test crates were left, each on one core, the rest
  of the machine idle, and more cargo jobs did nothing. What makes a test
  crate slow is mostly what it compiles for its own types, not its lines:
  the model and the api are generic over the kernel, so each kernel type
  a crate uses compiles the whole api for it again. The api for the mock
  kernel is therefore compiled once in `core/model-tests/support`
  (`api.rs`) and shared by every test crate (each depends on it and names
  it with `use mitcad_model_tests_support as _;`, without which rustc
  does not load it). A test has no kernel of its own: what it needs of one
  is a setting of the mock kernel, off by default (mitcad#6630; the light
  check `test-kernels` refuses another `impl Kernel for`). Helpers shared
  by tests of two crates go into `core/model-tests/support`, not copied.
- The same shared instances serve the unit tests of `core/model-api`,
  `core/vcs` and `core/import` (mitcad#3741): each has
  `mitcad-model-tests-support` (the import also
  `mitcad-model-tests-support-import`, the replay for the mock kernel)
  among its dev-dependencies and names it in its test module, so that its
  test build compiles its own crate but not the model, the api or the
  replay for the mock kernel again. The instances are a chain of small
  crates (`support-queries`, `support`, `support-import`), each compiling
  only what the one below it lacks, so that none of them needs as much
  memory as one crate with all of it; the application's instances for
  the OCCT kernel are split the same way (mitcad#6633,
  [architecture.md](architecture.md#the-bridges-crates)). The model's own unit tests cannot
  share them (a crate compiled as a test makes its own types); its test
  build is kept smaller by building the model without debug information
  in the `test` profile (`core/Cargo.toml`: a panic's message keeps its
  file and line, a backtrace's frames in the model lose theirs) and,
  since mitcad#3754, without optimisation (`opt-level = 0`): the
  optimiser's work on the whole model held most of that build's 7-9 GB.
  The model's own code then runs slower in every crate's tests (the
  generic document code of the model-tests crates is compiled at their
  own opt-level in `support`); the results are the same, and the
  application's builds keep their profiles.
  [core/model-tests/README.md](../core/model-tests/README.md) has the
  details.

### The API reference's topic files

The model API reference (what `model_reference` answers over MCP and what
the generated API reference publishes) is one Markdown file per topic in
`core/model-api/src/reference/`
([reference/README.md](../core/model-api/src/reference/README.md) lists
them and what each holds; mitcad#5291). `core/mcp/src/lib.rs` embeds them
in that order, one literal `include_str!` each (`REFERENCE_FILES`), so
that `core.mcp`'s tests run again when one changes.

- A new command, query or feature type, or a new section about one, goes
  at the end of the topic file of its subject. Appending at the end keeps
  a merge of two branches that both added sections a "keep both".
- A heading is as long as its reader needs: the contents
  `model_reference` answers with give the `##` headings by topic and a
  topic's `###` headings when asked, in pages when they grow long
  (mitcad#7889; [mcp.md](mcp.md#look-up-the-reference)).
- No check limits the headings' total length (mitcad#7889), so shorten or
  remove none to make room; leave detail to the section's text all the
  same. A heading that only names a command or a query goes one level below
  its topic's level-3 heading (`####`): the contents' `commands` and
  `queries` list the names already, and the name still finds its section.
  `core.mcp` refuses two more things in a heading: a part between commas,
  colons or "and" that is just a feature type's name ("… and Fillet") when
  the type has its entry elsewhere, and words of history ("before 0.97").
- A new heading is listed nowhere else. `tools/reference-move/manifest.tsv`
  holds the headings of the old files and their topics, and gets no rows for
  new ones (mitcad#6632). `core.mcp` checks that a heading that has a row
  there (the same title and level) is in its row's topic, so a new section
  takes no title of another topic's old one ("Material classes", not
  "Classes"); that every link to a heading of the reference
  resolves (it reads every text file of the tree, a dozen at a time: the
  check nodes open them over a network file system, mitcad#7436) and that
  every section the tools' descriptions name
  (`model_reference {"section": …}`) exists; also that every name
  `model_reference` permits has exactly one main entry (a command's or a
  query's one table row, a feature type's one heading that lists it) and
  that no heading or text of the reference names a ticket.
- The old files `core/model-api/src/commands.md`, `commands-2.md` and
  `commands-3.md` are gone (mitcad#5290); a link to them fails
  `core.mcp`'s link test. A branch made before the move that appended a
  section to one of them brings the file back in its merge (keep the
  branch's file in the modify/delete conflict): run
  `python3 -I tools/reference-move/move.py`, which moves the section to the
  end of its topic file (add its heading to `manifest.tsv` first, with the
  old file as its source) and
  rewrites the links to it, then `git rm` the file. A branch that changed
  existing text there makes that change again in the topic file.
- [tools/reference-move/README.md](../tools/reference-move/README.md)
  says how the move works and how it is run again on a newer `dev`.

### Port patches to OCCT

MitCad's patches to OCCT (`third_party/vcpkg-ports/opencascade`, described
in [its README](../third_party/vcpkg-ports/README.md)) are not sent to
OCCT: its contributor agreement makes that too much work for each patch.
They are held to the bar of OCCT's own contribution policy anyway
(section 1 of `.github/copilot-instructions.md` in the OCCT repository,
"fix the cause, not the symptom", and its section 5 on containers),
mitcad#1986:

- **The cause, not the symptom.** A patch's header names the case, the
  symptom and its origin, and the patch changes the code that produces the
  wrong result. No retry loops, no forced success, no healing of a result
  that was built wrong.
- **No swallowing catches.** Added code has no `catch (Standard_Failure)`
  that leaves the operation looking successful. Where a callee reports its
  own failure (`IsDone`, a status, `StdFail_NotDone`), the patch tests that
  and returns the operation's failure; where it throws, the patch catches
  that one class at that call and fails the current operation. A broken
  invariant is traced back to its origin and fixed there. An optional
  improvement that falls back to the old result is guarded by the exact
  condition under which it is valid, not tried and ignored. The header says
  which of these each handler is.
- **A regression test per patch.** Each patch has a `Test:` paragraph, on
  its page `third_party/vcpkg-ports/docs/patches/<patch>.md`
  ([Adding a patch](../third_party/vcpkg-ports/README.md#adding-a-patch))
  or, without a page, in its section of
  [opencascade-patch-tests.md](../third_party/vcpkg-ports/docs/opencascade-patch-tests.md)
  (not in its header, which only points there: a header change rebuilds
  OCCT on every machine, mitcad#2133),
  naming a MitCad test (`geometry/tests/port/p<number>-<topic>.cpp`, ctest
  `geometry.port.<number>`, or an older test of `geometry/tests`) on a small
  synthetic body, not a stored model, that fails for the patch's reason
  without the patch and passes with it, with the nearest boundary cases and,
  where a shared algorithm changed, one other caller. A patch whose only
  effect is speed names the bound its test checks, or says
  `Test: none, because ...`. OCCT's own test cases are not copied into
  this repository.
- **Derived tolerances.** A tolerance or limit a patch adds is derived in
  the header from the cause (the measured deviation and a stated margin);
  the test has a case just inside and one just outside it.
- **General conditions.** A patch's condition is the general geometric one,
  stated in the header and tested on a second geometry beside the reported
  case; where it is only the case, the header says so.
- **OCCT's containers.** Code added to OCCT uses NCollection and
  TCollection types, not the standard library's owned containers and
  strings; interfaces to MitCad's own code stay as they are.

A patch file keeps its number and its place in `portfile.cmake` when it
changes; after a change the port gets the checks of any port change (the
scoped check of the machine's platform), and the failing-before proof of a
new test is one run of it against the port with and without the patch.
`tools/occt-port-proof.py <number>...` makes that run on Linux: it
reverts each patch at the port's tip in a scratch OCCT tree, rebuilds the
changed libraries (and the MitCad tests that include a changed OCCT
header), runs the ctests the patch's `Test:` paragraph names against
them, and writes the table
[opencascade-before-after.md](../third_party/vcpkg-ports/docs/opencascade-before-after.md);
`--update-tests` (formerly `--update-headers`) then records each verdict
in the paragraph's proof sentence, on the patch's page or in its section of
[opencascade-patch-tests.md](../third_party/vcpkg-ports/docs/opencascade-patch-tests.md).
A patch that does not revert at the tip (later patches change the same
lines) is shown at its own place in the chain with `--in-chain`: OCCT with
the patches before it and with the patches up to it, the MitCad tests
built against each state's headers, a later patch carried onto both only
where the MitCad code needs the API it adds: its declarations, with the
functions it adds whole where a test calls one of them, or the whole
patch; the patch's own declarations before it where those carried build
on them; and the later patches its `Test:` paragraph says the test needs
(mitcad#2310; `--jobs` workers, resumable;
`--table-verdict` takes the patches by their verdict at the tip).
The tool writes only the pages, that document and the table, never a `.patch` file, so a
proof run or a test note leaves the port and its hash as they are (no OCCT
rebuild); a patch header that has a `Test:` paragraph again is reported.
`--list` shows the ctests each patch names. Where several patches share a
number, each is given by its file's name without `.patch`, runs alone and has
its own result; the bare number is an error that names them.
The scratch OCCT is linked as the port links it on Linux
(`-Bsymbolic-functions`), and the programs a ctest's command hands on (the
`mitcad-cli` of a `cli.*` test run through a CMake script) are built with
the tests, so that a design's narrow test runs the current program against
each state's libraries (mitcad#5559).

A changed port patch is checked with the Linux build root's GCC (13) by
check-all's `root-compile` row ([the check script](#the-check-script)),
which compiles the OCCT files the patch touches, before a release builds
the port with it: GCC 15 accepts an OCCT handle of a derived class
copy-initialized as a handle of its base, GCC 13 refuses it (use direct
initialization). When a merge
brings other port patches with it, apply the whole patch chain before
publishing.

### DRAW cases on the built port

OCCT's test program DRAWEXE, a Tcl interpreter with commands for shapes, can
be built with the port (mitcad#7077) and runs scripts on the very OCCT the
build links: the same patches, options and compiler. Linux only, and off by
default: `-DMITCAD_OCCT_DRAW=ON` (or the variable in a preset of your own,
`CMakeUserPresets.json`) turns it on; no platform and no shipped preset does.
Without it the port's package is as before, no Tcl is looked for, and the
tests that need DRAWEXE are skipped.

- It needs Tcl/Tk 8.6 with its headers from the system, as vcpkg has Tcl 9
  only: on Ubuntu 24.04 and 26.04 the packages `tcl8.6-dev` and
  `tk8.6-dev` (`tcl.h` and `tk.h` in `/usr/include/tcl8.6`,
  `libtcl8.6.so` and `libtk8.6.so` in `/usr/lib/x86_64-linux-gnu` or
  `/usr/lib/aarch64-linux-gnu`). `-DMITCAD_TCLTK_ROOT=<prefix>` names
  another prefix than `/usr` (the first configure takes the environment
  variable of the same name). When something is missing the configure stops
  and says which file and which packages. The prefix is not part of the
  package's hash: vcpkg's binary cache gives a package built with one to a
  configure that names another.
- The port with DRAWEXE is another package for vcpkg than the one without:
  the first configure with the option builds OCCT, through the compiler
  cache. The port prebuild's `--draw`
  [builds it ahead](#building-a-port-chain-before-the-check).
- DRAWEXE is `tools/opencascade/DRAWEXE` in the installed package
  (`<build>/vcpkg_installed/<triplet>`), and `draw.sh` beside it sets its
  environment and starts it: `draw.sh -b -f script.tcl` runs a script
  without a display. It is a tool of the release build, for the tests; no
  package of MitCad's holds it.

The tests (`geometry/tests/bundled/test_draw_cases.cmake`, their runner
`tools/draw-cases/draw_cases.py`) start DRAWEXE in batch mode (`-b`) with no
display in its environment, so nothing can open a window:

| Test | What it says |
|---|---|
| `geometry.draw_runs` | DRAWEXE starts without a display, makes a box, rounds an edge and finds the shape valid, with the right faces and volume, on the OCCT of the build and no other |
| `geometry.draw_shared.a` to `.f` | The scripts (`*.tcl`, subfolders too) of the folder `MITCAD_DRAW_CASES` names against their table, in six parts of about a minute; in every bundle check |
| `geometry.draw_shared.long` | The long ones of those scripts, which `draw-long.txt` beside them names; in the `twice-daily` category |
| `geometry.draw_occt.a` to `.h` | The groups `blend`, `chamfer`, `offset` and `boolean` of OCCT's own tests, in the folder `MITCAD_DRAW_OCCT_TESTS` names (`tests` of an OCCT source tree of the port's version), against their table, in eight parts; in the `twice-daily` category |
| `geometry.draw_self_test` | Those two on synthetic cases of our own (`tools/draw-cases/self-test`): one passes, one fails against its table |
| `geometry.draw_runner` | The runner alone with a stand-in for DRAWEXE, in every Linux build: time limits, crashes, tables, noisy cases |

`geometry.draw_shared.*` and `geometry.draw_occt.*` are skipped without their
variable, and all but `geometry.draw_runner` without the option. A variable
that names no folder of cases fails. A cluster node may take any of them: it
needs Tcl/Tk 8.6 from its system and sees the folders at the same paths, as
the corpora's.

**The parts.** Every case is in exactly one part. `draw-seconds.tsv` beside
the table gives the cases' seconds (a case and its seconds, separated by a
tab), and the parts are made so that they take about the same time; a case it
does not name counts as a second. A case of 45 s or more belongs in
`draw-long.txt`, a name a line: a test of every check may take 100 s. In
`a` to `f` a case ends at 300 s. The log names a part's fifteen slowest cases
with their stored seconds, and the median of all against those: a slower or
busier machine raises the median, a slower kernel single cases far above it.

**What a case says.** A shared script runs in its own folder and prints
lines `RESULT <what> <value>`; it passes when it printed at least one and
ended by itself, without a Tcl error and with status 0. DRAWEXE's own exit
status is 0 whatever a script gives `exit`, so `shared-case.tcl` prints how
the script ended (`DRAW CASE ENDED <status>`), and a case without that line
fails. A case of OCCT's runs as its
`testgrid` runs it and is judged by OCCT's own reading of its log
(`parse.rules`; `OK` and `IMPROVEMENT` pass, `BAD` and `FAILED` do not); its
values are the masses, centres, counts and tolerances in the log. Batch mode
has no pictures: the commands of the views do nothing and `checkview` says
so, so a case is judged by its shapes alone. The cases' data files are found
through `CSF_TestDataPath` or, without it, `MITCAD_OCCT_TEST_DATA`; a case
whose file is missing is `SKIPPED`.

**The table** is `draw-table.tsv` in the folder the variable names: a line
per case with its name, its status and its values, separated by tabs.

- A case that passed in the table and fails now fails the test, by name and
  with its log.
- A case with other numbers, compared to 6 digits, is printed by name
  (`other numbers: …`) and fails nothing: whoever reads it says whether the
  change is meant. So are a new case, one that is gone, one that passes now
  and one without its data.
- `draw-noisy.txt` beside the table names the cases whose numbers differ
  from run to run, one a line (`#` starts a comment): their numbers are not
  compared. That they still pass is.
- Every run writes its own table and its cases' seconds, `draw-table.tsv` and
  `draw-seconds.tsv` in `geometry/draw/shared/<part>/` or
  `geometry/draw/occt/<part>/` in the build folder. To accept runs, read them
  and store their rows: `tools/draw-cases/draw_cases.py accept --into <folder
  of the cases> --runs <build>/geometry/draw/shared/[a-f]`. The other cases' rows
  stay; the line of a case that is gone is taken out by hand. The first run in
  a folder without a table fails and names the table it wrote.
- A DRAWEXE that does not start (exit status 126 or 127: the program or a
  library of it is not there) ends the run with one line that says why. When
  every case fails in the same words, that too is one line, with the first
  case's log.

No case needs a display, and the tests give none (no Xvfb): in batch mode
DRAWEXE starts neither Tk nor a window. A script that opens a 3D view
(`vinit`) does not belong in the folder.

Eight cases run at once (`MITCAD_DRAW_JOBS`), each in a DRAWEXE of its own
with a time limit (300 s a shared case, 2700 s a long one; 1200 s one of
OCCT's, which mostly stop themselves earlier). The logs are in one file,
`draw-logs.txt` beside the run's table, each under a line `=== <case>`, as
the line of a failing case says. A scoped check runs the tests again when the
port changes, not when a file in the folders does. OCCT's cases and the shared
scripts are never committed here.

**On a node** the build tree and the cases are on the network, and one of
OCCT's cases takes some 0.1 s, so a part of 850 cases takes as long as its
files do (mitcad#7587). `geometry.draw_occt.c` took 17 to 20 s in most checks
and 34 and 38 s in two, with the same 50 s of CPU time. In the slower one the
first case started after 15 s (39 s in another part): the runner asked for
each of the 6700 case files whether it is a file. Then all eight cases stood
still together, 5 to 13 s at a time, as the file server was slow: every case
opens DRAWEXE's libraries and Tcl scripts again and writes a log. So the runner now takes the files from the
folders' listings, copies DRAWEXE with OCCT's libraries (110 MB) into the
test's temporary folder (`TMPDIR`) once, and keeps the cases' small files
there. The run prints how long the listing and the copy took. Without
`TMPDIR` nothing is copied; `geometry.draw_runs` checks the installed DRAWEXE
in its place.

## Licence policy

- MitCad's code is MIT with an SPDX identifier in every file.
- Third-party components are used under their most permissive offered
  licence (an MIT/Apache crate as MIT, Qt as LGPL-3.0).
- Not allowed: GPL-2.0-only, non-commercial or otherwise restricted
  licences, statically linked LGPL. LGPL components (OCCT, Qt) are linked
  dynamically.
- Accepted exception: the AppImage runtime (type2-runtime, MIT) is a
  separate program statically linked with libfuse (LGPL-2.1), shipped
  unchanged except for its cleared update information;
  `packaging/linux/THIRD-PARTY-NOTICES.txt` names it with the sources.
- Copied or adapted code keeps its licence and headers in `third_party/`.
- Third-party marks (another organisation's logo, mitcad#2159: Discord's
  mark on the top bar's Discord pill) are trademarks, not code under a
  licence: kept unchanged in `third_party/brand-marks`, whose README gives
  each one's source, owner and the owner's terms and how MitCad keeps to
  them, used only where [the icon reference](ui-reference/icons.md) names an
  exception, and named in the third-party notices.
  OCCT is built with patches of MitCad's (under OCCT's licence, as
  `SPDX-License-Identifier` lines in them say) through the vcpkg overlay
  port `third_party/vcpkg-ports/opencascade`, which `vcpkg.json` names, so
  every platform builds the same OCCT, still as shared libraries; the
  patches are published with the source, the third-party notices name them,
  and [its README](../third_party/vcpkg-ports/README.md) gives their origin
  and licences.
- The annotations' technical lettering (mitcad#902, an ISO 3098 type B
  style font, `third_party/fonts/iso-lettering`, its README gives the
  name and the source), is offered
  under GPL-3.0, GPL-2.0 or LGPL-3.0, each with a font exception, and used
  under LGPL-3.0 with the font exception: shipped unchanged as a file of
  its own (beside the executables, `share/mitcad/fonts` in the AppImage,
  `Resources/fonts` in a macOS bundle) and loaded at run time, as LGPL
  components are linked dynamically; never embedded in a program. The
  packages carry its licence text and the third-party notices name it.
- If GPL components are ever included, the distribution becomes
  GPL-3.0-or-later; keep such components behind replaceable interfaces.
- Rust crates taken whole as source (mitcad#2630: FieldCraft's
  fieldcraft-mesh, fieldcraft-model and fieldcraft-parallel, MIT OR
  Apache-2.0, the simulation studies' volume mesher) are vendored at a
  pinned commit under `third_party/` with their licence texts, their
  sources unchanged and their manifests MitCad's, and used as path
  dependencies of the one crate that wraps them (`core/tetmesh`), not as
  git dependencies (cargo-deny admits crates.io only); the README beside
  them names the commit and how to move to another.
- A vendored crate changes only by a reviewed upstream diff named in the
  commit (old and new upstream commit); a test recomputes the vendored
  files' git trees and fails on any other change (mitcad#3240).
- A crates.io dependency whose package carries licences of code it ported
  beside its own (mitcad#3331: faer, MIT, the simulation's sparse direct
  solver, with SuiteSparse's AMD and COLAMD and LAPACK routines under
  BSD-3-Clause and a divide and conquer SVD under MPL-2.0): those texts
  are copied unchanged into `third_party/<crate>/` and the packages carry
  them (`licenses/<crate>`); the notices name them. cargo-deny reads only
  the declared licence. MPL-2.0 code is used unchanged, its source the
  crate's own; MitCad does not call faer's SVD.
- A file format reader learned from the format's published reference
  source (`core/3dm`, mitcad#1715) takes only the format's facts from it
  (typecodes, ids, the order and meaning of the fields), written anew in
  Rust under MIT; no code of that source or of another reader is copied,
  and its README says where the knowledge comes from.
- Rust dependencies are checked by cargo-deny (`core/deny.toml`).
- The fuzz crates (`core/fuzz`, `core/vcs/fuzz`) are development tools in
  workspaces of their own, outside `core/Cargo.lock` and cargo-deny:
  `libfuzzer-sys` (its Rust code MIT OR Apache-2.0, the libFuzzer sources
  it builds under the LLVM project's permissive licence) and `arbitrary`
  (MIT OR Apache-2.0, which `libfuzzer-sys` depends on and re-exports).
  Neither is linked into or shipped with MitCad.
- mold (MIT) links the crates' test binaries on Linux (mitcad#2844): a
  development tool run as a separate process, not linked into or shipped
  with MitCad; the packages are not linked with it.
- ccache (GPL-3.0-or-later) and sccache (MPL-2.0) are development tools
  invoked as separate processes. Neither is linked into or shipped with
  MitCad, and neither adds a Cargo or native library dependency.
- FFmpeg (LGPL-2.1 or GPL, by how it was built; its codecs' patents)
  makes Export Turntable's video (mitcad#2523, app/COMMANDS.md "Export
  Turntable"): the user's own `ffmpeg` program, run as a separate
  process on PNG files MitCad writes. It is not linked into or shipped
  with MitCad and adds no dependency; without it the turntable saves PNG
  frames only.
- Qt PDF (the qtpdf module) and Qt's WebP image plugin (the
  qtimageformats module) read the PDF and WebP files attached in the chat
  (mitcad#3550): Qt's own modules under LGPL-3.0, linked dynamically and
  shipped by the deployment tools with the rest of Qt. Qt PDF contains
  PDFium (BSD-3-Clause) with the libraries it builds on, the WebP plugin
  libwebp (BSD-3-Clause); the third-party notices name them. Qt PDF is
  optional in the build (`MITCAD_QT_PDF`).
- Native libraries built from source and linked statically: QtKeychain
  (BSD-3-Clause, `cmake/Keychain.cmake`); its licence text goes into the
  packages and the third-party notices name it. `tools/check-dependencies.sh`
  checks the fetched source's licence text. libsecret (LGPL-2.1), which it
  uses on Linux, is loaded at run time from the system, not linked or
  shipped.
- GPU SDKs (the render worker's GPU devices, mitcad#50,
  [rendering.md](rendering.md#licences)) are build tools only: nothing of
  NVIDIA's CUDA toolkit (CUDA EULA), AMD's HIP SDK or Intel's oneAPI
  compilers is linked statically or shipped; the GPU drivers are loaded
  at run time (Cycles' cuew and hipew, Apache-2.0), and the kernels
  shipped are Cycles' code compiled by them (the AppImage's
  `usr/lib/mitcad/cycles/lib`, the Windows installer's `bin\cycles\lib`;
  the notices name cuew and hipew). The oneAPI device (mitcad#7165) is
  built with the open source DPC++ instead of Intel's toolkit, and ships its
  SYCL runtime, Unified Runtime and Unified Memory Framework (Apache-2.0
  with LLVM exception, with hwloc, BSD-3-Clause, and Level Zero, MIT),
  linked dynamically; the notices name them. Open Image Denoise's CUDA device (Windows,
  `build-cycles.ps1 -Cuda`) contains CUTLASS (BSD-3-Clause) and CCCL
  header code and calls the driver through its own runtime; it links only
  the driver's import library. NVIDIA's OptiX SDK headers
  (a proprietary licence: binary-only, NVIDIA hardware only, recipients
  bound to its terms) would be compiled in, so MitCad does not build or
  ship OptiX: no OptiX code, header or binary in the repository, the
  packages or the downloads, and a release configure refuses a render
  prefix with it (`cmake/RenderOptix.cmake`). A user may build an OptiX
  worker for their own machine with the SDK they download from NVIDIA
  themselves (`build-cycles.sh --optix`, `build-cycles.ps1 -Optix`) and
  pick it in Preferences; passing it on is between that user and NVIDIA's
  licence (README, FAQ; [rendering.md](rendering.md#building-an-optix-worker-yourself),
  mitcad#1332).
- HEIF images of image references (mitcad#850): libheif and its HEVC
  decoder libde265 (GNU LGPL version 3 or later, as their sources say;
  vcpkg's metadata names LGPL-3.0-only) from vcpkg, decode only. The
  manifest's default feature `heif` asks for `libheif` with
  `default-features: false`: its default feature `hevc` is the x265
  encoder (GPL-2.0-or-later), and no other encoder feature is turned on,
  so the dependencies are libde265 and vcpkg's build helpers. Both are
  shared libraries of the dynamic triplets, linked by `mitcad` (libde265
  through libheif); `app/CMakeLists.txt` stops on a static libheif or
  libde265, and `tools/check-dependencies.sh` on a static archive of
  either or an x265 or x264 in the build's vcpkg tree. They stay separate
  files a user can replace with interface-compatible builds (the
  AppImage's `usr/lib/libheif.so*` and `libde265.so*`, the installer's
  `heif.dll` and `libde265.dll`, the bundle's `Contents/Frameworks`,
  where replacing a library breaks the bundle's signature as for Qt and
  OCCT). Their licence texts (their COPYING files, with the LGPL and the
  GPL it builds on, which `check-dependencies.sh` looks for; libde265's
  with `win32cond.c`'s licence for the Windows build) go into the packages
  with the other vcpkg ports' copyright files,
  and the third-party notices name the versions and the corresponding
  sources: the upstream release tags, built unmodified but for the build
  patches of vcpkg's ports at `vcpkg.json`'s `builtin-baseline`. They are
  in a build only with `-DMITCAD_HEIF=ON`: `MITCAD_HEIF` is off by
  default, releases included, and such a build neither builds nor ships
  them. It reads HEIF images with the operating system's decoder instead
  (mitcad#1304; app/COMMANDS.md, "Image references"), each under its
  vendor's licence and installed by the user, never shipped or linked by
  MitCad: macOS' ImageIO, Windows' WIC with Microsoft's HEIF Image
  Extensions and HEVC Video Extensions, and on Linux the distribution's
  libheif and its HEVC plugin, loaded at run time by its name
  (`libheif.so.1`) with no libheif header at build time, so nothing of it
  is in MitCad's code or packages. The HEVC
  test data of `app/tests/heif_image.cpp` was made with ffmpeg's libx265
  (GPL) by `tools/heif-test-fixture.py`, a separate program run by hand;
  nothing of it is linked or shipped.
- SDL 3 (zlib licence) for Test Flight's gamepad (mitcad#6634,
  `app/platform/Gamepad.cpp`): loaded at run time by its name on Linux
  (`libSDL3.so.0`, the distribution's), with no SDL header at build time, so
  nothing of it is in MitCad's code or in the AppImage. The Windows and
  macOS packages bring it (mitcad#7318, `cmake/Gamepad.cmake`): `SDL3.dll`
  beside the application, `Contents/Frameworks/libSDL3.0.dylib`, the only
  places looked in there. vcpkg's port builds it as a shared library, on those
  two systems only (`vcpkg.json`); it is loaded at run time there too,
  its licence texts ship with the other ports', the third-party notices name
  it, and `tools/check-dependencies.sh` checks the licence text.
- The bundled material dataset (mitcad#1213,
  [third_party/material-properties](../third_party/material-properties/README.md)):
  data, not code, from the material-properties dataset under Apache-2.0,
  a permissive licence this policy allows. It is converted into the
  materials exchange format (no script of its repository was run) and
  compiled into `mitcad-model` (`material_dataset.rs`); its `LICENSE` and a
  `NOTICE` of the attribution and the changes (Apache-2.0, section 4)
  ship with the packages (`licenses/material-properties`, the bundle's
  `MaterialData-*.txt`), the third-party notices and the About box name it,
  and the Materials window's dataset browser says where the values come
  from and to check them against the supplier's data. The vendor's name appears only in that
  attribution (the source's address).
- The trained section model of the aerodynamics studies (mitcad#6077,
  [third_party/airfoil-model](../third_party/airfoil-model/README.md)):
  data, not code, the released numbers of a small network under MIT, whose
  README names the source, its commit, the files' SHA-256 and what was kept
  of them. They are compiled into `mitcad-airfoil` as `weights.bin`; the
  evaluation (`core/airfoil/src/trained.rs`) is MitCad's own, and no code of
  the source was copied or run. Its `LICENSE` ships with the packages
  (`licenses/airfoil-model`, the bundle's `AirfoilModel-MIT.txt`) and the
  third-party notices name it.
- The woods and panels beside the material dataset (mitcad#1552,
  `core/model-leaves/data/wood_materials.json`): MitCad's own data under MIT,
  single published figures (densities, the woods' Young's moduli), each
  credited to its source in its `reference`; the sources and why their
  terms allow it are in
  [material-files.md](material-files.md#the-woods-and-panels) (OEKOBAUDAT's
  datasets free of charge for all users and uses, manufacturers'
  published product data, measured values of The Wood Database, facts
  without its text or arrangement).
- The European grades of the material dataset (mitcad#7235,
  `core/model-leaves/data/european_materials.json`): MitCad's own data under
  MIT, single published figures, each with its source in the file; no text,
  table layout or picture of a source and no standard's text is copied
  ([material-files.md](material-files.md#the-european-grades)).
- This is not a legal review; licence combinations are checked before a
  release.

## MCP validation

The headless server is implemented in `core/mcp` (stdio protocol and
catalog; the rules of the workspace's and the folders for designs' paths
in `core/mcp/src/workspace.rs`, a URDF package's export in
`core/mcp/src/package_export.rs` and the print imports' preparation in
`core/mcp/src/print_import.rs`, where their unit tests run, mitcad#4488),
`core/ffi/src/mcp.rs` (native CAD tools),
and `tools/cli/mcp.cpp` (command-line entry). Live GUI access adds
`app/mcp/LiveServer.*` (its listening socket from
`app/mcp/LoopbackListener.*`; a client socket deleted only after the call
running in its readyRead, `app/mcp/SocketLifetime.*`, mitcad#5466: unit
test `mcp_socket_lifetime`, UI test `tools/ui-mcp-closed-call-test.sh`), the shared private endpoint discovery in
`app/mcp/LocalEndpoint.*`, `app/MainWindowMcp.cpp`, the application's own
tools in `app/MainWindowMcpUi.cpp` (mitcad#265) and the CLI's
`tools/cli/mcp-connect.*` stdio bridge. Which commands and queries MCP
allows follows their class in `core/model-api/src/classes.rs`; its unit
tests (in `core.model_api`) fail for a command or query without one. The CLI dispatches MCP
before configuring global component libraries, and suppresses OCCT's
stdout message printers. User setup and modeling examples:
[mcp.md](mcp.md).

In an approved isolated build environment, after mirroring the source
and building with the usual preset, run:

```bash
ctest --preset dev -R '^(cli\.mcp|core\.mcp)$' --output-on-failure
# In the isolated macOS VM with a logged-in window server:
ctest --preset dev -R '^app\.ui-macos-mcp$' --output-on-failure
# In the Windows VM, configured with MITCAD_MESA_DIR (session 0):
ctest --preset dev -R '^app\.ui-windows-mcp$' --output-on-failure
# In the Linux environment, on Xvfb:
tools/check-all.sh --only ui-mcp
```

`core.mcp` uses the Cargo build fixture that CTest includes automatically.
`cli.mcp` is registered when Python 3 is available and runs
`tools/cli/mcp-test.py` against the built native executable. Its subprocess
reads and shutdowns have timeouts, and it creates temporary workspaces
under the build directory, cleaning them after each test. It checks
native box geometry, file round trips and STEP export in addition to
protocol and path refusals. On Windows the test receives Qt's DLL
directory on `PATH`, like the other CLI tests (`mitcad-cli render` loads
Qt).

`app.ui-macos-mcp` runs the actual application and CLI with a private
`MITCAD_MCP_DISCOVERY_DIR`, settings and recovery directories under the
build tree. The in-process TestDriver verifies model volumes, native
history and viewport screenshots after live MCP edits. The Python harness
checks authentication, stale and insecure records, ambiguous instances,
notification and file-operation refusals, geometry errors with applied
mutations, undo, full-width integer IDs, malformed/oversized frames,
reconnect, EOF retention and GUI New invalidating old handles. It runs
serially with the other Mac GUI tests and needs no Accessibility permission.

The live debugging flow (mitcad#265,
[tools/ui-mcp-live.py](../tools/ui-mcp-live.py)) runs in `app.ui-macos-mcp`
and in the Linux UI test `ui-mcp` (`tools/ui-mcp-test.sh`) against a design
whose sketch holds a projection that no longer follows: queries and
`sketch.add_line` with the sketch open, `ui_state`, `ui_select`,
`ui_screenshot`, `ui_command` (Clean Up Stale Projections, Finish Sketch),
`document_save` and `ui_log`. `app.ui-windows-mcp`
(`tools/ui-windows-mcp-test.ps1`) runs it in the Windows VM's session 0,
and before it `tools/ui-windows-mcp-test.py`, which checks a start without
a folder for designs.
The Linux UI test `ui-mcp-files-camera` (`tools/ui-mcp-files-camera-test.sh`)
drives the bridge from the shell (jq, two FIFOs) for Save As and Open into
the folders for designs and for the camera (mitcad#402, mitcad#405).
The Linux UI test `ui-mcp-document-new` (`tools/ui-mcp-document-new-test.sh`)
drives it the same way for `document_new` (mitcad#1266) and for
`ui_screenshot` of a design in a background tab (mitcad#6143), and
`ui-mcp-recovery-dialog` (`tools/ui-mcp-recovery-dialog-test.sh`) for the
refusals while the recovery dialog of the start-up or another dialog
waits for the user, and `ui_state`'s `dialog` (mitcad#1725).
The Linux UI test `ui-mcp-input` (`tools/ui-mcp-input-test.sh`) drives it
the same way for `ui_click`, `ui_type` and `ui_dialog` in an application
started with `--mcp-folder` (mitcad#1735).

Follow the focused checks with `tools/check-all.sh` in the Linux isolated
environment and the documented Windows and macOS builds with CTest.
Builds, tests, formatters, package installation and runtime checks belong
in those isolated environments, never on the host. Commit messages must
identify any platforms whose checks were not run.

## The generated API reference

`tools/api-reference/build.sh` makes the API reference for users and
integrators (mitcad#2606): static HTML and Markdown pages of every
command, query and feature type `model_reference` lists, an overview, the
reference's sections as topics, an index and a search, generated from
the topic files of `core/model-api/src/reference/`, the commands' JSON Schemas and the
names, with ticket references, history, test and file names and notes on
the code inside left out. `core.mcp` checks it; at each release it is
built from the release's sources and published as
<https://mitcad.org/docs/api/>. What it reads, how it cleans and what to
fix when its report lists a sentence:
[tools/api-reference/README.md](../tools/api-reference/README.md).

A new query that MCP permits (class `Model` in
`core/model-api/src/classes.rs`) also gets a sentence or two on what it
is for, appended to `core/mcp/src/query_purposes.rs` (mitcad#2636): its
API reference page opens with it and `model_reference` answers it as
`purpose`. The tests of `core.mcp` fail for a permitted query without one.

Every permitted command, query and feature type also needs an example
(mitcad#5594): a JSON example that names it in its topic file (a code
block or inline code `{"query": "<name>", …}`; a feature type's in a
code block of its section), a command's in its schema, or, for a query
whose topic file has none, a request appended to
`core/mcp/src/query_examples.rs` (`model_reference` answers it as
`example`). The test `no_name_is_without_an_example` of `core.mcp` fails
while the API reference would list a name under *Gaps*.

## A trial package

A trial version's package (mitcad#5973) is an ordinary build with one
file more, its identity `mitcad-trial.json`
([updates.md](updates.md#the-identity-file)). Nothing is configured or
compiled again: the environment variable `MITCAD_PACKAGE_EXTRA_BIN` names
the file when the package is made. The build has
`MITCAD_UPDATE_TEST_HOOKS` off, as a release's.

**Linux.** After the `appimage` target's build:

```bash
MITCAD_PACKAGE_EXTRA_BIN=<folder>/mitcad-trial.json QMAKE=<qmake> \
  packaging/linux/make-appimage.sh --appdir <folder>/AppDir <build dir> <build dir>/app/mitcad \
  <folder>/MitCad-Trial-<channel>.AppImage
tools/appimage-test.sh --host-floors <folder>/MitCad-Trial-<channel>.AppImage <build dir>/app/mitcad
```

- `--appdir`: the AppDir's folder, made anew. Without it the script uses
  `<build dir>/appimage/AppDir`, which the system packages are made from.
- `--no-image`: stop before appimagetool, with the AppDir ready.
- With the identity file in it, the AppDir loses its desktop file's
  `MimeType`, the MIME type and the thumbnailer's entry, so that no
  AppImage manager makes the trial a handler of designs and links.
- `--host-floors`: `appimage-test.sh` takes the newest glibc, GLIBCXX and
  CXXABI the AppImage may need from the running system. Without it they
  are Ubuntu 24.04's. The test recognises a trial by its `--version`.

**Windows.** The installer and the `.zip` come from cpack in the build
folder, with these variables in the place of the release's:

| Variable | A trial's value |
|---|---|
| `CPACK_PACKAGE_INSTALL_DIRECTORY` | `MitCad Trial <channel>`, the folder under `%LOCALAPPDATA%\Programs` |
| `CPACK_PACKAGE_INSTALL_REGISTRY_KEY` | `MitCad Trial <channel>`, the uninstall entry's key |
| `CPACK_NSIS_DISPLAY_NAME` | `MitCad Trial <channel> <version>`, in the system's list of apps |
| `CPACK_NSIS_PACKAGE_NAME` | `MitCad Trial <channel>`, the installer's name and Start menu folder |
| `CPACK_PACKAGE_EXECUTABLES` | `mitcad;MitCad Trial <channel>`, the shortcut |
| `CPACK_PACKAGE_FILE_NAME` | the file's name without its suffix |
| `CPACK_PACKAGE_VERSION` | the trial's version, which the uninstall entry shows |
| `CPACK_NSIS_EXTRA_PREINSTALL_COMMANDS`, `CPACK_NSIS_EXTRA_INSTALL_COMMANDS`, `CPACK_NSIS_EXTRA_UNINSTALL_COMMANDS` | empty: no file type, link scheme or thumbnail handler (the macros of `packaging/windows/filetype.nsh`) |
| `CPACK_MITCAD_PER_USER_ONLY` | `ON` |

```bat
set MITCAD_PACKAGE_EXTRA_BIN=C:\trial\mitcad-trial.json
cpack --config CPackConfig.cmake -B C:\trial\out ^
  -D "CPACK_PACKAGE_INSTALL_DIRECTORY=MitCad Trial simulation" ^
  -D "CPACK_PACKAGE_INSTALL_REGISTRY_KEY=MitCad Trial simulation" ^
  -D "CPACK_NSIS_DISPLAY_NAME=MitCad Trial simulation 0.95.0-simulation.20261221.1" ^
  -D "CPACK_NSIS_PACKAGE_NAME=MitCad Trial simulation" ^
  -D "CPACK_PACKAGE_EXECUTABLES=mitcad;MitCad Trial simulation" ^
  -D "CPACK_PACKAGE_FILE_NAME=mitcad-trial-simulation-windows-x64" ^
  -D "CPACK_PACKAGE_VERSION=0.95.0-simulation.20261221.1" ^
  -D CPACK_NSIS_EXTRA_PREINSTALL_COMMANDS= -D CPACK_NSIS_EXTRA_INSTALL_COMMANDS= ^
  -D CPACK_NSIS_EXTRA_UNINSTALL_COMMANDS= -D CPACK_MITCAD_PER_USER_ONLY=ON
```

With `CPACK_MITCAD_PER_USER_ONLY` the installer shows no *Choose Users*
page and always installs just for the current user. `/AllUsers` is refused
with exit code 4, and nothing is changed. A trial that finds itself
installed for all users all the same announces its updates only.
