This is a chapter of the [MitCad user guide](../user-guide.md#contents).

## Installation

MitCad runs on Windows, Linux and macOS. On macOS it needs Apple Silicon
and macOS 14.4 or newer. The website is
[mitcad.org](https://mitcad.org/). The downloads are on
[the releases page](https://github.com/mitcad/Mitcad/releases) on
GitHub. MitCad is under active development. A release comes as a Windows
installer, a Linux AppImage and a macOS disk image.

Each release on GitHub has these files:

| File | Content |
|---|---|
| `mitcad-<version>-windows-x64.exe` | The Windows installer |
| `mitcad-<version>-windows-x64.zip` | The portable `.zip` for Windows |
| `Mitcad-<version>-x86_64.AppImage` | The Linux AppImage |
| `Mitcad-<version>-aarch64.AppImage` | The Linux AppImage for 64-bit ARM (aarch64), an untested automatic build |
| `Mitcad-<version>-macos-arm64.dmg` | The macOS application disk image |
| `update-manifest.json` | The signed manifest for automatic updates |

MitCad checks once a day for a signed release and offers to install it.
The user or an administrator can set the checks to off. These
installations update themselves:

- The installation of the Windows installer
- An AppImage in a writable folder (not the one for 64-bit ARM)
- A macOS application bundle in a writable folder

Other installations only announce a new release:

- The portable `.zip`
- Unbundled development builds
- System packages
- Read-only installations
- On macOS, an app in a read-only disk image, on an App Translocation
  path or quarantined in Downloads

The startup log gives the reason. On macOS, copy the app to a writable
Applications folder first. MitCad does not ask for elevation to replace
a bundle that the current user cannot write. Refer to
[Updates](preferences-and-diagnostics.md#updates) and [updates.md](../updates.md).

### Windows

MitCad needs OpenGL 2.1 or newer on Windows. The installer runs as the
user. It installs in one of two scopes:

- **just for me** (the default): into `%LOCALAPPDATA%\Programs\Mitcad`,
  with the Start menu shortcut, the `.mitcad` file type with its
  thumbnails and previews in Explorer, MitCad under
  Open with for the files it imports (STEP, IGES, meshes and the others;
  which program opens them by default stays as it was) and the
  uninstall entry under `HKCU`. This scope does not need administrator
  rights, so there is no UAC prompt.
- **for all users**: into `Program Files\Mitcad`, registered under
  `HKLM`. Only this choice asks for elevation: the installer starts
  itself again elevated.

The page *Choose Users* after the license offers the choice. It starts
on *For all users* only when MitCad is installed for all users and not
for the current user. The installer first uninstalls an earlier version
in the same scope. It runs that version's own uninstaller silently, in
place.

A silent install uses these switches:

| Switch | Effect |
|---|---|
| `/S` | Installs just for the current user |
| `/S /AllUsers` | Installs for all users |
| `/CurrentUser` | Says the default (just for the current user) explicitly |
| `/EndPrograms` | Ends the programs that run from the installation's `bin` folder in your session, except MitCad itself, instead of stopping with exit code 3. The updater passes it after you chose End Them and Install |
| `/D=<dir>` | Sets the folder in both scopes. Put it last, without quotes |

A silent install whose `/D` folder is the folder of the installation
for all users stays for all users. The updater of an earlier release
runs such an install.

The installer writes the scope into `<dir>\installation.ini`
(`[Installation]`, `Scope=user` or `all`). The uninstaller and the
automatic updates read this file. An installation without the file is
from an earlier release, which was for all users. The uninstaller
removes only the files and the keys of its own scope. For all users it
elevates as the installer does.

The installer has these exit codes:

| Exit code | Meaning |
|---|---|
| 0 | Done |
| 1 | Canceled |
| 2 | Aborted (also when the installer could not uninstall the earlier version) |
| 3 | Programs from the installation are running (silent install). Nothing was changed. With `/EndPrograms`: programs it could not end, such as MitCad |
| 740 | Elevated, but still without administrator rights |
| 1223 | Elevation refused |

The portable `.zip` has the same files as the installer. It does not
update itself. It only announces a new release.

**On a computer with two graphics cards** (a laptop with integrated
graphics and a dedicated NVIDIA or AMD GPU), MitCad asks the graphics
driver for the dedicated, high-performance GPU, so that the 3D view
moves smoothly. It asks only there: with one graphics card, or with no
NVIDIA or AMD card, it asks nothing. When the 3D view still draws on the
integrated GPU after such a request, later starts with the same graphics
cards ask nothing. Your own choice still decides: in Windows Settings ›
System › Display › Graphics, set `mitcad.exe` to *Power saving* to keep
it on the integrated GPU, or to *High performance*; the driver's own
per-program setting works too. The environment variable
`MITCAD_GPU_PREFERENCE=default` makes MitCad ask nothing, and
`MITCAD_GPU_PREFERENCE=high-performance` makes it always ask. Restart
MitCad after a change. The log's `Graphics cards:` and `GPU preference:`
lines say which cards MitCad found and what it asked, and its
`OpenGL renderer:` line names the GPU the 3D view draws on (Help › Open
Log Folder).

**When the graphics driver restarts** (Windows restarts a driver that
stops answering, for a moment the screen goes dark or flickers), MitCad
draws its window again: the 3D view is rebuilt with the design, the
selection, the view and the undo history as they were, and the status
line says "The graphics driver restarted; MitCad redrew its window." The
log has a `Graphics reset detected: …; view rebuilt` line. If the view
gets no working graphics within a few seconds, MitCad says so: save your
work and restart MitCad. As soon as MitCad finds the restart, it writes
the recovery copy of every open design, so a later problem loses nothing.
When the 3D view cannot be rebuilt at all, MitCad says "The 3D view lost
its connection to the graphics card. Save your work and restart MitCad."
once and hides the view until you restart: the toolbar, the panels, Save,
Save As and closing MitCad go on working. Should the window stop
responding after that, MitCad writes the recovery copies of your changed
designs again, and Windows shows a message: "The 3D view lost the
connection to the graphics card, and MitCad does not respond. Close MitCad
and start it again. It offers the recovery copies of your designs." The
message leaves out the last sentence when a copy could not be written.
Closing a design's tab draws the other open
designs' 3D views again; should the closed design's view have left one of
them unable to draw, MitCad rebuilds that view the same way and the
status line says "Closing another design left this 3D view unable to
draw; MitCad drew it again." The log's `3D view N: first frame after 3D
view M let go of its OpenGL context` line says what the view found. The Render device setting
([Render device](appearances-and-rendering.md#render-device)) chooses the device of the rendered
view and Render Image only; the 3D view and the window always draw with
the graphics card.

#### Diagnosing a window that does not draw

On some computers with Intel integrated graphics alone, the window has
stayed white, or black with a white rectangle, or kept showing the Start
page after a design opened, while MitCad ran and took input. The log
then tells what the screen shows (Help › Open Log Folder):

- `Present diagnostics: …` at the start: the switches below that are
  set, the export table of `mitcad.exe` (the dedicated-GPU requests) and
  Windows' graphics settings (hardware-accelerated GPU scheduling, the
  graphics preference of `mitcad.exe`).
- `Present state …`: the window's native window, styles and pixel
  format, how many frames MitCad handed to the driver, the other MitCad
  windows over it, and the OpenGL driver files loaded.
- `Screen check …: presented` or `not presented`, about a second after
  the window was shown, resized or maximized, after the Start page was
  left and after a design opened: the screen under the window compared
  with the image MitCad drew. `unknown` means other windows covered it;
  MitCad then checks again when its window comes to the front. Bring the
  window to the front and wait a few seconds before you send the log.
  Only numbers are logged; set `MITCAD_DIAG_SCREEN_IMAGES` to an existing
  folder to save both images there as PNG files. `MITCAD_DIAG_SCREEN_CHECK=0`
  turns the checks off.

Each of these environment variables, set to `1` before MitCad starts,
turns one suspected cause off, so that a run with it shows whether the
window then draws. Try them one at a time:

| Variable | What it changes |
|---|---|
| `MITCAD_DIAG_NO_VIEW_GL` | The 3D view stays gray and never draws a design; the rest of the window draws as usual. |
| `MITCAD_DIAG_NO_REDRAW` | The 3D view is set up and follows the window's size as usual, but stays gray and never draws a design. |
| `MITCAD_DIAG_NO_FBO_RESIZE` | The 3D view keeps the size it started at: after a resize or maximize its picture is stretched or cut off. |
| `MITCAD_DIAG_NO_CAM_LAYER` | The CAM setups' work zeros are drawn with the rest of the design instead of over it. |
| `MITCAD_DIAG_NO_RESET_NOTIFICATION` | The OpenGL contexts are made without graphics-reset notification, as before 0.82.0. |
| `MITCAD_DIAG_SWAP_INTERVAL` | A number: how many display refreshes each frame waits for (`0` waits for none). |
| `MITCAD_DIAG_START_NORMAL` | The first window opens at its normal size, never maximized. |
| `MITCAD_DIAG_NO_WINDOW_FRAME` | No Windows 11 title bar color, Mica backdrop or rounded corners. |
| `MITCAD_DIAG_GL_FINISH` | Each frame of the 3D view is drawn to the end before the window shows it. |

`MITCAD_GPU_PREFERENCE=high-performance` asks the drivers for the
dedicated GPU as 0.78.0 did, and `MITCAD_VIEWPORT_AA=off` draws the 3D
view without smoothing.

On Windows with Intel graphics the 3D view draws without smoothing
(multisampling) by default: with it, such computers froze or showed a
white window as soon as the window was resized or maximized. The log
says `Viewport MSAA off on Intel GPU`. **Anti-aliasing** on the Graphics
page of Tools › Preferences then shows Off and cannot be changed, and a
2x, 4x or 8x chosen there in an earlier version is not used (up to 0.97 it
was, and could leave the window white from the start). To try the
smoothing on such a computer, set `MITCAD_VIEWPORT_AA=msaa4` (or `msaa2`)
before MitCad starts; if the window freezes or stays white, remove the
variable again. Elsewhere the view draws with four samples unless
Anti-aliasing says otherwise, and `MITCAD_VIEWPORT_AA=off` turns them off.

On Windows with an Intel driver of OpenGL 4.3 (Intel HD Graphics 4200 to
5000, Iris 5100 and 5200) the letters X, Y and Z at the orientation cube's
axes and at a CAM setup's work zero are drawn as small pictures: MitCad could
end inside the driver while it drew them as text, when another design was
opened. The log says `View axis letters drawn as pictures on Intel's OpenGL
4.3 driver`. `MITCAD_VIEWPORT_AXIS_LETTERS=pictures` does the same on any
computer, and `MITCAD_VIEWPORT_AXIS_LETTERS=text` draws them as text.

When the view orbits or pans slowly, even with nothing in it, turn on
**Preferences › Diagnostics › Show frame rate**. The view then shows its
[frame rate](preferences-and-diagnostics.md#frame-rate-of-the-3d-view), the
time of a frame and MitCad's own part of it. For a report, turn on the
[debug log](preferences-and-diagnostics.md#debug-log) too, and orbit and pan for a few seconds. Each
navigation then leaves a line such as `View navigation timing: orbit,
24 frame(s) in 0.70 s, 32.9 fps, longest frame 48.1 ms, slowest draw
12.30 ms, at 2560x1385 with 0 sample(s)`: the frames per second, the
longest wait between two frames, the longest time MitCad itself took to
draw one, and the size and samples the view drew at. A long frame with a
short draw means the time went to the graphics driver or to composing
the window; a long draw means it went to the scene. A smaller window or
Anti-aliasing **Off** shows how much the size and the smoothing cost.

Where the 3D view draws slowly, it draws less while you orbit, pan or zoom:
each edge and face once, and in a large assembly no edges if that is still
slow. The full picture is back as soon as the view stops. MitCad decides this by itself.
The line `View navigation cost:` in the debug log tells how many frames were
drawn this way (`lighter frame(s)`) and how long they took. `GPU` is the time
that the graphics card worked on a frame, in milliseconds. Where the time is
not known, `GPU unknown:` is followed by the reason. If `presenting` is long and `GPU` is short, the time went to
composing the window or to waiting for the screen.

### Linux

The AppImage is built on Ubuntu 24.04 and needs glibc 2.39 or newer:
Ubuntu 24.04 or newer, or a distribution based on them. It brings its
own Qt and does not use the system's. The AppImage for 64-bit ARM
(`aarch64`) needs the same and renders with the CPU only. It is built
automatically from the released source and is not tested. It comes to the
releases page some hours after the other files, does not have
Insert › Component from Web and does not update itself: download each new
version from the releases page.
Without FUSE, run it with `--appimage-extract-and-run`. At each start
the AppImage writes its desktop file and its icons into `$XDG_DATA_HOME`
if they differ, so docks show the icon. In the desktop file, `Exec` is
the AppImage with the file to open (`%f`) and `StartupWMClass=Mitcad`;
its `MimeType` lists designs and the files MitCad imports, so a file
manager opens a design in MitCad and offers MitCad under Open With for
STEP, IGES, meshes and the other imports (all but `.sc`, a name other
programs use too); `TryExec`, `X-AppImage-Name`
and `X-AppImage-Version` let AppImage managers list MitCad. When the
desktop file is already there, for example written by an AppImage
manager, MitCad merges its own keys into it instead of replacing it: the
keys MitCad does not set (a manager's `TryExec`, `X-AppImage-*` keys
and other keys of its own, a `NoDisplay` you set) stay, and when its
`Exec` runs the same AppImage, what the manager put around it there
(such as `env DESKTOPINTEGRATION=1`) stays too. The AppImage has no GTK. Thus
it uses the `xdgdesktopportal` platform theme unless
`QT_QPA_PLATFORMTHEME` is set. An AppImage in a writable folder updates
itself. `MitCad.AppImage cli <arguments>` runs the bundled `mitcad-cli`
([Command line](command-line.md#command-line)), for example
`MitCad.AppImage cli --version`. The AppImage's OpenSSL uses the
system's OpenSSL configuration (`/etc/ssl/openssl.cnf`, the
distribution's crypto policy) and certificates. If that configuration
does not load in it (an option only the distribution's own OpenSSL
knows), MitCad uses the AppImage's own minimal configuration for its
connections (update checks, downloads) instead, and its log says
`TLS: the system's OpenSSL configuration failed to load (…); using the
AppImage's own`.

In a Wayland session MitCad runs on X11 (XWayland) for now; the
environment variable `MITCAD_WAYLAND=1` runs it natively on Wayland, so a
scaled desktop (150 %, 200 %) shows a sharp window, but there the toolbar
panel does not yet show (mitcad#2031). Elsewhere it runs on X11. The log's `Display platform:` line
says which one runs and why; on X11 it also names how OpenGL draws
(`OpenGL through xcb_egl`, or `xcb_glx (QT_XCB_GL_INTEGRATION)` when that
variable was set before the start) and whether MitCad started again on
another option after the graphics check below failed, or to draw on the
graphics card. A problem report's
Diagnostics carry the same line. The log's `Graphics environment:` line
names the graphics cards and the variables of the launch that choose one
(on a laptop with two, such as `__NV_PRIME_RENDER_OFFLOAD=1`), and its
`Paint check` lines say whether the toolbar panel and the other panels over the 3D
view were drawn after the window opened and after the Start page. On Wayland the system does not let an
application move the cursor, so an orbit stops at the edge of the screen.

**A laptop with two graphics cards.** To draw the 3D view on the second
card, start MitCad as your distribution starts other programs there: with
`prime-run` for NVIDIA's driver (it sets `__NV_PRIME_RENDER_OFFLOAD=1` and
`__GLX_VENDOR_LIBRARY_NAME=nvidia`), or with `DRI_PRIME=1` for a card on Mesa's
drivers. The log's `OpenGL renderer:` line names the card that draws. If
the card you ask for does not answer, the first one draws. When you also set
`LIBGL_ALWAYS_SOFTWARE=1`, `__EGL_VENDOR_LIBRARY_FILENAMES` or
`QT_XCB_GL_INTEGRATION`, MitCad keeps that choice and does not look for the
second card itself.

**When the 3D view cannot start.** MitCad draws its window and the 3D
view with OpenGL through EGL. At each start, before the window shows, it
checks that the graphics driver gives it an OpenGL context and a surface
for the window. If the driver refuses the usual OpenGL version, MitCad
asks for the driver's own highest version instead. If nothing works,
MitCad starts again on X11 with GLX, as MitCad 0.69 drew its window. The
3D view then draws in an OpenGL context of its own through EGL, and each
of its frames is copied into the window, which costs a little speed on
large screens. Some NVIDIA drivers in a Wayland session need this: there
the window stayed black, or did not show at all, in MitCad 0.70. The
log's `3D view: drawn in its own EGL context` line says when this is
used. That context draws on the graphics card whenever EGL offers one,
even where EGL's default display would draw on Mesa's software renderer
(`llvmpipe`, slow when you orbit), as on a computer with both NVIDIA's
and Mesa's EGL libraries; the software renderer draws only where no
graphics card works. MitCad chooses the card in the same way when nothing
failed: if its window on X11, or on XWayland in a Wayland session, would draw
on the software renderer while a graphics card works, it starts again in this way by itself, and you need not
set any variables. The log's `Graphics check:` line then names the card and the software
renderer it was chosen over. A start with `LIBGL_ALWAYS_SOFTWARE=1`,
`__EGL_VENDOR_LIBRARY_FILENAMES` or `QT_XCB_GL_INTEGRATION` set keeps what
you chose. The log's `3D view: drawn in its own EGL context` line and its `OpenGL renderer:`
line name the renderer chosen. You can choose it yourself by starting MitCad with
`QT_XCB_GL_INTEGRATION=xcb_glx`. When NVIDIA's driver was updated and the
computer has not been restarted since, the running system still has the
older driver, which the new driver's libraries refuse: the graphics card
then draws nothing, and MitCad draws on the software renderer. The log's
`Graphics driver:` line says so, with both versions; restarting the
computer makes the graphics card draw again.

If the 3D view's own context cannot start either, MitCad in a Wayland
session starts once more, natively on Wayland (as with
`MITCAD_WAYLAND=1`). When nothing is left to try, the window, its panels
and its menus still show and work, and you can open, edit and save
designs, but the 3D view stays empty. It says "The 3D view cannot start
with this graphics driver." The log's `Graphics check:` lines say what was
tried and what failed (Help › Open Log Folder). In that case:

- Update the graphics driver. With NVIDIA's own driver, check that its
  EGL library is installed too: some distributions ship it in a package
  of its own.
- In a Wayland session, try the native Wayland platform: start MitCad
  with `MITCAD_WAYLAND=1`.
- To draw the 3D view without the graphics card, on Mesa's software
  renderer (slower, but it works everywhere), start MitCad with
  `__EGL_VENDOR_LIBRARY_FILENAMES=/usr/share/glvnd/egl_vendor.d/50_mesa.json`
  (the path of Mesa's file on most distributions) and
  `LIBGL_ALWAYS_SOFTWARE=1`.
- Report the problem with the session log of that start (Help › Send
  Feedback).

### macOS

MitCad needs Apple Silicon, macOS 14.4 or newer and OpenGL 4.1 core.
Apple has deprecated OpenGL, but it is present. The release is an
application disk image (`.dmg`). Copy the app to a writable
Applications folder. An app in a writable folder updates itself. An
app that runs from the read-only disk image, from an App Translocation
path or as a quarantined bundle in Downloads only announces a new
release. The startup log gives the reason.

The first start of a downloaded copy shows the system's security
warning, and MitCad does not open. The release is signed ad hoc and not
notarized by Apple, so macOS blocks it until you allow it once. Allow it
in one of two ways:

- **In System Settings:** try to open MitCad once and close the
  warning. Then choose **Apple menu › System Settings**, click
  **Privacy & Security** in the sidebar, go to **Security** and click
  **Open Anyway**. The button is available for about an hour after the
  attempt. Enter your login password and click **OK**.
- **In Terminal:** remove the quarantine attribute from the copied app:

  ```sh
  xattr -dr com.apple.quarantine /Applications/Mitcad.app
  ```

  If you copied the app to another Applications folder, use its path
  instead.

After either way, MitCad starts without the warning. Its automatic
updates start without it too: the updater adds no quarantine attribute
to the new version ([updates.md](../updates.md)).
