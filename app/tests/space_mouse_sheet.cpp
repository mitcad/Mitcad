// SPDX-License-Identifier: MIT
// A 3D mouse on a drawing's sheet (mitcad#3132, GitHub mitcad/Mitcad#981;
// view/SpaceMouseSheet.hpp): the sheet's step pans it by heights of its
// widget and zooms it about the widget's middle, the way the Navigation
// mode says, rotation ignored and the zoom kept within its limits; a
// button's Fit fits the sheet and the commands that orient the 3D view do
// nothing in a drawing; the controller gives a planar target no rotation,
// whatever Lock Rotation says and also with Dominant axis only, and gives
// its rates again when the target changes; the sheet on Qt's offscreen
// platform moves by its frames' steps, stops at zero rates and when
// hidden, takes no turn, and ignores the wheel while the cap is deflected;
// its frames show the sheet's picture moved, painted again once after the
// motion (mitcad#3390).
#include "UnitTests.hpp"

#include <cmath>
#include <cstdio>
#include <initializer_list>
#include <memory>

#include <QApplication>
#include <QCoreApplication>
#include <QElapsedTimer>
#include <QEventLoop>
#include <QJsonArray>
#include <QJsonObject>
#include <QPoint>
#include <QPointF>
#include <QString>
#include <QStringList>
#include <QThread>
#include <QWheelEvent>

#include "drawings/DrawingSheetView.hpp"
#include "platform/SpaceMouseDevice.hpp"
#include "view/SpaceMouseController.hpp"
#include "view/SpaceMouseSheet.hpp"

namespace {

int failures = 0;
void check(bool value, const char* expression, int line) {
  if (!value) {
    std::fprintf(stderr, "space_mouse_sheet.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}
#define CHECK(value) check((value), #value, __LINE__)

bool nearly(double a, double b, double tolerance = 1e-9) { return std::abs(a - b) <= tolerance; }
bool nearly(const QPointF& a, const QPointF& b, double tolerance = 1e-9) {
  return nearly(a.x(), b.x(), tolerance) && nearly(a.y(), b.y(), tolerance);
}

// The sheet point at a widget point, as DrawingSheetView::toSheet takes it.
QPointF sheetAt(const mitcad::SpaceMouseSheetPlace& place, const QPointF& widget) {
  return {(widget.x() - place.origin.x()) / place.zoom, (place.origin.y() - widget.y()) / place.zoom};
}

void stepTests() {
  using namespace mitcad;
  const SpaceMouseSheetPlace start{2.0, QPointF(100.0, 500.0)};
  const QPointF centre(400.0, 300.0);
  const double height = 600.0;
  const auto step = [&](const SpaceMouseRates& rates, double seconds, SpaceMouseMode mode) {
    return spaceMouseSheetStep(start, centre, height, rates, seconds, mode, 0.05, 200.0);
  };
  // Object mode: pushed to the right the sheet moves to the right by the
  // widget's heights per second, lifted it moves up (a smaller y).
  SpaceMouseRates right;
  right.panX = 1.0;
  SpaceMouseSheetPlace moved = step(right, 0.1, SpaceMouseMode::Object);
  CHECK(nearly(moved.origin, QPointF(160.0, 500.0)) && moved.zoom == start.zoom);
  SpaceMouseRates up;
  up.panY = 0.5;
  moved = step(up, 0.2, SpaceMouseMode::Object);
  CHECK(nearly(moved.origin, QPointF(100.0, 440.0)) && moved.zoom == start.zoom);
  // Camera and Fly: the other way round.
  CHECK(nearly(step(right, 0.1, SpaceMouseMode::Camera).origin, QPointF(40.0, 500.0)));
  CHECK(nearly(step(up, 0.2, SpaceMouseMode::Fly).origin, QPointF(100.0, 560.0)));
  // Pulled toward the user: closer by e-folds per second, about the
  // widget's middle, whose sheet point stays there.
  SpaceMouseRates closer;
  closer.zoom = 1.0;
  moved = step(closer, 0.5, SpaceMouseMode::Object);
  CHECK(nearly(moved.zoom, start.zoom * std::exp(0.5)));
  CHECK(nearly(sheetAt(moved, centre), sheetAt(start, centre), 1e-9));
  moved = step(closer, 0.5, SpaceMouseMode::Camera);
  CHECK(nearly(moved.zoom, start.zoom * std::exp(-0.5)));
  CHECK(nearly(sheetAt(moved, centre), sheetAt(start, centre), 1e-9));
  // The zoom stays within its limits, the middle still kept.
  closer.zoom = 50.0;
  moved = step(closer, 1.0, SpaceMouseMode::Object);
  CHECK(moved.zoom == 200.0 && nearly(sheetAt(moved, centre), sheetAt(start, centre), 1e-6));
  moved = step(closer, 1.0, SpaceMouseMode::Camera);
  CHECK(moved.zoom == 0.05 && nearly(sheetAt(moved, centre), sheetAt(start, centre), 1e-6));
  // A turn moves nothing: the sheet stays planar.
  SpaceMouseRates turn;
  turn.pitch = 1.0;
  turn.yaw = -1.0;
  turn.roll = 1.0;
  moved = step(turn, 0.1, SpaceMouseMode::Object);
  CHECK(moved.origin == start.origin && moved.zoom == start.zoom);
  // A step that makes no place leaves the sheet as it was.
  moved = step(right, std::nan(""), SpaceMouseMode::Object);
  CHECK(moved.origin == start.origin && moved.zoom == start.zoom);
  moved = step(right, -1.0, SpaceMouseMode::Object);
  CHECK(moved.origin == start.origin);
  moved = spaceMouseSheetStep(start, centre, 0.0, right, 0.1, SpaceMouseMode::Object, 0.05, 200.0);
  CHECK(moved.origin == start.origin);
}

void commandTests() {
  using mitcad::SpaceMouseSheetCommand;
  using mitcad::spaceMouseSheetCommand;
  CHECK(spaceMouseSheetCommand(QStringLiteral("view.fit")) == SpaceMouseSheetCommand::FitSheet);
  for (const char* id : {"view.home", "view.top", "view.bottom", "view.front", "view.back", "view.left",
                         "view.right", "view.iso", "view.look_at", "view.orthographic", "view.perspective",
                         "view.perspective_orthographic_faces", "view.turn_left", "view.turn_up"}) {
    CHECK(spaceMouseSheetCommand(QString::fromLatin1(id)) == SpaceMouseSheetCommand::Nothing);
  }
  CHECK(spaceMouseSheetCommand(mitcad::spaceMouseLockRotationCommand()) == SpaceMouseSheetCommand::Run);
  CHECK(spaceMouseSheetCommand(QStringLiteral("file.save")) == SpaceMouseSheetCommand::Run);
  CHECK(spaceMouseSheetCommand(QString()) == SpaceMouseSheetCommand::Run);
}

class QuietBackend final : public mitcad::SpaceMouseBackend {
public:
  QString name() const override { return QStringLiteral("Quiet"); }
  bool start(QString&) override { return false; }
};

void controllerTests() {
  using namespace mitcad;
  SpaceMouseSettings settings;
  bool planar = true;
  SpaceMouseRates last;
  int rateCalls = 0;
  SpaceMouseController::Hooks hooks;
  hooks.settings = [&settings] { return settings; };
  hooks.flat = [] { return false; };
  hooks.planar = [&planar] { return planar; };
  hooks.rates = [&last, &rateCalls](const SpaceMouseRates& rates) {
    last = rates;
    ++rateCalls;
  };
  hooks.change = [&settings](const SpaceMouseSettings& changed) { settings = changed; };
  const auto factory = []() -> std::unique_ptr<SpaceMouseBackend> { return std::make_unique<QuietBackend>(); };
  SpaceMouseController controller(std::move(hooks), factory);

  // A push with a turn: the sheet takes the pan and the zoom only.
  controller.motion({0.8, 0.0, 0.8, 0.8, 0.8, 0.8}, false);
  CHECK(last.panX > 0.0 && last.zoom > 0.0 && !last.turning());
  // Lock Rotation toggled (the settings' lock, as outside a sketch): the
  // sheet never turns, locked or not.
  const bool locked = controller.toggleRotationLock();
  CHECK(locked && settings.lockRotation);
  controller.motion({0.0, 0.0, 0.0, 0.9, 0.9, 0.9}, false);
  CHECK(!last.moving());
  CHECK(!controller.toggleRotationLock() && !settings.lockRotation);
  controller.motion({0.0, 0.0, 0.0, 0.9, 0.9, 0.9}, false);
  CHECK(!last.moving());
  controller.motion(SpaceMouseAxes{}, false);
  CHECK(!last.moving());
  // Dominant axis only: a turn deflected most does not hold the motion,
  // the pan moves the sheet.
  settings.dominantAxis = true;
  controller.motion({0.4, 0.0, 0.0, 0.9, 0.0, 0.0}, false);
  CHECK(last.panX > 0.0 && !last.turning());
  controller.motion(SpaceMouseAxes{}, false);
  // In the 3D view the same push turns it (the turn deflected most).
  planar = false;
  controller.motion({0.4, 0.0, 0.0, 0.9, 0.0, 0.0}, false);
  CHECK(last.turning() && last.panX == 0.0);
  controller.motion(SpaceMouseAxes{}, false);
  settings.dominantAxis = false;

  // The target changes while the cap is held: the rates are given again
  // at once, for the view shown now.
  controller.motion({0.0, 0.0, 0.0, 0.0, 0.8, 0.0}, false);
  CHECK(last.turning());
  planar = true;
  const int before = rateCalls;
  controller.targetChanged();
  CHECK(rateCalls == before + 1 && !last.moving());
  planar = false;
  controller.targetChanged();
  CHECK(rateCalls == before + 2 && last.turning());
  controller.motion(SpaceMouseAxes{}, false);
  CHECK(!last.moving());
}

QJsonObject blankSheet(double width, double height) {
  return {{QStringLiteral("width"), width},
          {QStringLiteral("height"), height},
          {QStringLiteral("views"), QJsonArray()},
          {QStringLiteral("annotations"), QJsonArray()},
          {QStringLiteral("groups"), QJsonArray()}};
}

void wheel(QWidget& widget, const QPointF& at, int steps) {
  QWheelEvent event(at, widget.mapToGlobal(at), QPoint(), QPoint(0, 120 * steps), Qt::NoButton, Qt::NoModifier,
                    Qt::NoScrollPhase, false);
  QApplication::sendEvent(&widget, &event);
}

void sheetViewTests() {
  using namespace mitcad;
  using mitcad::drawings::DrawingSheetView;
  DrawingSheetView sheet;
  sheet.resize(800, 600);
  sheet.show();
  sheet.setSheet(blankSheet(297.0, 210.0));
  const QPointF corner = sheet.toWidget(QPointF());
  const double zoom = sheet.zoom();

  // A push to the right: each frame moves the sheet by its time's share of
  // the widget's height per second.
  SpaceMouseRates right;
  right.panX = 1.0;
  sheet.setSpaceMouseRates(right, SpaceMouseMode::Object);
  CHECK(sheet.spaceMouseMoving());
  // The sheet painted once; the motion's frames show that picture moved
  // without painting it again (mitcad#3390).
  CHECK(!sheet.grab().isNull());
  const int painted = sheet.sheetPaints();
  sheet.stepSpaceMouse(0.1);
  CHECK(nearly(sheet.toWidget(QPointF()), corner + QPointF(60.0, 0.0), 1e-6) && sheet.zoom() == zoom);
  CHECK(!sheet.grab().isNull());
  sheet.stepSpaceMouse(0.05);
  CHECK(!sheet.grab().isNull());
  CHECK(sheet.sheetPaints() == painted);
  CHECK(sheet.motionSteps() == 2);
  // Released: it stops; a later frame of its timer moves nothing.
  sheet.setSpaceMouseRates(SpaceMouseRates(), SpaceMouseMode::Object);
  CHECK(!sheet.spaceMouseMoving());
  const QPointF stopped = sheet.toWidget(QPointF());
  sheet.stepSpaceMouse(0.1);
  CHECK(sheet.toWidget(QPointF()) == stopped);
  // Painted again where the motion left it, once, after its end.
  QElapsedTimer settling;
  settling.start();
  while (sheet.sheetPaints() == painted && settling.elapsed() < 3000) {
    QCoreApplication::processEvents(QEventLoop::AllEvents, 20);
    QThread::msleep(10);
    CHECK(!sheet.grab().isNull());
  }
  CHECK(sheet.sheetPaints() == painted + 1);
  CHECK(sheet.motionSteps() == 0);

  // Camera mode: a pull toward the user moves the camera closer to the
  // sheet's other side, so the sheet goes smaller, about the middle.
  SpaceMouseRates pull;
  pull.zoom = 1.0;
  const QPointF middle(400.0, 300.0);
  const QPointF underMiddle = sheet.toSheet(middle);
  sheet.setSpaceMouseRates(pull, SpaceMouseMode::Camera);
  sheet.stepSpaceMouse(0.5);
  CHECK(nearly(sheet.zoom(), zoom * std::exp(-0.5), 1e-9));
  CHECK(nearly(sheet.toSheet(middle), underMiddle, 1e-6));
  sheet.setSpaceMouseRates(SpaceMouseRates(), SpaceMouseMode::Camera);

  // A turn alone does not move the sheet at all.
  SpaceMouseRates turn;
  turn.yaw = 1.0;
  turn.pitch = 1.0;
  turn.roll = 1.0;
  sheet.setSpaceMouseRates(turn, SpaceMouseMode::Object);
  CHECK(!sheet.spaceMouseMoving());

  // The wheel is ignored while the cap is deflected, then zooms again once
  // no motion has been seen for a while (a sheet of its own: the quiet
  // time has a clock of the sheet's).
  sheet.spaceMouseInput(true);
  const double beforeWheel = sheet.zoom();
  wheel(sheet, middle, 2);
  CHECK(sheet.zoom() == beforeWheel);
  sheet.spaceMouseInput(false);
  DrawingSheetView other;
  other.resize(800, 600);
  other.show();
  other.setSheet(blankSheet(297.0, 210.0));
  const double otherZoom = other.zoom();
  wheel(other, middle, 2);
  CHECK(other.zoom() > otherZoom);

  // A hidden sheet keeps still, and one hidden during a motion stops.
  sheet.setSpaceMouseRates(right, SpaceMouseMode::Object);
  CHECK(sheet.spaceMouseMoving());
  sheet.hide();
  CHECK(!sheet.spaceMouseMoving());
  sheet.setSpaceMouseRates(right, SpaceMouseMode::Object);
  CHECK(!sheet.spaceMouseMoving());
}

} // namespace

int spaceMouseSheetTests() {
  stepTests();
  commandTests();
  controllerTests();
  sheetViewTests();
  return failures;
}
MITCAD_UNIT_TEST(spaceMouseSheetTests);
