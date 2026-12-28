// SPDX-License-Identifier: MIT
// A gamepad through an SDL 3 loaded at run time (Gamepad.hpp).
#include "Gamepad.hpp"

#include <algorithm>

#include <QCoreApplication>
#include <QLibrary>

namespace mitcad {
namespace {

// SDL 3's values (SDL_init.h, SDL_gamepad.h).
constexpr std::uint32_t kInitGamepad = 0x00002000U; // brings the joysticks and events along
constexpr int kAxisLeftX = 0;
constexpr int kAxisLeftY = 1;
constexpr int kAxisRightX = 2;
constexpr int kAxisRightY = 3;
constexpr int kButtonStart = 6;
constexpr std::uint32_t kLastEvent = 0xFFFFU;

template <typename Function>
void resolve(QLibrary& library, const char* name, Function& function, QString& missing) {
  function = reinterpret_cast<Function>(library.resolve(name));
  if (function == nullptr && missing.isEmpty()) {
    missing = QString::fromLatin1(name);
  }
}

} // namespace

GamepadLibrary GamepadLibrary::load(const QString& library) {
  GamepadLibrary made;
  // QLibrary does not unload in its destructor.
  QLibrary loader(library);
  if (!loader.load()) {
    made.error = loader.errorString();
    return made;
  }
  QString missing;
  resolve(loader, "SDL_SetHint", made.setHint, missing);
  resolve(loader, "SDL_SetMainReady", made.setMainReady, missing);
  resolve(loader, "SDL_InitSubSystem", made.start, missing);
  resolve(loader, "SDL_QuitSubSystem", made.stop, missing);
  resolve(loader, "SDL_UpdateGamepads", made.update, missing);
  resolve(loader, "SDL_FlushEvents", made.dropEvents, missing);
  resolve(loader, "SDL_GetGamepads", made.list, missing);
  resolve(loader, "SDL_free", made.release, missing);
  resolve(loader, "SDL_OpenGamepad", made.open, missing);
  resolve(loader, "SDL_CloseGamepad", made.close, missing);
  resolve(loader, "SDL_GamepadConnected", made.connected, missing);
  resolve(loader, "SDL_GetGamepadName", made.name, missing);
  resolve(loader, "SDL_GetGamepadAxis", made.axis, missing);
  resolve(loader, "SDL_GetGamepadButton", made.button, missing);
  if (!missing.isEmpty()) {
    made.error = QStringLiteral("it has no %1").arg(missing);
    return made;
  }
  made.loaded = true;
  return made;
}

QString gamepadLibraryName() {
  const QString given = qEnvironmentVariable("MITCAD_TEST_GAMEPAD_LIBRARY");
  if (!given.isEmpty()) {
    return given;
  }
#if defined(Q_OS_WIN)
  return QCoreApplication::applicationDirPath() + QStringLiteral("/SDL3.dll");
#elif defined(Q_OS_MACOS)
  return QCoreApplication::applicationDirPath() + QStringLiteral("/../Frameworks/libSDL3.0.dylib");
#else
  return QStringLiteral("libSDL3.so.0");
#endif
}

QString gamepadsLine(const QString& library) {
  const GamepadLibrary found = GamepadLibrary::load(library);
  return found.loaded ? QStringLiteral("Gamepads: readable")
                      : QStringLiteral("Gamepads: not readable: %1").arg(found.error);
}

Gamepad::Gamepad(const GamepadLibrary& library) : m_library(library) {
  if (!m_library.loaded) {
    return;
  }
  // The application's own handling of signals stays, and SDL has no window
  // whose focus it could ask for.
  m_library.setHint("SDL_NO_SIGNAL_HANDLERS", "1");
  m_library.setHint("SDL_JOYSTICK_ALLOW_BACKGROUND_EVENTS", "1");
  m_library.setMainReady(); // the main function is not SDL's
  m_ready = m_library.start(kInitGamepad);
}

Gamepad::~Gamepad() {
  if (m_pad != nullptr) {
    m_library.close(m_pad);
  }
  if (m_ready) {
    m_library.stop(kInitGamepad);
  }
}

GamepadState Gamepad::read() {
  GamepadState state;
  if (!m_ready) {
    return state;
  }
  m_library.update();
  // Nobody takes SDL's events: what they tell is read below.
  m_library.dropEvents(0, kLastEvent);
  if (m_pad != nullptr && !m_library.connected(m_pad)) {
    m_library.close(m_pad);
    m_pad = nullptr;
  }
  if (m_pad == nullptr) {
    int count = 0;
    std::uint32_t* pads = m_library.list(&count);
    if (pads != nullptr) {
      if (count > 0) {
        m_pad = m_library.open(pads[0]);
      }
      m_library.release(pads);
    }
  }
  if (m_pad == nullptr) {
    return state;
  }
  const auto axis = [this](int which) {
    return std::clamp(static_cast<double>(m_library.axis(m_pad, which)) / 32767.0, -1.0, 1.0);
  };
  const char* name = m_library.name(m_pad);
  state.connected = true;
  state.name = name != nullptr ? QString::fromUtf8(name) : QString();
  state.leftX = axis(kAxisLeftX);
  state.leftY = axis(kAxisLeftY);
  state.rightX = axis(kAxisRightX);
  state.rightY = axis(kAxisRightY);
  state.start = m_library.button(m_pad, kButtonStart);
  return state;
}

} // namespace mitcad
