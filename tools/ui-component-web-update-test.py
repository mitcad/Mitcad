# SPDX-License-Identifier: MIT
# check-all sources: app/webbrowser app/framework/BackgroundCheck.hpp app/framework/TestDriver.cpp core/ffi/src/web_downloads.rs core/update tools/update-test-server.py app/tutorials
"""The web browser component installed while MitCad is worked in
(mitcad#6292, MitCad Cloud feedback report 2383): a package served by a
local HTTPS server with a manifest signed for the run, its installation held
on its thread (MITCAD_TEST_BROWSER_INSTALL_HOLD) while the driver works. On
the UI thread, as it was, the hold stops the driver too and the run fails.

update: the build's component installed as an older version, a newer one
published. Component from Web opens and the update starts; a STEP file comes
in and Move/Copy starts, as reported; its Z arrow is dragged twice while the
package installs: the distance follows each move, nothing else is picked or
turned, and the hang watchdog says nothing. Then the update ends with its
message, Move/Copy still open with its distance, and OK moves the part. The
version in use stays beside the new one, which is the next start's.

install: the first download, its progress dialog shown and busy while the
package installs, then gone and the component handed on; and the one Tutorials
starts for a component too old for tutorials (MITCAD_TEST_TUTORIAL_RULES),
with the same dialog, ending with the question about a restart.

The served package is a small one whose module is no library: MitCad loads
none of it in the update and in Tutorials' replacement, and after the first
download says that it could not be loaded, which is where the component is
handed on.

Usage: ui-component-web-update-test.py update|install <app> <cli> <mitcad-release> <output folder>
                                       <Qt's bin> <the built web browser component>
"""
import contextlib
import importlib.util
import json
import os
from pathlib import Path
import secrets
import shutil
import subprocess
import sys
import tempfile
import time
import zipfile

HERE = Path(__file__).resolve().parent


def load(name, file):
    spec = importlib.util.spec_from_file_location(name, HERE / file)
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


web = load("ui_component_web_test", "ui-component-web-test.py")
tutorials = load("ui_tutorials_test", "ui-tutorials-test.py")

OLDER = "2026.101.1"
NEWER = "2026.102.1"
JOB = "web browser component installation"
HELD = "expect-log '^Component from Web: the installation is held for the test$' 60"
RELEASE = "unset-env MITCAD_TEST_BROWSER_INSTALL_HOLD"
INSTALLED = ("expect-log '^Component from Web: installed the web browser component %s \\(CEF ' 30"
             % NEWER.replace(".", "\\."))
DOWNLOADING = "expect-log '^Component from Web: downloading the web browser component https://127\\.0\\.0\\.1:' 60"


def described(component, version):
    """The build's component.json as the one of `version`."""
    content = json.loads((Path(component) / "component.json").read_text(encoding="utf-8"))
    content["version"] = version
    return content


def install_older(component, root):
    """The build's component installed in `root` as OLDER, the one in use:
    its files linked, not copied (over a gigabyte), where the file system
    can."""
    folder = root / OLDER
    for path in sorted(Path(component).rglob("*")):
        if not path.is_file() or path == Path(component) / "component.json":
            continue
        target = folder / path.relative_to(component)
        target.parent.mkdir(parents=True, exist_ok=True)
        try:
            os.link(path, target)
        except OSError:
            shutil.copy2(path, target)
    (folder / "component.json").write_text(json.dumps(described(component, OLDER)), encoding="utf-8")
    (root / "current.json").write_text(json.dumps({"version": OLDER}), encoding="utf-8")


@contextlib.contextmanager
def published(release, component, directory):
    """NEWER published as a release does: its package and the signed manifest
    on a local HTTPS server. Gives the environment that has a test build of
    MitCad read them."""
    openssl = tutorials.find_openssl()
    if openssl is None:
        raise RuntimeError("the test's HTTPS server needs openssl for its certificate")
    www = directory / "www"
    www.mkdir()
    certificate, key, port_file = directory / "cert.pem", directory / "key.pem", directory / "port"
    content = described(component, NEWER)
    package = www / "component.zip"
    with zipfile.ZipFile(package, "w", zipfile.ZIP_DEFLATED) as archive:
        archive.writestr("component.json", json.dumps(content))
        archive.writestr(content["module"], "no library: never loaded in this test\n")
        for index in range(20):
            archive.writestr("locales/%02d.pak" % index, "a locale\n" * 1000)
    with (directory / "server.log").open("ab") as log:
        subprocess.run([openssl, "req", "-x509", "-newkey", "ec", "-pkeyopt", "ec_paramgen_curve:prime256v1",
                        "-nodes", "-days", "2", "-subj", "/CN=localhost",
                        "-addext", "subjectAltName=IP:127.0.0.1,DNS:localhost",
                        "-keyout", str(key), "-out", str(certificate)],
                       stdout=log, stderr=subprocess.STDOUT, check=True, timeout=60)
        server = subprocess.Popen([sys.executable, str(HERE / "update-test-server.py"), str(www), str(certificate),
                                   str(key), str(directory / "requests.log"), str(port_file)],
                                  stdout=log, stderr=subprocess.STDOUT)
        try:
            limit = time.monotonic() + 30
            while not port_file.is_file() or not port_file.read_text(encoding="ascii").strip():
                if server.poll() is not None or time.monotonic() > limit:
                    raise RuntimeError("the HTTPS server did not start: %s" % (directory / "server.log"))
                time.sleep(0.1)
            base = "https://127.0.0.1:%s" % port_file.read_text(encoding="ascii").strip()
            signing = dict(os.environ, MITCAD_RELEASE_KEY=secrets.token_hex(32))
            signing.pop("MITCAD_RELEASE_KEY_FILE", None)
            public = subprocess.run([release, "public-key"], env=signing, capture_output=True, text=True, check=True,
                                    timeout=60).stdout.strip()
            subprocess.run([release, "manifest", "--version", "0.0.1", "--notes", base + "/notes.html",
                            "--browser", content["platform"], str(content["abi"]), NEWER, content["cef"], "0" * 64,
                            str(package), base + "/component.zip", "--out", str(www / "update-manifest.json")],
                           env=signing, stdout=log, stderr=subprocess.STDOUT, check=True, timeout=60)
            yield {"MITCAD_UPDATE_URL": base + "/update-manifest.json", "MITCAD_UPDATE_TEST_KEY": public,
                   "MITCAD_UPDATE_TEST_CA": str(certificate)}
        finally:
            server.terminate()
            server.wait(timeout=30)


def update_workflow(port):
    """The report's steps: the part from Component from Web moved while the
    update installs."""
    host = "http://127\\.0\\.0\\.1:%d" % port
    arrow = "'^Manipulator Move/Copy tz at '"
    distance = "'^Move/Copy Z Distance: ([0-9.]+) mm'"
    return [
        "background-job '%s'" % JOB,
        "wait-idle",
        "mark",
        "command insert.component_web",
        "focus-dialog '^Component from Web$' 60",
        "expect-log '^Component browser opened: 0 site\\(s\\)$' 60",
        "expect-log '^Component browser load end data:' 60",
        DOWNLOADING,
        HELD,
        # From here to the end of the installation: what the user does.
        "mark",
        "focus-widget componentBrowserAddress",
        "type http://127.0.0.1:%d/index.html" % port,
        "key Return",
        "expect-log '^Component browser page: %s/index\\.html \\(4 links\\)$' 60" % host,
        "invoke-widget componentBrowser clickLink 'Bearing 6494K13'",
        "expect-log '^Component from Web: inserted %s as component ' 60" % web.STEP.replace(".", "\\."),
        "expect-log '^Command Move/Copy started$' 20",
        "focus-main",
        "expect-log '^Preview Move/Copy: ok' 30",
        "wait-idle",
        # The Z arrow dragged: the distance follows while the button is held.
        "pointer-logged press %s left" % arrow,
        "pointer-logged move %s left 0 -40" % arrow,
        "expect-log '^Move/Copy Z Distance: (?!0 mm)[0-9.]+ mm' 20",
        "capture held %s" % distance,
        "pointer-logged move %s left 0 -80" % arrow,
        "pointer-logged release %s left 0 -80" % arrow,
        "expect-log '^Manipulator Move/Copy tz dragged to [0-9.]+$' 20",
        "wait-idle",
        "capture first %s" % distance,
        "expect-less ${held} ${first}",
        # And once more, from where it is now.
        "drag-from %s 0 -40" % arrow,
        "wait-idle",
        "capture second %s" % distance,
        "expect-less ${first} ${second}",
        # Only that: no ring turned, nothing else picked, no freeze, and the
        # package still being installed.
        "expect-no-log '^Move/Copy [XYZ] Angle: (?!0 deg)'",
        "expect-no-log '^Move/Copy [XY] Distance: (?!0 mm)'",
        "expect-no-log '^Move/Copy Objects: [2-9]'",
        "expect-no-log 'UI not responding for '",
        "expect-no-log '^Component from Web: installed the web browser component '",
        "expect-no-log '^Computing %s done in '" % JOB,
        # The installation goes on and ends: its message, Move/Copy as it was.
        RELEASE,
        INSTALLED,
        "expect-log '^Computing %s done in ' 30" % JOB,
        "expect-log '^Status [a-z]+: The web browser component was updated; MitCad uses it from its next start\\.$' 10",
        "wait-idle",
        "capture kept %s" % distance,
        "expect-near ${kept} ${second}",
        "expect-no-log '^Command Move/Copy (?!started$)'",
        "expect-no-log 'UI not responding for '",
        "mark",
        "key Return",
        "expect-log '^Moved 1 components [(]' 60",
        "quit",
    ]


def held_dialog(title):
    """The progress dialog while the installation is held: shown and busy;
    then the installation let go."""
    return [
        HELD,
        "focus-dialog '^%s$' 20" % title,
        "expect-widget-property browserComponentProgress visible true",
        "expect-widget-property browserComponentProgress labelText 'Installing the web browser component…'",
        "expect-widget-property browserComponentProgress maximum 0",
        "expect-no-log '^Component from Web: installed the web browser component '",
        "expect-no-log 'UI not responding for '",
        RELEASE,
        INSTALLED,
    ]


def first_download_workflow():
    """No component installed: asked, downloaded, installed, handed on (the
    served module is no library, which the browser's window says)."""
    return [
        "background-job '%s'" % JOB,
        "wait-idle",
        "mark",
        "command insert.component_web",
        "focus-dialog '^Component from Web$' 60",
        "button '^Yes$'",
        DOWNLOADING,
        *held_dialog("Component from Web"),
        "expect-log '^Component from Web: the browser module did not load: ' 30",
        "focus-dialog '^Component from Web$' 20",
        "button '^OK$'",
        "focus-main",
        "expect-no-widget browserComponentProgress",
        "quit",
    ]


def tutorials_workflow(source):
    """A component too old for tutorials: the newer one asked for,
    downloaded, installed for the next start, and a restart offered."""
    older, newer = OLDER.replace(".", "\\."), NEWER.replace(".", "\\.")
    return [
        "background-job '%s'" % JOB,
        "wait-idle",
        "set-setting tutorials/sources '%s'" % json.dumps([source]),
        "mark",
        "command help.tutorials",
        "expect-log '^Tutorials: listed %s \\(Beside the web\\) from .*: not started$' 60" % web.TUTORIAL,
        "wait-idle",
        "button '^Start$' tutorialStart_%s" % web.TUTORIAL,
        "expect-log '^Tutorials: the web browser component %s is too old; checking for a newer one$' 60" % older,
        "focus-dialog '^Tutorials$' 60",
        "button '^Yes$'",
        DOWNLOADING,
        *held_dialog("Tutorials"),
        "expect-log '^Tutorials: the web browser component %s replaces %s from the next start$' 30" % (newer, older),
        "focus-dialog '^Tutorials$' 20",
        "button '^No$'",
        "focus-main",
        "expect-no-widget browserComponentProgress",
        "expect-no-log '^Tutorials: MitCad restarts '",
        "expect-no-log '^Tutorial: opened '",
        "quit",
    ]


def check_components(root, kept):
    """NEWER installed whole and the next start's, `kept` beside it as they
    were, and nothing left of the download or the unpacking."""
    found = sorted(path.name for path in root.iterdir())
    expected = sorted([NEWER, "current.json", *kept])
    if found != expected:
        raise RuntimeError("the components' folder %s has %s, not %s" % (root, found, expected))
    current = json.loads((root / "current.json").read_text(encoding="utf-8"))
    if current.get("version") != NEWER:
        raise RuntimeError("the component of the next start is %s, not %s" % (current, NEWER))
    for version in [NEWER, *kept]:
        module = json.loads((root / version / "component.json").read_text(encoding="utf-8"))["module"]
        if not (root / version / module).is_file():
            raise RuntimeError("the component %s has no module" % (root / version))
    locales = len(list((root / NEWER / "locales").glob("*.pak")))
    if locales != 20:
        raise RuntimeError("%d of the package's 20 locales were unpacked" % locales)


def run_app(app, folder, qt_bin, served, script, **variables):
    """One run of MitCad with `script`, its settings, components and browsing
    profile those of `folder`; its log."""
    script_path = folder / "steps.mitcad-ui"
    script_path.write_text("\n".join(script) + "\n", encoding="utf-8")
    with tempfile.TemporaryDirectory(prefix="settings-", dir=folder) as temporary:
        environment = web.environment_for(folder, temporary, qt_bin)
        # Not the build's component as it is, which is never updated.
        environment.pop("MITCAD_BROWSER_COMPONENT_DIR", None)
        environment.update(served, MITCAD_TEST_INPUT=str(script_path), MITCAD_TEST_BROWSER_INSTALL_HOLD="1",
                           # As it is for a user; UI tests have it off.
                           MITCAD_HANG_WATCHDOG_MS="5000", MITCAD_HANG_DUMP="0",
                           MITCAD_TEST_FAILURE_PICTURE=str(folder / "steps"), **variables)
        log_path = folder / "app.log"
        with log_path.open("wb") as log:
            result = subprocess.run([app, "--ui=qt", "--no-native-dialogs", "--no-recovery", "--no-mcp"],
                                    env=environment, stdout=log, stderr=subprocess.STDOUT, timeout=300)
    text = log_path.read_text(encoding="utf-8", errors="replace")
    failed = [line for line in text.splitlines() if line.startswith("TestDriver: FAIL")]
    if result.returncode or failed or "TestDriver: quit" not in text:
        raise RuntimeError("the run ended with %s: %s %s" % (result.returncode, " ".join(failed), log_path))
    return text


def fresh(directory, name):
    folder = directory / name
    tutorials.remove(folder)
    (folder / "components").mkdir(parents=True)
    return folder


def run_update(app, cli, release, directory, qt_bin, component):
    folder = fresh(directory, "update")
    web.prepare(cli, folder, web.environment_for(folder, folder, qt_bin))
    install_older(component, folder / "components")
    server = web.start_server(folder)
    try:
        with published(release, component, folder) as served:
            text = run_app(app, folder, qt_bin, served, update_workflow(server.server_address[1]))
    finally:
        server.shutdown()
    web.check_clean_end(text)
    # The version this run loaded stays until the next start.
    check_components(folder / "components", [OLDER])
    print("PASS: Component from Web's update installs while the inserted part is moved: the Z arrow's distance "
          "follows each drag, nothing else moves or is picked, no freeze, and the update ends with its message")


def run_install(app, release, directory, qt_bin, component):
    first = fresh(directory, "first-download")
    with published(release, component, first) as served:
        run_app(app, first, qt_bin, served, first_download_workflow())
    check_components(first / "components", [])

    replaced = fresh(directory, "tutorials")
    install_older(component, replaced / "components")
    source = web.prepare_tutorial(replaced)
    with published(release, component, replaced) as served:
        run_app(app, replaced, qt_bin, served, tutorials_workflow(source.as_posix()),
                MITCAD_LIBRARIES_DIR=str(replaced / "cache"), MITCAD_TUTORIALS_DIR=str(replaced / "installed"),
                MITCAD_TEST_TUTORIAL_RULES="0")
    check_components(replaced / "components", [OLDER])
    print("PASS: the first download and Tutorials' replacement of the web browser component: the progress dialog "
          "shown and busy while the package installs, then the component handed on and a restart offered")


if __name__ == "__main__":
    if len(sys.argv) != 8 or sys.argv[1] not in ("update", "install"):
        sys.exit(__doc__)
    mode, app_path, cli_path, release_path, output, qt, built = sys.argv[1:]
    output = Path(output).resolve()
    output.mkdir(parents=True, exist_ok=True)
    if mode == "update":
        run_update(app_path, cli_path, release_path, output, qt, Path(built).resolve())
    else:
        run_install(app_path, release_path, output, qt, Path(built).resolve())
