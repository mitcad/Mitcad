// SPDX-License-Identifier: MIT
// Test steps for the design windows and their tabs: windows captured, focused and checked, the
// system window menu and menu bar, a window's state, place and size.
// Split from TestDriver.cpp (mitcad#2173), so that a UI test depends on the
// step areas it uses; the steps are described in TestDriver.hpp.
#include "TestDriver.hpp"
#include "TestDriverSupport.hpp"
#include "Diagnostics.hpp"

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
#include <QClipboard>
#include <QColor>
#include <QComboBox>
#include <QContextMenuEvent>
#include <QDir>
#include <QDockWidget>
#include <QEnterEvent>
#include <QEvent>
#include <QFile>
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
#include <QRegion>
#include <QRegularExpression>
#include <QScreen>
#include <QScrollArea>
#include <QSet>
#include <QSettings>
#include <QShortcut>
#include <QStyleHints>
#include <QThread>
#include <QTimer>
#include <QToolBar>
#include <QToolButton>
#include <QToolTip>
#include <QTreeWidget>
#include <QTreeWidgetItemIterator>
#include <QTextDocument>
#include <QWheelEvent>
#include <QWidget>
#include <QWindow>
#include <QtGlobal>
#include <QtLogging>

#include "../platform/MacChrome.hpp"
#include "../platform/MacTestApplication.hpp"
#include "../platform/NativeTestInput.hpp"
#include "../platform/WindowsFrame.hpp"
#include "../OcctViewer.hpp"
#include "../DocumentFrame.hpp"
#include "../MainWindow.hpp"
#include "../WindowManager.hpp"
#include "../update/UpdateController.hpp"
#include "../view/SpaceMouseController.hpp"
#include "../view/ViewController.hpp"
#include "../view/ViewEdges.hpp"
#include "../sketch/SketchController.hpp"
#include "../sketch/SketchOverlay.hpp"
#include "../sketch/SketchTool.hpp"
#include "../browser/TimelineWidget.hpp"
#include "GlassCard.hpp"
#include "MenuBarReveal.hpp"
#include "Ribbon.hpp"
#include "TestSync.hpp"
#include "HangWatchdog.hpp"
#include "SessionLog.hpp"
#include "Dialogs.hpp"
#include "DisplayMeshes.hpp"
#include "Icons.hpp"
#include "ComputeProgress.hpp"
#include "Theme.hpp"
#include "TreeItemDelegate.hpp"
#include "mitcad/geometry/geometry.hpp"
#include "mitcad/io/mesh.hpp"

namespace mitcad {

using namespace testdriver;

namespace {

// The design's tabs: the system window tabs of the 0.48 macOS presentation,
// else the document frame's own (the shared Qt UI; one design, one tab).
int documentTabCount(MainWindow* window) {
#ifdef MITCAD_MAC_UI
  return mac::documentWindowTabCount(window);
#else
  const DocumentFrame* frame = DocumentFrame::containing(window);
  return frame != nullptr ? int(frame->documents().size()) : 1;
#endif
}

bool documentTabSelected(MainWindow* window) {
#ifdef MITCAD_MAC_UI
  return mac::documentWindowTabSelected(window);
#else
  const DocumentFrame* frame = DocumentFrame::containing(window);
  return frame != nullptr ? frame->activeDocument() == window : window->isActiveWindow();
#endif
}

const TestDriver::StepSpec kStepSpecs[] = {
    {"capture-document-window", 1, 1, TestDriver::kIdle},
    {"focus-document-window", 1, 1, TestDriver::kInputOfMain},
    {"focus-document-path", 1, 1, TestDriver::kInputOfMain},
    {"system-window-menu", 1, 1, TestDriver::kInputOfMain},
#ifdef Q_OS_MACOS
    {"expect-system-menu-bar", 1, -1, TestDriver::kIdle},
    // An item of the AppKit menu bar by its title (a regex) and its key
    // equivalent (none when omitted): a command with a key sequence shows
    // it in its title and has none (mitcad#2095).
    {"expect-system-menu-item", 1, 2, TestDriver::kIdle},
#endif
    {"expect-window-key", 3, 3, TestDriver::kIdle},
    {"expect-document-windows", 1, 1, TestDriver::kIdle},
    {"expect-document-window-gone", 1, 1, TestDriver::kIdle},
    {"expect-document-window-active", 1, 1, TestDriver::kIdle},
    {"expect-document-tabs", 1, 1, TestDriver::kIdle},
    {"expect-document-tab-selected", 1, 1, TestDriver::kIdle},
    {"native-resize", 2, 2, TestDriver::kInputOfMain},
    {"window-resize", 2, 2, TestDriver::kInputOfMain},
    {"window-state", 1, 1, TestDriver::kIdle},
    {"expect-window-state", 1, 1, TestDriver::kIdle},
    {"capture-window-state", 1, 1, TestDriver::kIdle},
    {"window-move", 2, 2, TestDriver::kIdle},
    // macOS: the system's own full screen toggled as Control+Command+F and
    // the green button toggle it (mitcad#3150).
    {"system-full-screen", 0, 0, TestDriver::kInputOfMain},
    // Settings over the full-screen design (mitcad#7289).
    {"system-menu", 1, 1, TestDriver::kInputOfMain},
    {"watch-active-space", 0, 0, TestDriver::kIdle},
    {"expect-settings-placed", 1, 1, TestDriver::kIdle},
    // The close button of this test's Qt document window (mitcad#3341).
    {"window-close", 0, 0, TestDriver::kInputOfMain},
    // A captured design closed as its tab's × closes it, without input to
    // any window (mitcad#4641: closed while a design list is open;
    // mitcad#6498: while a dialog of its own blocks it, as Exit in another
    // window closes it).
    {"close-document", 1, 1, TestDriver::kIdle},
};

} // namespace

const TestDriver::StepArea TestDriver::kDocumentWindowSteps{
    kStepSpecs, std::size(kStepSpecs), &TestDriver::runDocumentWindowStep};

void TestDriver::runDocumentWindowStep(const QString& name, const QStringList& a, int line) {
  QWidget* mainWindow = m_main.data();
  if (name == QLatin1String("capture-document-window")) {
    auto* window = qobject_cast<MainWindow*>(mainWindow);
    if (!window) { fail(line, QStringLiteral("capture-document-window requires a live document")); return; }
    m_documentWindows.insert(a.at(0), window);
  } else if (name == QLatin1String("focus-document-window")) {
    const QPointer<QWidget> captured = m_documentWindows.value(a.at(0));
    auto* window = qobject_cast<MainWindow*>(captured.data());
    WindowManager* manager = WindowManager::instance();
    if (!window || !manager || !manager->windows().contains(window)) {
      fail(line, QStringLiteral("document window '%1' is not open").arg(a.at(0))); return;
    }
    manager->activateWindow(window);
    findMain();
  } else if (name == QLatin1String("focus-document-path")) {
    WindowManager* manager = WindowManager::instance();
    MainWindow* window = manager ? manager->findByPath(a.at(0)) : nullptr;
    if (!window) { fail(line, QStringLiteral("document path '%1' is not open").arg(a.at(0))); return; }
    manager->activateWindow(window);
    findMain();
#ifdef Q_OS_MACOS
  } else if (name == QLatin1String("expect-system-menu-bar")) {
    const QPointer<DocumentFrame> frame = DocumentFrame::containing(qobject_cast<MainWindow*>(mainWindow));
    whenReady([this, frame, expected = a] {
      return frame && mac::systemMenuBarMatches(*frame->menuBar(), expected, m_waitDetail);
    }, 5, QStringLiteral("the native system menu bar or application roles did not match [%1]").arg(a.join(QStringLiteral(", "))));
  } else if (name == QLatin1String("expect-system-menu-item")) {
    if (QGuiApplication::platformName().startsWith(QLatin1String("offscreen"))) {
      // Qt's offscreen platform has no AppKit menu bar.
      qInfo().noquote() << QStringLiteral("TestDriver: system menu item not checked (offscreen): %1").arg(a.at(0));
    } else {
      whenReady([this, title = a.at(0), key = a.value(1)] {
        return mac::systemMenuItemMatches(title, key, m_waitDetail);
      }, 5, QStringLiteral("no AppKit menu item matched %1 with the key equivalent '%2'").arg(a.at(0), a.value(1)));
    }
#endif
  } else if (name == QLatin1String("system-window-menu")) {
    const QPointer<QWidget> presenter = mainWindow;
    whenReady([this, presenter, entry = a.at(0)] {
      if (!presenter) return false;
      QString error;
      const bool dispatched = mac::triggerDocumentWindowMenu(presenter, entry, error);
      m_waitDetail = error;
      return dispatched;
    }, 6, QStringLiteral("the owned document's system Window menu could not dispatch '%1'").arg(a.at(0)));
  } else if (name == QLatin1String("expect-window-key")) {
    int key = 0;
    Qt::KeyboardModifiers modifiers;
    QString text;
    QString error;
    if (!parseKeySpec(a.at(0), key, modifiers, text, error)) { fail(line, error); return; }
    const QRegularExpression entries(a.at(2));
    if (!entries.isValid()) {
      fail(line, QStringLiteral("bad regular expression '%1': %2").arg(a.at(2), entries.errorString())); return;
    }
    const QKeySequence wanted(QKeyCombination(modifiers, static_cast<Qt::Key>(key)));
    const QPointer<MainWindow> window = qobject_cast<MainWindow*>(mainWindow);
    whenReady([this, window, wanted, entries, object = a.at(1)] {
      const QMenu* menu = window ? window->menuBar()->findChild<QMenu*>(object) : nullptr;
      if (menu == nullptr) {
        m_waitDetail = QStringLiteral("no such menu");
        return false;
      }
      // Every shown action of the design window with the key, once each: the
      // window's own, its menus' and its other widgets'.
      QSet<QAction*> found;
      QList<QWidget*> widgets = window->findChildren<QWidget*>();
      widgets.prepend(window.data());
      for (const QWidget* widget : std::as_const(widgets)) {
        const QList<QAction*> actions = widget->actions();
        for (QAction* action : actions) {
          if (action->isVisible() && action->shortcuts().contains(wanted)) found.insert(action);
        }
      }
      const QString shown = menuEntries(*menu).join(QStringLiteral(" | "));
      QAction* only = found.size() == 1 ? *found.cbegin() : nullptr;
      const bool inMenu = only != nullptr && menu->actions().contains(only);
      // With the menu bar hidden the key works only as the window's own.
      const bool reached = only != nullptr && (!MenuBarReveal::instance().keepsHidden(window->menuBar()) ||
                                               window->actions().contains(only));
      m_waitDetail = QStringLiteral("%1 shown actions with the key, in the menu: %2, the window's: %3, the menu: %4")
                         .arg(QString::number(found.size()), inMenu ? QStringLiteral("yes") : QStringLiteral("no"),
                              reached ? QStringLiteral("yes") : QStringLiteral("no"), shown);
      return inMenu && reached && entries.match(shown).hasMatch();
    }, 5, QStringLiteral("%1 is not the key of exactly one shown action, the one now in %2").arg(a.at(0), a.at(1)));
  } else if (name == QLatin1String("expect-document-windows")) {
    bool valid = false;
    const int expected = a.at(0).toInt(&valid);
    if (!valid || expected < 0) { fail(line, QStringLiteral("expected a non-negative document count")); return; }
    const QPointer<WindowManager> manager = WindowManager::instance();
    whenReady([manager, expected] { return manager && manager->windows().size() == expected; }, 5,
              QStringLiteral("expected %1 open document windows").arg(expected));
  } else if (name == QLatin1String("expect-document-tabs")) {
    bool valid = false;
    const int expected = a.at(0).toInt(&valid);
    const QPointer<MainWindow> window = qobject_cast<MainWindow*>(mainWindow);
    if (!valid || expected < 1 || !window) {
      fail(line, QStringLiteral("expected a positive native document tab count")); return;
    }
    whenReady([window, expected] { return window && documentTabCount(window) == expected; }, 5,
              QStringLiteral("expected %1 actual native document tabs").arg(expected));
  } else if (name == QLatin1String("expect-document-tab-selected")) {
    const QPointer<MainWindow> captured = qobject_cast<MainWindow*>(m_documentWindows.value(a.at(0)).data());
    const QPointer<WindowManager> manager = WindowManager::instance();
    if (!captured || !manager) {
      fail(line, QStringLiteral("document window '%1' was not captured or is closed").arg(a.at(0))); return;
    }
    whenReady([manager, captured] {
      return manager && captured && manager->windows().contains(captured.data()) &&
          manager->activeWindow() == captured.data() && documentTabSelected(captured);
    }, 5, QStringLiteral("document window '%1' is not both the logical active document and actual selected native tab").arg(a.at(0)));
  } else if (name == QLatin1String("expect-document-window-active")) {
    const QPointer<QWidget> captured = m_documentWindows.value(a.at(0));
    const QPointer<WindowManager> manager = WindowManager::instance();
    if (!captured || !manager) {
      fail(line, QStringLiteral("document window '%1' was not captured or is closed").arg(a.at(0))); return;
    }
    whenReady([manager, captured] { return manager && captured && manager->activeWindow() == captured.data(); },
              5, QStringLiteral("document window '%1' did not become active").arg(a.at(0)));
  } else if (name == QLatin1String("expect-document-window-gone")) {
    if (!m_documentWindows.contains(a.at(0))) {
      fail(line, QStringLiteral("document window '%1' was not captured").arg(a.at(0))); return;
    }
    const QPointer<QWidget> captured = m_documentWindows.value(a.at(0));
    const QPointer<WindowManager> manager = WindowManager::instance();
    whenReady([manager, captured] {
      auto* window = qobject_cast<MainWindow*>(captured.data());
      return !window || (manager && !manager->windows().contains(window));
    }, 5, QStringLiteral("document window '%1' remained open").arg(a.at(0)));
  } else if (name == QLatin1String("window-state") || name == QLatin1String("expect-window-state")) {
    const QString state = a.at(0);
    if (state != QLatin1String("normal") && state != QLatin1String("minimized") && state != QLatin1String("fullscreen") &&
        state != QLatin1String("maximized")) {
      fail(line, QStringLiteral("%1 normal|minimized|maximized|fullscreen").arg(name)); return;
    }
    if (name == QLatin1String("window-state")) {
      queue([this, state, line] {
        if (mac::test::active()) {
          QString error;
          if (!mac::test::setDocumentState(state, error)) fail(line, error);
        } else if (m_main) {
          if (state == QLatin1String("minimized")) m_main->window()->showMinimized();
          else if (state == QLatin1String("fullscreen")) m_main->window()->showFullScreen();
          else if (state == QLatin1String("maximized")) m_main->window()->showMaximized();
          else m_main->window()->showNormal();
        } else fail(line, QStringLiteral("window-state requires a main window"));
      });
    } else {
      whenReady([this, state] {
        if (mac::test::active()) return mac::test::documentState() == state;
        return m_main && (m_main->window()->isMinimized() ? QStringLiteral("minimized") :
                         m_main->window()->isFullScreen() ? QStringLiteral("fullscreen") :
                         m_main->window()->isMaximized() ? QStringLiteral("maximized") : QStringLiteral("normal")) == state;
      }, 10, QStringLiteral("the document did not become %1").arg(state));
    }
  } else if (name == QLatin1String("capture-window-state")) {
    // The window's state as the system has it, into ${var} in
    // expect-window-state's words: Qt tells the maximized state asked for
    // at once, but on Windows only a window the system zoomed is maximized
    // (Windows' session 0 of the UI tests does not maximize the app's
    // window, and Qt reports it normal again after its next resize).
    if (mac::test::active()) {
      m_vars.insert(a.at(0), mac::test::documentState());
    } else if (m_main) {
      const QWidget* top = m_main->window();
      bool maximized = top->isMaximized();
#ifdef Q_OS_WIN
      maximized = maximized && win::windowZoomed(top);
#endif
      const QString state = top->isMinimized()    ? QStringLiteral("minimized")
                            : top->isFullScreen() ? QStringLiteral("fullscreen")
                            : maximized           ? QStringLiteral("maximized")
                                                  : QStringLiteral("normal");
      m_vars.insert(a.at(0), state);
      qDebug().noquote() << QStringLiteral("TestDriver: window state %1: %2 (Qt: %3maximized)")
                                .arg(a.at(0), state, top->isMaximized() ? QString() : QStringLiteral("not "));
    } else {
      fail(line, QStringLiteral("capture-window-state requires a main window"));
    }
  } else if (name == QLatin1String("window-move")) {
    double x = 0, y = 0;
    if (!toNumber(a.at(0), x) || !toNumber(a.at(1), y) || std::abs(x) > 10000 || std::abs(y) > 10000) {
      fail(line, QStringLiteral("window-move expects screen-relative offsets -10000..10000")); return;
    }
    queue([this, x, y, line] {
      if (mac::test::active()) {
        QString error;
        if (!mac::test::moveDocument(qRound(x), qRound(y), error)) fail(line, error);
      } else if (m_main && m_main->screen()) {
        m_main->window()->move(m_main->screen()->availableGeometry().topLeft() + QPoint(qRound(x), qRound(y)));
      } else fail(line, QStringLiteral("window-move requires a main window and screen"));
    });
  } else if (name == QLatin1String("native-resize") || name == QLatin1String("window-resize")) {
    if (name == QLatin1String("native-resize") && !mac::test::active()) {
      fail(line, QStringLiteral("native-resize requires the native macOS UI")); return;
    }
    double width = 0;
    double height = 0;
    if (!toNumber(a.at(0), width) || !toNumber(a.at(1), height) || width < 820 || height < 520 ||
        width > 10000 || height > 10000) {
      fail(line, QStringLiteral("%1 expects width 820..10000 and height 520..10000").arg(name));
      return;
    }
    queue([this, width, height, line] {
      if (mac::test::active()) {
        QString error;
        if (!mac::test::resizeDocument(int(width), int(height), error)) fail(line, error);
      } else if (m_main) {
        m_main->window()->resize(int(width), int(height));
      } else {
        fail(line, QStringLiteral("window-resize requires a main window"));
      }
    });
    m_notBefore = std::max(m_notBefore, m_clock.elapsed() + 300);
  } else if (name == QLatin1String("system-full-screen")) {
    queue([this, line] {
      QString error;
      if (!m_main || !mac::toggleSystemFullScreen(m_main.data(), error)) {
        fail(line, error.isEmpty() ? QStringLiteral("system-full-screen requires a main window") : error);
      }
    });
  } else if (name == QLatin1String("system-menu")) {
    queue([this, title = a.at(0), line] {
      QString error;
      if (!mac::chooseSystemMenuItem(title, error)) fail(line, error);
    });
  } else if (name == QLatin1String("watch-active-space")) {
    mac::followActiveSpace(this, [] { qInfo().noquote() << QStringLiteral("TestDriver: the active Space changed"); });
  } else if (name == QLatin1String("expect-settings-placed")) {
    const QString where = a.at(0);
    if (where != QLatin1String("over") && where != QLatin1String("ordinary")) {
      fail(line, QStringLiteral("expect-settings-placed over|ordinary")); return;
    }
    if (m_dialog.isNull()) {
      fail(line, QStringLiteral("expect-settings-placed checks the window that focus-dialog chose")); return;
    }
    const QPointer<QWidget> settings = m_dialog;
    whenReady([this, settings, over = where == QLatin1String("over")] {
      return settings && m_main && mac::settingsPlaced(settings.data(), m_main.data(), over, m_waitDetail);
    }, 5, QStringLiteral("the window is not placed with the design as '%1'").arg(where));
  } else if (name == QLatin1String("window-close")) {
    // What the title bar's close button does to the Qt window: its close
    // event (a document frame's closes the designs it holds). Queued as
    // input, so that it also reaches a window while a menu's own event
    // loop runs (mitcad#3341).
    if (mac::test::active()) { fail(line, QStringLiteral("window-close requires the Qt UI")); return; }
    queue([this, line] {
      if (!m_main) { fail(line, QStringLiteral("window-close requires a main window")); return; }
      QWidget* top = m_main->window();
      qDebug().noquote() << QStringLiteral("TestDriver: closing the window %1").arg(QString::fromLatin1(top->metaObject()->className()));
      top->close();
    });
  } else if (name == QLatin1String("close-document")) {
    // The design closed as its tab's × or Ctrl+W closes it
    // (WindowManager::closeDesign), but with no click or key to any window:
    // a close that comes while a design list is open and holds the input
    // (mitcad#4641). Queued as input, so that it also runs in a menu's loop.
    const QPointer<MainWindow> captured = qobject_cast<MainWindow*>(m_documentWindows.value(a.at(0)).data());
    WindowManager* manager = WindowManager::instance();
    if (!captured || !manager || !manager->windows().contains(captured.data())) {
      fail(line, QStringLiteral("document window '%1' is not open").arg(a.at(0))); return;
    }
    queue([this, captured, capture = a.at(0), line] {
      WindowManager* closing = WindowManager::instance();
      if (!captured || !closing) { fail(line, QStringLiteral("document window '%1' closed before its close").arg(capture)); return; }
      qDebug().noquote() << QStringLiteral("TestDriver: closing the design %1").arg(capture);
      closing->closeDesign(captured.data());
    });
  }
}

} // namespace mitcad
