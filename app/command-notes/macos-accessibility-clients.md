# Accessibility clients on macOS (mitcad#7362)

On macOS another program can read MitCad's window through the system's
accessibility interface at any time: a screen reader, a writing aid or an
assistant that is only running in the background. Qt's Cocoa plugin answers
it with one native element (`QMacAccessibilityElement`) per accessible
interface, on the UI thread.

## The crash

GitHub mitcad/Mitcad#2029: a SIGSEGV in `libqcocoa.dylib` at
`qt_plugin_instance + 0x7db88`, under `CopyMultipleAttributeValues`. With the
debug symbols of the same plugin (Qt 6.12.0 for macOS, arm64, UUID
`028e2655-9fd8-3e6e-a861-d6cd79b760bc`) the address is
`-[QMacAccessibilityElement accessibilitySelectedChildren] + 0xf8`: the
return from adding a selected item's element to the answer. The client was
asking a list, tree or table for its selected items; the stack does not tell
which one, nor who asked. The view commands before it have no part in it.

The fault is Qt's (QTBUG-149612, gone in Qt 6.12.1). A table's rows, columns
and unread cells are placeholder elements that carry the table's own id, and
each element deleted the interface of its id when it ended. The first read of
a selected item replaces its placeholder, so that read deleted the list's
interface and those of the items still to be read. A second one
(QTBUG-149629, still in Qt 6.12.1): the plugin makes an element for an
interface that Qt's cache is just removing.

The step `accessible-tree` never met it: it walks Qt's interfaces, where no
native element is made.

## The correction

`mac::guardAccessibilityElements()` (`app/platform/macos/AccessibilityGuard.mm`,
called in `main.cpp` after the `QApplication`) corrects the plugin's class at
run time, for every window and layout:

- an element that ends deletes no interface; the views and Qt's cache own
  them. Only where the plugin still has the deletions;
- an item without a place in its list (below a collapsed row) gets an element
  without a row, and an element's parent is the row its item is in now; both
  could raise an exception;
- Qt's announcement that an interface is about to go is not passed on to the
  plugin, which did nothing else with it. The removal itself still tells the
  clients.

Nothing is hidden from any client. With a plugin whose class has other fields
nothing is changed and the log says `Accessibility elements not guarded: Qt
<version> has others`.

Qt stays at 6.12.0 (`tools/dev-env/versions.sh`): the pinned installer does
not find Qt PDF for 6.12.1, which moved to another folder of Qt's
repository, and the packages must have it. With a Qt that has both fixes the
guard can go.

## Logs and tests

| Log line | When |
|---|---|
| `Accessibility elements guarded: Qt 6.12.0, deletions taken out` (`no deletions`: a Qt without them) | at the start |
| `Native accessibility: 212 elements, 2 lists, 1 selected items; 198 elements read before, 31 of them gone` | the test step `native-accessibility` |
| `AX client: 40 passes, 8400 elements, 40 selected items, 12 obsolete elements` (`not permitted to read other applications`) | the test step `ax-client-end` |

`app.ui-macos-accessibility-client`
(`tools/ui-macos-accessibility-client-test.sh`) runs the reported steps,
Finish Sketch, Extrude and four view turns, in the Floating and the Docked
layout, first with no client, then read all along. `native-accessibility`
calls the elements' own methods in the application's process, so it needs no
permission: it fails when a list answers other selected items than Qt has, or
when a list's accessible interface did not outlive the read, which is the
fault itself and shows without a crash. `ax-client <program>` starts
`mitcad-ax-walk` (`app/tests/ax_walk.cpp`), which sends the reported request
from a process of its own until `ax-client-end`. The system answers it only
with the Accessibility permission (System Settings, Privacy & Security);
without it the test says so and checks the rest, and with
`MITCAD_UI_REQUIRE_AX_CLIENT=1` it fails.
