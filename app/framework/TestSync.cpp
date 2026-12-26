// SPDX-License-Identifier: MIT
#include "framework/TestSync.hpp"

#include "framework/Diagnostics.hpp"
#include "framework/VisibleTextGuard.hpp"
#include "platform/WindowsTestSync.hpp"

#include <QApplication>
#include <QCoreApplication>
#include <QGuiApplication>
#include <QList>
#include <QPointer>
#include <QWidget>
#include <QWindow>
#include <QtLogging>

#include <algorithm>
#include <utility>

#ifdef Q_OS_LINUX
#include <xcb/xcb.h>

#include <cstdint>
#include <cstdlib>
#include <cstring>
#endif

namespace mitcad {
namespace {

// The sync answers this long after its key at the earliest, and waits for
// watched timers this long at the most (one that keeps restarting).
constexpr qint64 kSettleMs = 20;
constexpr qint64 kLongestMs = 5000;
constexpr int kPollMs = 10;

TestSync* g_sync = nullptr;

QList<QPointer<QTimer>>& watchedTimers() {
  static QList<QPointer<QTimer>> timers;
  return timers;
}

#ifdef Q_OS_LINUX
constexpr xcb_keysym_t kPauseKeysym = 0xff13; // XK_Pause

// The keycode the X server's keyboard mapping gives a keysym, 0 if none.
unsigned keycodeOf(xcb_connection_t* connection, xcb_keysym_t keysym) {
  const xcb_setup_t* setup = xcb_get_setup(connection);
  const int first = setup->min_keycode;
  const int count = setup->max_keycode - first + 1;
  xcb_get_keyboard_mapping_reply_t* reply = xcb_get_keyboard_mapping_reply(
      connection,
      xcb_get_keyboard_mapping(connection, static_cast<xcb_keycode_t>(first), static_cast<std::uint8_t>(count)),
      nullptr);
  if (reply == nullptr) {
    return 0;
  }
  const xcb_keysym_t* keysyms = xcb_get_keyboard_mapping_keysyms(reply);
  const int length = xcb_get_keyboard_mapping_keysyms_length(reply);
  const int perKeycode = std::max<int>(reply->keysyms_per_keycode, 1);
  unsigned keycode = 0;
  for (int i = 0; i < length; ++i) {
    if (keysyms[i] == keysym) {
      keycode = static_cast<unsigned>(first + i / perKeycode);
      break;
    }
  }
  std::free(reply);
  return keycode;
}
#endif

// The X server's time for the test driver's input (mitcad#4381).
TestInputTime* g_inputTime = nullptr;
constexpr qint64 kInputTimeWaitMs = 1000;

#ifdef Q_OS_LINUX
xcb_connection_t* x11Connection() {
  auto* x11 = qGuiApp != nullptr ? qGuiApp->nativeInterface<QNativeInterface::QX11Application>() : nullptr;
  return x11 != nullptr ? x11->connection() : nullptr;
}

// An application window whose property change Qt sees (its own native
// window, which outlives the event being handled): the active window, else
// a shown top-level window; 0 when there is none.
xcb_window_t timeWindow() {
  if (const QWidget* active = QApplication::activeWindow(); active != nullptr && active->internalWinId() != 0) {
    return static_cast<xcb_window_t>(active->internalWinId());
  }
  for (const QWidget* widget : QApplication::topLevelWidgets()) {
    const Qt::WindowType type = widget->windowType();
    if (widget->isVisible() && type != Qt::Popup && type != Qt::ToolTip && widget->internalWinId() != 0) {
      return static_cast<xcb_window_t>(widget->internalWinId());
    }
  }
  return 0;
}

// The focus diagnosis (MITCAD_LOG_X_FOCUS=1, mitcad#4381).
bool logXFocus() {
  static const bool on = qEnvironmentVariableIntValue("MITCAD_LOG_X_FOCUS") != 0;
  return on;
}

xcb_atom_t internAtom(xcb_connection_t* connection, const char* name) {
  xcb_intern_atom_reply_t* reply = xcb_intern_atom_reply(
      connection, xcb_intern_atom(connection, 0, static_cast<std::uint16_t>(std::strlen(name)), name), nullptr);
  if (reply == nullptr) {
    return XCB_ATOM_NONE;
  }
  const xcb_atom_t atom = reply->atom;
  std::free(reply);
  return atom;
}

// The newest X time among the events the application had (Qt keeps the
// newest it saw from about the same events), and XInput's opcode.
std::uint32_t g_appTime = 0;
std::uint8_t g_xinputOpcode = 0;

void noteTime(const xcb_generic_event_t* event) {
  std::uint32_t time = 0;
  switch (event->response_type & 0x7f) {
  case XCB_KEY_PRESS:
  case XCB_KEY_RELEASE:
  case XCB_BUTTON_PRESS:
  case XCB_BUTTON_RELEASE:
  case XCB_MOTION_NOTIFY:
  case XCB_ENTER_NOTIFY:
  case XCB_LEAVE_NOTIFY:
    time = reinterpret_cast<const xcb_key_press_event_t*>(event)->time;
    break;
  case XCB_PROPERTY_NOTIFY:
    time = reinterpret_cast<const xcb_property_notify_event_t*>(event)->time;
    break;
  case XCB_SELECTION_CLEAR:
    time = reinterpret_cast<const xcb_selection_clear_event_t*>(event)->time;
    break;
  case XCB_SELECTION_REQUEST:
    time = reinterpret_cast<const xcb_selection_request_event_t*>(event)->time;
    break;
  case XCB_SELECTION_NOTIFY:
    time = reinterpret_cast<const xcb_selection_notify_event_t*>(event)->time;
    break;
  case XCB_GE_GENERIC: {
    // XInput 2's device, crossing and focus events (2 to 10) have their
    // time after the device's id.
    const auto* generic = reinterpret_cast<const xcb_ge_generic_event_t*>(event);
    if (g_xinputOpcode != 0 && generic->extension == g_xinputOpcode && generic->event_type >= 2 &&
        generic->event_type <= 10) {
      std::memcpy(&time, reinterpret_cast<const char*>(event) + 12, sizeof(time));
    }
    break;
  }
  default:
    break;
  }
  if (time != 0 && (g_appTime == 0 || static_cast<std::int32_t>(time - g_appTime) > 0)) {
    g_appTime = time;
  }
}

// A connection of the diagnosis's own, with an unmapped window whose
// property changes give the server's time.
struct FocusProbe {
  xcb_connection_t* connection = nullptr;
  xcb_window_t window = 0;
  xcb_atom_t atom = XCB_ATOM_NONE;
};

FocusProbe& focusProbe() {
  static FocusProbe probe = [] {
    FocusProbe made;
    xcb_connection_t* connection = xcb_connect(nullptr, nullptr);
    if (connection == nullptr) {
      return made;
    }
    if (xcb_connection_has_error(connection) != 0) {
      xcb_disconnect(connection);
      return made;
    }
    const xcb_screen_t* screen = xcb_setup_roots_iterator(xcb_get_setup(connection)).data;
    made.connection = connection;
    made.window = xcb_generate_id(connection);
    const std::uint32_t mask = XCB_EVENT_MASK_PROPERTY_CHANGE;
    xcb_create_window(connection, XCB_COPY_FROM_PARENT, made.window, screen->root, 0, 0, 1, 1, 0,
                      XCB_WINDOW_CLASS_INPUT_ONLY, XCB_COPY_FROM_PARENT, XCB_CW_EVENT_MASK, &mask);
    made.atom = internAtom(connection, "_MITCAD_TEST_PROBE_TIME");
    xcb_flush(connection);
    return made;
  }();
  return probe;
}

std::uint32_t serverTime(const FocusProbe& probe) {
  if (probe.connection == nullptr || probe.atom == XCB_ATOM_NONE) {
    return 0;
  }
  xcb_change_property(probe.connection, XCB_PROP_MODE_APPEND, probe.window, probe.atom, XCB_ATOM_INTEGER, 32, 0,
                      nullptr);
  xcb_flush(probe.connection);
  std::uint32_t time = 0;
  while (xcb_generic_event_t* event = xcb_wait_for_event(probe.connection)) {
    const bool found = (event->response_type & 0x7f) == XCB_PROPERTY_NOTIFY &&
                       reinterpret_cast<const xcb_property_notify_event_t*>(event)->atom == probe.atom;
    if (found) {
      time = reinterpret_cast<const xcb_property_notify_event_t*>(event)->time;
    }
    std::free(event);
    if (found) {
      break;
    }
  }
  return time;
}

QString describeWidget(const QWidget* widget) {
  if (widget == nullptr) {
    return QStringLiteral("none");
  }
  const QString type = QString::fromLatin1(widget->metaObject()->className());
  return widget->objectName().isEmpty() ? type : QStringLiteral("%1 '%2'").arg(type, widget->objectName());
}

QString describeXWindow(std::uint32_t window) {
  if (window == XCB_NONE) {
    return QStringLiteral("none");
  }
  if (window == XCB_INPUT_FOCUS_POINTER_ROOT) {
    return QStringLiteral("pointer root");
  }
  const QList<QWidget*> widgets = QApplication::allWidgets();
  for (const QWidget* widget : widgets) {
    if (widget->internalWinId() == window) {
      return QStringLiteral("0x%1 %2").arg(window, 0, 16).arg(describeWidget(widget));
    }
  }
  return QStringLiteral("0x%1").arg(window, 0, 16);
}

QString serverFocus(const FocusProbe& probe) {
  if (probe.connection == nullptr) {
    return QStringLiteral("unknown");
  }
  xcb_get_input_focus_reply_t* reply =
      xcb_get_input_focus_reply(probe.connection, xcb_get_input_focus(probe.connection), nullptr);
  if (reply == nullptr) {
    return QStringLiteral("unknown");
  }
  const QString text = describeXWindow(reply->focus);
  std::free(reply);
  return text;
}

void logXEvent(const xcb_generic_event_t* event) {
  switch (event->response_type & 0x7f) {
  case XCB_FOCUS_IN:
  case XCB_FOCUS_OUT: {
    const auto* focus = reinterpret_cast<const xcb_focus_in_event_t*>(event);
    TestInputTime::logFocus(QStringLiteral("event: %1 %2, mode %3, detail %4")
                                .arg((event->response_type & 0x7f) == XCB_FOCUS_IN ? QStringLiteral("focus in")
                                                                                   : QStringLiteral("focus out"))
                                .arg(describeXWindow(focus->event))
                                .arg(focus->mode)
                                .arg(focus->detail));
    break;
  }
  case XCB_MAP_NOTIFY:
    qInfo().noquote() << QStringLiteral("X event: mapped %1")
                             .arg(describeXWindow(reinterpret_cast<const xcb_map_notify_event_t*>(event)->window));
    break;
  case XCB_UNMAP_NOTIFY:
    qInfo().noquote() << QStringLiteral("X event: unmapped %1")
                             .arg(describeXWindow(reinterpret_cast<const xcb_unmap_notify_event_t*>(event)->window));
    break;
  default:
    break;
  }
}
#endif

} // namespace

void TestSync::installIfRequested() {
  if (g_sync != nullptr || qEnvironmentVariableIntValue("MITCAD_TEST_SYNC") == 0) {
    return;
  }
#ifdef Q_OS_LINUX
  auto* x11 = qGuiApp->nativeInterface<QNativeInterface::QX11Application>();
  const unsigned keycode = x11 != nullptr ? keycodeOf(x11->connection(), kPauseKeysym) : 0;
  if (keycode == 0) {
    qWarning() << "MITCAD_TEST_SYNC: no X11 connection with a Pause key; no sync";
    return;
  }
  g_sync = new TestSync(keycode);
  QCoreApplication::instance()->installNativeEventFilter(g_sync);
#elif defined(Q_OS_WIN)
  // The Pause key posted to a window (tools/ui-windows-lib.ps1, Ui-Sync).
  g_sync = new TestSync(0);
  QCoreApplication::instance()->installNativeEventFilter(g_sync);
  qInfo().noquote() << QStringLiteral("Test sync on");
#else
  qWarning() << "MITCAD_TEST_SYNC works on X11 and Windows only; no sync";
#endif
}

void TestSync::watch(QTimer* timer) {
  // The in-process test driver's steps (TestDriver, MITCAD_TEST_INPUT) ask
  // `settling`; without it or the sync nothing is kept.
  static const bool driven = !qEnvironmentVariable("MITCAD_TEST_INPUT").isEmpty();
  if (g_sync == nullptr && !driven) {
    return;
  }
  QList<QPointer<QTimer>>& timers = watchedTimers();
  timers.removeIf([](const QPointer<QTimer>& watched) { return watched.isNull(); });
  timers.append(timer);
}

bool TestSync::settling() {
  const QList<QPointer<QTimer>>& timers = watchedTimers();
  return std::any_of(timers.cbegin(), timers.cend(),
                     [](const QPointer<QTimer>& timer) { return timer && timer->isActive(); });
}

TestSync::TestSync(unsigned keycode) : QObject(QCoreApplication::instance()), m_keycode(keycode) {
  m_poll.setInterval(kPollMs);
  connect(&m_poll, &QTimer::timeout, this, &TestSync::poll);
}

bool TestSync::nativeEventFilter(const QByteArray& eventType, void* message, qintptr* result) {
  Q_UNUSED(result);
#ifdef Q_OS_LINUX
  if (eventType != "xcb_generic_event_t") {
    return false;
  }
  const auto* event = static_cast<const xcb_generic_event_t*>(message);
  const int type = event->response_type & 0x7f; // without the "sent" bit
  if ((type != XCB_KEY_PRESS && type != XCB_KEY_RELEASE) ||
      static_cast<const xcb_key_press_event_t*>(message)->detail != m_keycode) {
    return false;
  }
  if (type == XCB_KEY_RELEASE) {
    request((event->response_type & 0x80) != 0);
  }
  return true; // the key goes no further
#elif defined(Q_OS_WIN)
  bool released = false;
  if (eventType != "windows_generic_MSG" || !win::isSyncKey(message, &released)) {
    return false;
  }
  if (released) {
    request();
  }
  return true; // the key goes no further
#else
  Q_UNUSED(eventType);
  Q_UNUSED(message);
  return false;
#endif
}

void TestSync::request(bool sent) {
  ++m_count;
  if (!m_since.isValid()) {
    m_since.start();
    m_sent = sent;
  }
  m_last.start();
  if (!m_poll.isActive()) {
    m_poll.start();
  }
}

void TestSync::poll() {
  const QList<QPointer<QTimer>>& timers = watchedTimers();
  const bool running = std::any_of(timers.cbegin(), timers.cend(),
                                   [](const QPointer<QTimer>& timer) { return timer && timer->isActive(); });
  if (m_last.elapsed() < kSettleMs || (running && m_since.elapsed() < kLongestMs)) {
    return;
  }
  // The texts a person sees now, checked for internal identifiers before
  // the step's sync is answered (mitcad#1741; nothing without the guard).
  if (m_answered < m_count) {
    QElapsedTimer texts;
    texts.start();
    VisibleTextGuard::check();
    if (timingLogged()) {
      // What the sync itself waited for (mitcad#6088). Not a "Timing ..."
      // line: tests that limit the application's steps read those.
      qDebug().noquote() << QStringLiteral("Sync waited: %1 ms from the key to its answer, %2 ms of them reading the "
                                           "visible texts%3")
                                .arg(m_since.elapsed())
                                .arg(texts.elapsed())
                                .arg(m_sent ? QStringLiteral("; the key sent straight to the window") : QString());
    }
  }
  while (m_answered < m_count) {
    qDebug().noquote() << QStringLiteral("Sync %1").arg(++m_answered);
  }
  m_since.invalidate();
  m_poll.stop();
}

void TestInputTime::install() {
#ifdef Q_OS_LINUX
  xcb_connection_t* connection = x11Connection();
  if (g_inputTime != nullptr || connection == nullptr) {
    return;
  }
  static const char name[] = "_MITCAD_TEST_INPUT_TIME";
  xcb_intern_atom_reply_t* reply = xcb_intern_atom_reply(
      connection, xcb_intern_atom(connection, 0, static_cast<std::uint16_t>(sizeof(name) - 1), name), nullptr);
  if (reply == nullptr) {
    return;
  }
  const xcb_atom_t atom = reply->atom;
  std::free(reply);
  if (atom == XCB_ATOM_NONE) {
    return;
  }
  g_inputTime = new TestInputTime(atom);
  QCoreApplication::instance()->installNativeEventFilter(g_inputTime);
  if (logXFocus()) {
    static const char xinput[] = "XInputExtension";
    xcb_query_extension_reply_t* extension = xcb_query_extension_reply(
        connection, xcb_query_extension(connection, static_cast<std::uint16_t>(sizeof(xinput) - 1), xinput), nullptr);
    if (extension != nullptr) {
      g_xinputOpcode = extension->present != 0 ? extension->major_opcode : 0;
      std::free(extension);
    }
    logFocus(QStringLiteral("the test driver's input time installed"));
  }
#endif
}

void TestInputTime::activated(QWidget* window) {
#ifdef Q_OS_LINUX
  if (g_inputTime == nullptr || window == nullptr) {
    return;
  }
  const QWidget* top = window->window();
  xcb_connection_t* connection = x11Connection();
  // A window not shown (not viewable) cannot take the keyboard.
  if (connection == nullptr || !top->isVisible() || top->isMinimized() || top->internalWinId() == 0) {
    return;
  }
  xcb_set_input_focus(connection, XCB_INPUT_FOCUS_PARENT, static_cast<xcb_window_t>(top->internalWinId()),
                      XCB_CURRENT_TIME);
  xcb_flush(connection);
  if (logXFocus()) {
    logFocus(QStringLiteral("asked for %1 at the server's time").arg(describeWidget(top)));
  }
#else
  Q_UNUSED(window);
#endif
}

bool TestInputTime::loggingFocus() {
#ifdef Q_OS_LINUX
  return logXFocus();
#else
  return false;
#endif
}

void TestInputTime::logFocus(const QString& where) {
#ifdef Q_OS_LINUX
  if (!logXFocus()) {
    return;
  }
  const FocusProbe& probe = focusProbe();
  const QString focus = serverFocus(probe);
  const std::uint32_t now = serverTime(probe);
  const QWindow* focusWindow = QGuiApplication::focusWindow();
  qInfo().noquote() << QStringLiteral("X focus %1: server's focus %2, server's time %3, application's X time %4 "
                                      "(%5 ms behind), Qt's active window %6, Qt's focus window %7, time asked %8")
                           .arg(where, focus)
                           .arg(now)
                           .arg(g_appTime)
                           .arg(static_cast<qint64>(now) - static_cast<qint64>(g_appTime))
                           .arg(describeWidget(QApplication::activeWindow()),
                                focusWindow != nullptr ? focusWindow->objectName() : QStringLiteral("none"),
                                g_inputTime != nullptr && g_inputTime->m_pending ? QStringLiteral("pending")
                                                                                 : QStringLiteral("no"));
#else
  Q_UNUSED(where);
#endif
}

bool TestInputTime::current() {
  if (g_inputTime == nullptr || !g_inputTime->m_pending) {
    return true;
  }
  if (g_inputTime->m_sent.elapsed() < kInputTimeWaitMs) {
    return false;
  }
  qWarning().noquote() << "TestDriver: note: the X server's time did not come back after a focus change";
  g_inputTime->m_pending = false;
  g_inputTime->m_again = false;
  return true;
}

TestInputTime::TestInputTime(std::uint32_t atom) : QObject(QCoreApplication::instance()), m_atom(atom) {}

bool TestInputTime::nativeEventFilter(const QByteArray& eventType, void* message, qintptr* result) {
  Q_UNUSED(result);
#ifdef Q_OS_LINUX
  if (eventType != "xcb_generic_event_t") {
    return false;
  }
  const auto* event = static_cast<const xcb_generic_event_t*>(message);
  const int type = event->response_type & 0x7f; // without the "sent" bit
  if (logXFocus()) {
    noteTime(event);
    logXEvent(event);
  }
  if (type == XCB_PROPERTY_NOTIFY) {
    // Qt takes the time from it once this filter lets it through.
    if (static_cast<const xcb_property_notify_event_t*>(message)->atom == m_atom && m_pending) {
      if (logXFocus()) {
        qInfo().noquote() << QStringLiteral("X focus: the asked time came back: %1")
                                 .arg(static_cast<const xcb_property_notify_event_t*>(message)->time);
      }
      m_pending = false;
      if (std::exchange(m_again, false)) {
        refresh();
      }
    }
  } else if (type == XCB_FOCUS_IN || type == XCB_FOCUS_OUT) {
    // A focus an application window has only because the pointer is over
    // it is no focus change of the server's.
    if (static_cast<const xcb_focus_in_event_t*>(message)->detail != XCB_NOTIFY_DETAIL_POINTER) {
      refresh();
    }
  }
#else
  Q_UNUSED(eventType);
  Q_UNUSED(message);
#endif
  return false;
}

void TestInputTime::refresh() {
#ifdef Q_OS_LINUX
  if (m_pending) {
    // The time on its way may be older than this change.
    m_again = true;
    return;
  }
  xcb_connection_t* connection = x11Connection();
  const xcb_window_t window = timeWindow();
  if (connection == nullptr || window == 0) {
    return;
  }
  // Appending nothing changes nothing but is notified with the time.
  xcb_change_property(connection, XCB_PROP_MODE_APPEND, window, static_cast<xcb_atom_t>(m_atom), XCB_ATOM_INTEGER, 32,
                      0, nullptr);
  xcb_flush(connection);
  m_pending = true;
  m_again = false;
  m_sent.start();
  if (logXFocus()) {
    qInfo().noquote() << QStringLiteral("X focus: time asked on %1").arg(describeXWindow(window));
  }
#endif
}

} // namespace mitcad
