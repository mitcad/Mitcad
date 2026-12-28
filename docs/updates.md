# Automatic updates

MitCad checks for newer releases. Where it can replace itself, MitCad
installs a newer release with your consent. The user guide also gives
the user-level description, refer to [Updates](user-guide/preferences-and-diagnostics.md#updates).

## Behaviour

MitCad checks for a newer release, shows a notice and, if the
installation permits it, installs the release. This section gives the
check, the notice and the installation on each platform. It also gives
the installations that only announce, a download that does not verify
and the report after an update.

**Check:** MitCad checks for updates at start-up, at most once a day.
The check starts 3 s after the window opens. You can also start a check
from *Help › Check for Updates*. A silent automatic check reports
nothing on failure. It also reports nothing when MitCad is up to date.
The manual check always reports.

**Notice:** when a newer release is available, MitCad shows a bar under
the toolbar. The bar does not block your work. It has the buttons
*Release Notes*, *Install*, *Skip This Version* and *Later*. If you
skip a version, MitCad does not announce that version again
automatically.

**Release Notes since the installed version (mitcad#4362):** when the
offered version is more than one release above the installed one,
*Release Notes* shows the notes of every release above the installed
version up to and including the offered one, newest first, in a window
of MitCad titled *Release Notes Since <installed version>*
(`app/update/ReleaseNotesWindow.cpp`): each release under its version,
with its date and a link to its release page, and its notes as written
on the release (Markdown; HTML in them is shown as text, and no image or
other resource they name is loaded). The window is read-only; a link
opens in the browser. It shows at most 100 releases, then a link to
`https://github.com/mitcad/Mitcad/releases` for the older ones. With only
the next release offered, *Release Notes* opens its release page as
before. The list is read when the button is clicked, never at a check
(`UpdateClient::readReleaseNotes`): GitHub's list of releases
(`releasesUrl`, below) with `per_page=30` and then the next page from
each reply's `Link` header, under the same rules as the check's requests
(HTTPS only, the redirects, at most 2 MiB a reply), until the installed
version's release (or one below it) is listed, more than 100 releases
are found, or 5 pages are read. A page of 30 keeps a reply, which holds
every release's assets and notes, within that size. Drafts are left out,
pre-releases (marked so or with a pre-release version) except on the
pre-release channel of the last check, and tags that are not versions
(`core/update/src/notes.rs`, `NotesRange`). If the list cannot be read
(offline, GitHub's rate limit, a reply that is not GitHub's list), the
release page opens instead and the log says why ("Update: the release
notes since <version> could not be read (...)"). The same button on the
Updates page of Preferences does the same. The tests' fake offer
(mitcad#1890) makes no request: its page opens.

**One update for the application (mitcad#1890):** the update's state
(an offer, a check or a download under way with its progress, verified
and waiting to install, a message) belongs to MitCad, not to a window
(`UpdateController::application()`, its row `UpdateRow`). Every design's
window has a bar of its own that shows that state; a window opened later
shows it at once, and a button clicked in any window (*Install*, *Skip
This Version*, *Later*, *Release Notes*, *Cancel*) acts once for the
application. Closing a design's window, also the one where *Install* was
chosen, keeps the download and the installation going while another
window stays open. The last window does not drop a download silently:
when it closes during a download (*File › Exit*, its close button),
MitCad says that the update is still downloading, with *Keep
Downloading* (the window stays open, and the update installs once it is
downloaded, closing the windows as below) and *Stop and Close* (the
download stops, MitCad closes). A download that is verified and waits
for the model to finish is staged when the last window closes, so that
it installs once MitCad has quit. To install, MitCad closes every
design's window as Quit does, each asking to save. As at Quit, the place
of the window worked in and its panels, the floating ones on a second
display too, are kept first, and the updated MitCad opens with them
(mitcad#6947).

**Install on Windows (NSIS installation):** MitCad downloads the
installer to a private folder with a random name in the temp folder,
`%TEMP%\mitcad-update-<random>`, and verifies it. Then the window
closes. MitCad asks you to save your work first. After MitCad has quit,
the installer runs silently into the same folder and scope as the
current installation. Then MitCad starts again.

The installer runs only after a second check. MitCad passes the SHA-256
of the verified manifest to `mitcad-updater.exe` on its command line
(`--sha256`). Right before the installer runs, the updater opens the
installer with read sharing only. While that handle is open, no other
program can write to the file, rename it or delete it. The updater
computes the SHA-256 through that handle (Windows CNG). It runs the
installer only if the hash matches. It runs the installer by the final
path of the open file, with links and junctions resolved. The handle
stays open until the installer has ended. Thus a program that replaces
the file between the first check and the start (for example, at the
UAC prompt of an installation for all users) cannot get its own file
run. If the check fails, the updater does not run the installer. It
starts MitCad again, and MitCad reports the reason from the last line
of the updater's log. The next start of MitCad removes the folder
(`updates/downloadFolders` lists it until then).

Programs from the installation keep its files locked (mitcad#1454). Once
MitCad has quit, the updater asks the MCP bridges that run from the
installation (`mitcad-cli mcp --connect`, started by AI assistants) to
end and waits a few seconds; the installer does the same. If a program
from the installation still runs, the updater asks what to do before it
runs the installer (mitcad#1584), in a window titled *MitCad Update*. It
names the programs and how many run, for example "3 MCP bridges of AI
assistant sessions (mitcad-cli.exe)", "MitCad (mitcad.exe)" or "a render
worker (mitcad-render.exe)", with *End Them and Install* and *Cancel*.
The `mitcad-cli.exe` that a running MitCad keeps to write a hang's dump
(mitcad#6553) is not named, by the installer neither: it is a part of that
MitCad and ends with it. The two buttons:

- *End Them and Install* first asks another MitCad (`mitcad.exe` from
  the installation) to close, as quitting it does: one design window at
  a time gets a close request, so MitCad asks about unsaved changes. If
  MitCad still runs after 30 s, the updater says so with *End Anyway*,
  *Wait* and *Cancel*; only *End Anyway* ends MitCad, and its unsaved
  changes are lost. Then the updater ends the other programs from the
  installation's `bin` folder of your session (the bridges, render
  workers, the assistant's launcher) and runs the installer with
  `/EndPrograms`, which ends what the updater could not with the
  installer's rights (elevated for an installation for all users). The
  log lists what was found, asked, ended and what remained.
- *Cancel* runs no installer and ends nothing.

The installer's exit code 3 stays the safety net: if a program from the
installation still runs (one of another user's session, or a MitCad that
was not ended), the installer replaces no file and ends with exit code 3.
After a *Cancel* or an exit code 3, MitCad starts again and says that the
update was not installed, naming the programs that still run (AI
assistant sessions connected to MitCad run `mitcad-cli.exe`; Task
Manager can end them). *Try Again* in that notice checks for the update
again and offers it. The silent installer run on its own (`/S` without
`/EndPrograms`) ends no program: nobody was asked.
Should an installation still be left with files of another build, MitCad
says so at start-up and does nothing else
([development.md](development.md#windows-installer)).

The scope comes from the `installation.ini` of the installation (refer
to [development.md](development.md#windows-installer)). An installation
just for the current user updates as the user, without a UAC prompt. An
installation for all users (Program Files) updates elevated. UAC asks
for permission, unless you already have administrator rights.

An installation of an earlier release has no `installation.ini`. Such
an installation was for all users, thus it continues to update there.
The installer recognises the folder of the installation for all users
and elevates itself.

**Install on Linux (AppImage in a writable folder):** MitCad downloads
the new AppImage next to the installed file, as the hidden file
`.<name>.update`. MitCad verifies the download and makes it executable.
After MitCad has quit, the new file replaces the old file in one atomic
step. Then the new MitCad starts.

**Install on macOS (application bundle in a writable folder):** MitCad
downloads the `macos-arm64` disk image to a private temporary folder and
verifies it. Then the window closes. MitCad asks you to save your work
first. After the process has quit, a helper mounts the disk image
read-only, without a Finder window. The helper checks the identifier,
the version and the code signature of the new app. Then it copies
`Mitcad.app` beside the current installation, into a staging folder.

If you reopen MitCad during the installation, it shows that the update is
in progress and closes that start. Before exchanging the bundles, the
helper asks desktop MCP bridges from the installed bundle to quit. The
bridges tell their clients to reconnect after the update. The helper also
stops the bundle's thumbnail extension, which Quick Look can launch again.
Other programs in the bundle have up to five minutes to quit on their own.
The helper logs their names, and if the wait expires, leaves the installed
bundle in place. The error shown at the next start names the programs that
were still running.

The helper detaches the disk image before exchanging the bundles in one
atomic step on the same filesystem. It keeps the old bundle until macOS
Launch Services accepts the relaunch. If the relaunch fails, the helper
reverses the exchange and starts the old version again. If the rollback
fails, the log gives the path of the old bundle that the helper kept. If
the filesystem does not support an atomic exchange, the installed bundle
does not move. An interrupted or failed update is reported on the next
start, where *Try Again* checks for the update again.

**Announce only:** some installations get the notice without *Install*:

- The portable `.zip`
- Unbundled development builds
- System packages
- Read-only installations
- On macOS, an app that runs from a read-only disk image
- On macOS, an app on an App Translocation path
- On macOS, a quarantined bundle in Downloads

The startup log gives the reason. On macOS, copy the app to a writable
Applications folder first. MitCad requests no elevation to replace a
bundle that the current user cannot write.

**A download that does not verify:** if the signature, the SHA-256 or
the size of a download does not match, MitCad deletes the download and
reports the problem. MitCad never runs such a download. MitCad refuses a
manifest with a bad signature.

**An expired manifest:** a manifest is good until its signed `expires`
day ([Manifest expiry](#manifest-expiry)). After it, the check at
start-up offers nothing. *Check for Updates* announces the release
without *Install* and gives the day the update information expired, so
that a computer whose date is wrong is told why.

**A release out for other platforms first:** a release can be published
for one platform days before another (mitcad#1390). Its manifest then
has no download for the later platform. On that platform the check at
start-up offers nothing (`Update check: MitCad <version> has no download
for <platform> yet` in the log), so that the notice comes once the
platform's download is in the manifest. *Check for Updates* says that
the release is out but has no download for this platform yet, by its
name (Windows, Linux or macOS), with *Release Notes* and *Later*: no *Install*, and no *Skip This
Version*, as skipping the version would also hide its download when it
comes out. "Download it from its release page" is said only to an
installation that announces only, for a release with its download.

**A download published with an earlier release (mitcad#3460):** the
macOS build of a release can finish after the next release is out, and
its disk image is then added to the earlier release. A check therefore
offers the highest release that is newer than the running version, is
eligible for the channel, and has a download for this build's platform
(`updateBuildPlatform()`: `macos-arm64` and `macos-x64` are told apart)
in a validly signed manifest that has not expired: an install candidate.
A newer release without such a download does not hide an earlier one
that has it. The offer, its *Release Notes* and its download all come
from that release's manifest, and the download is verified with it.
*Skip This Version* skips the offered version. Once the newer release
has this platform's download, the next check offers it. Without any
candidate, the check tells the newest release as it is: the check at
start-up stays quiet, and *Check for Updates* says that it has no
download for this platform yet, with *Release Notes* and *Later*, or
that its update information expired. Startup and *Check for Updates*
make the same choice (`UpdateClient`, with `ReleaseSelection` of
`core/update`); [Releases on GitHub](#releases-on-github) gives which
manifests a check reads.

The notice shows every text that comes from the network as plain text:
an error that carries a server's answer cannot add markup to the bar
(mitcad#938).

**Report:** after an update, the new MitCad reports the result. The
report comes from the settings in
[Settings and turning checks off](#settings-and-turning-checks-off).

An older production macOS version, released before the bundle updater,
can announce a new release. This occurs when the manifest of the
release lists `macos-arm64`. But you must download and install that
release manually. The asset in the manifest cannot add installation
code to the older application. When a version with the bundle updater
is installed, that version can install subsequent releases
automatically with your consent.

The local UI test simulates an earlier version with the corrected
binary. Thus it does not prove an update from an older production
binary.

The macOS updater keeps the code signature, the resource forks and the
extended attributes of the bundle. It adds no quarantine attribute and
removes none. It does not sign the release again, and it does not change
the Gatekeeper policy. If a code signature is present but invalid, the
updater refuses the bundle before it replaces the old bundle. The
Ed25519 release signature authenticates the disk image. macOS code
signing and Gatekeeper apply independently.

An ad-hoc signature, as development builds use, does not establish a
notarized developer identity. MitCad can verify an unsigned local bundle
as a download, but macOS can still refuse the bundle at launch. The
updater cannot change an unsigned or ad-hoc build into a notarized
application. It cannot give such a build a new Gatekeeper exception.

## Settings and turning checks off

The update settings are on the page *Tools › Preferences › Updates*. The
page has two settings:

- **Check for updates at start-up, once a day**: on by default
- The **channel**: *Releases* (stable, the default) or *Pre-releases
  too*

MitCad stores the settings under these keys:

| Key | Content |
|---|---|
| `updates/automatic` | the check at start-up, on or off |
| `updates/channel` | `stable` or `prerelease` |
| `updates/skipped` | the version that *Skip This Version* selected |
| `updates/lastCheck` | the time of the last check (UTC) |
| `updates/hintShown` | |
| `updates/installing`, `updates/installingFrom`, `updates/installLog` | set during an update |
| `updates/downloadFolders` | Windows: the private download folders that the next start removes |
| `updates/lastResult` | the result after an update: `installed 0.1.0 -> 0.2.0`, or `failed ...: <reason>` |

With the setting off, MitCad makes no request at start-up. *Check for
Updates* still asks when you select it.

The page also has the button *Check for Updates…* (mitcad#3838). It
makes the same manual check as *Help › Check for Updates…*
(`UpdateController::checkNow`, with the administrator's switch), on the
channel the page shows: in the dialog a channel changed and not yet
accepted is used for that check alone, and nothing is saved by it
(Cancel keeps the saved settings; only `updates/lastCheck` is written,
as by any check). In the macOS Settings window the channel is saved as
it changes anyway. A check or a download under way is shown instead of a
new check. Preferences stays open, and the page has a notice of its own
that shows the application's update row as the windows' bars do
(`UpdateRow::attachNotice`): the progress, up to date, an offer with
*Install* where the installation can install, a failure. The notice logs
`Update notice in Preferences (<state>): …`; the button logs
`Preferences: Check for Updates on the channel <stable|prerelease>`, and
a check on another channel than the saved one `Update check: on the
channel <channel>, not the saved one`. A verified update waits while a
modal dialog is open (Install clicked in the Preferences dialog): the
row says `MitCad <version> installs once the open dialog is closed.`
(logged `Update: MitCad <version> installs once the open dialog is
closed`), and the windows close to install once it has been closed.

An administrator can set update checks to off for every user, for
example for offline or managed installations. Then MitCad makes no
request at all. *Check for Updates* makes none either. Preferences
shows the switch off and gives the reason. The administrator has two
switches:

- The environment variable `MITCAD_NO_UPDATE_CHECK` with any value but
  empty or `0`. This switch works on every platform, for example in
  `/etc/environment` or in the system's environment variables.
- On Windows, the registry value `DisableUpdateCheck` (DWORD, not 0)
  under `HKEY_LOCAL_MACHINE\SOFTWARE\Policies\Mitcad\Mitcad`:

  ```bat
  reg add HKLM\SOFTWARE\Policies\Mitcad\Mitcad /v DisableUpdateCheck /t REG_DWORD /d 1 /f
  ```

## What is sent

A check is one HTTPS request for the manifest. On the pre-release
channel, a check is two requests: first GitHub's list of releases, then
the manifest. When the newest release has nothing to install for this
platform, the check also reads GitHub's list (on the stable channel) and
the manifests of the earlier releases, up to the first with a download
for this platform and at most 10 (mitcad#3460). An installation adds the
download. *Release Notes* of an offer more than one release ahead reads
GitHub's list of releases, one to five pages, when it is clicked
(mitcad#4362, [Behaviour](#behaviour)); a check never does. The requests carry the
User-Agent `MitCad/<version> (<platform>; <channel>)`, for example
`MitCad/0.2.0 (windows-x64; stable)`. The requests carry nothing that
identifies you or the machine:

- No cookies. MitCad keeps none and sends none.
- No cache
- `Accept-Language: *` instead of your languages
- No telemetry

MitCad uses HTTPS only. It follows a redirect only from HTTPS to HTTPS,
and at most five redirects. GitHub's downloads redirect to its CDN.

## Releases on GitHub

The project publishes releases on GitHub (`mitcad/Mitcad`). Each
release carries these assets:

| Asset | Content |
|---|---|
| `mitcad-<version>-windows-x64.exe` | the NSIS installer (`package`) |
| `mitcad-<version>-windows-x64.zip` | the portable `.zip` (`package`; announce only) |
| `Mitcad-<version>-x86_64.AppImage` | the Linux AppImage (`appimage`) |
| `Mitcad-<version>-aarch64.AppImage` | the Linux AppImage for 64-bit ARM (`appimage` on an aarch64 machine) |
| `Mitcad-<version>-macos-arm64.dmg` | the macOS application disk image (`dmg`) |
| `Mitcad-<version>-macos-x64.dmg` | the disk image of the separate Intel Mac build, once a release carries it (mitcad#2994; `tools/package-macos.sh` on an Intel Mac or `.github/workflows/macos-intel.yml`) |
| `update-manifest.json` | the signed manifest (`update-manifest`) |

The tag is `v<version>`. The version is a semantic version, for example
`0.2.0` or `0.3.0-beta.1`. The two channels read different addresses:

- **stable:** MitCad reads
  `https://github.com/mitcad/Mitcad/releases/latest/download/update-manifest.json`.
  GitHub's *latest* release is never a pre-release or a draft. MitCad
  ignores a pre-release version in it anyway. When that release is newer
  but has nothing to install for this platform (no download for it, or
  its manifest expired), MitCad also reads GitHub's list of releases
  (below) and the manifests of the releases below the latest, the highest
  version first: only releases that GitHub does not mark as pre-releases
  and whose version has no pre-release part. If the list cannot be read,
  the latest release's answer stands. A latest manifest that does not
  verify is refused, as before.
- **pre-release:** MitCad reads
  `https://api.github.com/repos/mitcad/Mitcad/releases?per_page=20`.
  This is the REST API, unauthenticated. One request a day stays far
  below the rate limit. MitCad takes the releases that are not drafts,
  have an `update-manifest.json` and are newer than the running version,
  pre-releases included, and reads their manifests the highest version
  first, verified as on the stable channel. With no release newer, the
  highest release's manifest tells that MitCad is up to date.

Either way, MitCad offers the first manifest that is an install
candidate (mitcad#3460, [Behaviour](#behaviour)): newer than the running
version on the channel, signed with the release key, valid and not
expired, with a download for this build's platform. It reads at most 10
manifests of the list and stops at the first candidate. A manifest of
the list that cannot be fetched or does not verify is no candidate, and
the next is read. Without a candidate, it tells the newest release that
it read, without a download or as expired; the check fails only when no
manifest could be read at all.

MitCad never offers a version that is not newer than the installed
version. Thus there are no downgrades. Build metadata (`+...`) does not
count in the comparison.

A release whose build for one platform comes out after the next release
gets that download in its own manifest: `mitcad-release manifest` signs
the release's manifest again with all its assets, the new one included
([Signing a release](#signing-a-release)), and it replaces that release's
`update-manifest.json`. GitHub's *latest* release stays the newer one.
Such a manifest expires like any other ([Manifest expiry](#manifest-expiry));
an expired one is no candidate.

## For developers

The update code has three parts:

- [core/update](../core/update/src/lib.rs): the manifest, the
  verification, the versions and the `mitcad-release` tool. It uses
  `ed25519-dalek`, `sha2` and `semver`. `ed25519-dalek` is 3.x, so its
  `curve25519-dalek` is 5.1 or newer (mitcad#2798: RUSTSEC-2026-0620,
  wrong scalar multiplication results in the AVX-512 backend of
  `curve25519-dalek` up to 5.0.0). The builds were not affected before
  either: every supported build (Linux, Windows, macOS) compiles with the
  stable Rust pinned in `rust-toolchain.toml`, and `curve25519-dalek`
  4.1.3 compiled its AVX-512 backend only with a nightly compiler; the
  nightly fuzz targets do not use `mitcad-update`. The update replaced
  the dependency instead of an exception in `core/deny.toml`.
- The bridge `core/ffi/src/update.rs`
- `app/update/`: the requests, with Qt Network. Thus TLS is Qt's
  platform backend. The first request logs it:
  `Update check: TLS <library> (<backend> backend)`, or
  `Update check: TLS unavailable (…)` with Qt's backends when none works.

**TLS on Linux:** Qt's OpenSSL backend loads `libssl.so.3` and
`libcrypto.so.3` at run time. The AppImage carries both, from one
OpenSSL build (vcpkg's), and Qt finds them in the AppImage before the
system's (mitcad#954). Before, the AppImage carried only `libcrypto`
(for the render worker), and Qt combined it with the system's `libssl`.
Two OpenSSL builds then ran in one process, and on some distributions
(Fedora) the check failed with "TLS initialization failed". The bundled
OpenSSL reads the system's `/etc/ssl/openssl.cnf` (the distribution's
crypto policy), and Qt reads the system's CA certificates itself
(`/etc/ssl/certs`, Fedora's `/etc/pki/tls/certs/ca-bundle.crt` and
others). It loads no engine or provider module: TLS needs none
([development.md](development.md#linux-appimage)). When the system's
configuration does not load in the bundled OpenSSL (mitcad#1208:
openSUSE's crypto policy sets `rh-allow-sha1-signatures`, an option
only its own OpenSSL knows), Qt would have no TLS (`Update check: TLS
unavailable`). So MitCad checks at start-up, before any request, whether
it loads: if it does, nothing changes; if not, MitCad loads the
AppImage's own minimal configuration (`usr/share/mitcad/openssl.cnf`)
in its place and logs `TLS: the system's OpenSSL configuration failed
to load (<first error>); using the AppImage's own`. The certificate
folders stay the system's.

### The manifest

`update-manifest.json` has this form:

```json
{
"manifest": {
  "format": 1,
  "version": "0.2.0",
  "date": "2026-10-06",
  "expires": "2027-01-04",
  "notes": "https://github.com/mitcad/Mitcad/releases/tag/v0.2.0",
  "assets": {
    "windows-x64": {
      "url": "https://github.com/mitcad/Mitcad/releases/download/v0.2.0/mitcad-0.2.0-windows-x64.exe",
      "size": 42614672,
      "sha256": "<64 hex digits>",
      "signature": "<128 hex digits>"
    }
  }
},
"signature": "<128 hex digits>"
}
```

- `signature`: the Ed25519 signature of `mitcad-update-manifest\n`
  followed by the exact bytes of the `manifest` value as the file has
  them. No canonical JSON is necessary. If you edit the file in any way,
  the signature breaks. MitCad checks the signature before it reads
  anything else of the manifest.
- `version`, `date` (`YYYY-MM-DD`) and `notes` (the release page,
  HTTPS).
- `expires` (`YYYY-MM-DD`, not before `date`): the last day the manifest
  is good for ([Manifest expiry](#manifest-expiry)). Manifests of
  releases before mitcad#938 have none and never expire. Older MitCad
  versions ignore the field.
- `assets`: one entry per platform. `windows-x64` is the installer,
  `linux-x64` is the AppImage, `linux-arm64` is the aarch64 AppImage,
  `macos-arm64` is the disk image and `macos-x64` the Intel Mac build's
  disk image. A build takes the asset of the system and architecture it
  was compiled for (`app/update/UpdatePlatform.hpp`, mitcad#2994): the
  Apple Silicon build `macos-arm64`, the Intel build `macos-x64` (also
  under Rosetta), and a release without its asset is announced only. Each
  entry gives the HTTPS address of the download, its size, its SHA-256
  and the Ed25519 signature of its statement:

  ```text
  mitcad-update-file
  version 0.2.0
  platform windows-x64
  size 42614672
  sha256 <64 hex digits>
  ```

  If a platform has no asset, the release has no download for it yet:
  only *Check for Updates* announces it, without *Install* and *Skip
  This Version* (mitcad#1390).
- Keys, signatures and digests are lowercase hex. `format` is 1. MitCad
  refuses a manifest of another format.

### The web browser component

Insert › Component from Web's browser (mitcad#1579, the module
`mitcad-webbrowser` with the Chromium Embedded Framework's runtime) is
not in the installers. It is a package of its own per platform,
`mitcad-browser-<version>-<platform>.zip`, which MitCad downloads on the
first Component from Web… and updates on its own cadence, whatever
MitCad's version. The manifest lists the packages in `browser` (left out
when there are none; earlier versions of MitCad ignore it):

```json
"browser": [
  {
    "platform": "windows-x64",
    "abi": 2,
    "version": "2026.1110.900",
    "cef": "156.0.27+ga10dae3+chromium-156.0.8078.88",
    "fingerprint": "<64 hex digits>",
    "url": "https://github.com/mitcad/Mitcad/releases/download/v0.60.0/mitcad-browser-2026.1110.900-windows-x64.zip",
    "size": 123456789,
    "sha256": "<64 hex digits>",
    "signature": "<128 hex digits>"
  }
]
```

- `abi` is the module's interface version (`kComponentBrowserAbi`,
  `app/webbrowser/ComponentBrowserHost.hpp`). A MitCad takes only a
  package of its own interface, the highest `version` among them, and
  says that MitCad needs an update when the manifest has packages only
  for other interfaces (with only older ones, that its package is not
  published yet). A manifest may list several interfaces, so that
  the latest release serves older versions of MitCad too.
- **Raising the interface** (mitcad#2289, interface 4 by mitcad#2281):
  nothing to do by hand. The interface is part of the package's
  fingerprint and `mitcad-release browser --abi` finds no package of the
  new interface in the latest manifest, so the release's
  `browser-package.sh` / `browser-package.ps1` build a new package on
  every platform, and `--keep-browser` keeps the older interface's
  packages in the manifest for the versions of MitCad before it.
- `version` is the package's own semantic version (the build's date and
  time, `YYYY.MDD.HMM`); `cef` the CEF version inside; `fingerprint` the
  SHA-256 of what the package is built from (the CEF version, the
  interface, the module's sources), which the release compares to decide
  whether to build a new package.
- `signature` is the Ed25519 signature, with the release key, of the
  package's statement:

  ```text
  mitcad-browser-package
  platform windows-x64
  abi 2
  version 2026.1110.900
  cef 156.0.27+ga10dae3+chromium-156.0.8078.88
  fingerprint <64 hex digits>
  size 123456789
  sha256 <64 hex digits>
  ```

  MitCad checks the manifest's signature, then the package's statement,
  size and SHA-256 (`core/update`: `browser_check`,
  `verify_browser_download`) before it unpacks anything. Both run on the
  thread pool (mitcad#6292): MitCad stays usable while a package installs.
- **A component too old for tutorials** (mitcad#2842): a package of the
  right interface whose module keeps no tutorial rules, or older ones
  (`mitcad_tutorial_page_guards`, mitcad#2615), loads for Component from
  Web but shows no tutorials. Opening a tutorial then runs this same
  check at once with the installed version, asks before the download and
  installs the newer package for the next start, so a fixed module needs
  a package of a newer `version` in the manifest (its sources change the
  fingerprint, so the release builds one).

**In a release** (the orchestrator's release tooling):

1. On each platform, after the build: `tools/browser-package.sh <build>
   <the latest release's update-manifest.json> <release public key>`
   (`tools/browser-package.ps1 -Build <build> -Latest … -Key …` on
   Windows) writes `<build>/browser-package.txt`: `unchanged`, or the
   new package's `PLATFORM ABI VERSION CEF FINGERPRINT FILE`.
2. A new package is uploaded to the release beside the installers.
3. The manifest is signed with `mitcad-release manifest … --keep-browser
   <the latest release's update-manifest.json>` (its packages carried
   over) and one `--browser PLATFORM ABI VERSION CEF FINGERPRINT FILE URL`
   per new package (which replaces a kept one of the same platform and
   interface). `mitcad-release renew` keeps the packages;
   `mitcad-release verify --browser PLATFORM ABI VERSION FILE` checks one.

### Manifest expiry

Design choice (mitcad#938): without an expiry, a still validly signed
manifest of release N+1 could be served again (by a compromised CDN, or
a mirror set with `MITCAD_UPDATE_URL`) to users of release N after
release N+2 fixed a fault in N+1, and hold them on N+1. Thus a manifest
carries a signed `expires`, and MitCad offers nothing from a manifest
past it:

- **Expiry:** `mitcad-release manifest` writes `expires` 90 days after
  the day it signs (`MANIFEST_VALIDITY_DAYS`), or `--expires
  YYYY-MM-DD`. The release environment renews the latest release's
  manifest well before then, for example monthly:
  `mitcad-release renew --manifest update-manifest.json --out
  update-manifest.json` signs it again with a new expiry, its version,
  date, notes and downloads unchanged (the downloads' signatures do not
  cover the expiry), and replaces the release's asset. A new release
  replaces the latest manifest anyway.
- **Clock tolerance:** a manifest counts as expired only more than 14
  days after its `expires` (`CLOCK_TOLERANCE_DAYS`), by the computer's
  clock in UTC.
- **Automatic checks** offer nothing from an expired manifest: the same
  as no newer release (`Update check: the manifest of MitCad <version>
  expired on <date>` in the log). A downgrade stays impossible as
  before.
- **Check for Updates** announces the release of an expired manifest
  without *Install*, with *Release Notes* and the day its update
  information expired.

Clocks that are wrong in a harmless way lock nobody out:

- A clock behind (a flat battery, 1970 or 2000, a wrong time zone)
  never makes a manifest look expired. It only lets an old manifest
  pass, as before mitcad#938.
- A clock ahead by days or weeks: a fresh manifest has 90 days and 14
  days of tolerance.
- A clock far ahead: the automatic check is silent, but *Check for
  Updates* still shows the release, its notes and the reason, and the
  release page works. Correcting the date restores *Install*.

What the expiry does not do: a server that serves nothing, or the
latest manifest within its validity, is not detected. The bound is the
validity: 90 days plus the tolerance after the last renewal. The core
checks only `expires` and never the release `date` against the clock.

### Signing a release

The release key is an Ed25519 key. Its private half exists only in the
release environment, as a CI secret. The private half is never in the
repository. Its public half is built into MitCad.

1. **Make the key** once and keep it secret. For example,
   `openssl rand -hex 32 > mitcad-release.key` writes the 32-byte seed
   in hex.
2. **Build the public key in.** The command
   `MITCAD_RELEASE_KEY_FILE=mitcad-release.key mitcad-release public-key`
   prints the public key. Put that line of 64 hex digits into
   [packaging/update-key.txt](../packaging/update-key.txt). As an
   alternative, point the CMake cache variable `MITCAD_UPDATE_KEY_FILE`
   at a file with the key. **Until then, the file holds a placeholder.
   A build without a key makes no update request at all.** Its *Check
   for Updates* says "This build of MitCad has no release key, so it
   cannot verify updates". **The core refuses every manifest.** CMake
   reports this when it configures.
3. **Sign the release** after `package`, in the release environment.
   Give the key in `MITCAD_RELEASE_KEY` (the hex digits) or in
   `MITCAD_RELEASE_KEY_FILE` (a file with the hex digits):

   ```bat
   tools\dev-env\msvc.cmd cmake --build --preset dev --target package
   set MITCAD_RELEASE_KEY_FILE=D:\secrets\mitcad-release.key
   tools\dev-env\msvc.cmd cmake --build --preset dev --target update-manifest
   ```

   `update-manifest` runs the release tool `mitcad-release`, built from
   `core/update`. The tool signs the installer as the `windows-x64`
   download at `<MITCAD_RELEASE_URL>/download/v<version>/<file>`.
   `MITCAD_RELEASE_URL` is a CMake cache variable. Its default is
   `https://github.com/mitcad/Mitcad/releases`. The notes are at
   `.../tag/v<version>`.

   The tool makes sure that the checks of the application accept the
   manifest. Then it writes `update-manifest.json` next to the
   installer. The Linux build environment makes the Linux AppImage
   (`cmake --build --preset <release preset> --target appimage`). One
   run of the tool signs a release with several platforms:

   ```sh
   mitcad-release manifest --version 0.2.0 \
     --notes https://github.com/mitcad/Mitcad/releases/tag/v0.2.0 \
     --asset windows-x64 mitcad-0.2.0-windows-x64.exe \
             https://github.com/mitcad/Mitcad/releases/download/v0.2.0/mitcad-0.2.0-windows-x64.exe \
     --asset linux-x64 Mitcad-0.2.0-x86_64.AppImage \
             https://github.com/mitcad/Mitcad/releases/download/v0.2.0/Mitcad-0.2.0-x86_64.AppImage \
     --asset macos-arm64 Mitcad-0.2.0-macos-arm64.dmg \
             https://github.com/mitcad/Mitcad/releases/download/v0.2.0/Mitcad-0.2.0-macos-arm64.dmg \
     --out update-manifest.json
   mitcad-release verify --manifest update-manifest.json --key <public key> \
     --asset windows-x64 mitcad-0.2.0-windows-x64.exe
   ```

   Never give the key on the command line.
4. **Publish** the installers and `update-manifest.json` as the assets
   of the GitHub release. The release's text is its notes, which
   *Release Notes* shows as written (mitcad#4362): they name the place of
   each new or changed setting by its menu path, a preference, an option
   of a preference or a check box of a command panel alike, for example
   *Tools › Preferences › Sketch › …* or *the Fillet command panel's …
   check box*, so that a user who reads the notes of several releases at
   once finds each setting.
5. **Renew** the latest release's manifest before it expires
   (`mitcad-release renew`, [Manifest expiry](#manifest-expiry)) and
   replace its asset. The tests of the release tool and of the expiry
   are in `core.update` (`an_expired_manifest_offers_nothing`,
   `expiry_dates_are_checked`, `manifests_expire_and_are_renewed`) and
   `tools/ui-update-test.sh` (step 3b).

There is no Authenticode signature yet. Thus Windows SmartScreen can
warn about a downloaded installer that you run by hand. MitCad itself
checks the Ed25519 signature.

To change to a new release key, first build a release with both keys.
`packaging/update-key.txt` takes one key per line, and MitCad accepts a
manifest signed with any of them. Sign that release with the old key.
Then installations can move to the new key.

### Tests

No test contacts any host but the machine itself. The tests point
MitCad at their own server only in a test build
([the test hooks](#the-test-hooks)). The tests are:

- `app.unit` (`app/tests/update_installer.cpp`, every platform): the
  private download folder of Windows and macOS (a random name in the
  temp folder, owner-only on Linux and macOS, a new one after removal,
  nothing else removed as a leftover). It also checks the updater's
  command line with `--sha256`, which MitCad writes and the updater
  reads (`app/update/UpdaterChecks.hpp`). The updater refuses a missing
  or malformed hash. The hash comparison of a file tells a changed file
  apart. An installation for all users only announces an update from a
  test's source, unless MitCad has administrator rights already
  (mitcad#921).
- `app.unit` (`app/tests/update_offer.cpp`, every platform): the
  notice's text and buttons (mitcad#1390). An installation that
  announces only, for a release with its download, is sent to the
  release page. A release without a download for the platform says so
  in the platform's name, without *Install* and *Skip This Version*, and
  an automatic check shows nothing of it.
- `app.unit` (`app/tests/update_row.cpp`, every platform): the
  application's update row with two windows' bars (mitcad#1890).
  *Install* clicked in the first acts once; the first window closes and
  the second keeps the download's state and its progress, which goes on
  there; a window opened later shows it at once; *Skip This Version* and
  *Later* in one window hide the row in every window.
- `tools/ui-update-one-row-test.sh` (Linux), the ctests
  `app.ui-windows-update-one-row` and `app.ui-macos-update-one-row`
  (mitcad#1890): the shared steps `tools/ui-scripts/update-one-row.mitcad-ui`
  with the fake offer (the test driver's step `update-fake-offer`, no
  server, no request; every build, the Windows VM's `dev` preset too,
  runs it). *Install*
  in the first design's window, a second design's row shows the
  download, the first design closed leaves the download going on in the
  second to "downloaded"; *File › Exit* during a download asks, and
  *Keep Downloading* keeps MitCad open until it is downloaded.
- `app.update_source_release` and `app.update_source_hooks`
  (`app/tests/update_source.cpp`, every platform): the update source
  built as a release and as a test build, whatever the build's own
  option, with every test variable set. The release keeps GitHub's
  addresses, its built-in keys, no extra certificate and its own
  version, and the core refuses a manifest signed with
  `MITCAD_UPDATE_TEST_KEY` (made by `mitcad-release` for the run). The
  test build takes them all, and the core accepts that manifest. Both
  keep the built-in keys apart for the gate of a build without a key.
- `core.update` (ctest, `cargo test -p mitcad-update`): manifests and
  downloads signed with keys that the tests make. The test covers valid
  manifests and downloads, and tampered manifests and downloads. It
  covers the wrong key, no release key, older and equal versions and
  pre-releases on the stable channel. It also covers skipped versions,
  invalid manifests, GitHub's list of releases and the release tool.
  `core/update/src/notes_tests.rs` covers the release notes since the
  installed version (mitcad#4362): the range up to the offered version,
  drafts, pre-releases per channel, tags that are not versions, the stop
  at the installed version across pages, the cap of 100 and of 5 pages,
  a code fence left open, and the `Link` header's next page;
  `app/tests/update_release_notes.cpp` (`app.unit`) the window: its
  title, the order, dates and links, Markdown without HTML, nothing
  loaded, and which links open.
  `core/update/src/selection_tests.rs` covers the choice among releases
  (mitcad#3460): a macOS download added to N+1 after N+2 (out for other
  platforms only) or before it is offered, and N+2 once it has its own;
  Apple Silicon and Intel builds each take their own disk image, also
  when the newer release carries only the other one; the stable channel
  takes releases only, the pre-release channel goes down by version, the
  running version is the floor, expired and invalid manifests are no
  candidates, and *Skip This Version* applies to the chosen release.
- `app.ui-macos-update` (`tools/ui-macos-update-test.sh`, in the macOS
  guest): a local HTTPS manifest and test-owned, ad-hoc signed
  application bundles in a real disk image. The test checks the atomic
  exchange and the rollback. It checks announce only on the mounted
  read-only image and on a synthetic App Translocation path. It checks
  the rejection of a changed download and of a broken code signature,
  and the rollback on a Launch Services refusal. Then it checks the
  offer, the download, the verification and the installation on quit
  and relaunch, with the real version of the build. It checks that a
  desktop MCP bridge quits with a reconnect message and that a program the
  updater leaves running is named in the error at the next start. Only the
  version of the initial process is overridden, to simulate an earlier
  installation. The path fixture checks the translocation policy. It
  does not claim that the OS translocated the fixture. Real OS
  translocation, and a production signed release manifest offered to an
  installed previous release, are separate release acceptance checks.
- `tools/ui-update-test.sh` (Linux, `check-all.sh` runs it): the test
  runs against a local HTTPS server (`tools/update-test-server.py`, with
  a certificate made for the run) and a release key made for the run.
  It checks the three ways to set checks off: the setting, the
  administrator's switch and a build without a release key. It checks
  the notice, what the requests send, skip and later, refused manifests,
  an HTTP redirect, an expired manifest, a release without a download
  for Linux (mitcad#1390), a Linux download published with an earlier
  release than the newest (mitcad#3460: offered at start-up and by
  *Check for Updates*, then the newest once it has its download) and the
  pre-release channel, also with a higher pre-release that has no Linux
  download. It checks *Release Notes* (mitcad#4362, step 4b): 0.82.0
  offered 0.86.0 reads the list on the click and shows the notes of
  0.86.0 to 0.83.0 in the window, from the bar and from the Updates page
  of Preferences; an unreadable list opens the release page; 0.85.0
  offered 0.86.0 opens its page. It checks a per-user
  AppImage (a script stands for one) that refuses a tampered download
  and then updates itself after it saves the changed design. It checks a
  read-only AppImage that only announces.
- `tools/ui-update-keeps-panels-test.sh` (Linux, two screens): the floating
  panels of the window worked in are at their places on the second screen
  after an update installed from the app, and after a quit and a restart
  (mitcad#6947).
- `tools/installer-windows-test.ps1 -MesaDir ...`, and the ctest
  `app.installer-windows` (configured with `MITCAD_MESA_DIR`): the ctest
  runs once `package` has made the installer of the build, and is
  skipped otherwise. The installed `mitcad-updater.exe` does not run an
  installer with a SHA-256 that is not the given one, or without one,
  and it logs the reason as its last line. With a `mitcad-cli mcp` from
  the installation running, the silent installer ends with code 3 and
  changes no file, and the updater asks whether to end it: on *Cancel* it
  changes no file and its last line names `mitcad-cli.exe`; a
  `mitcad-cli mcp --connect` is asked to end, and the install then
  replaces every file (mitcad#1454). The silent installer with
  `/EndPrograms` ends a `mitcad-cli mcp` itself and installs; the updater's
  *End Them and Install* ends it and the update replaces every file. A
  MitCad from the installation with an unsaved design is asked to close,
  asks whether to save and is not ended; *Cancel* in the updater's next
  question then changes nothing (mitcad#1584; the test answers the
  updater's task dialog with `TDM_CLICK_BUTTON`). An installation just for the
  current user refuses a tampered download. The download goes to a
  private folder. Then the installation updates itself from a local manifest
  served over HTTPS, as an installation for all users also does. It
  saves the changed design, starts again as the new version and stays
  registered in its scope only.
- `tools/appimage-test.sh`, and the ctest `app.appimage`: the ctest runs
  once `appimage` has made the AppImage of the build, and is skipped
  otherwise. The real AppImage is signed as the `linux-x64` download
  with a key made for the test and served over HTTPS from 127.0.0.1.
  MitCad offers it with *Install*. The AppImage replaces itself after
  MitCad has quit and starts again as the release. The check uses the
  AppImage's own OpenSSL: the logged TLS library is the bundled
  libcrypto's version, and MitCad has loaded `libssl.so.3` and
  `libcrypto.so.3` from the AppImage only. Two short runs before it set
  `OPENSSL_CONF` to a configuration with an unknown option (MitCad falls
  back to the AppImage's own, logs it once, and the check's TLS works)
  and to one that loads (no fallback), mitcad#1208.

#### The test hooks

The tests point MitCad at their server with environment variables. Only
a **test build** reads them: a build configured with the CMake option
`MITCAD_UPDATE_TEST_HOOKS` (mitcad#921). The option is off by default
and in the release presets (`linux-release`, `macos-release`,
`windows-release`), and on in the debug presets (`linux-debug`,
`macos-debug`), which the development builds and `check-all.sh` use.

| Variable | Content |
|---|---|
| `MITCAD_UPDATE_URL` | the stable channel's manifest instead of GitHub's (HTTPS) |
| `MITCAD_UPDATE_RELEASES_URL` | the list of releases: the pre-release channel's, and the stable channel's when the latest release has nothing to install (mitcad#3460; without it, a test build reads GitHub's list then) |
| `MITCAD_UPDATE_TEST_KEY` | a public key trusted besides the built-in one |
| `MITCAD_UPDATE_TEST_CA` | a PEM certificate the update requests and the web browser component's downloads trust besides the system's |
| `MITCAD_TEST_VERSION` | the version MitCad compares with (the new MitCad an update starts does not get it) |
| `MITCAD_TEST_BROWSER_INSTALL_HOLD` | while set, the installation of a downloaded web browser component waits on its thread, two minutes at the most (mitcad#6292) |
| `MITCAD_TEST_TUTORIAL_RULES` | the tutorial rules the web browser component's module is taken to keep; 0 is one too old for tutorials (mitcad#6292) |

The policy:

- **A release never reads these variables.** Whoever can set a user's
  environment (on Windows, any program that runs as the user can write
  `HKEY_CURRENT_USER\Environment`) could otherwise point MitCad at a
  server of their own and have a key of their own trusted. MitCad would
  then offer, verify and install their installer as a genuine update,
  and on an installation for all users the UAC prompt that the user
  expects after *Install* would run it with administrator rights. A
  release checks GitHub's addresses with the built-in release keys only,
  and compares its own version.
- MitCad logs where its updates come from at start-up, also with checks
  off: `Update source: manifest at <url>, releases at <url>, N built-in
  release key(s)` (`and the test key` when a test build took one). With
  any of the variables set, a second line says `this test build reads
  ...` or `this build ignores ... (MITCAD_UPDATE_TEST_HOOKS off)`.
- **A test's source never asks for administrator rights.** When a test
  build takes an address, a key or a certificate from the environment,
  an installation for all users only announces a release, unless MitCad
  runs with administrator rights already. Then the update elevates
  nothing (the installer test runs so). A changed version alone
  (`MITCAD_TEST_VERSION`) is not a test's source.
- **A build without a release key makes no update request**, also when
  a test build has `MITCAD_UPDATE_TEST_KEY` set: only the built-in keys
  count.
- A configure that requires the render worker's CUDA device (a release:
  `MITCAD_RENDER_REQUIRED_DEVICES` naming CUDA, as a cache variable or
  from the environment) stops when `MITCAD_UPDATE_TEST_HOOKS` is on. The
  `update-manifest` target of a test build refuses to sign.
- The update tests take the option from the build: the ctest's
  `UI_UPDATE_TEST_HOOKS`, or the build folder's `CMakeCache.txt`. Built
  without it (a release's configuration), `app.appimage`,
  `app.installer-windows`, `app.ui-macos-update` and
  `tools/ui-update-test.sh` check that MitCad ignores the variables: its
  own version, GitHub's addresses, the built-in keys only, no request to
  the test's server. A release AppImage (`appimage-test.sh
  --require-cuda`) with the option on fails.

On Windows the `dev` preset of the build VM inherits `windows-release`
and builds the releases too, so it stays without the option. Configure a
separate build with `-DMITCAD_UPDATE_TEST_HOOKS=ON` to run the update
part of `app.installer-windows`.

The other UI tests set `MITCAD_NO_UPDATE_CHECK=1` (in `ui-test-lib.sh`
and `ui-windows-lib.ps1`). Thus they make no requests.

The update row's UI tests (mitcad#1890) take a fake offer from the test
driver instead of a server: its step `update-fake-offer <seconds>` makes
the updates offer MitCad 999.0.0 without a request, installable whatever
the installation, "downloaded" in steps over that time and then neither
verified nor installed (*MitCad 999.0.0 is downloaded. A test's fake
update is not installed.*). It answers *Check for Updates* also with
`MITCAD_NO_UPDATE_CHECK` set, which the tests keep. The tests of
*Check for Updates…* on the Updates page of Preferences
(`tools/ui-preferences-check-updates-test.sh` and its Windows and macOS
wrappers, mitcad#3838) unset it, because the switch disables the page's
Channel choice, and set `updates/automatic=false` in their own settings
instead: no start-up check, and the fake offer answers the button. No environment
variable turns it on: only a script the driver runs (`MITCAD_TEST_INPUT`)
does, and a driver can already do anything a user can; nothing it offers
is installed.

## Trial versions

A trial version (mitcad#5973) is a build of a branch that is not
released, for the people who try that work. It is installed beside the
released MitCad and gets its updates from a channel of MitCad Cloud. The
user guide describes it for the people who use one
([Trial versions](user-guide/preferences-and-diagnostics.md#trial-versions));
[development.md](development.md#a-trial-package) says how its package is
made.

### The identity file

The program is an ordinary build. What makes it a trial is the file
`mitcad-trial.json` in the folder of the program: `usr/bin` of the
AppImage, `bin` of a Windows installation.

```json
{
  "format": 1,
  "channel": "simulation",
  "version": "0.95.0-simulation.20261221.1",
  "kind": "prerelease",
  "commit": "<40 hex digits>",
  "branch": "simulation",
  "service": "production"
}
```

- `channel`: a lower-case letter, then lower-case letters, digits and
  hyphens, at most 40 characters.
- `version`: the release the trial goes towards, then
  `-<channel>.<day>.<number of the day>`. Trials order by day and number,
  after the releases before that release and before it.
- `kind`: `prerelease`, or `untested` for a build whose tests were not
  run.
- `service`: `production` or `staging`, never an address, so that a file
  cannot send a sign-in elsewhere.

MitCad and the bundled `mitcad-cli` read the file once, before anything
else (`app/framework/TrialIdentityFile.cpp`, `core/appinfo`). Every field
is checked and an unknown one refused. A file that is not valid makes no
trial at all: MitCad runs as the build it is, and says so in the log, in
the message band and in `--version`. The CMake option
`MITCAD_TRIAL_IDENTITY` (on by default) builds this in; without it the
file is ignored and `--version` prints `trial identity: off`. macOS has
no trial packages of this kind: the file is never read there.

`--version` prints the file's version, then its channel, kind, commit and
service, then `update test hooks: ignored`: a trial reads none of the
[tests' variables](#the-test-hooks), nor the installer's
(`MITCAD_TEST_UPDATE_COPY_GATE`, `MITCAD_TEST_UPDATE_WAIT_SHORT`), in a
test build either.

### What a trial does otherwise

- **Version:** the file's version is the application's everywhere: About
  (with the channel, the kind and the commit), the 3D view's version text,
  the headers of exported files, file statistics, the trailers of version
  history, edit locks, reports, and `X-MitCad-App`. That header takes at
  most 32 characters, so a long channel name is cut there. Windows are
  titled `<design> - MitCad Trial — <channel>`.
- **Stored name:** `MitCad Trial <channel>` in the place of the release's
  for the preferences, the data, cache and log folders, the libraries and
  the keychain entries. The sign-in has to be a trial's own: the service
  gives a new refresh token at each use and revokes a sign-in whose old
  token comes back, so a release and a trial that shared one would sign
  each other out.
- **Preferences:** the first start copies the release's once, those that
  *Export Settings* carries, without `updates/*`, `cloud/service` and
  `cloud/enabled` (`app/framework/TrialSettings.cpp`).
- **The system:** a trial registers no `.mitcad` file type, no
  `mitcad://` links and no thumbnails, and never asks to open MitCad Cloud
  links. On Linux it writes a desktop file of its own,
  `mitcad-trial-<channel>.desktop`, without a MIME type, and leaves the
  release's desktop file, icons, MIME type and thumbnailer alone. On
  Windows its installer has its own folder, uninstall entry and Start menu
  name.
- **AI assistants:** Connect AI Assistant writes an entry named
  `mitcad-trial-<channel>` beside the release's.
- **Reports:** feedback and error reports name the version, the channel
  and the commit.
- **Designs:** a trial writes `written_by` into the designs it saves
  ([architecture.md](architecture.md#designs-saved-by-trial-versions)).
  Its first save over a design that this channel did not write keeps a
  copy `<name> (before trial).mitcad` beside it.
- **Component from Web:** a trial brings no web browser component of its
  own. It loads the one that the newest release's manifest names
  ([The web browser component](#the-web-browser-component)), verified
  with the release keys, into its own data folder.

### Updates from the channel

The check runs when a release's would: at start-up, once a day, and from
*Check for Updates*. Preferences › Updates shows the trial's channel in
the place of the choice of channel. The administrator's switches turn it
off as they turn off a release's.

1. MitCad asks the channel for its newest build with the account's
   sign-in (`GET /app/channels/{channel}/manifest`, `core/cloud`
   `trial_manifest`). The address is the service's, built in.
2. It verifies the build's signed manifest with the trial key
   (`core/update/src/trial.rs`).
3. It reads the releases' own manifest from GitHub, verified with the
   release keys, whatever the channel answered. A release newer than the
   one the trial was made from (the manifest's `base`) is told of with
   *Open Release Page*. A trial never installs a release.

The notice then says one of these (`app/update/TrialOffer.cpp`):

| Found | Notice |
|---|---|
| A newer build | Its version, day and kind, with *Release Notes* (the build's own), *Install*, *Skip This Version* and *Later* |
| Not signed in, or signed in without an account | *Sign In…* |
| Not a member, or the channel is gone | A warning, with *Open Release Page* |
| The channel is closed | A warning, with *Open Release Page* |
| The trial terms are not accepted | *Open Trial Terms*, the service's page |
| The service has published no trial terms yet | That it gives no trial versions yet |
| The running build is withdrawn | A warning with the reason. The trial goes on working |
| A newer release alone | *Open Release Page*, *Skip This Version*, *Later* |

The automatic check shows these too. It says nothing of a failure and
nothing when the trial is up to date.

*Install* asks the channel for an address of the file that is good for a
few minutes (`trial_link`), downloads it, verifies it against the
manifest, and hands it to the same installers as a release's update,
which replace the trial's own AppImage or folder. The first untested
build asks for consent once; the consent is the account's
(`trial_consent`), and the Trial Versions page of MitCad Cloud turns it
off again. The channel gives untested builds only to who consented, so a
member who did not is not told of them. A trial installed for all users
never updates itself and says to reinstall it per user.

### The trial manifest

`mitcad-release trial-manifest` writes it, the service keeps it with the
build as it is, and the application verifies it:

```json
{
"manifest": {
  "format": 1,
  "channel": "simulation",
  "version": "0.95.0-simulation.20261221.1",
  "kind": "prerelease",
  "date": "2026-12-21",
  "expires": "2027-01-20",
  "base": "0.94.0",
  "assets": {
    "linux-x64": {
      "name": "MitCad-Trial-simulation-0.95.0-simulation.20261221.1-x86_64.AppImage",
      "size": 245366784,
      "sha256": "<64 hex digits>",
      "signature": "<128 hex digits>"
    }
  }
},
"signature": "<128 hex digits>"
}
```

- `signature`: the Ed25519 signature of `mitcad-trial-manifest\n` followed
  by the exact bytes of the `manifest` value.
- `base`: the release the trial was made from.
- `expires`: 30 days after `date` unless told otherwise.
- `assets`: a file's name, size and SHA-256, and the signature of its
  statement. There is no address: the channel gives one at *Install*.

  ```text
  mitcad-trial-file
  channel simulation
  version 0.95.0-simulation.20261221.1
  platform linux-x64
  size 245366784
  sha256 <64 hex digits>
  ```

The contexts differ from a release's, and both the manifest and the file
statement name the channel. So a trial's signature is worth nothing as a
release's, and nothing for another channel.

**The trial key** is a key of its own. Its public half is a line of
`packaging/trial-key.txt` (the CMake cache variable
`MITCAD_TRIAL_KEY_FILE`); a configure fails when that line is also a
release key. Only a trial uses it. While the file has no key, a trial
makes no update check and says that it cannot verify trial versions.

```bash
mitcad-release trial-public-key      # of MITCAD_TRIAL_KEY or MITCAD_TRIAL_KEY_FILE
mitcad-release trial-manifest --channel simulation --version 0.95.0-simulation.20261221.1 \
  --kind prerelease --base 0.94.0 --asset linux-x64 <file> --out trial-manifest.json
mitcad-release trial-verify --manifest trial-manifest.json --channel simulation --key <public key> \
  --asset linux-x64 <file>
```

### What a trial sends

Unlike a release's check, a trial's is signed in: MitCad Cloud knows the
account that asks, the channel, the platform and the version that runs.
The releases' manifest is asked of GitHub as a release asks for it, with
the trial's version in the User-Agent and no account.

A trial's AppImage needs a glibc and a libstdc++ as new as those of the
system it was packaged on, not the floor that releases keep
([development.md](development.md#linux-appimage)).

### Tests of trial versions

- `core.appinfo`, `core.update` and `core.cloud`: the identity's checks,
  the order of the versions, the signatures (a trial manifest is refused
  as a release's, for another channel and with another key), and the
  channel's answers against the stand-in service.
- `app.trial_identity_on` and `app.trial_identity_off`: the file read,
  missing and refused, with the CMake option on and off.
- `app.update_source_release` and `app.update_source_hooks`: a trial
  ignores the tests' variables, in a test build too.
- `app.unit` (`trial_offer.cpp`, `trial_settings.cpp`): the notices, the
  trial's names, its desktop file, its preferences.
- `tools/ui-trial-test.sh` (Linux): a trial as a person runs it, its
  updates from `mitcad-cli cloud test-server --scenario trials` up to the
  new version started.

For that last test a build with `MITCAD_UPDATE_TEST_HOOKS` accepts one
more service in the identity file, `loopback:<port>`: a stand-in on this
computer, over plain HTTP, whose trials and release manifest are verified
with a key that only the tests use. A build without the option refuses
such a file, and a package for people must never carry one.
