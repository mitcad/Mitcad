# Linux system packages (feasibility, mitcad#5282)

MitCad's Linux releases are AppImages ([updates.md](updates.md#releases-on-github)).
This document records whether MitCad can also ship native packages that
the system's package manager installs, upgrades and removes: an `.rpm`
for Fedora and openSUSE and a `.deb` for Debian and Ubuntu, under the
package name `mitcad`. It describes the prototype, what it supports, what
it costs in the release, and what is still open.

## Summary

- **Feasible from the existing artifacts.** The `appimage` target leaves
  the finished, stripped AppDir in `build/<preset>/appimage/AppDir`
  ([development.md](development.md#linux-appimage)). Its `usr` folder is
  self-contained: every executable and library finds its libraries through
  an `$ORIGIN` RUNPATH, and MitCad finds its data relative to its own
  executable (`QCoreApplication::applicationDirPath()`: `../share/mitcad`,
  `../lib/mitcad/cycles`, `qt.conf`). Installed as `/opt/mitcad`, it runs
  as it runs inside the AppImage. No second application build is needed.
- **One `.deb` and one `.rpm` per architecture** serve all four
  families. The `.deb` takes its dependencies from `dpkg-shlibdeps` on the
  release's build base (Ubuntu 24.04). Debian 13 and Ubuntu 24.04 and
  newer share these package names. The `.rpm` requires the libraries by
  name (`libGL.so.1()(64bit)`, `libc.so.6(GLIBC_2.38)(64bit)`). Fedora
  and openSUSE both provide these names.
- **Systems:** the payload needs glibc 2.39 and GLib 2.80 or newer, as the
  AppImage does. Ubuntu 24.04 and 26.04, Debian 13, Fedora 43 and 44,
  openSUSE Leap 16.0 and Tumbleweed have them. Debian 12 (glibc 2.36)
  and openSUSE Leap 15.6 (glibc 2.38) do not. Their package managers refuse
  the packages, naming the glibc dependency, instead of installing a
  MitCad that cannot start. The first clean-system run
  ([Results](#results)) confirmed this for the `.deb`'s systems, up to the
  upgrade step. The `.rpm`'s systems have not been run yet.
- **Architectures:** x86-64 (`amd64`, `x86_64`) from the x86-64 release
  build, and ARM64 (`arm64`, `aarch64`) from the aarch64 AppImage build,
  by the same script on that machine.
- **Recommendation:** proceed, as release assets beside the AppImages,
  once the clean-system run ([Results](#results)) passes on the systems
  above. It has not yet: the `.deb` installs and starts on all three of its
  systems, but no run has reached its removal, and no `.rpm` has been made.
  The packages manage installation, upgrade and removal. They do
  not yet give automatic system updates: that needs a package repository
  with a signing key ([Open points](#open-points)).

## The prototype

[packaging/linux/make-linux-packages.sh](../packaging/linux/make-linux-packages.sh),
run by the CMake target `linux-packages` after `appimage`:

```bash
cmake --build --preset linux-release --target appimage
cmake --build --preset linux-release --target linux-packages
# or directly, for example in the background beside the release's other work:
packaging/linux/make-linux-packages.sh --background --version 0.91.0 \
  build/linux-release/appimage/AppDir build/linux-release/linux-packages
packaging/linux/make-linux-packages.sh --wait build/linux-release/linux-packages
```

The `linux-packages` target depends on nothing. It packs the AppDir that
is there and builds nothing. After the packages, it checks what they hold
(`tools/linux-packages-test.sh --contents-only`, the ctest's check), so
every build that makes the packages also checks them. It writes:

- `mitcad_<version>-<release>_<arch>.deb` and
  `mitcad-<version>-<release>.<arch>.rpm`. A pre-release version such as
  `0.92.0-rc.1` becomes `0.92.0~rc.1`, which both package managers sort
  before `0.92.0`. `--release` raises the package release for a package of
  the same MitCad version.
- `linux-packages-timings.tsv`: the seconds of each step and the total.
- `linux-packages.status`: `running <step>`, `done <seconds>` or
  `failed <step>`.
- `linux-packages.pid`: the process that writes the status.

The script runs these steps:

1. **Snapshot.** The AppDir's `usr` folder is copied into the package
   root as `/opt/mitcad`, as hard links, so this takes seconds. Where the
   output is on another file system, it is copied as files. From then on
   the AppDir is free: a new `appimage` run removes and remakes it without
   touching the packages. The system's places get the desktop
   integration:
   - `/usr/bin/mitcad`, `mitcad-cli` and `mitcad-thumbnailer`, links into
     `/opt/mitcad/bin`;
   - `/usr/share/applications/mitcad.desktop` (`Exec=mitcad -- %u`);
   - the hicolor icons;
   - `/usr/share/mime/packages/mitcad.xml`;
   - `/usr/share/thumbnailers/mitcad.thumbnailer`;
   - the licence in `/usr/share/doc/mitcad/copyright`.

   The licences of the bundled components stay in
   `/opt/mitcad/share/doc/mitcad`.
2. **Scan.** The scan reads every ELF file's NEEDED libraries and symbol
   versions. A dependency is a library that the payload does not hold
   itself: the libraries that `make-appimage.sh` leaves to the system
   (glibc, libstdc++, X11 and xcb, OpenGL and EGL, Wayland's client
   libraries, fontconfig, FreeType, D-Bus, GLib, libcups). The GPU
   drivers' libraries (CUDA, HIP) are not dependencies. Only Open Image
   Denoise's GPU modules need them, and those modules load only where a
   driver is installed.
3. **`.deb`.** `dpkg-shlibdeps` reads all ELF files at once. The payload's
   library folders are private, so the bundled Qt, OCCT and OpenSSL are no
   dependencies. `dpkg-deb --root-owner-group -Zzstd` packs the root.
4. **`.rpm`.** `rpmbuild` (Ubuntu's `rpm` package,
   `tools/dev-env/install-packages.sh`) builds the package with
   `AutoReqProv: no`. The `Requires` lines come from step 2. There are no
   `Provides` of the bundled libraries, which would offer them to other
   packages. rpmbuild's own post-install steps (strip, debug packages,
   build-id links) are off, because the payload is already finished. The
   payload is compressed with zstd.

The desktop, MIME and icon caches are made again by the systems' own
triggers: dpkg's triggers of `shared-mime-info`, `desktop-file-utils` and
`hicolor-icon-theme`. The `.rpm`'s `%post` and `%postun` also run
`update-mime-database` and `update-desktop-database` where they are
installed. A package installation is not an AppImage, so MitCad itself
writes no per-user desktop entry (`integrateDesktop` in
[app/framework/DesktopEntry.cpp](../app/framework/DesktopEntry.cpp)
returns without `APPIMAGE`). Its update check announces new releases
only, with the reason "not an AppImage (a development build or a system
package)" (`Installation::detect` in
[app/update/UpdateInstaller.cpp](../app/update/UpdateInstaller.cpp)). The
system's package manager upgrades MitCad: `apt install ./mitcad_….deb`,
`dnf upgrade ./mitcad-….rpm`, `zypper install ./mitcad-….rpm`.

A user who started the AppImage before has its desktop entry in
`~/.local/share/applications/mitcad.desktop`. Under the XDG rules that
entry takes precedence over the package's entry, so the menu starts the
AppImage until the user removes the entry. MitCad does not remove it.

## Tests

[tools/linux-packages-test.sh](../tools/linux-packages-test.sh):

1. **Contents** (the ctest `app.linux-packages`, `--contents-only`,
   skipped until `linux-packages` has made the build's packages):
   - Each package is `mitcad`. It holds the AppImage's files in
     `/opt/mitcad`, the links and the desktop files above, and nothing
     else.
   - The `.deb`'s `Depends` names a glibc version and no bundled library.
   - The `.rpm`, where `rpm` is installed, requires a glibc symbol version
     and no bundled library, and provides only `mitcad`.
2. **Clean systems**, when podman or docker is installed: each
   distribution's own image runs
   [tools/linux-packages-clean-system.sh](../tools/linux-packages-clean-system.sh)
   in a fresh container. The images are listed in `LINUX_PACKAGES_IMAGES`
   (default Debian 13, Ubuntu 24.04 and 26.04, Fedora 43 and 44, openSUSE
   Leap 16.0 and Tumbleweed). The defaults are supported releases only: a
   release past its end of life has its repositories moved away, and the
   test's tools no longer install there. Each run does these steps:
   1. It installs the oldest package of the folder with `apt-get`, `dnf`
      or `zypper`, with its dependencies from the distribution's own
      repositories.
   2. Every ELF file in `/opt/mitcad` finds its libraries (`ldd`, or the
      dynamic loader's own `--list` on an image without `ldd`).
   3. `mitcad-cli --version` runs.
   4. The desktop file passes `desktop-file-validate`. The MIME database
      knows `application/x-mitcad`, and the desktop database names
      `mitcad.desktop` for that type.
   5. MitCad starts on Xvfb with Mesa's software OpenGL: `--version`,
      then the demo block's screenshot.
   6. The package manager upgrades to the newest package of the folder.
   7. The package manager removes the package. Afterwards no file is
      left, and the MIME type is gone.

   The images of `LINUX_PACKAGES_REFUSING` (default Debian 12 and openSUSE
   Leap 15.6) must refuse the install, and the package manager's message
   must name the glibc dependency (`libc6 (>= …)` or
   `libc.so.6(GLIBC_…)`). A refusal for another reason fails. These runs
   install none of the test's tools, so a system whose repositories no
   longer carry them still answers. A results table ends the run, and
   `clean-systems.tsv` in the packages' folder holds each system's steps
   and the seconds of its container. An image is pulled when it is not
   on the machine. With `LINUX_PACKAGES_PULL=newer` (the release's run)
   a newer image of the same name is pulled too. For the upgrade step,
   make two packages of different releases:

   ```bash
   packaging/linux/make-linux-packages.sh --version 0.91.0 --release 1 build/linux-release/appimage/AppDir build/linux-release/linux-packages
   packaging/linux/make-linux-packages.sh --version 0.91.0 --release 2 build/linux-release/appimage/AppDir build/linux-release/linux-packages
   tools/linux-packages-test.sh build/linux-release/linux-packages
   ```
3. **The clean-system script's own steps** (the ctest
   `repo.linux-packages-clean-system`,
   [tools/check-linux-packages-clean-system.sh](../tools/check-linux-packages-clean-system.sh)),
   without a package or a container: stand-ins for the package manager and
   MitCad's programs, in a folder that stands for the system's `/`. A whole
   run passes, a wrong version after the upgrade fails the upgrade step, and
   a file left behind fails the removal.

## Release time

**Baseline.** The 0.90.0 release's Linux runs (the release timeline)
took these times:

| Step | Time |
|---|---|
| configure | 19–58 s |
| build | 2 s–34 min (incremental to clean) |
| `package` (the `appimage` target) | 73 s–3 min |
| `package-test` (`appimage-test.sh`) | 6–11 min |
| check-all `--full` | 22–57 min |

**The packages' cost.** Measured in the 0.96.0 release's Linux build
(x86-64, 24 December 2026), which made the `.deb` only:

| Step | Seconds |
|---|---|
| snapshot | 0.2 |
| scan | 14.8 |
| `.deb` | 69.3 |
| `.rpm` | not made |
| **total** | **84.3** |
| the AppImage step (`appimage` target), for comparison | 191 |

That is 44 % of the AppImage step's time, within the cap of five minutes
and under three minutes. The payload is about 870 MB unpacked, and the
`.deb` is 564 MB (the AppImage 539 MB). The `.rpm` packs the same payload
once more. Its time follows with the next release's run.

The handoff worked as planned: the packages were made in the background,
the AppImage was ready 85 s before them, and the release waited 0 s in
`--wait`. The clean-system run took 494 s beside the release's other work.

**AppImage first.** The packaging is built so that the AppImage never
waits for it:

1. The `appimage` step finishes. The AppImage is ready, and its test and
   signing go on as before.
2. `make-linux-packages.sh --background` makes the snapshot (seconds) and
   returns. It then makes the packages in the background, with their log
   and status in the output folder.
3. The release goes on: the AppImage's test, the web browser component,
   signing. The snapshot means a rebuild of the AppDir does not disturb
   the packages.
4. Before the packages are published, `make-linux-packages.sh --wait`
   waits for the status. It fails when the packaging failed, when the
   background run is gone without an end state, or after 1800 seconds (a
   third argument sets another limit). A failure leaves the AppImage's
   release as it is.

The background run is a child of the shell that started it. A command run
in a service scope of its own (such as a memory-capped scope) loses its
background children when the command ends. Start `--background` from the
release script's own shell, not inside such a scope. `--wait` reports a
run that was killed this way instead of waiting for it.

Nothing changes in the existing paths. `make-appimage.sh`, the AppImage,
its test, the update manifest (still the AppImages as `linux-x64` and
`linux-arm64`) and its signing are unchanged, and so are the Windows and
macOS releases. The release's Linux build script calls the packaging
and its check as [In the release](#in-the-release) shows.

## In the release

The clean-system run rides on the release's Linux build. That build
makes the AppImage and from it the packages, so there is no build of
the packages' own. The release machine has the tools the run needs:
podman, run rootless by the release's own user; `rpm`, which brings
`rpmbuild`; and `dpkg-dev`. It also needs network access to the
distributions' registries. Where the release builds in a root file system
of its own (Ubuntu 24.04, the build base), `rpm` and `dpkg-dev` must be
installed in that one, because the packages are made there. An `rpmbuild`
on the machine around it does not count.
[tools/linux-packages-release-check.sh](../tools/linux-packages-release-check.sh)
takes the release's packages as arguments and does the following:

1. It checks the engine. podman must run rootless, as the user who
   runs the release, never as root. The check stops with the reason when
   podman does not answer (for example, when the user has no
   subordinate ids in `/etc/subuid` and `/etc/subgid`). `--engine docker`
   uses docker instead.
2. It puts the packages into a folder of the check's own, as hard links.
   It also adds the older packages that the upgrade step starts from:
   - with `--appdir`, packages of the same AppDir one package release
     lower (`make-linux-packages.sh --release <n-1>`, made in the
     folder's `older/`). Their payload is the same, so the upgrade
     installs the release's own packages over them;
   - with `--older`, the packages given.

   Without either, the systems run no upgrade step.
3. It runs `tools/linux-packages-test.sh` on that folder: what the
   packages hold (the check of the ctest `app.linux-packages`), then each
   system of [Tests](#tests) in a fresh container. A newer image of a
   system is pulled when its registry has one.
4. It writes the record:
   - `linux-packages-record.md`: the tables for this document. They hold
     the packaging's step times against the AppImage step and the
     five-minute cap, and the handoff: whether the packages were made in
     the background, how long the release waited in `--wait`, and
     whether the AppImage was ready first. They also hold each system's
     install, libraries, `mitcad-cli`, desktop integration, launch,
     upgrade and removal, with the system's own glibc version.
   - `linux-packages-record.tsv`: the same times, one row each, for the
     release's timeline.

It reads the packaging's times beside the packages, in their folder's
`linux-packages-timings.tsv` and `linux-packages.status`, and refuses
packages whose packaging has not finished. Its exit status is the test's.
It writes the record either way. A failure concerns the packages only:
the AppImage's release goes on, and the packages are not published.

The release's Linux step, after the `appimage` step (`package` in the
release timeline):

```bash
packaging/linux/make-linux-packages.sh --background --version "$version" \
  build/linux-release/appimage/AppDir build/linux-release/linux-packages
# ... the AppImage's test, the web browser component, signing ...
wait_start=$(date +%s)
packaging/linux/make-linux-packages.sh --wait build/linux-release/linux-packages
waited=$(($(date +%s) - wait_start))
tools/linux-packages-release-check.sh \
  --appdir build/linux-release/appimage/AppDir \
  --appimage "build/linux-release/Mitcad-$version-x86_64.AppImage" \
  --appimage-seconds "$(awk -F'\t' '$1 == "package" { print $2; exit }' "$out/release-timings.tsv")" \
  --waited "$waited" \
  "$out/linux-packages-check" \
  build/linux-release/linux-packages/mitcad_*.deb build/linux-release/linux-packages/mitcad-*.rpm
```

Here `$version` is the release's version and `$out` its folder of logs.
Start `--background` from the release script's own shell (see
[Release time](#release-time)). The check itself may run in a
memory-capped scope: it starts no background work. `--appdir` needs the
AppDir as the `appimage` step left it. Without it (for example, when a
later step has removed it), `--older` with the previous release's
packages gives the upgrade step instead.

The check's folder (`$out/linux-packages-check`) then holds the
packages, `older/` with its packaging work tree, each system's log
(`clean-system-<image>.log`), the test's output
(`linux-packages-test.log`) and the record. The record is what the
release keeps; the rest can be removed after it. The packages are
published from `build/linux-release/linux-packages`, and only when the
check passed.

## Results

The clean-system run was made for the first time in the 0.96.0 release's
Linux build (24 December 2026, x86-64, podman 5.7.0, rootless), with the
`.deb` only ([In the release](#in-the-release)):

- **The `.deb` installs, finds its libraries and starts** on Debian 13,
  Ubuntu 24.04 and Ubuntu 26.04. `mitcad-cli`, the desktop file, the MIME
  type and the demo block's screenshot passed on all three. Debian 12
  refused the package for its glibc (`libc6 (>= 2.39)`), as it should.
- **The upgrade step failed on all three, by the check's own fault**
  (mitcad#7025). The package manager had installed the newer package, and
  `mitcad-cli` ran and printed the right version. The check compared that
  with the wrong text: the system's `/etc/os-release` had replaced the
  package's version, and the program's second output line (`trial
  identity: off`) was compared too. Both are mended, and the ctest
  `repo.linux-packages-clean-system` covers them.
- **Removal was not reached**, because a run ends at its first failed step.
- **No `.rpm` was made**, so Fedora and openSUSE were not run. The release
  builds in an Ubuntu 24.04 root file system of its own, and the package
  `rpm` was not installed there, only on the machine around it. Without
  `rpmbuild` the release makes the `.deb` alone. `rpm` was installed there
  on 25 December 2026, after that build.

The next release's Linux build runs the mended check with both formats. Its
`linux-packages-record.md` fills the rest of the table below and the
`.rpm`'s time in [Release time](#release-time), and the recommendation
follows from it.

A run by hand, from a build of current `dev`, as the user who runs
podman:

```bash
cmake --build --preset linux-release --target appimage
packaging/linux/make-linux-packages.sh --version 0.91.0 --release 1 \
  build/linux-release/appimage/AppDir build/linux-release/linux-packages
tools/linux-packages-release-check.sh --appdir build/linux-release/appimage/AppDir \
  build/linux-packages-check build/linux-release/linux-packages/mitcad_0.91.0-1_amd64.deb \
  build/linux-release/linux-packages/mitcad-0.91.0-1.x86_64.rpm
```

The glibc versions of the Debian and Ubuntu systems are the run's own. Those
of Fedora and openSUSE, which have not been run, are the expected ones from
each release's own announcements. "Install" includes the libraries,
`mitcad-cli` and the desktop integration.

| System | glibc | Expected | Install | Launch | Upgrade | Remove |
|---|---|---|---|---|---|---|
| Ubuntu 24.04 | 2.39 | installs | ok | ok | failed (the check's fault) | not reached |
| Ubuntu 26.04 | 2.43 | installs | ok | ok | failed (the check's fault) | not reached |
| Debian 13 | 2.41 | installs | ok | ok | failed (the check's fault) | not reached |
| Debian 12 | 2.36 | refused (glibc) | refused (glibc) | – | – | – |
| Fedora 43 | 2.42 (expected) | installs | not run | – | – | – |
| Fedora 44 | 2.43 (expected) | installs | not run | – | – | – |
| openSUSE Leap 16.0 | 2.40 (expected) | installs | not run | – | – | – |
| openSUSE Tumbleweed | rolling | installs | not run | – | – | – |
| openSUSE Leap 15.6 | 2.38 (expected) | refused (glibc) | not run | – | – | – |

Ubuntu 25.10 and Fedora 42, which the prototype listed, are past their end
of life. Their repositories are gone from the usual mirrors, so a clean
container of them can no longer install anything. Leap 15.6 is past its
end of life too. It only has to refuse the package, which needs none of
the test's tools. Its repository on the distribution's download server
still answered in December 2026. Whether the image's package manager
reaches it is for the run to show.

openSUSE Leap 16.0's repository (December 2026) carries every tool that the
clean-system script installs there: `xorg-x11-server-Xvfb`, `Mesa-dri`,
`desktop-file-utils`, `shared-mime-info`, `file` and `findutils`. Its
glibc is 2.40, as the table expects.

## Open points

- **Automatic system updates** need a package repository: an apt
  repository and an rpm repository (or a build service), with their
  metadata signed by a key kept in the release environment, as the update
  key is ([updates.md](updates.md#signing-a-release)). Until then a user
  upgrades by installing the newer file, and MitCad announces it.
- **Package signatures:** the prototype's packages are unsigned. `apt`
  and `dnf` install a local unsigned file. `zypper` needs
  `--allow-unsigned-rpm`.
- **Size:** the packages bundle Qt, OCCT and the render worker's
  libraries, as the AppImage does, about the AppImage's size. Packages
  built against each distribution's own Qt and OCCT would be smaller, but
  they would need one build per distribution and version, which the
  five-minute cap rules out.
