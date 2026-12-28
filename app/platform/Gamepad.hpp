// SPDX-License-Identifier: MIT
// A gamepad for Test Flight (mitcad#6634, app/command-notes/
// test-flight-gamepad.md), read through SDL 3 (zlib licence), which knows the
// common pads' layouts. The library is loaded at run time, never linked: the
// Windows and macOS packages bring it (cmake/Gamepad.cmake), on Linux it is the
// distribution's. Without it, or without a pad, the flight has the keyboard.
// The unit test flight_gamepad gives the reader functions of its own.
#pragma once

#include <cstdint>

#include <QString>
#include <QtGlobal>

namespace mitcad {

// The functions of SDL 3 that MitCad calls, or (not `loaded`) why they are not
// there. Its objects are opaque here and its enumerations ints, as in its
// stable interface since 3.2.0.
struct GamepadLibrary {
  bool loaded = false;
  QString error;
  bool (*setHint)(const char*, const char*) = nullptr;
  void (*setMainReady)() = nullptr;
  bool (*start)(std::uint32_t) = nullptr;
  void (*stop)(std::uint32_t) = nullptr;
  void (*update)() = nullptr;
  void (*dropEvents)(std::uint32_t, std::uint32_t) = nullptr;
  std::uint32_t* (*list)(int*) = nullptr;
  void (*release)(void*) = nullptr;
  void* (*open)(std::uint32_t) = nullptr;
  void (*close)(void*) = nullptr;
  bool (*connected)(void*) = nullptr;
  const char* (*name)(void*) = nullptr;
  std::int16_t (*axis)(void*, int) = nullptr;
  bool (*button)(void*, int) = nullptr;

  // Loads `library`, a name the system's loader searches for or a path. It
  // stays loaded.
  static GamepadLibrary load(const QString& library);
};

// Where this system has SDL 3: the distribution's on Linux, one beside the
// application on Windows and in its bundle on macOS (never a search of other
// folders there). MITCAD_TEST_GAMEPAD_LIBRARY names another one for tests.
QString gamepadLibraryName();

// Whether `library` has what gamepads need, as `mitcad --gamepads` prints it
// for the package checks (mitcad#7318): "Gamepads: readable" or "Gamepads: not
// readable: <why>".
QString gamepadsLine(const QString& library);

struct GamepadState {
  bool connected = false;
  QString name;
  // The sticks, -1 to 1: positive to the right and down (pulled back).
  double leftX = 0.0;
  double leftY = 0.0;
  double rightX = 0.0;
  double rightY = 0.0;
  bool start = false; // the Start button, held
};

// The first gamepad connected, also one plugged in later. Used on the main
// thread only, as SDL asks.
class Gamepad {
public:
  explicit Gamepad(const GamepadLibrary& library);
  ~Gamepad();
  Q_DISABLE_COPY_MOVE(Gamepad)

  // Whether gamepads can be read at all.
  bool ready() const { return m_ready; }
  GamepadState read();

private:
  GamepadLibrary m_library;
  bool m_ready = false;
  void* m_pad = nullptr;
};

} // namespace mitcad
