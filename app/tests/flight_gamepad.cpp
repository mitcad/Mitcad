// SPDX-License-Identifier: MIT
// Test Flight's gamepad (mitcad#6634, platform/Gamepad.hpp) with functions of
// the test's own in SDL's place: no pad, one plugged in later, its sticks and
// Start, pulled out, a second one taken after it; everything opened is closed;
// and a library that is not there or does not start.
#include "UnitTests.hpp"
#include "platform/Gamepad.hpp"

#include <array>
#include <cstdint>
#include <cstdio>
#include <vector>

#include <QDir>
#include <QString>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "flight_gamepad.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

// The made-up SDL: the pads plugged in by number, and what was asked of it.
struct Desk {
  std::vector<std::uint32_t> pads;
  std::array<std::int16_t, 6> axes{};
  int button = -1; // the one held
  bool starts = true;
  int running = 0;
  int opened = 0;
  int lists = 0;
  std::uint32_t inHand = 0;
};
Desk desk;

mitcad::GamepadLibrary library() {
  mitcad::GamepadLibrary made;
  made.loaded = true;
  made.setHint = [](const char*, const char*) { return true; };
  made.setMainReady = [] {};
  made.start = [](std::uint32_t) {
    desk.running += desk.starts ? 1 : 0;
    return desk.starts;
  };
  made.stop = [](std::uint32_t) { --desk.running; };
  made.update = [] {};
  made.dropEvents = [](std::uint32_t, std::uint32_t) {};
  made.list = [](int* count) {
    *count = static_cast<int>(desk.pads.size());
    ++desk.lists;
    auto* list = new std::uint32_t[desk.pads.size() + 1]();
    for (std::size_t k = 0; k < desk.pads.size(); ++k) {
      list[k] = desk.pads[k];
    }
    return list;
  };
  made.release = [](void* list) {
    --desk.lists;
    delete[] static_cast<std::uint32_t*>(list);
  };
  made.open = [](std::uint32_t pad) -> void* {
    ++desk.opened;
    desk.inHand = pad;
    return &desk;
  };
  made.close = [](void*) { --desk.opened; };
  made.connected = [](void*) {
    for (const std::uint32_t pad : desk.pads) {
      if (pad == desk.inHand) {
        return true;
      }
    }
    return false;
  };
  made.name = [](void*) -> const char* { return desk.inHand == 7 ? "Pad seven" : nullptr; };
  made.axis = [](void*, int axis) { return desk.axes[static_cast<std::size_t>(axis)]; };
  made.button = [](void*, int button) { return button == desk.button; };
  return made;
}

} // namespace

int flightGamepadTests() {
  failures = 0;
  desk = Desk();
  {
    mitcad::Gamepad pad(library());
    CHECK(pad.ready() && desk.running == 1);
    CHECK(!pad.read().connected);
    // Plugged in during the flight.
    desk.pads = {7, 9};
    desk.axes = {32767, -32768, -16384, 0, 0, 0};
    mitcad::GamepadState state = pad.read();
    CHECK(state.connected && state.name == QStringLiteral("Pad seven"));
    CHECK(state.leftX == 1.0 && state.leftY == -1.0 && state.rightY == 0.0);
    CHECK(state.rightX < -0.49 && state.rightX > -0.51);
    CHECK(!state.start);
    desk.button = 6; // SDL_GAMEPAD_BUTTON_START
    CHECK(pad.read().start);
    desk.button = 0;
    CHECK(!pad.read().start);
    CHECK(desk.opened == 1); // kept, not opened again at each reading
    // Pulled out: the other one is taken, whose name is not known.
    desk.pads = {9};
    state = pad.read();
    CHECK(state.connected && state.name.isEmpty() && desk.inHand == 9);
    desk.pads.clear();
    CHECK(!pad.read().connected && desk.opened == 0);
    desk.pads = {7};
    CHECK(pad.read().connected);
  }
  CHECK(desk.opened == 0 && desk.running == 0 && desk.lists == 0);

  // SDL that does not start, and none at all.
  desk = Desk();
  desk.starts = false;
  desk.pads = {7};
  {
    mitcad::Gamepad pad(library());
    CHECK(!pad.ready() && !pad.read().connected);
  }
  CHECK(desk.running == 0);
  const QString absent = QDir::temp().filePath(QStringLiteral("mitcad-no-such-folder/libSDL3.so.0"));
  const mitcad::GamepadLibrary none = mitcad::GamepadLibrary::load(absent);
  CHECK(!none.loaded && !none.error.isEmpty());
  CHECK(mitcad::gamepadsLine(absent) == QStringLiteral("Gamepads: not readable: ") + none.error);
  mitcad::Gamepad pad(none);
  CHECK(!pad.ready() && !pad.read().connected);
  return failures;
}

MITCAD_UNIT_TEST(flightGamepadTests);
