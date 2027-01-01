// SPDX-License-Identifier: MIT
#include "TestDriver.hpp"
#include "Diagnostics.hpp"
#include "PickSearchNotes.hpp"
#include "StepTimings.hpp"
#include "TestDriverSupport.hpp"

#include <algorithm>
#include <array>
#include <cmath>
#include <cstdlib>
#include <limits>
#include <memory>
#include <unordered_set>
#include <utility>
#include <vector>

#include <BRep_Tool.hxx>
#include <NCollection_IndexedMap.hxx>
#include <Poly_Polygon3D.hxx>
#include <TopExp.hxx>
#include <TopExp_Explorer.hxx>
#include <TopLoc_Location.hxx>
#include <TopTools_ShapeMapHasher.hxx>
#include <TopoDS.hxx>
#include <TopoDS_TShape.hxx>

#include <QAbstractButton>
#include <QAbstractItemView>
#include <QAction>
#include <QAbstractScrollArea>
#include <QApplication>
#include <QBuffer>
#include <QCheckBox>
#include <QClipboard>
#include <QColor>
#include <QComboBox>
#include <QContextMenuEvent>
#include <QDateTime>
#include <QDir>
#include <QDockWidget>
#include <QEnterEvent>
#include <QEvent>
#include <QFile>
#include <QFileOpenEvent>
#include <QFileInfo>
#include <QFormLayout>
#include <QHash>
#include <QHeaderView>
#include <QIcon>
#include <QImage>
#include <QJsonDocument>
#include <QKeyEvent>
#include <QKeySequence>
#include <QLabel>
#include <QLayout>
#include <QLineEdit>
#include <QPlainTextEdit>
#include <QMenu>
#include <QMenuBar>
#include <QMessageBox>
#include <QMouseEvent>
#include <QNativeGestureEvent>
#include <QOpenGLWidget>
#include <QPainter>
#include <QPixmap>
#include <QPointingDevice>
#include <QRadioButton>
#include <QRegion>
#include <QRegularExpression>
#include <QScreen>
#include <QListWidget>
#include <QScrollArea>
#include <QScrollBar>
#include <QSet>
#include <QSettings>
#include <QShortcut>
#include <QShortcutEvent>
#include <QStyle>
#include <QStyleHints>
#include <QStyleOptionButton>
#include <QTableWidget>
#include <QThread>
#include <QTimer>
#include <QToolBar>
#include <QToolButton>
#include <QToolTip>
#include <QTreeWidget>
#include <QTreeWidgetItemIterator>
#include <QUrl>
#include <QTextDocument>
#include <QWheelEvent>
#include <QWidget>
#include <QWindow>
#include <QtGlobal>
#include <QtLogging>

#if defined(Q_OS_MACOS)
#include <mach/mach.h>
#elif defined(Q_OS_LINUX)
#include <unistd.h>
#endif
#if !defined(Q_OS_WIN)
#include <time.h>
#endif

#include "../platform/MacChrome.hpp"
#include "../platform/MacTestApplication.hpp"
#include "../platform/NativeTestInput.hpp"
#include "../platform/KeyboardLayoutInput.hpp"
#include "../OcctViewer.hpp"
#include "../DocumentFrame.hpp"
#include "../MainWindow.hpp"
#include "../WindowManager.hpp"
#include "../update/UpdateController.hpp"
#include "../view/SpaceMouseController.hpp"
#include "../view/ViewController.hpp"
#include "../view/ViewEdges.hpp"
#include "../view/ViewPanes.hpp"
#include "../sketch/SketchController.hpp"
#include "../sketch/SketchOverlay.hpp"
#include "../sketch/SketchTool.hpp"
#include "../browser/BrowserPanel.hpp"
#include "../browser/TimelineWidget.hpp"
#include "GlassCard.hpp"
#include "Ribbon.hpp"
#include "ResultRows.hpp"
#include "TestSync.hpp"
#include "BusyTurns.hpp"
#include "HangWatchdog.hpp"
#include "SessionLog.hpp"
#include "ShortcutShown.hpp"
#include "Dialogs.hpp"
#include "DisplayMeshes.hpp"
#include "Icons.hpp"
#include "ComputeProgress.hpp"
#include "Theme.hpp"
#include "TreeItemDelegate.hpp"
#include "DesignTags.hpp"
#include "WindowStyle.hpp"
#include "KeyPosition.hpp"
#include "mitcad/geometry/geometry.hpp"
#include "mitcad/io/mesh.hpp"

#if defined(Q_OS_WIN)
// The process's committed memory for the footprint checks (mitcad#4110):
// GetProcessMemoryInfo from kernel32 (K32GetProcessMemoryInfo), without
// linking psapi. After every other header, so that none of them meets
// windows.h's macros.
#ifndef NOMINMAX
#define NOMINMAX
#endif
#ifndef WIN32_LEAN_AND_MEAN
#define WIN32_LEAN_AND_MEAN
#endif
#ifndef PSAPI_VERSION
#define PSAPI_VERSION 2
#endif
#include <windows.h>
#include <psapi.h>
#endif

namespace mitcad {

using namespace testdriver;

namespace {

std::atomic<TestDriver*> g_driver{nullptr};
QtMessageHandler g_previousHandler = nullptr;

// Records the line and passes it on, so that stderr shows what it did without
// the driver.
void handleMessage(QtMsgType type, const QMessageLogContext& context, const QString& message) {
  if (TestDriver* driver = g_driver.load()) {
    driver->record(message);
  }
  if (g_previousHandler != nullptr) {
    g_previousHandler(type, context, message);
  }
}

// A '$' that was escaped in the script (so that no ${...} is made of it).
const QChar kLiteralDollar(0xE000);

constexpr qint64 kBusyLimitMs = 60000;
constexpr qint64 kBlockedLimitMs = 60000;
constexpr qint64 kNoMainLimitMs = 60000;
constexpr int kDragSteps = 8;
// A step that took longer is logged as a slow step (mitcad#5740).
constexpr qint64 kSlowStepMs = 1000;

const TestDriver::StepSpec kSpecs[] = {
    {"key", 1, -1, TestDriver::kInputOfTarget},
    {"key-now", 1, -1, TestDriver::kPlain},
    {"key-down", 1, 1, TestDriver::kInputOfTarget},
    {"key-up", 1, 1, TestDriver::kInputOfTarget},
    {"key-chord", 2, 5, TestDriver::kInputOfTarget},
    {"key-russian", 1, -1, TestDriver::kInputOfTarget},
    {"key-layout", 2, -1, TestDriver::kInputOfTarget},
    {"qt-type-now", 2, -1, TestDriver::kPlain},
    {"qt-choice", 2, 2, TestDriver::kInputOfTarget},
    {"type", 1, -1, TestDriver::kInputOfTarget},
    {"click", 2, 4, TestDriver::kInputOfMain},
    {"dblclick", 2, 4, TestDriver::kInputOfMain},
    {"click-now", 2, 4, TestDriver::kPlain},
    {"drag", 4, 6, TestDriver::kInputOfMain},
    {"wheel", 3, 4, TestDriver::kInputOfMain},
    {"click-logged", 1, 3, TestDriver::kInputOfMain},
    {"dblclick-logged", 1, 2, TestDriver::kInputOfMain},
    {"dialog-click-logged", 1, 3, TestDriver::kInputOfTarget},
    {"dialog-dblclick-logged", 1, 1, TestDriver::kInputOfTarget},
    // A drag in a dialog (mitcad#2011): the logged place and two offsets.
    {"dialog-drag-logged", 5, 5, TestDriver::kInputOfTarget},
    // A drag in a dialog from one logged place to another, dy pixels
    // below it (mitcad#4501: Parameters table rows onto other rows).
    {"dialog-drag-between", 2, 3, TestDriver::kInputOfTarget},
    {"click-pick", 1, 2, TestDriver::kInputOfMain},
    // A double-click on a pick place (mitcad#4143).
    {"dblclick-pick", 1, 2, TestDriver::kInputOfMain},
    {"drag-logged", 2, 4, TestDriver::kInputOfMain},
    {"drag-from", 3, 3, TestDriver::kInputOfMain},
    {"type-in", 2, 2, TestDriver::kInputOfMain},
    {"command", 1, 1, TestDriver::kInputOfMain},
    // At once, also while the model computes (mitcad#4673).
    {"command-now", 1, 1, TestDriver::kPlain},
    // Several in one action, before any timer of the first (mitcad#8197).
    {"commands-now", 2, -1, TestDriver::kInputOfMain},
    {"open-file", 1, 1, TestDriver::kInputOfMain},
    {"open-file-now", 1, 1, TestDriver::kPlain},
    // The system's own request (mitcad#6763).
    {"system-open", 1, 2, TestDriver::kPlain},
    {"file-dialog", 2, 4, TestDriver::kInputOfMain},
    {"menu", 1, 1, TestDriver::kInputOfMain},
    {"menu-now", 1, 1, TestDriver::kPlain},
    {"popup", 1, 1, TestDriver::kInputOfTarget},
    // A command's row of the open menu made the active one and its row
    // menu opened by the Menu key's Shift+F10 (the ribbon's group menus,
    // mitcad#1001, mitcad#1951): `row-menu <command id>`, whichever row the
    // pointer left over the menu had made active.
    {"row-menu", 1, 1, TestDriver::kInputOfTarget},
    {"button", 1, 2, TestDriver::kInputOfTarget},
    {"native-key-now", 1, -1, TestDriver::kPlain},
    {"native-key-event", 1, -1, TestDriver::kInputOfTarget},
    {"focus-dialog", 1, 2, TestDriver::kPlain},
    {"focus-main", 0, 0, TestDriver::kPlain},
    {"workspace", 1, 1, TestDriver::kIdle},
    {"show-workspace", 1, 1, TestDriver::kInputOfMain},
    {"leave-start-page", 0, 0, TestDriver::kInputOfMain},
    {"mark", 0, 0, TestDriver::kPlain},
    {"wait-log", 1, 2, TestDriver::kPlain},
    {"expect-log", 1, 2, TestDriver::kPlain},
    {"expect-no-log", 1, 1, TestDriver::kIdle},
    {"expect-no-log-now", 1, 1, TestDriver::kPlain},
    {"expect-ever", 1, 2, TestDriver::kPlain},
    {"expect-never", 1, 1, TestDriver::kIdle},
    {"capture", 2, 3, TestDriver::kPlain},
    {"set", 2, 2, TestDriver::kPlain},
    {"tab-focus-value", 3, 3, TestDriver::kPlain},
    {"expect-near", 2, 4, TestDriver::kPlain},
    {"expect-less", 2, 2, TestDriver::kPlain},
    // The process's memory footprint (mitcad#2452, mitcad#2485): `capture-
    // footprint <name>` stores it in MB and logs it; `expect-footprint-within
    // <name> <MB>` fails when it grew more than that since the capture.
    {"capture-footprint", 1, 1, TestDriver::kPlain},
    {"expect-footprint-within", 2, 2, TestDriver::kPlain},
    // MitCad at rest without the driver (mitcad#5745): `rest <ms>` stops
    // the driver's own ticks for that long; `log-process-time <name>` logs
    // the processor time of the process and of its main thread since the
    // last such step.
    {"rest", 1, 1, TestDriver::kPlain},
    {"log-process-time", 1, 1, TestDriver::kPlain},
    {"wait-idle", 0, 1, TestDriver::kPlain},
    {"background-job", 1, 1, TestDriver::kPlain},
    {"sleep", 1, 1, TestDriver::kPlain},
    {"screenshot", 1, 1, TestDriver::kIdle},
    // While the model computes (mitcad#7292: a check under way).
    {"screenshot-now", 1, 1, TestDriver::kPlain},
    {"screenshot-view", 1, 1, TestDriver::kIdle},
    {"screenshot-screen", 1, 1, TestDriver::kIdle},
    {"screenshot-dialog", 1, 1, TestDriver::kIdle},
    {"screenshot-widget", 2, 2, TestDriver::kIdle},
    {"screenshot-popup", 1, 1, TestDriver::kPlain},
    // The tooltip on show (mitcad#5945).
    {"screenshot-tooltip", 1, 1, TestDriver::kPlain},
    {"quit", 0, 1, TestDriver::kPlain},
    {"kill", 0, 0, TestDriver::kPlain},
    {"stay", 0, 0, TestDriver::kPlain},
    // The wheel over a logged place, a panel's value field (mitcad#1254).
    {"wheel-logged", 2, 3, TestDriver::kInputOfMain},
    // The wheel over a logged place without the model-idle gate: a panel's
    // value field while its preview computes (mitcad#1407).
    {"wheel-logged-now", 2, 3, TestDriver::kPlain},
    // An entry of the open popup menu without the model-idle gate: chosen
    // while a job computes the model (mitcad#2500, hold-model-job).
    {"popup-now", 1, 1, TestDriver::kPlain},
    // A visible button clicked without the model-idle gate: a panel's
    // Cancel while its preview computes (mitcad#3813).
    {"button-now", 1, 2, TestDriver::kPlain},
    // A choice made without the model-idle gate: Shell Type switched while
    // the preview of the other type computes (mitcad#7287).
    {"qt-choice-now", 2, 2, TestDriver::kPlain},
};

// Splits a script line into words, as a shell does (see TestDriver.hpp).
bool tokenize(const QString& text, QStringList& words, QString& error) {
  QString current;
  bool inWord = false;
  const auto literal = [](QChar c) { return c == QLatin1Char('$') ? kLiteralDollar : c; };
  for (int i = 0; i < text.size(); ++i) {
    const QChar c = text.at(i);
    if (c == QLatin1Char('\'')) {
      const int end = text.indexOf(QLatin1Char('\''), i + 1);
      if (end < 0) {
        error = QStringLiteral("a ' is not closed");
        return false;
      }
      current += text.mid(i + 1, end - i - 1);
      inWord = true;
      i = end;
    } else if (c == QLatin1Char('"')) {
      inWord = true;
      bool closed = false;
      for (++i; i < text.size(); ++i) {
        const QChar d = text.at(i);
        if (d == QLatin1Char('"')) {
          closed = true;
          break;
        }
        if (d == QLatin1Char('\\') && i + 1 < text.size() &&
            QStringLiteral("\"\\$").contains(text.at(i + 1))) {
          ++i;
          current += literal(text.at(i));
        } else {
          current += d;
        }
      }
      if (!closed) {
        error = QStringLiteral("a \" is not closed");
        return false;
      }
    } else if (c == QLatin1Char('\\')) {
      if (i + 1 >= text.size()) {
        error = QStringLiteral("a \\ at the end of the line");
        return false;
      }
      ++i;
      current += literal(text.at(i));
      inWord = true;
    } else if (c.isSpace()) {
      if (inWord) {
        words << current;
        current.clear();
        inWord = false;
      }
    } else if (c == QLatin1Char('#') && !inWord) {
      break;
    } else {
      current += c;
      inWord = true;
    }
  }
  if (inWord) {
    words << current;
  }
  return true;
}

} // namespace

namespace testdriver {

bool toNumber(const QString& text, double& value) {
  bool ok = false;
  value = text.trimmed().toDouble(&ok);
  return ok;
}

// "ctrl+shift" -> modifier flags; false for an unknown name.
bool parseModifiers(const QString& text, Qt::KeyboardModifiers& modifiers) {
  for (const QString& part : text.toLower().split(QLatin1Char('+'), Qt::SkipEmptyParts)) {
    if (part == QLatin1String("ctrl") || part == QLatin1String("control") || part == QLatin1String("cmd") ||
        part == QLatin1String("command")) {
      modifiers |= Qt::ControlModifier;
    } else if (part == QLatin1String("shift")) {
      modifiers |= Qt::ShiftModifier;
    } else if (part == QLatin1String("alt") || part == QLatin1String("option")) {
      modifiers |= Qt::AltModifier;
    } else if (part == QLatin1String("meta")) {
      modifiers |= Qt::MetaModifier;
    } else {
      return false;
    }
  }
  return true;
}

// [button] [mods] from index `from` of the arguments, in either order.
bool parseMouseOptions(const QStringList& args, int from, Qt::MouseButton& button, Qt::KeyboardModifiers& modifiers,
                       QString& error) {
  button = Qt::LeftButton;
  modifiers = Qt::NoModifier;
  for (int i = from; i < args.size(); ++i) {
    const QString word = args.at(i).toLower();
    if (word == QLatin1String("left")) {
      button = Qt::LeftButton;
    } else if (word == QLatin1String("right")) {
      button = Qt::RightButton;
    } else if (word == QLatin1String("middle")) {
      button = Qt::MiddleButton;
    } else if (!parseModifiers(word, modifiers)) {
      error = QStringLiteral("'%1' is neither a mouse button nor modifiers").arg(args.at(i));
      return false;
    }
  }
  return true;
}

} // namespace testdriver

namespace {

// The process's memory as the system counts it against the installed RAM
// (mitcad#2452, mitcad#2485): on macOS the physical footprint, which holds
// the graphics memory on Apple silicon and is what the memory guard reads;
// on Linux the resident set; on Windows the private memory committed
// (mitcad#4110), which a trimmed working set does not hide. In MB; negative
// where it is not known.
double processFootprintMb() {
#if defined(Q_OS_WIN)
  PROCESS_MEMORY_COUNTERS_EX counters{};
  counters.cb = static_cast<DWORD>(sizeof counters);
  if (GetProcessMemoryInfo(GetCurrentProcess(), reinterpret_cast<PROCESS_MEMORY_COUNTERS*>(&counters),
                           static_cast<DWORD>(sizeof counters)) == 0) {
    return -1;
  }
  return static_cast<double>(counters.PrivateUsage) / (1024.0 * 1024.0);
#elif defined(Q_OS_MACOS)
  task_vm_info_data_t info{};
  mach_msg_type_number_t count = TASK_VM_INFO_COUNT;
  if (task_info(mach_task_self(), TASK_VM_INFO, reinterpret_cast<task_info_t>(&info), &count) != KERN_SUCCESS) {
    return -1;
  }
  return static_cast<double>(info.phys_footprint) / (1024.0 * 1024.0);
#elif defined(Q_OS_LINUX)
  QFile statm(QStringLiteral("/proc/self/statm"));
  if (!statm.open(QIODevice::ReadOnly)) return -1;
  const QList<QByteArray> fields = statm.readAll().simplified().split(' ');
  bool ok = false;
  const double pages = fields.size() > 1 ? fields.at(1).toDouble(&ok) : 0;
  return ok ? pages * static_cast<double>(sysconf(_SC_PAGESIZE)) / (1024.0 * 1024.0) : -1;
#else
  return -1;
#endif
}

#if defined(Q_OS_WIN)
qint64 fileTimeMs(const FILETIME& time) {
  ULARGE_INTEGER value{};
  value.LowPart = time.dwLowDateTime;
  value.HighPart = time.dwHighDateTime;
  return static_cast<qint64>(value.QuadPart / 10000);
}
#endif

// The processor time of the whole process (all its threads) and of the
// calling thread, the driver's, which is Qt's main thread, so far in ms
// (mitcad#5745: MitCad at rest measured without the driver's ticks);
// negative where it is not known.
qint64 driverProcessCpuMs() {
#if defined(Q_OS_WIN)
  FILETIME created{};
  FILETIME ended{};
  FILETIME kernel{};
  FILETIME user{};
  if (GetProcessTimes(GetCurrentProcess(), &created, &ended, &kernel, &user) == 0) {
    return -1;
  }
  return fileTimeMs(kernel) + fileTimeMs(user);
#else
  timespec time{};
  if (clock_gettime(CLOCK_PROCESS_CPUTIME_ID, &time) != 0) {
    return -1;
  }
  return static_cast<qint64>(time.tv_sec) * 1000 + static_cast<qint64>(time.tv_nsec) / 1000000;
#endif
}

qint64 driverThreadCpuMs() {
#if defined(Q_OS_WIN)
  FILETIME created{};
  FILETIME ended{};
  FILETIME kernel{};
  FILETIME user{};
  if (GetThreadTimes(GetCurrentThread(), &created, &ended, &kernel, &user) == 0) {
    return -1;
  }
  return fileTimeMs(kernel) + fileTimeMs(user);
#else
  timespec time{};
  if (clock_gettime(CLOCK_THREAD_CPUTIME_ID, &time) != 0) {
    return -1;
  }
  return static_cast<qint64>(time.tv_sec) * 1000 + static_cast<qint64>(time.tv_nsec) / 1000000;
#endif
}

int keyFromName(const QString& name) {
  static const QHash<QString, int> names = {
      {QStringLiteral("return"), Qt::Key_Return},      {QStringLiteral("enter"), Qt::Key_Enter},
      {QStringLiteral("escape"), Qt::Key_Escape},      {QStringLiteral("esc"), Qt::Key_Escape},
      {QStringLiteral("tab"), Qt::Key_Tab},            {QStringLiteral("backtab"), Qt::Key_Backtab},
      {QStringLiteral("backspace"), Qt::Key_Backspace}, {QStringLiteral("delete"), Qt::Key_Delete},
      {QStringLiteral("del"), Qt::Key_Delete},         {QStringLiteral("space"), Qt::Key_Space},
      {QStringLiteral("up"), Qt::Key_Up},              {QStringLiteral("down"), Qt::Key_Down},
      {QStringLiteral("left"), Qt::Key_Left},          {QStringLiteral("right"), Qt::Key_Right},
      {QStringLiteral("home"), Qt::Key_Home},          {QStringLiteral("end"), Qt::Key_End},
      {QStringLiteral("pageup"), Qt::Key_PageUp},      {QStringLiteral("pagedown"), Qt::Key_PageDown},
      {QStringLiteral("insert"), Qt::Key_Insert},
      // Shift on its own: the view's selection scope widens (mitcad#217;
      // tools/ui-scripts/paste-busy-keys.mitcad-ui, mitcad#1360).
      {QStringLiteral("shift"), Qt::Key_Shift},
      // Ctrl (the Command key on macOS) on its own: held, it hides a
      // command's preview (mitcad#1421, key-down).
      {QStringLiteral("ctrl"), Qt::Key_Control},
      // Alt on its own: pressed and released alone it opens the menus by
      // the keys; held through a sketch drag it opens none (mitcad#4101,
      // key-down).
      {QStringLiteral("alt"), Qt::Key_Alt},
      // Caps Lock on its own (mitcad#6765: a field over the drawing keeps
      // the keyboard); it does not change the letters `type` sends.
      {QStringLiteral("capslock"), Qt::Key_CapsLock},
  };
  const QString lower = name.toLower();
  const auto named = names.constFind(lower);
  if (named != names.constEnd()) {
    return named.value();
  }
  static const QRegularExpression functionKey(QStringLiteral("^f([0-9]{1,2})$"));
  const QRegularExpressionMatch function = functionKey.match(lower);
  if (function.hasMatch()) {
    const int number = function.captured(1).toInt();
    if (number >= 1 && number <= 35) {
      return static_cast<int>(Qt::Key_F1) + number - 1;
    }
  }
  if (name.size() == 1) {
    const QChar c = name.at(0);
    if (c.unicode() > 0x20 && c.unicode() < 0x7f) {
      return c.isLetter() ? static_cast<int>(Qt::Key_A) + (c.toUpper().unicode() - 'A') : c.unicode();
    }
  }
  return 0;
}

} // namespace

namespace testdriver {

// The key event a portable key text ("ctrl+shift+s", "Return", "F6") stands
// for.
bool parseKeySpec(const QString& spec, int& key, Qt::KeyboardModifiers& modifiers, QString& text, QString& error) {
  key = 0;
  modifiers = Qt::NoModifier;
  text.clear();
  QStringList parts = spec.split(QLatin1Char('+'));
  const QString name = parts.takeLast();
  if (name.isEmpty()) {
    // "ctrl++": the plus key.
    if (parts.isEmpty() || !parts.last().isEmpty()) {
      error = QStringLiteral("'%1' is not a key").arg(spec);
      return false;
    }
    parts.removeLast();
    key = Qt::Key_Plus;
  } else {
    key = keyFromName(name);
  }
  if (key == 0) {
    error = QStringLiteral("unknown key '%1'").arg(name);
    return false;
  }
  if (!parts.isEmpty() && !parseModifiers(parts.join(QLatin1Char('+')), modifiers)) {
    error = QStringLiteral("unknown modifier in '%1'").arg(spec);
    return false;
  }
  if (!(modifiers & (Qt::ControlModifier | Qt::AltModifier | Qt::MetaModifier))) {
    if (key >= Qt::Key_A && key <= Qt::Key_Z) {
      const QChar letter = QLatin1Char(static_cast<char>('a' + (key - Qt::Key_A)));
      text = modifiers.testFlag(Qt::ShiftModifier) ? QString(letter.toUpper()) : QString(letter);
    } else if (key == Qt::Key_Return || key == Qt::Key_Enter) {
      text = QStringLiteral("\r");
    } else if (key == Qt::Key_Tab) {
      text = QStringLiteral("\t");
    } else if (key == Qt::Key_Backspace) {
      text = QStringLiteral("\b");
    } else if (key == Qt::Key_Escape) {
      text = QStringLiteral("\x1b");
    } else if (key >= Qt::Key_Space && key <= Qt::Key_AsciiTilde) {
      text = QString(QChar(key));
    }
  }
  return true;
}

// A menu entry's text as the script writes it.
QString plainText(QString text) {
  text.remove(QLatin1Char('&'));
  text = text.trimmed();
  while (text.endsWith(QLatin1Char('.')) || text.endsWith(QChar(0x2026))) {
    text.chop(1);
  }
  return text.trimmed();
}

} // namespace testdriver

namespace {

// Moves the dialog (or another window but the design's) that holds
// `widget` as little as it takes for the widget to lie on the screen, where
// the dialog is larger than the screen or partly off it, as a person drags
// it by its title: a popup opened from a widget off the screen opens off
// it, where no pointer reaches it.
void bringOntoScreen(QWidget* widget, const QWidget* design) {
  QWidget* window = widget->window();
  // A dialog, or macOS's Settings window; never a card or a palette, which
  // keeps to the design's window.
  const bool own = window->windowType() == Qt::Dialog || window->windowType() == Qt::Window;
  if (window->screen() == nullptr || !own || design == nullptr || window == design->window()) {
    return;
  }
  const QRect available = window->screen()->availableGeometry().adjusted(8, 8, -8, -8);
  const QRect shown(widget->mapToGlobal(QPoint(0, 0)), widget->size());
  // The least move along each axis; the start of a widget larger than the
  // screen.
  const auto along = [](int low, int high, int from, int to) {
    if (low < from || high - low > to - from) {
      return from - low;
    }
    return high > to ? to - high : 0;
  };
  const QPoint shift(along(shown.left(), shown.right(), available.left(), available.right()),
                     along(shown.top(), shown.bottom(), available.top(), available.bottom()));
  if (shift.isNull()) {
    return;
  }
  window->move(window->pos() + shift);
  qInfo().noquote() << QStringLiteral("TestDriver: the dialog moved by %1,%2 to bring '%3' onto the screen")
                           .arg(shift.x())
                           .arg(shift.y())
                           .arg(widget->objectName());
}

// Where a click types into a widget, in its own coordinates: its middle,
// but in a line edit the middle of its text, left of its trailing buttons
// (the fx and the step buttons, mitcad#2327), as CommandPanel::placeOf
// logs a field's place: a narrow panel field's middle lies on its fx.
QPoint typingPoint(const QWidget* input) {
  QRect area = input->rect();
  if (qobject_cast<const QLineEdit*>(input) != nullptr) {
    int right = area.right();
    for (const QWidget* child : input->findChildren<QWidget*>(QString(), Qt::FindDirectChildrenOnly)) {
      // A trailing button: a tool button or the step buttons, off the
      // field's left edge (a leading one's place).
      const bool button = child->inherits("QToolButton") || child->objectName() == QStringLiteral("parameterSteps");
      if (button && child->isVisibleTo(input) && child->geometry().left() > 8) {
        right = std::min(right, child->geometry().left() - 1);
      }
    }
    if (right - area.left() >= 4) {
      area.setRight(right);
    }
  }
  return area.center();
}

// The popups as the popup stage sees them, for its timeout message: the
// active one and every menu Qt reports visible, with whether its window is
// really shown (a menu effect shows the menu's window only when it ends).
QString popupState() {
  const auto describe = [](const QWidget* widget) {
    if (widget == nullptr) return QStringLiteral("none");
    QString text = QStringLiteral("%1 '%2'").arg(QString::fromLatin1(widget->metaObject()->className()),
                                                  plainText(widget->windowTitle()));
    const QWindow* handle = widget->windowHandle();
    text += QStringLiteral(" window shown=%1").arg(handle != nullptr && handle->isVisible());
    if (const auto* menu = qobject_cast<const QMenu*>(widget)) {
      QStringList entries;
      for (const QAction* action : menu->actions()) {
        if (!action->isSeparator()) entries << plainText(action->text());
      }
      text += QStringLiteral(" [%1]").arg(entries.join(QStringLiteral(" | ")));
    }
    return text;
  };
  QStringList visible;
  for (QWidget* widget : QApplication::topLevelWidgets()) {
    if (widget->isVisible() && (qobject_cast<QMenu*>(widget) != nullptr || widget->windowType() == Qt::ToolTip)) {
      visible << describe(widget);
    }
  }
  return QStringLiteral("menu effects %1, fade %2; active popup: %3; visible: %4")
      .arg(QApplication::isEffectEnabled(Qt::UI_AnimateMenu))
      .arg(QApplication::isEffectEnabled(Qt::UI_FadeMenu))
      .arg(describe(QApplication::activePopupWidget()), visible.isEmpty() ? QStringLiteral("none")
                                                                       : visible.join(QStringLiteral("; ")));
}

// The popups open now, as the window system stacks them: a menu before the
// submenus it opened (the menus that lead to it counted), Qt's active popup
// last among its level. mitcad#5577: a submenu's pictures showed it alone in
// the middle of the window, the menus it was opened from not drawn.
QList<QWidget*> openPopups() {
  QList<QWidget*> popups;
  for (QWidget* widget : QApplication::topLevelWidgets()) {
    if (widget->isVisible() && widget->windowType() == Qt::Popup) popups << widget;
  }
  QWidget* active = QApplication::activePopupWidget();
  if (active != nullptr && active->isVisible() && !popups.contains(active)) popups << active;
  // The open menu each popup was opened from, when it is one.
  QHash<const QWidget*, const QWidget*> openedFrom;
  for (const QWidget* popup : std::as_const(popups)) {
    const auto* menu = qobject_cast<const QMenu*>(popup);
    if (menu == nullptr) continue;
    for (const QAction* action : menu->actions()) {
      const QWidget* sub = action->menu();
      if (sub != nullptr && sub != popup && popups.contains(const_cast<QWidget*>(sub))) openedFrom.insert(sub, popup);
    }
  }
  QHash<const QWidget*, int> depth;
  for (const QWidget* popup : std::as_const(popups)) {
    int levels = 0;
    for (const QWidget* at = openedFrom.value(popup); at != nullptr && levels < popups.size();
         at = openedFrom.value(at)) {
      ++levels;
    }
    depth.insert(popup, levels);
  }
  std::stable_sort(popups.begin(), popups.end(), [&depth, active](const QWidget* a, const QWidget* b) {
    const int da = depth.value(a);
    const int db = depth.value(b);
    if (da != db) return da < db;
    return a != active && b == active;
  });
  return popups;
}

} // namespace

namespace testdriver {

// Stacked workspaces can reuse object names. Resolve the visible instance
// inside the existing lookup scope, never a hidden page's first match.
// Property assertions also inspect disabled controls and, when there is no
// visible match, a unique hidden control (for example visible=false).
QWidget* namedWidget(QWidget* scope, const QString& name, bool forInput) {
  if (scope == nullptr) return nullptr;
  const QList<QWidget*> matches = scope->findChildren<QWidget*>(name);
  QWidget* visible = nullptr;
  for (QWidget* candidate : matches) {
    if (!candidate->isVisible() || (forInput && !candidate->isEnabled())) continue;
    if (visible != nullptr) return nullptr; // ambiguous visible identifier
    visible = candidate;
  }
  if (visible != nullptr || forInput) return visible;
  return matches.size() == 1 ? matches.first() : nullptr;
}

// A Sketch Palette's check box or button by its logged place ("Palette
// <objectName> at x,y"), scrolled into the palette's view first: since the
// Floating Command card starts below the orientation cube (mitcad#2872,
// mitcad#3093), the palette scrolls in a shorter window, and its rows, the
// 3D Sketch box among them, were logged where the view no longer shows
// them (0.80.0's macOS gate: the click missed the box). Its point now, in
// `top`'s coordinates: a check box's or radio button's indicator, which
// toggles it whatever the width of its label, as the palette logs it;
// false when the line names no such widget or it is in view where it was
// logged, and the logged place stands. A line may end in the button's
// state ("Palette paletteAcknowledgeWarning at x,y: Acknowledge Warning").
// A button in view that moved after its place was logged is aimed at where
// it is now, noted in the log (mitcad#5508: on a loaded machine the
// palette's rows moved up a row's height after the warnings logged their
// places, and the click at Acknowledge Warning's logged place pressed
// Project Again under it).
static bool revealedPalettePlace(QWidget* main, QWidget* top, const QString& logged, QPoint& at) {
  static const QRegularExpression line(QStringLiteral("^Palette (\\S+) at (-?\\d+),(-?\\d+)(?:: .+)?$"));
  const QRegularExpressionMatch match = line.match(logged);
  if (!match.hasMatch() || main == nullptr || top == nullptr) {
    return false;
  }
  auto* button = qobject_cast<QAbstractButton*>(namedWidget(main, match.captured(1)));
  if (button == nullptr || !button->isVisible()) {
    return false;
  }
  const auto point = [button] {
    QStyle::SubElement element = QStyle::SE_CustomBase;
    if (qobject_cast<const QCheckBox*>(button) != nullptr) {
      element = QStyle::SE_CheckBoxIndicator;
    } else if (qobject_cast<const QRadioButton*>(button) != nullptr) {
      element = QStyle::SE_RadioButtonIndicator;
    }
    if (element == QStyle::SE_CustomBase) {
      return button->rect().center();
    }
    QStyleOptionButton option;
    option.initFrom(button);
    option.text = button->text();
    return button->style()->subElementRect(element, &option, button).center();
  };
  // In view already: the logged place stands while the button is there.
  const QPoint was(match.captured(2).toInt(), match.captured(3).toInt());
  if (button->visibleRegion().contains(point())) {
    const QPoint now = top->mapFromGlobal(button->mapToGlobal(point()));
    if (now == was) {
      return false;
    }
    qInfo().noquote() << QStringLiteral("TestDriver: note: '%1' is at %2,%3 now").arg(logged).arg(now.x()).arg(now.y());
    at = now;
    return true;
  }
  // Vertically only, as little as it takes, as the palettes reveal their
  // own rows (Sketch3dPalette): ensureWidgetVisible could also scroll the
  // card sideways.
  for (QWidget* parent = button->parentWidget(); parent; parent = parent->parentWidget()) {
    auto* scroll = qobject_cast<QScrollArea*>(parent);
    if (scroll == nullptr || scroll->widget() == nullptr || !scroll->widget()->isAncestorOf(button)) {
      continue;
    }
    QScrollBar* bar = scroll->verticalScrollBar();
    const int height = scroll->viewport()->height();
    const int rowTop = button->mapTo(scroll->widget(), QPoint(0, 0)).y();
    if (rowTop < bar->value()) {
      bar->setValue(rowTop);
    } else if (rowTop + button->height() > bar->value() + height) {
      bar->setValue(rowTop + button->height() - height);
    }
  }
  at = top->mapFromGlobal(button->mapToGlobal(point()));
  return true;
}

// A 3D Sketch Palette tool's typed field or control by its logged place
// ("3D sketch field radius at x,y", "3D sketch control Plane YZ at x,y"),
// at the place it has now: the palette logs its tool's places once, 200 ms
// after its rows change, but the Floating Command card it scrolls in
// (mitcad#2872, mitcad#3093) can still be sized or scrolled after that, and
// on macOS, where the card is a window of its own, a click on the logged
// place of Center Diameter Circle's Radius missed the field and the typed
// value never reached it (0.80.0's macOS gate, sketch3d line 629). The
// widget is scrolled into the card's view first, vertically and as little
// as it takes; its middle then, in `top`'s coordinates. False when the line
// names no such visible widget (for example Keep Axis), and the logged
// place stands. A place that moved is noted in the log.
static bool revealedSketch3dPlace(QWidget* main, QWidget* top, const QString& logged, QPoint& at) {
  static const QRegularExpression line(QStringLiteral("^3D sketch (field|control) (.+) at (-?\\d+),(-?\\d+)$"));
  const QRegularExpressionMatch match = line.match(logged);
  if (!match.hasMatch() || main == nullptr || top == nullptr) {
    return false;
  }
  const QString prefix = match.captured(1) == QStringLiteral("field") ? QStringLiteral("sketch3dField ")
                                                                      : QStringLiteral("sketch3dControl ");
  const QString name = match.captured(2);
  const QString objectName = prefix == QStringLiteral("sketch3dControl ") && name == QStringLiteral("Construction")
                                 ? QStringLiteral("sketch3dConstruction")
                                 : prefix + name;
  QWidget* target = namedWidget(main, objectName, true);
  if (target == nullptr || !target->isVisible()) {
    return false;
  }
  for (QWidget* parent = target->parentWidget(); parent; parent = parent->parentWidget()) {
    auto* scroll = qobject_cast<QScrollArea*>(parent);
    if (scroll == nullptr || scroll->widget() == nullptr || !scroll->widget()->isAncestorOf(target)) {
      continue;
    }
    QScrollBar* bar = scroll->verticalScrollBar();
    const int height = scroll->viewport()->height();
    const int rowTop = target->mapTo(scroll->widget(), QPoint(0, 0)).y();
    if (rowTop < bar->value()) {
      bar->setValue(rowTop);
    } else if (rowTop + target->height() > bar->value() + height) {
      bar->setValue(rowTop + target->height() - height);
    }
  }
  at = top->mapFromGlobal(target->mapToGlobal(target->rect().center()));
  const QPoint was(match.captured(3).toInt(), match.captured(4).toInt());
  if (at != was) {
    qInfo().noquote() << QStringLiteral("TestDriver: note: '%1' is at %2,%3 now")
                             .arg(logged)
                             .arg(at.x())
                             .arg(at.y());
  }
  return true;
}

// A row of a command panel's answer or a group's header by its logged place
// ("Panel <name> result <key> at x,y", "Panel <name> result group <n> at
// x,y"), scrolled into the panel's view first: since the Floating Command
// card starts below the orientation cube and scrolls (mitcad#2872), the
// Accessibility Analysis' rows lay under the card's visible part in the
// macOS window, and the pointer sent to the place logged for "Not
// accessible" never came over the row (0.80.0's macOS gate,
// accessibility-analysis line 59). The rows are found by the name their
// places are logged under (ResultRows' kResultPlaceProperty); the place
// logged is the middle of the row's value, or of the header. Its middle
// now, in `top`'s coordinates, noted in the log when that is not the logged
// place; false when the line names no such visible widget or it is in view,
// and the logged place stands.
static bool revealedResultPlace(QWidget* main, QWidget* top, const QString& logged, QPoint& at) {
  static const QRegularExpression line(
      QStringLiteral("^(Panel .+ result .+|Manufacturing (?:kind|finding) .+) at (-?\\d+),(-?\\d+)(?: [(]folded[)])?$"));
  const QRegularExpressionMatch match = line.match(logged);
  if (!match.hasMatch() || main == nullptr || top == nullptr) {
    return false;
  }
  const QString name = match.captured(1);
  QWidget* target = nullptr;
  // Manufacturing Check's list of findings scrolls with its panel too
  // (mitcad#7292, ManufacturingCheckView).
  const QList<QWidget*> answers = main->findChildren<QWidget*>(QStringLiteral("commandResultRows")) +
                                  main->findChildren<QWidget*>(QStringLiteral("manufacturingCheck"));
  for (QWidget* rows : answers) {
    if (!rows->isVisible()) {
      continue;
    }
    const QList<QWidget*> widgets = rows->findChildren<QWidget*>();
    for (QWidget* widget : widgets) {
      if (widget->isVisible() && widget->property(kResultPlaceProperty).toString() == name) {
        if (target != nullptr) {
          return false; // two rows of that name: the logged place stands
        }
        target = widget;
      }
    }
  }
  if (target == nullptr || target->visibleRegion().contains(target->rect().center())) {
    return false;
  }
  for (QWidget* parent = target->parentWidget(); parent; parent = parent->parentWidget()) {
    if (auto* scroll = qobject_cast<QScrollArea*>(parent)) {
      scroll->ensureWidgetVisible(target);
    }
  }
  at = top->mapFromGlobal(target->mapToGlobal(target->rect().center()));
  const QPoint was(match.captured(2).toInt(), match.captured(3).toInt());
  if (at != was) {
    qInfo().noquote() << QStringLiteral("TestDriver: note: '%1' is at %2,%3 now")
                             .arg(logged)
                             .arg(at.x())
                             .arg(at.y());
  }
  return true;
}

// A row of Measure's history by its logged place ("Measure history row <n>
// at x,y"), where it is now: the Floating layout moves the scrolled Command
// card's rows after the places were logged (a hint that fades frees the
// message band's row, mitcad#3203), and a context menu asked for at the
// logged place reached the list's empty part or its header, which open
// none (0.81.0's macOS gate, sketch-new-main-parity measure line 57: "no
// entry 'Copy' in an open menu"). The row is scrolled into sight and its
// place is worked out as MeasureHistoryView::places() logs it (the list's
// middle across, the row's middle down), noted in the log when that is not
// the logged place; false when the line names no such visible row.
static bool revealedMeasureHistoryPlace(QWidget* main, QWidget* top, const QString& logged, QPoint& at) {
  static const QRegularExpression line(QStringLiteral("^Measure history row (\\d+) at (-?\\d+),(-?\\d+)$"));
  const QRegularExpressionMatch match = line.match(logged);
  if (!match.hasMatch() || main == nullptr || top == nullptr) {
    return false;
  }
  const int number = match.captured(1).toInt();
  const QList<QListWidget*> lists = main->findChildren<QListWidget*>(QStringLiteral("measureHistoryRows"));
  for (QListWidget* list : lists) {
    if (!list->isVisible()) {
      continue;
    }
    for (int i = 0; i < list->count(); ++i) {
      QListWidgetItem* item = list->item(i);
      // MeasureHistoryView's number role (Qt::UserRole + 1).
      if (item->data(Qt::UserRole + 1).toInt() != number) {
        continue;
      }
      list->scrollToItem(item);
      for (QWidget* parent = list->parentWidget(); parent; parent = parent->parentWidget()) {
        if (auto* scroll = qobject_cast<QScrollArea*>(parent)) {
          scroll->ensureWidgetVisible(list);
        }
      }
      const QRect rect = list->visualItemRect(item);
      const QPoint middle(list->viewport()->rect().center().x(), rect.center().y());
      at = top->mapFromGlobal(list->viewport()->mapToGlobal(middle));
      const QPoint was(match.captured(2).toInt(), match.captured(3).toInt());
      if (at != was) {
        qInfo().noquote() << QStringLiteral("TestDriver: note: '%1' is at %2,%3 now")
                                 .arg(logged)
                                 .arg(at.x())
                                 .arg(at.y());
      }
      return true;
    }
  }
  return false;
}

// A row of a choice shown as a table by its logged place ("Panel <name>
// input <key>=<value> at x,y"): scrolled into the panel's view where the
// Command card is lower than the panel (mitcad#6074: the Propeller's
// sections lay under its fold in the 1024 x 768 screen, and the click at the
// logged place hit the card under it). Its middle now, in `top`'s
// coordinates; false when the line names no such row (a choice's icon
// button), and the logged place stands.
static bool revealedChoicePlace(QWidget* main, QWidget* top, const QString& logged, QPoint& at) {
  static const QRegularExpression line(QStringLiteral("^Panel .* input ([^\\s=]+)=(.+) at -?\\d+,-?\\d+$"));
  const QRegularExpressionMatch match = line.match(logged);
  if (!match.hasMatch() || main == nullptr || top == nullptr) {
    return false;
  }
  const QString value = match.captured(2);
  const auto scrolledTo = [](QWidget* inner, const QPoint& point) {
    for (QWidget* parent = inner->parentWidget(); parent; parent = parent->parentWidget()) {
      if (auto* scroll = qobject_cast<QScrollArea*>(parent); scroll != nullptr && scroll->widget() != nullptr) {
        const QPoint place = scroll->widget()->mapFromGlobal(inner->mapToGlobal(point));
        scroll->ensureVisible(place.x(), place.y(), 0, 24);
      }
    }
  };
  QWidget* row = namedWidget(main, QStringLiteral("input_") + match.captured(1));
  if (row == nullptr || !row->isVisible()) {
    return false;
  }
  auto* table = qobject_cast<QTreeWidget*>(row);
  if (table == nullptr) {
    table = row->findChild<QTreeWidget*>();
  }
  if (table == nullptr) {
    return false;
  }
  for (int i = 0; i < table->topLevelItemCount(); ++i) {
    QTreeWidgetItem* item = table->topLevelItem(i);
    if (item->data(0, Qt::UserRole).toString() != value) {
      continue;
    }
    table->doItemsLayout();
    const auto middle = [table, item] {
      return QPoint(table->viewport()->rect().center().x(), table->visualItemRect(item).center().y());
    };
    if (!table->viewport()->visibleRegion().contains(middle())) {
      table->scrollToItem(item);
      scrolledTo(table->viewport(), middle());
    }
    at = top->mapFromGlobal(table->viewport()->mapToGlobal(middle()));
    return true;
  }
  return false;
}

// A control of the selection card's Make section by its logged place ("Make
// card lay flat at x,y"), scrolled into the card's view first (mitcad#7650:
// in a window of 1024 x 737 Lay Flat lay below the card's fold, and the
// click at its logged place reached the timeline under it): its middle now,
// in `top`'s coordinates; false when the line names no such control or it
// is in view, and the logged place stands.
static bool revealedMakeCardPlace(QWidget* main, QWidget* top, const QString& logged, QPoint& at) {
  static const QRegularExpression line(QStringLiteral("^Make card (.+?) at -?\\d+,-?\\d+$"));
  static const QHash<QString, QString> names{
      {QStringLiteral("printer"), QStringLiteral("makeCardPrinter")},
      {QStringLiteral("process"), QStringLiteral("makeCardProcess")},
      {QStringLiteral("material"), QStringLiteral("makeCardMaterial")},
      {QStringLiteral("add value"), QStringLiteral("makeCardAddValue")},
      {QStringLiteral("on the bed"), QStringLiteral("makeCardOnBed")},
      {QStringLiteral("lay flat"), QStringLiteral("makeCardLayFlat")},
      {QStringLiteral("print appearance"), QStringLiteral("makeCardPrintAppearance")},
      {QStringLiteral("send to slicer"), QStringLiteral("makeCardSend")},
  };
  const QRegularExpressionMatch match = line.match(logged);
  const QString name = match.hasMatch() ? names.value(match.captured(1)) : QString();
  if (name.isEmpty() || main == nullptr || top == nullptr) {
    return false;
  }
  QWidget* control = namedWidget(main, name);
  if (control == nullptr || !control->isVisible() ||
      control->visibleRegion().contains(control->rect().center())) {
    return false;
  }
  for (QWidget* parent = control->parentWidget(); parent; parent = parent->parentWidget()) {
    if (auto* scroll = qobject_cast<QScrollArea*>(parent)) {
      scroll->ensureWidgetVisible(control);
    }
  }
  at = top->mapFromGlobal(control->mapToGlobal(control->rect().center()));
  return true;
}

// A command panel's row or note button by its logged place ("Panel <name>
// input <key> at x,y", "Panel <name> action <key>.<index> at x,y"),
// scrolled into the panel's view first (mitcad#1643: Send to Slicer's rows
// below the fold were logged where the scrolled panel no longer shows
// them), and its message ("Panel <name> message at x,y", mitcad#1877: a
// long Flange panel's refusal below the fold, hovered for its places) and
// a table's add button ("Panel <name> add <key> at x,y", mitcad#2082: the
// Docked top bar leaves the Command panel shorter, and the add buttons of
// Flange and Sheet Rules lay under its OK row): its middle now, in `top`'s
// coordinates; false when the line names no such widget or it is in view,
// and the logged place stands.
bool revealedPanelPlace(QWidget* main, QWidget* top, const QString& logged, QPoint& at) {
  static const QRegularExpression line(QStringLiteral("^Panel .* (input|action|add) (\\S+?)(?:[.](\\d+))? at "));
  static const QRegularExpression message(QStringLiteral("^Panel .* message at "));
  if (revealedPalettePlace(main, top, logged, at) || revealedSketch3dPlace(main, top, logged, at) ||
      revealedResultPlace(main, top, logged, at) || revealedMeasureHistoryPlace(main, top, logged, at) ||
      revealedChoicePlace(main, top, logged, at) || revealedMakeCardPlace(main, top, logged, at)) {
    return true;
  }
  // The confirmation button moves with the floating card when a hint fades.
  static const QRegularExpression okLine(QStringLiteral("^Panel .* OK at "));
  if (top != nullptr && okLine.match(logged).hasMatch()) {
    if (QWidget* button = namedWidget(main, QStringLiteral("commandOk"), true)) {
      at = top->mapFromGlobal(button->mapToGlobal(button->rect().center()));
      return true;
    }
  }
  // The button beside a choice ("Panel Joint button_animate at x,y"):
  // scrolled into view as its row is, and aimed at where it is now (0.83.0
  // on Windows: Joint's Play lay below the Command card's fold in the
  // 1024 x 768 screen, and the click at its logged place hit nothing).
  static const QRegularExpression buttonLine(QStringLiteral("^Panel .* button_(\\S+) at "));
  if (const QRegularExpressionMatch found = buttonLine.match(logged); found.hasMatch()) {
    QWidget* button = main != nullptr && top != nullptr
                          ? namedWidget(main, QStringLiteral("button_") + found.captured(1))
                          : nullptr;
    if (button == nullptr || !button->isVisible()) {
      return false;
    }
    if (!button->visibleRegion().contains(button->rect().center())) {
      for (QWidget* parent = button->parentWidget(); parent; parent = parent->parentWidget()) {
        if (auto* scroll = qobject_cast<QScrollArea*>(parent)) {
          scroll->ensureWidgetVisible(button);
        }
      }
    }
    at = top->mapFromGlobal(button->mapToGlobal(button->rect().center()));
    return true;
  }
  // A line of a note's table ("Panel Results line reactions.0 at x,y",
  // mitcad#6149): scrolled into the panel's view as a row is.
  static const QRegularExpression tableLine(QStringLiteral("^Panel .* line (\\S+)[.](\\d+) at "));
  if (const QRegularExpressionMatch found = tableLine.match(logged); found.hasMatch()) {
    const QWidget* row = main != nullptr && top != nullptr
                             ? namedWidget(main, QStringLiteral("input_") + found.captured(1))
                             : nullptr;
    const auto* table = row != nullptr ? row->findChild<QTableWidget*>(QStringLiteral("note_table")) : nullptr;
    if (table == nullptr || !table->isVisible()) {
      return false;
    }
    QWidget* cells = table->viewport();
    const QRect cell = table->visualRect(table->model()->index(found.captured(2).toInt(), 0));
    const QPoint middle(cells->width() / 2, cell.center().y());
    if (!cell.isValid() || !cells->rect().contains(middle)) {
      return false; // scrolled out of the table itself
    }
    if (!cells->visibleRegion().contains(middle)) {
      for (QWidget* parent = table->parentWidget(); parent; parent = parent->parentWidget()) {
        auto* scroll = qobject_cast<QScrollArea*>(parent);
        if (scroll != nullptr && scroll->widget() != nullptr) {
          const QPoint inside = scroll->widget()->mapFromGlobal(cells->mapToGlobal(middle));
          scroll->ensureVisible(inside.x(), inside.y(), 0, cell.height());
        }
      }
    }
    at = top->mapFromGlobal(cells->mapToGlobal(middle));
    return true;
  }
  const QRegularExpressionMatch match = line.match(logged);
  const bool isMessage = !match.hasMatch() && message.match(logged).hasMatch();
  if ((!match.hasMatch() && !isMessage) || main == nullptr || top == nullptr) {
    return false;
  }
  const bool isAdd = !isMessage && match.captured(1) == QStringLiteral("add");
  QWidget* row = isMessage ? namedWidget(main, QStringLiteral("commandMessage"))
                 : isAdd   ? namedWidget(main, QStringLiteral("add_") + match.captured(2))
                           : namedWidget(main, QStringLiteral("input_") + match.captured(2));
  // An icon button of a choice ("Panel Mount Component input hole=drill at
  // x,y") is named input_<id>_<option>, with "=" only where another input
  // has that name (mitcad#7618: in the 1024 x 768 screen Mount Component's
  // Drill lay below the card's fold, and the click at its logged place left
  // the holes as they were).
  if (row == nullptr && !isMessage && !isAdd) {
    const QString choice = match.captured(2);
    const qsizetype equals = choice.indexOf(QLatin1Char('='));
    if (equals > 0) {
      row = namedWidget(main, QStringLiteral("input_%1_%2").arg(choice.left(equals), choice.mid(equals + 1)));
    }
  }
  if (row == nullptr || !row->isVisible()) {
    return false;
  }
  QWidget* target = row;
  if (!isMessage && match.captured(1) == QStringLiteral("action")) {
    target = namedWidget(row, QStringLiteral("note_action_") + match.captured(3));
    if (target == nullptr || !target->isVisible()) {
      return false;
    }
  }
  // In view already: the logged place stands (it may be a part of the
  // row, its field rather than its label).
  if (target->visibleRegion().contains(target->rect().center())) {
    return false;
  }
  for (QWidget* parent = target->parentWidget(); parent; parent = parent->parentWidget()) {
    if (auto* scroll = qobject_cast<QScrollArea*>(parent)) {
      scroll->ensureWidgetVisible(target);
      // Of a widget with a text cursor Qt only brings the cursor into view:
      // a message whose first line is in sight already did not scroll, and
      // the pointer went to its middle, under the panel's fold.
      if (scroll->widget() != nullptr) {
        const QPoint point = scroll->widget()->mapFromGlobal(target->mapToGlobal(typingPoint(target)));
        scroll->ensureVisible(point.x(), point.y(), 0, 24);
      }
    }
  }
  at = top->mapFromGlobal(target->mapToGlobal(typingPoint(target)));
  return true;
}

} // namespace testdriver

// The step areas (mitcad#2173): each area file's specs, with the chain that
// runs them there (those of the files with a run function of their own run
// before, in run()).
const TestDriver::StepArea* TestDriver::areaOf(const QString& name) {
  static const StepArea* const areas[] = {
      &kDocumentWindowSteps,
      &kModelSteps,
      &kViewShapeSteps,
      &kViewPixelSteps,
      &kViewCameraSteps,
      &kNativeControlSteps,
      &kSketchSteps,
      &kPointerSteps,
      &kPickSteps,
      &kWidgetSteps,
      &kCommandSteps,
      &kEnvironmentSteps,
      &kFileSteps,
      &kNavigationSteps,
      &kAssistantSteps,
      &kFormulaSteps,
      &kManipulatorSteps,
      &kDialogSteps,
      &kMacControlSteps,
      &kChromeSteps,
      &kWindowFitSteps,
      &kDocumentFrameSteps,
      &kDockSteps,
      &kWalkSteps,
      &kOrbitCenterSteps,
      &kNativeWindowSteps,
      &kPointerFrameSteps,
  };
  for (const StepArea* area : areas) {
    for (std::size_t i = 0; i < area->count; ++i) {
      if (name == QLatin1String(area->specs[i].name)) {
        return area;
      }
    }
  }
  return nullptr;
}

const TestDriver::StepSpec* TestDriver::findSpec(const QString& name) {
  for (const StepSpec& spec : kSpecs) {
    if (name == QLatin1String(spec.name)) {
      return &spec;
    }
  }
  if (const StepArea* area = areaOf(name)) {
    for (std::size_t i = 0; i < area->count; ++i) {
      if (name == QLatin1String(area->specs[i].name)) {
        return &area->specs[i];
      }
    }
  }
  return nullptr;
}

// ---------------------------------------------------------------------------
// Start and script

TestDriver::TestDriver() {
  const QString script = qEnvironmentVariable("MITCAD_TEST_INPUT");
  if (script.isEmpty()) {
    return;
  }
  m_active = true;
  if (headlessUiTest()) {
    m_stepMs = 10;
    m_settleMs = 20;
  }
  bool ok = false;
  const int stepMs = qEnvironmentVariableIntValue("MITCAD_TEST_STEP_MS", &ok);
  if (ok && stepMs > 0) {
    m_stepMs = stepMs;
  }
  const int settleMs = qEnvironmentVariableIntValue("MITCAD_TEST_SETTLE_MS", &ok);
  if (ok && settleMs >= 0) {
    m_settleMs = settleMs;
  }
  m_stepTimes = qEnvironmentVariable("MITCAD_TEST_STEP_TIMES") == QLatin1String("1");
  m_stepParts = qEnvironmentVariable("MITCAD_TEST_STEP_PARTS") == QLatin1String("1");
  m_scriptName = QFileInfo(script).fileName();
  // This start's own values from the harness (mitcad#5740), taken out of
  // the environment so that an application this one starts (a restart)
  // does not take them for its own.
  m_launchedMs = qEnvironmentVariable("MITCAD_TEST_LAUNCHED_MS").toLongLong();
  m_leftFile = qEnvironmentVariable("MITCAD_TEST_LEFT_FILE");
  m_stepFile = qEnvironmentVariable("MITCAD_TEST_STEP_FILE");
  qunsetenv("MITCAD_TEST_LAUNCHED_MS");
  qunsetenv("MITCAD_TEST_LEFT_FILE");
  qunsetenv("MITCAD_TEST_STEP_FILE");
  m_clock.start();
  load(script);
  TestInputTime::install();
  g_previousHandler = qInstallMessageHandler(handleMessage);
  g_driver.store(this);
  m_timer = new QTimer(this);
  m_timer->setInterval(m_stepMs);
  connect(m_timer, &QTimer::timeout, this, [this] { tick(); });
  m_timer->start();
  qDebug().noquote() << QStringLiteral("TestDriver: %1, %2 steps").arg(script).arg(m_steps.size());
}

TestDriver::~TestDriver() {
  if (m_active) {
    g_driver.store(nullptr);
    qInstallMessageHandler(g_previousHandler);
  }
}

void TestDriver::load(const QString& path) {
  QFile file(path);
  if (!file.open(QIODevice::ReadOnly | QIODevice::Text)) {
    m_error = QStringLiteral("cannot read the script %1: %2").arg(path, file.errorString());
    return;
  }
  const QStringList lines = QString::fromUtf8(file.readAll()).split(QLatin1Char('\n'));
  for (int i = 0; i < lines.size(); ++i) {
    const QString text = lines.at(i).trimmed();
    QStringList words;
    QString error;
    if (!tokenize(text, words, error)) {
      m_error = error;
      m_errorLine = i + 1;
      return;
    }
    if (words.isEmpty()) {
      continue;
    }
    Step step;
    step.line = i + 1;
    step.text = text;
    step.name = words.takeFirst();
    step.args = words;
    const StepSpec* spec = findSpec(step.name);
    if (spec == nullptr) {
      m_error = QStringLiteral("unknown step '%1'").arg(step.name);
      m_errorLine = step.line;
      return;
    }
    if (step.args.size() < spec->minArgs || (spec->maxArgs >= 0 && step.args.size() > spec->maxArgs)) {
      m_error = QStringLiteral("'%1' takes %2 argument(s), not %3")
                    .arg(step.name)
                    .arg(spec->maxArgs == spec->minArgs
                             ? QString::number(spec->minArgs)
                             : (spec->maxArgs < 0 ? QStringLiteral("%1 or more").arg(spec->minArgs)
                                                  : QStringLiteral("%1 to %2").arg(spec->minArgs).arg(spec->maxArgs)))
                    .arg(step.args.size());
      m_errorLine = step.line;
      return;
    }
    m_steps.push_back(step);
  }
}

bool TestDriver::expand(const QString& raw, QString& out, QString& error) const {
  out.clear();
  int i = 0;
  while (i < raw.size()) {
    if (raw.at(i) == QLatin1Char('$') && i + 1 < raw.size() && raw.at(i + 1) == QLatin1Char('{')) {
      const int end = raw.indexOf(QLatin1Char('}'), i + 2);
      if (end < 0) {
        error = QStringLiteral("a ${ is not closed in '%1'").arg(raw);
        return false;
      }
      QString name = raw.mid(i + 2, end - i - 2);
      bool escape = false;
      if (name.endsWith(QLatin1String(":re"))) {
        escape = true;
        name.chop(3);
      }
      QString value;
      if (m_vars.contains(name)) {
        value = m_vars.value(name);
      } else {
        const QByteArray key = name.toUtf8();
        if (!qEnvironmentVariableIsSet(key.constData())) {
          error = QStringLiteral("the variable ${%1} is not defined").arg(name);
          return false;
        }
        value = qEnvironmentVariable(key.constData());
      }
      out += escape ? QRegularExpression::escape(value) : value;
      i = end + 1;
    } else {
      out += raw.at(i);
      ++i;
    }
  }
  out.replace(kLiteralDollar, QLatin1Char('$'));
  return true;
}

// ---------------------------------------------------------------------------
// The log

void TestDriver::record(const QString& message) {
  if (message.startsWith(QLatin1String("TestDriver: "))) {
    return; // the driver's own lines are not what the script looks for
  }
  const auto inBackground = [this, &message] {
    const QMutexLocker lock(&m_mutex);
    return std::any_of(m_backgroundJobs.cbegin(), m_backgroundJobs.cend(), [&message](const QString& label) {
      return message.startsWith(QStringLiteral("Computing %1 ").arg(label));
    });
  };
  if (message.startsWith(QLatin1String("Computing ")) && !inBackground()) {
    // As ui_wait_idle in tools/ui-test-lib.sh does: a job that logged its
    // start is busy until it logs its end.
    static const QRegularExpression ended(QStringLiteral("^Computing .* (done in|cancelled after) [0-9]+ ms"));
    if (message.endsWith(QLatin1String(" started"))) {
      m_started.fetch_add(1);
    } else if (ended.match(message).hasMatch()) {
      m_ended.fetch_add(1);
    }
  }
  const QMutexLocker lock(&m_mutex);
  m_lines.append(message);
}

int TestDriver::lineCount() const {
  const QMutexLocker lock(&m_mutex);
  return static_cast<int>(m_lines.size());
}

int TestDriver::findLine(const QRegularExpression& re, int from, QString* line) const {
  const QMutexLocker lock(&m_mutex);
  for (int i = std::max(from, 0); i < m_lines.size(); ++i) {
    if (re.match(m_lines.at(i)).hasMatch()) {
      if (line != nullptr) {
        *line = m_lines.at(i);
      }
      return i;
    }
  }
  return -1;
}

int TestDriver::findLastLine(const QRegularExpression& re, int from, QString* line,
                             QRegularExpressionMatch* match) const {
  const QMutexLocker lock(&m_mutex);
  for (int i = static_cast<int>(m_lines.size()) - 1; i >= std::max(from, 0); --i) {
    const QRegularExpressionMatch found = re.match(m_lines.at(i));
    if (found.hasMatch()) {
      if (line != nullptr) {
        *line = m_lines.at(i);
      }
      if (match != nullptr) {
        *match = found;
      }
      return i;
    }
  }
  return -1;
}

// The place of the last line matching `re` (from line `from` on) that says
// "at <x>,<y>": the window's logical pixels.
bool TestDriver::loggedPoint(const QRegularExpression& re, int from, QPoint& out) const {
  static const QRegularExpression at(QStringLiteral(" at (-?[0-9]+(?:\\.[0-9]+)?),(-?[0-9]+(?:\\.[0-9]+)?)"));
  static const QString withdrawal = QStringLiteral(" out of sight");
  // The newest place left out, as "<name> out of sight" came after it.
  QString withdrawn;
  {
    const QMutexLocker lock(&m_mutex);
    QSet<QString> gone; // named out of sight by a later line than the one read
    for (int i = static_cast<int>(m_lines.size()) - 1; i >= std::max(from, 0); --i) {
      const QString& line = m_lines.at(i);
      if (line.endsWith(withdrawal)) {
        gone.insert(line.chopped(withdrawal.size()));
        continue;
      }
      if (!re.match(line).hasMatch()) {
        continue;
      }
      QRegularExpressionMatchIterator places = at.globalMatch(line);
      QRegularExpressionMatch last;
      while (places.hasNext()) {
        last = places.next();
      }
      if (!last.hasMatch()) {
        continue;
      }
      const QString name = line.left(last.capturedStart(0));
      if (gone.contains(name)) {
        if (withdrawn.isEmpty()) {
          withdrawn = name;
        }
        continue;
      }
      out = QPoint(qRound(last.captured(1).toDouble()), qRound(last.captured(2).toDouble()));
      return true;
    }
  }
  // A row of the Browser that is scrolled away, or was never in sight, is
  // scrolled into it, as a person does; its place is logged then, and the
  // next look finds it (mitcad#6351).
  if (revealBrowserRow(re)) {
    m_waitDetail = QStringLiteral("scrolling the Browser's row into sight");
  } else if (!withdrawn.isEmpty()) {
    m_waitDetail = QStringLiteral("'%1' is out of sight (scrolled away, folded or gone): its last place is not used")
                       .arg(withdrawn);
  }
  return false;
}

bool TestDriver::revealBrowserRow(const QRegularExpression& re) const {
  if (m_main == nullptr || !re.pattern().contains(QLatin1String("Browser "))) {
    return false;
  }
  for (BrowserPanel* browser : m_main->findChildren<BrowserPanel*>()) {
    if (browser->isVisible() && browser->scrollToPlace(re)) {
      return true;
    }
  }
  return false;
}

// A sketch point (mm) in window pixels, from "Sketch view x0,y0 x1,y1 x2,y2"
// (the points (0, 0), (100, 0) and (0, 100)).
bool TestDriver::sketchPoint(double x, double y, QPoint& out) const {
  static const QRegularExpression view(QStringLiteral(
      "Sketch view ([-0-9.]+),([-0-9.]+) ([-0-9.]+),([-0-9.]+) ([-0-9.]+),([-0-9.]+)"));
  QRegularExpressionMatch match;
  if (findLastLine(view, 0, nullptr, &match) < 0) {
    return false;
  }
  const double ox = match.captured(1).toDouble();
  const double oy = match.captured(2).toDouble();
  const double ax = match.captured(3).toDouble();
  const double ay = match.captured(4).toDouble();
  const double bx = match.captured(5).toDouble();
  const double by = match.captured(6).toDouble();
  out = QPoint(qRound(ox + (ax - ox) * x / 100.0 + (bx - ox) * y / 100.0),
               qRound(oy + (ay - oy) * x / 100.0 + (by - oy) * y / 100.0));
  return true;
}

// A drawing sheet's point (mm) in window pixels, from "Drawing sheet view
// x0,y0 x1,y1 x2,y2" (the sheet points (0, 0), (100, 0) and (0, 100);
// mitcad#1841).
bool TestDriver::drawingSheetPoint(double x, double y, QPoint& out) const {
  // The unrounded origin and zoom, logged with the rounded points below: a
  // sheet shown small (a narrow window beside a wide panel) is too few
  // pixels per 100 mm for those to place a click within a pick's reach.
  static const QRegularExpression exact(
      QStringLiteral("^Drawing sheet origin ([-0-9.]+),([-0-9.]+) zoom ([-0-9.]+)"));
  QRegularExpressionMatch found;
  if (findLastLine(exact, 0, nullptr, &found) >= 0) {
    const double zoom = found.captured(3).toDouble();
    out = QPoint(qRound(found.captured(1).toDouble() + x * zoom), qRound(found.captured(2).toDouble() - y * zoom));
    return true;
  }
  static const QRegularExpression view(QStringLiteral(
      "^Drawing sheet view ([-0-9.]+),([-0-9.]+) ([-0-9.]+),([-0-9.]+) ([-0-9.]+),([-0-9.]+)"));
  QRegularExpressionMatch match;
  if (findLastLine(view, 0, nullptr, &match) < 0) {
    return false;
  }
  const double ox = match.captured(1).toDouble();
  const double oy = match.captured(2).toDouble();
  const double ax = match.captured(3).toDouble();
  const double ay = match.captured(4).toDouble();
  const double bx = match.captured(5).toDouble();
  const double by = match.captured(6).toDouble();
  out = QPoint(qRound(ox + (ax - ox) * x / 100.0 + (bx - ox) * y / 100.0),
               qRound(oy + (ay - oy) * x / 100.0 + (by - oy) * y / 100.0));
  return true;
}

// ---------------------------------------------------------------------------
// Windows

// Whether a window is the dialog a script asks for: its title matches, or,
// for a message box, its supplied title, text, or informative text does.
// macOS hides message-box titles, so MitCad's sheets retain theirs separately.
// A window that names its design in a row under its title bar (DesignCueRow,
// used by the Parameters window) also matches as "<title> — <design>", since
// every design's has the same title (mitcad#6769, mitcad#6873).
bool TestDriver::dialogMatches(const QWidget* window, const QRegularExpression& re) {
  const QString title = window->windowTitle();
  if (re.match(title).hasMatch()) {
    return true;
  }
  // The window's own row only: a design's main window has its Parameters
  // window among its children.
  const auto* row = window->findChild<DesignCueRow*>(QString(), Qt::FindDirectChildrenOnly);
  if (row != nullptr &&
      re.match(designCueTitle(title, row->property(kDesignNameProperty).toString())).hasMatch()) {
    return true;
  }
  const auto* box = qobject_cast<const QMessageBox*>(window);
  if (box == nullptr) {
    return false;
  }
  // A message box's question identifies the document even when all its
  // windows share an application title. Native sheets match that text too.
  const QString suppliedTitle = box->property(kMessageBoxTitleProperty).toString();
  return (!suppliedTitle.isEmpty() && re.match(suppliedTitle).hasMatch()) || re.match(box->text()).hasMatch() ||
         re.match(box->informativeText()).hasMatch();
}

bool TestDriver::findMain() {
  // Follow the same active document as the application's menus and MCP.
  // A MainWindow may be embedded in a document frame, so it need not be a
  // top-level widget. Cached controls always belong to the selected one.
  if (WindowManager* manager = WindowManager::instance()) {
    if (MainWindow* current = manager->activeWindow()) {
      if (m_main != current) {
        m_main = current;
        m_viewer.clear();
        m_dialog.clear();
        if (current->usesNativeUi() && mac::test::active()) mac::test::focusMain();
      }
      return true;
    }
  }
  if (!m_main.isNull()) {
    return true;
  }
  const QWidgetList widgets = QApplication::topLevelWidgets();
  for (QWidget* widget : widgets) {
    if (widget->inherits("mitcad::MainWindow")) {
      m_main = widget;
      if (mac::test::active()) {
        mac::test::focusMain();
        return true;
      }
      // Not needed where the window is active already; where it is not (a
      // session without a user at the console), it may help.
      widget->raise();
      widget->activateWindow();
      return true;
    }
  }
  return false;
}

QWidget* TestDriver::targetWindow() const {
  if (!m_dialog.isNull() && m_dialog->isVisible()) {
    return m_dialog.data();
  }
  return m_main.data();
}

// The top-level window that shows the document: its document frame, with
// the frame's menu bar and tab bar above the MainWindow (mitcad#1172), or
// the MainWindow itself where it is a window. Logged places are in its
// coordinates (as the ribbon's are), and so are the points of the steps.
QWidget* TestDriver::topWindow() const {
  return m_main.isNull() ? nullptr : m_main->window();
}

QWidget* TestDriver::viewer() const {
  if (headlessUiTest()) return nullptr;
  if (m_viewer.isNull() && !m_main.isNull()) {
    const QList<QWidget*> children = m_main->findChildren<QWidget*>();
    for (QWidget* child : children) {
      if (child->inherits("mitcad::OcctViewer")) {
        m_viewer = child;
        break;
      }
    }
  }
  return m_viewer.data();
}

bool TestDriver::viewPoint(double xPercent, double yPercent, QPoint& out) const {
  QWidget* view = viewer();
  if (view == nullptr || m_main.isNull()) {
    return false;
  }
  QPoint point(qRound(view->width() * xPercent / 100.0), qRound(view->height() * yPercent / 100.0));
  // A point under the cards over the view (the Floating layout, mitcad#5991)
  // is taken in percent of the room they leave free instead, the part of
  // the view a step written for the Docked layout meant (the shell tests'
  // ui_view_at does the same).
  if (const auto* occt = qobject_cast<const OcctViewer*>(view)) {
    const QRectF free = occt->uncoveredArea();
    if (!free.isEmpty() && free != QRectF(view->rect()) && !free.contains(QPointF(point))) {
      point = QPoint(qRound(free.left() + free.width() * xPercent / 100.0),
                     qRound(free.top() + free.height() * yPercent / 100.0));
    }
  }
  out = view->mapTo(topWindow(), point);
  return true;
}

// The view fitted into the room the cards over it leave now, as a user
// fits it (Fit, F6); false where nothing covers it or Fit is off. Everything
// shown, also while something is selected: Fit fits the selection then
// (mitcad#7650: the face selected filled the view, and the place to click
// on another part stayed out of it).
bool TestDriver::fitBesideCards(const QString& why) {
  auto* view = qobject_cast<OcctViewer*>(viewer());
  auto* fit = m_main != nullptr ? m_main->findChild<QAction*>(QStringLiteral("command_view.fit")) : nullptr;
  if (view == nullptr || fit == nullptr || !fit->isEnabled() || view->uncoveredArea() == QRectF(view->rect())) {
    return false;
  }
  qDebug().noquote() << QStringLiteral("TestDriver: %1: the view fitted into the room they leave").arg(why);
  const auto* window = qobject_cast<const MainWindow*>(m_main.data());
  if (window != nullptr && !window->selection().isEmpty()) {
    view->fitAll();
  } else {
    fit->trigger();
  }
  return true;
}

// Whether a modal dialog other than `window` (and its own children) has the
// input: Qt drops the events for `window` then. A window of its own that
// belongs to the dialog (Preferences' Default Material picker, mitcad#6570)
// is one of its children, as Qt takes it by its transient parent;
// QWidget::isAncestorOf ends at a window's edge, so the parents are walked.
bool TestDriver::isBlocked(const QWidget* window) {
  const QWidget* modal = QApplication::activeModalWidget();
  if (modal == nullptr || window == nullptr || !modal->isVisible()) {
    return false;
  }
  for (const QWidget* widget = window; widget != nullptr; widget = widget->parentWidget()) {
    if (widget == modal) {
      return false;
    }
  }
  return true;
}

QWidget* TestDriver::inputWindow(const Step& step) const {
  const StepSpec* spec = findSpec(step.name);
  if (spec == nullptr) {
    return nullptr;
  }
  if (spec->kind == kInputOfMain) {
    return m_main.data();
  }
  if (spec->kind == kInputOfTarget) {
    return targetWindow();
  }
  return nullptr;
}

bool TestDriver::computing() const {
  const int started = m_started.load();
  return started > m_ended.load() && started != m_ignoreStarted;
}

// ---------------------------------------------------------------------------
// The ticks

void TestDriver::fail(int line, const QString& reason) {
  if (m_finished) {
    return;
  }
  // A driver that fails before its first step (no main window, a script
  // it cannot read) has its start timed here.
  noteStart(QStringLiteral("the application's start to the driver's failure"));
  endStep();
  qCritical().noquote() << QStringLiteral("TestDriver: FAIL line %1: %2").arg(line).arg(reason);
  saveFailurePicture(line);
  leave(1);
}

void TestDriver::noteStart(const QString& what) {
  if (m_startTimed) {
    return;
  }
  m_startTimed = true;
  // The pick place searches before the first step (mitcad#5766): the
  // start's, as a step's are its own.
  const QString searches = PickSearchNotes::take() + StepTimings::take();
  const qint64 since = QDateTime::currentMSecsSinceEpoch() - m_launchedMs;
  if (m_launchedMs > 0 && since > kSlowStepMs) {
    slowStep(m_scriptName + QStringLiteral(":start"), static_cast<double>(since) / 1000.0, what + searches);
  }
}

void TestDriver::noteStep(const QString& note) const {
  if (m_stepStartMs >= 0 && !m_stepNote.contains(note)) {
    m_stepNote += note;
  }
}

void TestDriver::noteSent() const {
  // How long the step waited for its place to be ready (the pick places
  // logged again, the watched timers settled) before its click went out
  // (mitcad#5772): the rest of a slow click step is what the click did.
  if (m_stepStartMs >= 0) {
    const qint64 waited = m_clock.elapsed() - m_stepStartMs;
    noteStep(QStringLiteral(" (the click sent after %1 s)").arg(static_cast<double>(waited) / 1000.0, 0, 'f', 1));
  }
}

void TestDriver::endStep(const QString& note) {
  if (m_stepStartMs < 0) {
    return;
  }
  const qint64 took = m_clock.elapsed() - m_stepStartMs;
  // The pick place searches the step ran (mitcad#5766), taken whatever
  // the step took, so that the next step has only its own.
  // Its timed parts too (mitcad#5772: the design's opening, the joint
  // holder query, a command's pick checks).
  QString parts;
  const QString text = m_stepText + m_stepNote + note + PickSearchNotes::take() + StepTimings::take(&parts);
  if (m_stepParts && !parts.isEmpty()) {
    qDebug().noquote() << QStringLiteral("TestDriver: parts of line %1 (%2): %3")
                              .arg(QString::number(m_stepLine), m_stepText, parts);
  }
  m_stepStartMs = -1;
  m_stepNote.clear();
  if (took > kSlowStepMs) {
    slowStep(m_scriptName + QLatin1Char(':') + QString::number(m_stepLine), static_cast<double>(took) / 1000.0,
             text);
  }
}

void TestDriver::writeStepFile(const QString& content) const {
  if (m_stepFile.isEmpty()) {
    return;
  }
  QFile file(m_stepFile);
  if (file.open(QIODevice::WriteOnly | QIODevice::Truncate)) {
    file.write(content.toUtf8());
  }
}

// A field of the harness's files: no tab or line break inside.
static QString flatField(QString text) {
  text.replace(QLatin1Char('\t'), QLatin1Char(' '));
  text.replace(QLatin1Char('\r'), QLatin1Char(' '));
  text.replace(QLatin1Char('\n'), QLatin1Char(' '));
  return text;
}

void TestDriver::slowStep(const QString& place, double seconds, const QString& text) {
  const QString shown = QString::number(seconds, 'f', 1);
  qDebug().noquote() << QStringLiteral("TestDriver: slow step %1 (%2 s): %3").arg(place, shown, text);
  // The harness's record (tools/ui-test-lib.sh): one line, its fields
  // separated by tabs.
  const QString path = qEnvironmentVariable("MITCAD_TEST_SLOW_LOG");
  if (path.isEmpty()) {
    return;
  }
  QFile file(path);
  if (file.open(QIODevice::WriteOnly | QIODevice::Append)) {
    file.write(QStringLiteral("TestDriver\t%1\t%2\t%3\n").arg(place, shown, flatField(text)).toUtf8());
  }
}

void TestDriver::leave(int code) {
  if (auto* window = qobject_cast<MainWindow*>(m_main.data())) {
    auto& session = window->documentSession();
    if (session.m_testHoldPreview->load() || session.m_testHoldEdit->load() || session.m_testHoldDisplay->load() ||
        session.m_testHoldQuery->load() || session.m_testHoldRead->load()) {
      session.cancelJob();
      session.m_testHoldPreview->store(false);
      session.m_testHoldEdit->store(false);
      session.m_testHoldDisplay->store(false);
      session.m_testHoldQuery->store(false);
      session.m_testHoldRead->store(false);
    }
  }
  QObject::disconnect(m_jobPickConnection);
  m_jobPickLabel.clear();
  QObject::disconnect(m_jobInputConnection);
  m_jobInputLabel.clear();
  QObject::disconnect(m_nativeJobClickConnection);
  m_nativeJobClickLabel.clear();
  QObject::disconnect(m_nativeJobHistoryDragConnection);
  m_nativeJobHistoryDragLabel.clear();
  m_finished = true;
  m_left = true;
  m_exitStatus = code;
  if (m_timer != nullptr) {
    m_timer->stop();
  }
  // When the driver ended the application, for the harness's time of its
  // exit, and no step in progress (mitcad#5740, tools/ui-test-lib.sh).
  if (!m_leftFile.isEmpty()) {
    QFile file(m_leftFile);
    if (file.open(QIODevice::WriteOnly | QIODevice::Truncate)) {
      file.write(QByteArray::number(QDateTime::currentMSecsSinceEpoch()) + '\n');
    }
  }
  writeStepFile(QString());
  // Closes no window (no closeEvent, no question about unsaved work); every
  // event loop that runs, a dialog's too, ends. Before the main event loop
  // runs, main() reads left() instead (mitcad#1933).
  QCoreApplication::exit(code);
}

bool TestDriver::verifyHeadlessCompletion() {
  if (headlessUiTest()) {
    auto* window = qobject_cast<MainWindow*>(m_main.data());
    if (QGuiApplication::platformName() != QStringLiteral("offscreen") || !window ||
        window->usesNativeUi() || window->viewer().context() != nullptr) {
      fail(m_line, QStringLiteral("headless workflow requires Qt offscreen without an OpenGL context"));
      return false;
    }
    QString platformError;
    if (!mac::headlessTestApplicationIsolated(platformError)) {
      fail(m_line, platformError);
      return false;
    }
    qInfo("Headless UI test verified: Qt offscreen without an OpenGL context");
  }
  return true;
}

void TestDriver::finish() {
  if (!verifyHeadlessCompletion()) {
    return;
  }
  if (!m_jobPickLabel.isEmpty()) {
    fail(m_jobPickLine, QStringLiteral("the armed pick's job '%1' never started").arg(m_jobPickLabel));
    return;
  }
  if (!m_jobInputLabel.isEmpty()) {
    fail(m_jobInputLine, QStringLiteral("the armed input's job '%1' never started").arg(m_jobInputLabel));
    return;
  }
  if (!m_nativeJobClickLabel.isEmpty()) {
      fail(m_nativeJobClickLine, QStringLiteral("the armed button's job '%1' never started").arg(m_nativeJobClickLabel));
    return;
  }
  if (!m_nativeJobHistoryDragLabel.isEmpty()) {
    fail(m_nativeJobHistoryDragLine,
         QStringLiteral("the armed native history drag's job '%1' never started").arg(m_nativeJobHistoryDragLabel));
    return;
  }
  if (auto* window = qobject_cast<MainWindow*>(m_main.data())) {
    if (window->documentSession().m_testHoldPreview->load()) {
      fail(m_line, QStringLiteral("the preview worker gate was not released"));
      return;
    }
    if (window->documentSession().m_testHoldEdit->load()) {
      fail(m_line, QStringLiteral("the feature edit worker gate was not released"));
      return;
    }
    if (window->documentSession().m_testHoldDisplay->load()) {
      fail(m_line, QStringLiteral("the display worker gate was not released"));
      return;
    }
    if (window->documentSession().m_testHoldQuery->load()) {
      fail(m_line, QStringLiteral("the query worker gate was not released"));
      return;
    }
    if (window->documentSession().m_testHoldRead->load()) {
      fail(m_line, QStringLiteral("the read worker gate was not released"));
      return;
    }
    if (!window->documentSession().m_testFailCommand.isEmpty()) {
      fail(m_line, QStringLiteral("the armed recovery command '%1' never started")
                       .arg(window->documentSession().m_testFailCommand));
      return;
    }
  }
  endStep();
  if (m_stay) {
    writeStepFile(QString());
    qDebug().noquote() << QStringLiteral("TestDriver: done (%1 steps), staying").arg(m_steps.size());
    m_finished = true;
    if (m_timer != nullptr) {
      m_timer->stop();
    }
    return;
  }
  if (m_stepTimes) {
    qDebug().noquote() << QStringLiteral("TestDriver: time %1 s").arg(static_cast<double>(m_clock.elapsed()) / 1000.0, 0, 'f', 3);
  }
  qDebug().noquote() << QStringLiteral("TestDriver: done (%1 steps)").arg(m_steps.size());
  leave(0);
}

void TestDriver::queue(std::function<void()> action) { m_micro.push_back(std::move(action)); }

void TestDriver::whenReady(std::function<bool()> ready, double seconds, const QString& timeoutMessage,
                           std::function<void()> then, QWidget* gate) {
  m_ready = std::move(ready);
  m_then = std::move(then);
  m_waitLimitMs = static_cast<qint64>(seconds * 1000.0);
  m_waitClock.start();
  m_waitMessage = timeoutMessage;
  m_waitDetail.clear();
  m_failurePictures = nullptr;
  m_waitLine = m_line;
  m_gate = gate;
  m_waiting = true;
  pollWait();
}

void TestDriver::pollWait() {
  if (!m_waiting) {
    return;
  }
  const bool blocked = !m_gate.isNull() && isBlocked(m_gate.data());
  if (!blocked && m_ready()) {
    // Cleared first: what `then` does may run an event loop (a dialog),
    // in which the next steps run.
    const std::function<void()> then = std::move(m_then);
    m_waiting = false;
    m_ready = nullptr;
    m_then = nullptr;
    m_failurePictures = nullptr;
    if (then) {
      then();
    }
    return;
  }
  if (m_waitClock.elapsed() >= m_waitLimitMs) {
    // The step's slow line says that it ran out of its time (mitcad#5740).
    endStep(QStringLiteral(" (reached its limit of %1 s)")
                .arg(QString::number(static_cast<double>(m_waitLimitMs) / 1000.0, 'g', 6)));
    QString why = m_waitMessage;
    if (!m_waitDetail.isEmpty()) {
      why += QStringLiteral(" (%1)").arg(m_waitDetail);
    }
    if (blocked) {
      const QWidget* modal = QApplication::activeModalWidget();
      why += QStringLiteral(" (the window is blocked by the dialog '%1')")
                 .arg(modal != nullptr ? modal->windowTitle() : QString());
    }
    const int line = m_waitLine;
    m_waiting = false;
    fail(line, why);
  }
}

void TestDriver::tick() {
  if (m_finished) {
    return;
  }
  // A step can open a modal dialog, whose event loop runs inside this call,
  // and the steps that close it must run in that loop. Qt does not fire a
  // timer again while its own slot runs (macOS: the dialog's loop then ran
  // without the driver); a restarted timer is a new one that does.
  m_timer->start();
  // No step inside a turn of the event loop that an open's UI-thread part
  // lets happen (mitcad#5372, BusyTurns.hpp): the user's input waits for
  // the design shown, and so does the driver's.
  if (BusyTurns::turning()) {
    return;
  }
  takeRequestedPicture();
  if (!m_error.isEmpty()) {
    fail(m_errorLine, m_error);
    return;
  }
  if (!findMain()) {
    if (m_clock.elapsed() > kNoMainLimitMs) {
      fail(0, QStringLiteral("no main window"));
    }
    return;
  }
  // After a focus change the input waits for the X server's time, which
  // the user's input brings with it (mitcad#4381, TestInputTime): a window
  // that the step's key or click has the application activate is then
  // activated by the server.
  if (!TestInputTime::current()) {
    return;
  }
  const qint64 now = m_clock.elapsed();
  if (!m_micro.empty()) {
    // A step that waits for the model (not a "-now" one) sends its keys and
    // clicks as a person's arrive: not inside a job's wait that keeps the
    // user's input in Qt's queue (TestSync::InputHeld), whose job may have
    // begun after the step was taken (an animation frame's preview). They
    // go once the job ends or its progress dialog shows (mitcad#5991: an
    // Escape stopped an animation inside such a job, and the resumed
    // command's panel read the document the job computed).
    if (m_microKind != kPlain && TestSync::inputHeld()) {
      return;
    }
    // One event of a gesture or key; taken out first, as it may run an
    // event loop.
    const std::function<void()> action = std::move(m_micro.front());
    m_micro.pop_front();
    m_notBefore = now + m_settleMs;
    action();
    return;
  }
  if (m_waiting) {
    pollWait();
    return;
  }
  if (m_next >= m_steps.size()) {
    finish();
    return;
  }
  const Step& step = m_steps[m_next];
  const StepSpec* spec = findSpec(step.name);
  const int kind = spec != nullptr ? spec->kind : kPlain;
  if (kind != kPlain) {
    if (now < m_notBefore) {
      return;
    }
    if (computing()) {
      if (m_busySince < 0) {
        m_busySince = now;
      }
      if (now - m_busySince < kBusyLimitMs) {
        return;
      }
      qWarning().noquote() << QStringLiteral("TestDriver: note: the app was still computing after %1 s")
                                  .arg(kBusyLimitMs / 1000);
      // The wait counts to the step before, which set the work going.
      noteStep(QStringLiteral(" (the next step waited %1 s for the app, which was still computing)")
                   .arg(kBusyLimitMs / 1000));
      m_ignoreStarted = m_started.load();
    }
    m_busySince = -1;
    const QWidget* window = inputWindow(step);
    if (window != nullptr && isBlocked(window)) {
      if (m_blockedSince < 0) {
        m_blockedSince = now;
      }
      if (now - m_blockedSince >= kBlockedLimitMs) {
        const QWidget* modal = QApplication::activeModalWidget();
        noteStep(QStringLiteral(" (then line %1 waited %2 s for a dialog to close: reached its limit)")
                     .arg(step.line)
                     .arg(kBlockedLimitMs / 1000));
        fail(step.line, QStringLiteral("the window is blocked by the dialog '%1'")
                            .arg(modal != nullptr ? modal->windowTitle() : QString()));
      }
      return;
    }
    m_blockedSince = -1;
  }
  // The step is taken before it runs: a dialog it opens runs an event loop
  // in which this function goes on with the following steps.
  ++m_next;
  m_notBefore = now + (kind >= kInputOfTarget ? m_settleMs : 0);
  m_microKind = kind;
  const Step current = step;
  run(current);
}

// ---------------------------------------------------------------------------
// Events

// The keyboard focus that a press gives, as the platform's click gives it
// (mitcad#4695). Qt does it only for spontaneous mouse events
// (QApplication::notify, giveFocusAccordingToFocusPolicy): from the pressed
// widget up to its window, the first enabled one under the point that takes
// the focus on a click (and its focus proxy, if it has one) gets it; a widget
// on the way that has the focus already keeps it. The driver's events are
// sent, not spontaneous, so the driver does it here. For now only for the
// timeline's strip and History list, whose keys (F2, Delete, Ctrl+F) follow a
// click on them, and for any click while the keyboard is in one of them or in
// the Sketch item list that takes their place in a sketch (and their focus
// with it): a click in the 3D view then takes it back, as a person's does, so
// that the view's keys (Extend to Meet's Tab) reach the view again. Elsewhere
// the focus stays where it was, as the other scripts expect.
static bool inDriverClickFocusArea(const QWidget* widget) {
  for (; widget != nullptr && !widget->isWindow(); widget = widget->parentWidget()) {
    const QString name = widget->objectName();
    if (name == QLatin1String("timelineStrip") || name == QLatin1String("timelineHistoryList") ||
        name == QLatin1String("sketchItemList")) {
      return true;
    }
  }
  return false;
}

static bool takesDriverClickFocus(const QWidget* widget) {
  return widget->objectName() == QLatin1String("timelineStrip") ||
         widget->objectName() == QLatin1String("timelineHistoryList") ||
         inDriverClickFocusArea(QApplication::focusWidget());
}

static void giveClickFocus(QWidget* pressed, const QPoint& global) {
  const auto onClick = [](const QWidget* widget) {
    return (widget->focusPolicy() & Qt::ClickFocus) == Qt::ClickFocus;
  };
  for (QWidget* widget = pressed; widget != nullptr; widget = widget->parentWidget()) {
    QWidget* proxy = widget;
    while (proxy->focusProxy() != nullptr) {
      proxy = proxy->focusProxy();
    }
    if (widget->isEnabled() && widget->rect().contains(widget->mapFromGlobal(global)) && onClick(widget) &&
        onClick(proxy)) {
      if (!takesDriverClickFocus(widget)) {
        return;
      }
      // The click activates its window first, as the system does.
      QWidget* window = widget->window();
      if (QApplication::activeWindow() != window) {
        QT_WARNING_PUSH
        QT_WARNING_DISABLE_DEPRECATED
        QApplication::setActiveWindow(window);
        QT_WARNING_POP
      }
      widget->setFocus(Qt::MouseFocusReason);
      return;
    }
    if (widget->isWindow() || proxy->hasFocus()) {
      return;
    }
  }
}

void TestDriver::sendKey(const KeyPress& press) {
  if (mac::test::sendKey(press.key, press.modifiers, press.text)) return;
  QWidget* window = nullptr;
  QWidget* receiver = keyReceiver(window);
  if (receiver == nullptr) {
    return;
  }
  const bool popup = QApplication::activePopupWidget() != nullptr;
  const Qt::KeyboardModifiers modifiers = press.modifiers;
  // A key is a shortcut unless the focused widget takes it (a line edit
  // asks to keep the letters): what the platform does before it delivers
  // a key press.
  QKeyEvent offer(QEvent::ShortcutOverride, press.key, modifiers, press.nativeScanCode, press.nativeVirtualKey, 0,
                  press.text);
  offer.ignore();
  QCoreApplication::sendEvent(receiver, &offer);
  if (!popup && !offer.isAccepted() && triggerShortcut(window, press)) {
    return;
  }
  m_sequenceKeys.clear();
  // The press may delete the widget that takes it (mitcad#3793: Escape in
  // a selected annotation's panel clears the selection and the panel with
  // it): the release then goes where the focus is now, as the platform
  // sends it, and nowhere when nothing takes keys.
  const QPointer<QWidget> pressed(receiver);
  QKeyEvent down(QEvent::KeyPress, press.key, modifiers, press.nativeScanCode, press.nativeVirtualKey, 0, press.text);
  QCoreApplication::sendEvent(receiver, &down);
  QWidget* releaseWindow = nullptr;
  QWidget* released = pressed ? pressed.data() : keyReceiver(releaseWindow);
  if (released == nullptr) {
    return;
  }
  QKeyEvent up(QEvent::KeyRelease, press.key, modifiers, press.nativeScanCode, press.nativeVirtualKey, 0, press.text);
  QCoreApplication::sendEvent(released, &up);
}

// A key held or let go on its own (key-down, key-up, mitcad#1421): its
// shortcut offer and its press, or its release, for the widget with the
// focus; no shortcut is triggered (a modifier alone makes none).
void TestDriver::sendKeyHalf(const KeyPress& press, bool down) {
  QWidget* window = nullptr;
  QWidget* receiver = keyReceiver(window);
  if (receiver == nullptr) {
    return;
  }
  if (down) {
    QKeyEvent offer(QEvent::ShortcutOverride, press.key, press.modifiers, press.text);
    offer.ignore();
    QCoreApplication::sendEvent(receiver, &offer);
    QKeyEvent event(QEvent::KeyPress, press.key, press.modifiers, press.text);
    QCoreApplication::sendEvent(receiver, &event);
  } else {
    QKeyEvent event(QEvent::KeyRelease, press.key, press.modifiers, press.text);
    QCoreApplication::sendEvent(receiver, &event);
  }
}

QWidget* TestDriver::keyReceiver(QWidget*& window) {
  // A widget that grabbed the keyboard (Send Feedback on a Region's overlay,
  // mitcad#2616) takes every key, as Qt delivers the platforms' input.
  if (QWidget* grabber = QWidget::keyboardGrabber(); grabber != nullptr && grabber->isVisible()) {
    window = grabber->window();
    return grabber;
  }
  window = targetWindow();
  if (window == nullptr) {
    return nullptr;
  }
  // The document's MainWindow sits in a document frame (mitcad#1172): the
  // frame is the window the system activates and that hosts the panels.
  QWidget* host = window->window();
  QWidget* popup = QApplication::activePopupWidget();
  QWidget* active = QApplication::activeWindow();
  if (popup == nullptr && active != host && (active == nullptr || GlassCard::keyboardHost(active) != host)) {
    // A window the system did not activate (a session without a user at the
    // console; macOS does not let a process started from a shell take the
    // focus) has no focused widget for Qt: QWidget::hasFocus() is false, and
    // the application's code that checks it (the sketch's value field that
    // selects its live text, so that typing replaces it) acts differently
    // from a window the user sees. Qt's own activation, as QTest does it.
    qWarning().noquote() << QStringLiteral("TestDriver: note: '%1' is not the active window; activated by Qt")
                                .arg(host->windowTitle());
    // QApplication::setActiveWindow is deprecated in favour of
    // QWidget::activateWindow, which asks the system and is what findMain
    // tried; only the former sets Qt's own state without it.
    QT_WARNING_PUSH
    QT_WARNING_DISABLE_DEPRECATED
    QApplication::setActiveWindow(host);
    QT_WARNING_POP
  }
  QWidget* receiver = popup != nullptr ? popup : window;
  QWidget* focused = QApplication::focusWidget();
  if (popup == nullptr && focused != nullptr && GlassCard::keyboardHost(focused) == host) {
    receiver = focused; // in the main window or in one of its panels' windows
  } else if (receiver->focusWidget() != nullptr) {
    receiver = receiver->focusWidget();
  }
  return receiver;
}

// With native glass the floating panels are windows of their own: the one
// that has the position (in the main window's coordinates), if any. A card
// that lets the mouse through (the status pill) has none.
GlassCard* TestDriver::cardAt(const QPoint& windowPos) const {
  QWidget* top = topWindow();
  if (top == nullptr) {
    return nullptr;
  }
  const QPoint global = top->mapToGlobal(windowPos);
  const QList<GlassCard*> cards = top->findChildren<GlassCard*>();
  for (GlassCard* card : cards) {
    if (card->isWindow() && card->isVisible() && !card->testAttribute(Qt::WA_TransparentForMouseEvents) &&
        card->geometry().contains(global)) {
      return card;
    }
  }
  return nullptr;
}

QWidget* TestDriver::pointerWindow() const {
  if (m_pointerWindow && m_pointerWindow->isVisible()) {
    return m_pointerWindow.data();
  }
  return topWindow();
}

// Where the pointer is on the screen, the window under it (mitcad#5878): a
// window of its own that pointer-window chose has tool windows of its own
// over it (a Sketch steps item list over the Timeline's own window, which
// reaches above it), and the design window lies beside and under it.
QWidget* TestDriver::pointerWindowAt(const QPoint& windowPos) const {
  QWidget* top = topWindow();
  QWidget* reference = pointerWindow();
  if (reference == nullptr || reference == top) {
    GlassCard* card = cardAt(windowPos);
    return card != nullptr ? static_cast<QWidget*>(card) : top;
  }
  const QPoint global = reference->mapToGlobal(windowPos);
  const auto takes = [&global](const QWidget* window) {
    return window != nullptr && window->isVisible() && !window->testAttribute(Qt::WA_TransparentForMouseEvents) &&
           window->geometry().contains(global);
  };
  const QList<QWidget*> windows = QApplication::topLevelWidgets();
  for (QWidget* window : windows) {
    if (window != reference && window->windowType() == Qt::Tool && window->parentWidget() != nullptr &&
        window->parentWidget()->window() == reference && takes(window)) {
      return window;
    }
  }
  if (takes(reference)) {
    return reference;
  }
  if (takes(top)) {
    GlassCard* card = cardAt(top->mapFromGlobal(global));
    return card != nullptr ? static_cast<QWidget*>(card) : top;
  }
  return reference;
}

// What a platform's key handling does for a shortcut: the enabled action,
// QShortcut or button mnemonic of the window that has it. Only those of
// widgets that are shown, as Qt takes them (mitcad#6770): the target may be
// the frame of several designs in tabs (after focus-widget), and a hidden
// tab's design has the same keys.
bool TestDriver::triggerShortcut(QWidget* window, const KeyPress& press) {
  const Qt::KeyboardModifiers modifiers = press.modifiers & ~Qt::KeypadModifier;
  const QKeyCombination key(modifiers, static_cast<Qt::Key>(press.key));
  // A sequence begun in another window does not go on in this one.
  if (!m_sequenceKeys.isEmpty() && m_sequenceWindow.data() != window) {
    dropSequence(QStringLiteral("another window"));
  }
  QList<QWidget*> widgets = window->findChildren<QWidget*>();
  widgets.prepend(window);
  // What had the key but is not shown, noted when nothing else takes it: a
  // script that counted on it then says why its key did nothing.
  QString notShown;
  // As Qt's shortcut map: the keys so far and this one; a key that
  // continues no sequence is tried again on its own.
  for (int attempt = 0; attempt < 2; ++attempt) {
    QList<QKeyCombination> keys = m_sequenceKeys;
    keys.append(key);
    while (keys.size() > 4) keys.removeFirst();
    const QKeySequence wanted(keys.value(0), keys.value(1, QKeyCombination::fromCombined(0)),
                              keys.value(2, QKeyCombination::fromCombined(0)),
                              keys.value(3, QKeyCombination::fromCombined(0)));
    bool partial = false;
    for (QWidget* widget : std::as_const(widgets)) {
      const QList<QAction*> actions = widget->actions();
      for (QAction* action : actions) {
        if (!action->isEnabled() || !action->isVisible() || action->shortcutContext() == Qt::WidgetShortcut ||
            action->shortcutContext() == Qt::WidgetWithChildrenShortcut) {
          continue;
        }
        const QList<QKeySequence> shortcuts = action->shortcuts();
        const bool ends = shortcuts.contains(wanted);
        const bool begins =
            !ends && std::any_of(shortcuts.begin(), shortcuts.end(), [&wanted](const QKeySequence& shortcut) {
              return wanted.matches(shortcut) == QKeySequence::PartialMatch;
            });
        if (!ends && !begins) {
          continue;
        }
        if (!shownForShortcuts(action)) {
          notShown = action->objectName().isEmpty() ? action->text() : action->objectName();
          continue;
        }
        if (ends) {
          m_sequenceKeys.clear();
          if (action->objectName().startsWith(QLatin1String("command_"))) {
            // The event Qt's shortcut map sends, by which the registry knows
            // a key from a click (CommandRegistry::eventFilter, mitcad#7828).
            QShortcutEvent pressed(wanted, 0);
            QCoreApplication::sendEvent(action, &pressed);
          } else {
            action->trigger();
          }
          return true;
        }
        partial = true;
      }
    }
    const QList<QShortcut*> shortcuts = window->findChildren<QShortcut*>();
    for (QShortcut* shortcut : shortcuts) {
      if (shortcut->isEnabled() && shortcut->context() != Qt::WidgetShortcut &&
          shortcut->context() != Qt::WidgetWithChildrenShortcut && shortcut->key() == wanted) {
        if (!shownForShortcuts(shortcut)) {
          notShown = QStringLiteral("a shortcut of '%1'").arg(shortcut->parent()->objectName());
          continue;
        }
        m_sequenceKeys.clear();
        emit shortcut->activated();
        return true;
      }
    }
    if (keys.size() == 1) {
      const QList<QAbstractButton*> buttons = window->findChildren<QAbstractButton*>();
      for (QAbstractButton* button : buttons) {
        if (button->isEnabled() && button->isVisibleTo(window) && !button->shortcut().isEmpty() &&
            button->shortcut() == wanted) {
          m_sequenceKeys.clear();
          button->click();
          return true;
        }
      }
    }
    if (partial) {
      // The start of a sequence: Qt keeps the key and waits for the next.
      m_sequenceKeys = keys;
      m_sequenceWindow = window;
      qDebug().noquote() << QStringLiteral("TestDriver: key sequence so far: %1")
                                .arg(wanted.toString(QKeySequence::PortableText));
      return true;
    }
    const bool started = !m_sequenceKeys.isEmpty();
    m_sequenceKeys.clear();
    if (!started) {
      break;
    }
  }
#ifdef Q_OS_MACOS
  // AppKit dispatches the global menu's Close even when a Qt tool window is key.
  if (window != m_main.data() && m_main) {
    if (auto* close = m_main->findChild<QAction*>(QStringLiteral("command_file.close"));
        close && close->isEnabled() && close->shortcuts().contains(QKeySequence(key))) {
      close->trigger();
      return true;
    }
  }
#endif
  if (!notShown.isEmpty()) {
    qDebug().noquote() << QStringLiteral("TestDriver: key %1: only what is not shown has it (%2)")
                              .arg(QKeySequence(key).toString(QKeySequence::PortableText), notShown);
  }
  return false;
}

void TestDriver::dropSequence(const QString& why) {
  if (m_sequenceKeys.isEmpty()) return;
  const QKeySequence started(m_sequenceKeys.value(0), m_sequenceKeys.value(1, QKeyCombination::fromCombined(0)),
                             m_sequenceKeys.value(2, QKeyCombination::fromCombined(0)),
                             m_sequenceKeys.value(3, QKeyCombination::fromCombined(0)));
  qDebug().noquote() << QStringLiteral("TestDriver: key sequence dropped: %1 (%2)")
                            .arg(started.toString(QKeySequence::PortableText), why);
  m_sequenceKeys.clear();
  m_sequenceWindow.clear();
}

void TestDriver::sendText(const QString& text) {
  // Typed text is text, not the rest of a started sequence (mitcad#2096).
  dropSequence(QStringLiteral("typed text"));
  // Evidence for a run that cannot be watched (0.80.0's macOS gate, sketch3d
  // line 629: a value typed after a click on a 3D Sketch Palette field never
  // reached it): text typed after a click on a line edit that goes to
  // another widget is noted, with Qt's key receiver and the window Qt
  // has active, and whether the macOS path inserted it into the first
  // responder of its own target window. Nothing is changed.
  QString note;
  if (auto* pressed = qobject_cast<QLineEdit*>(m_lastPressed.data()); pressed != nullptr && pressed->isVisible()) {
    // Read only: keyReceiver() would activate a window, which changes the run.
    QWidget* receiver = QApplication::activePopupWidget();
    if (receiver == nullptr) receiver = QApplication::focusWidget();
    if (receiver != pressed) {
      const QWidget* active = QApplication::activeWindow();
      note = QStringLiteral("TestDriver: note: '%1' typed after a click on '%2' while Qt's keys go to %3 '%4'; "
                            "the field has the focus: %5; active window: %6 '%7'; sent natively: ")
                 .arg(text, pressed->objectName(),
                      receiver != nullptr ? QString::fromLatin1(receiver->metaObject()->className())
                                          : QStringLiteral("nothing"),
                      receiver != nullptr ? receiver->objectName() : QString(),
                      pressed->hasFocus() ? QStringLiteral("yes") : QStringLiteral("no"),
                      active != nullptr ? QString::fromLatin1(active->metaObject()->className())
                                        : QStringLiteral("none"),
                      active != nullptr ? active->objectName() : QString());
    }
  }
  const bool native = mac::test::sendText(text);
  if (!note.isEmpty()) qInfo().noquote() << note + (native ? QStringLiteral("yes") : QStringLiteral("no"));
  if (native) return;
  for (const QChar c : text) {
    KeyPress press;
    press.text = QString(c);
    const ushort code = c.unicode();
    if (code < 0x80 && c.isLetter()) {
      press.key = static_cast<int>(Qt::Key_A) + (c.toUpper().unicode() - 'A');
      if (c.isUpper()) {
        press.modifiers = Qt::ShiftModifier;
      }
    } else if (code >= 0x20 && code < 0x7f) {
      press.key = code;
    } else {
      press.key = Qt::Key_unknown;
    }
    sendKey(press);
  }
}

void TestDriver::sendMouse(QEvent::Type kind, const QPoint& windowPos, Qt::MouseButton button, Qt::MouseButtons buttons,
                           Qt::KeyboardModifiers modifiers) {
  // The places are in pointer-window's window's coordinates (mitcad#5878),
  // else in the top window's.
  QWidget* top = pointerWindow();
  if (top == nullptr) {
    return;
  }
  // A widget that grabbed the mouse (Send Feedback on a Region's overlay,
  // mitcad#2616) takes every mouse event wherever it is, as Qt delivers the
  // platforms' input.
  if (QWidget* grabber = QWidget::mouseGrabber(); grabber != nullptr && grabber->isVisible()) {
    const QPoint global = top->mapToGlobal(windowPos);
    QMouseEvent event(kind, QPointF(grabber->mapFromGlobal(global)), QPointF(grabber->window()->mapFromGlobal(global)),
                      QPointF(global), button, buttons, modifiers, QPointingDevice::primaryPointingDevice());
    QCoreApplication::sendEvent(grabber, &event);
    return;
  }
  const bool pressing = kind == QEvent::MouseButtonPress || kind == QEvent::MouseButtonDblClick;
  // A position over a panel's window is for that window (a press gives it
  // the keys, as a click does).
  QWidget* window = top;
  QWidget* target = pressing ? nullptr : m_grab.data();
  if (target == nullptr) {
    // A native glass card's window, or with pointer-window a tool window
    // over that window or the design window beside it (mitcad#5878).
    window = pointerWindowAt(windowPos);
    const QPoint inWindow = window->mapFromGlobal(top->mapToGlobal(windowPos));
    target = window->childAt(inWindow);
    if (target == nullptr) {
      target = window;
    }
  } else {
    window = target->window();
  }
  // Posted input has no system cursor transition. A move from the view
  // to a floating card must leave the old receiver and its ancestors, as
  // real pointer input does: otherwise a drawing tool keeps snapping to
  // the place the pointer left while values are typed in the card.
  if (kind == QEvent::MouseMove && buttons == Qt::NoButton && !m_grab) {
    const QPointer<QWidget> nextTarget(target);
    const QPointer<QWidget> nextWindow(window);
    QPointer<QWidget> previous = m_pointerTarget;
    m_pointerTarget = nextTarget;
    while (previous && nextTarget && previous != nextTarget && !previous->isAncestorOf(nextTarget)) {
      const QPointer<QWidget> parent(previous->parentWidget());
      QEvent leave(QEvent::Leave);
      QCoreApplication::sendEvent(previous, &leave);
      previous = parent;
    }
    if (!nextTarget || !nextWindow) {
      return;
    }
  }
  if (pressing) {
    m_grab = target;
    m_lastPressed = target;
    QWidget* active = QApplication::activeWindow();
    if (active != window && (qobject_cast<GlassCard*>(window) != nullptr || qobject_cast<GlassCard*>(active) != nullptr)) {
      QT_WARNING_PUSH
      QT_WARNING_DISABLE_DEPRECATED
      QApplication::setActiveWindow(window); // as the system does for a click
      QT_WARNING_POP
    }
    // The focus before the press reaches the widget, as Qt gives it.
    giveClickFocus(target, top->mapToGlobal(windowPos));
  }
  const QPoint global = top->mapToGlobal(windowPos);
  const QPoint local = target->mapFromGlobal(global);
  QMouseEvent event(kind, QPointF(local), QPointF(window->mapFromGlobal(global)), QPointF(global), button, buttons,
                    modifiers, QPointingDevice::primaryPointingDevice());
  QCoreApplication::sendEvent(target, &event);
  if (kind == QEvent::MouseButtonRelease && buttons == Qt::NoButton) {
    m_grab = nullptr;
  }
}

void TestDriver::queueClick(const QPoint& at, Qt::MouseButton button, Qt::KeyboardModifiers modifiers, int clicks) {
  queue([this, at, modifiers] { sendMouse(QEvent::MouseMove, at, Qt::NoButton, Qt::NoButton, modifiers); });
  for (int i = 0; i < clicks; ++i) {
    const QEvent::Type press = i == 0 ? QEvent::MouseButtonPress : QEvent::MouseButtonDblClick;
    queue([this, press, at, button, modifiers] { sendMouse(press, at, button, button, modifiers); });
    queue([this, at, button, modifiers] { sendMouse(QEvent::MouseButtonRelease, at, button, Qt::NoButton, modifiers); });
  }
}

// Whether a logged place is one whose newest line a click takes right before
// its press: the Start page's ("Start page community chip All at x,y") and
// the Timeline's History list's ("History group Start arrow at x,y").
static bool followsItsLog(const QString& logged) {
  return logged.startsWith(QLatin1String("Start page ")) || logged.startsWith(QLatin1String("History "));
}

// A click on a widget that a logged line names and that was found where
// it is now (revealedPanelPlace: a 3D Sketch Palette field or control, a
// panel row or palette box scrolled into view): aimed at again right
// before the move and the first press, as a person aims where the widget
// is. For buttons, the release follows the control too. A fading hint
// can free the message band's row between pointer events (mitcad#3203),
// and the scrolled Command card's rows move down with the room it gains (0.81.0
// on macOS, sketch3d line 640: the hint faded after the step read
// Center Diameter Circle's Radius at 1134,625, the field moved to
// 1134,677, the press toggled Show Handles there and the typed 8 went
// nowhere). Where nothing moved, the point is the one read.
// A place of the Start page is the one its page logged last under the same
// name: the page is laid out again in the room a fading message gives back,
// and a scrolled one moves (mitcad#7649: in a 1024 x 768 screen on Windows
// the click on a tag's chip fell beside it). So is one of the History list,
// which shares its column with the Browser: a fading "Done." gave the column
// its room back between the reading and the press, and the click on a group's
// arrow reached the row above it (mitcad#7667).
void TestDriver::queueClickFollowing(const QString& logged, const QPoint& at, Qt::MouseButton button,
                                     Qt::KeyboardModifiers modifiers, int clicks) {
  const auto point = std::make_shared<QPoint>(at);
  QRegularExpression page;
  if (followsItsLog(logged)) {
    page.setPattern(QStringLiteral("^%1 at -?[0-9]")
                        .arg(QRegularExpression::escape(logged.left(logged.lastIndexOf(QLatin1String(" at "))))));
  }
  const auto aim = [this, logged, page, point] {
    QPoint now = *point;
    if (page.pattern().isEmpty() ? revealedPanelPlace(m_main, topWindow(), logged, now) : loggedPoint(page, 0, now)) {
      *point = now;
    }
  };
  // (A Sketch Palette button too, whose rows can move under the pointer,
  // mitcad#5508.)
  static const QRegularExpression movingButton(
      QStringLiteral("^(?:Panel .* (?:button_\\S+|OK)|3D sketch control .+|Palette \\S+|Start page .+|History .+) at "));
  const bool reaimRelease = movingButton.match(logged).hasMatch();
  queue([this, aim, point, modifiers] {
    aim();
    sendMouse(QEvent::MouseMove, *point, Qt::NoButton, Qt::NoButton, modifiers);
  });
  for (int i = 0; i < clicks; ++i) {
    const QEvent::Type press = i == 0 ? QEvent::MouseButtonPress : QEvent::MouseButtonDblClick;
    queue([this, aim, point, press, button, modifiers] {
      if (press == QEvent::MouseButtonPress) {
        aim();
      }
      sendMouse(press, *point, button, button, modifiers);
    });
    // Aim at the button again for the release: the message band's row
    // freed between the press and the release moves a Command card
    // scrolled to its end, and a release off the button is no click
    // (0.83.0 on Windows: Joint's Play moved from 968,581 to 968,633).
    queue([this, aim, point, button, modifiers, reaimRelease] {
      if (reaimRelease) {
        aim();
      }
      sendMouse(QEvent::MouseButtonRelease, *point, button, Qt::NoButton, modifiers);
    });
  }
}

// A click at a drawing sheet's point (mm), aimed again right before the move
// and the first press: in the Floating layout a fading hint gives the message
// band's room back to the sheet, which is fitted anew between the pointer
// events, and the point first read then lies elsewhere on it (mitcad#7356).
void TestDriver::queueSheetClick(double x, double y, const QPoint& at, Qt::MouseButton button,
                                 Qt::KeyboardModifiers modifiers, int clicks) {
  const auto point = std::make_shared<QPoint>(at);
  queue([this, x, y, point, modifiers] {
    drawingSheetPoint(x, y, *point);
    sendMouse(QEvent::MouseMove, *point, Qt::NoButton, Qt::NoButton, modifiers);
  });
  for (int i = 0; i < clicks; ++i) {
    const QEvent::Type press = i == 0 ? QEvent::MouseButtonPress : QEvent::MouseButtonDblClick;
    queue([this, x, y, point, press, button, modifiers] {
      if (press == QEvent::MouseButtonPress) {
        drawingSheetPoint(x, y, *point);
      }
      sendMouse(press, *point, button, button, modifiers);
    });
    queue([this, point, button, modifiers] {
      sendMouse(QEvent::MouseButtonRelease, *point, button, Qt::NoButton, modifiers);
    });
  }
}

void TestDriver::queueDialogClick(const QPoint& at, int clicks, Qt::KeyboardModifiers modifiers) {
  const QPointer<QWidget> window(targetWindow());
  if (!window || window == m_main) {
    fail(m_line, QStringLiteral("dialog pointer input requires focus-dialog"));
    return;
  }
  const QPoint global = topWindow()->mapToGlobal(at);
  const QPoint inWindow = window->mapFromGlobal(global);
  const QPointer<QWidget> receiver(window->childAt(inWindow));
  if (!receiver || !receiver->isVisible()) {
    fail(m_line, QStringLiteral("logged dialog point is outside its visible controls"));
    return;
  }
  const auto send = [window, receiver, global, modifiers](QEvent::Type type) {
    if (!window || !receiver) return;
    const bool released = type == QEvent::MouseButtonRelease;
    const bool moved = type == QEvent::MouseMove;
    QMouseEvent event(type, receiver->mapFromGlobal(global), window->mapFromGlobal(global), global,
                      moved ? Qt::NoButton : Qt::LeftButton,
                      moved || released ? Qt::NoButton : Qt::LeftButton, modifiers);
    QCoreApplication::sendEvent(receiver, &event);
  };
  queue([send] { send(QEvent::MouseMove); });
  for (int i = 0; i < clicks; ++i) {
    queue([send, i] { send(i == 0 ? QEvent::MouseButtonPress : QEvent::MouseButtonDblClick); });
    queue([send] { send(QEvent::MouseButtonRelease); });
  }
}

void TestDriver::queueDialogDrag(const QPoint& from, const QPoint& to) {
  const QPointer<QWidget> window(targetWindow());
  if (!window || window == m_main) {
    fail(m_line, QStringLiteral("dialog pointer input requires focus-dialog"));
    return;
  }
  const QPoint start = topWindow()->mapToGlobal(from);
  const QPoint end = topWindow()->mapToGlobal(to);
  const QPointer<QWidget> receiver(window->childAt(window->mapFromGlobal(start)));
  if (!receiver || !receiver->isVisible()) {
    fail(m_line, QStringLiteral("logged dialog point is outside its visible controls"));
    return;
  }
  const auto send = [window, receiver](QEvent::Type type, const QPoint& global, Qt::MouseButton button,
                                       Qt::MouseButtons buttons) {
    if (!window || !receiver) return;
    QMouseEvent event(type, receiver->mapFromGlobal(global), window->mapFromGlobal(global), global, button, buttons,
                      Qt::NoModifier);
    QCoreApplication::sendEvent(receiver, &event);
  };
  queue([send, start] { send(QEvent::MouseMove, start, Qt::NoButton, Qt::NoButton); });
  queue([send, start] { send(QEvent::MouseButtonPress, start, Qt::LeftButton, Qt::LeftButton); });
  for (int i = 1; i <= kDragSteps; ++i) {
    const QPoint at(start.x() + (end.x() - start.x()) * i / kDragSteps,
                    start.y() + (end.y() - start.y()) * i / kDragSteps);
    queue([send, at] { send(QEvent::MouseMove, at, Qt::NoButton, Qt::LeftButton); });
  }
  queue([] {}); // a pause before the button goes up
  queue([send, end] { send(QEvent::MouseButtonRelease, end, Qt::LeftButton, Qt::NoButton); });
}

void TestDriver::queueDrag(const QPoint& from, const QPoint& to, Qt::MouseButton button, Qt::KeyboardModifiers modifiers) {
  const int requested = qEnvironmentVariableIntValue("MITCAD_TEST_DRAG_STEPS");
  const int steps = requested > 0 ? std::clamp(requested, 4, 1000) : kDragSteps;
  const int pause = std::clamp(qEnvironmentVariableIntValue("MITCAD_TEST_DRAG_PAUSE_TICKS"), 0, 1000);
  const bool waitPreview = qEnvironmentVariableIntValue("MITCAD_TEST_DRAG_WAIT_PREVIEW") == 1;
  queue([this, from, modifiers] { sendMouse(QEvent::MouseMove, from, Qt::NoButton, Qt::NoButton, modifiers); });
  auto clock = std::make_shared<QElapsedTimer>();
  auto gestureStart = std::make_shared<int>(0);
  queue([this, from, button, modifiers, clock, requested, gestureStart] {
    if (requested > 0) { qInfo("Held drag: begin"); clock->start(); }
    *gestureStart = lineCount();
    sendMouse(QEvent::MouseButtonPress, from, button, button, modifiers);
  });
  for (int i = 1; i <= steps; ++i) {
    if (requested > 0 && i == steps / 2) {
      queue([] { qInfo("Held drag: pause"); });
      for (int tick = 0; tick < pause; ++tick) { queue([] {}); }
      queue([] { qInfo("Held drag: resumed"); });
    }
    const QPoint at(from.x() + (to.x() - from.x()) * i / steps, from.y() + (to.y() - from.y()) * i / steps);
    queue([this, at, button, modifiers] { sendMouse(QEvent::MouseMove, at, Qt::NoButton, button, modifiers); });
  }
  queue([] {}); // a pause before the button goes up
  queue([] {});
  const auto release = [this, to, button, modifiers, clock, requested, steps, waitPreview] {
    if (waitPreview) { qInfo("Held drag: exact preview available before release"); }
    sendMouse(QEvent::MouseButtonRelease, to, button, Qt::NoButton, modifiers);
    if (requested > 0) { qInfo() << "Held drag: end, delivered=" << steps << "elapsed_ms=" << clock->elapsed(); }
  };
  queue([this, waitPreview, gestureStart, release] {
    if (!waitPreview) { release(); return; }
    // The final micro-event owns release: wait ticks keep processing the
    // worker completion and paints without delivering another move. Only
    // a solid installed during this gesture counts, never an older preview.
    const QRegularExpression installed(QStringLiteral("^Preview installed: .+, dragging=1$"));
    whenReady([this, installed, gestureStart] { return findLine(installed, *gestureStart) >= 0; },
              6, QStringLiteral("no exact preview was installed while the mouse button was held"), release);
  });
}

void TestDriver::queueHoldRelease(const QPoint& at, int since, qint64 limitMs, std::shared_ptr<QElapsedTimer> held) {
  queue([this, at, since, limitMs, held] {
    // Held until the view opened its list (or long enough that it would
    // have), then let go where it was pressed.
    whenReady(
        [this, since, limitMs, held] {
          static const QRegularExpression opened(QStringLiteral("^(?:Pick|Drawing pick) list at "));
          return findLine(opened, since) >= 0 || held->elapsed() >= limitMs;
        },
        static_cast<double>(limitMs) / 1000.0 + 3.0, QStringLiteral("the held press was not let go"),
        [this, at] { sendMouse(QEvent::MouseButtonRelease, at, Qt::LeftButton, Qt::NoButton, Qt::NoModifier); });
  });
}

void TestDriver::sendWheel(const QPoint& windowPos, int notches, Qt::KeyboardModifiers modifiers) {
  QWidget* top = topWindow();
  if (top == nullptr) {
    return;
  }
  const QPoint global = top->mapToGlobal(windowPos);
  QWidget* window = cardAt(windowPos);
  if (window == nullptr) {
    window = top;
  }
  QWidget* target = window->childAt(window->mapFromGlobal(global));
  if (target == nullptr) {
    target = window;
  }
  sendWheelTo(target, global, notches, modifiers);
}

void TestDriver::sendWheelTo(QWidget* target, const QPoint& global, int notches, Qt::KeyboardModifiers modifiers) {
  // A wheel the widget under the pointer leaves goes on to its parents, as
  // the user's does: Qt passes it on only for the system's own events, not
  // for one sent, so the driver does it here. (The 3D Sketch Palette's
  // buttons leave it to the card's scroll area, which scrolls; sent to the
  // button alone it scrolled nothing, mitcad#1652.)
  for (QWidget* w = target; w != nullptr; w = w->parentWidget()) {
    QWheelEvent event(QPointF(w->mapFromGlobal(global)), QPointF(global), QPoint(), QPoint(0, 120 * notches),
                      Qt::NoButton, modifiers, Qt::NoScrollPhase, false);
    event.ignore();
    QCoreApplication::sendEvent(w, &event);
    if (event.isAccepted() || w->isWindow() || w->testAttribute(Qt::WA_NoMousePropagation)) {
      break;
    }
  }
}

bool TestDriver::saveScreenshot(const QString& path, bool viewOnly, QWidget* crop) {
  QDir().mkpath(QFileInfo(path).absolutePath());
  QOpenGLWidget* gl = qobject_cast<QOpenGLWidget*>(viewer());
  if (viewOnly) {
    // What --screenshot saves.
    return gl != nullptr && gl->grabFramebuffer().save(path);
  }
  if (mac::test::active()) return crop == nullptr && mac::test::screenshot(path, gl);
  QWidget* top = m_main ? m_main->window() : nullptr;
  if (top == nullptr) {
    return false;
  }
  QPixmap shot = top->grab();
  if (gl != nullptr) {
    // The window's grab may lack what the view draws with OpenGL: put the
    // view's framebuffer in, and the widgets over it (the orientation
    // cube's buttons, the sketch overlay) again.
    const QImage frame = gl->grabFramebuffer();
    if (!frame.isNull()) {
      QPainter painter(&shot);
      painter.drawImage(QRect(gl->mapTo(top, QPoint(0, 0)), gl->size()), frame);
      const QList<QWidget*> overlays = gl->findChildren<QWidget*>(Qt::FindDirectChildrenOnly);
      for (QWidget* overlay : overlays) {
        if (overlay->isVisibleTo(gl)) {
          overlay->render(&painter, overlay->mapTo(top, QPoint(0, 0)), QRegion(), QWidget::DrawChildren);
        }
      }
      // Floating chrome: the cards (and their shadows) are siblings of the
      // area the view stands in (ViewPanes, mitcad#7663), stacked over it.
      for (QWidget* self = gl; self != nullptr && self->parentWidget() != nullptr; self = ViewPanes::of(self)) {
        QWidget* parent = self->parentWidget();
        bool above = false;
        for (QObject* child : parent->children()) {
          auto* widget = qobject_cast<QWidget*>(child);
          if (widget == self) {
            above = true;
          } else if (above && widget != nullptr && widget->isVisibleTo(parent) && !widget->isWindow()) {
            widget->render(&painter, widget->mapTo(top, QPoint(0, 0)), QRegion(), QWidget::DrawChildren);
          }
        }
      }
      painter.end();
    }
  }
  if (!shot.isNull()) {
    // Native glass: the panels are windows over this one (without the
    // glass, which only the window server draws: screenshot-screen).
    QPainter painter(&shot);
    const QList<GlassCard*> cards = top->findChildren<GlassCard*>();
    for (GlassCard* card : cards) {
      if (card->isWindow() && card->isVisible()) {
        painter.drawPixmap(top->mapFromGlobal(card->geometry().topLeft()), card->grab());
      }
    }
    // An open popup menu (the view's context menu, mitcad#1713's review
    // shots): a window of its own over this one, drawn at its place; a
    // submenu with the menus it was opened from under it (mitcad#5577).
    for (QWidget* popup : openPopups()) {
      painter.drawPixmap(top->mapFromGlobal(popup->geometry().topLeft()), popup->grab());
    }
  }
  if (crop != nullptr && !shot.isNull()) {
    // Cut to the widget, whatever window it is in (a card's or the main
    // window's), in the shot's device pixels.
    const QRect area =
        QRect(top->mapFromGlobal(crop->mapToGlobal(QPoint(0, 0))), crop->size()).intersected(top->rect());
    if (area.isEmpty()) {
      return false;
    }
    const qreal scale = shot.devicePixelRatio();
    shot = shot.copy(QRectF(QPointF(area.topLeft()) * scale, QSizeF(area.size()) * scale).toAlignedRect());
  }
  return shot.save(path);
}

bool TestDriver::saveHeadlessScreen(const QString& path) const {
  int count = 0;
  const QImage image = topLevelWindowsImage(&count);
  if (image.isNull()) return false;
  qDebug().noquote() << QStringLiteral("TestDriver: headless screen capture of %1 Qt windows, %2x%3")
                            .arg(count).arg(image.width()).arg(image.height());
  return image.save(path);
}

QImage TestDriver::topLevelWindowsImage(int* count) const {
  // The visible top-level Qt windows at their places on the offscreen
  // screen: the main window first, then tool windows and dialogs, popups
  // last, as the window server would stack them.
  QList<QWidget*> windows;
  for (QWidget* widget : QApplication::topLevelWidgets()) {
    if (widget->isVisible() && !widget->size().isEmpty()) windows << widget;
  }
  const auto rank = [this](const QWidget* widget) {
    if (widget == m_main.data()) return 0;
    if (widget->windowType() == Qt::Popup || widget->windowType() == Qt::ToolTip) return 2;
    return 1;
  };
  std::stable_sort(windows.begin(), windows.end(),
                   [&rank](const QWidget* a, const QWidget* b) { return rank(a) < rank(b); });
  QRect bounds;
  for (const QWidget* window : windows) bounds |= window->frameGeometry();
  if (windows.isEmpty() || bounds.isEmpty()) return QImage();
  QImage image(bounds.size(), QImage::Format_ARGB32_Premultiplied);
  image.fill(Qt::transparent);
  QPainter painter(&image);
  for (QWidget* window : windows) {
    painter.drawPixmap(window->geometry().topLeft() - bounds.topLeft(), window->grab());
  }
  painter.end();
  if (count != nullptr) *count = static_cast<int>(windows.size());
  return image;
}

namespace {

// A failure picture's most bytes (mitcad#5742: about 300 kB each, kept like
// the other check logs).
constexpr qsizetype kFailurePictureBytes = 300000;

// Whether every pixel of a 32-bit picture has the same color: what a
// session without a desktop gives for its screen (Windows' session 0, where
// the tests run over SSH; mitcad#5743), not a screen that was read.
bool oneColor(const QImage& image) {
  const QRgb first = image.pixel(0, 0);
  for (int y = 0; y < image.height(); ++y) {
    const QRgb* row = reinterpret_cast<const QRgb*>(image.constScanLine(y));
    if (std::any_of(row, row + image.width(), [first](QRgb pixel) { return pixel != first; })) return false;
  }
  return true;
}

// Every screen of the display as it shows now, each at its place in the
// virtual desktop: the test display's whole screen, the 3D view's frame
// with the windows over it as the window system composed them. Null when
// no screen could be read (Wayland, a session without a desktop, a system
// that refuses it).
QImage screensImage() {
  const QList<QScreen*> screens = QGuiApplication::screens();
  QRect bounds;
  qreal ratio = 1.0;
  for (const QScreen* screen : screens) {
    bounds |= screen->geometry();
    ratio = std::max(ratio, screen->devicePixelRatio());
  }
  if (bounds.isEmpty()) return QImage();
  QImage image((QSizeF(bounds.size()) * ratio).toSize(), QImage::Format_RGB32);
  image.setDevicePixelRatio(ratio);
  image.fill(Qt::black);
  QPainter painter(&image);
  bool read = false;
  for (QScreen* screen : screens) {
    const QPixmap shot = screen->grabWindow(0);
    if (shot.isNull()) continue;
    painter.drawPixmap(QRectF(QPointF(screen->geometry().topLeft() - bounds.topLeft()), QSizeF(screen->size())), shot,
                       QRectF(shot.rect()));
    read = true;
  }
  painter.end();
  return read && !oneColor(image) ? image : QImage();
}

// The picture as PNG of at most kFailurePictureBytes: at its full size when
// that fits, else smaller by steps of three quarters. `size` is what was
// written.
QByteArray failurePicturePng(QImage image, QSize& size) {
  image = image.convertToFormat(image.hasAlphaChannel() ? QImage::Format_ARGB32 : QImage::Format_RGB888);
  for (;;) {
    QByteArray bytes;
    QBuffer buffer(&bytes);
    buffer.open(QIODevice::WriteOnly);
    // Quality 0: the PNG writer's strongest compression.
    if (!image.save(&buffer, "PNG", 0)) return QByteArray();
    if (bytes.size() <= kFailurePictureBytes || image.width() < 320 || image.height() < 200) {
      size = image.size();
      return bytes;
    }
    image = image.scaled(image.size() * 0.75, Qt::IgnoreAspectRatio, Qt::SmoothTransformation);
  }
}

} // namespace

void TestDriver::saveFailurePicture(int line) const {
  // MITCAD_TEST_FAILURE_PICTURE: the picture's place without its ending
  // (tools/ui-test-lib.sh gives <check-logs>/ui-<test>), saved as
  // <that>.fail-<script line>.png. Unset (a run by hand, a test that
  // checks no failure), nothing is taken.
  const QString prefix = qEnvironmentVariable("MITCAD_TEST_FAILURE_PICTURE");
  if (prefix.isEmpty()) return;
  // An earlier run's picture of the same line is replaced (tools/ui-test-lib.sh
  // does the same; check-all moves a failed run's aside before the rerun).
  const QString path = QStringLiteral("%1.fail-%2.png").arg(prefix).arg(line);
  QDir().mkpath(QFileInfo(path).absolutePath());
  // The failed wait's own pictures (mitcad#6037: the 3D view's frame, which
  // a screen of a session without a desktop holds blank), beside it.
  if (m_failurePictures) {
    m_failurePictures(QStringLiteral("%1.fail-%2").arg(prefix).arg(line));
  }
  QImage image;
  QString what;
  // macOS: the app's own windows as the window server composes them, which
  // needs no permission to read the screen (no-op elsewhere).
  if (!headlessUiTest() && mac::captureOwnWindows(path) && image.load(path)) {
    what = QStringLiteral("the app's windows");
  }
  if (image.isNull() && !headlessUiTest()) {
    image = screensImage();
    what = QStringLiteral("the screen");
  }
  if (image.isNull()) {
    // No screen to read (the offscreen platform, Wayland): every visible
    // top-level window at its place.
    image = topLevelWindowsImage(nullptr);
    what = QStringLiteral("the app's windows");
  }
  QSize size;
  const QByteArray png = image.isNull() ? QByteArray() : failurePicturePng(image, size);
  QFile file(path);
  if (png.isEmpty() || !file.open(QIODevice::WriteOnly) || file.write(png) != png.size()) {
    qCritical().noquote() << QStringLiteral("TestDriver: no picture of the screen at the failure (%1)")
                                 .arg(image.isNull() ? QStringLiteral("nothing on the screen could be read")
                                                     : QStringLiteral("it could not be written"));
    return;
  }
  file.close();
  qCritical().noquote() << QStringLiteral("TestDriver: the screen at the failure (%1, %2 x %3, %4 kB): %5")
                               .arg(what)
                               .arg(size.width())
                               .arg(size.height())
                               .arg((png.size() + 1023) / 1024)
                               .arg(path);
}

void TestDriver::takeRequestedPicture() {
  // Looked for twice a second: a file that is not there costs one open.
  constexpr qint64 kEveryMs = 500;
  const qint64 now = m_clock.elapsed();
  if (now - m_pictureLookedMs < kEveryMs) return;
  m_pictureLookedMs = now;
  const QString prefix = qEnvironmentVariable("MITCAD_TEST_FAILURE_PICTURE");
  if (prefix.isEmpty()) return;
  QFile request(prefix + QStringLiteral(".request"));
  if (!request.open(QIODevice::ReadOnly)) return;
  // The harness's own script line, which names the picture.
  const int line = request.readLine(32).trimmed().toInt();
  request.close();
  request.remove();
  saveFailurePicture(line);
}

// ---------------------------------------------------------------------------
// The steps

void TestDriver::run(const Step& step) {
  m_line = step.line;
  const int line = step.line;
  // Slow steps (mitcad#5740): the step before this one ends here; the
  // application's start, from when the harness started it, at the first.
  endStep();
  noteStart(QStringLiteral("the application's start to the first step"));
  m_stepStartMs = m_clock.elapsed();
  m_stepLine = line;
  m_stepText = step.text;
  // For the harness, which notes the step in progress when it stops the
  // application (a test over its time): when it began, where, and what.
  if (!m_stepFile.isEmpty()) {
    writeStepFile(QStringLiteral("%1\t%2\t%3\n")
                      .arg(QString::number(QDateTime::currentMSecsSinceEpoch()),
                           m_scriptName + QLatin1Char(':') + QString::number(line), flatField(step.text)));
  }
  if (m_stepTimes) {
    qDebug().noquote() << QStringLiteral("TestDriver: time %1 s").arg(static_cast<double>(m_clock.elapsed()) / 1000.0, 0, 'f', 3);
  }
  qDebug().noquote() << QStringLiteral("TestDriver: line %1: %2").arg(line).arg(step.text);

  QStringList a;
  for (const QString& raw : step.args) {
    QString value;
    QString error;
    if (!expand(raw, value, error)) {
      fail(line, error);
      return;
    }
    a << value;
  }
  const QString& name = step.name;

  // A regular expression argument.
  const auto regex = [&](const QString& pattern, QRegularExpression& re) {
    re = QRegularExpression(pattern);
    if (!re.isValid()) {
      fail(line, QStringLiteral("bad regular expression '%1': %2").arg(pattern, re.errorString()));
      return false;
    }
    return true;
  };
  // Seconds from an optional argument.
  const auto seconds = [&](int index, double fallback, double& value) {
    value = fallback;
    if (index < a.size() && !toNumber(a.at(index), value)) {
      fail(line, QStringLiteral("'%1' is not a number of seconds").arg(a.at(index)));
      return false;
    }
    return true;
  };
  QWidget* mainWindow = m_main.data();

  // Card widths and windows within the screen (mitcad#818).
  if (runWindowFitStep(name, a, line)) {
    return;
  }
  if (runDocumentFrameStep(name, a, line)) {
    return;
  }
  // The Docked layout's docks (mitcad#1455).
  if (runDockStep(name, a, line)) {
    return;
  }
  // The interface walked (mitcad#1473).
  if (runWalkStep(name, a, line)) {
    return;
  }
  // The orbit's center (mitcad#1791).
  if (runOrbitCenterStep(name, a, line)) {
    return;
  }
  // The design window's native windows (mitcad#2152).
  if (runNativeWindowStep(name, a, line)) {
    return;
  }

  // A step of an area file (mitcad#2173): its chain there.
  if (const StepArea* area = areaOf(name); area != nullptr && area->run != nullptr) {
    (this->*(area->run))(name, a, line);
    return;
  }

  // --- Keys and text
  bool stepMatched = true;
  if (name == QLatin1String("qt-choice") || name == QLatin1String("qt-choice-now")) {
    QWidget* window = targetWindow();
    QWidget* field = window ? window->findChild<QWidget*>(a.at(0)) : nullptr;
    QComboBox* found = qobject_cast<QComboBox*>(field);
    if (!found && field) { found = field->findChild<QComboBox*>(); }
    if (!found && field) {
      // A choice shown as a row of icon buttons (InputDef::choiceIcons,
      // mitcad#4784: Extrude's Extent, Direction and Start): its button
      // whose option has the label, clicked as a person clicks it, so that
      // the scripts written for its drop-down keep their meaning.
      QToolButton* option = nullptr;
      bool iconRow = false;
      for (QToolButton* button : field->findChildren<QToolButton*>()) {
        if (!button->property("choiceLabel").isValid()) { continue; }
        iconRow = true;
        if (button->property("choiceLabel").toString() == a.at(1)) { option = button; }
      }
      if (iconRow) {
        if (mac::test::active() || option == nullptr || !option->isVisible() || !option->isEnabled()) {
          fail(line, QStringLiteral("qt-choice needs a shown, enabled icon button '%1' in '%2'")
                         .arg(a.at(1), a.at(0))); return;
        }
        // Below its panel's fold it is scrolled into view first, as a combo.
        if (!QRegion(option->rect()).subtracted(option->visibleRegion()).isEmpty()) {
          for (QWidget* parent = option->parentWidget(); parent; parent = parent->parentWidget()) {
            if (auto* scroll = qobject_cast<QScrollArea*>(parent)) {
              scroll->ensureWidgetVisible(option, 0, 0);
            }
          }
        }
        qInfo().noquote() << QStringLiteral("Qt choice: clicked icon button '%1' in '%2'").arg(a.at(1), a.at(0));
        option->click();
        return;
      }
    }
    const QPointer<QComboBox> combo(found);
    const int row = combo ? combo->findText(a.at(1), Qt::MatchExactly | Qt::MatchCaseSensitive) : -1;
    const QPersistentModelIndex index = row >= 0 ? combo->model()->index(row, combo->modelColumn(), combo->rootModelIndex())
                                               : QModelIndex();
    if (mac::test::active() || !combo || !combo->isVisible() || !combo->isEnabled() || !index.isValid() ||
        !index.flags().testFlag(Qt::ItemIsEnabled) || !index.flags().testFlag(Qt::ItemIsSelectable)) {
      // What was found instead: the picture shows neither a hidden combo of
      // the same name nor the closed list's items (mitcad#7159).
      QString what = QStringLiteral("no combo");
      if (combo) {
        QStringList items;
        for (int i = 0; i < combo->count(); ++i) { items << combo->itemText(i); }
        what = QStringLiteral("shown=%1, enabled=%2, items: %3")
                   .arg(combo->isVisible()).arg(combo->isEnabled()).arg(items.join(QStringLiteral(" | ")));
      }
      fail(line, QStringLiteral("qt-choice needs an enabled Qt combo and an enabled item '%1' in '%2' (%3)")
                     .arg(a.at(1), a.at(0), what)); return;
    }
    // A combo below its panel's fold is scrolled into the panel's view
    // first, as a person scrolls to it before opening it: its popup opens
    // at the combo, and from one out of sight it lay off the screen (0.81.0
    // on Windows: the Hole panel's Undercut Size under the OK row in the
    // 1024 x 768 screen, its popup's rows below the screen's bottom). A
    // combo in view stays where it is; one out of it moves as little as it
    // takes (no margins).
    if (!QRegion(combo->rect()).subtracted(combo->visibleRegion()).isEmpty()) {
      for (QWidget* parent = combo->parentWidget(); parent; parent = parent->parentWidget()) {
        if (auto* scroll = qobject_cast<QScrollArea*>(parent)) {
          scroll->ensureWidgetVisible(combo, 0, 0);
        }
      }
    }
    // Nor from one off the screen: a dialog larger than the screen (or
    // partly off it) is moved as far as it takes (mitcad#6349: Preferences
    // on a 1024 x 768 desktop at ratio 1.25).
    bringOntoScreen(combo, m_main);
    const QPointer<QAbstractItemView> list(combo->view());
    const QString identifier = a.at(0);
    const QString label = a.at(1);
    const auto nativeSelected = std::make_shared<bool>(false);
    const auto rowInputSent = std::make_shared<bool>(false);
    const QPointer<QWidget> popupWindow(list->window());
    // Qt closes every popup when the application loses the focus
    // (QEvent::ApplicationDeactivate). A display without a window manager
    // can take the focus at any time (a closed window's focus reverting),
    // so a list that closed that way before its row was pressed is opened
    // once more, as a person opens it again. A list that closed for any
    // other reason still fails the step (mitcad#6104).
    struct PopupWatch {
      QObject context; // ends the connection with the step
      bool deactivated = false;
      bool reopened = false;
    };
    const auto watch = std::make_shared<PopupWatch>();
    QObject::connect(qGuiApp, &QGuiApplication::applicationStateChanged, &watch->context,
                     [seen = watch.get(), popupWindow, identifier](Qt::ApplicationState state) {
                       if (state == Qt::ApplicationActive || !popupWindow || !popupWindow->isVisible()) {
                         return;
                       }
                       seen->deactivated = true;
                       qInfo().noquote() << QStringLiteral("Qt choice: the application lost the focus while the list of '%1' was open")
                                                .arg(identifier);
                     });
    const auto reopenAfterDeactivation = [combo, list, watch, identifier] {
      if (!watch->deactivated || watch->reopened || !combo || !list || list->isVisible() || !combo->isVisible() ||
          !combo->isEnabled()) {
        return;
      }
      watch->reopened = true;
      qInfo().noquote() << QStringLiteral("Qt choice: the list of '%1' closed with the application's focus; opened again")
                               .arg(identifier);
      QWidget* host = combo->window();
      host->activateWindow();
      TestInputTime::activated(host);
      combo->showPopup();
    };
    const auto waitClosed = [this, combo, list, popupWindow, identifier, label, nativeSelected, rowInputSent] {
      // The selected row can synchronously resize its command card. Do not
      // advance to another field while the real popup still owns input.
      // A chosen action may open a modal dialog; it must remain available
      // to subsequent script steps once this original popup has closed.
      whenReady([this, combo, list, popupWindow, nativeSelected, rowInputSent] {
        m_waitDetail = QStringLiteral("item view visible=%1, popup visible=%2 active=%3, current='%4', row release sent=%5, native selection=%6")
            .arg(list && list->isVisible()).arg(popupWindow && popupWindow->isVisible())
            .arg(popupWindow && QApplication::activePopupWidget() == popupWindow)
            .arg(combo ? combo->currentText() : QStringLiteral("<deleted>"))
            .arg(*rowInputSent).arg(*nativeSelected);
        // Actions can replace their temporary label or destroy the combo.
        // Completion proves the input and this popup's closure; subsequent
        // script assertions check the action's actual semantic result.
        return (*rowInputSent || *nativeSelected) && (!list || !list->isVisible()) &&
            (!popupWindow || (!popupWindow->isVisible() && QApplication::activePopupWidget() != popupWindow));
      }, 6, QStringLiteral("Qt choice '%1' in '%2' did not close its real popup").arg(label, identifier),
      [combo, identifier, label] {
        qInfo().noquote() << QStringLiteral("Qt choice: popup closed after '%1' in '%2', current='%3'")
            .arg(label, identifier, combo ? combo->currentText() : QStringLiteral("<deleted>"));
      });
    };
    // The live state of the persistent row in the real popup. Under load
    // (several UI tests at once) a popup can be visible to Qt while it is
    // still being shown or laying out its rows, so the opening and each
    // pointer phase wait for this state instead of failing on one look.
    // The window's exposure is reported only: a Windows service session
    // (session 0) never reports the popup's window as exposed.
    struct LiveRow {
      QRect rect;
      QRect exposed;
      QPoint point;
    };
    const auto liveRow = [this, combo, list, index, watch](const QString& phase, bool scroll, LiveRow& live) {
      if (!list || !index.isValid()) {
        m_waitDetail = QStringLiteral("%1: the combo's popup row was destroyed").arg(phase);
        return false;
      }
      if (!list->isVisible()) {
        const QWindow* focus = QGuiApplication::focusWindow();
        m_waitDetail = QStringLiteral("%1: the combo's item view is not a visible popup; combo visible=%2 enabled=%3, "
                                      "application active=%4, focus window %5, focus lost while open=%6, opened again=%7")
            .arg(phase).arg(combo && combo->isVisible()).arg(combo && combo->isEnabled())
            .arg(QGuiApplication::applicationState() == Qt::ApplicationActive)
            .arg(focus != nullptr ? QStringLiteral("'%1'").arg(focus->objectName()) : QStringLiteral("none"))
            .arg(watch->deactivated).arg(watch->reopened);
        return false;
      }
      if (scroll) list->scrollTo(index, QAbstractItemView::PositionAtCenter);
      list->doItemsLayout();
      QWidget* viewport = list->viewport();
      const QWindow* handle = list->window()->windowHandle();
      const bool windowExposed = handle != nullptr && handle->isExposed();
      const bool activePopup = QApplication::activePopupWidget() == list->window();
      live.rect = list->visualRect(index);
      // A macOS menu-style row can include trailing layout space beyond
      // its narrow viewport while its label is fully shown. Hit the real
      // exposed row, not the center of that non-visible layout space.
      live.exposed = live.rect.intersected(viewport->rect());
      live.point = live.exposed.center();
      QWidget* hit = QApplication::widgetAt(viewport->mapToGlobal(live.point));
      const bool indexHit = list->indexAt(live.point) == index;
      const bool widgetHit = hit == viewport || (hit && viewport->isAncestorOf(hit));
      m_waitDetail = QStringLiteral("%1: popup row %2 at %3,%4, viewport %5x%6, exposed %7x%8, window exposed=%9, "
                                    "active popup=%10, index-hit=%11, widget-hit=%12")
          .arg(phase).arg(index.row()).arg(live.point.x()).arg(live.point.y())
          .arg(viewport->width()).arg(viewport->height()).arg(live.exposed.width()).arg(live.exposed.height())
          .arg(windowExposed).arg(activePopup).arg(indexHit).arg(widgetHit);
      return !live.exposed.isEmpty() && indexHit && activePopup && widgetHit;
    };
    // One pointer phase: wait within the step's limit until the row is live
    // again, then send the event from that same look. A press can change
    // the motion type, shrink the floating card and move its popup before
    // the release, so an earlier phase's screen point is never reused.
    const auto sendWhenLive = [this, combo, list, index, identifier, label, rowInputSent, line, liveRow,
                               reopenAfterDeactivation]
        (QEvent::Type type, const std::function<void()>& beforeSend) {
      const QString phase = type == QEvent::MouseMove ? QStringLiteral("move") : type == QEvent::MouseButtonPress
          ? QStringLiteral("press") : QStringLiteral("release");
      const auto live = std::make_shared<LiveRow>();
      whenReady([combo, list, index, liveRow, phase, live, type, reopenAfterDeactivation] {
        // A destroyed combo or row fails at once below, without waiting.
        if (!combo || !list || !index.isValid()) return true;
        // Not between a press and its release: they belong to one list.
        if (type != QEvent::MouseButtonRelease) reopenAfterDeactivation();
        return liveRow(phase, false, *live);
      }, 6, QStringLiteral("Qt choice '%1' in '%2' has no exposed popup row").arg(label, identifier),
      [this, combo, list, index, identifier, label, rowInputSent, line, type, beforeSend, phase, live] {
        if (!combo || !list || !index.isValid()) {
          fail(line, QStringLiteral("Qt choice '%1' in '%2' lost its live popup row").arg(label, identifier)); return;
        }
        const QPointer<QWidget> receiver(list->viewport());
        const QPoint global = receiver->mapToGlobal(live->point);
        QWidget* popup = receiver->window();
        qInfo().noquote() << QStringLiteral("Qt choice pointer: %1 phase=%2 row=%3 rect=%4,%5 %6x%7 global=%8,%9 popup-visible=%10 current='%11' exposed=%12,%13 %14x%15 index-hit=1 widget-hit=1")
            .arg(identifier, phase).arg(index.row()).arg(live->rect.x()).arg(live->rect.y()).arg(live->rect.width())
            .arg(live->rect.height()).arg(global.x()).arg(global.y()).arg(popup->isVisible()).arg(combo->currentText())
            .arg(live->exposed.x()).arg(live->exposed.y()).arg(live->exposed.width()).arg(live->exposed.height());
        QMouseEvent event(type, receiver->mapFromGlobal(global), popup->mapFromGlobal(global), global,
                          type == QEvent::MouseMove ? Qt::NoButton : Qt::LeftButton,
                          type == QEvent::MouseButtonPress ? Qt::LeftButton : Qt::NoButton, Qt::NoModifier);
        // Mark only after the release passed every live row/hit guard, just
        // before dispatch: its handler may open a dialog in a nested loop.
        if (type == QEvent::MouseButtonRelease) *rowInputSent = true;
        if (beforeSend) beforeSend();
        QCoreApplication::sendEvent(receiver, &event);
        if (type == QEvent::MouseButtonRelease) {
          qInfo().noquote() << QStringLiteral("Qt choice: clicked '%1' in '%2' popup").arg(label, identifier);
        }
      });
    };
    // Install the wait before opening: a native style may track its popup
    // in a nested loop. A key sent to the main window must never confirm
    // the command when its NoFocus combo did not receive that key.
    const auto opened = std::make_shared<LiveRow>();
    whenReady([nativeSelected, liveRow, opened, reopenAfterDeactivation] {
      if (!*nativeSelected) reopenAfterDeactivation();
      return *nativeSelected || liveRow(QStringLiteral("open"), true, *opened);
    }, 6, QStringLiteral("the real Qt choice popup did not display '%1'").arg(label),
    [this, identifier, label, nativeSelected, waitClosed, sendWhenLive] {
      if (*nativeSelected) {
        waitClosed();
        qInfo().noquote() << QStringLiteral("Qt choice: selected '%1' in '%2' native popup").arg(label, identifier);
        return;
      }
      // Each phase starts in its own driver tick; the next phase is queued
      // just before this one's event. The close wait is installed before
      // the release is dispatched, as that release may run a nested loop.
      queue([this, waitClosed, sendWhenLive] {
        sendWhenLive(QEvent::MouseMove, [this, waitClosed, sendWhenLive] {
          queue([this, waitClosed, sendWhenLive] {
            sendWhenLive(QEvent::MouseButtonPress, [this, waitClosed, sendWhenLive] {
              queue([waitClosed, sendWhenLive] { sendWhenLive(QEvent::MouseButtonRelease, waitClosed); });
            });
          });
        });
      });
    }, window);
    if (!list->isVisible()) {
      queue([this, combo, list, label, nativeSelected, line] {
        QString error;
        const auto closed = [nativeSelected] { *nativeSelected = true; };
        const bool selected = mac::chooseTestPopup(label, [combo] { if (combo) combo->showPopup(); },
            [list] { return list && list->isVisible(); }, error, closed);
        if (selected) *nativeSelected = true;
        if (!error.isEmpty()) fail(line, error);
      });
    }
  } else if (name == QLatin1String("qt-type-now")) {
    const QPointer<QLineEdit> edit(m_main ? m_main->findChild<QLineEdit*>(a.at(0)) : nullptr);
    if (mac::test::active() || !edit || !edit->isVisible() || !edit->isEnabled()) {
      fail(line, QStringLiteral("qt-type-now requires a visible, enabled Qt text field")); return;
    }
    // Real editor events, deliberately without the driver's idle gate.
    // Deliver each whole replacement as one event. Multiple replacements
    // share a driver turn so no worker completion drains them in between.
    edit->setFocus(Qt::OtherFocusReason);
    for (qsizetype index = 1; index < a.size(); ++index) {
      const QString& replacement = a.at(index);
      edit->selectAll();
      QKeyEvent down(QEvent::KeyPress, Qt::Key_unknown, Qt::NoModifier, replacement);
      QCoreApplication::sendEvent(edit.data(), &down);
      if (!edit) { fail(line, QStringLiteral("the Qt text field was destroyed during input")); return; }
      QKeyEvent up(QEvent::KeyRelease, Qt::Key_unknown, Qt::NoModifier, replacement);
      QCoreApplication::sendEvent(edit.data(), &up);
      if (!edit || edit->text() != replacement) {
        fail(line, QStringLiteral("the Qt field did not retain the requested text")); return;
      }
    }
  } else if (name == QLatin1String("key") || name == QLatin1String("key-now") || name == QLatin1String("native-key-now") ||
             name == QLatin1String("native-key-event")) {
    if (name.startsWith(QLatin1String("native-")) && !mac::test::active()) {
      fail(line, QStringLiteral("%1 requires the native macOS UI").arg(name));
      return;
    }
    // A key such as Tab moves the keyboard on purpose: text typed after it
    // is not noted as typed after the click before it (sendText; the 0.81.0
    // macOS sketch3d run noted the Tab from dx to dz, radius to arc_length
    // and width to height).
    m_lastPressed.clear();
    std::vector<KeyPress> presses;
    for (const QString& spec : a) {
      KeyPress press;
      QString error;
      if (!parseKeySpec(spec, press.key, press.modifiers, press.text, error)) {
        fail(line, error);
        return;
      }
      presses.push_back(press);
    }
    if (name == QLatin1String("native-key-event")) {
      mac::test::requestKeyEventFocus();
      // AppKit activation is asynchronous. Posting while inactive can use
      // menu fallback instead of the document's guarded shortcut dispatch.
      whenReady([this] {
        if (mac::test::keyEventFocusReady()) return true;
        m_waitDetail = mac::test::keyEventFocusDiagnostic();
        return false;
      }, 6,
                QStringLiteral("native application did not activate its key-event target"),
                [this, presses, line] {
        for (const KeyPress& press : presses) {
          queue([this, press, line] {
            if (!mac::test::sendKeyEvent(press.key, press.modifiers, press.text)) {
              fail(line, QStringLiteral("native application key event lost its active target (%1)")
                             .arg(mac::test::keyEventFocusDiagnostic()));
            }
          });
        }
      });
    } else {
      for (const KeyPress& press : presses) {
        queue([this, press] { sendKey(press); });
      }
    }
  } else if (name == QLatin1String("type")) {
    const QString text = a.join(QLatin1Char(' '));
    queue([this, text] { sendText(text); });
  } else {
    stepMatched = false;
  }
  // MSVC refuses an if-else chain of more than 128 links (C1061), so the
  // steps are split into two chains.
  if (stepMatched) {
    return;
  }

  // --- Keys typed with a Russian keyboard layout (mitcad#5001): each Latin
  // letter key as that layout types it, the Cyrillic letter at its place
  // with the native codes this platform gives that place, so that the
  // shortcuts match it by its place (KeyPosition.hpp).
  if (name == QLatin1String("key-russian")) {
    if (mac::test::active()) {
      fail(line, QStringLiteral("key-russian requires the Qt UI"));
      return;
    }
    m_lastPressed.clear();
    std::vector<KeyPress> presses;
    for (const QString& spec : a) {
      KeyPress press;
      QString error;
      if (!parseKeySpec(spec, press.key, press.modifiers, press.text, error)) {
        fail(line, error);
        return;
      }
      const int letter = russianLetterAt(press.key);
      if (letter == 0) {
        fail(line, QStringLiteral("'%1' is no Latin letter key").arg(spec));
        return;
      }
      const NativeKeyCode native = nativeCodeOf(platformNativeKeyCodes(), press.key);
      press.key = letter;
      press.nativeScanCode = native.scanCode;
      press.nativeVirtualKey = native.virtualKey;
      if (!press.text.isEmpty()) {
        const QChar upper(static_cast<char16_t>(letter));
        press.text = press.modifiers.testFlag(Qt::ShiftModifier) ? QString(upper) : QString(upper.toLower());
      }
      presses.push_back(press);
    }
    for (const KeyPress& press : presses) {
      queue([this, press] { sendKey(press); });
    }
    return;
  }

  // --- Keys typed with a keyboard layout of the system (mitcad#5001,
  // platform/KeyboardLayoutInput.hpp): key-layout <us|ru|ua|de> <keys…>, each
  // a Latin letter or digit key without modifiers, typed at its place as
  // the system's own layout data types it there, or altgr+<key> with AltGr
  // held (Option on macOS, mitcad#5457). Windows and macOS deliver
  // the keys through their own input path (Qt's key mapper makes the
  // events); X11 and Wayland, whose events come from the server or the
  // compositor, get them from the driver with the codes the system's XKB
  // data gives. Each key is logged ("Key layout ru: the place of G …").
  if (name == QLatin1String("key-layout")) {
    if (mac::test::active()) {
      fail(line, QStringLiteral("key-layout requires the Qt UI"));
      return;
    }
    const QString layout = a.at(0);
    if (!layout_input::knownLayout(layout)) {
      fail(line, QStringLiteral("'%1' is no keyboard layout the driver knows (us, ru, ua, de)").arg(layout));
      return;
    }
    m_lastPressed.clear();
    struct PlacedKey {
      int key = 0;
      bool altGr = false;
    };
    std::vector<PlacedKey> keys;
    const QString altGrPrefix = QStringLiteral("altgr+");
    for (qsizetype index = 1; index < a.size(); ++index) {
      const bool altGr = a.at(index).startsWith(altGrPrefix, Qt::CaseInsensitive);
      KeyPress press;
      QString error;
      if (!parseKeySpec(altGr ? a.at(index).mid(altGrPrefix.size()) : a.at(index), press.key, press.modifiers,
                        press.text, error)) {
        fail(line, error);
        return;
      }
      const bool latin =
          (press.key >= Qt::Key_A && press.key <= Qt::Key_Z) || (press.key >= Qt::Key_0 && press.key <= Qt::Key_9);
      if (!latin || press.modifiers != Qt::NoModifier) {
        fail(line, QStringLiteral("'%1' is no Latin letter or digit key, alone or with altgr").arg(a.at(index)));
        return;
      }
      // Read now: a layout the system does not have fails the step at once.
      layout_input::LayoutKey typed;
      if (!layout_input::layoutKeyAt(layout, press.key, typed, error, altGr)) {
        fail(line, error);
        return;
      }
      keys.push_back({press.key, altGr});
    }
    const auto logTyped = [layout](const PlacedKey& placed, const layout_input::LayoutKey& typed) {
      const int character = placed.altGr ? typed.text.at(0).unicode() : typed.key;
      qInfo().noquote() << QStringLiteral("Key layout %1: %2the place of %3 (native scan code %4, native virtual key "
                                          "%5) types U+%6 (%7)")
                               .arg(layout, placed.altGr ? QStringLiteral("AltGr at ") : QString(),
                                    QString(QChar(static_cast<char16_t>(placed.key))),
                                    QString::number(typed.nativeScanCode),
                                    QString::number(typed.nativeVirtualKey),
                                    QString::number(character, 16).toUpper().rightJustified(4, QLatin1Char('0')),
                                    typed.text);
    };
    // The top-level window of the widget that takes the keys (a popup's
    // own, the command search's), whose native window gets them.
    const auto keyWindow = [this]() -> QWindow* {
      QWidget* window = nullptr;
      QWidget* receiver = keyReceiver(window);
      if (receiver == nullptr) {
        return nullptr;
      }
      return receiver->window()->windowHandle();
    };
    if (layout_input::postsNativeKeys()) {
      for (const PlacedKey& key : keys) {
        queue([this, layout, key, line, logTyped, keyWindow] {
          layout_input::LayoutKey typed;
          QString error;
          if (!layout_input::postKey(keyWindow(), layout, key.key, typed, error, key.altGr)) {
            fail(line, error);
            return;
          }
          logTyped(key, typed);
        });
      }
      // On the next tick, after the event loop has taken the posted keys
      // (Windows translates them with the layout as it takes them).
      queue([keyWindow] { layout_input::endKeys(keyWindow()); });
    } else {
      for (const PlacedKey& key : keys) {
        queue([this, layout, key, line, logTyped] {
          layout_input::LayoutKey typed;
          QString error;
          if (!layout_input::layoutKeyAt(layout, key.key, typed, error, key.altGr)) {
            fail(line, error);
            return;
          }
          logTyped(key, typed);
          KeyPress press;
          press.key = typed.key;
          press.modifiers = typed.modifiers;
          press.text = typed.text;
          press.nativeScanCode = typed.nativeScanCode;
          press.nativeVirtualKey = typed.nativeVirtualKey;
          sendKey(press);
        });
      }
    }
    return;
  }

  // --- A key held on its own, and a chord with it (mitcad#1421: Ctrl held
  // alone hides a command's preview; Ctrl+Z and Ctrl+S show it again)
  if (name == QLatin1String("key-down") || name == QLatin1String("key-up") || name == QLatin1String("key-chord")) {
    KeyPress held;
    QString error;
    if (!parseKeySpec(a.at(0), held.key, held.modifiers, held.text, error)) {
      fail(line, error);
      return;
    }
    // A modifier key carries its own modifier while it is down, as the
    // platforms deliver it, and none once it is released.
    Qt::KeyboardModifiers own;
    if (held.key == Qt::Key_Control) {
      own = Qt::ControlModifier;
    } else if (held.key == Qt::Key_Shift) {
      own = Qt::ShiftModifier;
    } else if (held.key == Qt::Key_Alt) {
      own = Qt::AltModifier;
    } else if (held.key == Qt::Key_Meta) {
      own = Qt::MetaModifier;
    }
    KeyPress down = held;
    down.modifiers |= own;
    KeyPress up = held;
    up.modifiers &= ~own;
    if (held.key == Qt::Key_Alt && name != QLatin1String("key-chord")) {
      // Alt as the platforms deliver it (mitcad#4101): QKeyEvent::modifiers()
      // flips a modifier key's own modifier, so the press is made without
      // Alt to read as Alt held, and the release with it to read as none;
      // the menu filter takes only such a press for Alt alone.
      down.modifiers &= ~own;
      up.modifiers |= own;
    }
    if (name == QLatin1String("key-down")) {
      queue([this, down] { sendKeyHalf(down, true); });
      return;
    }
    if (name == QLatin1String("key-up")) {
      queue([this, up] { sendKeyHalf(up, false); });
      return;
    }
    if (a.at(1) == QLatin1String("wheel")) {
      double x = 0;
      double y = 0;
      double notches = 0;
      if (a.size() != 5 || !toNumber(a.at(2), x) || !toNumber(a.at(3), y) || !toNumber(a.at(4), notches)) {
        fail(line, QStringLiteral("key-chord <key> wheel <x%> <y%> <notches>"));
        return;
      }
      QPoint at;
      if (!viewPoint(x, y, at)) {
        fail(line, QStringLiteral("no 3D view"));
        return;
      }
      // One turn of the event loop: no timer runs between them.
      queue([this, down, up, at, notches] {
        sendKeyHalf(down, true);
        sendMouse(QEvent::MouseMove, at, Qt::NoButton, Qt::NoButton, down.modifiers);
        sendWheel(at, qRound(notches), down.modifiers);
        sendKeyHalf(up, false);
      });
      return;
    }
    KeyPress second;
    if (a.size() != 2 || !parseKeySpec(a.at(1), second.key, second.modifiers, second.text, error)) {
      fail(line, error.isEmpty() ? QStringLiteral("key-chord <key> <key2> | <key> wheel <x%> <y%> <notches>") : error);
      return;
    }
    second.modifiers |= down.modifiers;
    if (second.modifiers & (Qt::ControlModifier | Qt::AltModifier | Qt::MetaModifier)) {
      second.text.clear(); // a shortcut's key, no text
    }
    queue([this, down, up, second] {
      sendKeyHalf(down, true);
      sendKey(second);
      sendKeyHalf(up, false);
    });
    return;
  }

  // --- The mouse in the 3D view
  if (name == QLatin1String("click") || name == QLatin1String("dblclick") || name == QLatin1String("click-now")) {
    double x = 0;
    double y = 0;
    Qt::MouseButton button = Qt::LeftButton;
    Qt::KeyboardModifiers modifiers;
    QString error;
    if (!toNumber(a.at(0), x) || !toNumber(a.at(1), y)) {
      fail(line, QStringLiteral("the position is not a pair of percentages"));
      return;
    }
    if (!parseMouseOptions(a, 2, button, modifiers, error)) {
      fail(line, error);
      return;
    }
    QPoint at;
    if (!viewPoint(x, y, at)) {
      fail(line, QStringLiteral("no 3D view"));
      return;
    }
    queueClick(at, button, modifiers, name == QLatin1String("dblclick") ? 2 : 1);
  } else if (name == QLatin1String("drag")) {
    double c[4] = {0, 0, 0, 0};
    Qt::MouseButton button = Qt::LeftButton;
    Qt::KeyboardModifiers modifiers;
    QString error;
    for (int i = 0; i < 4; ++i) {
      if (!toNumber(a.at(i), c[i])) {
        fail(line, QStringLiteral("'%1' is not a percentage").arg(a.at(i)));
        return;
      }
    }
    if (!parseMouseOptions(a, 4, button, modifiers, error)) {
      fail(line, error);
      return;
    }
    QPoint from;
    QPoint to;
    if (!viewPoint(c[0], c[1], from) || !viewPoint(c[2], c[3], to)) {
      fail(line, QStringLiteral("no 3D view"));
      return;
    }
    queueDrag(from, to, button, modifiers);
  } else if (name == QLatin1String("wheel-logged") || name == QLatin1String("wheel-logged-now")) {
    // Over a logged place (a panel's value field, mitcad#1254): the widget
    // there gets the wheel, as the one under the mouse does. The -now form
    // does not wait for the model (its step kind): the wheel over a field
    // while the panel's preview computes (mitcad#1407).
    QRegularExpression re;
    if (!regex(a.at(0), re)) {
      return;
    }
    double notches = 0;
    Qt::KeyboardModifiers modifiers;
    if (!toNumber(a.at(1), notches) || (a.size() > 2 && !parseModifiers(a.at(2), modifiers))) {
      fail(line, QStringLiteral("%1 <regex> <notches> [mods]").arg(name));
      return;
    }
    const auto point = std::make_shared<QPoint>();
    whenReady([this, re, point] { return loggedPoint(re, 0, *point); }, 6,
              QStringLiteral("no place logged for '%1'").arg(a.at(0)), [this, point, notches, modifiers] {
      sendMouse(QEvent::MouseMove, *point, Qt::NoButton, Qt::NoButton, Qt::NoModifier);
      sendWheel(*point, qRound(notches), modifiers);
    }, mainWindow);
  } else if (name == QLatin1String("wheel")) {
    double x = 0;
    double y = 0;
    double notches = 0;
    Qt::KeyboardModifiers modifiers;
    if (!toNumber(a.at(0), x) || !toNumber(a.at(1), y) || !toNumber(a.at(2), notches) ||
        (a.size() > 3 && !parseModifiers(a.at(3), modifiers))) {
      fail(line, QStringLiteral("wheel <x%> <y%> <notches> [mods]"));
      return;
    }
    QPoint at;
    if (!viewPoint(x, y, at)) {
      fail(line, QStringLiteral("no 3D view"));
      return;
    }
    queue([this, at] { sendMouse(QEvent::MouseMove, at, Qt::NoButton, Qt::NoButton, Qt::NoModifier); });
    queue([this, at, notches, modifiers] { sendWheel(at, qRound(notches), modifiers); });
  } else if (name == QLatin1String("click-logged") || name == QLatin1String("dblclick-logged") ||
             name == QLatin1String("dialog-click-logged") || name == QLatin1String("dialog-dblclick-logged") ||
             name == QLatin1String("click-pick") || name == QLatin1String("dblclick-pick")) {
    const bool pick = name == QLatin1String("click-pick") || name == QLatin1String("dblclick-pick");
    QRegularExpression re;
    if (!regex(pick ? QStringLiteral("^Pick (?:.*)(?:%1)").arg(a.at(0)) : a.at(0), re)) {
      return;
    }
    Qt::MouseButton button = Qt::LeftButton;
    Qt::KeyboardModifiers modifiers;
    QString error;
    if (!parseMouseOptions(a, 1, button, modifiers, error)) {
      fail(line, error);
      return;
    }
    const bool dialog = name.startsWith(QLatin1String("dialog-"));
    if (dialog && button != Qt::LeftButton) {
      fail(line, QStringLiteral("%1 clicks with the left button only").arg(name));
      return;
    }
    const int clicks = name == QLatin1String("dblclick-logged") || name == QLatin1String("dialog-dblclick-logged") ||
                               name == QLatin1String("dblclick-pick")
                           ? 2
                           : 1;
    if (mac::test::active() && !pick && clicks == 1 && button == Qt::LeftButton &&
        modifiers == Qt::NoModifier && a.at(0).contains(QStringLiteral(" input "))) {
      const auto identifier = std::make_shared<QString>();
      whenReady([this, re, identifier] {
        QString logged;
        if (findLastLine(re, 0, &logged) < 0) { return false; }
        const auto match = QRegularExpression(QStringLiteral(" input (\\S+) at ")).match(logged);
        if (!match.hasMatch()) { return false; }
        *identifier = QStringLiteral("input_") + match.captured(1);
        return mac::test::controlExists(*identifier);
      }, 6, QStringLiteral("no native input logged for '%1'").arg(a.at(0)), [this, identifier, line] {
        queue([this, identifier, line] {
          QString error;
          if (!mac::test::click(*identifier, error)) { fail(line, error); }
        });
      });
      return;
    }
    const auto at = std::make_shared<QPoint>();
    // Places are read once what is about to be logged is (mitcad#528: a
    // panel logs its places again 50 ms after they moved, on a watched
    // timer), as the Linux and Windows steps wait for the sync; at most as
    // long as the sync waits for them.
    const auto settle = std::make_shared<QElapsedTimer>();
    settle->start();
    // The line of a widget found by its logged place: aimed at again right
    // before the press (queueClickFollowing).
    const auto follow = std::make_shared<QString>();
    const auto fitted = std::make_shared<bool>(false);
    whenReady(
        [this, re, pick, at, settle, follow, fitted] {
          if (TestSync::settling() && settle->elapsed() < kSettleLimitMs) {
            return false;
          }
          int from = 0;
          if (pick) {
            auto* window = qobject_cast<MainWindow*>(m_main.data());
            if (window == nullptr || !window->refreshLoggedPickPlaces()) {
              return false;
            }
            static const QRegularExpression places(QStringLiteral("^Pick places:"));
            from = std::max(findLastLine(places, 0), 0);
          }
          // A panel's row or note button scrolled into view first.
          QString logged;
          if (!pick && findLastLine(re, from, &logged) >= 0 &&
              revealedPanelPlace(m_main, topWindow(), logged, *at)) {
            *follow = logged;
            return true;
          }
          if (loggedPoint(re, from, *at)) {
            // The Start page and the History list move as a message fades:
            // aimed at again (queueClickFollowing).
            if (!pick && followsItsLog(logged)) {
              *follow = logged;
              return true;
            }
            // A body's or a sketch entity's place is logged wherever it
            // lies: under a command's card that came after the fit, the
            // click reached the card (the Floating layout, mitcad#7356).
            // Fitted once, as below, and its new place taken; one that
            // stays under a card is clicked there after three seconds.
            static const QRegularExpression inView(QStringLiteral("^(?:Body|Sketch entity) "));
            const auto* view = qobject_cast<const OcctViewer*>(viewer());
            if (pick || view == nullptr || !inView.match(logged).hasMatch()) {
              return true;
            }
            // Where it is now: a fit just asked for is made with the next
            // paint, and the place logged last is from before it.
            if (auto* window = qobject_cast<MainWindow*>(m_main.data()); window != nullptr) {
              window->refreshLoggedViewPlaces();
              loggedPoint(re, from, *at);
            }
            if (!view->isUnderCard(QPointF(view->mapFrom(topWindow(), *at)))) {
              return true;
            }
            if (!*fitted) {
              *fitted = fitBesideCards(QStringLiteral("the place lies under a card"));
              settle->restart();
              return !*fitted;
            }
            return settle->elapsed() > 3000;
          }
          // The places are logged clear of the cards over the view; a
          // command's card that came after the fit may cover the item
          // (the Floating layout, mitcad#5991). After two seconds without
          // it, the view is fitted once into the room the cards leave now,
          // as a user would, and its places are logged again.
          if (pick && !*fitted && settle->elapsed() > 2000) {
            *fitted = fitBesideCards(QStringLiteral("no pick place clear of the cards yet"));
          }
          return false;
        },
        6, QStringLiteral("no place logged for '%1'").arg(a.at(0)),
        [this, at, button, modifiers, clicks, dialog, follow] {
          noteSent();
          if (dialog) queueDialogClick(*at, clicks, modifiers);
          else if (!follow->isEmpty()) queueClickFollowing(*follow, *at, button, modifiers, clicks);
          else queueClick(*at, button, modifiers, clicks);
        }, dialog ? targetWindow() : mainWindow);
  } else if (name == QLatin1String("dialog-drag-logged")) {
    QRegularExpression re;
    if (!regex(a.at(0), re)) {
      return;
    }
    double d[4] = {0, 0, 0, 0};
    for (int i = 0; i < 4; ++i) {
      if (!toNumber(a.at(i + 1), d[i])) {
        fail(line, QStringLiteral("dialog-drag-logged <regex> <dx1> <dy1> <dx2> <dy2>"));
        return;
      }
    }
    const auto at = std::make_shared<QPoint>();
    whenReady([this, re, at] { return loggedPoint(re, 0, *at); }, 6,
              QStringLiteral("no place logged for '%1'").arg(a.at(0)),
              [this, at, d0 = d[0], d1 = d[1], d2 = d[2], d3 = d[3]] {
                queueDialogDrag(*at + QPoint(qRound(d0), qRound(d1)), *at + QPoint(qRound(d2), qRound(d3)));
              },
              targetWindow());
  } else if (name == QLatin1String("dialog-drag-between")) {
    // dialog-drag-between <from regex> <to regex> [dy]: the left button
    // pressed on the first logged place, moved in steps to the second (dy
    // pixels below it) and let go there, in the dialog (mitcad#4501: a
    // Parameters table drag, which runs Qt's own drag loop from its first
    // move on; the moves and the release reach it as the platform's do).
    QRegularExpression first;
    QRegularExpression second;
    if (!regex(a.at(0), first) || !regex(a.at(1), second)) {
      return;
    }
    double dy = 0;
    if (a.size() > 2 && !toNumber(a.at(2), dy)) {
      fail(line, QStringLiteral("dialog-drag-between <from regex> <to regex> [dy]"));
      return;
    }
    const auto from = std::make_shared<QPoint>();
    const auto to = std::make_shared<QPoint>();
    whenReady(
        [this, first, second, from, to, dy] {
          if (!loggedPoint(first, 0, *from) || !loggedPoint(second, 0, *to)) {
            return false;
          }
          *to += QPoint(0, qRound(dy));
          return true;
        },
        6, QStringLiteral("no place logged for '%1' or '%2'").arg(a.at(0), a.at(1)),
        [this, from, to] { queueDialogDrag(*from, *to); }, targetWindow());
  } else if (name == QLatin1String("drag-logged") || name == QLatin1String("drag-from")) {
    const bool relative = name == QLatin1String("drag-from");
    QRegularExpression first;
    QRegularExpression second;
    double dx = 0;
    double dy = 0;
    if (!regex(a.at(0), first)) {
      return;
    }
    if (relative) {
      if (!toNumber(a.at(1), dx) || !toNumber(a.at(2), dy)) {
        fail(line, QStringLiteral("drag-from <regex> <dx> <dy>"));
        return;
      }
    } else {
      if (!regex(a.at(1), second)) {
        return;
      }
      if (a.size() > 2 && !toNumber(a.at(2), dx)) {
        fail(line, QStringLiteral("'%1' is not a number of pixels").arg(a.at(2)));
        return;
      }
      // And dy pixels below it (mitcad#3194: a row's edge, not its middle).
      if (a.size() > 3 && !toNumber(a.at(3), dy)) {
        fail(line, QStringLiteral("'%1' is not a number of pixels").arg(a.at(3)));
        return;
      }
    }
    const auto from = std::make_shared<QPoint>();
    const auto to = std::make_shared<QPoint>();
    whenReady(
        [this, first, second, relative, from, to, dx, dy] {
          if (!loggedPoint(first, 0, *from)) {
            return false;
          }
          if (relative) {
            *to = *from + QPoint(qRound(dx), qRound(dy));
            return true;
          }
          if (!loggedPoint(second, 0, *to)) {
            return false;
          }
          *to += QPoint(qRound(dx), qRound(dy));
          return true;
        },
        6, QStringLiteral("no place logged for '%1'").arg(a.at(0)),
        [this, from, to] { queueDrag(*from, *to, Qt::LeftButton, Qt::NoModifier); }, mainWindow);
  } else if (name == QLatin1String("type-in")) {
    QRegularExpression re;
    if (!regex(a.at(0), re)) {
      return;
    }
    const QString text = a.at(1);
    if (mac::test::active()) {
      const auto identifier = std::make_shared<QString>();
      whenReady([this, re, identifier] {
        QString logged;
        if (findLastLine(re, 0, &logged) < 0) return false;
        const QRegularExpression input(QStringLiteral(" input (\\S+) at "));
        const auto match = input.match(logged);
        if (!match.hasMatch()) return false;
        *identifier = QStringLiteral("input_") + match.captured(1);
        return mac::test::controlExists(*identifier);
      }, 6, QStringLiteral("no native input logged for '%1'").arg(a.at(0)), [this, identifier, text, line] {
        queue([this, identifier, text, line] {
          QString error;
          if (!mac::test::replaceText(*identifier, text, error)) fail(line, error);
        });
      });
      return;
    }
    const auto at = std::make_shared<QPoint>();
    const auto editor = std::make_shared<QPointer<QWidget>>();
    whenReady(
        [this, re, at, editor] {
          QString logged;
          if (findLastLine(re, 0, &logged) < 0) { return false; }
          const auto match = QRegularExpression(QStringLiteral(" input (\\S+) at ")).match(logged);
          if (match.hasMatch() && m_main) {
            const QString name = QStringLiteral("input_") + match.captured(1);
            QWidget* input = m_main->findChild<QLineEdit*>(name);
            if (input == nullptr) {
              // A text box of several lines (mitcad#2029).
              input = m_main->findChild<QPlainTextEdit*>(name);
            }
            if (input == nullptr) {
              // A field with a slider before it: the name is the row's (the
              // slider and the field), the editor inside it.
              if (auto* both = m_main->findChild<QWidget*>(name)) { input = both->findChild<QLineEdit*>(); }
            }
            if (input && input->isVisible()) {
              // Validation hints can move a field after its logged position.
              // Reveal the actual editor and use its current position.
              for (QWidget* parent = input->parentWidget(); parent; parent = parent->parentWidget()) {
                if (auto* scroll = qobject_cast<QScrollArea*>(parent)) { scroll->ensureWidgetVisible(input); }
              }
              *at = topWindow()->mapFromGlobal(input->mapToGlobal(typingPoint(input)));
              *editor = input;
              return true;
            }
          }
          return loggedPoint(re, 0, *at);
        }, 6,
        QStringLiteral("no place logged for '%1'").arg(a.at(0)),
        [this, at, text, editor] {
          // Aimed at the editor again right before the move and the press:
          // a panel message that goes away between the step's reading and
          // the click lays the panel out again, and the field moves
          // (mitcad#5993: Extrude's Distance read
          // at 1138,461 in the panel scrolled 39 of 42 with an error shown;
          // the error went, the panel scrolled to 0, and the press set
          // Extent's To Object, now at 1131,468). A field found from the
          // logged point alone keeps that point.
          const auto aim = [this, at, editor] {
            QWidget* input = *editor;
            if (input == nullptr || !input->isVisible()) { return; }
            for (QWidget* parent = input->parentWidget(); parent; parent = parent->parentWidget()) {
              if (auto* scroll = qobject_cast<QScrollArea*>(parent)) { scroll->ensureWidgetVisible(input); }
            }
            *at = topWindow()->mapFromGlobal(input->mapToGlobal(typingPoint(input)));
          };
          queue([this, aim, at] {
            aim();
            sendMouse(QEvent::MouseMove, *at, Qt::NoButton, Qt::NoButton, Qt::NoModifier);
          });
          queue([this, aim, at] {
            aim();
            sendMouse(QEvent::MouseButtonPress, *at, Qt::LeftButton, Qt::LeftButton, Qt::NoModifier);
          });
          queue([this, at] { sendMouse(QEvent::MouseButtonRelease, *at, Qt::LeftButton, Qt::NoButton, Qt::NoModifier); });
          queue([editor] {
            if (*editor) { (*editor)->setFocus(Qt::TabFocusReason); }
          });
          KeyPress selectAll;
          selectAll.key = Qt::Key_A;
          selectAll.modifiers = Qt::ControlModifier;
          queue([this, selectAll] { sendKey(selectAll); });
          queue([this, text] { sendText(text); });
        },
        mainWindow);

    // --- The mouse at sketch points
  } else if (name == QLatin1String("commands-now")) {
    // commands-now <id> <id>... (mitcad#8197): the commands in one action,
    // each as it is enabled once the one before it is done, so that no
    // timer of the first comes between them however quick the machine is.
    QList<QPointer<QAction>> actions;
    for (const QString& id : a) {
      auto* action = mainWindow->findChild<QAction*>(QStringLiteral("command_") + id);
      if (action == nullptr) {
        fail(line, QStringLiteral("no command '%1'").arg(id));
        return;
      }
      actions.append(action);
    }
    queue([this, actions, ids = a, line] {
      for (qsizetype i = 0; i < actions.size(); ++i) {
        QAction* action = actions.at(i);
        if (action == nullptr || !action->isEnabled()) {
          fail(line, QStringLiteral("the command '%1' is not enabled").arg(ids.at(i)));
          return;
        }
        action->trigger();
      }
    });
  } else if (name == QLatin1String("command-now")) {
    // As a key or a menu entry while a job computes the model (mitcad#4673:
    // Send Feedback during a preview that does not end): the action as it
    // is enabled now, without waiting for the model.
    QAction* action = mainWindow->findChild<QAction*>(QStringLiteral("command_") + a.at(0));
    if (action == nullptr) {
      fail(line, QStringLiteral("no command '%1'").arg(a.at(0)));
      return;
    }
    if (!action->isEnabled()) {
      fail(line, QStringLiteral("the command '%1' is not enabled").arg(a.at(0)));
      return;
    }
    const QPointer<QAction> target(action);
    queue([target] {
      if (target != nullptr) {
        target->trigger();
      }
    });
  } else if (name == QLatin1String("command")) {
    QAction* action = mainWindow->findChild<QAction*>(QStringLiteral("command_") + a.at(0));
    if (action == nullptr) {
      fail(line, QStringLiteral("no command '%1'").arg(a.at(0)));
      return;
    }
    m_found = action;
    whenReady([this] { return !m_found.isNull() && qobject_cast<QAction*>(m_found.data())->isEnabled(); }, 6,
              QStringLiteral("the command '%1' is not enabled").arg(a.at(0)), [this] {
                if (QAction* target = qobject_cast<QAction*>(m_found.data())) {
                  target->trigger();
                }
              },
              mainWindow);
  } else if (name == QLatin1String("open-file") || name == QLatin1String("open-file-now")) {
    auto* window = qobject_cast<MainWindow*>(mainWindow);
    if (window == nullptr) {
      fail(line, QStringLiteral("open-file requires a document window"));
      return;
    }
    const QPointer<MainWindow> guard(window);
    const QString path = a.at(0);
    queue([guard, path] {
      if (guard != nullptr) {
        guard->openExternalFile(path);
      }
    });
  } else if (name == QLatin1String("system-open")) {
    if (a.size() == 2 && a.at(1) != QLatin1String("turn")) {
      fail(line, QStringLiteral("system-open <path or link> [turn]"));
      return;
    }
    const QString what = a.at(0);
    const auto send = [what] {
      auto* event = what.startsWith(QStringLiteral("mitcad:"), Qt::CaseInsensitive) ? new QFileOpenEvent(QUrl(what))
                                                                                    : new QFileOpenEvent(what);
      QCoreApplication::postEvent(QCoreApplication::instance(), event);
    };
    if (a.size() == 1) {
      queue(send);
      return;
    }
    // From a timer of its own: the driver takes no step inside a turn.
    auto* inTurn = new QTimer(this);
    connect(inTurn, &QTimer::timeout, this, [inTurn, send] {
      if (BusyTurns::turning()) {
        inTurn->stop();
        inTurn->deleteLater();
        send();
      }
    });
    inTurn->start(0);
  } else if (name == QLatin1String("file-dialog")) {
    const QString mode = a.at(0);
    if (mode != QLatin1String("save") && mode != QLatin1String("directory")) {
      fail(line, QStringLiteral("file-dialog save|directory <initial> [filters] [selected-filter]"));
      return;
    }
    const QPointer<QWidget> parent(mainWindow);
    queue([parent, mode, a] {
      if (!parent) return;
      if (mode == QLatin1String("directory")) {
        dialogDirectory(parent, QStringLiteral("File Dialog"), a.at(1));
      } else {
        QString selected = a.value(3);
        dialogSaveFileName(parent, QStringLiteral("File Dialog"), a.at(1), a.value(2), &selected);
      }
    });
  } else if (name == QLatin1String("menu") || name == QLatin1String("menu-now")) {
    if (mac::test::active()) {
      const QString path = a.at(0);
      queue([this, path, line] {
        QString error;
        if (!mac::test::triggerMenu(path, error)) fail(line, error);
      });
      return;
    }
    QMenuBar* bar = mainWindow->findChild<QMenuBar*>();
    if (bar == nullptr) {
      fail(line, QStringLiteral("the main window has no menu bar"));
      return;
    }
    QList<QAction*> level = bar->actions();
    QAction* found = nullptr;
    for (const QString& part : a.at(0).split(QLatin1Char('/'))) {
      found = nullptr;
      for (QAction* candidate : std::as_const(level)) {
        if (plainText(candidate->text()).compare(plainText(part), Qt::CaseInsensitive) == 0) {
          found = candidate;
          break;
        }
      }
      if (found == nullptr) {
        fail(line, QStringLiteral("no menu entry '%1' in '%2'").arg(part, a.at(0)));
        return;
      }
      level.clear();
      if (QMenu* menu = found->menu()) {
        emit menu->aboutToShow(); // entries that are made when it opens
        level = menu->actions();
      }
    }
    m_found = found;
    whenReady([this] { return !m_found.isNull() && qobject_cast<QAction*>(m_found.data())->isEnabled(); }, 6,
              QStringLiteral("the menu entry '%1' is not enabled").arg(a.at(0)), [this] {
                if (QAction* target = qobject_cast<QAction*>(m_found.data())) {
                  target->trigger();
                }
              },
              mainWindow);
  } else if (name == QLatin1String("row-menu")) {
    const QString id = a.at(0);
    const auto found = std::make_shared<QPointer<QMenu>>();
    whenReady(
        [this, id, found] {
          auto* menu = qobject_cast<QMenu*>(QApplication::activePopupWidget());
          m_waitDetail = popupState();
          if (menu == nullptr || !menu->isVisible()) {
            return false;
          }
          for (QAction* action : menu->actions()) {
            if (action->objectName() == QStringLiteral("command_") + id && action->isVisible()) {
              *found = menu;
              return true;
            }
          }
          m_waitDetail = QStringLiteral("%1; no row of %2 in it").arg(m_waitDetail, id);
          return false;
        },
        6, QStringLiteral("no row of %1 in an open menu").arg(id),
        [this, id, found, line] {
          auto* ribbon = m_main->findChild<Ribbon*>();
          if (ribbon == nullptr || !ribbon->openRowMenu(found->data(), id)) {
            fail(line, QStringLiteral("no row menu of %1: the open menu is no group menu with its row").arg(id));
            return;
          }
          qDebug().noquote() << QStringLiteral("TestDriver: row menu of %1").arg(id);
        });
  } else if (name == QLatin1String("popup") || name == QLatin1String("popup-now")) {
    const QString entry = a.at(0);
    // "Sub/Item" opens the submenu Sub and chooses Item in it (Material ▸
    // More…, mitcad#1046); a whole entry with a slash still matches first.
    const auto rest = std::make_shared<QString>();
    // The rest of "Sub/Item" is chosen in the submenu Sub opened, not in
    // Qt's active popup: a focus event the platform delivers late (under
    // load) makes the parent menu Qt's active popup again while Sub stays
    // open over it (mitcad#1443), and the entry was then never found.
    const bool inSubmenu = std::exchange(m_inSubmenu, false);
    const QPointer<QWidget> submenu = std::exchange(m_submenu, nullptr);
    const auto found = std::make_shared<QPointer<QMenu>>();
    whenReady(
        [this, entry, rest, inSubmenu, submenu, found] {
          QMenu* menu = inSubmenu ? qobject_cast<QMenu*>(submenu.data())
                                  : qobject_cast<QMenu*>(QApplication::activePopupWidget());
          m_waitDetail = popupState();
          if (menu == nullptr || !menu->isVisible()) {
            return false;
          }
          *found = menu;
          rest->clear();
          for (QAction* action : menu->actions()) {
            if (plainText(action->text()).compare(plainText(entry), Qt::CaseInsensitive) == 0 &&
                action->isEnabled()) {
              m_found = action;
              return true;
            }
          }
          // "Rim: *" chooses the first entry that starts with "Rim: " (an
          // entry whose message the test cannot know whole, mitcad#1935).
          if (entry.endsWith(QLatin1Char('*'))) {
            const QString head = plainText(entry.chopped(1));
            for (QAction* action : menu->actions()) {
              if (action->isEnabled() && action->menu() == nullptr &&
                  plainText(action->text()).startsWith(head, Qt::CaseInsensitive)) {
                m_found = action;
                return true;
              }
            }
          }
          // A submenu whose own title has a slash ("Project / Intersect/
          // Intersection Curve", mitcad#4713): each slash in turn.
          for (int slash = entry.indexOf(QLatin1Char('/')); slash > 0;
               slash = entry.indexOf(QLatin1Char('/'), slash + 1)) {
            const QString head = entry.left(slash);
            for (QAction* action : menu->actions()) {
              // By its text before a tab, or whole with what follows the
              // tab ("Appearance\tfx/More…": the fx mark shown, mitcad#4924).
              const QString shown = plainText(action->text());
              if (action->menu() != nullptr && action->isEnabled() &&
                  (shown.section(QLatin1Char('\t'), 0, 0).compare(plainText(head), Qt::CaseInsensitive) == 0 ||
                   shown.compare(plainText(head), Qt::CaseInsensitive) == 0)) {
                m_found = action;
                *rest = entry.mid(slash + 1);
                return true;
              }
            }
          }
          return false;
        },
        6, QStringLiteral("no entry '%1' in an open menu").arg(entry),
        [this, rest, line, found, name] {
          QMenu* menu = found->data();
          QAction* action = qobject_cast<QAction*>(m_found.data());
          if (menu == nullptr || action == nullptr) {
            fail(line, QStringLiteral("the popup menu closed before its entry was chosen"));
            return;
          }
          // A key for a menu, as the keyboard's would be for it while it is
          // the open menu that has the input.
          const auto pressIn = [](QMenu* target, int key, const QString& text) {
            if (mac::test::sendKey(key, Qt::NoModifier, text)) return;
            QKeyEvent offer(QEvent::ShortcutOverride, key, Qt::NoModifier, text);
            offer.ignore();
            QCoreApplication::sendEvent(target, &offer);
            QKeyEvent down(QEvent::KeyPress, key, Qt::NoModifier, text);
            QCoreApplication::sendEvent(target, &down);
            QKeyEvent up(QEvent::KeyRelease, key, Qt::NoModifier, text);
            QCoreApplication::sendEvent(target, &up);
          };
          // The key for the menu that has the entry.
          const auto press = [menu, pressIn](int key, const QString& text) { pressIn(menu, key, text); };
          // A submenu's entry is chosen while the submenu is Qt's active
          // popup. Qt closes the menus a chosen entry came from only when
          // its menu is in the active popup's chain, and a focus event the
          // platform delivers late can leave the parent menu the active
          // popup while the submenu stays open over it (mitcad#1443): the
          // entry then ran and both menus stayed open, taking the keys a
          // script typed next into the editor the entry opened (a new
          // folder's name in ui-browser-reparent, mitcad#5993). Escape
          // closes the submenu, and the parent's entry for it opens it
          // again as the active popup, as the keyboard does in the parent.
          if (rest->isEmpty() && !mac::test::active() && QApplication::activePopupWidget() != menu) {
            auto* parent = qobject_cast<QMenu*>(QApplication::activePopupWidget());
            QAction* opener = nullptr;
            if (parent != nullptr && parent->isVisible()) {
              for (QAction* candidate : parent->actions()) {
                if (candidate->menu() == menu) opener = candidate;
              }
            }
            if (opener != nullptr) {
              const QString text = action->text();
              pressIn(menu, Qt::Key_Escape, QString());
              parent->setActiveAction(opener);
              if (!menu->isVisible()) {
                pressIn(parent, Qt::Key_Right, QString());
              }
              // The submenu's entries may be made again as it opens.
              action = nullptr;
              for (QAction* candidate : menu->actions()) {
                if (candidate->text() == text && candidate->isEnabled()) action = candidate;
              }
              qInfo().noquote() << QStringLiteral("TestDriver: note: the submenu reopened over its menu, active "
                                                  "popup now: %1")
                                       .arg(QApplication::activePopupWidget() == menu ? QStringLiteral("the submenu")
                                                                                      : QStringLiteral("another"));
              if (action == nullptr || !menu->isVisible()) {
                fail(line, QStringLiteral("the submenu's entry was gone when the submenu opened again; %1")
                               .arg(popupState()));
                return;
              }
            }
          }
          if (!rest->isEmpty()) {
            // The submenu current, which opens it (else Right does, as the
            // keyboard opens one), then the rest in it.
            menu->setActiveAction(action);
            if (!action->menu()->isVisible()) {
              press(Qt::Key_Right, QString());
            }
            m_submenu = action->menu();
            m_inSubmenu = true;
            const QString next = *rest;
            queue([this, line, next, name] { run(Step{line, {}, name, {next}}); });
            return;
          }
          // As the keyboard does: the entry current, then Return.
          menu->setActiveAction(action);
          press(Qt::Key_Return, QStringLiteral("\r"));
        });
  } else if (name == QLatin1String("button") || name == QLatin1String("button-now")) {
    QRegularExpression re;
    if (!regex(a.at(0), re)) {
      return;
    }
    if (mac::test::active()) {
      if (a.size() > 1) {
        fail(line, QStringLiteral("button objectName filtering requires Qt controls"));
        return;
      }
      whenReady([re] { return mac::test::buttonExists(re); }, 6,
                QStringLiteral("no native button matching '%1'").arg(a.at(0)), [this, re, line] {
        QString error;
        if (!mac::test::clickButton(re, error)) fail(line, error);
      });
      return;
    }
    const QPointer<QWidget> window = targetWindow();
    const QString identifier = a.size() > 1 ? a.at(1) : QString();
    whenReady(
        [this, re, window, identifier] {
          if (window.isNull()) {
            return false;
          }
          const QList<QAbstractButton*> buttons = window->findChildren<QAbstractButton*>();
          for (QAbstractButton* button : buttons) {
            if (button->isVisibleTo(window.data()) && button->isEnabled() &&
                (identifier.isEmpty() || button->objectName() == identifier) &&
                re.match(plainText(button->text().isEmpty() ? button->accessibleName() : button->text())).hasMatch()) {
              m_found = button;
              return true;
            }
          }
          return false;
        },
        6, QStringLiteral("no button matching '%1'").arg(a.at(0)),
        [this] {
          if (auto* button = qobject_cast<QAbstractButton*>(m_found.data())) {
            button->click();
          }
        },
        window.data());

    // --- Windows
  } else if (name == QLatin1String("focus-dialog")) {
    QRegularExpression re;
    double limit = 10;
    if (!regex(a.at(0), re) || !seconds(1, 10, limit)) {
      return;
    }
    if (mac::test::active()) {
      whenReady([re] { return mac::test::dialogExists(re); }, limit,
                QStringLiteral("no native window matching '%1'").arg(a.at(0)), [this, re] {
        mac::test::focusDialog(re);
        m_notBefore = std::max(m_notBefore, m_clock.elapsed() + 300);
      });
      return;
    }
    whenReady(
        [this, re] {
          m_found = nullptr;
          const QWidgetList widgets = QApplication::topLevelWidgets();
          for (QWidget* widget : widgets) {
            if (widget == m_main.data() || widget == topWindow() || qobject_cast<GlassCard*>(widget) != nullptr ||
                !widget->isVisible() || !dialogMatches(widget, re)) {
              continue;
            }
            m_found = widget;
            if (widget == QApplication::activeModalWidget()) {
              break;
            }
          }
          return !m_found.isNull();
        },
        limit, QStringLiteral("no window with a title matching '%1'").arg(a.at(0)),
        [this] {
          m_dialog = qobject_cast<QWidget*>(m_found.data());
          if (!m_dialog.isNull()) {
            m_dialog->raise();
            m_dialog->activateWindow();
            qDebug().noquote() << QStringLiteral("TestDriver: dialog '%1'").arg(m_dialog->windowTitle());
          }
          m_notBefore = std::max(m_notBefore, m_clock.elapsed() + 300);
        });
  } else if (name == QLatin1String("workspace")) {
    // workspace DESIGN|SIMULATE|MAKE|RENDER|DRAWING: the toolbar panel's workspace chosen as
    // its selector's list chooses it (mitcad#1990; the Docked tab row's
    // selector too, mitcad#2082), so that a script's next step finds that
    // workspace's tabs; nothing in a layout without the selector (the macOS
    // Floating title bar), where every tab is in sight. The list itself is
    // clicked by the UI tests (tools/ui-workspaces-test.sh).
    auto* ribbon = m_main ? m_main->findChild<Ribbon*>() : nullptr;
    if (ribbon == nullptr || !ribbon->hasWorkspaceSelector()) {
      qDebug().noquote() << QStringLiteral("TestDriver: workspace %1: no selector in this layout").arg(a.at(0));
    } else {
      ribbon->setWorkspace(a.at(0).toUpper());
    }
  } else if (name == QLatin1String("show-workspace")) {
    // show-workspace DESIGN|RENDER: that workspace shown in either layout
    // (mitcad#2092): chosen in the toolbar panel's selector as `workspace`
    // does, or in the Docked layout by a click on its tab (RENDER, or SOLID
    // for the Design workspace).
    auto* ribbon = m_main ? m_main->findChild<Ribbon*>() : nullptr;
    const QString workspace = a.at(0).toUpper();
    if (workspace != QLatin1String("DESIGN") && workspace != QLatin1String("RENDER")) {
      fail(line, QStringLiteral("show-workspace DESIGN|RENDER"));
      return;
    }
    if (ribbon != nullptr && ribbon->isPanel()) {
      ribbon->setWorkspace(workspace);
    } else {
      Step click = step;
      click.name = QStringLiteral("click-logged");
      click.args = QStringList{workspace == QLatin1String("RENDER") ? QStringLiteral("^Ribbon tab RENDER at ")
                                                                    : QStringLiteral("^Ribbon tab SOLID at ")};
      run(click);
    }
  } else if (name == QLatin1String("leave-start-page")) {
    // The Start page left as a user does (mitcad#1990): a click on the
    // design's tab in the Floating title row, where the toolbar panel is
    // hidden over the page; on the SOLID tab elsewhere. A click-logged step
    // at that place.
    auto* ribbon = m_main ? m_main->findChild<Ribbon*>() : nullptr;
    Step click = step;
    click.name = QStringLiteral("click-logged");
    click.args = QStringList{ribbon != nullptr && ribbon->isPanel() ? QStringLiteral("^Document tab shown at ")
                                                                    : QStringLiteral("^Ribbon tab SOLID at ")};
    run(click);
  } else if (name == QLatin1String("focus-main")) {
    m_dialog = nullptr;
    if (mac::test::active()) {
      mac::test::focusMain();
      mac::test::requestKeyEventFocus();
      whenReady([this] {
        if (mac::test::keyEventFocusReady()) return true;
        m_waitDetail = mac::test::keyEventFocusDiagnostic();
        return false;
      }, 6, QStringLiteral("native main window did not become the active input target"));
    }
    m_notBefore = std::max(m_notBefore, m_clock.elapsed() + 300);

    // --- The log
  } else if (name == QLatin1String("mark")) {
    m_mark = lineCount();
  } else if (name == QLatin1String("wait-log") || name == QLatin1String("expect-log") ||
             name == QLatin1String("expect-ever")) {
    QRegularExpression re;
    double limit = 0;
    if (!regex(a.at(0), re) || !seconds(1, name == QLatin1String("wait-log") ? 30 : 6, limit)) {
      return;
    }
    const bool ever = name == QLatin1String("expect-ever");
    const int from = ever ? 0 : m_mark;
    // On a failure, the last line that begins as the regex does (mitcad#5246):
    // the state the app logged instead shows in the failure message.
    QString begins = a.at(0);
    if (begins.startsWith(QLatin1Char('^'))) {
      begins.remove(0, 1);
    } else {
      begins.clear();
    }
    const qsizetype special = begins.indexOf(QRegularExpression(QStringLiteral("[\\\\.*+?\\[\\](){}|$^]")));
    if (special >= 0) {
      begins.truncate(special);
    }
    const qsizetype colon = begins.indexOf(QStringLiteral(": "));
    if (colon >= 0) {
      begins.truncate(colon + 2);
    }
    const QRegularExpression like(begins.size() >= 8
                                      ? QStringLiteral("^") + QRegularExpression::escape(begins)
                                      : QString());
    whenReady([this, re, from, like] {
      if (findLine(re, from) >= 0) {
        return true;
      }
      QString nearest;
      if (!like.pattern().isEmpty() && findLastLine(like, from, &nearest) >= 0) {
        m_waitDetail = QStringLiteral("the last line like it: '%1'").arg(nearest);
      }
      return false;
    }, limit,
              QStringLiteral("'%1' is not in the log%2").arg(a.at(0), ever ? QString() : QStringLiteral(" since the mark")));
  } else if (name == QLatin1String("expect-no-log") || name == QLatin1String("expect-no-log-now") ||
             name == QLatin1String("expect-never")) {
    QRegularExpression re;
    if (!regex(a.at(0), re)) {
      return;
    }
    QString found;
    if (findLine(re, name == QLatin1String("expect-never") ? 0 : m_mark, &found) >= 0) {
      fail(line, QStringLiteral("'%1' is in the log: %2").arg(a.at(0), found));
      return;
    }
  } else if (name == QLatin1String("capture")) {
    QRegularExpression re;
    double limit = 10;
    if (!regex(a.at(1), re) || !seconds(2, 10, limit)) {
      return;
    }
    const QString variable = a.at(0);
    const auto value = std::make_shared<QString>();
    whenReady(
        [this, re, value] {
          QRegularExpressionMatch match;
          if (findLastLine(re, m_mark, nullptr, &match) < 0) {
            return false;
          }
          *value = match.lastCapturedIndex() >= 1 ? match.captured(1) : match.captured(0);
          return true;
        },
        limit, QStringLiteral("'%1' is not in the log since the mark").arg(a.at(1)),
        [this, variable, value] { m_vars.insert(variable, *value); });
  } else if (name == QLatin1String("set") || name == QLatin1String("tab-focus-value")) {
    const bool textOnly = name == QLatin1String("tab-focus-value") &&
                          QGuiApplication::styleHints()->tabFocusBehavior() != Qt::TabFocusAllControls;
    m_vars.insert(a.at(0), a.at(textOnly ? 2 : 1));
  } else if (name == QLatin1String("capture-footprint") || name == QLatin1String("expect-footprint-within")) {
    const double now = processFootprintMb();
    if (now < 0) { fail(line, QStringLiteral("the process footprint is not known on this system")); return; }
    if (name == QLatin1String("capture-footprint")) {
      m_vars.insert(a.at(0), QString::number(now, 'f', 1));
      qDebug().noquote() << QStringLiteral("TestDriver: footprint %1 %2 MB").arg(a.at(0)).arg(now, 0, 'f', 1);
      return;
    }
    double limit = 0;
    if (!m_vars.contains(a.at(0)) || !toNumber(a.at(1), limit)) {
      fail(line, QStringLiteral("expect-footprint-within <captured name> <MB>")); return;
    }
    const double before = m_vars.value(a.at(0)).toDouble();
    qDebug().noquote() << QStringLiteral("TestDriver: footprint %1 MB, %2 MB since %3")
                              .arg(now, 0, 'f', 1).arg(now - before, 0, 'f', 1).arg(a.at(0));
    if (now - before > limit) {
      fail(line, QStringLiteral("the footprint grew %1 MB since %2 (%3 to %4 MB), more than %5 MB")
                     .arg(now - before, 0, 'f', 1).arg(a.at(0)).arg(before, 0, 'f', 1).arg(now, 0, 'f', 1)
                     .arg(limit, 0, 'f', 0));
    }
  } else if (name == QLatin1String("log-process-time")) {
    // log-process-time <name>: the processor time of the process (all its
    // threads, the browser engine's in it too) and of its main thread since
    // the last such step (the first: since the start), as ${name},
    // ${name}main and ${name}wall in ms (mitcad#5745).
    static qint64 lastWall = 0;
    static qint64 lastProcess = 0;
    static qint64 lastThread = 0;
    const qint64 wall = m_clock.elapsed();
    const qint64 process = driverProcessCpuMs();
    const qint64 thread = driverThreadCpuMs();
    if (process < 0 || thread < 0) {
      fail(line, QStringLiteral("the processor time is not known on this system"));
      return;
    }
    const qint64 wallMs = wall - lastWall;
    const qint64 processMs = process - lastProcess;
    const qint64 threadMs = thread - lastThread;
    lastWall = wall;
    lastProcess = process;
    lastThread = thread;
    m_vars.insert(a.at(0), QString::number(processMs));
    m_vars.insert(a.at(0) + QStringLiteral("main"), QString::number(threadMs));
    m_vars.insert(a.at(0) + QStringLiteral("wall"), QString::number(wallMs));
    qDebug().noquote() << QStringLiteral("TestDriver: process time %1: %2 ms in %3 ms, main thread %4 ms")
                              .arg(a.at(0))
                              .arg(processMs)
                              .arg(wallMs)
                              .arg(threadMs);
  } else if (name == QLatin1String("expect-less")) {
    double smaller = 0;
    double larger = 0;
    if (!toNumber(a.at(0), smaller) || !toNumber(a.at(1), larger)) {
      fail(line, QStringLiteral("expect-less <smaller> <larger>: not a number"));
      return;
    }
    if (!(smaller < larger)) {
      fail(line, QStringLiteral("%1 is not less than %2").arg(smaller, 0, 'g', 12).arg(larger, 0, 'g', 12));
      return;
    }
  } else if (name == QLatin1String("expect-near")) {
    double actual = 0;
    double expected = 0;
    double relative = 1e-6;
    double absolute = 0.01;
    if (!toNumber(a.at(0), actual)) {
      fail(line, QStringLiteral("'%1' is not a number").arg(a.at(0)));
      return;
    }
    if (!toNumber(a.at(1), expected) || (a.size() > 2 && !toNumber(a.at(2), relative)) ||
        (a.size() > 3 && !toNumber(a.at(3), absolute))) {
      fail(line, QStringLiteral("expect-near <actual> <expected> [rel] [abs]: not a number"));
      return;
    }
    if (qAbs(actual - expected) > std::max(relative * qAbs(expected), absolute)) {
      fail(line, QStringLiteral("%1, expected %2 (rel %3, abs %4)").arg(actual, 0, 'g', 12).arg(expected, 0, 'g', 12)
                     .arg(relative).arg(absolute));
      return;
    }

    // --- A 3D mouse (mitcad#951): the input its backend gives
  } else if (name == QLatin1String("wait-idle")) {
    double limit = 60;
    if (!seconds(0, 60, limit)) {
      return;
    }
    whenReady([this] { return !computing(); }, limit, QStringLiteral("the app is still computing"));
  } else if (name == QLatin1String("background-job")) {
    const QMutexLocker lock(&m_mutex);
    m_backgroundJobs.append(a.at(0));
  } else if (name == QLatin1String("sleep")) {
    double milliseconds = 0;
    if (!toNumber(a.at(0), milliseconds)) {
      fail(line, QStringLiteral("'%1' is not a number of milliseconds").arg(a.at(0)));
      return;
    }
    const auto clock = std::make_shared<QElapsedTimer>();
    clock->start();
    whenReady([clock, milliseconds] { return clock->elapsed() >= milliseconds; }, milliseconds / 1000.0 + 5,
              QStringLiteral("sleep"));
  } else if (name == QLatin1String("rest")) {
    // rest <ms>: as sleep, but the driver's timer stops for the time
    // (mitcad#5745): MitCad at rest without the driver's ticks every
    // m_stepMs, one timer of its own brings the next step.
    double milliseconds = 0;
    if (!toNumber(a.at(0), milliseconds) || milliseconds < 0 || milliseconds > 600000) {
      fail(line, QStringLiteral("'%1' is not a number of milliseconds up to 600000").arg(a.at(0)));
      return;
    }
    m_timer->stop();
    QTimer::singleShot(static_cast<int>(milliseconds), this, [this] {
      if (!m_finished) {
        m_timer->start();
      }
    });
  } else if (name == QLatin1String("screenshot") || name == QLatin1String("screenshot-now") ||
             name == QLatin1String("screenshot-view") || name == QLatin1String("screenshot-widget")) {
    // screenshot-widget <name> <png>: the main window's screenshot cut to
    // a widget, such as the timeline (timelineDock, mitcad#961).
    QWidget* crop = nullptr;
    if (name == QLatin1String("screenshot-widget")) {
      crop = namedWidget(mainWindow, a.at(0));
      if (crop == nullptr || !crop->isVisible()) {
        fail(line, QStringLiteral("no visible widget %1 to take a screenshot of").arg(a.at(0)));
        return;
      }
    }
    const QString path = a.at(crop != nullptr ? 1 : 0);
    if (!saveScreenshot(path, name == QLatin1String("screenshot-view"), crop)) {
      fail(line, QStringLiteral("could not save the screenshot %1").arg(path));
      return;
    }
  } else if (name == QLatin1String("screenshot-screen")) {
    if (headlessUiTest()) {
      // No window server: the visible Qt windows as the offscreen screen
      // shows them, without native chrome, glass or the 3D scene.
      QDir().mkpath(QFileInfo(a.at(0)).absolutePath());
      if (!saveHeadlessScreen(a.at(0))) {
        fail(line, QStringLiteral("could not save the screenshot %1 (no visible Qt window)").arg(a.at(0)));
        return;
      }
    } else {
#ifdef Q_OS_MACOS
      QDir().mkpath(QFileInfo(a.at(0)).absolutePath());
      if (!mac::captureOwnWindows(a.at(0))) {
        fail(line, QStringLiteral("could not save the screenshot %1 (no window on the screen?)").arg(a.at(0)));
        return;
      }
#else
      fail(line, QStringLiteral("screenshot-screen is available on macOS only"));
      return;
#endif
    }
  } else if (name == QLatin1String("screenshot-dialog") || name == QLatin1String("screenshot-popup") ||
             name == QLatin1String("screenshot-tooltip")) {
    // screenshot-popup <png>: the open popup (a drop-down's list, a menu)
    // as Qt draws it (mitcad#2851: a language's pictures of Preferences'
    // open language list); in the same branch as screenshot-dialog, as the
    // chain's links are counted (C1061 above). screenshot-tooltip <png>:
    // the tooltip on show (Qt's QTipLabel, the visible top-level widget of
    // the tooltip type), its text in the log (mitcad#5945: the Browser's
    // study eyes' tips for a look check; the main window's screenshot
    // leaves the tip's own window out).
    const bool popup = name == QLatin1String("screenshot-popup");
    const bool tooltip = name == QLatin1String("screenshot-tooltip");
    QWidget* window = nullptr;
    if (tooltip) {
      for (QWidget* top : QApplication::topLevelWidgets()) {
        if (top->isVisible() && top->windowType() == Qt::ToolTip && top->inherits("QTipLabel")) {
          window = top;
          break;
        }
      }
      if (window == nullptr) {
        fail(line, QStringLiteral("no tooltip on show to take a screenshot of"));
        return;
      }
      const auto* label = qobject_cast<const QLabel*>(window);
      // Not a "TestDriver: " line: the script's wait-log reads it.
      qDebug().noquote() << QStringLiteral("Tooltip shown: %1")
                                .arg(label != nullptr ? label->text() : QString());
    } else {
      window = popup ? QApplication::activePopupWidget() : targetWindow();
    }
    if (popup && window == nullptr) {
      fail(line, QStringLiteral("no open popup to take a screenshot of"));
      return;
    }
    QDir().mkpath(QFileInfo(a.at(0)).absolutePath());
    // A submenu with the menus it was opened from (mitcad#5577): each at its
    // place in one picture of the room they take, transparent between them.
    const QList<QWidget*> chain = popup ? openPopups() : QList<QWidget*>();
    QPixmap composed;
    if (chain.size() > 1) {
      QRect room;
      for (const QWidget* open : chain) room |= open->geometry();
      const qreal ratio = window->devicePixelRatioF();
      composed = QPixmap((QSizeF(room.size()) * ratio).toSize());
      composed.setDevicePixelRatio(ratio);
      composed.fill(Qt::transparent);
      QPainter painter(&composed);
      for (QWidget* open : chain) painter.drawPixmap(open->geometry().topLeft() - room.topLeft(), open->grab());
    }
    if (mac::test::active() && !popup && !tooltip
            ? !mac::test::screenshot(a.at(0))
            : (window == nullptr || !(composed.isNull() ? window->grab() : composed).save(a.at(0)))) {
      fail(line, QStringLiteral("could not save the screenshot %1").arg(a.at(0)));
      return;
    }
    // What was grabbed, and whether the window system has shown it
    // (exposed): a window it never exposed is never painted on the screen,
    // so a picture of the screen shows it empty (mitcad#2851). Then the
    // picture's file: the hidden display has no title bars, so a look
    // script tells each picture's window by its title here (mitcad#5577).
    if (window != nullptr) {
      const QWindow* handle = window->window()->windowHandle();
      const QRect rect = window->frameGeometry();
      qDebug().noquote() << QStringLiteral("TestDriver: %1 of %2 '%3', %4 x %5 at %6,%7, exposed %8, saved as %9")
                                .arg(name, QString::fromLatin1(window->metaObject()->className()),
                                     window->windowTitle())
                                .arg(rect.width())
                                .arg(rect.height())
                                .arg(rect.x())
                                .arg(rect.y())
                                .arg(handle != nullptr && handle->isExposed() ? QStringLiteral("yes")
                                                                              : QStringLiteral("no"))
                                .arg(a.at(0));
    }
  } else if (name == QLatin1String("quit")) {
    double code = 0;
    if (a.size() > 0 && !toNumber(a.at(0), code)) {
      fail(line, QStringLiteral("'%1' is not an exit code").arg(a.at(0)));
      return;
    }
    if (static_cast<int>(code) == 0 && !verifyHeadlessCompletion()) {
      return;
    }
    qDebug().noquote() << QStringLiteral("TestDriver: quit (%1 of %2 steps)").arg(m_next).arg(m_steps.size());
    leave(static_cast<int>(code));
  } else if (name == QLatin1String("kill")) {
    if (!verifyHeadlessCompletion()) {
      return;
    }
    qDebug().noquote() << QStringLiteral("TestDriver: kill (%1 of %2 steps)").arg(m_next).arg(m_steps.size());
    std::_Exit(0);
  } else if (name == QLatin1String("stay")) {
    m_stay = true;
  }
}

} // namespace mitcad
