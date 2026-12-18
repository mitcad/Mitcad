// SPDX-License-Identifier: MIT
#include "SpaceMouse3DxWare.hpp"

#include "../SpaceMouseDriverReports.hpp"

#include <array>
#include <cstddef>
#include <cstdint>
#include <cstring>

#include <QAbstractNativeEventFilter>
#include <QCoreApplication>
#include <QDebug>
#include <QDir>
#include <QGuiApplication>
#include <QTimer>
#include <QWindow>

#ifndef NOMINMAX
#define NOMINMAX
#endif
#include <windows.h>
#include <shlobj.h>

namespace mitcad {
namespace {

// Runtime interface of the installed 3DxWare SiApp device-event API.
// The driver writes the request and event storage. The event fields used
// below are the fixed-width fields shared by the 32- and 64-bit interfaces.
constexpr int kAnyDevice = -1;
constexpr int kReceiveMessages = 1;
constexpr int kEventAvailable = 5;
constexpr int kNotEvent = 7;
constexpr int kDriverStopped = 8;
constexpr int kDeviceClosed = 17;

// The test's stand-in for the runtime (MITCAD_TEST_3DXWARE=1, mitcad#2152):
// it loads as the installed runtime does and reports one device, "Test 3D
// mouse", so the backend asks for MitCad's window at the moment a real
// driver start does; it opens that device only for a window, and sends no
// events. The VM has no 3DxWare.
//
// The driver going away (mitcad#5138, cloud report 1974): the test's step
// space-mouse-test-driver (setSpaceMouseTestDriverState) stops the driver
// (SiGetEvent then gives 8), closes the device (17) or lets it go as a
// wireless receiver that sleeps (SiGetNumDevices 0), and brings it back.
// Each open gives a session of its own; one the driver dropped is lost. A
// call on a closed or lost session after the backend was told (SiClose on
// it above all, the likely crash of the report) is logged as a
// misuse, and so are SiTerminate and the runtime's unloading: the runtime
// stays loaded and initialized for the process, never terminated while the
// driver is stopped or between a session's close and its reopening.
namespace standin {
enum class Driver { Running, Stopped, DeviceClosed, DeviceGone };
enum class Session { Free, Open, Closed, Lost };

bool active = false;
Driver driver = Driver::Running;
HWND openedFor = nullptr;
// The sessions by their handles: each open takes the next one.
std::array<Session, 64> sessions{};
std::size_t nextSession = 0;

Session* sessionOf(void* handle) {
  for (Session& session : sessions) {
    if (static_cast<void*>(&session) == handle) {
      return &session;
    }
  }
  return nullptr;
}

void misuse(const char* call) {
  qWarning().noquote()
      << QStringLiteral("3D mouse: test 3DxWare runtime: %1 on a closed or lost session").arg(QLatin1String(call));
}

// A call that needs an open session.
bool usable(void* handle, const char* call) {
  const Session* session = sessionOf(handle);
  if (session == nullptr || *session != Session::Open) {
    misuse(call);
    return false;
  }
  return true;
}

int WINAPI initialize() {
  qInfo().noquote() << QStringLiteral("3D mouse: test 3DxWare runtime initialized");
  return 0;
}
void WINAPI terminate() { qInfo().noquote() << QStringLiteral("3D mouse: test 3DxWare runtime terminated"); }
// In place of FreeLibrary: the stand-in is no library.
void unload() { qInfo().noquote() << QStringLiteral("3D mouse: test 3DxWare runtime unloaded"); }
void WINAPI initWindow(void*, HWND window) { openedFor = window; }
void* WINAPI open(char*, int, void*, int, void*) {
  if (driver != Driver::Running) {
    qInfo().noquote() << QStringLiteral("3D mouse: test 3DxWare runtime has no device to open");
    return nullptr;
  }
  if (openedFor == nullptr) {
    qInfo().noquote() << QStringLiteral("3D mouse: test 3DxWare runtime got no window");
    return nullptr;
  }
  if (nextSession >= sessions.size()) {
    qWarning().noquote() << QStringLiteral("3D mouse: test 3DxWare runtime has no session left");
    return nullptr;
  }
  Session& session = sessions[nextSession++];
  session = Session::Open;
  qInfo().noquote()
      << QStringLiteral("3D mouse: test 3DxWare runtime opened its device (session %1)").arg(static_cast<qulonglong>(nextSession));
  return &session;
}
int WINAPI close(void* handle) {
  if (!usable(handle, "SiClose")) {
    return 1;
  }
  *sessionOf(handle) = Session::Closed;
  return 0;
}
void WINAPI initEvent(void*, UINT, WPARAM, LPARAM) {}
int WINAPI getEvent(void* handle, int, void*, void*) {
  const Session* session = sessionOf(handle);
  if (session != nullptr && *session == Session::Lost) {
    // How the backend learns of it, as from the driver.
    switch (driver) {
    case Driver::Stopped:
      return kDriverStopped;
    case Driver::DeviceClosed:
      return kDeviceClosed;
    case Driver::DeviceGone:
      return kNotEvent;
    case Driver::Running:
      break; // the backend should have forgotten it by now
    }
  }
  return usable(handle, "SiGetEvent") ? kNotEvent : kDriverStopped;
}
int WINAPI deviceCount() { return driver == Driver::Running ? 1 : 0; }
int WINAPI deviceName(void* handle, void* name) {
  if (!usable(handle, "SiGetDeviceName")) {
    return 1;
  }
  // The device name record's first field: its text (at most 512 bytes).
  static constexpr char kName[] = "Test 3D mouse";
  std::memcpy(name, kName, sizeof(kName));
  return 0;
}

// The driver's state as the test's step sets it.
bool setDriver(const QString& state) {
  Driver wanted = Driver::Running;
  if (state == QLatin1String("driver-stopped")) {
    wanted = Driver::Stopped;
  } else if (state == QLatin1String("device-closed")) {
    wanted = Driver::DeviceClosed;
  } else if (state == QLatin1String("device-gone")) {
    wanted = Driver::DeviceGone;
  } else if (state != QLatin1String("back")) {
    return false;
  }
  driver = wanted;
  qInfo().noquote() << QStringLiteral("3D mouse: test 3DxWare runtime: %1").arg(state);
  if (wanted == Driver::Running) {
    return true;
  }
  for (Session& session : sessions) {
    if (session == Session::Open) {
      session = Session::Lost;
    }
  }
  if (wanted != Driver::DeviceGone && openedFor != nullptr) {
    // The driver's last message to the window, where SiGetEvent tells it.
    static const UINT message = RegisterWindowMessageW(L"MitCadTest3DxWareMessage");
    PostMessageW(openedFor, message, 0, 0);
  }
  return true;
}

// The driver's axis filters as a current runtime has them (mitcad#5095):
// the test device's Dominant starts on, as a user's profile may have it.
int dominant = static_cast<int>(SiSyncFilterValue::On);
int WINAPI getFilter(void* handle, int filter, int* value) {
  if (value == nullptr || !usable(handle, "SiSyncGetFilter")) {
    return 1;
  }
  *value = filter == static_cast<int>(SiSyncFilter::Dominant) ? dominant : static_cast<int>(SiSyncFilterValue::On);
  return 0;
}
int WINAPI setFilter(void* handle, int filter, int value) {
  if (!usable(handle, "SiSyncSetFilter")) {
    return 1;
  }
  if (filter == static_cast<int>(SiSyncFilter::Dominant)) {
    dominant = value;
  }
  return 0;
}
} // namespace standin

HMODULE loadDriver() {
  if (const HMODULE module = LoadLibraryExW(L"siappdll.dll", nullptr, LOAD_LIBRARY_SEARCH_SYSTEM32)) {
    return module;
  }
  wchar_t directory[MAX_PATH]{};
  if (FAILED(SHGetFolderPathW(nullptr, CSIDL_PROGRAM_FILES, nullptr, SHGFP_TYPE_CURRENT, directory))) {
    return nullptr;
  }
  const QDir programs(QString::fromWCharArray(directory));
  for (const auto& subdirectory : {QStringLiteral("3DxWinCore64"), QStringLiteral("3DxWinCore")}) {
    const auto file = QDir::toNativeSeparators(
        programs.filePath(QStringLiteral("3Dconnexion/3DxWare/%1/siappdll.dll").arg(subdirectory))).toStdWString();
    if (const HMODULE module = LoadLibraryExW(
            file.c_str(), nullptr, LOAD_LIBRARY_SEARCH_DLL_LOAD_DIR | LOAD_LIBRARY_SEARCH_SYSTEM32)) {
      return module;
    }
  }
  return nullptr;
}

// The installed runtime, one for the process (mitcad#5138, cloud report
// 1974): loaded and initialized once and kept until the application ends.
// It went with the last session before, so a session that ended (the
// driver stopped, the device closed, the active design's window changed)
// ran SiTerminate and FreeLibrary, and a reopening loaded and initialized
// it again; the report crashed in the runtime from such a queued call while
// MitCad was idle. SiInitialize that failed (no driver yet) is tried again
// at the next start, on the same loaded library.
class SiRuntime {
public:
  static std::shared_ptr<SiRuntime> acquire();

  ~SiRuntime() {
    if (m_initialized && terminate) {
      terminate();
    }
    if (m_module) {
      FreeLibrary(m_module);
    } else if (m_standIn) {
      standin::unload();
    }
  }

  void (WINAPI* initWindow)(void*, HWND) = nullptr;
  void* (WINAPI* open)(char*, int, void*, int, void*) = nullptr;
  int (WINAPI* close)(void*) = nullptr;
  void (WINAPI* initEvent)(void*, UINT, WPARAM, LPARAM) = nullptr;
  int (WINAPI* getEvent)(void*, int, void*, void*) = nullptr;
  int (WINAPI* deviceCount)() = nullptr;
  int (WINAPI* deviceName)(void*, void*) = nullptr;
  // The driver's own axis filters (mitcad#5095); null in a runtime
  // without them.
  int (WINAPI* getFilter)(void*, int, int*) = nullptr;
  int (WINAPI* setFilter)(void*, int, int) = nullptr;

private:
  template <class Function> Function resolve(const char* name) const {
    const FARPROC address = GetProcAddress(m_module, name);
    Function function = nullptr;
    static_assert(sizeof(function) == sizeof(address));
    std::memcpy(&function, &address, sizeof(function));
    return function;
  }

  bool load();
  bool loadStandIn();
  bool initialize();

  HMODULE m_module = nullptr;
  int (WINAPI* m_initialize)() = nullptr;
  void (WINAPI* terminate)() = nullptr;
  bool m_standIn = false;
  bool m_complete = false; // every function a session needs is there
  bool m_initialized = false;
};

// The process's runtime; never destroyed with the statics (the library
// is not unloaded after main), released as the application ends.
std::shared_ptr<SiRuntime>& processRuntime() {
  static auto* runtime = new std::shared_ptr<SiRuntime>();
  return *runtime;
}

// From QCoreApplication's destructor (qAddPostRoutine): an open session
// keeps the runtime until it closes.
void releaseProcessRuntime() {
  processRuntime().reset();
}

bool SiRuntime::loadStandIn() {
  qInfo().noquote() << QStringLiteral("3D mouse: test 3DxWare runtime (MITCAD_TEST_3DXWARE) reports one device");
  standin::active = true;
  m_standIn = true;
  m_initialize = &standin::initialize;
  terminate = &standin::terminate;
  initWindow = &standin::initWindow;
  open = &standin::open;
  close = &standin::close;
  initEvent = &standin::initEvent;
  getEvent = &standin::getEvent;
  deviceCount = &standin::deviceCount;
  deviceName = &standin::deviceName;
  getFilter = &standin::getFilter;
  setFilter = &standin::setFilter;
  m_complete = true;
  return true;
}

bool SiRuntime::load() {
  if (qEnvironmentVariableIntValue("MITCAD_TEST_3DXWARE") == 1) {
    return loadStandIn();
  }
  m_module = loadDriver();
  if (!m_module) {
    return false;
  }
  m_initialize = resolve<decltype(m_initialize)>("SiInitialize");
  terminate = resolve<decltype(terminate)>("SiTerminate");
  initWindow = resolve<decltype(initWindow)>("SiOpenWinInit");
  open = resolve<decltype(open)>("SiOpen");
  close = resolve<decltype(close)>("SiClose");
  initEvent = resolve<decltype(initEvent)>("SiGetEventWinInit");
  getEvent = resolve<decltype(getEvent)>("SiGetEvent");
  deviceCount = resolve<decltype(deviceCount)>("SiGetNumDevices");
  deviceName = resolve<decltype(deviceName)>("SiGetDeviceName");
  getFilter = resolve<decltype(getFilter)>("SiSyncGetFilter");
  setFilter = resolve<decltype(setFilter)>("SiSyncSetFilter");
  m_complete = m_initialize && terminate && initWindow && open && close && initEvent && getEvent && deviceCount;
  return true;
}

bool SiRuntime::initialize() {
  if (!m_initialized && m_complete) {
    m_initialized = m_initialize() == 0;
  }
  return m_initialized;
}

std::shared_ptr<SiRuntime> SiRuntime::acquire() {
  std::shared_ptr<SiRuntime>& runtime = processRuntime();
  if (!runtime) {
    auto loaded = std::make_shared<SiRuntime>();
    if (!loaded->load()) {
      return {}; // no library: looked for again at the next start
    }
    runtime = std::move(loaded);
    qAddPostRoutine(&releaseProcessRuntime);
  }
  if (!runtime->initialize()) {
    return {};
  }
  return runtime;
}

class WindowsDriverBackend final : public SpaceMouseBackend, private QAbstractNativeEventFilter {
public:
  ~WindowsDriverBackend() override {
    if (m_filtering) {
      if (auto* app = QCoreApplication::instance()) {
        app->removeNativeEventFilter(this);
      }
    }
    // A session the driver still has (mitcad#5138): one it dropped was
    // forgotten in deviceLost(), and a driver with no device left (stopped
    // with no word yet, or its device asleep) may have dropped it too.
    if (m_device && m_runtime->deviceCount() > 0) {
      m_runtime->close(m_device);
    }
  }

  QString name() const override { return QStringLiteral("3DxWare"); }

  bool start(QString& device) override {
    m_runtime = SiRuntime::acquire();
    if (!m_runtime || m_runtime->deviceCount() <= 0 || !nativeWindow) {
      return false;
    }
    // An existing window only (mitcad#2152): none before the design is
    // shown in its frame; the Windows backend tries again then.
    m_window = reinterpret_cast<HWND>(nativeWindow());
    if (!m_window) {
      qInfo().noquote() << QStringLiteral("3D mouse: 3DxWare has a device, MitCad's window is not shown yet");
      return false;
    }
    alignas(std::max_align_t) std::array<std::byte, 1024> request{};
    m_runtime->initWindow(request.data(), m_window);
    char appName[] = "MitCad";
    m_device = m_runtime->open(appName, kAnyDevice, nullptr, kReceiveMessages, request.data());
    if (!m_device) {
      return false;
    }

    std::array<char, 512> product{};
    if (m_runtime->deviceName && m_runtime->deviceName(m_device, product.data()) == 0) {
      product.back() = '\0';
      m_label = QString::fromLocal8Bit(product.data()).trimmed();
    }
    if (m_label.isEmpty()) {
      m_label = QCoreApplication::translate("SpaceMouseBackend", "3D mouse");
    }
    m_label = QCoreApplication::translate("SpaceMouseBackend", "%1 via 3DxWare").arg(m_label);
    device = m_label;
    askForEveryAxis();
    QCoreApplication::instance()->installNativeEventFilter(this);
    m_filtering = true;
    QObject::connect(qGuiApp, &QGuiApplication::focusWindowChanged, &m_health, [this] { stopMotion(); });
    QObject::connect(qGuiApp, &QGuiApplication::applicationStateChanged, &m_health, [this] { stopMotion(); });
    QObject::connect(&m_health, &QTimer::timeout, &m_health, [this] { checkDevice(); });
    m_health.start(2500);
    return true;
  }

private:
  // The driver's own Dominant off for MitCad (mitcad#5095): with it on the
  // driver sends only the axis moved most, and the 3D Mouse tab's Dominant
  // axis only and Ignore weaker axes had no say. The log tells what the
  // driver had; a runtime without the call, or one that refuses it, leaves
  // the tab's hint to turn it off in the driver's settings.
  void askForEveryAxis() {
    bool done = m_runtime->setFilter != nullptr;
    for (const SiSyncFilterSetting& setting : spaceMouseSiAppFilters()) {
      const int filter = static_cast<int>(setting.filter);
      int before = -1;
      if (m_runtime->getFilter != nullptr && m_runtime->getFilter(m_device, filter, &before) != 0) {
        before = -1;
      }
      const int value = static_cast<int>(setting.value);
      if (m_runtime->setFilter == nullptr || m_runtime->setFilter(m_device, filter, value) != 0) {
        done = false;
        continue;
      }
      if (setting.filter == SiSyncFilter::Dominant && before == static_cast<int>(SiSyncFilterValue::On)) {
        qInfo().noquote() << QStringLiteral("3D mouse: 3DxWare's Dominant was on for MitCad; turned off, MitCad's "
                                            "own Dominant axis only decides");
      }
    }
    spaceMouseDriverDominantKept() = !done;
    if (!done) {
      qWarning().noquote() << QStringLiteral("3D mouse: 3DxWare's Dominant could not be turned off for MitCad");
    }
  }

  void stopMotion() {
    if (m_moving && motion) {
      motion({});
    }
    m_moving = false;
  }

  void checkDevice() {
    if (m_runtime->deviceCount() <= 0) {
      deviceLost();
    }
  }

  // The driver stopped, the device closed or none is left (mitcad#5138,
  // cloud report 1974): the session is the driver's no more, and SiClose on
  // its handle may run into the runtime's freed state. It is forgotten; the
  // Windows backend falls back to Raw Input and opens a new one when the
  // driver is back.
  void deviceLost() {
    if (!m_connected) {
      return;
    }
    m_health.stop();
    m_connected = false;
    m_device = nullptr;
    stopMotion();
    if (connection) {
      connection(false, m_label);
    }
  }

  void reportButtons(std::uint32_t current, bool active) {
    const auto previous = m_buttons;
    m_buttons = current;
    if (active && button) {
      spaceMouseButtonChanges(previous, current, button);
    }
  }

  bool nativeEventFilter(const QByteArray& eventType, void* message, qintptr* result) override {
    if (!m_connected || (eventType != "windows_generic_MSG" && eventType != "windows_dispatcher_MSG")) {
      return false;
    }
    const auto* event = static_cast<const MSG*>(message);
    if (event->hwnd != m_window) {
      return false;
    }
    alignas(std::max_align_t) std::array<std::byte, 64> request{};
    alignas(std::max_align_t) std::array<std::byte, 8192> data{};
    m_runtime->initEvent(request.data(), event->message, event->wParam, event->lParam);
    const int status = m_runtime->getEvent(m_device, 0, request.data(), data.data());
    if (status == kDriverStopped || status == kDeviceClosed) {
      deviceLost();
    }
    if (status != kEventAvailable) {
      return false;
    }

    const bool active = QGuiApplication::applicationState() == Qt::ApplicationActive &&
                        (!acceptsInput || acceptsInput());
    const auto decoded = parseSiAppDeviceEvent(data.data(), data.size());
    using Kind = SiAppDeviceEvent::Kind;
    switch (decoded.kind) {
    case Kind::Motion:
      if (active && motion) {
        const auto mapped = spaceMouseFromSpnav(decoded.axes);
        m_moving = mapped != SpaceMouseAxes{};
        motion(mapped);
      }
      break;
    case Kind::Rest:
      stopMotion();
      break;
    case Kind::Buttons:
      reportButtons(decoded.buttons, active);
      break;
    case Kind::ButtonDown:
    case Kind::ButtonUp: {
      const std::uint32_t bit = std::uint32_t{1} << decoded.button;
      reportButtons(decoded.kind == Kind::ButtonDown ? m_buttons | bit : m_buttons & ~bit, active);
      break;
    }
    case Kind::DeviceChange:
      checkDevice();
      break;
    case Kind::Other:
      return false;
    }
    if (result) {
      *result = 0;
    }
    return true;
  }

  std::shared_ptr<SiRuntime> m_runtime;
  HWND m_window = nullptr;
  void* m_device = nullptr;
  QTimer m_health;
  QString m_label;
  std::uint32_t m_buttons = 0;
  bool m_moving = false;
  bool m_connected = true;
  bool m_filtering = false; // the native event filter installed
};

} // namespace

std::unique_ptr<SpaceMouseBackend> createWindows3DxWareBackend() {
  return std::make_unique<WindowsDriverBackend>();
}

bool setSpaceMouseTestDriverState(const QString& state) {
  return standin::active && standin::setDriver(state);
}

} // namespace mitcad
