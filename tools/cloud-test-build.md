<!-- SPDX-License-Identifier: MIT -->
# An internal test build of the MitCad Cloud branch

MitCad Cloud's app side (the projects of mitcad#1957, the feedback of
mitcad#1961 and the app as an identity of mitcad-cloud#36) lives on its own
branch until MitCad Cloud is released officially. To try it on real
computers against the staging service, we make an **internal test build** of
that branch with the packaging tools every release uses, its version marked
as a test.

**Never published.** A test build never goes to a public release, the
GitHub mirror, the update manifest or public `main`/`features`. It is handed
to testers directly (a shared folder), and its files are deleted when the
test is over.

## The mark

`MITCAD_VERSION_SUFFIX` (a CMake cache variable, empty for every release)
is appended to the version: with `-cloud-test`, MitCad 0.48.0 shows and
reports `0.48.0-cloud-test` (About, the reports' diagnostics), the packages
are named `Mitcad-0.48.0-cloud-test-x86_64.AppImage`,
`mitcad-0.48.0-cloud-test-windows-x64.exe` and
`MitCad-0.48.0-cloud-test-macos-arm64.dmg`, and the build checks for no
updates (an update would replace it with a release that has no MitCad
Cloud). The macOS bundle's own version stays numeric, as macOS wants it.

## The service

The build talks to production (`https://cloud.mitcad.org`) unless told
otherwise. For staging, start it with the command-line option:

```
--cloud-service https://cloud-staging.mitcad.org
```

The option wins over `MITCAD_CLOUD_SERVICE` and the preference
`cloud/service`. While the address is not the default, About, the MitCad
Cloud dialogs, the report preview and My Reports show it ("MitCad Cloud:
https://cloud-staging.mitcad.org"), so a tester sees at a glance where the
build talks to. Sign-ins and this computer's key (Send Without an Account)
are kept in the system keychain per address: staging's and production's
never mix.

## Linux (AppImage)

In the build environment (Ubuntu 24.04, [development.md](../docs/development.md#linux-appimage)),
from a clean checkout of the branch:

```bash
tools/dev-env/install-appimage-tools.sh                          # once
cmake --preset linux-release -DMITCAD_VERSION_SUFFIX=-cloud-test
cmake --build --preset linux-release --target appimage
tools/appimage-test.sh build/linux-release/Mitcad-*-cloud-test-x86_64.AppImage
```

The release preset's own requirements hold as for a release (the render
worker's CUDA, HIP and oneAPI devices, `MITCAD_RENDER_REQUIRED_DEVICES`). Testers run it as

```bash
./Mitcad-0.48.0-cloud-test-x86_64.AppImage --cloud-service https://cloud-staging.mitcad.org
```

## Windows (installer)

In the Windows build VM ([development.md](../docs/development.md#windows-installer)):

```bat
tools\dev-env\msvc.cmd cmake --preset windows-release -DMITCAD_VERSION_SUFFIX=-cloud-test
tools\dev-env\msvc.cmd cmake --build --preset windows-release --target package
powershell -ExecutionPolicy Bypass -File tools\installer-windows-test.ps1 -MesaDir C:\dev\mesa\bin
```

`package` writes `mitcad-0.48.0-cloud-test-windows-x64.exe` and the `.zip`
of the same files. Testers start it from a shortcut whose target ends with
`--cloud-service https://cloud-staging.mitcad.org`, or from a command line:

```bat
"%LOCALAPPDATA%\Programs\Mitcad\bin\mitcad.exe" --cloud-service https://cloud-staging.mitcad.org
```

## macOS (disk image)

In the macOS build environment:

```bash
cmake --preset macos-release -DMITCAD_VERSION_SUFFIX=-cloud-test
cmake --build --preset macos-release
MITCAD_VERSION_SUFFIX=-cloud-test tools/package-macos.sh build/macos-release
```

The disk image is signed ad hoc (no Developer ID for a test): testers allow
it once in System Settings › Privacy & Security. They start it with

```bash
open -a MitCad --args --cloud-service https://cloud-staging.mitcad.org
```

## Before handing it out

- About shows the version with `-cloud-test` and "MitCad Cloud:
  https://cloud-staging.mitcad.org" (started with the option).
- Help › Send Feedback… offers Send Without an Account; one report sent
  that way reaches staging's Triage, and Help › My Reports shows it with
  Open in MitCad Cloud.
- The automated checks of the branch passed: `cargo test -p mitcad-cloud`,
  the application's unit tests, `tools/ui-feedback-cloud-test.sh` and
  `tools/ui-cloud-mitcad-test.sh` (and on Windows and macOS their ctests
  `app.ui-*-feedback-cloud`, `app.ui-*-cloud-mitcad`).
