// SPDX-License-Identifier: MIT
// Test steps for the application's surroundings: settings, the update offer, the colour
// scheme, test switches, a screen change and a frozen UI.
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
#include <QFont>
#include <QFormLayout>
#include <QGuiApplication>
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
#include <QList>
#include <QPlainTextEdit>
#include <QMenu>
#include <QMenuBar>
#include <QMessageBox>
#include <QMouseEvent>
#include <QNativeGestureEvent>
#include <QObject>
#include <QOpenGLWidget>
#include <QPainter>
#include <QPixmap>
#include <QPoint>
#include <QPointingDevice>
#include <QRect>
#include <QRegion>
#include <QRegularExpression>
#include <QScreen>
#include <QScrollArea>
#include <QSettings>
#include <QShortcut>
#include <QSize>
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
#include "../cloud/CloudLinks.hpp"
#include "../files/StartPage.hpp"
#include "FitToScreen.hpp"
#include "PaintWatch.hpp"
#include "GlassCard.hpp"
#include "Ribbon.hpp"
#include "TestSync.hpp"
#include "HangWatchdog.hpp"
#include "TestLoaderLock.hpp"
#include "SessionLog.hpp"
#include "Dialogs.hpp"
#include "DisplayMeshes.hpp"
#include "Icons.hpp"
#include "ComputeProgress.hpp"
#include "Theme.hpp"
#include "TreeItemDelegate.hpp"
#include "mitcad/geometry/geometry.hpp"
#include "mitcad/io/mesh.hpp"
#include "mitcad_bridge/lib.h"

namespace mitcad {

using namespace testdriver;

namespace {

const TestDriver::StepSpec kStepSpecs[] = {
    {"expect-setting", 2, 2, TestDriver::kIdle},
    {"set-setting", 2, 2, TestDriver::kIdle},
    // The settings store and keys this process reads, logged without a
    // check (mitcad#3940).
    {"log-settings", 0, -1, TestDriver::kPlain},
#ifdef Q_OS_MACOS
    // The next native save panel answered (mitcad#3940).
    {"answer-save-panel", 1, 2, TestDriver::kPlain},
#endif
    // The update tests' fake offer (mitcad#1890).
    {"update-fake-offer", 1, 1, TestDriver::kIdle},
    // The hang marker and the session log (mitcad#1896).
    {"freeze-ui", 1, 2, TestDriver::kIdle},
    // The colour scheme switched at a step (mitcad#1104).
    {"color-scheme", 1, 1, TestDriver::kPlain},
    // A test switch (MITCAD_TEST_*) set or cleared while the app runs:
    // MITCAD_TEST_GL_FAILURE's failure ends (mitcad#2125).
    {"set-env", 2, 2, TestDriver::kPlain},
    {"unset-env", 1, 1, TestDriver::kPlain},
    // Every shown window told that its screen changed, as when the system
    // announces its screens again (mitcad#2125).
    {"screen-change", 0, 0, TestDriver::kPlain},
    // A MitCad link handed to the app as the system hands one (mitcad#2403).
    {"open-link", 1, 1, TestDriver::kIdle},
    // The memory guard of model commands with a limit of its own
    // (mitcad#4335): every guarded command refused, as with no memory left.
    {"command-memory-limit", 1, 1, TestDriver::kIdle},
    // The main window asked for a frame of its own, which Qt answers with a
    // repaint of the whole window, as the title bar's buttons do on hover
    // on native Wayland; and the Start page declared opaque again, the
    // mistake that left it blank there (mitcad#4349, mitcad#4388).
    {"window-repaint", 0, 0, TestDriver::kPlain},
    // Schedule a viewport frame even while a model job holds its callers
    // (mitcad#3871); the script waits for Qt to present it.
    {"view-repaint-now", 0, 0, TestDriver::kPlain},
    {"start-page-opaque", 1, 1, TestDriver::kPlain},
    // Whether the Start page stays above the view's controls at every turn
    // of the event loop, so in every frame (mitcad#6376).
    {"watch-start-page-order", 0, 0, TestDriver::kIdle},
    {"expect-start-page-on-top", 0, 0, TestDriver::kIdle},
    // The same of the open drawing, and the version watermark above it
    // (mitcad#6380).
    {"watch-drawing-order", 0, 0, TestDriver::kIdle},
    {"expect-drawing-on-top", 0, 0, TestDriver::kIdle},
    // The application font changed at a step, in percent of the run's
    // first (mitcad#5570).
    {"application-font", 1, 1, TestDriver::kPlain},
    // A picture for a look review (mitcad#5347): nothing unless
    // MITCAD_TEST_LOOK_DIR names a folder.
    {"look-picture", 1, 2, TestDriver::kIdle},
    // The room windows fit themselves to, whatever the test's screen is
    // (mitcad#7822).
    {"screen-room", 1, 2, TestDriver::kPlain},
};

// Watches the order of the view's children while one of them, the Start
// page (mitcad#6376) or the open drawing (mitcad#6380), covers the view. A
// control that raises itself above the cover may be there only within that
// one call: a frame is painted, and a queued call runs, at a later turn of
// the event loop. So the order is read whenever the loop delivers a timer, a
// queued call, an update or a paint, before its receiver gets it. That also
// tells a cover that comes back only from a queued call in a window the
// system never exposes, where Qt paints nothing (the Windows UI tests'
// service session).
class CoverOrderWatch : public QObject {
public:
  explicit CoverOrderWatch(QWidget* cover) : QObject(cover), m_cover(cover) {
    // The children under the cover now: what comes above it later was
    // raised. The version watermark above it (a drawing's) stays there.
    bool under = true;
    for (QObject* child : cover->parentWidget()->children()) {
      if (child == cover) {
        under = false;
        continue;
      }
      auto* widget = qobject_cast<QWidget*>(child);
      if (widget == nullptr || widget->isWindow()) {
        continue;
      }
      if (under) {
        m_under.append(widget);
        if (widget->objectName() == QLatin1String("viewHome")) {
          m_home = widget;
        }
      } else if (widget->objectName() == QLatin1String("versionWatermark") && !widget->isHidden()) {
        m_watermark = widget;
      }
    }
    qApp->installEventFilter(this);
  }

  bool homeUnderCover() const { return !m_home.isNull(); }
  bool watermarkOverCover() const { return !m_watermark.isNull(); }
  // How often the Home button was stacked anew while the cover showed: 0
  // means that the steps never placed the cube's controls.
  int restacked() const { return m_restacked; }
  int checks() const { return m_checks; }
  // The names of the widgets seen above the cover, each once.
  QStringList seenAbove() const { return m_above; }
  // Whether the watermark that was above the cover was seen under it.
  bool watermarkSunk() const { return m_watermarkSunk; }

  bool eventFilter(QObject* watched, QEvent* event) override {
    switch (event->type()) {
    case QEvent::ZOrderChange:
      if (watched == m_home.data() && coverShown()) {
        ++m_restacked;
      }
      break;
    case QEvent::Timer:
    case QEvent::MetaCall:
    case QEvent::UpdateRequest:
    case QEvent::Paint:
      check();
      break;
    default:
      break;
    }
    return false;
  }

private:
  bool coverShown() const { return !m_cover.isNull() && !m_cover->isHidden() && m_cover->parentWidget() != nullptr; }

  void check() {
    if (!coverShown()) {
      return;
    }
    ++m_checks;
    // From the top child down to the cover.
    bool watermarkAbove = false;
    const QObjectList& children = m_cover->parentWidget()->children();
    for (auto child = children.crbegin(); child != children.crend() && *child != m_cover.data(); ++child) {
      auto* widget = qobject_cast<QWidget*>(*child);
      if (widget != nullptr && widget == m_watermark.data()) {
        watermarkAbove = true;
      }
      if (widget == nullptr || !widget->isVisible() || !m_under.contains(widget)) {
        continue;
      }
      const QString name = widget->objectName().isEmpty() ? QString::fromLatin1(widget->metaObject()->className())
                                                          : widget->objectName();
      if (!m_above.contains(name)) {
        m_above.append(name);
      }
    }
    // Hidden where the sheet has no room for it.
    if (!m_watermark.isNull() && !m_watermark->isHidden() && !watermarkAbove) {
      m_watermarkSunk = true;
    }
  }

  QPointer<QWidget> m_cover;
  QPointer<QWidget> m_home;
  QPointer<QWidget> m_watermark;
  QList<QPointer<QWidget>> m_under;
  QStringList m_above;
  int m_restacked = 0;
  int m_checks = 0;
  bool m_watermarkSunk = false;
};

// The watch of the step before; one at a time.
QPointer<CoverOrderWatch>& coverOrderWatch() {
  static QPointer<CoverOrderWatch> watch;
  return watch;
}

} // namespace

const TestDriver::StepArea TestDriver::kEnvironmentSteps{
    kStepSpecs, std::size(kStepSpecs), &TestDriver::runEnvironmentStep};

void TestDriver::runEnvironmentStep(const QString& name, const QStringList& a, int line) {
  if (name == QLatin1String("expect-setting")) {
    const QVariant value = QSettings().value(a.at(0));
    if (!value.isValid() || value.toString() != a.at(1)) {
      fail(line, QStringLiteral("setting %1 is '%2', expected '%3'").arg(a.at(0), value.toString(), a.at(1)));
    }
  } else if (name == QLatin1String("set-setting")) {
    // A saved QSettings value, as Preferences would save it (text).
    QSettings().setValue(a.at(0), a.at(1));
    qInfo().noquote() << QStringLiteral("TestDriver: setting %1 = %2").arg(a.at(0), a.at(1));
  } else if (name == QLatin1String("log-settings")) {
    // What this process reads of its settings (mitcad#3940): the store
    // (on macOS the native one's plist names its domain), its status after
    // a sync, and each key's value; no check, so that a run that lost its
    // settings still goes on to its end.
    QSettings settings;
    settings.sync();
    qInfo().noquote() << QStringLiteral("Settings store: %1 %2")
                             .arg(settings.format() == QSettings::NativeFormat ? QStringLiteral("native")
                                                                                : QStringLiteral("ini"),
                                  settings.fileName());
    qInfo().noquote() << QStringLiteral("Settings status: %1")
                             .arg(settings.status() == QSettings::NoError       ? QStringLiteral("no error")
                                  : settings.status() == QSettings::AccessError ? QStringLiteral("access error")
                                                                                : QStringLiteral("format error"));
    for (const QString& key : a) {
      const QVariant value = settings.value(key);
      qInfo().noquote() << QStringLiteral("Setting %1: %2")
                               .arg(key, value.isValid() ? value.toString() : QStringLiteral("(absent)"));
    }
#ifdef Q_OS_MACOS
  } else if (name == QLatin1String("answer-save-panel")) {
    double limit = 30;
    if (a.size() > 1 && (!toNumber(a.at(1), limit) || limit < 1 || limit > 600)) {
      fail(line, QStringLiteral("answer-save-panel <path> [1..600 seconds], not '%1'").arg(a.at(1)));
      return;
    }
    mac::answerSavePanel(a.at(0), static_cast<int>(limit));
#endif
  } else if (name == QLatin1String("update-fake-offer")) {
    // The update offered from now on is the tests' fake one (mitcad#1890):
    // no request, "downloaded" in the seconds given, never installed.
    double offerSeconds = 0;
    if (!toNumber(a.at(0), offerSeconds) || offerSeconds < 1) {
      fail(line, QStringLiteral("update-fake-offer <seconds of its download, 1 or more>"));
      return;
    }
    UpdateController::application().useTestFakeOffer(static_cast<int>(offerSeconds));
  } else if (name == QLatin1String("freeze-ui")) {
    // A hang of the UI thread for the hang marker (mitcad#1896): the event
    // loop does not run for the time; with loader-lock under Windows'
    // loader lock (mitcad#6553).
    double milliseconds = 0;
    if (!toNumber(a.at(0), milliseconds) || milliseconds < 0 || milliseconds > 60000) {
      fail(line, QStringLiteral("freeze-ui <0..60000 ms>, not '%1'").arg(a.at(0)));
      return;
    }
    const bool locked = a.size() > 1;
    if (locked && a.at(1) != QLatin1String("loader-lock")) {
      fail(line, QStringLiteral("freeze-ui <ms> [loader-lock], not '%1'").arg(a.at(1)));
      return;
    }
    const int ms = static_cast<int>(milliseconds);
    HangWatchdog::noteActivity(QStringLiteral("test step freeze-ui %1 ms").arg(ms));
    qDebug().noquote() << QStringLiteral("TestDriver: freezing the UI thread for %1 ms%2")
                              .arg(ms)
                              .arg(locked ? QStringLiteral(" with the loader lock") : QString());
    if (!locked) {
      QThread::msleep(static_cast<unsigned long>(ms));
    } else if (!sleepHoldingLoaderLock(ms)) {
      fail(line, QStringLiteral("freeze-ui: the loader lock could not be taken (it is Windows' own)"));
      return;
    }
  } else if (name == QLatin1String("color-scheme")) {
    // As MITCAD_TEST_COLOR_SCHEME at start (main.cpp), at this step
    // (mitcad#1104): after rows were styled, say.
    const QString scheme = a.at(0);
    if (scheme != QLatin1String("light") && scheme != QLatin1String("dark")) {
      fail(line, QStringLiteral("color-scheme light|dark, not '%1'").arg(scheme));
      return;
    }
    qDebug().noquote() << QStringLiteral("Asking the platform for the %1 colour scheme").arg(scheme);
    QGuiApplication::styleHints()->setColorScheme(scheme == QLatin1String("dark") ? Qt::ColorScheme::Dark
                                                                                  : Qt::ColorScheme::Light);
  } else if (name == QLatin1String("set-env") || name == QLatin1String("unset-env")) {
    // Only the app's test switches, which it reads again when it needs
    // them (mitcad#2125).
    if (!a.at(0).startsWith(QLatin1String("MITCAD_TEST_"))) {
      fail(line, QStringLiteral("%1 takes a MITCAD_TEST_ variable, not '%2'").arg(name, a.at(0)));
      return;
    }
    const QByteArray variable = a.at(0).toUtf8();
    if (name == QLatin1String("set-env")) {
      qputenv(variable.constData(), a.at(1).toUtf8());
      qDebug().noquote() << QStringLiteral("TestDriver: %1 set to %2").arg(a.at(0), a.at(1));
    } else {
      qunsetenv(variable.constData());
      qDebug().noquote() << QStringLiteral("TestDriver: %1 cleared").arg(a.at(0));
    }
  } else if (name == QLatin1String("screen-change")) {
    // A simulated screen change (mitcad#2125): every shown top-level
    // window is told that its screen changed, on the screen it is on, as
    // when the system announces its screens again (a graphics driver
    // reset). Qt's widgets and whatever listens (Component from Web's
    // view, the 3D view under MITCAD_TEST_GL_FAILURE) take it as a real one.
    int told = 0;
    const QWindowList windows = QGuiApplication::topLevelWindows();
    for (QWindow* window : windows) {
      if (window == nullptr || !window->isVisible() || window->screen() == nullptr) {
        continue;
      }
      emit window->screenChanged(window->screen());
      ++told;
    }
    qDebug().noquote() << QStringLiteral("Screen change told to %1 window(s)").arg(told);
  } else if (name == QLatin1String("open-link")) {
    // Through the links' receiver, as a link the system or a later start
    // hands over: queued until no dialog is open (mitcad#2403).
    LinkReceiver* receiver = LinkReceiver::instance();
    if (receiver == nullptr) {
      fail(line, QStringLiteral("open-link: no links' receiver in this run"));
      return;
    }
    receiver->deliver(a.at(0), LinkReceiver::Source::Test);
  } else if (name == QLatin1String("command-memory-limit")) {
    // The commands' own limit in MiB beside the process's (mitcad#4335):
    // 1 is exceeded from the start, so the guard refuses every model
    // command it guards before it runs, as when the system has no memory
    // left; 0 is the application's own setting again (main.cpp).
    double mib = 0;
    if (!toNumber(a.at(0), mib) || mib < 0) {
      fail(line, QStringLiteral("command-memory-limit <MiB, 0 for none>, not '%1'").arg(a.at(0)));
      return;
    }
    guard_command_memory(mib);
    qInfo().noquote() << QStringLiteral("TestDriver: command memory limit %1 MiB").arg(mib);
  } else if (name == QLatin1String("view-repaint-now")) {
    if (QWidget* view = viewer()) {
      view->update();
    } else {
      fail(line, QStringLiteral("view-repaint-now: no viewport to update"));
    }
  } else if (name == QLatin1String("window-repaint")) {
    // Through the window's paint watch (framework/PaintWatch.hpp), once its
    // earlier round has ended: the request then starts a round "after a
    // repaint of the whole window" of its own (mitcad#4388).
    QPointer<PaintWatch> watch = m_main ? m_main->findChild<PaintWatch*>() : nullptr;
    if (watch.isNull()) {
      fail(line, QStringLiteral("window-repaint: the window has no paint watch in this run"));
      return;
    }
    whenReady([watch] { return watch.isNull() || !watch->running(); },
              (PaintWatch::kCheckMs / 1000.0) + 5,
              QStringLiteral("window-repaint: the paint watch's earlier round did not end"), [this, watch, line] {
                if (watch.isNull() || !watch->requestWindowRepaint()) {
                  fail(line, QStringLiteral("window-repaint: the window has no native window"));
                  return;
                }
                qInfo().noquote() << QStringLiteral("TestDriver: a repaint of the whole window requested");
              });
  } else if (name == QLatin1String("start-page-opaque")) {
    // `on`: Qt::WA_OpaquePaintEvent on the Start page, as before mitcad#4349,
    // for a test's check that its watch catches that (mitcad#4388).
    if (a.at(0) != QLatin1String("on") && a.at(0) != QLatin1String("off")) {
      fail(line, QStringLiteral("start-page-opaque on|off, not '%1'").arg(a.at(0)));
      return;
    }
    StartPage* page = m_main ? m_main->findChild<StartPage*>() : nullptr;
    if (page == nullptr) {
      fail(line, QStringLiteral("start-page-opaque: the window has no Start page"));
      return;
    }
    page->setAttribute(Qt::WA_OpaquePaintEvent, a.at(0) == QLatin1String("on"));
    qInfo().noquote() << QStringLiteral("TestDriver: Start page declared opaque: %1").arg(a.at(0));
  } else if (name == QLatin1String("watch-start-page-order") || name == QLatin1String("watch-drawing-order")) {
    const bool drawing = name == QLatin1String("watch-drawing-order");
    const QString what = drawing ? QStringLiteral("drawing") : QStringLiteral("Start page");
    QWidget* cover = nullptr;
    if (m_main && drawing) {
      cover = m_main->findChild<QWidget*>(QStringLiteral("drawingWorkspace"));
    } else if (m_main) {
      cover = m_main->findChild<StartPage*>();
    }
    if (cover == nullptr || cover->isHidden() || cover->parentWidget() == nullptr) {
      fail(line, QStringLiteral("%1: the window shows no %2").arg(name, what));
      return;
    }
    delete coverOrderWatch().data();
    coverOrderWatch() = new CoverOrderWatch(cover);
    if (!coverOrderWatch()->homeUnderCover()) {
      fail(line, QStringLiteral("%1: the Home button is not under the %2").arg(name, what));
    } else if (drawing && !coverOrderWatch()->watermarkOverCover()) {
      fail(line, QStringLiteral("%1: the version watermark does not show above the drawing").arg(name));
    }
  } else if (name == QLatin1String("expect-start-page-on-top") || name == QLatin1String("expect-drawing-on-top")) {
    // Ends the watch.
    const bool drawing = name == QLatin1String("expect-drawing-on-top");
    const QString what = drawing ? QStringLiteral("drawing") : QStringLiteral("Start page");
    const QPointer<CoverOrderWatch> watch = coverOrderWatch();
    if (watch.isNull()) {
      fail(line, QStringLiteral("%1 without its watch step").arg(name));
      return;
    }
    const int restacked = watch->restacked();
    const int checks = watch->checks();
    const QStringList above = watch->seenAbove();
    const bool sunk = watch->watermarkSunk();
    delete watch.data();
    if (!above.isEmpty()) {
      fail(line, QStringLiteral("above the %1 after a raise: %2").arg(what, above.join(QStringLiteral(", "))));
    } else if (sunk) {
      fail(line, QStringLiteral("the version watermark was under the %1").arg(what));
    } else if (restacked == 0) {
      fail(line, QStringLiteral("%1: the cube's controls were not placed since the watch began").arg(name));
    } else {
      qInfo().noquote() << QStringLiteral("TestDriver: %1 on top: the Home button stacked %2 times, "
                                          "the order read %3 times")
                               .arg(drawing ? QStringLiteral("Drawing") : what)
                               .arg(restacked)
                               .arg(checks);
    }
  } else if (name == QLatin1String("application-font")) {
    // The application font changed while the app runs (mitcad#5570), as
    // the system's font changes: <percent> of the font the run had at its
    // first such step, 100 for that font again.
    double percent = 0;
    if (!toNumber(a.at(0), percent) || percent < 50 || percent > 300) {
      fail(line, QStringLiteral("application-font <50..300 %>, not '%1'").arg(a.at(0)));
      return;
    }
    static const QFont first = QApplication::font();
    QFont font = first;
    if (first.pointSizeF() > 0.0) {
      font.setPointSizeF(first.pointSizeF() * percent / 100.0);
    } else if (first.pixelSize() > 0) {
      font.setPixelSize(std::max(1, static_cast<int>(std::lround(first.pixelSize() * percent / 100.0))));
    }
    QApplication::setFont(font);
    qInfo().noquote() << QStringLiteral("TestDriver: application font %1 % of the first, %2 pt")
                             .arg(percent)
                             .arg(QApplication::font().pointSizeF());
  } else if (name == QLatin1String("screen-room")) {
    // A smaller or larger screen's available area for the windows that size
    // themselves by it (FitToScreen.hpp), at the top left of the real one's
    // (mitcad#7822); `off` gives the screens' own back.
    double width = 0;
    double height = 0;
    if (a.size() == 1 && a.at(0) == QLatin1String("off")) {
      setScreenRoomForTests(QRect());
    } else if (a.size() == 2 && toNumber(a.at(0), width) && toNumber(a.at(1), height) && width >= 300 &&
               height >= 200) {
      const QScreen* screen = QGuiApplication::primaryScreen();
      const QPoint corner = screen != nullptr ? screen->availableGeometry().topLeft() : QPoint();
      setScreenRoomForTests(QRect(corner, QSize(qRound(width), qRound(height))));
    } else {
      fail(line, QStringLiteral("screen-room <width from 300> <height from 200>, or off"));
    }
  } else if (name == QLatin1String("look-picture")) {
    // look <name> [dialog|popup|<widget>]: <name>.png in MITCAD_TEST_LOOK_DIR,
    // the main window (as `screenshot`), the window the steps go to, the
    // open popup or the main window cut to a widget; a step that does
    // nothing without the folder, so that a test's own run is unchanged.
    const QString folder = qEnvironmentVariable("MITCAD_TEST_LOOK_DIR");
    if (folder.isEmpty()) {
      return;
    }
    const QString path = QDir(folder).filePath(a.at(0) + QStringLiteral(".png"));
    QDir().mkpath(folder);
    const QString what = a.size() > 1 ? a.at(1) : QString();
    bool saved = false;
    if (what == QLatin1String("dialog") || what == QLatin1String("popup")) {
      QWidget* window = what == QLatin1String("popup") ? QApplication::activePopupWidget() : targetWindow();
      saved = window != nullptr && window->grab().save(path);
    } else {
      QWidget* crop = what.isEmpty() ? nullptr : namedWidget(m_main.data(), what);
      saved = (what.isEmpty() || (crop != nullptr && crop->isVisible())) && saveScreenshot(path, false, crop);
    }
    // A picture missed is logged, not a failure: the look is reviewed, the
    // test's own checks decide.
    qInfo().noquote() << QStringLiteral("TestDriver: look-picture %1 %2").arg(a.at(0), saved ? path : QStringLiteral("not saved"));
  }
}

} // namespace mitcad
