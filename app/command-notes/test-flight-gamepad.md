<!-- SPDX-License-Identifier: MIT -->
# Test Flight with a gamepad (mitcad#6634)

Test Flight ([its section](../COMMANDS.md), "The Simulate workspace:
Aerodynamics") can be flown with a gamepad beside the keyboard.

- **The device** is `app/platform/Gamepad.cpp`, through SDL 3, which knows the
  common pads' layouts. The library is loaded when a flight opens
  (`GamepadLibrary::load`), never linked: the distribution's `libSDL3.so.0` on
  Linux, `SDL3.dll` beside the application on Windows and
  `Contents/Frameworks/libSDL3.0.dylib` in the bundle on macOS, which the
  packages bring (`cmake/Gamepad.cmake`, mitcad#7318). A Windows build folder
  has it too, a macOS one does not. Without it the flight has the keyboard and
  logs "Test flight without gamepads: …". `MITCAD_TEST_GAMEPAD_LIBRARY` names
  another library.
- **The packages' check**: `mitcad --gamepads` prints "Gamepads: readable" or
  "Gamepads: not readable: <why>" without a window. The installer's and the
  bundle's checks ask the installed program.
- **Reading**: `MainWindow::readTestFlightGamepad`, every 16 ms from the
  flight's opening to its end, also while it is paused. The first pad connected
  is taken, one plugged in later too. Nothing is taken from it while MitCad's
  window is not the active one.
- **The layout** (`simulate::FlightSticks::of`): the right stick is elevator
  and ailerons, the left one rudder and throttle, Start is Play or Pause. The
  middle eighth of a stick's way counts as let go. The elevator, ailerons and
  rudder follow the stick at once; the throttle changes as fast as the stick is
  pushed, because the stick springs back to its middle. A held key wins over
  the stick of the same control.
- **The panel** lists the sticks with the pad's name under the keys while one is
  connected. Logs "Test flight gamepad: <name>" and "Test flight gamepad:
  none".
- **Tests**: `flight_math` (the sticks as controls) and `flight_gamepad` (the
  reader with functions of the test's own: no pad, one plugged in, pulled out).
