// SPDX-License-Identifier: MIT
// Test steps for the 3D view's camera: its orientation, pan, zoom and height, a pinch, a
// trackpad's scroll, a burst of wheel notches and the 3D mouse.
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
#include <Bnd_Box.hxx>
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

const TestDriver::StepSpec kStepSpecs[] = {
    {"wheel-burst", 4, 5, TestDriver::kInputOfMain},
    {"trackpad-scroll", 5, 6, TestDriver::kInputOfMain},
    {"native-pinch", 3, 3, TestDriver::kInputOfMain},
    {"qt-pinch", 3, 3, TestDriver::kInputOfMain},
    {"expect-view-projection", 1, 1, TestDriver::kIdle},
    {"capture-view-height", 1, 1, TestDriver::kIdle},
    {"expect-view-zoom", 2, 4, TestDriver::kIdle},
    {"expect-view-pan", 2, 2, TestDriver::kIdle},
    // A pan's direction against an earlier one (mitcad#1873).
    {"expect-view-pan-along", 4, 4, TestDriver::kIdle},
    {"capture-view-orientation", 1, 1, TestDriver::kIdle},
    {"expect-view-orientation", 2, 2, TestDriver::kIdle},
    // A 3D mouse's axes and buttons (mitcad#951).
    {"space-mouse", 6, 7, TestDriver::kInputOfMain},
    {"space-mouse-button", 1, 1, TestDriver::kInputOfMain},
    // A 3D mouse button's press and release whatever window is active,
    // Preferences open too, as a device's (mitcad#2678).
    {"space-mouse-press", 1, 1, TestDriver::kPlain},
    // A fit framed in the part of the view the panels leave free (mitcad#2684).
    {"expect-view-framed-free", 0, 0, TestDriver::kIdle},
    // Wheel events sent back to back in one action, before any frame
    // (mitcad#3367: the notches of one smooth zoom glide).
    {"wheel-notches", 3, -1, TestDriver::kInputOfMain},
    // The 3DxWare runtime's stand-in on Windows (MITCAD_TEST_3DXWARE=1):
    // its driver stopped, its device closed or gone, or back (mitcad#5138).
    {"space-mouse-test-driver", 1, 1, TestDriver::kPlain},
    // The view zoomed to a scale, mm per device pixel (mitcad#5232), and
    // centred on a model point (mitcad#5393).
    {"view-scale", 1, 2, TestDriver::kIdle},
    // The view fitted to a box between two model points, beside the cards
    // (mitcad#6351).
    {"view-frame-box", 2, 2, TestDriver::kIdle},
    // The view turned at once to look along a direction (mitcad#7104).
    {"view-look", 1, 1, TestDriver::kIdle},
    // The view for a component's mount face (mitcad#7326): the angle between
    // a direction of the design (a face's normal) and the one to the camera,
    // and the share of the free part of the view the shown bodies' box fills
    // in the direction with the least room, both read from the camera at rest.
    {"expect-view-angle", 3, 3, TestDriver::kIdle},
    {"expect-view-fill", 2, 2, TestDriver::kIdle},
};

// The least time a framed view is given to draw its frame, which starts the
// timers its places wait for.
constexpr qint64 kFramedRestMs = 100;

} // namespace

const TestDriver::StepArea TestDriver::kViewCameraSteps{
    kStepSpecs, std::size(kStepSpecs), &TestDriver::runViewCameraStep};

void TestDriver::runViewCameraStep(const QString& name, const QStringList& a, int line) {
  if (name == QLatin1String("capture-view-orientation") || name == QLatin1String("expect-view-orientation")) {
    const auto orientation = [](const CameraState& camera) {
      const gp_Dir direction(gp_Vec(camera.eye, camera.target));
      return std::array<double, 6>{direction.X(), direction.Y(), direction.Z(),
                                  camera.up.X(), camera.up.Y(), camera.up.Z()};
    };
    auto* view = qobject_cast<OcctViewer*>(viewer());
    if (!view) { fail(line, QStringLiteral("camera orientation requires an initialized OCCT view")); return; }
    if (name == QLatin1String("capture-view-orientation")) {
      // The view's orientation at rest: a glide still on its way (a sketch's
      // view, mitcad#4293) ends where it was going first, so that the
      // capture is not a frame in the middle of it.
      view->settleCamera();
      QStringList values;
      for (double value : orientation(view->camera())) values.append(QString::number(value, 'g', 17));
      m_vars[a.at(0)] = values.join(QLatin1Char(','));
    } else {
      const QStringList values = a.at(0).split(QLatin1Char(','));
      const bool changed = a.at(1) == QStringLiteral("changed");
      std::array<double, 6> before{};
      if (values.size() != int(before.size()) || (!changed && a.at(1) != QStringLiteral("unchanged"))) {
        fail(line, QStringLiteral("expect-view-orientation <captured-orientation> changed|unchanged")); return;
      }
      for (int index = 0; index < int(before.size()); ++index) {
        if (!toNumber(values.at(index), before[size_t(index)])) {
          fail(line, QStringLiteral("a captured camera orientation must contain six finite numbers")); return;
        }
      }
      whenReady([this, before, changed, orientation] {
        auto* currentView = qobject_cast<OcctViewer*>(viewer());
        if (!currentView) return false;
        const auto current = orientation(currentView->camera());
        double difference = 0;
        for (size_t index = 0; index < before.size(); ++index)
          difference = std::max(difference, std::abs(current[index] - before[index]));
        m_waitDetail = QStringLiteral("actual camera direction/up difference %1").arg(difference, 0, 'g', 12);
        return changed ? difference > 0.002 : difference <= 1e-7;
      }, 6, QStringLiteral("the camera orientation did not remain %1").arg(a.at(1)));
    }
  } else if (name == QLatin1String("expect-view-pan")) {
    const QStringList coordinates = a.at(0).split(QLatin1Char(','));
    double x = 0, y = 0, z = 0;
    if (coordinates.size() != 3 || !toNumber(coordinates.at(0), x) || !toNumber(coordinates.at(1), y) ||
        !toNumber(coordinates.at(2), z) || (a.at(1) != QLatin1String("changed") && a.at(1) != QLatin1String("unchanged"))) {
      fail(line, QStringLiteral("expect-view-pan <captured-target> changed|unchanged")); return;
    }
    const bool changed = a.at(1) == QLatin1String("changed");
    whenReady([this, x, y, z, changed] {
      auto* view = qobject_cast<OcctViewer*>(viewer());
      if (!view) return false;
      const double distance = view->camera().target.Distance(gp_Pnt(x, y, z));
      m_waitDetail = QStringLiteral("camera target moved %1 mm").arg(distance, 0, 'g', 12);
      return std::isfinite(distance) && (changed ? distance > 1e-6 : distance <= 1e-6);
    }, 6, QStringLiteral("the camera pan did not remain %1").arg(a.at(1)));
  } else if (name == QLatin1String("expect-view-pan-along")) {
    // expect-view-pan-along <from> <to> <since> same|opposite (mitcad#1873):
    // the camera target's move since <since> goes the way of the move from
    // <from> to <to>, or the other way (within 45 degrees of it).
    std::array<gp_Pnt, 3> points;
    bool parsed = a.at(3) == QLatin1String("same") || a.at(3) == QLatin1String("opposite");
    for (int i = 0; parsed && i < 3; ++i) {
      const QStringList coordinates = a.at(i).split(QLatin1Char(','));
      double px = 0, py = 0, pz = 0;
      parsed = coordinates.size() == 3 && toNumber(coordinates.at(0), px) && toNumber(coordinates.at(1), py) &&
               toNumber(coordinates.at(2), pz);
      points[std::size_t(i)] = gp_Pnt(px, py, pz);
    }
    if (!parsed) {
      fail(line, QStringLiteral("expect-view-pan-along <from-target> <to-target> <since-target> same|opposite")); return;
    }
    const gp_Vec reference(points[0], points[1]);
    if (reference.Magnitude() <= 1e-6) {
      fail(line, QStringLiteral("expect-view-pan-along: the reference pan did not move the camera target")); return;
    }
    const bool same = a.at(3) == QLatin1String("same");
    const gp_Pnt since = points[2];
    whenReady([this, reference, since, same] {
      auto* view = qobject_cast<OcctViewer*>(viewer());
      if (!view) return false;
      const gp_Vec moved(since, view->camera().target);
      if (moved.Magnitude() <= 1e-6) {
        m_waitDetail = QStringLiteral("the camera target has not moved");
        return false;
      }
      const double cosine = reference.Dot(moved) / (reference.Magnitude() * moved.Magnitude());
      m_waitDetail = QStringLiteral("the cosine between the pans' directions is %1").arg(cosine, 0, 'f', 3);
      return same ? cosine >= std::sqrt(0.5) : cosine <= -std::sqrt(0.5);
    }, 6, QStringLiteral("the camera did not pan the %1 way").arg(same ? QStringLiteral("same") : QStringLiteral("opposite")),
    [same] {
      qInfo().noquote() << QStringLiteral("TestDriver: the view panned the %1 way")
                               .arg(same ? QStringLiteral("same") : QStringLiteral("opposite"));
    });
  } else if (name == QLatin1String("expect-view-projection")) {
    const QString expected = a.at(0);
    if (expected != QLatin1String("orthographic") && expected != QLatin1String("perspective") &&
        expected != QLatin1String("stereo")) {
      fail(line, QStringLiteral("expect-view-projection orthographic|perspective|stereo"));
      return;
    }
    whenReady([this, expected] {
      auto* view = qobject_cast<OcctViewer*>(viewer());
      if (!view) return false;
      const QString actual = view->isStereo() ? QStringLiteral("stereo") :
          view->isPerspective() ? QStringLiteral("perspective") : QStringLiteral("orthographic");
      m_waitDetail = QStringLiteral("actual camera projection %1").arg(actual);
      return actual == expected;
    }, 6, QStringLiteral("the camera projection did not become %1").arg(expected));
  } else if (name == QLatin1String("capture-view-height")) {
    auto* view = qobject_cast<OcctViewer*>(viewer());
    if (!view || !std::isfinite(view->camera().height) || view->camera().height <= 0) {
      fail(line, QStringLiteral("capture-view-height requires an initialized OCCT camera"));
      return;
    }
    view->settleCamera(); // at rest, as capture-view-orientation (mitcad#7005)
    m_vars[a.at(0)] = QString::number(view->camera().height, 'g', 17);
  } else if (name == QLatin1String("expect-view-zoom")) {
    double before = 0;
    double referenceBefore = 0;
    double referenceAfter = 0;
    const QString direction = a.at(1);
    if (!toNumber(a.at(0), before) || before <= 0 ||
        (direction != QStringLiteral("in") && direction != QStringLiteral("out") && direction != QStringLiteral("unchanged")) ||
        (a.size() != 2 && (a.size() != 4 || !toNumber(a.at(2), referenceBefore) ||
                          !toNumber(a.at(3), referenceAfter) || referenceBefore <= 0 || referenceAfter <= 0))) {
      fail(line, QStringLiteral("expect-view-zoom <previous-height> in|out|unchanged [control-before control-after]"));
      return;
    }
    const double referenceRatio = referenceBefore > 0 ? referenceAfter / referenceBefore : 0;
    whenReady([this, before, direction, referenceRatio] {
      auto* view = qobject_cast<OcctViewer*>(viewer());
      if (!view) return false;
      const double ratio = view->camera().height / before;
      m_waitDetail = QStringLiteral("camera height ratio %1").arg(ratio, 0, 'g', 12);
      return std::isfinite(ratio) && (direction == QStringLiteral("in") ? ratio < 0.97 :
          direction == QStringLiteral("out") ? ratio > 1.03 : std::abs(ratio - 1) <= 0.001) &&
          (referenceRatio == 0 || std::abs(ratio - referenceRatio) <= 0.005 * referenceRatio);
    }, 6, QStringLiteral("the view did not zoom %1 from camera height %2").arg(direction).arg(before, 0, 'g', 12));
  } else if (name == QLatin1String("native-pinch") || name == QLatin1String("qt-pinch")) {
    double x = 0;
    double y = 0;
    double magnification = 0;
    if (!toNumber(a.at(0), x) || !toNumber(a.at(1), y) || !toNumber(a.at(2), magnification) ||
        x < 0 || x > 100 || y < 0 || y > 100 || std::abs(magnification) > 1) {
      fail(line, QStringLiteral("%1 <x%> <y%> <magnification -1..1>").arg(name));
      return;
    }
    if (name == QLatin1String("native-pinch") && !mac::test::active()) {
      fail(line, QStringLiteral("native-pinch requires the native macOS UI"));
      return;
    }
    auto* view = qobject_cast<OcctViewer*>(viewer());
    if (!view) { fail(line, QStringLiteral("pinch requires an OCCT view")); return; }
    const QPointer<OcctViewer> guard(view);
    const QPointF local(view->width() * x / 100, view->height() * y / 100);
    queue([this, guard, local, magnification, name, line] {
      if (!guard) { fail(line, QStringLiteral("the pinch viewport was destroyed")); return; }
      if (name == QLatin1String("native-pinch")) {
        QString error;
        if (!mac::test::pinch(guard, local, magnification, error)) fail(line, error);
      } else {
        const QPointF scene = guard->mapTo(guard->window(), local.toPoint());
        const QPointF global = guard->mapToGlobal(local.toPoint());
        for (Qt::NativeGestureType type : {Qt::BeginNativeGesture, Qt::ZoomNativeGesture, Qt::EndNativeGesture}) {
          QNativeGestureEvent event(type, QPointingDevice::primaryPointingDevice(), 2, local, scene, global,
                                    type == Qt::ZoomNativeGesture ? magnification : 0, QPointF());
          QCoreApplication::sendEvent(guard, &event);
        }
      }
    });
  } else if (name == QLatin1String("trackpad-scroll")) {
    double x = 0, y = 0, dx = 0, dy = 0;
    Qt::KeyboardModifiers modifiers;
    const bool momentum = a.size() == 6 && a.at(5) == QLatin1String("momentum");
    if (!toNumber(a.at(0), x) || !toNumber(a.at(1), y) ||
        !toNumber(a.at(2), dx) || !toNumber(a.at(3), dy) ||
        !parseModifiers(a.at(4), modifiers) || (a.size() == 6 && !momentum)) {
      fail(line, QStringLiteral("trackpad-scroll <x%> <y%> <dx> <dy> <mods> [momentum]"));
      return;
    }
    QPoint at;
    if (!viewPoint(x, y, at)) {
      fail(line, QStringLiteral("no 3D view"));
      return;
    }
    queue([this, at, dx, dy, modifiers, momentum] {
      QWidget* view = viewer();
      if (!view || !m_main) return;
      const QPoint global = topWindow()->mapToGlobal(at);
      QWheelEvent event(QPointF(view->mapFromGlobal(global)), QPointF(global),
                        QPoint(qRound(dx), qRound(dy)), QPoint(), Qt::NoButton,
                        modifiers, momentum ? Qt::ScrollMomentum : Qt::ScrollUpdate, false);
      QCoreApplication::sendEvent(view, &event);
    });
  } else if (name == QLatin1String("wheel-burst")) {
    double x = 0;
    double y = 0;
    double notches = 0;
    double count = 0;
    Qt::KeyboardModifiers modifiers;
    if (!toNumber(a.at(0), x) || !toNumber(a.at(1), y) || !toNumber(a.at(2), notches) || !toNumber(a.at(3), count) ||
        count < 1 || (a.size() > 4 && !parseModifiers(a.at(4), modifiers))) {
      fail(line, QStringLiteral("wheel-burst <x%> <y%> <notches> <count> [mods]"));
      return;
    }
    QPoint at;
    if (!viewPoint(x, y, at)) {
      fail(line, QStringLiteral("no 3D view"));
      return;
    }
    queue([this, at] { sendMouse(QEvent::MouseMove, at, Qt::NoButton, Qt::NoButton, Qt::NoModifier); });
    for (int i = 0; i < qRound(count); ++i) {
      queue([this, at, notches, modifiers] { sendWheel(at, qRound(notches), modifiers); });
    }
  } else if (name == QLatin1String("wheel-notches")) {
    // wheel-notches <x%> <y%> <notches>... (mitcad#3367): one wheel event
    // for each count, all in one action, so that no frame and no timer
    // comes between them however busy the machine is.
    double x = 0;
    double y = 0;
    QList<int> counts;
    bool valid = toNumber(a.at(0), x) && toNumber(a.at(1), y);
    for (int i = 2; valid && i < a.size(); ++i) {
      double notches = 0;
      valid = toNumber(a.at(i), notches) && qRound(notches) != 0;
      counts.append(qRound(notches));
    }
    if (!valid) {
      fail(line, QStringLiteral("wheel-notches <x%> <y%> <notches>..."));
      return;
    }
    QPoint at;
    if (!viewPoint(x, y, at)) {
      fail(line, QStringLiteral("no 3D view"));
      return;
    }
    queue([this, at] { sendMouse(QEvent::MouseMove, at, Qt::NoButton, Qt::NoButton, Qt::NoModifier); });
    queue([this, at, counts] {
      for (const int notches : counts) {
        sendWheel(at, notches, Qt::NoModifier);
      }
    });

    // --- The mouse where the application logged a place
  } else if (name == QLatin1String("space-mouse")) {
    SpaceMouseAxes axes{};
    double milliseconds = 300;
    bool valid = true;
    for (int axis = 0; axis < 6 && valid; ++axis) {
      valid = toNumber(a.at(axis), axes[static_cast<std::size_t>(axis)]);
    }
    if (!valid || (a.size() > 6 && (!toNumber(a.at(6), milliseconds) || milliseconds < 0))) {
      fail(line, QStringLiteral("space-mouse <tx> <ty> <tz> <rx> <ry> <rz> [milliseconds]"));
      return;
    }
    auto* window = qobject_cast<MainWindow*>(m_main.data());
    if (window == nullptr || window->spaceMouse() == nullptr) {
      fail(line, QStringLiteral("space-mouse requires the main window"));
      return;
    }
    // Held for the time, then released, as a hand on the cap. Given to the
    // process's 3D mouse connection, as the backend gives the device's
    // input (mitcad#2297): it reaches the active design's view only.
    window->spaceMouse()->connection().motion(axes, false);
    const auto clock = std::make_shared<QElapsedTimer>();
    clock->start();
    whenReady([clock, milliseconds] { return clock->elapsed() >= milliseconds; }, milliseconds / 1000.0 + 5,
              QStringLiteral("space-mouse"), [this] {
                if (auto* owner = qobject_cast<MainWindow*>(m_main.data()); owner && owner->spaceMouse()) {
                  owner->spaceMouse()->connection().motion(SpaceMouseAxes{}, false);
                }
              });
  } else if (name == QLatin1String("space-mouse-button")) {
    bool ok = false;
    const int number = a.at(0).toInt(&ok);
    auto* window = qobject_cast<MainWindow*>(m_main.data());
    if (!ok || number < 1 || number > 32 || window == nullptr || window->spaceMouse() == nullptr) {
      fail(line, QStringLiteral("space-mouse-button <1..32> requires the main window"));
      return;
    }
    window->spaceMouse()->connection().button(number - 1, true);
    window->spaceMouse()->connection().button(number - 1, false);
  } else if (name == QLatin1String("space-mouse-press")) {
    // As space-mouse-button, without waiting for the main window to be
    // free of dialogs: a device's press reaches MitCad while any of its
    // windows is active, so that Preferences' 3D Mouse tab takes it
    // (mitcad#2678).
    bool ok = false;
    const int number = a.at(0).toInt(&ok);
    auto* window = qobject_cast<MainWindow*>(m_main.data());
    if (!ok || number < 1 || number > 32 || window == nullptr || window->spaceMouse() == nullptr) {
      fail(line, QStringLiteral("space-mouse-press <1..32> requires the main window"));
      return;
    }
    window->spaceMouse()->connection().button(number - 1, true);
    window->spaceMouse()->connection().button(number - 1, false);

    // --- The system
  } else if (name == QLatin1String("expect-view-angle")) {
    // expect-view-angle <x,y,z> <degrees> <tolerance>
    const QStringList parts = a.at(0).split(QLatin1Char(','));
    double x = 0;
    double y = 0;
    double z = 0;
    double degrees = 0;
    double tolerance = 0;
    if (parts.size() != 3 || !toNumber(parts.at(0), x) || !toNumber(parts.at(1), y) || !toNumber(parts.at(2), z) ||
        !toNumber(a.at(1), degrees) || !toNumber(a.at(2), tolerance) || std::hypot(std::hypot(x, y), z) < 1e-9) {
      fail(line, QStringLiteral("expect-view-angle <x,y,z> <degrees> <tolerance>"));
      return;
    }
    const gp_Vec normal(x, y, z);
    whenReady([this, normal, degrees, tolerance] {
      auto* view = qobject_cast<OcctViewer*>(viewer());
      if (!view) return false;
      const CameraState camera = view->camera();
      const double angle = gp_Vec(camera.target, camera.eye).Angle(normal) * 180.0 / 3.14159265358979323846;
      m_waitDetail = QStringLiteral("the direction to the camera is %1 degrees from it%2")
                         .arg(angle, 0, 'f', 2)
                         .arg(view->isNavigating() ? QStringLiteral(", the view still moving") : QString());
      return !view->isNavigating() && std::abs(angle - degrees) <= tolerance;
    }, 6, QStringLiteral("the view is not %1 degrees from %2").arg(a.at(1), a.at(0)));
  } else if (name == QLatin1String("expect-view-fill")) {
    // expect-view-fill <least %> <most %>
    double least = 0;
    double most = 0;
    if (!toNumber(a.at(0), least) || !toNumber(a.at(1), most) || most < least) {
      fail(line, QStringLiteral("expect-view-fill <least %> <most %>"));
      return;
    }
    whenReady([this, least, most] {
      auto* view = qobject_cast<OcctViewer*>(viewer());
      if (!view) return false;
      const Bnd_Box box = view->bodiesBox();
      const QRectF area = view->uncoveredArea();
      if (box.IsVoid() || area.isEmpty()) {
        m_waitDetail = QStringLiteral("no body shown or no free area");
        return false;
      }
      double low[3] = {};
      double high[3] = {};
      box.Get(low[0], low[1], low[2], high[0], high[1], high[2]);
      double left = 0;
      double right = 0;
      double top = 0;
      double bottom = 0;
      for (int corner = 0; corner < 8; ++corner) {
        const QPointF at = view->toWidgetF(gp_Pnt((corner & 1) != 0 ? high[0] : low[0], (corner & 2) != 0 ? high[1] : low[1],
                                                  (corner & 4) != 0 ? high[2] : low[2]));
        left = corner == 0 ? at.x() : std::min(left, at.x());
        right = corner == 0 ? at.x() : std::max(right, at.x());
        top = corner == 0 ? at.y() : std::min(top, at.y());
        bottom = corner == 0 ? at.y() : std::max(bottom, at.y());
      }
      const double share = 100.0 * std::max((right - left) / area.width(), (bottom - top) / area.height());
      const bool inside = area.adjusted(-2.0, -2.0, 2.0, 2.0).contains(QRectF(QPointF(left, top), QPointF(right, bottom)));
      m_waitDetail = QStringLiteral("the shown bodies fill %1 % of the free view%2%3")
                         .arg(share, 0, 'f', 1)
                         .arg(inside ? QString() : QStringLiteral(", outside it"),
                              view->isNavigating() ? QStringLiteral(", the view still moving") : QString());
      return !view->isNavigating() && inside && share >= least && share <= most;
    }, 6, QStringLiteral("the shown bodies do not fill %1 to %2 % of the free view").arg(a.at(0), a.at(1)));
  } else if (name == QLatin1String("expect-view-framed-free")) {
    // mitcad#2684: the box a fit frames (the shown objects') lies inside
    // the part of the view the panels leave free (the Floating layout's
    // toolbar rows and cards; the whole view in the Docked layout) and is
    // centred in it, within a twentieth of its size.
    whenReady([this] {
      auto* view = qobject_cast<OcctViewer*>(viewer());
      if (!view) return false;
      const QRectF free = view->uncoveredArea();
      const QRectF shown = view->fittedScreenBox();
      if (shown.isEmpty() || free.isEmpty()) {
        m_waitDetail = QStringLiteral("nothing shown or no free area");
        return false;
      }
      const QPointF off = shown.center() - free.center();
      m_waitDetail = QStringLiteral("the fitted box at %1,%2 to %3,%4, the free area at %5,%6 to %7,%8")
                         .arg(qRound(shown.left())).arg(qRound(shown.top()))
                         .arg(qRound(shown.right())).arg(qRound(shown.bottom()))
                         .arg(qRound(free.left())).arg(qRound(free.top()))
                         .arg(qRound(free.right())).arg(qRound(free.bottom()));
      return free.adjusted(-2.0, -2.0, 2.0, 2.0).contains(shown) &&
             std::abs(off.x()) <= 0.05 * free.width() + 2.0 && std::abs(off.y()) <= 0.05 * free.height() + 2.0;
    }, 6, QStringLiteral("the fitted model is not centred inside the free part of the view"), [] {
      qInfo().noquote() << QStringLiteral("TestDriver: the model is framed in the free part of the view");
    });
  } else if (name == QLatin1String("space-mouse-test-driver")) {
    // The driver going away while MitCad is idle and coming back
    // (mitcad#5138): the stand-in's sessions are lost, and it logs a call
    // the backend makes on one after it was told.
    if (!setSpaceMouseTestDriverState(a.at(0))) {
      fail(line, QStringLiteral("space-mouse-test-driver driver-stopped|device-closed|device-gone|back needs the "
                                "test 3DxWare runtime (MITCAD_TEST_3DXWARE=1, Windows)"));
      return;
    }
  } else if (name == QLatin1String("view-scale")) {
    // view-scale <mm> [x,y,z] (mitcad#5232): the camera as it is, zoomed at
    // once so that a device pixel of the view covers <mm> at the camera's
    // target; with a model point (mitcad#5393), the eye and the target moved
    // first by the same step so that the point is the target, at the view's
    // centre (the direction and the distance kept).
    auto* view = qobject_cast<OcctViewer*>(viewer());
    double millimetres = 0;
    double centre[3] = {0.0, 0.0, 0.0};
    const bool centred = a.size() > 1;
    bool parsed = toNumber(a.at(0), millimetres) && millimetres > 0;
    if (parsed && centred) {
      const QStringList coordinates = a.at(1).split(QLatin1Char(','));
      parsed = coordinates.size() == 3;
      for (int i = 0; parsed && i < 3; ++i) {
        parsed = toNumber(coordinates.at(i).trimmed(), centre[i]);
      }
    }
    if (!parsed) {
      fail(line, QStringLiteral("view-scale <mm per device pixel> [<x,y,z>]"));
      return;
    }
    if (!view || view->height() <= 0) {
      fail(line, QStringLiteral("view-scale requires an initialized OCCT view"));
      return;
    }
    view->settleCamera();
    CameraState camera = view->camera();
    if (centred) {
      const gp_Pnt point(centre[0], centre[1], centre[2]);
      camera.eye.Translate(gp_Vec(camera.target, point));
      camera.target = point;
    }
    camera.height = millimetres * view->height() * view->devicePixelRatioF();
    view->setCamera(camera);
    view->settleCamera();
    qInfo().noquote() << QStringLiteral("TestDriver: view height %1 mm, %2 mm per device pixel%3")
                             .arg(camera.height, 0, 'f', 1)
                             .arg(millimetres, 0, 'g', 6)
                             .arg(centred ? QStringLiteral(", centred on %1").arg(a.at(1)) : QString());
  } else if (name == QLatin1String("view-frame-box")) {
    // view-frame-box <x,y,z> <x,y,z> (mitcad#6351): the view fitted at once
    // to the box between two model points in the part no card covers, as Fit
    // frames the selection (OcctViewer::frameBox); the step ends when the
    // view rests, its places logged where they are now.
    Bnd_Box box;
    for (const QString& corner : a) {
      const QStringList coordinates = corner.split(QLatin1Char(','));
      double at[3] = {0.0, 0.0, 0.0};
      bool parsed = coordinates.size() == 3;
      for (int i = 0; parsed && i < 3; ++i) {
        parsed = toNumber(coordinates.at(i).trimmed(), at[i]);
      }
      if (!parsed) {
        fail(line, QStringLiteral("view-frame-box <x,y,z> <x,y,z>"));
        return;
      }
      box.Add(gp_Pnt(at[0], at[1], at[2]));
    }
    auto* view = qobject_cast<OcctViewer*>(viewer());
    if (view == nullptr || view->height() <= 0) {
      fail(line, QStringLiteral("view-frame-box requires an initialized OCCT view"));
      return;
    }
    view->settleCamera();
    view->frameBox(box);
    view->settleCamera();
    const auto since = std::make_shared<QElapsedTimer>();
    since->start();
    whenReady(
        [this, since] {
          // The frame drawn, the places' and the view's rest timers run out.
          auto* now = qobject_cast<OcctViewer*>(viewer());
          return now != nullptr && since->elapsed() >= kFramedRestMs &&
                 ((!TestSync::settling() && !now->isNavigating()) || since->elapsed() >= kSettleLimitMs);
        },
        6, QStringLiteral("the view did not come to rest"), [this, corners = a.join(QStringLiteral(" to "))] {
          if (auto* window = qobject_cast<MainWindow*>(m_main.data()); window != nullptr) {
            window->logSketchEntityPlaces();
          }
          const auto* now = qobject_cast<OcctViewer*>(viewer());
          const QRectF free = now != nullptr ? now->uncoveredArea() : QRectF();
          qInfo().noquote() << QStringLiteral("TestDriver: the view frames %1 in the free area at %2,%3 to %4,%5")
                                   .arg(corners)
                                   .arg(qRound(free.left()))
                                   .arg(qRound(free.top()))
                                   .arg(qRound(free.right()))
                                   .arg(qRound(free.bottom()));
        });
  } else if (name == QLatin1String("view-look")) {
    // view-look <x,y,z> (mitcad#7104): the camera turned at once to look
    // along the direction, Z up on the screen; its target, its distance and
    // its height stay.
    auto* view = qobject_cast<OcctViewer*>(viewer());
    const QStringList coordinates = a.at(0).split(QLatin1Char(','));
    double along[3] = {0.0, 0.0, 0.0};
    bool parsed = coordinates.size() == 3;
    for (int i = 0; parsed && i < 3; ++i) {
      parsed = toNumber(coordinates.at(i).trimmed(), along[i]);
    }
    if (!parsed || std::hypot(along[0], along[1]) < 1e-6) {
      fail(line, QStringLiteral("view-look <x,y,z>, not straight up or down"));
      return;
    }
    if (!view || view->height() <= 0) {
      fail(line, QStringLiteral("view-look requires an initialized OCCT view"));
      return;
    }
    view->settleCamera();
    CameraState camera = view->camera();
    const gp_Dir direction(along[0], along[1], along[2]);
    const gp_Dir right = direction.Crossed(gp_Dir(0.0, 0.0, 1.0));
    const double distance = camera.eye.Distance(camera.target);
    camera.eye = camera.target.Translated(gp_Vec(direction) * -distance);
    camera.up = right.Crossed(direction);
    view->setCamera(camera);
    view->settleCamera();
    qInfo().noquote() << QStringLiteral("TestDriver: the view looks along %1").arg(a.at(0));
  }
}

} // namespace mitcad
