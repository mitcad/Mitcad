// SPDX-License-Identifier: MIT
#include "SketchController.hpp"
#include "platform/NativeInlineEditor.hpp"

#include <algorithm>
#include <cmath>
#include <limits>
#include <map>
#include <optional>
#include <tuple>
#include <utility>

#include <QAction>
#include <QButtonGroup>
#include <QCoreApplication>
#include <QElapsedTimer>
#include <QGuiApplication>
#include <QHBoxLayout>
#include <QJsonArray>
#include <QJsonDocument>
#include <QKeyEvent>
#include <QKeySequence>
#include <QLabel>
#include <QLineEdit>
#include <QMessageBox>
#include <QPushButton>
#include <QRegularExpression>
#include <QResizeEvent>
#include <QScopeGuard>
#include <QSettings>
#include <QTimer>
#include <QToolButton>
#include <QToolTip>
#include <QtLogging>
#include <gp_Vec.hxx>

#include "../OcctViewer.hpp"
#include "../mcp/LogNames.hpp"
#include "../view/AnnotationDialogs.hpp"
#include "../view/ViewToolTip.hpp"
#include "../framework/CommandRegistry.hpp"
#include "../framework/CommandKeyTexts.hpp"
#include "../framework/Diagnostics.hpp"
#include "../framework/Dialogs.hpp"
#include "../framework/HistoryKeys.hpp"
#include "../framework/Json.hpp"
#include "../framework/KeyPosition.hpp"
#include "../framework/MenuBarReveal.hpp"
#include "../framework/ModelBusy.hpp"
#include "../framework/ModelMessages.hpp"
#include "../framework/ModelShapes.hpp"
#include "../framework/Numbers.hpp"
#include "../framework/ParameterField.hpp"
#include "../framework/Theme.hpp"
#include "../framework/TestSync.hpp"
#include "../framework/UndoSteps.hpp"
#include "FieldClearance.hpp"
#include "HoverReveal.hpp"
#include "OffsetPointPick.hpp"
#include "OffsetPoints.hpp"
#include "SketchConflict.hpp"
#include "SketchFieldStyle.hpp"
#include "SketchLengthText.hpp"
#include "SketchOverlay.hpp"
#include "SketchPreferences.hpp"
#include "SketchTool.hpp"

namespace mitcad::sketch {
namespace {

// Shift+Return and Shift+Enter in a sketch value editor (mitcad#2090):
// accepted as Enter accepts it, marked to replace what blocks the new
// dimension. Installed before the parameter suggestions' filter, which
// therefore sees the keys first: with its list open, Enter picks a row
// whatever the modifiers, and nothing is accepted here.
class ShiftEnterFilter : public QObject {
public:
  ShiftEnterFilter(QObject* parent, std::function<void()> accept) : QObject(parent), m_accept(std::move(accept)) {}

  bool eventFilter(QObject* watched, QEvent* event) override {
    if (event->type() == QEvent::KeyPress) {
      const auto* key = static_cast<QKeyEvent*>(event);
      const Qt::KeyboardModifiers held = key->modifiers() & ~Qt::KeyboardModifiers(Qt::KeypadModifier);
      if ((key->key() == Qt::Key_Return || key->key() == Qt::Key_Enter) && held == Qt::ShiftModifier) {
        m_accept();
        return true;
      }
    }
    return QObject::eventFilter(watched, event);
  }

private:
  std::function<void()> m_accept;
};

// A letter with Ctrl (Cmd on macOS) in a value field, before the window's
// shortcuts and the field's own keys: Ctrl+D the R/Ø switch (mitcad#3213),
// Ctrl+T the dimension's tolerance (mitcad#8219).
class FieldKeyFilter : public QObject {
public:
  FieldKeyFilter(QObject* parent, Qt::Key letter, std::function<void()> action)
      : QObject(parent), m_letter(letter), m_action(std::move(action)) {}

  bool isSwitchKey(const QKeyEvent* key) const {
    const Qt::KeyboardModifiers held = key->modifiers() & ~Qt::KeyboardModifiers(Qt::KeypadModifier);
    // Or a non-Latin layout's key at the letter's place (mitcad#5001).
    return (key->key() == m_letter || keyAtPosition(*key) == m_letter) && held == Qt::ControlModifier;
  }

  bool eventFilter(QObject* watched, QEvent* event) override {
    if (event->type() == QEvent::ShortcutOverride && isSwitchKey(static_cast<QKeyEvent*>(event))) {
      event->accept();
      return true;
    }
    if (event->type() == QEvent::KeyPress && isSwitchKey(static_cast<QKeyEvent*>(event))) {
      m_action();
      return true;
    }
    return QObject::eventFilter(watched, event);
  }

private:
  Qt::Key m_letter;
  std::function<void()> m_action;
};

// The sketch modes of every open document window: Show points is one
// setting per user (mitcad#1764), so a change in one window draws or hides
// the points in the others too.
std::vector<SketchController*>& liveControllers() {
  static std::vector<SketchController*> controllers;
  return controllers;
}

// A press that moves further than this starts a drag.
constexpr double kDragPixels = kClickPixels;
// What the sketch work of the moves since the last shown frame may take (ms)
// before only the newest of the waiting ones is worked out: half a frame at
// 120 per second.
constexpr double kMoveBudgetMs = 4.0;
// How long a drag's step waits for the frame of the one before it (ms): a
// view that is covered or never painted shows none.
constexpr int kUnshownMs = 50;
// A point dragged with these held goes where it is dropped, without
// snapping (mitcad#1538): Shift, or Alt where the desktop leaves Alt-drags
// to the application, as the drawing sheet's tools.
bool dragsFreely(Qt::KeyboardModifiers modifiers) {
  return modifiers.testFlag(Qt::ShiftModifier) || modifiers.testFlag(Qt::AltModifier);
}
// Sketch geometry this near the cursor is under it.
constexpr double kPointPixels = 8.0;
constexpr double kCurvePixels = 6.0;

// The fields float over the view: light, with the light roles' text, frame
// and selection, unless Preferences › Sketch › Dark value fields on a dark
// view is on and the view's background is dark, which gives the roles' dark
// values (SketchFieldStyle.hpp, mitcad#5162). SketchController::fieldStyle
// chooses; restyleFields follows a change of either.

// A dimension's value or a constraint's glyph of sketch `uid` as a
// selection item ("fix:<entity>" for a fixed entity's lock).
SelectionItem annotationItem(const QString& uid, const SketchOverlay::Hit& hit) {
  SelectionItem item;
  item.kind = hit.kind == SketchOverlay::Hit::Kind::Dimension ? SelectKind::SketchDimension
                                                              : SelectKind::SketchConstraint;
  item.owner = uid;
  item.name = hit.kind == SketchOverlay::Hit::Kind::Fixed ? QStringLiteral("fix:") + hit.id : hit.id;
  return item;
}

double unitScale(const QString& unit) {
  if (unit == QStringLiteral("cm")) {
    return 10.0;
  }
  if (unit == QStringLiteral("m")) {
    return 1000.0;
  }
  if (unit == QStringLiteral("in")) {
    return 25.4;
  }
  if (unit == QStringLiteral("ft")) {
    return 304.8;
  }
  if (unit == QStringLiteral("um")) {
    return 0.001;
  }
  return 1.0;
}

QString kindKey(FieldSpec::Kind kind) {
  switch (kind) {
  case FieldSpec::Kind::Angle:
    return QStringLiteral("angle");
  case FieldSpec::Kind::Count:
  case FieldSpec::Kind::Ratio:
    return QStringLiteral("unitless");
  case FieldSpec::Kind::Length:
  case FieldSpec::Kind::Text:
    break;
  }
  return QStringLiteral("length");
}

double screenDistance(const QPointF& a, const QPointF& b) {
  return std::hypot(a.x() - b.x(), a.y() - b.y());
}

// How far `p` is from the straight piece from `a` to `b`, in pixels.
double pieceDistance(const QPointF& p, const QPointF& a, const QPointF& b) {
  const QPointF d = b - a;
  const double length = QPointF::dotProduct(d, d);
  const double t = length > 0.0 ? std::clamp(QPointF::dotProduct(p - a, d) / length, 0.0, 1.0) : 0.0;
  return screenDistance(p, a + d * t);
}

QJsonArray xy(const V2& p) { return QJsonArray{p.x, p.y}; }

// A drawing tool's next click goes where the pointer is: a value field (with
// its fx button) keeps this far from it (mitcad#671).
constexpr double kFieldClearance = 12.0;

bool coversPointer(const QRectF& row, const QPointF& pointer) {
  return row.adjusted(-kFieldClearance, -kFieldClearance, kFieldClearance, kFieldClearance).contains(pointer);
}

bool overlapsField(const QRectF& row, const QVector<QRectF>& occupied) {
  return std::any_of(occupied.begin(), occupied.end(),
                     [&row](const QRectF& other) { return other.adjusted(-4, -4, 4, 4).intersects(row); });
}

// The room the buttons at a value field's right side take of it: each icon
// button (the fx button) as wide as the line edit makes it, and its step
// buttons (mitcad#2327).
int fieldButtonsWidth(const QLineEdit& edit) {
  int width = 0;
  for (const QToolButton* button : edit.findChildren<QToolButton*>(QString(), Qt::FindDirectChildrenOnly)) {
    if (button->defaultAction() && button->defaultAction()->isVisible()) {
      width += kValueFieldIconButton;
    }
  }
  if (const ParameterField* stepping = ParameterField::of(&edit);
      stepping != nullptr && stepping->stepButtons() != nullptr) {
    width += ParameterField::stepButtonsRoom(&edit);
  }
  return width;
}

// The width a value field needs to show all of its text: the text, its
// margins (a name label before it), the frame and padding of the field style,
// the line edit's own margin and cursor, and each icon button at its side
// (the fx button), as wide as the line edit makes them (16 px icon, 6 px
// frame, 4 px margin; kValueFieldFrame and kValueFieldIconButton, which
// the start width of mitcad#5161 counts too). From `base` up to
// grownFieldLimit: a third of the view, more in a narrow one, and no wider
// than `widest`, the widest place the cards over the view leave
// (mitcad#6950); never narrower than `base` (mitcad#1724).
struct FieldFit {
  int width = 0; // the field's width
  int text = 0;  // its text's
  int room = 0;  // the room the field gives its text
};

FieldFit fieldFit(const QLineEdit& edit, int base, int viewWidth, int widest) {
  const QMargins margins = edit.textMargins();
  const int chrome = margins.left() + margins.right() + kValueFieldFrame + fieldButtonsWidth(edit);
  FieldFit fit;
  fit.text = edit.fontMetrics().horizontalAdvance(edit.text());
  fit.width = std::clamp(fit.text + chrome, base, std::max(base, grownFieldLimit(viewWidth, widest)));
  fit.room = fit.width - chrome;
  return fit;
}

// The place nearest `row` in the room (off the cards over the view,
// mitcad#6950) that keeps clear of the pointer and of the fields placed
// already. A move towards the pointer (against
// `away`, from the pointer to where the field belongs) counts up to twice
// its length, so the field goes to the side away from the pointer, off the
// geometry the pointer is still drawing. Without any such place: one that
// keeps clear of the pointer at least.
QRectF clearPlace(const QRectF& row, const QPointF& away, const FieldRoom& room, const QVector<QRectF>& occupied,
                  const QPointF& pointer) {
  constexpr int kDirections = 16;
  constexpr double kStep = 4.0;
  const double reach = std::hypot(room.area.width(), room.area.height());
  constexpr double kNone = std::numeric_limits<double>::infinity();
  QRectF best = row;
  double bestCost = kNone;
  QRectF crowded = row; // clear of the pointer, over another field
  double crowdedCost = kNone;
  for (int i = 0; i < kDirections; ++i) {
    const double angle = 2.0 * kPi * i / kDirections;
    const QPointF direction(std::cos(angle), std::sin(angle));
    for (double t = kStep; t <= reach; t += kStep) {
      const QRectF candidate = insideOf(row.translated(direction * t), room.area);
      if (coversPointer(candidate, pointer) || !inRoom(candidate, room)) {
        continue;
      }
      const double cost = moveCost(row, candidate, away);
      if (overlapsField(candidate, occupied)) {
        if (cost < crowdedCost) {
          crowded = candidate;
          crowdedCost = cost;
        }
        continue;
      }
      if (cost < bestCost) {
        best = candidate;
        bestCost = cost;
      }
      break; // further along this direction only costs more
    }
  }
  return bestCost < kNone ? best : crowded;
}

// The point of what a drawing tool's value measures that its dimension's
// value lies away from (mitcad#4283): a length's middle, an angle's corner,
// the centre of a circle, an arc or an ellipse.
std::optional<V2> measuredFrom(const ToolPreview::FieldDimension& value) {
  if (value.model.curves.empty()) {
    return std::nullopt;
  }
  const Curve2& curve = value.model.curves.front().curve;
  if (value.dimension.type == QLatin1String("angle")) {
    return curve.a;
  }
  return curve.type == Curve2::Type::Line ? curve.middle() : curve.center;
}

// The sources of sketch mode's errors (mitcad#1621,
// SketchHost::showSourceError): each goes when its source closes, the
// sketch's with all of them.
const QString kSketchSource = QStringLiteral("sketch");
const QString kToolSource = QStringLiteral("sketch/tool");
const QString kEditorSource = QStringLiteral("sketch/editor");

} // namespace

// The handle tip under a screen position (mitcad#2627), defined below.
static std::optional<SketchController::HandleTip> tipAt(const SketchController& c, const QPointF& screen);

// ---------------------------------------------------------------------------
// SketchOp

SketchOp::SketchOp(SketchController& controller) : m_c(controller) {
  try {
    // Asked first (mitcad#6114): a read that would be refused is not begun.
    if (!m_c.host().modelReadableNow()) {
      throw ModelBusy();
    }
    m_depth = m_c.undoDepth();
  } catch (const ModelBusy&) {
    // A job computes the model (mitcad#2500): the action changes nothing
    // and says why (run()), instead of a ModelBusy out of the menu's or the
    // key's handler, which ends the application on macOS.
    m_busy = true;
    qWarning().noquote() << QStringLiteral("Sketch action refused: %1").arg(errorText(ModelBusy()));
  }
  // The last action's refusal is no longer shown (mitcad#1566).
  m_c.setConflict(QStringLiteral("action"), {});
  // Add constraints while drawing (mitcad#4341), for the whole action.
  m_drawingConstraints = addConstraintsWhileDrawing();
  // Project body references as construction (mitcad#5897), likewise.
  m_bodyConstruction = projectBodyReferencesAsConstruction();
}

void SketchOp::logDrawingConstraintSkipped(const QString& point, const QString& what) {
  qDebug().noquote() << QStringLiteral("Snap constraint skipped: %1 %2: add constraints while drawing is off")
                            .arg(point.isEmpty() ? QStringLiteral("-") : point, what);
}

SketchOp::~SketchOp() {
  if (!m_finished) {
    // Nothing may leave a destructor (an unwinding one would terminate).
    try {
      rollback();
    } catch (const std::exception& e) {
      qWarning().noquote() << QStringLiteral("Sketch action not taken back: %1").arg(logname::text(errorText(e)));
    }
  }
}

QJsonObject SketchOp::command(const QString& name) const {
  return {{QStringLiteral("cmd"), name}, {QStringLiteral("sketch"), m_c.uid()}};
}

bool SketchOp::run(const QJsonObject& command, QJsonObject* result) {
  if (m_busy) {
    m_error = errorText(ModelBusy());
    qDebug().noquote() << QStringLiteral("Sketch command %1 refused: %2")
                              .arg(command.value(QStringLiteral("cmd")).toString(), logname::text(m_error));
    return false;
  }
  try {
    // A dimension asks for the first-dimension rule while the preference
    // is on (mitcad#860): the dimension tool's and a drawing tool's typed
    // value's alike.
    const QJsonObject asked = withFirstDimensionScale(command);
    // Where the dimensioned geometry is before the rule may scale the
    // sketch about its origin, for the view to follow it (mitcad#1948). The
    // sketch as last read: not read again here, so that what a tool holds
    // of it stays valid; geometry made in this action is not in it, and the
    // view then stays.
    std::optional<V2> anchor;
    if (asked.value(QStringLiteral("scale_sketch")).toBool()) {
      anchor = dimensionAnchor(m_c.model(), command);
    }
    const QJsonObject answer = m_c.runModel(asked);
    if (m_label.isEmpty()) {
      m_label = m_c.undoLabel();
    }
    m_stale = true;
    noteImplied(command, answer);
    noteScaled(answer);
    if (anchor && answer.value(QStringLiteral("scaled")).isDouble()) {
      followScale(*anchor, answer.value(QStringLiteral("scaled")).toDouble());
    }
    if (result != nullptr) {
      *result = answer;
    }
    return true;
  } catch (const std::exception& e) {
    // The log keeps the model's whole text; a refusal for conflicting
    // constraints is shown without its ids line, and what blocks it is
    // painted (mitcad#1566).
    const QString raw = errorText(e);
    qDebug().noquote() << QStringLiteral("Sketch command %1 refused: %2")
                              .arg(command.value(QStringLiteral("cmd")).toString(),
                                   logname::text(QString(raw).replace(QLatin1Char('\n'), QLatin1Char(' '))));
    const ConflictText conflict = splitConflict(raw);
    m_error = conflict.message;
    m_conflicted = conflict.conflict;
    m_conflict = conflict;
    if (conflict.conflict) {
      m_c.setConflict(QStringLiteral("action"), conflict.items);
    }
    return false;
  }
}

void SketchOp::tell(const QString& notice, NoticeLevel level) {
  m_notices << notice;
  // One message for the action: at the worst of its notices' levels.
  if (!isProblem(m_noticeLevel)) {
    m_noticeLevel = level;
  }
}

bool SketchOp::attempt(const QJsonObject& command) {
  const QString kept = m_error;
  const bool done = run(command);
  if (!done) {
    m_leftOut = true;
    // A constraint a snap or an inference adds, or a typed dimension: the
    // action goes on without it, and says why (mitcad#287).
    const bool dimension = command.contains(QStringLiteral("dimension"));
    const QJsonObject item =
        command.value(dimension ? QStringLiteral("dimension") : QStringLiteral("constraint")).toObject();
    const QString type = item.value(QStringLiteral("type")).toString();
    QStringList on;
    for (auto it = item.begin(); it != item.end(); ++it) {
      if (it.key() != QStringLiteral("type") && it.value().isString()) {
        on << it.value().toString();
      }
    }
    qDebug().noquote() << QStringLiteral("%1 %2 on %3 not added: %4")
                              .arg(dimension ? QStringLiteral("Dimension") : QStringLiteral("Constraint"), type,
                                   on.join(QStringLiteral(", ")), logname::text(m_error));
    const QString what = dimension ? QObject::tr("Dimension") : constraintName(type);
    tell(QObject::tr("%1 not added: %2").arg(what, m_error), NoticeLevel::Warning);
  }
  m_error = kept;
  return done;
}

void SketchOp::noteImplied(const QJsonObject& command, const QJsonObject& answer) {
  const QJsonArray implied = answer.value(QStringLiteral("implied_removed")).toArray();
  if (implied.isEmpty()) {
    return;
  }
  const QString type = command.value(QStringLiteral("constraint")).toObject().value(QStringLiteral("type")).toString();
  const QJsonArray made = answer.value(QStringLiteral("constraints")).toArray();
  const QString id = made.isEmpty() ? QString() : QStringLiteral(" ") + made.first().toString();
  for (const QJsonValue& v : implied) {
    const QJsonObject removed = v.toObject();
    const QString removedType = removed.value(QStringLiteral("type")).toString();
    qDebug().noquote() << QStringLiteral("Removed constraint %1 %2: implied by the new %3%4")
                              .arg(removedType, removed.value(QStringLiteral("constraint")).toString(), type, id);
    tell(QObject::tr("%1 removed: implied by the new %2").arg(constraintName(removedType), constraintName(type)),
         NoticeLevel::Information);
  }
}

void SketchOp::noteScaled(const QJsonObject& answer) {
  const QJsonValue factor = answer.value(QStringLiteral("scaled"));
  if (!factor.isDouble()) {
    return;
  }
  const QString times = QString::number(factor.toDouble(), 'g', 6);
  qDebug().noquote() << QStringLiteral("Scaled the sketch by %1 to its first dimension").arg(times);
  tell(QObject::tr("The sketch was scaled by %1 to its first dimension").arg(times), NoticeLevel::Information);
}

std::optional<V2> SketchOp::dimensionAnchor(const SketchModel& model, const QJsonObject& command) {
  const QJsonObject dimension = command.value(QStringLiteral("dimension")).toObject();
  V2 sum{0.0, 0.0};
  int count = 0;
  for (auto it = dimension.begin(); it != dimension.end(); ++it) {
    const QString id = it.value().toString();
    if (it.key() == QStringLiteral("type") || id.isEmpty() || model.isAxisOrOrigin(id)) {
      continue;
    }
    if (const std::optional<V2> at = model.anchorAt(id)) {
      sum = sum + *at;
      ++count;
    }
  }
  if (count == 0) {
    return std::nullopt;
  }
  return sum / static_cast<double>(count);
}

void SketchOp::followScale(const V2& anchor, double factor) {
  if (!(std::isfinite(factor) && factor > 0.0)) {
    return;
  }
  // The scale is about the sketch origin (the model's first-dimension
  // rule), and the new dimension holds after it: the anchor went to
  // `factor` times where it was. The frame stays.
  const SketchModel& sketch = m_c.model();
  const gp_Pnt before = sketch.place(anchor);
  const gp_Pnt after = sketch.place(anchor * factor);
  SketchView& view = m_c.viewer();
  // The camera at rest, so that the place before and after are of one view.
  view.settleCamera();
  const QPointF shown = view.toWidgetF(before);
  const gp_Vec move(before, after);
  view.shiftView(move);
  m_viewShift += move;
  const QPointF now = view.toWidgetF(after);
  qDebug().noquote() << QStringLiteral("Sketch view moved with the scaled sketch by %1 mm: the dimensioned "
                                       "geometry at %2,%3 px stays at %4,%5 px")
                            .arg(move.Magnitude(), 0, 'f', 3)
                            .arg(shown.x(), 0, 'f', 1)
                            .arg(shown.y(), 0, 'f', 1)
                            .arg(now.x(), 0, 'f', 1)
                            .arg(now.y(), 0, 'f', 1);
}

QJsonValue SketchOp::pointInput(const Snap& snap) {
  // Add constraints while drawing off (mitcad#4341): the origin is not the
  // sketch's fixed point but a free one at (0, 0), so that what starts
  // there can be dragged; a free point the sketch has there already is
  // shared, as any other point, so that chains through the origin stay
  // joined.
  if (!m_drawingConstraints &&
      (snap.kind == Snap::Kind::Origin ||
       (snap.sharesPoint() && !snap.point.isEmpty() && snap.point == model().originPoint()))) {
    const SketchModel& sketch = model();
    for (const PointData& p : sketch.points) {
      if (!p.fixed && !p.reference && p.axis.isEmpty() && dist(p.at, V2{0.0, 0.0}) < 1e-9 &&
          !sketch.convertible(p.id)) {
        return p.id;
      }
    }
    return xy(V2{0.0, 0.0});
  }
  // A projected point is not shared (mitcad#3182): the new curve's own
  // point there, which constrain() holds on it.
  if (snap.sharesPoint()) {
    return snap.point;
  }
  if (snap.kind == Snap::Kind::Origin) {
    const QString origin = model().originPoint();
    if (!origin.isEmpty()) {
      return origin;
    }
    // The origin is a fixed point of the sketch, made when something
    // first snaps there.
    QJsonObject cmd = command(QStringLiteral("sketch.add_point"));
    cmd.insert(QStringLiteral("at"), QJsonArray{0.0, 0.0});
    cmd.insert(QStringLiteral("fixed"), true);
    QJsonObject result;
    if (run(cmd, &result)) {
      const QJsonArray made = result.value(QStringLiteral("entities")).toArray();
      if (!made.isEmpty()) {
        return made.first().toString();
      }
    }
  }
  return xy(snap.at);
}

void SketchOp::constrain(QString point, const Snap& snap) {
  // Add constraints while drawing off (mitcad#4341): the point stays where
  // it snapped, held by nothing; a body item is not projected either (the
  // projection was only there to hold the point).
  if (!m_drawingConstraints) {
    if (snap.onGeometry() || snap.aligned()) {
      logDrawingConstraintSkipped(point, snap.describe());
    }
    return;
  }
  // `point` is a copy of its own: projectBody below reloads the sketch.
  const auto coincident = [&](const QString& entity) {
    if (entity.isEmpty() || entity == point) {
      return;
    }
    addConstraint({{QStringLiteral("type"), QStringLiteral("coincident")},
                   {QStringLiteral("point"), point},
                   {QStringLiteral("entity"), entity}});
  };
  // On a line's extension (mitcad#2035): the same coincident, which holds
  // the point on the line beyond its end, logged for UI tests.
  const auto onExtension = [&](const QString& entity) {
    if (entity.isEmpty() || entity == point) {
      return;
    }
    QJsonObject cmd = command(QStringLiteral("sketch.add_constraint"));
    cmd.insert(QStringLiteral("constraint"), QJsonObject{{QStringLiteral("type"), QStringLiteral("coincident")},
                                                         {QStringLiteral("point"), point},
                                                         {QStringLiteral("entity"), entity}});
    if (attempt(cmd)) {
      qDebug().noquote() << QStringLiteral("Coincident %1 on the extension of %2").arg(point, entity);
    }
  };
  // On a control polygon segment or at its middle (mitcad#6573, GitHub
  // mitcad/Mitcad#1920), logged for UI tests.
  const auto onSegment = [&] {
    const auto hold = segmentHold(point, snap);
    if (!hold) {
      return;
    }
    QJsonObject cmd = command(QStringLiteral("sketch.add_constraint"));
    cmd.insert(QStringLiteral("constraint"), *hold);
    if (attempt(cmd)) {
      qDebug().noquote() << QStringLiteral("Held %1 on a control polygon segment: %2 on %3")
                                .arg(point, hold->value(QStringLiteral("type")).toString(), snap.curve);
    }
  };
  switch (snap.kind) {
  case Snap::Kind::Point:
  case Snap::Kind::Center:
    if (snap.projected && !snap.point.isEmpty() && snap.point != point) {
      // A curve's own point on a projected point (mitcad#3182), logged for
      // UI tests.
      QJsonObject cmd = command(QStringLiteral("sketch.add_constraint"));
      cmd.insert(QStringLiteral("constraint"), QJsonObject{{QStringLiteral("type"), QStringLiteral("coincident")},
                                                           {QStringLiteral("point"), point},
                                                           {QStringLiteral("entity"), snap.point}});
      if (attempt(cmd)) {
        qDebug().noquote() << QStringLiteral("Held %1 coincident with %2, the projected point").arg(point, snap.point);
      }
      break;
    }
    coincident(snap.point);
    break;
  case Snap::Kind::Origin: {
    const QJsonValue origin = pointInput(snap);
    coincident(origin.toString());
    break;
  }
  case Snap::Kind::Midpoint:
    if (snap.segment) {
      onSegment();
      break;
    }
    addConstraint({{QStringLiteral("type"), QStringLiteral("midpoint")},
                   {QStringLiteral("point"), point},
                   {QStringLiteral("curve"), snap.curve}});
    break;
  case Snap::Kind::OnCurve:
    if (!snap.axis.isEmpty()) {
      // Onto the x or y axis (mitcad#948): on the axis's line, made in this
      // step when the sketch lacks it.
      const auto hold = axisHold(point, snap, [this](const QString& pick) { return axisInput(pick); });
      if (hold) {
        QJsonObject cmd = command(QStringLiteral("sketch.add_constraint"));
        cmd.insert(QStringLiteral("constraint"), *hold);
        if (attempt(cmd)) {
          // For UI tests: the constraint that holds the point.
          qDebug().noquote() << QStringLiteral("Coincident %1 on the sketch %2 axis %3")
                                    .arg(point, snap.axis, hold->value(QStringLiteral("entity")).toString());
        }
      }
      break;
    }
    if (snap.extended) {
      onExtension(snap.curve);
      break;
    }
    if (snap.segment) {
      onSegment();
      break;
    }
    coincident(snap.curve);
    break;
  case Snap::Kind::Quadrant: {
    // At a circle's, arc's or ellipse's quadrant (mitcad#1024): on the
    // curve, and level or plumb with its centre as the snap said.
    for (const QJsonObject& held : quadrantHold(model(), point, snap)) {
      addAuto(held, QStringLiteral("quadrant"));
    }
    break;
  }
  case Snap::Kind::Intersection:
    if (snap.extended) {
      onExtension(snap.curve);
    } else {
      coincident(snap.curve);
    }
    if (snap.extended2) {
      onExtension(snap.curve2);
    } else {
      coincident(snap.curve2);
    }
    break;
  case Snap::Kind::BodyVertex:
  case Snap::Kind::BodyMidpoint:
  case Snap::Kind::BodyOnEdge: {
    // On the projected vertex, at the middle of the projected edge or on
    // it (mitcad#258, mitcad#1967): the projection follows the body.
    const ProjectedItem projected = projectBody(snap.bodyItem);
    const bool middle = snap.kind == Snap::Kind::BodyMidpoint;
    const QString entity = snap.kind == Snap::Kind::BodyVertex ? projected.point : projected.curve;
    if (entity.isEmpty() || entity == point) {
      break;
    }
    QJsonObject constraint{{QStringLiteral("point"), point}};
    constraint.insert(QStringLiteral("type"), middle ? QStringLiteral("midpoint") : QStringLiteral("coincident"));
    constraint.insert(middle ? QStringLiteral("curve") : QStringLiteral("entity"), entity);
    QJsonObject cmd = command(QStringLiteral("sketch.add_constraint"));
    cmd.insert(QStringLiteral("constraint"), constraint);
    if (attempt(cmd)) {
      // For UI tests: what holds the point on the body.
      QString what = QStringLiteral("on %1, the projected edge");
      if (snap.kind == Snap::Kind::BodyVertex) {
        what = QStringLiteral("coincident with %1, the projected corner");
      } else if (middle) {
        what = QStringLiteral("at the midpoint of %1, the projected edge");
      }
      qDebug().noquote() << QStringLiteral("Held %1 %2 %3").arg(point, what.arg(entity), snap.bodyItem.source);
    }
    break;
  }
  case Snap::Kind::BodyEdgeCenter:
  case Snap::Kind::BodySection:
  case Snap::Kind::BodySectionVertex:
  case Snap::Kind::BodySectionCenter: {
    // At the centre of a projected circular edge, or on, at an end of or at
    // the centre of the curve of a face's section (mitcad#2324): the edge
    // or the face's section projected (linked), and the point coincident
    // with the projected curve or its point.
    const ProjectedItem projected = projectBody(snap.bodyItem);
    const CurveData* curve = model().curve(projected.curve);
    if (curve == nullptr) {
      break;
    }
    QString entity = curve->id;
    QString what = QStringLiteral("on %1, the section curve of");
    if (snap.kind == Snap::Kind::BodyEdgeCenter || snap.kind == Snap::Kind::BodySectionCenter) {
      entity = curve->center;
      what = snap.kind == Snap::Kind::BodyEdgeCenter ? QStringLiteral("coincident with %1, the projected center of")
                                                     : QStringLiteral("coincident with %1, the section center of");
    } else if (snap.kind == Snap::Kind::BodySectionVertex) {
      // The projected curve's end where the snap went.
      entity.clear();
      double nearest = std::numeric_limits<double>::max();
      for (const QString& end : {curve->start, curve->end}) {
        const auto at = model().pointAt(end);
        if (at && dist(*at, snap.at) < nearest) {
          nearest = dist(*at, snap.at);
          entity = end;
        }
      }
      what = QStringLiteral("coincident with %1, the section curve's end of");
    }
    if (entity.isEmpty() || entity == point) {
      break;
    }
    QJsonObject cmd = command(QStringLiteral("sketch.add_constraint"));
    cmd.insert(QStringLiteral("constraint"), QJsonObject{{QStringLiteral("type"), QStringLiteral("coincident")},
                                                         {QStringLiteral("point"), point},
                                                         {QStringLiteral("entity"), entity}});
    if (attempt(cmd)) {
      // For UI tests: what holds the point where the plane cuts the body.
      qDebug().noquote() << QStringLiteral("Held %1 %2 %3").arg(point, what.arg(entity), snap.bodyItem.source);
    }
    break;
  }
  default:
    break;
  }
  // Level or plumb with an acquired point (mitcad#4282): Horizontal or
  // Vertical between the two points, only when safe, as the other
  // automatic constraints; the origin made now when the sketch lacks it.
  const auto align = [&](const QString& with, const QString& type) {
    if (with.isEmpty() || point.isEmpty() || with == trackPick()) {
      return; // a track point at no point of the sketch holds nothing (mitcad#8194)
    }
    const QString other = axisInput(with);
    if (other.isEmpty() || other == point) {
      return;
    }
    QString made;
    if (addAuto(QJsonObject{{QStringLiteral("type"), type},
                            {QStringLiteral("a"), point},
                            {QStringLiteral("b"), other}},
                QStringLiteral("alignment"), &made) &&
        !made.isEmpty()) {
      m_aligned << made;
    }
  };
  align(snap.level, QStringLiteral("horizontal_points"));
  align(snap.plumb, QStringLiteral("vertical_points"));
}

void SketchOp::addConstraint(const QJsonObject& constraint) {
  QJsonObject cmd = command(QStringLiteral("sketch.add_constraint"));
  cmd.insert(QStringLiteral("constraint"), constraint);
  attempt(cmd);
}

bool SketchOp::addAuto(const QJsonObject& constraint, const QString& why, QString* made) {
  const QString text = constraintText(constraint);
  if (m_autoTried.contains(text)) {
    return false;
  }
  m_autoTried.insert(text);
  if (!m_drawingConstraints) {
    // Add constraints while drawing off (mitcad#4341): for UI tests.
    const QString source = why.isEmpty() ? QString() : QStringLiteral(" (%1)").arg(why);
    qDebug().noquote() << QStringLiteral("Auto constraint skipped: %1%2: add constraints while drawing is off")
                              .arg(text, source);
    return false;
  }
  QJsonObject cmd = command(QStringLiteral("sketch.add_constraint"));
  cmd.insert(QStringLiteral("constraint"), constraint);
  cmd.insert(QStringLiteral("auto"), true);
  const QString kept = m_error;
  const bool keptConflicted = m_conflicted;
  // Skipped without a hint: nothing of it painted either (mitcad#1566).
  const QStringList shownConflict = m_c.conflictItems(QStringLiteral("action"));
  QJsonObject answer;
  const bool done = run(cmd, &answer);
  if (done && made != nullptr) {
    const QJsonArray ids = answer.value(QStringLiteral("constraints")).toArray();
    *made = ids.isEmpty() ? QString() : ids.first().toString();
  }
  m_conflicted = keptConflicted;
  m_c.setConflict(QStringLiteral("action"), shownConflict);
  const QString source = why.isEmpty() ? QString() : QStringLiteral(" (%1)").arg(why);
  if (done) {
    // For UI tests.
    qDebug().noquote() << QStringLiteral("Constraint added automatically: %1%2").arg(text, source);
  } else {
    // Not a hint: the drawing goes on as drawn; the model's reason for
    // the log (redundant, conflict, moves p3 by …).
    qDebug().noquote() << QStringLiteral("Auto constraint skipped: %1%2: %3")
                              .arg(text, source, logname::text(autoConstraintReason(m_error)));
  }
  m_error = kept;
  return done;
}

void SketchOp::addTangents(const QString& curve) {
  if (!m_c.objectSnapRuns(QStringLiteral("tangent"))) {
    return; // unchecked in the Object snap menu (mitcad#8194)
  }
  for (const QJsonObject& tangent : tangentCandidates(model(), curve)) {
    addAuto(tangent);
  }
}

void SketchOp::addDimension(const QJsonObject& dimension, const QString& value) {
  QJsonObject cmd = command(QStringLiteral("sketch.add_dimension"));
  cmd.insert(QStringLiteral("dimension"), dimension);
  cmd.insert(QStringLiteral("value"), value);
  attempt(cmd);
}

ProjectedItem SketchOp::projectBody(const BodyItem& item) {
  const QString key = QStringList{item.source, item.body, item.linked ? item.occurrence : QStringLiteral("-")}.join(
      QLatin1Char('|'));
  // A face's section (mitcad#2324) is not kept by its source: each of its
  // curves is an item of its own, found in the section made before
  // (existingProjection) by where it is.
  if (const auto done = m_projected.constFind(key); !item.section && done != m_projected.cend()) {
    return done.value();
  }
  ProjectedItem out;
  if (const auto existing = existingProjection(model(), item)) {
    out = *existing;
    qDebug().noquote() << QStringLiteral("Reused the projection of %1 of %2: %3")
                              .arg(item.describe(), item.body, out.point.isEmpty() ? out.curve : out.point);
  } else {
    // Linked, as Project makes it by default; Project's own command.
    QJsonObject cmd = command(QStringLiteral("sketch.project"));
    cmd.insert(QStringLiteral("source"), item.source);
    cmd.insert(QStringLiteral("body"), item.body);
    cmd.insert(QStringLiteral("linked"), true);
    if (item.linked) {
      cmd.insert(QStringLiteral("occurrence"), item.occurrence);
      // Moved by a feature after the sketch (a joint made later): where it
      // is shown, without the link, which the answer's notes say
      // (mitcad#6140).
      cmd.insert(QStringLiteral("unlink_if_moved"), true);
    }
    // Where the plane cuts the face (mitcad#2324): the face's section, as
    // Intersect makes it of that face.
    if (item.section) {
      cmd.insert(QStringLiteral("section"), true);
    }
    // Project body references as construction (mitcad#5897): the new
    // curves are guides that bound no profile, still linked and held as
    // before. Points stay points (the model gives them no flag), so a
    // vertex's projection is asked for as it always was. Project's own
    // Geometry Type is not read here: it is for its own picks.
    const bool construction = m_bodyConstruction && !item.isPoint();
    if (construction) {
      cmd.insert(QStringLiteral("construction"), true);
    }
    // The action's undo step is named after what it makes, not after the
    // projection that comes first.
    const bool first = m_label.isEmpty();
    QJsonObject result;
    if (!run(cmd, &result)) {
      return out;
    }
    if (first) {
      m_label.clear();
    }
    const SketchModel& after = model();
    // A vertex, or an edge seen end on out of the plane, projects to a
    // point (mitcad#866).
    const QJsonArray made = result.value(QStringLiteral("entities")).toArray();
    for (const QJsonValue& value : made) {
      const QString id = value.toString();
      if (item.isPoint() && out.point.isEmpty() && after.point(id) != nullptr) {
        out.point = id;
      } else if (!item.isPoint() && out.curve.isEmpty() && after.curve(id) != nullptr) {
        out.curve = id;
      }
    }
    // A face's section may have more curves than the one snapped to: the
    // one where it is, else the one of them nearest its middle.
    if (item.section) {
      if (const auto found = existingProjection(after, item)) {
        out = *found;
      } else {
        const V2 middle = item.curve.at((item.curve.t0() + item.curve.t1()) / 2.0);
        double nearest = std::numeric_limits<double>::max();
        for (const QJsonValue& value : made) {
          const CurveData* c = after.curve(value.toString());
          if (c != nullptr && c->curve.distanceTo(middle) < nearest) {
            nearest = c->curve.distanceTo(middle);
            out.curve = c->id;
          }
        }
      }
    }
    // Joined to the same curve or point projected before from another
    // source (an edge below one projected already): that one.
    if (out.empty()) {
      if (const auto joined = projectedLike(after, item)) {
        out = *joined;
      }
    }
    // Joined to one without a link (mitcad#6140: the same edge projected
    // before): no projection lists it, the answer names it.
    if (out.empty()) {
      for (const QJsonValue& value : result.value(QStringLiteral("reused")).toArray()) {
        const QString id = value.toString();
        if (item.isPoint() && out.point.isEmpty() && after.point(id) != nullptr) {
          out.point = id;
        } else if (!item.isPoint() && out.curve.isEmpty() && after.curve(id) != nullptr) {
          out.curve = id;
        }
      }
    }
    // Said with the action's other notices, each once.
    for (const QString& note :
         shownTexts(result, QStringLiteral("notes"), QStringLiteral("note_messages"))) {
      const QString shown = mitcad::modelMessage(note);
      if (!m_notices.contains(shown)) {
        tell(shown, NoticeLevel::Information);
        qDebug().noquote() << QStringLiteral("Projection note: %1").arg(note); // for UI tests
      }
    }
    qDebug().noquote() << QStringLiteral("Projected %1 of %2: %3%4")
                              .arg(item.describe(), item.body, out.point.isEmpty() ? out.curve : out.point,
                                   construction ? QStringLiteral(" as construction geometry") : QString());
  }
  if (!out.empty() && !item.section) {
    m_projected.insert(key, out);
  }
  return out;
}

QString SketchOp::bodyInput(const BodyItem& item, const QString& part) {
  const ProjectedItem projected = projectBody(item);
  if (projected.empty()) {
    return QString();
  }
  if (part.isEmpty()) {
    return item.isPoint() ? projected.point : projected.curve;
  }
  const SketchModel& now = model();
  const CurveData* curve = now.curve(projected.curve);
  if (curve == nullptr) {
    return QString();
  }
  if (part == QStringLiteral("center")) {
    return curve->center;
  }
  // The projected curve's end where the edge's is.
  const V2 want = part == QStringLiteral("start") ? item.curve.startPoint() : item.curve.endPoint();
  QString entity;
  double nearest = std::numeric_limits<double>::max();
  for (const QString& end : {curve->start, curve->end}) {
    const auto at = now.pointAt(end);
    if (at && dist(*at, want) < nearest) {
      nearest = dist(*at, want);
      entity = end;
    }
  }
  return entity;
}

bool SketchOp::bodyInputs(QStringList& picks) {
  // The items as they are now: projecting reads the sketch again.
  std::vector<std::tuple<int, BodyItem, QString>> refs; // index, item, part
  for (int i = 0; i < static_cast<int>(picks.size()); ++i) {
    QString part;
    if (const BodyItem* item = m_c.bodyGeometryShown().item(picks[i], &part)) {
      refs.emplace_back(i, *item, part);
    }
  }
  for (const auto& [index, item, part] : refs) {
    const QString entity = bodyInput(item, part);
    if (entity.isEmpty()) {
      return false;
    }
    picks[index] = entity;
  }
  return true;
}

QString SketchOp::axisInput(const QString& pick) {
  const QString name = axisPickName(pick);
  if (name.isEmpty()) {
    return pick;
  }
  // Made by an earlier pick of the same action, or there already.
  const SketchModel& now = model();
  const QString existing = name == QStringLiteral("origin") ? now.originPoint() : now.axisLine(name);
  if (!existing.isEmpty()) {
    return existing;
  }
  QJsonObject cmd = command(QStringLiteral("sketch.axis"));
  cmd.insert(QStringLiteral("axis"), name);
  // The action's undo step is named after what it makes, as with a
  // projection made first.
  const bool first = m_label.isEmpty();
  QJsonObject result;
  if (!run(cmd, &result)) {
    return QString();
  }
  if (first) {
    m_label.clear();
  }
  const QString made = result.value(QStringLiteral("entity")).toString();
  // For UI tests: the axis or origin a pick made.
  qDebug().noquote() << QStringLiteral("Made the sketch %1 for a pick: %2")
                            .arg(name == QStringLiteral("origin") ? name : name + QStringLiteral(" axis"), made);
  return made;
}

bool SketchOp::axisInputs(QStringList& picks) {
  for (QString& pick : picks) {
    const QString made = axisInput(pick);
    if (made.isEmpty()) {
      return false;
    }
    pick = made;
  }
  return true;
}

const SketchModel& SketchOp::model() {
  if (m_stale) {
    m_c.reload();
    m_stale = false;
  }
  return m_c.model();
}

void SketchOp::continueLast() {
  if (m_busy || m_depth <= 0) {
    return;
  }
  m_label = m_c.undoLabel();
  --m_depth;
  m_stale = true;
}

bool SketchOp::commit() {
  m_finished = true;
  if (m_busy) {
    return false; // nothing ran (mitcad#2500)
  }
  int depth = m_depth;
  try {
    depth = m_c.undoDepth();
  } catch (const ModelBusy&) {
    // Not after this action's own commands, which ended their jobs.
    qWarning().noquote() << QStringLiteral("Sketch action not merged: %1").arg(errorText(ModelBusy()));
    return false;
  }
  if (depth > m_depth + 1 || (m_relabel && depth > m_depth)) {
    try {
      m_c.runModel({{QStringLiteral("cmd"), QStringLiteral("merge_undo")},
                    {QStringLiteral("depth"), m_depth},
                    {QStringLiteral("label"), m_label}});
    } catch (const std::exception& e) {
      qWarning().noquote() << "Could not merge the undo steps:" << logname::text(errorText(e));
    }
  }
  m_c.host().refreshScene();
  if (!m_notices.isEmpty()) {
    m_c.notice(m_notices.join(QStringLiteral("; ")), m_noticeLevel);
  }
  // The Horizontal and Vertical a click added level or plumb with an
  // acquired point (mitcad#4282): highlighted for a moment, so that an
  // alignment made by the snap is seen.
  if (depth > m_depth && !m_aligned.isEmpty()) {
    m_c.flashConstraints(m_aligned);
  }
  // A point a click placed counts as taken (mitcad#5755).
  if (depth > m_depth) {
    m_c.noteActionCommitted();
  }
  return depth > m_depth;
}

void SketchOp::takeBackTo(int depth) {
  try {
    const UndoSteps steps(
        depth,
        [this](const QJsonObject& command) {
          m_c.runModel(command); // throws the model's refusal
          return true;
        },
        [this] { return m_c.undoDepth(); });
    steps.rollBack();
  } catch (const std::exception& e) {
    // A refused undo, or the depth unreadable (ModelBusy): what is left
    // stays in the history, to be undone by hand.
    qWarning().noquote() << QStringLiteral("Sketch action not taken back: %1").arg(logname::text(errorText(e)));
  }
}

void SketchOp::rollback() {
  m_finished = true;
  if (m_busy) {
    return; // nothing ran (mitcad#2500)
  }
  takeBackTo(m_depth);
  // The view goes back with the scale it followed (mitcad#1948).
  if (m_viewShift.Magnitude() > 0.0) {
    m_c.viewer().shiftView(m_viewShift.Reversed());
    m_viewShift = gp_Vec(0.0, 0.0, 0.0);
  }
  m_c.host().refreshScene();
}

int SketchOp::mark() {
  if (m_busy) {
    return m_depth; // nothing ran (mitcad#2500)
  }
  try {
    return m_c.undoDepth();
  } catch (const std::exception& e) {
    qWarning().noquote() << QStringLiteral("Sketch action depth unreadable: %1").arg(logname::text(errorText(e)));
    return -1;
  }
}

void SketchOp::rollbackTo(int mark) {
  // Never before the action's own start, nor to a depth that was unread.
  if (m_busy || mark < m_depth) {
    return;
  }
  takeBackTo(mark);
  // Back at the start: the next command names the step, as the first.
  if (mark == m_depth && !m_relabel) {
    m_label.clear();
  }
  m_stale = true;
}

// ---------------------------------------------------------------------------
// SketchController

SketchController::SketchController(SketchHost& host, SketchView& viewer, CommandRegistry& registry, QObject* parent)
    : QObject(parent), m_registry(registry), m_host(host), m_viewer(viewer), m_viewWidget(&viewer.viewWidget()),
      m_viewerLife(viewer.lifeToken()) {
  m_overlay = new SketchOverlay(*this, viewer);
  // Preferences › Sketch › Dimension text (mitcad#5804; the palette's row
  // before): as saved, and followed at once when it changes.
  m_dimensionText = static_cast<DimensionText>(dimensionText());
  // Show points as this session has it, else Preferences › Sketch › Show
  // sketch points (mitcad#3625, off by default).
  m_showPoints = sessionShowPoints();
  // Show axes as the palette last saved it, on when nothing is saved
  // (mitcad#4352, mitcad#4630).
  m_showAxes = showSketchAxes();
  // Show dimensions and Show constraints as last saved, on when nothing is
  // saved (mitcad#5365).
  m_showDimensions = showSketchDimensions();
  m_showConstraints = showSketchConstraints();
  // Snap to point alignment (mitcad#4282): on until the user turns it off
  // (mitcad#8066); an import or the settings sync reaches open windows too.
  m_pointAlignment = snapToPointAlignment();
  connect(&SketchPreferenceNotifier::instance(), &SketchPreferenceNotifier::pointAlignmentChanged, this,
          &SketchController::followPointAlignment);
  // Off, every shown sketch's points are drawn without markers, finished
  // sketches and 3D sketches too (mitcad#1764, mitcad#3625).
  viewer.setSketchPointsHidden(!m_showPoints);
  // The preference changed (or imported): every window takes it as its
  // Show points (mitcad#3625).
  connect(&SketchPreferenceNotifier::instance(), &SketchPreferenceNotifier::sketchPointsChanged, this,
          &SketchController::applyShowPoints);
  // Show center points (mitcad#4705, on by default): with Show points off,
  // whether every shown sketch's centres keep their markers; a change
  // reaches every window's view and overlay at once.
  viewer.setSketchCentresShown(showCenterPoints());
  connect(&SketchPreferenceNotifier::instance(), &SketchPreferenceNotifier::centerPointsChanged, this,
          [this](bool on) {
            m_viewer.setSketchCentresShown(on);
            m_overlay->update();
            // The centre's marker over a selected curve's highlight follows.
            m_overlay->logHighlights();
          });
  // Dark value fields on a dark view (mitcad#5162): open fields follow the
  // preference, the view's background and the theme.
  connect(&SketchPreferenceNotifier::instance(), &SketchPreferenceNotifier::darkValueFieldsChanged, this,
          [this] { restyleFields(); });
  // Dimension text changed in Preferences, or imported (mitcad#5804).
  connect(&SketchPreferenceNotifier::instance(), &SketchPreferenceNotifier::dimensionTextChanged, this,
          [this] { followDimensionText(); });
  connect(&viewer.viewSignals(), &SketchViewSignals::backgroundToneChanged, this, [this] { restyleFields(); });
  connect(&viewer.viewSignals(), &SketchViewSignals::themeChanged, this, [this] { restyleFields(); });
  liveControllers().push_back(this);
  viewer.viewWidget().installEventFilter(this);
  // After the frame, which may have moved the camera. The overlay follows
  // the camera in the frame itself (the view draws it, mitcad#2296); the
  // places the UI tests read are logged once the camera rests: not at each
  // frame of a navigation, but when it ends (navigationFinished), and after
  // any other frame that changed what they are worked out from
  // (viewLogInputs, mitcad#2997): not after each frame of a tool's preview,
  // which laid out every dimension and constraint symbol once more at each
  // pointer move.
  connect(
      &viewer.viewSignals(), &SketchViewSignals::viewChanged, m_overlay,
      [this] {
        if (!isActive()) {
          return;
        }
        placeFields();
        keepEditorClear();
        if (!m_viewer.isNavigating() && viewLogInputs() != m_viewLogFor) {
          logView();
        }
      },
      Qt::QueuedConnection);
  connect(
      &viewer.viewSignals(), &SketchViewSignals::navigationFinished, m_overlay,
      [this] {
        if (isActive()) {
          logView();
        }
      },
      Qt::QueuedConnection);
  // The badge follows the cards over the view and the sketch's status, also
  // where the view never paints (Windows session 0, mitcad#1787; the paint
  // places it elsewhere). Queued, as an update() is: the room it gives the
  // view moves the navigation bar, which moves the cards again.
  for (const auto signal : {&SketchViewSignals::coveredChanged, &SketchViewSignals::overlayInsetsChanged}) {
    connect(
        &viewer.viewSignals(), signal, m_overlay,
        [this] {
          if (isActive()) {
            m_overlay->placeBadge();
            // The value fields and the open value editor keep off the cards
            // (mitcad#6950), and the UI tests' places follow.
            if (!m_fields.isEmpty()) {
              placeFields();
              logFieldPlaces();
              m_overlay->update();
            }
            keepEditorClear();
          }
        },
        Qt::QueuedConnection);
  }
  connect(
      this, &SketchController::changed, m_overlay,
      [this] {
        if (isActive()) {
          m_overlay->placeBadge();
        }
      },
      Qt::QueuedConnection);
  // Without a tool, the curve or point a click would select is drawn over
  // the view as the tools draw theirs: OCCT's highlight only recolours it,
  // in lines one pixel wide on macOS.
  connect(
      &viewer.viewSignals(), &SketchViewSignals::hovered, this,
      [this](const SelectionItem& item) {
        if (!isActive() || m_tool) {
          return;
        }
        const bool ours = item.owner == m_uid && (item.kind == SelectKind::SketchCurve ||
                                                  item.kind == SelectKind::SketchPoint);
        // An axis hovered for a command's input (axisPickEvent(),
        // mitcad#876), or an axis or the origin a click would select
        // (mitcad#899), stays while the view hovers nothing of the sketch.
        if (!ours && axisHovered()) {
          return;
        }
        setHover(ours ? item.name : QString());
      },
      Qt::QueuedConnection);
  // Shift widens what a click picks (mitcad#217): the dimension or
  // constraint under the pointer is highlighted as the click would take it.
  connect(&viewer.viewSignals(), &SketchViewSignals::shiftChanged, this, [this](bool held) {
    if (!isActive() || m_tool || m_paused) {
      return;
    }
    SketchOverlay::Hit hit = m_overlay->hitTest(m_cursor);
    if (hit.valid() && !m_host.sketchClickable(annotationItem(m_uid, hit), held)) {
      hit = SketchOverlay::Hit();
    }
    setHoverAnnotation(hit.id);
  });
  m_dragTimer.setSingleShot(true);
  connect(&m_dragTimer, &QTimer::timeout, this, &SketchController::applyDrag);
  TestSync::watch(&m_dragTimer);
  m_moveTimer.setSingleShot(true);
  connect(&m_moveTimer, &QTimer::timeout, this, &SketchController::giveHeldMove);
  TestSync::watch(&m_moveTimer);
  connect(&viewer.viewSignals(), &SketchViewSignals::framePresented, this, &SketchController::framePresented);
  // The pointer's place is logged once the pointer rests (mitcad#254).
  m_pointerTimer.setSingleShot(true);
  m_pointerTimer.setInterval(150);
  connect(&m_pointerTimer, &QTimer::timeout, this, &SketchController::logPointer);
  TestSync::watch(&m_pointerTimer);
  // A line a drawing tool's pointer rests on is acquired for its extension
  // (mitcad#2035). Not a timer the UI tests' sync waits for: only a test
  // that rests the pointer on a line waits for the acquisition's log line.
  m_dwellTimer.setSingleShot(true);
  bool dwellSet = false;
  const int dwell = qEnvironmentVariableIntValue("MITCAD_TEST_DWELL_MS", &dwellSet);
  m_dwellTimer.setInterval(dwellSet && dwell > 0 ? dwell : 400);
  connect(&m_dwellTimer, &QTimer::timeout, this, &SketchController::acquireAtDwell);
  // The alignment a click added, highlighted for 500 ms (mitcad#4282).
  m_flashTimer.setSingleShot(true);
  m_flashTimer.setInterval(500);
  connect(&m_flashTimer, &QTimer::timeout, this, [this] {
    if (m_flashed.isEmpty()) {
      return;
    }
    qDebug().noquote() << QStringLiteral("Sketch constraints no longer highlighted: %1")
                              .arg(m_flashed.join(QLatin1Char(' ')));
    m_flashed.clear();
    m_overlay->update();
  });
  // The constraints and dimensions of the curve or point the pointer rests
  // on (mitcad#3205). Not timers the UI tests' sync waits for: a test that
  // rests the pointer waits for the reveal's log line; MITCAD_TEST_REVEAL_MS
  // and MITCAD_TEST_REVEAL_LINGER_MS lengthen them for a test's slow steps.
  m_revealTimer.setSingleShot(true);
  bool revealSet = false;
  const int reveal = qEnvironmentVariableIntValue("MITCAD_TEST_REVEAL_MS", &revealSet);
  m_revealTimer.setInterval(revealSet && reveal > 0 ? reveal : kRevealDelayMs);
  connect(&m_revealTimer, &QTimer::timeout, this, &SketchController::revealAtRest);
  m_revealLinger.setSingleShot(true);
  bool lingerSet = false;
  const int linger = qEnvironmentVariableIntValue("MITCAD_TEST_REVEAL_LINGER_MS", &lingerSet);
  m_revealLinger.setInterval(lingerSet && linger > 0 ? linger : kRevealLingerMs);
  connect(&m_revealLinger, &QTimer::timeout, this, [this] {
    if (m_revealed.isEmpty() || revealHeld()) {
      return;
    }
    // A value of theirs edited, or a value's text dragged: still shown.
    if (m_editor || (m_dragging && !m_dragDimension.isEmpty())) {
      m_revealLinger.start();
      return;
    }
    clearReveal(QStringLiteral("the pointer left"));
  });
  // The step list's reveal (mitcad#3647): the same linger, so that the
  // pointer can go from the step to the symbol.
  m_stepRevealLinger.setSingleShot(true);
  m_stepRevealLinger.setInterval(m_revealLinger.interval());
  connect(&m_stepRevealLinger, &QTimer::timeout, this, &SketchController::endStepHover);
}

SketchController::~SketchController() {
  std::vector<SketchController*>& controllers = liveControllers();
  controllers.erase(std::remove(controllers.begin(), controllers.end(), this), controllers.end());
}

void SketchController::detachFromView() {
  // Called while the window's members and the view still live (its
  // destructor, mitcad#6331).
  m_viewer.viewWidget().removeEventFilter(this);
  disconnect(&m_viewer.viewSignals(), nullptr, this, nullptr);
}

void SketchController::enterDrawing(const QJsonObject& address, const QString& uid) {
  // The model takes the sketch.* commands and answers the sketch query's
  // form for the drawing sketch named so (mitcad#5837): set before enter(),
  // whose reload() reads it.
  m_drawingSketch = address;
  enter(uid);
}

QJsonObject SketchController::sketchQuery() const {
  if (isDrawingSketch()) {
    QJsonObject query = m_drawingSketch;
    query.insert(QStringLiteral("query"), QStringLiteral("drawing_sketch"));
    query.insert(QStringLiteral("form"), QStringLiteral("sketch"));
    return query;
  }
  return {{QStringLiteral("query"), QStringLiteral("sketch")}, {QStringLiteral("uid"), m_uid}};
}

QJsonObject SketchController::sketchCommand(const char* command) const {
  QJsonObject cmd{{QStringLiteral("cmd"), QString::fromLatin1(command)}};
  if (isDrawingSketch()) {
    cmd.insert(QStringLiteral("drawing_sketch"), m_drawingSketch);
  } else {
    cmd.insert(QStringLiteral("sketch"), m_uid);
  }
  return cmd;
}

SketchController& SketchController::commandTarget() {
  if (m_routeTo != nullptr && m_routeTo != this && m_routeTo->isActive()) {
    return *m_routeTo;
  }
  return *this;
}

void SketchController::enter(const QString& uid, std::optional<LoadedSketch> loaded) {
  m_uid = uid;
  m_loaded = std::move(loaded);
  m_clickPlaces.clear();
  m_acquired.clear();
  m_alignPoints.clear();
  m_snapChoices.clear(); // each edit starts with every object snap (mitcad#8194)
  m_flashed.clear();
  m_flashTimer.stop();
  m_dwellTimer.stop();
  m_surfaceAround.reset();
  m_surfaceHits.clear();
  m_status.clear();
  m_loggedProjections.clear();
  m_loggedView.clear();
  m_viewLogFor.clear(); // the first frame logs the places (mitcad#2997)
  m_loggedGlyphs.clear();
  m_loggedSpacings.clear();
  m_loggedPointer.clear();
  // Each sketch opens with Show profiles as Preferences › Sketch says
  // (mitcad#1670); the palette's checkbox changes it for this sketch only.
  // Set before reload(), whose `changed` refreshes the palette.
  m_showProfiles = showProfilesOnOpen();
  // Show › Open Ends as the palette last set it, off when nothing is saved
  // (mitcad#6296); Show › Unconstrained starts off for each edit
  // (mitcad#5804).
  m_showOpenEnds = showSketchOpenEnds();
  m_showUnconstrained = false;
  // Every sketch edit starts with every symbol and the projected geometry
  // drawn and no choices of the symbol filter (mitcad#3239).
  m_symbolFilter = SymbolFilter();
  m_loggedSymbols.clear();
  // Each edit starts with the bodies as usual (mitcad#3236).
  m_bodyLook = BodyLook::Usual;
  // Its points drawn as the palette's Show points says (mitcad#1705), as
  // they were before it opened (mitcad#1764: the view follows the setting).
  // What a body hides of it is drawn through it, dimmed (mitcad#1762).
  m_viewer.setSketchThrough(uid);
  reload();
  qDebug().noquote() << QStringLiteral("Sketch %1 opens with Show profiles %2")
                            .arg(m_model.name, m_showProfiles ? QStringLiteral("on") : QStringLiteral("off"));
  qDebug().noquote() << QStringLiteral("Sketch %1 opens with Show points %2")
                            .arg(m_model.name, m_showPoints ? QStringLiteral("on") : QStringLiteral("off"));
  qDebug().noquote() << QStringLiteral("Sketch %1 opens with Show axes %2")
                            .arg(m_model.name, m_showAxes ? QStringLiteral("on") : QStringLiteral("off"));
  qDebug().noquote() << QStringLiteral("Sketch %1 opens with Show dimensions %2")
                            .arg(m_model.name, m_showDimensions ? QStringLiteral("on") : QStringLiteral("off"));
  qDebug().noquote() << QStringLiteral("Sketch %1 opens with Show constraints %2")
                            .arg(m_model.name, m_showConstraints ? QStringLiteral("on") : QStringLiteral("off"));
  qDebug().noquote() << QStringLiteral("Sketch %1 opens with Show open ends %2")
                            .arg(m_model.name, m_showOpenEnds ? QStringLiteral("on") : QStringLiteral("off"));
  // Where the sketch lies in the design, which the overlay shows (mitcad#254).
  const gp_Pnt& origin = m_model.frame.origin;
  const V2 designOrigin = toSketch(m_model.frame, gp_Pnt(0.0, 0.0, 0.0));
  // With the log's fixed places, whatever the readouts show (mitcad#3401).
  const auto logged = [this](double mm) { return lengthText(mm, m_unitScale, kLogDecimals); };
  qDebug().noquote() << QStringLiteral("Sketch origin at %1, %2, %3 %4 in the design; the design origin at %5 in the sketch")
                            .arg(logged(origin.X()), logged(origin.Y()), logged(origin.Z()), m_unit,
                                 pointerTextAt(designOrigin, kLogDecimals));
  // What its dimensions show as it opens, for UI tests (horizontal and
  // vertical distances as their sizes, mitcad#5804).
  if (!m_model.dimensions.empty()) {
    logDimensionTexts();
  }
  // On a cylindrical or conical face (mitcad#1768): the face, for UI tests.
  if (m_model.surface) {
    qDebug().noquote() << QStringLiteral("Sketch %1 lies on its face in its developed coordinates (%2)")
                              .arg(m_model.name, m_model.surface->describe());
  }
  m_viewer.setSketchPlane(toAx3(m_model.frame));
  // The idle pointer is the sketch pen while the sketch is edited
  // (mitcad#3609); a tool's precision cross comes before it.
  m_viewer.setSketchEditing(true);
  m_overlay->show();
}

void SketchController::leave() {
  closePickList(QStringLiteral("sketch finished")); // mitcad#2957
  clearReveal(QStringLiteral("the sketch ended")); // mitcad#3205
  // The step list's reveal ends with the sketch (mitcad#3647).
  m_stepRevealLinger.stop();
  m_stepReveal = StepReveal();
  logStepReveal();
  m_pointerAnnotation.clear();
  m_pointerRow.clear();
  m_pointerRowMembers.clear();
  m_pointerOut = false;
  stopTool();
  // The view's usual pointer again once the sketch is finished or
  // cancelled (mitcad#3609), after the tool's cross gave way to the pen.
  m_viewer.setSketchEditing(false);
  closeEditor();
  // The sketch finished: its errors go with it (mitcad#1621).
  m_host.closeMessageSource(kSketchSource);
  m_notice.clear();
  m_pressed = false;
  m_dragging = false;
  m_dragTimer.stop();
  m_moveTimer.stop();
  m_heldMove.reset();
  stopWatchingFrames();
  m_textOverride.reset();
  m_pointerTimer.stop();
  m_pointerText.clear();
  m_movedPointer.clear();
  m_cursorValid = false;
  m_overlay->hide();
  // The bodies as usual again once the sketch is finished or cancelled
  // (mitcad#3236): the window shows them as it leaves sketch mode.
  if (m_bodyLook != BodyLook::Usual) {
    m_bodyLook = BodyLook::Usual;
    qDebug().noquote() << QStringLiteral("Sketch bodies: usual");
  }
  // Show › Open Ends stays as it was set for the next edit (mitcad#6296);
  // the model's open ends go with the model below.
  m_showUnconstrained = false; // mitcad#5804
  m_snapChoices.clear();       // mitcad#8194
  // Its points stay as Show points says wherever it is shown (mitcad#1764):
  // the view keeps the setting after the sketch is finished.
  m_viewer.setSketchThrough(QString());
  m_uid.clear();
  m_drawingSketch = QJsonObject();
  m_model = SketchModel();
  ++m_modelRevision;
  m_placement = gp_Trsf();
  m_surfaceAround.reset();
  m_surfaceHits.clear();
  m_body.clear();
  m_bodyKey.clear();
  m_geometryRevision.clear();
  m_geometryKey.clear();
  m_inPlaneItems.clear();
  m_inPlaneKey.clear();
  m_inPlaneText.clear();
  m_outOfPlaneItems.clear();
  m_outOfPlaneKey.clear();
  m_outOfPlaneReading.clear();
  m_bodyOutOfPlane = false;
  m_section.clear();
  m_sectionKey.clear();
  m_sectionReading.clear();
  m_bodyScreen.clear();
  m_bodyScreenRevision = -1;
  m_hover.clear();
  m_picked.clear();
  m_pickedLook = PickedLook::CommandInput;
  m_hoverAnnotation.clear();
  // No refusal's items painted in the next sketch (mitcad#1566).
  m_conflicts.clear();
  m_conflictHovered.clear();
  conflictChanged();
  // The symbol filter ends with the edit (mitcad#3239): projected geometry
  // it hid is drawn again.
  const bool projectedHidden = !m_symbolFilter.showsProjected();
  m_symbolFilter = SymbolFilter();
  m_loggedSymbols.clear();
  emit changed();
  if (projectedHidden) {
    emit projectedShownChanged();
  }
}

void SketchController::reload() {
  if (!isActive()) {
    return;
  }
  ScopedTiming timing("sketch reload"); // the sketch query read again (mitcad#670)
  // Its parts (mitcad#4966): where a dense drawing's reload goes.
  ScopedTiming readTiming("sketch reload read");
  try {
    // A drawing sketch's in the sketch query's form (mitcad#5845).
    const QJsonObject sketch = m_host.queryObject(sketchQuery());
    readTiming.finish();
    // The curvature comb's curves are read from it (mitcad#2520).
    m_combSketch = sketch;
    ScopedTiming loadTiming("sketch reload load");
    bool loaded = false;
    if (std::optional<LoadedSketch> ready = std::exchange(m_loaded, std::nullopt)) {
      // Loaded before sketch mode was entered (mitcad#6364).
      m_model = std::move(ready->model);
      loaded = ready->framed;
    } else {
      loaded = m_model.load(sketch);
    }
    // Another sketch from here on: what follows may ask what lies under the
    // pointer (clearReveal), which is not answered from the places kept for
    // the one before (SketchOverlay::laidOut, mitcad#6625). Counted once
    // more at the end, with the unit and the plane read too.
    ++m_modelRevision;
    loadTiming.setDetail(QStringLiteral("%1 points, %2 curves").arg(m_model.points.size()).arg(m_model.curves.size()));
    loadTiming.finish();
    if (loaded) {
      // A deleted source leaves no stale guide (mitcad#5755).
      releaseGoneAlignPoints();
      ScopedTiming placeTiming("sketch reload place");
      // The frame in the design, where the view shows the component
      // (mitcad#505); the sketch coordinates stay the same.
      const gp_Trsf placement = m_host.sketchPlacement(m_uid);
      m_model.frame.origin.Transform(placement);
      m_model.frame.x_axis.Transform(placement);
      m_model.frame.y_axis.Transform(placement);
      // A sketch on a curved face (mitcad#1768): its face where the view
      // shows it too; the pointer's rays go back to the model's coordinates.
      if (m_model.surface) {
        m_model.surface->transform(placement);
      } else {
        m_surfaceAround.reset();
      }
      m_placement = placement;
      // The hover's reveal (mitcad#3205) follows an edit of the sketch: the
      // curve or point gone ends it, a constraint or dimension added or
      // deleted joins or leaves it.
      if (!m_revealed.isEmpty()) {
        if (m_model.curve(m_revealed) == nullptr && m_model.point(m_revealed) == nullptr) {
          clearReveal(QStringLiteral("its curve or point is gone"));
        } else {
          m_revealedIds = relatedAnnotations(m_model, m_revealed);
        }
      }
      // The step list's reveal (mitcad#3647): a constraint deleted, undone
      // away or gone in a reload leaves it.
      keepStepReveal();
      // The plane the view looks at and the pointer meets: moved with the
      // sketch by Redefine Sketch Plane (onto a curved face's carrier plane
      // too, mitcad#1768).
      if (m_overlay != nullptr && m_overlay->isVisible()) {
        m_viewer.setSketchPlane(toAx3(m_model.frame));
        // No grid on a curved face (mitcad#1853), drawn again on a plane.
        m_viewer.setGridOnCurvedFace(m_model.surface.has_value());
      }
    }
    ScopedTiming documentTiming("sketch reload document");
    const QJsonObject document = m_host.queryObject({{QStringLiteral("query"), QStringLiteral("document")}});
    documentTiming.finish();
    const QJsonObject units = document.value(QStringLiteral("units")).toObject();
    // The same revision means the same definition (the body geometry read
    // for it holds).
    m_revision = QString::number(document.value(QStringLiteral("revision")).toDouble(), 'f', 0);
    m_unit = units.value(QStringLiteral("length")).toString(QStringLiteral("mm"));
    m_unitScale = unitScale(m_unit);
    // The unit's decimal places (mitcad#3401), the angles' places and the
    // trailing zeros of both (mitcad#3618): the readouts drawn next show
    // them.
    const SketchNumberStyles styles = SketchNumberStyles::fromUnits(units);
    m_lengthStyle = styles.length;
    m_angleStyle = styles.angle;
    m_lengthDisplay = lengthDisplayFromName(units.value(QStringLiteral("length_display")).toString());
  } catch (const std::exception&) {
    // The sketch was just taken back; the main window leaves sketch mode.
  }
  m_loaded.reset(); // only for the reload it was given to
  // A curve or point the pick list offers gone (an undo meanwhile): its
  // rows would pick nothing (mitcad#2957, mitcad#3182).
  ScopedTiming statusTiming("sketch reload status");
  if (std::any_of(m_pickListCurves.cbegin(), m_pickListCurves.cend(), [this](const QString& id) {
        return m_model.curve(id) == nullptr && m_model.point(id) == nullptr;
      })) {
    closePickList(QStringLiteral("curves changed"));
  }
  ++m_modelRevision;
  const QString status = describeStatus();
  if (status != m_status) {
    m_status = status;
    qDebug().noquote() << status;
  }
  // For UI tests: the linked projections, when their number changes
  // (projected by Project, a dimension or a point; mitcad#256).
  const QString projections =
      QStringLiteral("Sketch %1: %2 linked projection(s)").arg(m_model.name).arg(m_model.projections.size());
  if (isActive() && projections != m_loggedProjections) {
    m_loggedProjections = projections;
    qDebug().noquote() << projections;
  }
  statusTiming.finish();
  ScopedTiming spacingsTiming("sketch reload spacings");
  logSpacings();
  spacingsTiming.finish();
  // What is drawn inactive (mitcad#721), also where the view never paints
  // (Windows session 0).
  ScopedTiming inactiveTiming("sketch reload inactive");
  m_overlay->logInactive();
  // Those a command's preview made, and none after its OK (mitcad#6690).
  m_overlay->logPreviewedDimensions();
  // Its dimensions laid onto a curved face (mitcad#1853).
  m_overlay->logDimensionsOnFace();
  inactiveTiming.finish();
  // Where their symbols are now: a change of the geometry moves them
  // without a change of the view (mitcad#723).
  ScopedTiming glyphsTiming("sketch reload glyphs");
  logGlyphs();
  // Where a command's handle is after its preview moved the geometry
  // (mitcad#1563).
  logHandle();
  glyphsTiming.finish();
  // A sketch that does not solve paints its conflicts (mitcad#1566).
  ScopedTiming conflictTiming("sketch reload conflicts");
  conflictChanged();
  conflictTiming.finish();
  // The curvature comb follows the curves, also at a drag's steps
  // (mitcad#2520).
  ScopedTiming combTiming("sketch reload comb");
  updateCurvatureComb();
  updateConvertAction();
  combTiming.finish();
  m_overlay->update();
  // Show › Unconstrained's highlight follows the solve (mitcad#5804),
  // logged also where the view never paints.
  if (m_showUnconstrained) {
    m_overlay->logHighlights();
  }
  // What listens to the sketch (the step list, the palette, the main
  // window's panels).
  ScopedTiming changedTiming("sketch reload changed");
  emit changed();
}

void SketchController::setSpacingPreview(const QStringList& anchors) {
  if (anchors == m_spacingPreview) {
    return;
  }
  m_spacingPreview = anchors;
  if (!anchors.isEmpty()) {
    qDebug().noquote() << QStringLiteral("Equal spacing preview: %1").arg(anchors.join(QStringLiteral(", ")));
  }
  if (m_overlay != nullptr) {
    m_overlay->update();
  }
}

void SketchController::setStalePreview(const QJsonObject& answer) {
  const auto point = [](const QJsonValue& value) {
    const QJsonArray xy = value.toArray();
    return V2{xy.at(0).toDouble(), xy.at(1).toDouble()};
  };
  // `stale` of sketch.clean_up_stale_projections (core/model-api/src/reference/sketch-projections.md).
  const QJsonObject stale = answer.value(QStringLiteral("stale")).toObject();
  const QJsonObject shown = stale.value(QStringLiteral("preview")).toObject();
  StalePreview preview;
  QStringList removed;
  for (const QJsonValue& value : shown.value(QStringLiteral("removed")).toArray()) {
    const QJsonObject curve = value.toObject();
    preview.removed.push_back(curveFromJson(curve.value(QStringLiteral("type")).toString(),
                                            curve.value(QStringLiteral("geometry")).toObject()));
    removed << curve.value(QStringLiteral("curve")).toString();
  }
  for (const QJsonValue& value : stale.value(QStringLiteral("trimmed")).toArray()) {
    preview.trimmed << value.toString();
  }
  for (const QJsonValue& value : shown.value(QStringLiteral("cut")).toArray()) {
    const QJsonObject piece = value.toObject();
    preview.cut.emplace_back(point(piece.value(QStringLiteral("start"))), point(piece.value(QStringLiteral("end"))));
  }
  const bool was = !m_stalePreview.empty();
  const bool redraw = was || !preview.empty();
  m_stalePreview = std::move(preview);
  if (was && m_stalePreview.empty()) {
    qDebug().noquote() << QStringLiteral("Preview highlights: none");
  }
  if (!m_stalePreview.empty()) {
    // "Preview highlights: removed c8; trimmed c3, c5, c7", for UI tests.
    const QString none = QStringLiteral("none");
    qDebug().noquote() << QStringLiteral("Preview highlights: removed %1; trimmed %2")
                              .arg(removed.isEmpty() ? none : removed.join(QStringLiteral(", ")),
                                   m_stalePreview.trimmed.isEmpty()
                                       ? none
                                       : m_stalePreview.trimmed.join(QStringLiteral(", ")));
  }
  if (redraw && m_overlay != nullptr) {
    m_overlay->update();
  }
}

void SketchController::setPreviewOriginal(const std::optional<Curve2>& original, const QString& curve) {
  const bool was = m_previewOriginal.has_value();
  if (!was && !original) {
    return;
  }
  m_previewOriginal = original;
  // For UI tests (mitcad#5550).
  qDebug().noquote() << QStringLiteral("Preview original: %1")
                            .arg(original ? curve : QStringLiteral("none"));
  if (m_overlay != nullptr) {
    m_overlay->update();
  }
}

void SketchController::logSpacings() {
  // "Equal spacing k4 horizontal: p1, c2, c5 (spacing k6 = 12.00)" when a chain
  // changes, for UI tests: the order the model keeps.
  QHash<QString, QString> now;
  for (const ConstraintData& k : m_model.constraints) {
    if (k.type != QStringLiteral("equal_spacing")) {
      continue;
    }
    QString text = QStringLiteral("%1: %2").arg(k.json.value(QStringLiteral("mode")).toString(),
                                                 k.refs.join(QStringLiteral(", ")));
    const QString direction = k.json.value(QStringLiteral("direction")).toString();
    if (!direction.isEmpty()) {
      text += QStringLiteral(" along %1").arg(direction);
    }
    if (const DimensionData* d = m_model.spacingDimension(k.id)) {
      text += QStringLiteral(" (spacing %1 = %2)").arg(d->id, lengthText(d->measured, m_unitScale, kLogDecimals));
    }
    now.insert(k.id, text);
    if (m_loggedSpacings.value(k.id) != text) {
      qDebug().noquote() << QStringLiteral("Equal spacing %1 %2").arg(k.id, text);
    }
  }
  for (auto it = m_loggedSpacings.cbegin(); it != m_loggedSpacings.cend(); ++it) {
    if (!now.contains(it.key())) {
      qDebug().noquote() << QStringLiteral("Equal spacing %1 removed").arg(it.key());
    }
  }
  m_loggedSpacings = now;
}

QString SketchController::describeStatus() const {
  QString text = QStringLiteral("Sketch %1: %2 DOF").arg(m_model.name).arg(m_model.dof);
  if (m_model.fullyConstrained()) {
    text += QStringLiteral(", fully constrained");
  }
  if (!m_model.conflicts.empty()) {
    QStringList sets;
    for (const QStringList& set : m_model.conflicts) {
      sets << set.join(QLatin1Char('+'));
    }
    text += QStringLiteral(", conflicts %1").arg(sets.join(QStringLiteral(", ")));
  }
  return text;
}

void SketchController::lookAt() { m_viewer.lookAtSketch(); }

void SketchController::flipSketch() {
  if (!isActive() || isDrawingSketch() || m_paused || m_model.surface) {
    return;
  }
  if (!waitForModel(QStringLiteral("Flip Sketch"), [this] { flipSketch(); })) {
    return;
  }
  stopTool();
  bool flipped = false;
  try {
    flipped = m_host.queryObject({{QStringLiteral("query"), QStringLiteral("feature")}, {QStringLiteral("uid"), m_uid}})
                  .value(QStringLiteral("def"))
                  .toObject()
                  .value(QStringLiteral("placement"))
                  .toObject()
                  .value(QStringLiteral("flip"))
                  .toBool();
  } catch (const std::exception& e) {
    error(errorText(e));
    return;
  }
  SketchOp op(*this);
  // The flip alone: the plane, the origin and the placement's values left
  // out are kept as they are.
  QJsonObject cmd = op.command(QStringLiteral("sketch.redefine_plane"));
  cmd.insert(QStringLiteral("flip"), !flipped);
  if (!op.run(cmd)) {
    const QString reason = op.error();
    op.rollback();
    error(reason);
    return;
  }
  op.commit(); // reads the sketch again: the view's plane is the turned one
  if (!isActive()) {
    return;
  }
  // For UI tests: where the sketch lies now, in the design.
  const auto xyz = [](double x, double y, double z) {
    const auto number = [](double value) { return QString::number(std::abs(value) < 5e-7 ? 0.0 : value, 'g', 6); };
    return QStringLiteral("(%1, %2, %3)").arg(number(x), number(y), number(z));
  };
  const gp_Pnt& origin = m_model.frame.origin;
  const gp_Dir normal = m_model.frame.normal();
  qDebug().noquote() << QStringLiteral("Flip Sketch: %1 flipped %2; frame origin %3, normal %4")
                            .arg(m_model.name, flipped ? QStringLiteral("off") : QStringLiteral("on"),
                                 xyz(origin.X(), origin.Y(), origin.Z()), xyz(normal.X(), normal.Y(), normal.Z()));
  lookAt();
}

QString SketchController::viewLogInputs() const {
  // What logView's lines are worked out from: the camera (a frame with
  // another one counted by OcctViewer::cameraChanges), the view's place in
  // the window, its size and pixel ratio, the sketch (its revision), the
  // overlay shown or hidden since (hide() lets the next edit log its axes
  // and badge again), and the options that lay out the dimensions' values
  // and the symbols' rows: Show dimensions and Show constraints, Dimension
  // text, the unit, the symbol filter and a value dragged to a place of its
  // own (textOverride). A tool's preview and the pointer's place change
  // none of them.
  const QPoint window = m_viewer.viewWidget().mapTo(m_viewer.viewWidget().window(), QPoint(0, 0));
  QString override;
  if (m_textOverride) {
    override = QStringLiteral("%1 %2 %3")
                   .arg(m_textOverride->first)
                   .arg(m_textOverride->second.x, 0, 'g', 17)
                   .arg(m_textOverride->second.y, 0, 'g', 17);
  }
  return QStringLiteral("%1|%2,%3|%4x%5|%6|%7|%8|%9")
      .arg(m_viewer.cameraChanges())
      .arg(window.x())
      .arg(window.y())
      .arg(m_viewer.viewWidget().width())
      .arg(m_viewer.viewWidget().height())
      .arg(m_viewer.viewWidget().devicePixelRatioF(), 0, 'g', 6)
      .arg(m_modelRevision)
      .arg(m_overlay->showings())
      .arg(QStringLiteral("%1 %2 %3 %4 %5 %6 %7|%8")
               .arg(m_showDimensions ? 1 : 0)
               .arg(m_showConstraints ? 1 : 0)
               .arg(static_cast<int>(m_dimensionText))
               .arg(m_unitScale, 0, 'g', 17)
               .arg(m_symbolFilter.active() ? 1 : 0)
               .arg(m_symbolFilter.showsProjected() ? 1 : 0)
               .arg(m_symbolFilter.hiddenTypes().join(QLatin1Char(',')), override));
}

bool SketchController::viewPlacesPending() const {
  return isActive() && (m_viewer.isNavigating() || viewLogInputs() != m_viewLogFor);
}

void SketchController::logView() {
  // What these places are worked out for (mitcad#2997): the frames after
  // which it stays the same work out none (the viewChanged connection).
  m_viewLogFor = viewLogInputs();
  if (!uiPlacesLogged()) {
    m_overlay->placeBadge(); // the badge's room in the view, for every user
    return;
  }
  // MITCAD_LOG_TIMING: "Timing sketch view places: <ms>", one line each
  // time they are worked out.
  ScopedTiming timing("sketch view places");
  // Where sketch points are in the window, for UI tests that click at
  // sketch coordinates.
  QStringList places;
  // On a curved face (mitcad#1768) the places of 100 mm along the axes
  // are where the face would put them if it were the plane it touches at
  // the origin (from the places 1 mm along them): the tests' clicks near
  // the origin land where they mean.
  const QPointF zero = toScreen(V2{});
  const double reach = m_model.surface ? 1.0 : 100.0;
  for (const V2& p : {V2{0.0, 0.0}, V2{reach, 0.0}, V2{0.0, reach}}) {
    const QPointF at = m_model.surface ? zero + (toScreen(p) - zero) * (100.0 / reach) : toScreen(p);
    const QPoint window = m_viewer.viewWidget().mapTo(m_viewer.viewWidget().window(), QPoint(0, 0));
    places << QStringLiteral("%1,%2").arg(at.x() + window.x(), 0, 'f', 2).arg(at.y() + window.y(), 0, 'f', 2);
  }
  const QString line = QStringLiteral("Sketch view %1").arg(places.join(QLatin1Char(' ')));
  if (line != m_loggedView) {
    m_loggedView = line;
    qDebug().noquote() << line;
    // Where each dimension's text is (mitcad#231: hovered and clicked).
    const QPoint window = m_viewer.viewWidget().mapTo(m_viewer.viewWidget().window(), QPoint(0, 0));
    for (const DimensionData& d : m_model.dimensions) {
      const QPointF at = m_overlay->dimensionTextRect(d.id).center();
      qDebug().noquote() << QStringLiteral("Dimension %1 text at %2,%3")
                                .arg(d.id)
                                .arg(qRound(at.x() + window.x()))
                                .arg(qRound(at.y() + window.y()));
    }
  }
  logGlyphs();
  m_overlay->logDimensionHalos();
  m_overlay->logDimensionsOnFace(); // on a curved face (mitcad#1853)
  m_overlay->logInactive();
  // The origin and axes the overlay draws (mitcad#739), also where the
  // view never paints (Windows session 0).
  m_overlay->logAxes();
  // And its badge (mitcad#1787).
  m_overlay->placeBadge();
}

void SketchController::logGlyphs() {
  if (!isActive()) {
    return;
  }
  logSymbols(); // the symbols drawn by type (mitcad#3239)
  if (!uiPlacesLogged()) {
    return;
  }
  // Where each inactive constraint's symbol is (mitcad#721), to right-click
  // it: when the view or the sketch changes it (mitcad#723). With
  // MITCAD_LOG_PICKS (the UI tests) every constraint's, to click an active
  // one too (mitcad#773). Each names its type and the entity it is drawn
  // at, "Constraint k4 glyph at 512,300 (coincident by p3)", so that two
  // coincidences at one point show as two symbols there (mitcad#1578).
  // A constraint drawn at two entities logs both of its symbols
  // (mitcad#1594: "Constraint k12 glyph at 540,310 (parallel by c3)" and
  // "... (parallel by c6)"), its first one last, so that the last line of
  // a constraint, which a test clicks, stays the symbol it always was.
  static const bool everyGlyph = qEnvironmentVariableIsSet("MITCAD_LOG_PICKS");
  const QPoint window = m_viewer.viewWidget().mapTo(m_viewer.viewWidget().window(), QPoint(0, 0));
  std::map<QString, QStringList> byConstraint;
  for (const auto& [id, place] : m_overlay->constraintGlyphPlaces()) {
    const ConstraintData* k = m_model.constraint(id);
    // A joint's Coincident symbol (mitcad#5551) as an active constraint's:
    // "Constraint joint:p5 glyph at 512,300 (coincident by p5)".
    const bool joint = k == nullptr && m_model.joint(jointPoint(id)) != nullptr;
    if ((k == nullptr && !joint) || ((joint || k->active) && !everyGlyph)) {
      continue;
    }
    byConstraint[id].prepend(QStringLiteral("Constraint %1 glyph at %2,%3 (%4 by %5)")
                                 .arg(id)
                                 .arg(qRound(place.rect.center().x() + window.x()))
                                 .arg(qRound(place.rect.center().y() + window.y()))
                                 .arg(place.type, place.entity));
  }
  QStringList lines;
  for (const auto& entry : byConstraint) {
    lines << entry.second;
  }
  // Each crowded row collapsed into its compact mark (mitcad#4575), for
  // the UI tests: "Sketch compact row of c3 at 512,300: k4 k5 k6".
  if (everyGlyph) {
    for (const SketchOverlay::CompactMark& mark : m_overlay->compactMarks()) {
      lines << QStringLiteral("Sketch compact row of %1 at %2,%3: %4")
                   .arg(mark.entity)
                   .arg(qRound(mark.rect.center().x() + window.x()))
                   .arg(qRound(mark.rect.center().y() + window.y()))
                   .arg(mark.members.join(QLatin1Char(' ')));
    }
    // Each fixed entity's Fix symbol (mitcad#5820), to hover it: "Sketch
    // Fix symbol of p1 at 512,300".
    for (const auto& [entity, rect] : m_overlay->fixGlyphPlaces()) {
      lines << QStringLiteral("Sketch Fix symbol of %1 at %2,%3")
                   .arg(entity)
                   .arg(qRound(rect.center().x() + window.x()))
                   .arg(qRound(rect.center().y() + window.y()));
    }
  }
  const QString logged = lines.join(QLatin1Char('\n'));
  if (logged == m_loggedGlyphs) {
    return;
  }
  m_loggedGlyphs = logged;
  for (const QString& line : lines) {
    qDebug().noquote() << line;
  }
}

// ---------------------------------------------------------------------------
// The Sketch Palette's symbol filter (mitcad#3239)

QStringList SketchController::symbolTypes() const {
  return isActive() ? m_overlay->symbolTypes() : QStringList();
}

void SketchController::applySymbolFilter(const QStringList& listed, const QStringList& shown, bool projected) {
  if (!isActive()) {
    return;
  }
  const bool before = m_symbolFilter.showsProjected();
  m_symbolFilter.apply(listed, shown, projected);
  symbolFilterChanged(before);
}

void SketchController::clearSymbolFilter() {
  if (!isActive() || !m_symbolFilter.active()) {
    return;
  }
  const bool before = m_symbolFilter.showsProjected();
  m_symbolFilter.clear();
  symbolFilterChanged(before);
}

void SketchController::symbolFilterChanged(bool projectedBefore) {
  QString line = QStringLiteral("Sketch symbol filter: off");
  if (m_symbolFilter.active()) {
    const QStringList hidden = m_symbolFilter.hiddenTypes();
    QString projected = QStringLiteral("shown");
    if (!m_symbolFilter.showsProjected()) {
      int count = 0;
      for (const PointData& p : m_model.points) {
        count += p.axis.isEmpty() && projectedEntity(m_model, p.id) ? 1 : 0;
      }
      for (const CurveData& c : m_model.curves) {
        count += c.axis.isEmpty() && projectedEntity(m_model, c.id) ? 1 : 0;
      }
      projected = QStringLiteral("hidden (%1 curves and points)").arg(count);
    }
    line = QStringLiteral("Sketch symbol filter: on; hidden: %1; projected geometry %2")
               .arg(hidden.isEmpty() ? QStringLiteral("none") : hidden.join(QStringLiteral(", ")), projected);
  }
  qDebug().noquote() << line;
  // The palette shows whether it is on.
  emit optionsChanged();
  if (projectedBefore != m_symbolFilter.showsProjected()) {
    emit projectedShownChanged();
  }
  logGlyphs();
  m_overlay->update();
}

void SketchController::logSymbols() {
  // Laid out once more only for the UI tests (MITCAD_LOG_PICKS) and while
  // the filter is on.
  static const bool everyGlyph = qEnvironmentVariableIsSet("MITCAD_LOG_PICKS");
  if (!everyGlyph && !m_symbolFilter.active()) {
    return;
  }
  QStringList drawn;
  for (const auto& [type, count] : m_overlay->shownSymbols()) {
    drawn << QStringLiteral("%1 %2").arg(type).arg(count);
  }
  const QString line =
      QStringLiteral("Sketch symbols drawn: %1").arg(drawn.isEmpty() ? QStringLiteral("none") : drawn.join(QStringLiteral(", ")));
  if (line != m_loggedSymbols) {
    m_loggedSymbols = line;
    qDebug().noquote() << line;
  }
}

// ---------------------------------------------------------------------------
// Tools

void SketchController::startTool(std::unique_ptr<SketchTool> tool) {
  closePickList(QStringLiteral("tool started")); // the tool takes the presses (mitcad#2957)
  clearReveal(QStringLiteral("a tool started")); // mitcad#3205
  stopTool();
  m_tool = std::move(tool);
  setToolInput(true);
  ++m_toolSession; // the body geometry is read again for it
  qDebug().noquote() << QStringLiteral("Sketch tool %1").arg(m_tool->name());
  emit toolChanged(m_tool->name());
  // A new auto constraint session (mitcad#189).
  m_auto.reset(m_tool->autoKind());
  m_autoTarget.clear();
  emit autoConstraintsChanged();
  const ToolHandler handler(*this);
  m_tool->start();
  if (m_cursorValid) {
    updateCursor(m_cursor);
    moveTool();
  }
  m_overlay->update();
}

void SketchController::setToolInput(bool on) {
  if (!on) {
    m_viewer.setSketchInput(false);
    return;
  }
  // Its cursor's construction badge while its next pick makes construction
  // geometry (mitcad#3652).
  m_viewer.setSketchInput(true, m_toolIcons.value(m_tool->name()), m_construction && m_tool->usesConstruction());
  // A Pointer move gesture without the key that pauses the alignment hints
  // navigates while the tool runs, when one key is chosen (mitcad#4771).
  m_viewer.setSketchHintKeyNavigation(true);
  m_viewer.setPickFilter(SelectFilter());
}

void SketchController::openToolPanel(const QString& command) {
  const int session = m_toolSession;
  // The same tool still runs: neither ended nor started again.
  const auto runs = [this, session] { return m_tool != nullptr && m_toolSession == session; };
  // After the click that asks for it, whose handler the tool is still in.
  TestSync::singleShot(0, this, [this, command, runs] {
    m_host.whenIdle(this, [this, command, runs] {
      if (!runs() || m_paused || !m_newText) {
        return;
      }
      const bool opened =
          m_host.openToolPanel(command, [controller = QPointer<SketchController>(this), runs](bool committed) {
            if (controller.isNull() || !runs()) {
              return;
            }
            const ToolHandler handler(*controller);
            controller->m_tool->panelEnded(committed);
            controller->m_overlay->update();
          });
      if (opened && runs()) {
        m_tool->panelOpened();
        focusFields();
      }
    });
  });
}

void SketchController::toolPanelEdited(const QString& input, const QString& text, double value) {
  if (m_tool == nullptr || !m_paused) {
    return;
  }
  m_tool->panelEdited(input, text, value);
  placeFields();
  m_overlay->update();
}

void SketchController::stopTool() {
  m_waitingPresses.drop(QStringLiteral("the tool ended")); // made for it (mitcad#6114)
  // An editor's accept callback can capture the tool. Retire it before
  // releasing the tool, including a controller-owned dimension editor.
  closeEditor();
  // A refused action's blocking items are not painted beyond the tool or
  // the command that refused it (mitcad#1761): Esc, a right-click, another
  // tool or command, Finish Sketch put the overlay back to the committed
  // sketch (its own conflicts, if any, stay: conflicts()).
  setConflict(QStringLiteral("action"), {});
  if (!m_tool) {
    return;
  }
  // For UI tests (mitcad#1085: a right-click with nothing in progress).
  qDebug().noquote() << QStringLiteral("Sketch tool ended: %1").arg(m_tool->name());
  m_dwellTimer.stop();
  releaseAcquired(QStringLiteral("the tool ended"));
  releaseAlignPoints(QStringLiteral("the tool ended"));
  m_once = Once(); // mitcad#8194; its fields go with the tool's below
  m_placedPress.reset();
  m_toolPrompt.clear();
  // Ended or switched: its errors go with it (mitcad#1621).
  m_host.closeMessageSource(kToolSource);
  m_newText.reset(); // placed and not added (mitcad#6990)
  // A tool may end itself from one of its own handlers: delete it later.
  SketchTool* retired = m_tool.release();
  QTimer::singleShot(0, this, [retired] { delete retired; });
  clearFields();
  m_hover.clear();
  m_picked.clear();
  m_pickedLook = PickedLook::CommandInput;
  m_snap = Snap();
  m_viewer.setSketchInput(false);
  emit toolChanged(QString());
  // Leaving the tool ends its auto constraint session.
  m_auto.reset();
  m_autoHover = false;
  m_autoTarget.clear();
  emit autoConstraintsChanged();
  m_overlay->update();
}

bool SketchController::confirm() {
  if (!isActive()) {
    return false;
  }
  const ToolHandler handler(*this);
  if (m_editor) {
    acceptEditor();
    return true;
  }
  if (m_tool) {
    // A tutorial's guide step may hold Enter back (mitcad#2440): a value
    // box with another value than the step's.
    if (m_guideCheck && m_tool->snaps() && !m_guideCheck(nullptr)) {
      m_overlay->update();
      return true;
    }
    // From's offset typed: the point placed there (mitcad#8194).
    if (confirmSnapOnce()) {
      m_overlay->update();
      return true;
    }
    // A point Enter places from typed values releases the acquired points
    // as a click's does (mitcad#5755); off their guides, as the typed
    // values place it.
    const ToolProgress before = toolProgress();
    if (!m_tool->confirm()) {
      stopTool();
      hint(tr("Sketch: choose a tool, or %1.").arg(m_registry.shortcutHint(QStringLiteral("sketch.finish"))));
    } else {
      releaseAlignPointsAfter(before, false);
      settleSnapOnce(before);
    }
    m_overlay->update();
    return true;
  }
  return false;
}

bool SketchController::cancel() {
  // Esc (or a right-click) while the tool's own handler still computes:
  // after it, as pressed then (mitcad#6161).
  if (isActive() && waitsForTool(ToolTurn::Input::Escape, QStringLiteral("Esc"), [this] { cancel(); })) {
    return true;
  }
  if (!isActive()) {
    return false;
  }
  // A press before Esc that still waits for the model is taken back too
  // (mitcad#6114).
  m_waitingPresses.drop(QStringLiteral("Esc"));
  // Every Esc (and a tool's right-click) takes away what a refused action
  // painted (mitcad#1761): a constraint tool's refused pick, a constraint
  // applied to the selection. It then goes on to the editor, the tool, the
  // selection or the sketch as before.
  setConflict(QStringLiteral("action"), {});
  if (m_editor) {
    // An editor the tool opened (the Dimension tool's value) sends the tool
    // back a step; one opened from a context menu (Edit Dimension, with
    // the id of its dimension) is only closed, and a running tool keeps
    // its state (mitcad#354).
    const bool openedByTool = m_editorDimension.isEmpty();
    closeEditor();
    if (openedByTool && m_tool) {
      m_tool->cancel();
    }
    m_overlay->update();
    return true;
  }
  if (m_dragging) {
    return true;
  }
  if (m_tool) {
    // The Object snap menu's action for the next point first (mitcad#8194):
    // the tool keeps its points.
    if (dropSnapOnce(QLatin1String("Esc"))) {
      updateCursor(m_cursor);
      if (m_cursorValid) {
        moveTool();
      }
      placeFields();
      m_overlay->update();
      return true;
    }
    // Esc releases the lines acquired for their extensions (mitcad#2035)
    // and the points acquired for their alignment (mitcad#4282), and steps
    // back as before.
    releaseAcquired(QStringLiteral("Esc"));
    releaseAlignPoints(QStringLiteral("Esc"));
    if (!m_tool->cancel()) {
      stopTool();
      hint(tr("Sketch: choose a tool, or %1.").arg(m_registry.shortcutHint(QStringLiteral("sketch.finish"))));
    }
    placeFields(); // the released points' marks are gone (mitcad#7600)
    m_overlay->update();
    return true;
  }
  if (!m_host.selection().isEmpty()) {
    m_host.setSelection({});
    return true;
  }
  return false;
}

// ---------------------------------------------------------------------------
// Input while a tool's handler runs (mitcad#6161, ToolTurn.hpp)

SketchController::ToolHandler::ToolHandler(SketchController& controller, bool press) : m_c(controller) {
  m_c.m_toolTurn.begin(press);
}

SketchController::ToolHandler::~ToolHandler() {
  // A job of some length shows its progress dialog, which blocks the window:
  // the button let go meanwhile sends no release to the view. A button still
  // held sends its own later.
  if (m_c.m_tool && m_c.m_toolTurn.releaseLost(QGuiApplication::mouseButtons().testFlag(Qt::LeftButton))) {
    qDebug().noquote() << QStringLiteral("Sketch release behind a dialog: taken after the tool's step");
    const QPointF at = m_c.m_cursor;
    m_c.buttonWaitsForTool(QMouseEvent(QEvent::MouseButtonRelease, at, m_c.m_viewer.viewWidget().mapToGlobal(at),
                                       Qt::LeftButton, Qt::NoButton, Qt::NoModifier));
  }
  if (m_c.m_toolTurn.end()) {
    SketchController* controller = &m_c;
    controller->m_host.whenIdle(controller, [controller] { controller->m_toolTurn.take(); });
  }
}

void SketchController::moveTool() {
  const ToolHandler handler(*this);
  m_tool->move(m_snap);
  showPlacedSnap();
}

bool SketchController::waitsForTool(ToolTurn::Input input, const QString& what, std::function<void()> again) {
  if (!m_toolTurn.keep(input, [this, what, sketch = m_uid, again = std::move(again)] {
        if (!isActive() || m_uid != sketch) {
          return; // left meanwhile
        }
        if (!what.isEmpty()) {
          qDebug().noquote() << QStringLiteral("Sketch %1 goes on: the tool's step has ended").arg(what);
        }
        again();
      })) {
    return false;
  }
  if (!what.isEmpty()) {
    qDebug().noquote() << QStringLiteral("Sketch %1 waits for the tool's step").arg(what);
  }
  return true;
}

bool SketchController::buttonWaitsForTool(const QEvent& event) {
  ToolTurn::Input input = ToolTurn::Input::Press;
  QString what;
  switch (event.type()) {
  case QEvent::MouseButtonPress:
  case QEvent::MouseButtonDblClick:
    what = QStringLiteral("press");
    break;
  case QEvent::MouseButtonRelease:
    input = ToolTurn::Input::Release;
    what = QStringLiteral("release");
    break;
  case QEvent::MouseMove:
    // A drag's moves stay behind the press that waits; others hover at once.
    if (!m_toolTurn.any() || (static_cast<const QMouseEvent&>(event).buttons() & Qt::LeftButton) == 0) {
      return false;
    }
    break;
  default:
    return false;
  }
  const auto& mouse = static_cast<const QMouseEvent&>(event);
  if (event.type() != QEvent::MouseMove && mouse.button() != Qt::LeftButton) {
    return false;
  }
  // The orientation cube's clicks and drags are the view's (U5).
  if (m_viewer.cubeInteraction() || (input == ToolTurn::Input::Press && event.type() != QEvent::MouseMove &&
                                     m_viewer.isOnOrientationCube(mouse.position()))) {
    return false;
  }
  const std::shared_ptr<QEvent> copy(event.clone());
  return waitsForTool(input, what, [this, copy] {
    if (!viewerEvent(copy.get())) {
      // The tool has ended: the view's own, as any other then.
      const QScopedValueRollback<bool> forwarding(m_forwarding, true);
      QCoreApplication::sendEvent(&m_viewer.viewWidget(), copy.get());
    }
  });
}

void SketchController::resetTool() {
  closeEditor();
  dropSnapOnce(QLatin1String("the tool starts over")); // mitcad#8194
  if (m_tool) {
    for (int guard = 0; guard < 16 && m_tool->cancel(); ++guard) {
    }
  }
  m_overlay->update();
}

void SketchController::deleteSelection() {
  // Asked for while a job computes the model (mitcad#2500): after the job,
  // only if the selection is still the one Delete was asked for.
  if (const Selection asked = m_host.selection(); !waitForModel(QStringLiteral("Delete"), [this, asked] {
        if (m_host.selection() != asked) {
          qInfo().noquote() << QStringLiteral("Sketch Delete not done: the selection changed while the model computed");
          error(tr("Nothing was deleted: the selection changed while the model computed. Select again and delete."));
          return;
        }
        deleteSelection();
      })) {
    return;
  }
  // One point that only one spline uses leaves the spline, which stays
  // (Remove Point, mitcad#2326); where the model refuses that (too few
  // points left, a projected or an offset's spline) the point goes with
  // its spline, as before.
  if (const Selection& selection = m_host.selection();
      selection.size() == 1 && selection.first().owner == m_uid &&
      selection.first().kind == SelectKind::SketchPoint && !isAxisSelection(selection.first())) {
    const QString point = selection.first().name;
    const QString spline = splineOfPoint(point, true);
    if (!spline.isEmpty() && removeSplinePoint(spline, point, false)) {
      return;
    }
  }
  QJsonArray items;
  QJsonArray unfix;
  QStringList joints;
  bool offsetLabels = false;
  for (const SelectionItem& item : m_host.selection()) {
    // The sketch's axes and origin selected (mitcad#899) are left out:
    // they are not the sketch's to delete.
    if (item.owner != m_uid || isAxisSelection(item)) {
      continue;
    }
    switch (item.kind) {
    case SelectKind::SketchDimension:
      // The distance label of an offset of an ellipse or a spline is no
      // dimension (mitcad#7206): its name is the offset's, which the model
      // would free from its source.
      if (const DimensionData* d = m_model.dimension(item.name); d != nullptr && d->isDerivedOffset()) {
        offsetLabels = true;
        break;
      }
      items.append(item.name);
      break;
    case SelectKind::SketchCurve:
    case SelectKind::SketchPoint:
      items.append(item.name);
      break;
    case SelectKind::SketchConstraint:
      if (item.name.startsWith(QStringLiteral("fix:"))) {
        unfix.append(item.name.mid(4));
      } else if (const QString point = jointPoint(item.name); !point.isEmpty()) {
        joints << point;
      } else {
        items.append(item.name);
      }
      break;
    default:
      break;
    }
  }
  if (items.isEmpty() && unfix.isEmpty() && joints.isEmpty()) {
    if (offsetLabels) {
      hint(tr("The distance of this offset cannot be deleted on its own. Double-click it to change the distance, or "
              "select all of the offset's curves to delete the offset."));
      return;
    }
    hint(tr("Select sketch geometry, constraints or dimensions to delete."));
    return;
  }
  SketchOp op(*this);
  bool ok = true;
  if (!unfix.isEmpty()) {
    QJsonObject cmd = op.command(QStringLiteral("sketch.set_fixed"));
    cmd.insert(QStringLiteral("entities"), unfix);
    cmd.insert(QStringLiteral("fixed"), false);
    ok = op.run(cmd);
  }
  // A joint's Coincident symbol (mitcad#5551): the curves meeting there get
  // ends of their own, before anything selected with it is removed.
  QStringList separatedNotes;
  QStringList separatedLog;
  for (const QString& point : joints) {
    if (!ok) {
      break;
    }
    QJsonObject cmd = op.command(QStringLiteral("sketch.separate_point"));
    cmd.insert(QStringLiteral("point"), point);
    QJsonObject result;
    ok = op.run(cmd, &result);
    if (ok) {
      separatedNotes << mitcad::modelMessages(
          shownTexts(result, QStringLiteral("notes"), QStringLiteral("note_messages")));
      QStringList freed;
      const QJsonObject separated = result.value(QStringLiteral("separated")).toObject();
      for (const QJsonValue& v : separated.value(QStringLiteral("freed")).toArray()) {
        const QJsonObject f = v.toObject();
        freed << QStringLiteral("%1 at %2").arg(f.value(QStringLiteral("curve")).toString(),
                                                 f.value(QStringLiteral("point")).toString());
      }
      separatedLog << QStringLiteral("%1 (%2)").arg(point, freed.join(QStringLiteral(", ")));
    }
  }
  if (ok && !items.isEmpty()) {
    QJsonObject cmd = op.command(QStringLiteral("sketch.remove"));
    cmd.insert(QStringLiteral("items"), items);
    ok = op.run(cmd);
  }
  if (!ok) {
    const QString reason = op.error();
    op.rollback();
    error(tr("Could not delete: %1").arg(reason));
    return;
  }
  m_host.setSelection({});
  op.commit();
  QStringList names;
  for (const QJsonValue& v : items) {
    names << v.toString();
  }
  for (const QJsonValue& v : unfix) {
    names << QStringLiteral("fix:") + v.toString();
  }
  for (const QString& point : joints) {
    names << jointItem(point);
  }
  qDebug().noquote() << QStringLiteral("Deleted %1").arg(names.join(QStringLiteral(", ")));
  if (!separatedLog.isEmpty()) {
    // "Separated joint p3 (c4 at p7)", for UI tests.
    qDebug().noquote() << QStringLiteral("Separated joint %1").arg(separatedLog.join(QStringLiteral("; ")));
  }
  // What the separation did, in words (mitcad#5551): which curves got
  // their own ends, what went with them, what stayed.
  if (!separatedNotes.isEmpty()) {
    notice(tr("Delete: %1").arg(separatedNotes.join(QStringLiteral("; "))), NoticeLevel::Information);
  }
}

SketchController::SelectedConstruction SketchController::selectedConstruction() const {
  if (m_tool) {
    return SelectedConstruction::NoCurves;
  }
  bool any = false;
  bool all = true;
  bool curves = false;
  for (const SelectionItem& item : m_host.selection()) {
    if (item.owner == m_uid && item.kind == SelectKind::SketchCurve && !isAxisSelection(item)) {
      curves = true;
      const CurveData* c = m_model.curve(item.name);
      const bool construction = c != nullptr && c->construction;
      any = any || construction;
      all = all && construction;
    }
  }
  if (!curves) {
    return SelectedConstruction::NoCurves;
  }
  return all ? SelectedConstruction::All : any ? SelectedConstruction::Mixed : SelectedConstruction::None;
}

void SketchController::toggleConstruction() {
  QJsonArray curves;
  bool allConstruction = true;
  for (const SelectionItem& item : m_host.selection()) {
    if (item.owner == m_uid && item.kind == SelectKind::SketchCurve && !isAxisSelection(item)) {
      curves.append(item.name);
      const CurveData* c = m_model.curve(item.name);
      allConstruction = allConstruction && c != nullptr && c->construction;
    }
  }
  if (curves.isEmpty() || m_tool) {
    setConstruction(!m_construction);
    hint(constructionModeHint(m_registry, m_construction));
    return;
  }
  SketchOp op(*this);
  QJsonObject cmd = op.command(QStringLiteral("sketch.set_construction"));
  cmd.insert(QStringLiteral("curves"), curves);
  cmd.insert(QStringLiteral("construction"), !allConstruction);
  if (!op.run(cmd)) {
    const QString reason = op.error();
    op.rollback();
    error(reason);
    return;
  }
  op.commit();
  qDebug().noquote() << QStringLiteral("Construction %1: %2")
                            .arg(allConstruction ? QStringLiteral("off") : QStringLiteral("on"),
                                 QJsonDocument(curves).toJson(QJsonDocument::Compact));
  // Keep Selection off (mitcad#4537, GitHub mitcad/Mitcad#1543): as after
  // a constraint, the converted curves are no longer selected.
  if (!keepSelectionAfterConstraint()) {
    keepConstraintSelection(QString(), Selection());
    m_host.setSelection({});
    qDebug().noquote() << QStringLiteral("Construction: the selection is cleared (Keep selection off)");
  }
}

void SketchController::toggleCenterline() {
  QJsonArray lines;
  bool all = true;
  for (const SelectionItem& item : m_host.selection()) {
    const CurveData* c = m_model.curve(item.name);
    if (item.owner == m_uid && item.kind == SelectKind::SketchCurve && c != nullptr && c->isLine()) {
      lines.append(item.name);
      all = all && c->centerline;
    }
  }
  if (lines.isEmpty()) {
    hint(tr("Centerline: select sketch lines first."));
    return;
  }
  SketchOp op(*this);
  if (!all) {
    // A centre line is not construction geometry.
    QJsonArray construction;
    for (const QJsonValue& line : lines) {
      const CurveData* c = m_model.curve(line.toString());
      if (c != nullptr && c->construction) {
        construction.append(line);
      }
    }
    if (!construction.isEmpty()) {
      QJsonObject cmd = op.command(QStringLiteral("sketch.set_construction"));
      cmd.insert(QStringLiteral("curves"), construction);
      cmd.insert(QStringLiteral("construction"), false);
      op.run(cmd);
    }
  }
  QJsonObject cmd = op.command(QStringLiteral("sketch.set_centerline"));
  cmd.insert(QStringLiteral("lines"), lines);
  cmd.insert(QStringLiteral("centerline"), !all);
  if (!op.run(cmd)) {
    const QString reason = op.error();
    op.rollback();
    error(reason);
    return;
  }
  op.commit();
  qDebug().noquote() << QStringLiteral("Centerline %1: %2")
                            .arg(all ? QStringLiteral("off") : QStringLiteral("on"),
                                 QJsonDocument(lines).toJson(QJsonDocument::Compact));
}

bool SketchController::selectionHasProjected() const {
  if (!isActive()) {
    return false;
  }
  return std::any_of(m_host.selection().begin(), m_host.selection().end(), [this](const SelectionItem& item) {
    if (item.owner != m_uid) {
      return false;
    }
    // A profile with projected curves on its boundary, or bounded by the
    // face's edges, converts them (mitcad#2051).
    if (item.kind == SelectKind::Profile) {
      return m_model.convertibleRegions.contains(item.name);
    }
    // Projected curves and points as the model tells them: reference
    // geometry, or listed by a linked projection without the reference
    // flag (mitcad#2840, GitHub mitcad/Mitcad#906), and the curves an
    // offset made (mitcad#1755).
    return m_model.convertible(item.name);
  });
}

void SketchController::updateConvertAction() {
  // The command is enabled while the selection holds projected geometry:
  // the main window refreshes the commands on model changes, not on each
  // selection change.
  if (QAction* action = m_registry.action(QStringLiteral("sketch.convert_projected"))) {
    action->setEnabled(selectionHasProjected());
  }
  // Profile Boundary likewise (mitcad#2551).
  if (QAction* action = m_registry.action(QStringLiteral("sketch.profile_boundary"))) {
    action->setEnabled(selectionHasAutomatic());
  }
  // Freeze Projection likewise (mitcad#3496).
  if (QAction* action = m_registry.action(QStringLiteral("sketch.freeze_projection"))) {
    action->setEnabled(selectionHasLinked());
  }
  // Projection Link likewise (mitcad#3836).
  if (QAction* action = m_registry.action(QStringLiteral("sketch.projection_link"))) {
    action->setEnabled(selectionHasProjectionLink());
  }
  // Projection Position likewise (mitcad#3705), by its own rule (the design's
  // saved Positions too).
  if (QAction* action = m_registry.action(QStringLiteral("sketch.projection_position"))) {
    const CommandDef* def = m_registry.find(QStringLiteral("sketch.projection_position"));
    action->setEnabled(def != nullptr && def->enabled ? def->enabled() : selectionHasPositionProjection());
  }
}

bool SketchController::selectionHasLinked() const {
  if (!isActive()) {
    return false;
  }
  return std::any_of(m_host.selection().begin(), m_host.selection().end(), [this](const SelectionItem& item) {
    return item.owner == m_uid && (item.kind == SelectKind::SketchCurve || item.kind == SelectKind::SketchPoint) &&
           m_model.followsSource(item.name);
  });
}

bool SketchController::selectionHasProjectionLink() const {
  if (!isActive()) {
    return false;
  }
  // Projected curves and points of this sketch: those of Project results
  // (linked or with Projection Link off) and other reference geometry
  // (older unlinked results, which the model says it cannot link); not
  // those linked to an assembly's file, which Freeze Projection takes.
  return std::any_of(m_host.selection().begin(), m_host.selection().end(), [this](const SelectionItem& item) {
    return item.owner == m_uid && (item.kind == SelectKind::SketchCurve || item.kind == SelectKind::SketchPoint) &&
           !m_model.assemblyLinked.contains(item.name) &&
           (m_model.linkSwitchable(item.name) || m_model.unlinkedProjected.contains(item.name) ||
            m_model.convertible(item.name));
  });
}

bool SketchController::selectionProjectionLinked() const {
  if (!isActive()) {
    return false;
  }
  return std::any_of(m_host.selection().begin(), m_host.selection().end(), [this](const SelectionItem& item) {
    return item.owner == m_uid && (item.kind == SelectKind::SketchCurve || item.kind == SelectKind::SketchPoint) &&
           m_model.linkSwitchable(item.name);
  });
}

void SketchController::toggleProjectionLink() {
  QJsonArray entities;
  for (const SelectionItem& item : m_host.selection()) {
    if (item.owner == m_uid && (item.kind == SelectKind::SketchCurve || item.kind == SelectKind::SketchPoint) &&
        !m_model.assemblyLinked.contains(item.name)) {
      entities.append(item.name);
    }
  }
  if (entities.isEmpty()) {
    hint(tr("Projection Link: select projected geometry first."));
    return;
  }
  // Linked now: off; else on.
  const bool linked = !selectionProjectionLinked();
  SketchOp op(*this);
  QJsonObject cmd = op.command(QStringLiteral("sketch.set_projection_link"));
  cmd.insert(QStringLiteral("entities"), entities);
  cmd.insert(QStringLiteral("linked"), linked);
  QJsonObject result;
  if (!op.run(cmd, &result)) {
    const QString reason = op.error();
    op.rollback();
    error(tr("Projection Link: %1").arg(reason));
    return;
  }
  op.commit();
  QStringList changed;
  for (const QJsonValue& v : result.value(QStringLiteral("changed")).toArray()) {
    changed << v.toString();
  }
  qDebug().noquote() << QStringLiteral("Projection Link %1: %2")
                            .arg(linked ? QStringLiteral("on") : QStringLiteral("off"),
                                 changed.join(QStringLiteral(", ")));
  updateConvertAction();
}

bool SketchController::selectionHasAssemblyLinked() const {
  if (!isActive()) {
    return false;
  }
  return std::any_of(m_host.selection().begin(), m_host.selection().end(), [this](const SelectionItem& item) {
    return item.owner == m_uid && m_model.assemblyLinked.contains(item.name);
  });
}

int SketchController::positionProjectionOf(const SelectionItem& item) const {
  if (!isActive() || item.owner != m_uid ||
      (item.kind != SelectKind::SketchCurve && item.kind != SelectKind::SketchPoint)) {
    return -1;
  }
  const std::vector<ProjectionData>& projections = m_model.projections;
  for (std::size_t i = 0; i < projections.size(); ++i) {
    const ProjectionData& p = projections[i];
    // A link: geometry of another component (the root's too, whose link
    // has no source path).
    if (p.linked && p.topo && p.entities.contains(item.name)) {
      return static_cast<int>(i);
    }
  }
  return -1;
}

QVector<int> SketchController::positionProjections(const Selection& items) const {
  QVector<int> found;
  for (const SelectionItem& item : items) {
    const int index = positionProjectionOf(item);
    if (index >= 0 && !found.contains(index)) {
      found.append(index);
    }
  }
  std::sort(found.begin(), found.end());
  return found;
}

QVector<int> SketchController::selectedPositionProjections() const {
  return positionProjections(m_host.selection());
}

void SketchController::freezeProjection() {
  QJsonArray entities;
  for (const SelectionItem& item : m_host.selection()) {
    if (item.owner == m_uid && (item.kind == SelectKind::SketchCurve || item.kind == SelectKind::SketchPoint) &&
        m_model.followsSource(item.name)) {
      entities.append(item.name);
    }
  }
  if (entities.isEmpty()) {
    hint(tr("Freeze Projection: select projected geometry that follows its source first."));
    return;
  }
  SketchOp op(*this);
  QJsonObject cmd = op.command(QStringLiteral("sketch.freeze_projection"));
  cmd.insert(QStringLiteral("entities"), entities);
  QJsonObject result;
  if (!op.run(cmd, &result)) {
    const QString reason = op.error();
    op.rollback();
    error(tr("Freeze Projection: %1").arg(reason));
    return;
  }
  op.commit();
  QStringList frozen;
  for (const QJsonValue& v : result.value(QStringLiteral("frozen")).toArray()) {
    frozen << v.toString();
  }
  qDebug().noquote() << QStringLiteral("Froze projected geometry: %1").arg(frozen.join(QStringLiteral(", ")));
  updateConvertAction();
}

bool SketchController::selectionHasAutomatic() const {
  if (!isActive()) {
    return false;
  }
  return std::any_of(m_host.selection().begin(), m_host.selection().end(), [this](const SelectionItem& item) {
    return item.owner == m_uid && item.kind == SelectKind::SketchCurve && m_model.automaticCurve(item.name);
  });
}

void SketchController::toggleProfileBoundary() {
  QJsonArray curves;
  bool all = true;
  for (const SelectionItem& item : m_host.selection()) {
    if (item.owner == m_uid && item.kind == SelectKind::SketchCurve && m_model.automaticCurve(item.name)) {
      curves.append(item.name);
      all = all && m_model.profileBoundary(item.name);
    }
  }
  if (curves.isEmpty()) {
    hint(tr("Profile Boundary: select curves of the face's outline first."));
    return;
  }
  SketchOp op(*this);
  QJsonObject cmd = op.command(QStringLiteral("sketch.set_profile_boundary"));
  cmd.insert(QStringLiteral("curves"), curves);
  cmd.insert(QStringLiteral("boundary"), !all);
  if (!op.run(cmd)) {
    const QString reason = op.error();
    op.rollback();
    error(tr("Profile Boundary: %1").arg(reason));
    return;
  }
  op.commit();
  qDebug().noquote() << QStringLiteral("Profile boundary %1: %2")
                            .arg(all ? QStringLiteral("off") : QStringLiteral("on"),
                                 QJsonDocument(curves).toJson(QJsonDocument::Compact));
  updateConvertAction();
}

void SketchController::convertProjected() {
  QJsonArray entities;
  // Profiles by their region keys (mitcad#2051): the model converts the
  // projected curves of their boundaries and projects and frees the
  // face's edges that bound them.
  QJsonArray profiles;
  for (const SelectionItem& item : m_host.selection()) {
    if (item.owner == m_uid && (item.kind == SelectKind::SketchCurve || item.kind == SelectKind::SketchPoint) &&
        !isAxisSelection(item)) {
      entities.append(item.name);
    } else if (item.owner == m_uid && item.kind == SelectKind::Profile &&
               m_model.convertibleRegions.contains(item.name)) {
      profiles.append(item.name);
    }
  }
  if (entities.isEmpty() && profiles.isEmpty()) {
    hint(tr("Convert to Unlinked Sketch Geometry: select projected geometry or a curve an offset made first."));
    return;
  }
  SketchOp op(*this);
  QJsonObject cmd = op.command(QStringLiteral("sketch.convert_projected"));
  cmd.insert(QStringLiteral("entities"), entities);
  if (!profiles.isEmpty()) {
    cmd.insert(QStringLiteral("profiles"), profiles);
  }
  QJsonObject result;
  if (!op.run(cmd, &result)) {
    const QString reason = op.error();
    op.rollback();
    error(tr("Convert to Unlinked Sketch Geometry: %1").arg(reason));
    return;
  }
  op.commit();
  QStringList converted;
  for (const QJsonValue& v : result.value(QStringLiteral("converted")).toArray()) {
    converted << v.toString();
  }
  QStringList kept;
  for (const QJsonValue& v : result.value(QStringLiteral("kept")).toArray()) {
    kept << v.toString();
  }
  QString line = QStringLiteral("Converted to sketch geometry: %1").arg(converted.join(QStringLiteral(", ")));
  if (!kept.isEmpty()) {
    line += QStringLiteral("; kept projected: %1").arg(kept.join(QStringLiteral(", ")));
  }
  qDebug().noquote() << line;
  // In plain words (mitcad#1612).
  // Each in the interface language (mitcad#5922) before they are joined.
  const QStringList warnings =
      mitcad::modelMessages(shownTexts(result, QStringLiteral("warnings"), QStringLiteral("warning_messages")));
  if (!warnings.isEmpty()) {
    hint(tr("Convert to Unlinked Sketch Geometry: %1").arg(warnings.join(QStringLiteral("; "))));
  }
  // An offset freed from its source with its curves (mitcad#1755).
  const QStringList notes =
      mitcad::modelMessages(shownTexts(result, QStringLiteral("notes"), QStringLiteral("note_messages")));
  if (!notes.isEmpty()) {
    notice(tr("Convert to Unlinked Sketch Geometry: %1").arg(notes.join(QStringLiteral("; "))),
           NoticeLevel::Information);
  }
  updateConvertAction();
}

void SketchController::toggleFixed() {
  QJsonArray entities;
  bool all = true;
  for (const SelectionItem& item : m_host.selection()) {
    // Fix/Unfix leaves the sketch's axes and origin out (mitcad#899).
    if (item.owner != m_uid || isAxisSelection(item)) {
      continue;
    }
    if (item.kind == SelectKind::SketchPoint) {
      const PointData* p = m_model.point(item.name);
      entities.append(item.name);
      all = all && p != nullptr && p->fixed;
    } else if (item.kind == SelectKind::SketchCurve) {
      const CurveData* c = m_model.curve(item.name);
      entities.append(item.name);
      all = all && c != nullptr && c->fixed;
    } else if (item.kind == SelectKind::SketchConstraint && item.name.startsWith(QStringLiteral("fix:"))) {
      entities.append(item.name.mid(4));
    }
  }
  if (entities.isEmpty()) {
    return;
  }
  SketchOp op(*this);
  QJsonObject cmd = op.command(QStringLiteral("sketch.set_fixed"));
  cmd.insert(QStringLiteral("entities"), entities);
  cmd.insert(QStringLiteral("fixed"), !all);
  if (!op.run(cmd)) {
    const QString reason = op.error();
    op.rollback();
    error(reason);
    return;
  }
  op.commit();
  qDebug().noquote() << QStringLiteral("%1 %2")
                            .arg(all ? QStringLiteral("Unfixed") : QStringLiteral("Fixed"),
                                 QJsonDocument(entities).toJson(QJsonDocument::Compact));
}

// "Dimension k5: name width removed, now d1 (rewritten: d2, gap)", for UI
// tests (mitcad#1577), from `remove_parameter_name`'s result.
static void logNameRemoved(const QString& id, const QString& name, const QJsonObject& removed) {
  QStringList rewritten;
  for (const QJsonValue& value : removed.value(QStringLiteral("rewritten")).toArray()) {
    rewritten << value.toString();
  }
  qDebug().noquote() << QStringLiteral("Dimension %1: name %2 removed, now %3 (rewritten: %4)")
                            .arg(id, name, removed.value(QStringLiteral("name")).toString(),
                                 rewritten.isEmpty() ? QStringLiteral("none") : rewritten.join(QStringLiteral(", ")));
}

// A bare parameter name: `base`, not `base + 2 mm` or `20`.
static bool isBareName(const QString& text) {
  static const QRegularExpression bare(QStringLiteral(R"(^[^\W\d]\w*$)"),
                                       QRegularExpression::UseUnicodePropertiesOption);
  return bare.match(text).hasMatch();
}

// What is under `factor * (…)` or `factor * name` at the front of `text`
// when that is all of it, as the model's radius and diameter switch reads
// it (`core/sketch/src/size_switch.rs`, mitcad#3213).
static std::optional<QString> withoutSizeFactor(const QString& text, const QString& factor) {
  QString rest = text.trimmed();
  if (!rest.startsWith(factor)) {
    return std::nullopt;
  }
  rest = rest.mid(factor.size()).trimmed();
  if (!rest.startsWith(QLatin1Char('*'))) {
    return std::nullopt;
  }
  rest = rest.mid(1).trimmed();
  if (rest.startsWith(QLatin1Char('(')) && rest.endsWith(QLatin1Char(')'))) {
    const QString inner = rest.mid(1, rest.size() - 2);
    int depth = 0;
    for (const QChar c : inner) {
      depth += c == QLatin1Char('(') ? 1 : c == QLatin1Char(')') ? -1 : 0;
      if (depth < 0) {
        return std::nullopt;
      }
    }
    if (depth != 0 || inner.trimmed().isEmpty()) {
      return std::nullopt;
    }
    return inner.trimmed();
  }
  if (isBareName(rest)) {
    return rest;
  }
  return std::nullopt;
}

// The value Edit Dimension shows for radius or diameter `d` once its R/Ø
// switch makes it a diameter (`diameter`) or a radius (mitcad#3213), as
// `sketch.set_diameter` will set it: a driven one's measure and a plain
// number scaled, rounded with `decimals` places as the readouts show it
// (mitcad#3401), an expression with `2 * (…)` or `0.5 * (…)` in front or
// without the one a switch put there, a parameter not the sketch's own as
// `2 * name`. `unitScale` is millimetres per document unit.
static QString switchedSizeText(const DimensionData& d, bool diameter, bool own, double unitScale,
                                NumberStyle decimals) {
  const double factor = diameter ? 2.0 : 0.5;
  const QString scaled = lengthText(d.measured * factor, unitScale, decimals);
  if (d.driven) {
    return scaled;
  }
  const QString factorText = diameter ? QStringLiteral("2") : QStringLiteral("0.5");
  const QString text = own ? d.expression.trimmed() : d.parameter;
  // One number, with or without its unit (`20`, `7.5 mm`, `1 in`).
  static const QRegularExpression plain(
      QStringLiteral(R"(^[-+]?(\d+([.,]\d*)?|[.,]\d+)([eE][-+]?\d+)?\s*([^\W\d]+|")?$)"),
      QRegularExpression::UseUnicodePropertiesOption);
  if (own && (text.isEmpty() || plain.match(text).hasMatch())) {
    return scaled;
  }
  if (own && d.json.value(QStringLiteral("switched")).toBool()) {
    if (const auto inner = withoutSizeFactor(text, diameter ? QStringLiteral("0.5") : QStringLiteral("2"))) {
      return *inner;
    }
  }
  return isBareName(text) ? QStringLiteral("%1 * %2").arg(factorText, text)
                          : QStringLiteral("%1 * (%2)").arg(factorText, text);
}

void SketchController::editDimension(const QString& id) {
  const DimensionData* d = m_model.dimension(id);
  if (d == nullptr) {
    return;
  }
  QRectF rect = m_overlay->dimensionTextRect(id);
  // A distance dimension of an offset that is not drawn, its offset
  // distance's label is (mitcad#3468; the list of work steps edits it): the
  // editor opens on the label, which shows the same distance.
  for (std::size_t i = 0; rect.isNull() && !d->offsetLabel.isEmpty() && i < m_model.dimensions.size(); ++i) {
    if (m_model.dimensions[i].offsetLabel == d->offsetLabel) {
      rect = m_overlay->dimensionTextRect(m_model.dimensions[i].id);
    }
  }
  const FieldSpec::Kind kind =
      d->type == QStringLiteral("angle") || d->type == QStringLiteral("arc_angle") ||
              d->type == QStringLiteral("handle_angle") || // a spline handle's (mitcad#3619)
              d->type == QStringLiteral("segment_angle")   // a control polygon segment's (mitcad#4706)
          ? FieldSpec::Kind::Angle
          : FieldSpec::Kind::Length;
  // A measured value (a driven dimension, one without an expression) is
  // shown as the readouts show it, rounded with the unit's places (degrees
  // with four); accepted unchanged, it sends the measure with every digit
  // (mitcad#3401). A stored expression, a number typed with its unit too
  // (`20 mm`), is shown as it was written: it is the input, exact already.
  QString text = d->expression;
  QString exact;
  if (text.isEmpty() || d->driven) {
    text = kind == FieldSpec::Kind::Angle ? exactText(d->measured * 180.0 / kPi) : exactText(d->measured / m_unitScale);
    exact = text;
  }
  qDebug().noquote() << QStringLiteral("Editing dimension %1 (%2)").arg(id, text);
  if (!exact.isEmpty()) {
    text = kind == FieldSpec::Kind::Angle ? angleNumberText(d->measured, m_angleStyle) : formatLength(d->measured);
  }
  const QString rounded = text;
  // A name given to the parameter is part of the text, to be deleted
  // (mitcad#1577); an automatic one stays a label before it.
  const QString named = namedParameter(id);
  if (!named.isEmpty()) {
    text = QStringLiteral("%1 = %2").arg(named, text);
  }
  const bool wasDiameter = d->type == QStringLiteral("diameter");
  openValueEditor(
      rect.center(), text, kind,
      [this, id, named, wasDiameter](const QString& expression) {
        // The R/Ø switch turned (mitcad#3213): the dimension switched in
        // place first, in the same undo step, as Make Diameter does; a value
        // typed after the switch is then set for the switched one, else
        // nothing more changes (a driven one stays driven).
        const std::optional<bool> size = editorSizeSwitch();
        const bool switching = size.has_value() && *size != wasDiameter;
        const bool typedSince = m_editor && m_editor->text().trimmed() != m_editorSizeText.trimmed();
        // The `name = ` deleted: the parameter gets its automatic name back
        // in the same undo step (mitcad#1577).
        const bool unname = !named.isEmpty() && namedPrefix(expression).isEmpty();
        // Another parameter's bare name typed after Backspace took the name
        // off (mitcad#1614): the dimension's own parameter takes it as its
        // expression, so that it gets its automatic name with that
        // expression (`d1 = spacing`) and the uses of the name follow. The
        // whole text replaced by another parameter's name (Ctrl+A and
        // typing, a reference inserted) still switches the dimension to
        // that parameter (mitcad#1577).
        const ParameterField* field = m_editor ? ParameterField::of(m_editor) : nullptr;
        const bool backspaced = field != nullptr && field->nameRemovedByBackspace();
        static const QRegularExpression bareName(QStringLiteral(R"(^\w+$)"),
                                                 QRegularExpression::UseUnicodePropertiesOption);
        const QString typed = expression.trimmed();
        const bool another = backspaced && unname && typed != named && bareName.match(typed).hasMatch() &&
                             !typed.at(0).isDigit();
        SketchOp op(*this);
        if (switching) {
          QJsonObject switchCmd = op.command(QStringLiteral("sketch.set_diameter"));
          switchCmd.insert(QStringLiteral("dimension"), id);
          switchCmd.insert(QStringLiteral("diameter"), !wasDiameter);
          if (!op.run(switchCmd)) {
            const QString reason = op.error();
            op.rollback();
            error(reason);
            return;
          }
          m_editorSizeApplied = true;
          if (!typedSince) {
            op.commit();
            logSizeSwitch(id, !wasDiameter);
            return;
          }
        }
        QJsonObject cmd = op.command(QStringLiteral("sketch.set_dimension"));
        cmd.insert(QStringLiteral("dimension"), id);
        cmd.insert(QStringLiteral("value"), another ? QStringLiteral("%1 = %2").arg(named, typed) : expression);
        QJsonObject result;
        if (!op.run(cmd, &result)) {
          const QString reason = op.error();
          op.rollback();
          error(reason);
          return;
        }
        // A value that used the own name gave the dimension a new parameter
        // already (mitcad#1535): nothing is left to rename then. The bare
        // name keeps the parameter, as a user parameter, for the dimension
        // to use: it is no automatic name to give back (mitcad#1608).
        bool keptOwn = expression.trimmed() == named;
        for (const QJsonValue& entry : result.value(QStringLiteral("user_parameters")).toArray()) {
          keptOwn = keptOwn || entry.toObject().value(QStringLiteral("name")).toString() == named;
        }
        const DimensionData* now = unname && !keptOwn ? op.model().dimension(id) : nullptr;
        if (now != nullptr && now->parameter == named) {
          QJsonObject removed;
          if (!op.run({{QStringLiteral("cmd"), QStringLiteral("remove_parameter_name")},
                       {QStringLiteral("name"), named}},
                      &removed)) {
            const QString reason = op.error();
            op.rollback();
            error(reason);
            return;
          }
          op.setLabel(tr("Remove Name %1").arg(named));
          logNameRemoved(id, named, removed);
        }
        op.commit();
        const DimensionData* changed = m_model.dimension(id);
        qDebug().noquote() << QStringLiteral("Dimension %1 = %2 (%3)")
                                  .arg(id, expression, changed != nullptr ? changed->parameter : QString());
        noteKeptParameters(result);
      },
      d->driven ? QString() : d->parameter,
      // Up and Down stop where the dimension's kind does (mitcad#1254).
      // A horizontal or vertical distance stops at zero too: its value is
      // shown as its size, a negative one typed turns it (mitcad#5804).
      sketchDimensionStepLimit(d->type, false), !named.isEmpty());
  m_editorDimension = id;
  if (!exact.isEmpty()) {
    setEditorExact(rounded, exact);
  }
  // A radius or diameter: the R/Ø switch (mitcad#3213), whose value shown
  // is what the switch will make of it; switched back, the text it opened
  // with.
  if (d->type == QStringLiteral("radius") || wasDiameter) {
    bool own = false;
    if (!d->driven) {
      try {
        for (const QJsonValue& value : m_host.queryArray(QStringLiteral("parameters"))) {
          const QJsonObject p = value.toObject();
          if (p.value(QStringLiteral("name")).toString() == d->parameter) {
            own = p.value(QStringLiteral("kind")).toString() == QStringLiteral("model") &&
                  p.value(QStringLiteral("owner")).toString() == m_uid;
            break;
          }
        }
      } catch (const std::exception& e) {
        qDebug().noquote() << QStringLiteral("Parameter of %1 not read: %2").arg(id, logname::text(errorText(e)));
      }
    }
    const DimensionData shown = *d;
    const QString prefix = named.isEmpty() ? QString() : QStringLiteral("%1 = ").arg(named);
    const double scale = m_unitScale;
    const NumberStyle decimals = m_lengthStyle;
    addEditorSizeSwitch(wasDiameter, [shown, text, prefix, own, scale, decimals, wasDiameter](bool diameter) {
      return diameter == wasDiameter ? text : prefix + switchedSizeText(shown, diameter, own, scale, decimals);
    });
  }
  // Tolerance… (mitcad#8219), not on the label of an offset without a
  // dimension.
  if (!d->isDerivedOffset()) {
    addEditorTolerance();
  }
  // Its own parameter is offered as kept as a user parameter, which a value
  // that uses it does (mitcad#1535).
  if (ParameterField* field = m_editor ? ParameterField::of(m_editor) : nullptr;
      field != nullptr && !ownParameter(id).isEmpty()) {
    field->setKeepOwn(true);
  }
  // What the dimension is, as its tooltip says (mitcad#231).
  if (m_editor) {
    const QString about = m_overlay->dimensionTooltip(*d);
    m_editor->setToolTip(about + QLatin1Char('\n') + m_editor->toolTip());
    qDebug().noquote() << QStringLiteral("Sketch value editor tooltip: %1").arg(about);
  }
}

void SketchController::noteKeptParameters(const QJsonObject& result) {
  const QJsonArray kept = result.value(QStringLiteral("user_parameters")).toArray();
  if (kept.isEmpty()) {
    return;
  }
  // In plain words (mitcad#1612), each in the interface language
  // (mitcad#5922).
  const QStringList notes =
      mitcad::modelMessages(shownTexts(result, QStringLiteral("notes"), QStringLiteral("note_messages")));
  for (const QJsonValue& value : kept) {
    const QJsonObject k = value.toObject();
    // "Dimension k5: BuckleDiameter kept as a user parameter, now d3", for
    // UI tests.
    qDebug().noquote() << QStringLiteral("Dimension %1: %2 kept as a user parameter, now %3")
                              .arg(k.value(QStringLiteral("dimension")).toString(),
                                   k.value(QStringLiteral("name")).toString(),
                                   k.value(QStringLiteral("parameter")).toString());
  }
  // The model's words: what moved and what the dimension is now.
  notice(notes.join(QStringLiteral("; ")), NoticeLevel::Information);
}

QString SketchController::ownParameter(const QString& id) const {
  const DimensionData* d = m_model.dimension(id);
  // An offset's own parameter stays the offset's, also where its label is no
  // dimension (mitcad#7206).
  if (d == nullptr || d->driven || d->parameter.isEmpty() || d->isDerivedOffset()) {
    return QString();
  }
  // A parameter another dimension of the sketch uses too stays the sketch's.
  for (const DimensionData& other : m_model.dimensions) {
    if (other.id != id && other.parameter == d->parameter) {
      return QString();
    }
  }
  try {
    for (const QJsonValue& value : m_host.queryArray(QStringLiteral("parameters"))) {
      const QJsonObject p = value.toObject();
      if (p.value(QStringLiteral("name")).toString() == d->parameter) {
        const bool own = p.value(QStringLiteral("kind")).toString() == QStringLiteral("model") &&
                         p.value(QStringLiteral("owner")).toString() == m_uid;
        return own ? d->parameter : QString();
      }
    }
  } catch (const std::exception& e) {
    // A job computes the model: nothing to offer now.
    qDebug().noquote() << QStringLiteral("Own parameter of %1 not read: %2").arg(id, logname::text(errorText(e)));
  }
  return QString();
}

void SketchController::keepAsUserParameter(const QString& id) {
  const QString name = ownParameter(id);
  if (name.isEmpty()) {
    return;
  }
  // The bare own name: the parameter moves, the dimension uses it at the
  // same value (reference/core.md, Values).
  SketchOp op(*this);
  QJsonObject cmd = op.command(QStringLiteral("sketch.set_dimension"));
  cmd.insert(QStringLiteral("dimension"), id);
  cmd.insert(QStringLiteral("value"), name);
  QJsonObject result;
  if (!op.run(cmd, &result)) {
    const QString reason = op.error();
    op.rollback();
    error(reason);
    return;
  }
  op.setLabel(tr("Move %1 to User Parameters").arg(name));
  op.commit();
  noteKeptParameters(result);
}

QString SketchController::namedParameter(const QString& id) const {
  const DimensionData* d = m_model.dimension(id);
  if (d == nullptr || d->driven || d->parameter.isEmpty() || isAutomaticName(d->parameter)) {
    return QString();
  }
  // Only the sketch's own: a user parameter the dimension uses keeps its
  // name, which is what the dimension refers to.
  try {
    for (const QJsonValue& value : m_host.queryArray(QStringLiteral("parameters"))) {
      const QJsonObject p = value.toObject();
      if (p.value(QStringLiteral("name")).toString() == d->parameter) {
        const bool own = p.value(QStringLiteral("kind")).toString() == QStringLiteral("model") &&
                         p.value(QStringLiteral("owner")).toString() == m_uid;
        return own ? d->parameter : QString();
      }
    }
  } catch (const std::exception& e) {
    // A job computes the model: the name stays a label for now.
    qDebug().noquote() << QStringLiteral("Named parameter of %1 not read: %2").arg(id, logname::text(errorText(e)));
  }
  return QString();
}

void SketchController::removeDimensionName(const QString& id) {
  const QString name = namedParameter(id);
  if (name.isEmpty()) {
    return;
  }
  SketchOp op(*this);
  QJsonObject removed;
  if (!op.run({{QStringLiteral("cmd"), QStringLiteral("remove_parameter_name")}, {QStringLiteral("name"), name}},
              &removed)) {
    const QString reason = op.error();
    op.rollback();
    error(reason);
    return;
  }
  op.setLabel(tr("Remove Name %1").arg(name));
  op.commit();
  logNameRemoved(id, name, removed);
}

void SketchController::setDimensionDriven(const QString& id, bool driven) {
  const DimensionData* d = m_model.dimension(id);
  if (d == nullptr || d->driven == driven) {
    return;
  }
  // Asked for while a job computes the model (mitcad#2500, GitHub
  // mitcad/Mitcad#706: the menu was open as the job began): after the job,
  // on the dimension as the sketch has it then.
  if (!waitForModel(driven ? QStringLiteral("Make Driven") : QStringLiteral("Make Driving"), [this, id, driven] {
        if (m_model.dimension(id) == nullptr) {
          qInfo().noquote() << QStringLiteral("Dimension %1 not made %2: it was removed while the model computed")
                                   .arg(id, driven ? QStringLiteral("driven") : QStringLiteral("driving"));
          error(tr("The dimension is no longer in the sketch: nothing was changed."));
          return;
        }
        setDimensionDriven(id, driven); // nothing to do when it is so already
      })) {
    return;
  }
  SketchOp op(*this);
  QJsonObject cmd = op.command(QStringLiteral("sketch.set_driven"));
  cmd.insert(QStringLiteral("dimension"), id);
  cmd.insert(QStringLiteral("driven"), driven);
  if (!op.run(cmd)) {
    const QString reason = op.error();
    op.rollback();
    qDebug().noquote() << QStringLiteral("Dimension %1 not made %2: %3")
                              .arg(id, driven ? QStringLiteral("driven") : QStringLiteral("driving"), logname::text(reason));
    error(reason);
    return;
  }
  op.commit();
  const DimensionData* changed = m_model.dimension(id);
  // "Dimension k5 made driven: 50.00", for UI tests.
  qDebug().noquote() << QStringLiteral("Dimension %1 made %2: %3")
                            .arg(id, driven ? QStringLiteral("driven") : QStringLiteral("driving"),
                                 changed != nullptr ? m_overlay->dimensionText(*changed) : QString());
}

void SketchController::setDimensionDiameter(const QString& id, bool diameter) {
  const DimensionData* d = m_model.dimension(id);
  if (d == nullptr || (d->type != QStringLiteral("radius") && d->type != QStringLiteral("diameter")) ||
      (d->type == QStringLiteral("diameter")) == diameter) {
    return;
  }
  // Asked for while a job computes the model (a menu open as it began):
  // after the job, on the dimension as the sketch has it then (as Make
  // Driven, mitcad#2500).
  if (!waitForModel(diameter ? QStringLiteral("Make Diameter") : QStringLiteral("Make Radius"), [this, id, diameter] {
        if (m_model.dimension(id) == nullptr) {
          error(tr("The dimension is no longer in the sketch: nothing was changed."));
          return;
        }
        setDimensionDiameter(id, diameter); // nothing to do when it is so already
      })) {
    return;
  }
  SketchOp op(*this);
  QJsonObject cmd = op.command(QStringLiteral("sketch.set_diameter"));
  cmd.insert(QStringLiteral("dimension"), id);
  cmd.insert(QStringLiteral("diameter"), diameter);
  if (!op.run(cmd)) {
    const QString reason = op.error();
    op.rollback();
    qDebug().noquote() << QStringLiteral("Dimension %1 not made %2: %3")
                              .arg(id, diameter ? QStringLiteral("diameter") : QStringLiteral("radius"), logname::text(reason));
    error(reason);
    return;
  }
  op.commit();
  logSizeSwitch(id, diameter);
}

void SketchController::logSizeSwitch(const QString& id, bool diameter) const {
  const DimensionData* changed = m_model.dimension(id);
  // "Dimension k5 made diameter: Ø20.00 (2 * (base + 2 mm), d2)", for UI
  // tests.
  qDebug().noquote() << QStringLiteral("Dimension %1 made %2: %3 (%4, %5)")
                            .arg(id, diameter ? QStringLiteral("diameter") : QStringLiteral("radius"),
                                 changed != nullptr ? m_overlay->dimensionText(*changed) : QString(),
                                 changed != nullptr ? changed->expression : QString(),
                                 changed != nullptr ? changed->parameter : QString());
}

QString SketchController::splineAt(const QPointF& screen) const {
  const QString id = entityAt(screen, PickCurves);
  const CurveData* c = m_model.curve(id);
  if (c == nullptr || !c->isSpline() || c->reference || m_model.offsetOf(id) != nullptr) {
    return QString();
  }
  return id;
}

bool SketchController::insertSplinePoint(const QString& curve, const QPointF& screen) {
  const CurveData* c = m_model.curve(curve);
  const std::optional<V2> pointer = sketchAt(screen);
  if (c == nullptr || !c->isSpline() || !pointer) {
    return false;
  }
  // The model takes the place on the curve nearest to this one.
  const V2 on = c->curve.nearest(*pointer);
  SketchOp op(*this);
  QJsonObject cmd = op.command(QStringLiteral("sketch.insert_spline_point"));
  cmd.insert(QStringLiteral("curve"), curve);
  cmd.insert(QStringLiteral("at"), xy(on));
  QJsonObject result;
  if (!op.run(cmd, &result)) {
    const QString reason = op.error();
    op.rollback();
    error(tr("Insert Point: %1").arg(reason));
    return false;
  }
  op.commit();
  const QJsonArray made = result.value(QStringLiteral("made")).toArray();
  // "Inserted point p12 into c3 at 20.000,5.000", for UI tests.
  qDebug().noquote() << QStringLiteral("Inserted point %1 into %2 at %3,%4")
                            .arg(made.isEmpty() ? QString() : made.first().toString(), curve)
                            .arg(on.x, 0, 'f', 3)
                            .arg(on.y, 0, 'f', 3);
  return true;
}

QString SketchController::splineOfPoint(const QString& point, bool only) const {
  QString spline;
  for (const CurveData& c : m_model.curves) {
    if (!c.points.contains(point)) {
      continue;
    }
    if (c.isSpline() && m_model.equationOf(c.id) == nullptr && m_model.airfoilOf(c.id) == nullptr &&
        spline.isEmpty()) {
      spline = c.id;
    } else if (only) {
      return QString();
    }
  }
  return spline;
}

bool SketchController::removeSplinePoint(const QString& curve, const QString& point, bool showRefusal) {
  if (m_model.curve(curve) == nullptr || m_model.point(point) == nullptr) {
    return false;
  }
  SketchOp op(*this);
  QJsonObject cmd = op.command(QStringLiteral("sketch.remove_spline_point"));
  cmd.insert(QStringLiteral("curve"), curve);
  cmd.insert(QStringLiteral("point"), point);
  if (!op.run(cmd)) {
    const QString reason = op.error();
    op.rollback();
    // "Remove Point refused: c3 would keep 1 points, …", for UI tests.
    qDebug().noquote() << QStringLiteral("Remove Point refused: %1").arg(logname::text(reason));
    if (showRefusal) {
      error(tr("Remove Point: %1").arg(reason));
    }
    return false;
  }
  m_host.setSelection({});
  op.commit();
  // "Removed point p12 from c3", for UI tests.
  qDebug().noquote() << QStringLiteral("Removed point %1 from %2").arg(point, curve);
  return true;
}

void SketchController::setItemsActive(const QStringList& ids, bool on) {
  if (ids.isEmpty()) {
    return;
  }
  SketchOp op(*this);
  QJsonObject cmd = op.command(QStringLiteral("sketch.set_active"));
  cmd.insert(QStringLiteral("items"), QJsonArray::fromStringList(ids));
  cmd.insert(QStringLiteral("active"), on);
  if (!op.run(cmd)) {
    const QString reason = op.error();
    op.rollback();
    // "Sketch items not activated: k5 cannot be activated: …", for UI tests:
    // the ids in front of a conflict's words, which name none (mitcad#1566).
    const QString listed = ids.join(QStringLiteral(", "));
    qDebug().noquote() << QStringLiteral("Sketch items not %1: %2")
                              .arg(on ? QStringLiteral("activated") : QStringLiteral("deactivated"),
                                   logname::text(reason.startsWith(listed) ? reason : listed + QLatin1Char(' ') + reason));
    error(reason);
    return;
  }
  op.commit();
  // "Sketch items activated: k5", for UI tests.
  qDebug().noquote() << QStringLiteral("Sketch items %1: %2")
                            .arg(on ? QStringLiteral("activated") : QStringLiteral("deactivated"),
                                 ids.join(QStringLiteral(", ")));
}

void SketchController::freePattern(const QString& id) {
  if (id.isEmpty()) {
    return;
  }
  SketchOp op(*this);
  QJsonObject cmd = op.command(QStringLiteral("sketch.remove"));
  cmd.insert(QStringLiteral("items"), QJsonArray{id});
  if (!op.run(cmd)) {
    const QString reason = op.error();
    op.rollback();
    qDebug().noquote() << QStringLiteral("Pattern not freed: %1").arg(logname::text(reason));
    error(reason);
    return;
  }
  op.commit();
  notice(tr("Free Pattern: the pattern's copies are now plain sketch geometry"), NoticeLevel::Information);
  // "Freed pattern k5", for UI tests.
  qDebug().noquote() << QStringLiteral("Freed pattern %1").arg(id);
}

void SketchController::acknowledgeWarnings(bool acknowledged) {
  if (!isActive()) {
    return;
  }
  const QString name = m_model.name;
  // The sketch edit's own path (SketchOp): its undo step, the model-busy
  // and read-only refusals, and the scene, the Timeline, the Browser and
  // the warnings badge refreshed from the model afterwards.
  SketchOp op(*this);
  const QJsonObject cmd{{QStringLiteral("cmd"), QStringLiteral("acknowledge_warnings")},
                        {QStringLiteral("uids"), QJsonArray{m_uid}},
                        {QStringLiteral("acknowledged"), acknowledged}};
  if (!op.run(cmd)) {
    const QString reason = op.error();
    op.rollback();
    qDebug().noquote() << QStringLiteral("Acknowledge refused: %1").arg(logname::text(reason));
    error(reason);
    return;
  }
  op.commit();
  // "Acknowledged warning of Sketch3 from the Sketch Palette", for UI tests.
  qDebug().noquote() << QStringLiteral("%1 %2 from the Sketch Palette")
                            .arg(acknowledged ? QStringLiteral("Acknowledged warning of")
                                              : QStringLiteral("Showing warning again of"),
                                 name);
}

const TextData* SketchController::selectedText() const {
  const Selection& selection = m_host.selection();
  if (selection.size() != 1) {
    return nullptr;
  }
  return m_model.textOfPick(selection.first());
}

void SketchController::explodeText() {
  const TextData* text = selectedText();
  if (text == nullptr) {
    hint(tr("Explode Text: select a text or a QR code first."));
    return;
  }
  const QString id = text->id;
  SketchOp op(*this);
  QJsonObject cmd = op.command(QStringLiteral("sketch.explode_text"));
  cmd.insert(QStringLiteral("text"), id);
  QJsonObject result;
  if (!op.run(cmd, &result)) {
    const QString reason = op.error();
    op.rollback();
    error(tr("Could not explode the text: %1").arg(reason));
    return;
  }
  m_host.setSelection({});
  op.commit();
  const qsizetype curves = result.value(QStringLiteral("made")).toArray().size();
  // "Exploded text t2 in Sketch1: 46 curves", for UI tests.
  qDebug().noquote() << QStringLiteral("Exploded text %1 in %2: %3 curves").arg(id, m_model.name).arg(curves);
  // Names later features use that no new curve matches, in words.
  const QStringList warnings =
      mitcad::modelMessages(shownTexts(result, QStringLiteral("warnings"), QStringLiteral("warning_messages")));
  if (!warnings.isEmpty()) {
    notice(tr("Explode Text: %1").arg(warnings.join(QStringLiteral("; "))), NoticeLevel::Warning);
  }
}

QStringList SketchController::selectedItems(bool active) const {
  QStringList ids;
  for (const SelectionItem& item : m_host.selection()) {
    if (item.owner != m_uid) {
      continue;
    }
    if (item.kind == SelectKind::SketchConstraint) {
      const ConstraintData* k = m_model.constraint(item.name);
      if (k != nullptr && k->active == active) {
        ids << k->id;
      }
    } else if (item.kind == SelectKind::SketchDimension) {
      const DimensionData* d = m_model.dimension(item.name);
      // Not the label of an offset without a dimension (mitcad#7206): there
      // is nothing to set aside.
      if (d != nullptr && d->active == active && !d->isDerivedOffset()) {
        ids << d->id;
      }
    }
  }
  return ids;
}

// ---------------------------------------------------------------------------
// Options

void SketchController::setConstruction(bool on) {
  if (on != m_construction) {
    m_construction = on;
    qDebug().noquote() << QStringLiteral("Construction mode %1").arg(on ? QStringLiteral("on")
                                                                         : QStringLiteral("off"));
    if (m_tool) {
      // The running tool's cursor follows at once (mitcad#3652).
      m_viewer.setSketchConstruction(on && m_tool->usesConstruction());
    }
    emit optionsChanged();
    emit constructionModeChanged();
    m_overlay->update();
  }
}

void SketchController::setGridSnap(bool on) {
  if (on == m_gridSnap) {
    return;
  }
  m_gridSnap = on;
  emit optionsChanged();
}

void SketchController::setExtensionSnap(bool on) {
  m_snapChoices.forget(QStringLiteral("extension")); // the palette's box has the last word (mitcad#8194)
  if (on == m_extensionSnap) {
    return;
  }
  m_extensionSnap = on;
  qDebug().noquote() << QStringLiteral("Snap to line extensions %1").arg(on ? QStringLiteral("on") : QStringLiteral("off"));
  if (!on) {
    m_dwellTimer.stop();
    releaseAcquired(QStringLiteral("Snap to line extensions turned off"));
  }
  emit optionsChanged();
  m_overlay->update();
}

void SketchController::setPointAlignment(bool on) {
  if (on == m_pointAlignment) {
    return;
  }
  saveSnapToPointAlignment(on);
  followPointAlignment(on);
}

void SketchController::followPointAlignment(bool on) {
  if (on == m_pointAlignment) {
    return;
  }
  m_pointAlignment = on;
  qDebug().noquote() << QStringLiteral("Snap to point alignment %1")
                            .arg(on ? QStringLiteral("on") : QStringLiteral("off"));
  if (!on) {
    releaseAlignPoints(QStringLiteral("Snap to point alignment turned off"));
    placeFields(); // back where their marks were (mitcad#7600)
    if (!m_extensionSnap) {
      m_dwellTimer.stop();
    }
  }
  emit optionsChanged();
  m_overlay->update();
}

void SketchController::flashConstraints(const QStringList& ids) {
  if (ids.isEmpty()) {
    return;
  }
  m_flashed = ids;
  // For UI tests: what the view draws highlighted for 500 ms.
  qDebug().noquote() << QStringLiteral("Sketch constraints highlighted: %1").arg(ids.join(QLatin1Char(' ')));
  m_flashTimer.start();
  m_overlay->update();
}

void SketchController::restartDwell(const QPointF& position, Qt::KeyboardModifiers modifiers) {
  // The key chosen in Preferences (Pause alignment hints with, mitcad#4771)
  // pauses the hints; a Pointer move gesture of the other key moves the
  // view, and the pointer does not rest on the sketch meanwhile.
  if (!m_tool || !m_tool->snaps() || !(objectSnapRuns(QStringLiteral("extension")) || m_pointAlignment) || m_dragging ||
      pausesAlignmentHints(modifiers) || m_viewer.pointerMoveAction() != NavigationAction::None) {
    m_dwellTimer.stop();
    return;
  }
  // Moving within a few pixels of where the pointer came to rest keeps the
  // dwell going.
  constexpr double kDwellPixels = 3.0;
  if (m_dwellTimer.isActive() && screenDistance(position, m_dwellAt) <= kDwellPixels) {
    return;
  }
  m_dwellAt = position;
  m_dwellTimer.start();
}

void SketchController::acquireAtDwell() {
  const bool extensions = objectSnapRuns(QStringLiteral("extension")); // mitcad#8194
  if (!isActive() || !m_tool || !m_tool->snaps() || !(extensions || m_pointAlignment) || m_dragging || m_editor ||
      pausesAlignmentHints(QGuiApplication::keyboardModifiers()) ||
      m_viewer.pointerMoveAction() != NavigationAction::None) {
    return;
  }
  // The line the pointer rests on: snapped onto a line of the sketch
  // (projected ones too), away from its points, middle and crossings, and
  // not onto an extension or an axis. The last place the pointer was
  // moved to, also when a posted move left the view at once (the Windows
  // UI tests in session 0).
  updateCursor(m_cursor);
  if (!m_cursorValid) {
    return;
  }
  const Snap under = m_snap;
  // A point of the sketch (an end, a centre, a Point, a projected point)
  // or the origin, for its alignment guides (mitcad#4282); the midpoint of
  // a line or an arc of the sketch too (mitcad#5755), by its midpoint id,
  // which the Horizontal and Vertical of two points take.
  const bool atMidpoint = under.kind == Snap::Kind::Midpoint && m_model.isMidpoint(SketchModel::midpointId(under.curve));
  if (m_pointAlignment && (under.atPoint() || under.kind == Snap::Kind::Origin || atMidpoint)) {
    const QString point = atMidpoint             ? SketchModel::midpointId(under.curve)
                          : under.point.isEmpty() ? originPick()
                                                  : under.point;
    // For UI tests, with the point's id; the view marks it.
    if (m_alignPoints.removeAll(point) > 0) {
      qDebug().noquote() << QStringLiteral("Sketch point %1 released").arg(point);
    } else {
      if (m_alignPoints.size() >= 2) {
        const QString oldest = m_alignPoints.takeFirst();
        qDebug().noquote() << QStringLiteral("Sketch point %1 dropped: a third point acquired").arg(oldest);
      }
      m_alignPoints << point;
      // Preferences › Sketch › Snap to alignment guides off (mitcad#5755):
      // the guides are only shown.
      qDebug().noquote() << QStringLiteral("Sketch point %1 acquired: its alignment guides %2")
                                .arg(point, snapToAlignmentGuides() ? QStringLiteral("snap") : QStringLiteral("show"));
    }
    updateCursor(m_cursor);
    if (m_cursorValid) {
      moveTool();
    }
    placeFields();
    m_overlay->update();
    return;
  }
  // With Nearest unchecked in the Object snap menu (mitcad#8194) nothing
  // snaps along the line, and its extension still runs.
  QString rested;
  if (extensions && under.kind == Snap::Kind::OnCurve && under.axis.isEmpty() && !under.onExtension() &&
      !under.aligned()) {
    rested = under.curve;
  } else if (extensions && !under.onGeometry() && !objectSnapRuns(QStringLiteral("nearest"))) {
    rested = entityAt(m_cursor, PickCurves);
  }
  const CurveData* line = rested.isEmpty() ? nullptr : m_model.curve(rested);
  if (line == nullptr || !line->isLine() || !line->axis.isEmpty()) {
    return;
  }
  // For UI tests, with the line's id; the view shows the acquisition by a
  // mark on the line and the guides of its extension.
  if (m_acquired.removeAll(line->id) > 0) {
    qDebug().noquote() << QStringLiteral("Sketch line %1 released").arg(line->id);
  } else {
    if (m_acquired.size() >= 2) {
      const QString oldest = m_acquired.takeFirst();
      qDebug().noquote() << QStringLiteral("Sketch line %1 dropped: a third line acquired").arg(oldest);
    }
    m_acquired << line->id;
    qDebug().noquote() << QStringLiteral("Sketch line %1 acquired: its extension snaps").arg(line->id);
  }
  // Snapped again with the lines acquired now.
  updateCursor(m_cursor);
  if (m_cursorValid) {
    moveTool();
  }
  placeFields();
  m_overlay->update();
}

void SketchController::releaseAlignPoints(const QString& why) {
  if (m_alignPoints.isEmpty()) {
    return;
  }
  qDebug().noquote() << QStringLiteral("Sketch points released (%1): %2")
                            .arg(why, m_alignPoints.join(QLatin1Char(' ')));
  m_alignPoints.clear();
  m_overlay->update();
}

SketchController::ToolProgress SketchController::toolProgress() const {
  ToolProgress progress;
  progress.held = m_tool ? m_tool->pointsHeld() : 0;
  progress.committed = m_actionsCommitted;
  return progress;
}

bool SketchController::pointTaken(const ToolProgress& before) const {
  return m_actionsCommitted != before.committed || (m_tool && m_tool->pointsHeld() > before.held);
}

void SketchController::releaseAlignPointsAfter(const ToolProgress& before, bool onGuide) {
  if (m_alignPoints.isEmpty()) {
    return;
  }
  if (!pointTaken(before)) {
    // For UI tests.
    qDebug().noquote() << QStringLiteral("Sketch points kept: no point placed");
    return;
  }
  releaseAlignPoints(onGuide ? QStringLiteral("a point placed on a guide") : QStringLiteral("a point placed"));
}

void SketchController::releaseGoneAlignPoints() {
  QStringList kept;
  const QStringList acquired = m_alignPoints;
  for (const QString& id : acquired) {
    if (id == originPick() || m_model.pointAt(id).has_value()) {
      kept << id;
    } else {
      // For UI tests: no guide is left from a point that is gone.
      qDebug().noquote() << QStringLiteral("Sketch point %1 released: the sketch no longer has it").arg(id);
    }
  }
  m_alignPoints = kept;
}

void SketchController::releaseAcquired(const QString& why) {
  if (m_acquired.isEmpty()) {
    return;
  }
  qDebug().noquote() << QStringLiteral("Sketch lines released (%1): %2").arg(why, m_acquired.join(QLatin1Char(' ')));
  m_acquired.clear();
  m_overlay->update();
}

void SketchController::setShowDimensions(bool on) {
  if (on == m_showDimensions) {
    return;
  }
  // Saved, so that the next start opens with it too (mitcad#5365), from
  // the palette's box, A and a double-click on a shown dimension alike.
  saveShowSketchDimensions(on);
  // For UI tests.
  qDebug().noquote() << QStringLiteral("Show dimensions %1").arg(on ? QStringLiteral("on") : QStringLiteral("off"));
  // Every document window follows it, as Show axes (mitcad#4630).
  for (SketchController* controller : liveControllers()) {
    if (controller != this) {
      controller->applyShowDimensions(on);
    }
  }
  applyShowDimensions(on);
}

void SketchController::applyShowDimensions(bool on) {
  if (on == m_showDimensions) {
    return;
  }
  m_showDimensions = on;
  emit optionsChanged();
  m_overlay->update();
}

void SketchController::setShowConstraints(bool on) {
  if (on == m_showConstraints) {
    return;
  }
  // Saved for the next start (mitcad#5365), as Show dimensions.
  saveShowSketchConstraints(on);
  // For UI tests.
  qDebug().noquote() << QStringLiteral("Show constraints %1").arg(on ? QStringLiteral("on") : QStringLiteral("off"));
  for (SketchController* controller : liveControllers()) {
    if (controller != this) {
      controller->applyShowConstraints(on);
    }
  }
  applyShowConstraints(on);
}

void SketchController::applyShowConstraints(bool on) {
  if (on == m_showConstraints) {
    return;
  }
  m_showConstraints = on;
  emit optionsChanged();
  m_overlay->update();
  if (isActive()) {
    logSymbols(); // none drawn while off, the filter's while on (mitcad#3239)
  }
}

void SketchController::setShowPoints(bool on) {
  if (on == m_showPoints) {
    return;
  }
  // For the rest of the session only: Preferences › Sketch › Show sketch
  // points is what is saved (mitcad#3625).
  setSessionShowPoints(on);
  // For UI tests (mitcad#1705).
  qDebug().noquote() << QStringLiteral("Show points %1").arg(on ? QStringLiteral("on") : QStringLiteral("off"));
  // Every document window follows it (mitcad#1764).
  for (SketchController* controller : liveControllers()) {
    if (controller != this) {
      controller->applyShowPoints(on);
    }
  }
  applyShowPoints(on);
}

void SketchController::applyShowPoints(bool on) {
  if (on == m_showPoints) {
    return;
  }
  m_showPoints = on;
  // Every shown sketch's points, the edited one's, finished ones' and 3D
  // sketches' (mitcad#1764, mitcad#3625).
  m_viewer.setSketchPointsHidden(!on);
  emit optionsChanged();
  m_overlay->update();
  // The markers over a selected curve's highlight come and go with them.
  m_overlay->logHighlights();
}

void SketchController::setShowAxes(bool on) {
  if (on == m_showAxes) {
    return;
  }
  // Saved, so that the next start opens with it too (mitcad#4630).
  saveShowSketchAxes(on);
  // For UI tests.
  qDebug().noquote() << QStringLiteral("Show axes %1").arg(on ? QStringLiteral("on") : QStringLiteral("off"));
  // Every document window follows it, as Show points (mitcad#1764).
  for (SketchController* controller : liveControllers()) {
    if (controller != this) {
      controller->applyShowAxes(on);
    }
  }
  applyShowAxes(on);
}

void SketchController::applyShowAxes(bool on) {
  if (on == m_showAxes) {
    return;
  }
  m_showAxes = on;
  emit optionsChanged();
  m_overlay->update();
  // "Sketch axes drawn:" says the lines are hidden or drawn again.
  m_overlay->logAxes();
}

void SketchController::setKeptCurvatureComb(const SketchCurvatureComb& kept) {
  if (kept == m_keptComb) {
    return;
  }
  m_keptComb = kept;
  // For UI tests (mitcad#5804).
  qDebug().noquote() << (kept.empty() ? QStringLiteral("Sketch kept curvature comb: none")
                                      : QStringLiteral("Sketch kept curvature comb %1: %2")
                                            .arg(kept.name, kept.curves.join(QLatin1Char(' '))));
  m_combScale = 0.0;
  updateCurvatureComb();
  m_overlay->update();
}

void SketchController::refreshCurvatureComb() {
  // A new scale is the comb's own, not one a drag keeps.
  m_combScale = 0.0;
  updateCurvatureComb();
  m_overlay->update();
}

void SketchController::setPreviewCurvatureComb(const QStringList& curves) {
  if (curves == m_previewComb) {
    return;
  }
  m_previewComb = curves;
  // For UI tests (mitcad#4133).
  qDebug().noquote() << QStringLiteral("Preview curvature comb %1")
                            .arg(curves.isEmpty() ? QStringLiteral("off") : curves.join(QLatin1Char(' ')));
  m_combScale = 0.0;
  updateCurvatureComb();
  m_overlay->update();
}

void SketchController::updateCurvatureComb() {
  if (!curvatureCombShown() || !isActive()) {
    if (!m_comb.empty() || m_comb.answered > 0 || !m_combLogged.isEmpty()) {
      m_comb = CurvatureCombDrawing();
      m_combLogged.clear();
    }
    m_combScale = 0.0;
    return;
  }
  // A command's previewed curves (mitcad#4133) with the Density and Scale
  // last used; else the kept analysis' curves of this sketch with its own
  // Density, Scale and Radius Limit (mitcad#5804).
  const bool preview = !m_previewComb.isEmpty();
  const QStringList chosen = preview ? m_previewComb : m_keptComb.curves;
  const CurvatureCombSettings settings = preview ? CurvatureCombSettings::load() : m_keptComb.settings;
  const std::optional<double> limit =
      !preview && m_keptComb.limit > 0.0 ? std::optional<double>(m_keptComb.limit) : std::nullopt;
  // Each curve as the sketch query gave it: the model combs that geometry
  // without solving the sketch again (a drag's step's too).
  QHash<QString, QJsonObject> geometry;
  for (const QJsonValue& value : m_combSketch.value(QStringLiteral("entities")).toArray()) {
    const QJsonObject entity = value.toObject();
    const QJsonObject shape = entity.value(QStringLiteral("geometry")).toObject();
    if (!shape.isEmpty()) {
      geometry.insert(entity.value(QStringLiteral("id")).toString(), shape);
    }
  }
  QJsonArray items;
  QStringList combed;
  for (const QString& id : chosen) {
    if (!geometry.contains(id) || combed.contains(id)) {
      continue; // a curve no longer in the sketch
    }
    items.append(QJsonObject{{QStringLiteral("geometry"), geometry.value(id)}});
    combed << id;
  }
  const bool dragging = draggingGeometry();
  CurvatureCombDrawing comb;
  if (!items.isEmpty()) {
    // A drag keeps the scale it started with, so that the teeth grow and
    // shrink with the curvature instead of the longest staying as long.
    const std::optional<double> scale =
        dragging && m_combScale > 0.0 ? std::optional<double>(m_combScale) : std::nullopt;
    try {
      comb = curvatureCombDrawing(m_host.queryObject(curvatureCombQuery(items, settings, scale, false, limit)));
    } catch (const std::exception& e) {
      qWarning().noquote() << QStringLiteral("Curvature comb: %1").arg(logname::text(QString::fromUtf8(e.what())));
    }
  }
  if (!dragging) {
    m_combScale = comb.scale;
  }
  m_comb = comb;
  const QString log = QStringLiteral("Sketch curvature comb%1: %2: %3")
                          .arg(dragging ? QStringLiteral(" (dragging)") : QString(),
                               combed.isEmpty() ? QStringLiteral("no curve") : combed.join(QLatin1Char(' ')),
                               curvatureCombLog(comb));
  if (log != m_combLogged) {
    m_combLogged = log;
    qDebug().noquote() << log;
  }
}

void SketchController::setShowProfiles(bool on) {
  if (on == m_showProfiles) {
    return;
  }
  m_showProfiles = on;
  // For UI tests (mitcad#1670): the palette's choice for this sketch.
  qDebug().noquote() << QStringLiteral("Show profiles %1").arg(on ? QStringLiteral("on") : QStringLiteral("off"));
  emit optionsChanged();
  m_host.refreshScene();
}

void SketchController::setShowOpenEnds(bool on) {
  if (on == m_showOpenEnds) {
    return;
  }
  // Saved, so that the next edit and the next start open with it too
  // (mitcad#6296).
  saveShowSketchOpenEnds(on);
  // For UI tests (mitcad#5753): the palette's choice, with the open ends it
  // shows.
  qDebug().noquote() << QStringLiteral("Show Open Ends %1, %2 open ends")
                            .arg(on ? QStringLiteral("on") : QStringLiteral("off"))
                            .arg(static_cast<qulonglong>(m_model.openEnds.size()));
  // Every document window follows it, as Show axes (mitcad#4630).
  for (SketchController* controller : liveControllers()) {
    if (controller != this) {
      controller->applyShowOpenEnds(on);
    }
  }
  applyShowOpenEnds(on);
}

void SketchController::applyShowOpenEnds(bool on) {
  if (on == m_showOpenEnds) {
    return;
  }
  m_showOpenEnds = on;
  emit optionsChanged();
  m_overlay->update();
}

void SketchController::setShowUnconstrained(bool on) {
  if (on == m_showUnconstrained) {
    return;
  }
  m_showUnconstrained = on;
  // For UI tests (mitcad#5804): the palette's choice for this edit, with
  // what it highlights now.
  const QStringList ids = unconstrainedEntities();
  qDebug().noquote() << QStringLiteral("Show Unconstrained highlight %1: %2")
                            .arg(on ? QStringLiteral("on") : QStringLiteral("off"),
                                 ids.isEmpty() ? QStringLiteral("none") : ids.join(QStringLiteral(", ")));
  emit optionsChanged();
  m_overlay->update();
  m_overlay->logHighlights();
}

void SketchController::setHideAbove(bool on) {
  if (on == m_hideAbove) {
    return;
  }
  m_hideAbove = on;
  qDebug().noquote() << QStringLiteral("Hide Above Sketch %1").arg(on ? QStringLiteral("on") : QStringLiteral("off"));
  emit optionsChanged();
  m_host.refreshScene();
}

void SketchController::setBodyLook(BodyLook look) {
  if (look == m_bodyLook || (look != BodyLook::Usual && !isActive())) {
    return;
  }
  m_bodyLook = look;
  // For UI tests (mitcad#3236).
  const QString line = look == BodyLook::Hidden  ? QStringLiteral("hidden")
                       : look == BodyLook::Faded ? QStringLiteral("faded %1%").arg(fadeBodiesPercent())
                                                 : QStringLiteral("usual");
  qDebug().noquote() << QStringLiteral("Sketch bodies: %1").arg(line);
  // A hover or a snap on a body that is gone now.
  if (look == BodyLook::Hidden) {
    m_snap = Snap();
    if (!m_hover.isEmpty() && m_body.item(m_hover) != nullptr) {
      setHover(QString());
    }
  }
  emit optionsChanged();
  emit bodyLookChanged();
  if (m_tool && m_cursorValid) {
    // Where the pointer is, with the snaps the bodies give now; the tool
    // and what it has drawn stay.
    updateCursor(m_cursor);
    moveTool();
  }
  m_overlay->update();
}

void SketchController::toggleBodiesHidden() {
  setBodyLook(m_bodyLook == BodyLook::Hidden ? BodyLook::Usual : BodyLook::Hidden);
}

void SketchController::toggleBodiesFaded() {
  setBodyLook(m_bodyLook == BodyLook::Faded ? BodyLook::Usual : BodyLook::Faded);
}

void SketchController::setDimensionTextMode(DimensionText mode) {
  // Saved as Preferences › Sketch › Dimension text (mitcad#5804): every
  // open sketch follows (followDimensionText), this one too.
  saveDimensionText(static_cast<DimensionTextChoice>(mode));
  followDimensionText();
}

void SketchController::followDimensionText() {
  const auto mode = static_cast<DimensionText>(dimensionText());
  if (mode == m_dimensionText) {
    return;
  }
  m_dimensionText = mode;
  qDebug().noquote() << QStringLiteral("Dimension text %1").arg(dimensionTextId(dimensionText()));
  emit optionsChanged();
  m_overlay->update();
  logDimensionTexts();
}

void SketchController::logDimensionTexts() const {
  QStringList texts;
  for (const DimensionData& d : m_model.dimensions) {
    texts << QStringLiteral("%1 %2").arg(d.id, m_overlay->dimensionText(d));
  }
  qDebug().noquote() << QStringLiteral("Dimension texts: %1").arg(texts.join(QStringLiteral(", ")));
}

void SketchController::showDimensionTooltip(const QString& dimension, const QPointF& at, const QRectF& area) {
  if (dimension == m_tooltipDimension) {
    return;
  }
  m_tooltipDimension = dimension;
  const DimensionData* d = dimension.isEmpty() ? nullptr : m_model.dimension(dimension);
  // An inactive constraint says why it is not applied (mitcad#721).
  const ConstraintData* k = d != nullptr || dimension.isEmpty() ? nullptr : m_model.constraint(dimension);
  // A joint's Coincident symbol (mitcad#5551) says what Delete does.
  const bool joint = d == nullptr && k == nullptr && m_model.joint(jointPoint(dimension)) != nullptr;
  const QString text = d != nullptr   ? m_overlay->dimensionTooltip(*d)
                       : k != nullptr ? SketchOverlay::inactiveTooltip(k->active, k->inactiveReason)
                       : joint        ? tr("Coincident: the curves share this point; Delete separates them")
                                      : QString();
  if (text.isEmpty()) {
    QToolTip::hideText();
    return;
  }
  // Closed once the pointer leaves the text or the symbol, and never in
  // the way of a click (mitcad#4105).
  showViewToolTip(m_viewer.viewWidget().mapToGlobal(at.toPoint()), text, &m_viewer.viewWidget(), area.toAlignedRect());
  qDebug().noquote() << QStringLiteral("%1 tooltip %2: %3")
                            .arg(d != nullptr ? QStringLiteral("Dimension") : QStringLiteral("Constraint"),
                                 dimension, text);
}

// ---------------------------------------------------------------------------
// Auto constraints (mitcad#189)

namespace {

// A line, circle or arc of the sketch as the auto constraints see it.
std::optional<AutoEntity> autoEntity(const SketchModel& model, const QString& id) {
  const CurveData* c = model.curve(id);
  if (c == nullptr) {
    return std::nullopt;
  }
  AutoEntity entity;
  entity.id = id;
  if (c->isLine()) {
    entity.kind = AutoKind::Line;
    entity.a = c->curve.a;
    entity.b = c->curve.b;
  } else if (c->isCircular()) {
    entity.kind = AutoKind::Circular;
    entity.center = c->curve.center;
    entity.radius = c->curve.radius;
    entity.centerPoint = c->center;
  } else {
    return std::nullopt;
  }
  return entity;
}

} // namespace

void SketchController::setAutoLink(AutoConstraintSession::Link link) {
  if (link == m_auto.link()) {
    return;
  }
  m_auto.setLink(link);
  qDebug().noquote() << QStringLiteral("Auto constraint link: %1")
                            .arg(link == AutoConstraintSession::Link::First ? QStringLiteral("first")
                                                                            : QStringLiteral("last"));
  emit autoConstraintsChanged();
  m_overlay->update();
}

void SketchController::setAutoConstraint(const QString& type, bool on) {
  if (!m_auto.setChecked(type, on)) {
    return;
  }
  const QStringList checked = m_auto.checkedTypes();
  qDebug().noquote() << QStringLiteral("Auto constraint %1: %2 (checked: %3)")
                            .arg(type, on ? QStringLiteral("on") : QStringLiteral("off"),
                                 checked.isEmpty() ? QStringLiteral("none") : checked.join(QStringLiteral(", ")));
  emit autoConstraintsChanged();
  // The preview of the entity being drawn follows the choice.
  if (m_tool && m_cursorValid) {
    moveTool();
  }
  m_overlay->update();
}

QString SketchController::autoReference() const {
  if (m_auto.kind() == AutoKind::None) {
    return {};
  }
  return m_auto.reference([this](const QString& id) { return m_model.curve(id) != nullptr; });
}

bool SketchController::autoConstraintsShown() const {
  return m_tool && m_auto.kind() != AutoKind::None && !autoReference().isEmpty();
}

std::optional<AutoPlan> SketchController::autoPlan() const {
  const QStringList types = m_auto.checkedTypes();
  if (types.isEmpty()) {
    return std::nullopt;
  }
  const QString id = autoReference();
  const auto reference = autoEntity(m_model, id);
  if (!reference) {
    return std::nullopt;
  }
  if (id != m_autoTarget) {
    m_autoTarget = id;
    qDebug().noquote() << QStringLiteral("Auto constraint target %1").arg(id);
  }
  return AutoPlan{*reference, types};
}

void SketchController::setAutoHover(bool on) {
  if (on == m_autoHover) {
    return;
  }
  m_autoHover = on;
  const QString reference = autoReference();
  if (!reference.isEmpty()) {
    qDebug().noquote() << (on ? QStringLiteral("Auto constraint reference highlighted: %1").arg(reference)
                              : QStringLiteral("Auto constraint reference highlight off"));
  }
  m_overlay->update();
}

bool SketchController::applyAutoConstraints(SketchOp& op, const QString& made, const QString& what) {
  const QStringList types = m_auto.checkedTypes();
  if (types.isEmpty() || made.isEmpty()) {
    return true;
  }
  const SketchModel& model = op.model();
  // The new entity may have the id of one undo took back: that one is
  // not the reference.
  const QString id = m_auto.reference(
      [&model, &made](const QString& entity) { return entity != made && model.curve(entity) != nullptr; });
  if (id.isEmpty()) {
    return true;
  }
  const auto reference = autoEntity(model, id);
  const auto entity = autoEntity(model, made);
  if (!reference || !entity) {
    return true;
  }
  QStringList failures;
  for (const QString& type : types) {
    const QString label = autoConstraintLabel(type);
    if (autoConstraintShared(type, *reference, *entity)) {
      qDebug().noquote() << QStringLiteral("Auto constraint %1 on %2, %3: one centre point").arg(type, id, made);
      continue;
    }
    const QJsonObject definition = autoConstraintDefinition(type, *reference, *entity);
    if (definition.isEmpty()) {
      failures << tr("%1: %2 and %3 do not take it").arg(label, id, made);
      qDebug().noquote() << QStringLiteral("Auto constraint %1 on %2, %3 does not fit").arg(type, id, made);
      continue;
    }
    QJsonObject cmd = op.command(QStringLiteral("sketch.add_constraint"));
    cmd.insert(QStringLiteral("constraint"), definition);
    QJsonObject result;
    if (op.run(cmd, &result)) {
      qDebug().noquote() << QStringLiteral("Auto constraint %1 %2 on %3, %4")
                                .arg(definition.value(QStringLiteral("type")).toString(),
                                     result.value(QStringLiteral("constraints")).toArray().first().toString(), id,
                                     made);
    } else {
      failures << QStringLiteral("%1: %2").arg(label, op.error());
      qDebug().noquote() << QStringLiteral("Auto constraint %1 on %2, %3 refused: %4")
                                .arg(type, id, made, logname::text(op.error()));
    }
  }
  if (failures.isEmpty()) {
    return true;
  }
  // The new entity is shown while the user decides.
  op.model();
  m_overlay->update();
  qDebug().noquote() << QStringLiteral("Auto constraint dialog: %1").arg(failures.join(QStringLiteral("; ")));
  QMessageBox box(QMessageBox::Warning, tr("Auto Constraint"),
                  tr("These auto constraints could not be added to the new %1:\n\n%2\n\n"
                     "Accept keeps the %1 without them; Cancel takes it back.")
                      .arg(what, failures.join(QLatin1Char('\n'))),
                  QMessageBox::Cancel, m_viewer.viewWidget().window());
  QPushButton* accept = box.addButton(tr("Accept"), QMessageBox::AcceptRole);
  box.setDefaultButton(accept);
  box.setEscapeButton(QMessageBox::Cancel);
  prepareModal(&box);
  execDialog(&box);
  const bool accepted = box.clickedButton() == accept;
  qDebug().noquote() << (accepted ? QStringLiteral("Auto constraint accepted: %1 kept without them").arg(made)
                                  : QStringLiteral("Auto constraint cancelled: %1 taken back").arg(made));
  return accepted;
}

void SketchController::recordAutoEntity(const QString& made) {
  if (m_auto.kind() == AutoKind::None || made.isEmpty()) {
    return;
  }
  m_auto.record(made, [this](const QString& id) { return m_model.curve(id) != nullptr; });
  qDebug().noquote() << QStringLiteral("Auto constraint entities: %1").arg(m_auto.entities().join(QStringLiteral(", ")));
  emit autoConstraintsChanged();
}

// ---------------------------------------------------------------------------
// View

QPointF SketchController::toScreen(const V2& p) const {
  // On a sketch's curved face where it has one (mitcad#1768).
  return m_viewer.toWidgetF(m_model.place(p));
}

QPointF SketchController::toScreen(const V2& p, double height) const {
  const gp_Pnt on = m_model.place(p);
  return m_viewer.toWidgetF(on.Translated(gp_Vec(m_model.normalAt(p)) * height));
}

QPolygonF SketchController::screenPath(const std::vector<V2>& points, bool closed) const {
  QPolygonF path;
  if (m_model.surface) {
    // Bent with the face (mitcad#1768): a straight piece in the sketch is
    // an arc or a helix on it.
    for (const V2& p : densified(points, m_model.surface->step(), closed)) {
      path << toScreen(p);
    }
    return path;
  }
  for (const V2& p : points) {
    path << toScreen(p);
  }
  if (closed && !path.isEmpty()) {
    path << path.first();
  }
  return path;
}

std::vector<QPolygonF> SketchController::screenPieces(const std::vector<V2>& points, bool closed) const {
  if (!m_viewer.leavesPartsOut() || points.size() < 2) {
    return {screenPath(points, closed)};
  }
  std::vector<QPolygonF> pieces;
  // Whether the last piece ends where the next span starts.
  bool running = false;
  const std::size_t spans = closed ? points.size() : points.size() - 1;
  for (std::size_t i = 0; i < spans; ++i) {
    const V2& from = points[i];
    const V2& to = points[(i + 1) % points.size()];
    bool reachesEnd = false;
    for (const auto& [start, end] : m_viewer.shownParts(m_model.place(from), m_model.place(to))) {
      if (!running || start > 0.0) {
        pieces.emplace_back();
        pieces.back() << toScreen(from + (to - from) * start);
      }
      pieces.back() << toScreen(from + (to - from) * end);
      reachesEnd = end >= 1.0;
      running = reachesEnd;
    }
    running = reachesEnd;
  }
  return pieces;
}

bool SketchController::leftOut(const V2& p) const {
  return m_viewer.leavesPartsOut() && m_viewer.leavesOut(m_model.place(p));
}

bool SketchController::entityLeftOut(const QString& id) const {
  if (!m_viewer.leavesPartsOut()) {
    return false;
  }
  if (const auto p = m_model.pointAt(id)) {
    return leftOut(*p);
  }
  const CurveData* c = m_model.curve(id);
  return c != nullptr && c->axis.isEmpty() && screenPieces(c->curve.sample(2.0 * pixel())).empty();
}

std::vector<QLineF> SketchController::axisPieces(const QString& axis) const {
  const V2 direction = axis == QStringLiteral("x") ? V2{1.0, 0.0} : V2{0.0, 1.0};
  // Beyond the view on both sides: from the sketch's origin to the farthest
  // corner of what it shows, in the sketch's own millimetres.
  const QWidget& view = m_viewer.viewWidget();
  double reach = 0.0;
  for (const QPointF& corner : {QPointF(0.0, 0.0), QPointF(view.width(), 0.0), QPointF(0.0, view.height()),
                                QPointF(view.width(), view.height())}) {
    if (const auto at = sketchAtF(corner)) {
      reach = std::max(reach, norm(*at));
    }
  }
  std::vector<QLineF> pieces;
  if (reach <= 0.0) {
    return pieces;
  }
  for (const QPolygonF& piece : screenPieces({direction * -reach, direction * reach})) {
    if (piece.size() >= 2) {
      pieces.emplace_back(piece.first(), piece.last());
    }
  }
  return pieces;
}

std::function<QPointF(const V2&)> SketchController::snapPlaces() const {
  if (!m_viewer.leavesPartsOut()) {
    return [this](const V2& p) { return toScreen(p); };
  }
  return [this](const V2& p) {
    constexpr double kNowhere = 1e9;
    return leftOut(p) ? QPointF(kNowhere, kNowhere) : toScreen(p);
  };
}

double SketchController::faceBend() const { return m_model.surface ? m_model.surface->step() : 0.0; }

QPointF SketchController::screenAlong(const V2& direction, double length) const {
  if (m_viewer.leavesPartsOut()) {
    // The same on every side of what is left out (mitcad#6318).
    return m_viewer.stepOnWidget(gp_Vec(m_model.place(V2{}), m_model.place(direction * length)));
  }
  const QPointF origin = toScreen(V2{});
  if (!m_model.surface || length == 0.0) {
    return toScreen(direction * length) - origin;
  }
  const double reach = std::min(std::abs(length), m_model.surface->step());
  return (toScreen(direction * (length > 0.0 ? reach : -reach)) - origin) * (std::abs(length) / reach);
}

std::optional<V2> SketchController::surfaceAt(const QPointF& screen) const {
  // The pointer's ray met with the face by the model's `sketch_surface`
  // query (mitcad#1768): its hit is the sketch point, on the turn of the
  // face nearest to the last one, so that a pointer going on past the far
  // side of a cylinder keeps going on in the sketch. A miss is no place:
  // the tools then take no point there. Asked once per place, camera and
  // sketch revision; never while a job computes the model.
  const auto ray = m_viewer.pointerRay(screen);
  if (!ray) {
    return std::nullopt;
  }
  const QString key = QStringLiteral("%1,%2|%3|%4")
                          .arg(screen.x(), 0, 'f', 3)
                          .arg(screen.y(), 0, 'f', 3)
                          .arg(m_modelRevision)
                          .arg(m_viewer.sketchCameraKey());
  if (const auto known = m_surfaceHits.constFind(key); known != m_surfaceHits.cend()) {
    return *known;
  }
  if (m_host.modelBusy()) {
    return std::nullopt;
  }
  // The ray in the sketch's component's coordinates (mitcad#505).
  gp_Trsf inverse = m_placement;
  inverse.Invert();
  const gp_Pnt origin = ray->first.Transformed(inverse);
  const gp_Dir direction = ray->second.Transformed(inverse);
  QJsonObject request{
      {QStringLiteral("query"), QStringLiteral("sketch_surface")},
      {QStringLiteral("sketch"), m_uid},
      {QStringLiteral("rays"),
       QJsonArray{QJsonObject{{QStringLiteral("origin"), QJsonArray{origin.X(), origin.Y(), origin.Z()}},
                              {QStringLiteral("direction"),
                               QJsonArray{direction.X(), direction.Y(), direction.Z()}}}}}};
  if (m_surfaceAround) {
    request.insert(QStringLiteral("around"), QJsonArray{m_surfaceAround->x, m_surfaceAround->y});
  }
  std::optional<V2> hit;
  try {
    const QJsonObject answer = m_host.queryObject(request);
    const QJsonObject first = answer.value(QStringLiteral("rays")).toArray().at(0).toObject();
    if (first.value(QStringLiteral("hit")).toBool()) {
      const QJsonArray point = first.value(QStringLiteral("point")).toArray();
      hit = V2{point.at(0).toDouble(), point.at(1).toDouble()};
      m_surfaceAround = hit;
    }
  } catch (const std::exception&) {
    return std::nullopt; // the sketch is being taken back; no place
  }
  if (m_surfaceHits.size() > 256) {
    m_surfaceHits.clear();
  }
  m_surfaceHits.insert(key, hit);
  return hit;
}

QPolygonF SketchController::bodyPath(const BodyItem& item) const {
  QPolygonF line;
  for (const BodyItem::Lifted& p : item.path) {
    line << toScreen(p.at, p.height);
  }
  return line;
}

std::optional<V2> SketchController::sketchAt(const QPointF& screen) const {
  if (m_model.surface) {
    return surfaceAt(screen); // on the sketch's curved face (mitcad#1768)
  }
  if (const auto p = m_viewer.sketchPlanePoint(screen)) {
    return V2{p->X(), p->Y()};
  }
  return std::nullopt;
}

std::optional<V2> SketchController::sketchAtF(const QPointF& screen) const {
  if (m_viewer.viewWidget().width() <= 0 || m_viewer.viewWidget().height() <= 0) {
    return std::nullopt;
  }
  if (m_model.surface) {
    return surfaceAt(screen); // on the sketch's curved face (mitcad#1768)
  }
  // Point placement uses OCCT's integer device-pixel convention. Layout
  // and hit distances instead invert toWidgetF's continuous projection,
  // including half-pixel editor centres and odd-sized viewports
  // (SketchView::sketchRayF).
  const auto ray = m_viewer.sketchRayF(screen);
  if (!ray) {
    return std::nullopt;
  }
  const gp_Pnt rayOrigin = ray->first;
  const gp_XYZ direction = ray->second;
  const gp_XYZ normal = m_model.frame.normal().XYZ();
  const double along = direction.Dot(normal);
  if (std::abs(along) < 1e-9) {
    return std::nullopt;
  }
  const gp_XYZ hit = rayOrigin.XYZ() + direction * ((m_model.frame.origin.XYZ() - rayOrigin.XYZ()).Dot(normal) / along);
  return toSketch(m_model.frame, gp_Pnt(hit));
}

double SketchController::lengthScaleOf(const QString& unit) { return unitScale(unit); }

std::optional<V2> SketchController::clickPlace(const QString& curve, const V2& pickedAt) const {
  // The view's pick tolerance (PickContext's 4 px on top of a curve's
  // sensitivity) with a margin, in pixels at the click's zoom.
  constexpr double kMatchPixels = 16.0;
  std::optional<V2> best;
  double bestDistance = std::numeric_limits<double>::max();
  for (const ClickPlace& click : m_clickPlaces) {
    if (click.curve != curve) {
      continue;
    }
    const double d = dist(click.at, pickedAt);
    if (d <= kMatchPixels * click.pixel && d < bestDistance) {
      best = click.at;
      bestDistance = d;
    }
  }
  return best;
}

double SketchController::pixel() const {
  if (m_viewer.leavesPartsOut()) {
    const QPointF x = screenAlong(V2{1.0, 0.0}, 1.0);
    const QPointF y = screenAlong(V2{0.0, 1.0}, 1.0);
    const double perStep = std::max(std::hypot(x.x(), x.y()), std::hypot(y.x(), y.y()));
    return perStep > 1e-9 ? 1.0 / perStep : 1.0;
  }
  const QPointF o = toScreen(V2{});
  const double sx = screenDistance(toScreen(V2{1.0, 0.0}), o);
  const double sy = screenDistance(toScreen(V2{0.0, 1.0}), o);
  const double perMm = std::max(sx, sy);
  return perMm > 1e-9 ? 1.0 / perMm : 1.0;
}

double SketchController::drawnDistance(const Curve2& curve, const QPointF& screen) const {
  double nearest = std::numeric_limits<double>::infinity();
  for (const QPolygonF& piece : screenPieces(curve.sample(2.0 * pixel()))) {
    for (int i = 1; i < piece.size(); ++i) {
      nearest = std::min(nearest, pieceDistance(screen, piece.at(i - 1), piece.at(i)));
    }
  }
  return nearest;
}

QString SketchController::entityAt(const QPointF& screen, unsigned filter) const {
  QString best;
  double bestDistance = std::numeric_limits<double>::max();
  // Body geometry in the plane (mitcad#256) counts as this much further
  // than it is: the sketch's own entity at the same place wins. Body
  // geometry out of the plane (mitcad#866), picked where the view shows it,
  // a little further still: what is in the plane at the same place wins.
  constexpr double kBodyTiePixels = 1.0;
  constexpr double kOutOfPlaneTiePixels = 1.5;
  // The sketch's origin and axes (mitcad#500) count as further still: any
  // entity at the same place wins.
  constexpr double kAxisTiePixels = 2.0;
  // Hidden bodies (mitcad#3236) give nothing to pick.
  const bool body = (filter & PickBody) != 0 && !bodiesHidden();
  const bool axes = (filter & PickAxes) != 0;
  // Projected geometry the Sketch Palette's filter hides (mitcad#3239) is
  // not picked.
  const bool hideProjected = !m_symbolFilter.showsProjected();
  // The points a derived offset computes, left out (mitcad#6428).
  const bool noOffsetPoints = (filter & PickNoOffsetPoints) != 0;
  if (filter & PickPoints) {
    // Separate points at one place, each the end of its own curves (the
    // ends a separated joint leaves at the corner, mitcad#5778): the end
    // of the curve that passes nearest the press wins by more than a
    // pixel, so that a press beside the corner on one curve's side takes
    // that curve's end. Otherwise (a press on the place itself, a lone
    // point there) the first point stays, as before. The curves' distances
    // are measured only where two such points meet.
    // (kSamePlacePixels: OffsetPointPick.hpp.)
    const auto pressed = sketchAtF(screen);
    const auto endCurveDistance = [this, &pressed](const QString& point) {
      double nearest = std::numeric_limits<double>::infinity();
      for (const CurveData& c : m_model.curves) {
        if (pressed && c.axis.isEmpty() && (c.start == point || c.end == point)) {
          nearest = std::min(nearest, c.curve.distanceTo(*pressed));
        }
      }
      return nearest;
    };
    QPointF bestAt;
    std::optional<double> bestCurve;
    for (const PointData& p : m_model.points) {
      // An axis line's far end is not shown (mitcad#500).
      if (!p.axis.isEmpty() || (noOffsetPoints && p.derived) || (hideProjected && projectedEntity(m_model, p.id)) ||
          leftOut(p.at)) {
        continue;
      }
      const QPointF at = toScreen(p.at);
      const double d = screenDistance(at, screen);
      if (d > kPointPixels) {
        continue;
      }
      // For a tool that takes no computed point (mitcad#6424): the sketch's
      // own point held there, picked as any other of the list.
      if ((filter & PickOwnPoints) != 0 && p.derived) {
        const PointData* own = m_model.point(ownPointAt(m_model, p.id));
        if (own != nullptr && !(hideProjected && projectedEntity(m_model, own->id))) {
          continue;
        }
      }
      bool take = d < bestDistance;
      std::optional<double> curve;
      if (!best.isEmpty() && screenDistance(at, bestAt) <= kSamePlacePixels) {
        if (!bestCurve) {
          bestCurve = endCurveDistance(best);
        }
        curve = endCurveDistance(p.id);
        if (std::isfinite(*curve) && std::isfinite(*bestCurve)) {
          take = *curve + pixel() < *bestCurve;
        }
      }
      if (take) {
        best = p.id;
        bestDistance = d;
        bestAt = at;
        bestCurve = curve;
      }
    }
    for (const auto& [id, at] : body ? m_body.points() : std::vector<std::pair<QString, V2>>()) {
      const BodyItem* item = m_body.item(id);
      if (item != nullptr && !item->inPlane) {
        continue; // below: where the view shows it (mitcad#866)
      }
      const double d = screenDistance(toScreen(at), screen);
      if (d <= kPointPixels && d + kBodyTiePixels < bestDistance) {
        best = id;
        bestDistance = d + kBodyTiePixels;
      }
    }
    if (body) {
      outOfPlaneAt(screen, true, kPointPixels, kOutOfPlaneTiePixels, best, bestDistance);
    }
    // The midpoints of lines and arcs (mitcad#3356), as the snaps find
    // them; a point there wins.
    if ((filter & PickMidpoints) != 0) {
      constexpr double kMidpointPixels = 8.0;
      constexpr double kMidpointTiePixels = 0.5;
      for (const CurveData& c : m_model.curves) {
        if (!(c.isLine() || c.isArc()) || !c.axis.isEmpty() || (hideProjected && projectedEntity(m_model, c.id))) {
          continue;
        }
        if (leftOut(c.curve.middle())) {
          continue;
        }
        const double d = screenDistance(toScreen(c.curve.middle()), screen);
        if (d <= kMidpointPixels && d + kMidpointTiePixels < bestDistance) {
          best = SketchModel::midpointId(c.id);
          bestDistance = d + kMidpointTiePixels;
        }
      }
    }
    if (axes && m_model.originPoint().isEmpty() && !leftOut(V2{})) {
      // The origin before anything made its point.
      const double d = screenDistance(toScreen(V2{}), screen);
      if (d <= kPointPixels && d + kAxisTiePixels < bestDistance) {
        best = originPick();
        bestDistance = d + kAxisTiePixels;
      }
    }
    if (!best.isEmpty()) {
      return best;
    }
  }
  if (filter & PickCurves) {
    // Points, out-of-plane items and axes measure distance in toScreen's
    // continuous camera projection. Use its inverse for curves too: the
    // integer OCCT ray can move the hit by a pixel and let a coincident
    // axis win over a body edge despite the deliberate tie priorities.
    const auto raw = sketchAtF(screen);
    if (!raw) {
      return best;
    }
    const double px = pixel();
    // In a view that leaves parts out (mitcad#6318) a curve is hit where
    // its shown pieces are drawn.
    const bool broken = m_viewer.leavesPartsOut();
    for (const CurveData& c : m_model.curves) {
      // An axis's line is the axis across the view, below.
      if (!c.axis.isEmpty() || (hideProjected && projectedEntity(m_model, c.id))) {
        continue;
      }
      const double d = broken ? drawnDistance(c.curve, screen) : c.curve.distanceTo(*raw) / px;
      if (d <= kCurvePixels && d < bestDistance) {
        best = c.id;
        bestDistance = d;
      }
    }
    for (std::size_t i = 0; body && i < m_body.items().size(); ++i) {
      const BodyItem& item = m_body.items()[i];
      if (item.isPoint() || !item.inPlane) {
        continue; // edges out of the plane: below
      }
      double d = item.curve.distanceTo(*raw) / px;
      // On a curved face (mitcad#3324) an edge of the face once around it
      // (an end circle) is laid on one turn of the development: under the
      // pointer also past that turn.
      if (m_model.surface) {
        for (const V2& turned : m_model.surface->turns(*raw)) {
          d = std::min(d, item.curve.distanceTo(turned) / px);
        }
      }
      if (d <= kCurvePixels && d + kBodyTiePixels < bestDistance) {
        best = BodyGeometry::itemId(i);
        bestDistance = d + kBodyTiePixels;
      }
    }
    // Edges out of the plane where the view shows them and in sight
    // (mitcad#866).
    if (body) {
      outOfPlaneAt(screen, false, kCurvePixels, kOutOfPlaneTiePixels, best, bestDistance);
    }
    if (axes) {
      // The axes across the view: the distance from the infinite line, in
      // the view.
      const QPointF origin = toScreen(V2{});
      for (const QString& axis : {QStringLiteral("x"), QStringLiteral("y")}) {
        const V2 direction = axis == QStringLiteral("x") ? V2{1.0, 0.0} : V2{0.0, 1.0};
        std::optional<double> off = axisScreenDistance(screen, origin, screenAlong(direction, 100.0 * px));
        if (broken) {
          off.reset();
          for (const QLineF& piece : axisPieces(axis)) {
            const double d = pieceDistance(screen, piece.p1(), piece.p2());
            off = off ? std::min(*off, d) : d;
          }
        }
        if (!off) {
          continue; // the sketch plane seen edge on
        }
        if (*off <= kCurvePixels && *off + kAxisTiePixels < bestDistance) {
          const QString line = m_model.axisLine(axis);
          best = line.isEmpty() ? axisPick(axis) : line;
          bestDistance = *off + kAxisTiePixels;
        }
      }
    }
  }
  return best;
}

const BodyGeometry& SketchController::bodyGeometry(bool outOfPlane, bool wait) {
  // A drawing sketch (mitcad#5845) lies on no body: nothing of the bodies
  // to pick or snap to.
  if (!isActive() || isDrawingSketch()) {
    return m_body;
  }
  // Queries wait while a job computes the model: the last read until then.
  // One that must read now has a read in the background give way.
  if (wait ? !m_host.modelReadableNow() : m_host.modelBusy()) {
    return m_body;
  }
  bool changed = false;
  const QString geometry = geometryKey();
  const QString outKey = QStringLiteral("%1 %2").arg(m_uid, geometry);
  const QString key = QStringLiteral("%1 %2").arg(outKey).arg(m_toolSession);
  if (key != m_bodyKey) {
    m_bodyKey = key;
    changed = true;
    if (!readInPlane(outKey)) {
      m_bodyKey.clear(); // asked again by the next look
      return m_body;
    }
  }
  // Out of the plane (mitcad#866): the Dimension tool's only, read once
  // while the bodies before the sketch stay as they are (not per tool
  // session, nor per dimension added, mitcad#1646), as the model lists
  // every edge and vertex of the bodies for it: in an assembly of hundreds
  // of bodies, seconds. Read off the UI thread (mitcad#1656): the tool
  // answers at once with the items in the plane and gets the others when
  // they are there (takeOutOfPlane), unless it must have them now.
  const QString readBefore = m_outOfPlaneKey;
  if (outOfPlane && outKey != m_outOfPlaneKey) {
    if (wait) {
      std::vector<BodyItem> items;
      QString error;
      bool taken = false; // not when cancelled, nor while the model computes
      try {
        BodyGeometry read;
        taken = m_host.queryKeepingWindow(
            QStringLiteral("sketch body geometry"), tr("Reading the body edges"), outOfPlaneQuery(),
            [&read](const QJsonValue& answer) { read.load(answer.toArray(), &curveFromJson); });
        for (const BodyItem& item : read.items()) {
          if (!item.inPlane) {
            items.push_back(item);
          }
        }
      } catch (const ModelBusy&) {
        taken = false;
      } catch (const std::exception& e) {
        taken = true;
        error = errorText(e);
      }
      if (taken) {
        takeOutOfPlane(outKey, std::move(items), error, false);
      }
    } else {
      readOutOfPlaneLater(outKey);
    }
  }
  // Read now (waited for, or by a host that reads at once).
  changed = changed || m_outOfPlaneKey != readBefore;
  const bool withOut = outOfPlane && m_outOfPlaneKey == outKey;
  if (changed || withOut != m_bodyOutOfPlane) {
    m_bodyOutOfPlane = withOut;
    setBodyItems();
  }
  return m_body;
}

bool SketchController::readInPlane(const QString& key) {
  if (key != m_inPlaneKey) {
    // Nothing of other bodies is offered while these are read, or when the
    // read is cancelled.
    m_inPlaneKey.clear();
    m_inPlaneItems.clear();
    m_bodyOutOfPlane = false;
    setBodyItems();
    // Waited for with the window's events running (mitcad#7744): on the UI
    // thread, bodies of thousands of spline edges held the window still.
    ScopedTiming timing("sketch plane geometry");
    BodyGeometry read;
    try {
      const bool done = m_host.queryKeepingWindow(
          QStringLiteral("sketch plane geometry"), tr("Reading the body edges in the sketch plane"),
          {{QStringLiteral("query"), QStringLiteral("plane_geometry")}, {QStringLiteral("sketch"), m_uid}},
          [&read](const QJsonValue& answer) { read.load(answer.toArray(), &curveFromJson); });
      if (!isActive() || m_bodyKey.isEmpty()) {
        return false; // left meanwhile
      }
      if (!done) {
        // The tool goes on without them; the next one reads them again.
        qDebug().noquote() << QStringLiteral("Sketch plane geometry not read: canceled");
        return true;
      }
    } catch (const ModelBusy&) {
      return false;
    } catch (const std::exception& e) {
      qDebug().noquote() << QStringLiteral("Sketch plane geometry not read: %1").arg(logname::text(errorText(e)));
      return true;
    }
    m_inPlaneKey = key;
    m_inPlaneItems = read.items();
    m_inPlaneText = QStringLiteral("Sketch plane geometry: %1 edge(s), %2 vertex(es)")
                        .arg(read.edgeCount())
                        .arg(read.vertexCount());
  }
  // For UI tests: what the tools can pick and snap to.
  qDebug().noquote() << m_inPlaneText;
  return true;
}

void SketchController::setBodyItems() {
  std::vector<BodyItem> items = m_inPlaneItems;
  if (m_bodyOutOfPlane) {
    items.insert(items.end(), m_outOfPlaneItems.begin(), m_outOfPlaneItems.end());
  }
  m_body.set(std::move(items));
}

QJsonObject SketchController::outOfPlaneQuery() const {
  return {{QStringLiteral("query"), QStringLiteral("plane_geometry")},
          {QStringLiteral("sketch"), m_uid},
          {QStringLiteral("out_of_plane"), true}};
}

void SketchController::readOutOfPlaneLater(const QString& key) {
  if (m_outOfPlaneReading == key) {
    return; // under way
  }
  m_outOfPlaneReading = key;
  // Read into BodyItems on the model's worker too: a large assembly's answer
  // is over 100 000 items.
  auto items = std::make_shared<std::vector<BodyItem>>();
  const auto read = [items](const QJsonValue& answer) {
    ScopedTiming timing("body geometry load");
    BodyGeometry geometry;
    geometry.load(answer.toArray(), &curveFromJson);
    for (const BodyItem& item : geometry.items()) {
      if (!item.inPlane) {
        items->push_back(item);
      }
    }
  };
  QPointer<SketchController> self(this);
  // A host that reads it at once answers inside the call: the caller then
  // takes the items itself.
  auto inside = std::make_shared<bool>(true);
  const auto done = [self, key, items, inside](bool read, const QString& error) {
    if (!self) {
      return;
    }
    if (self->m_outOfPlaneReading == key) {
      self->m_outOfPlaneReading.clear();
    }
    if (!read && error.isEmpty()) {
      return; // gave way: asked again by the tool's next look
    }
    self->takeOutOfPlane(key, std::move(*items), error, !*inside);
  };
  const bool started = m_host.queryInBackground(outOfPlaneQuery(), read, this, done);
  *inside = false;
  if (!started && m_outOfPlaneReading == key) {
    m_outOfPlaneReading.clear(); // the model computes: asked again later
  }
}

void SketchController::takeOutOfPlane(const QString& key, std::vector<BodyItem> items, const QString& error,
                                      bool later) {
  // Read for another sketch or bodies that changed meanwhile: not these.
  if (!isActive() || m_host.modelBusy() || key != QStringLiteral("%1 %2").arg(m_uid, geometryKey())) {
    return;
  }
  m_outOfPlaneKey = key;
  if (!error.isEmpty()) {
    qDebug().noquote() << QStringLiteral("Sketch body geometry out of the plane not read: %1")
                              .arg(logname::text(error));
  }
  m_outOfPlaneItems = std::move(items);
  qDebug().noquote()
      << QStringLiteral("Sketch body geometry out of the plane: %1 item(s)")
             .arg(static_cast<qulonglong>(m_outOfPlaneItems.size()));
  // Read off the UI thread, after the tool looked: it looks again where
  // the pointer is, and takes them in its next bodyGeometry(true).
  if (later) {
    if (m_tool && m_cursorValid) {
      moveTool();
    }
    m_overlay->update();
    // The section's read waits while this one runs (one job at a time):
    // asked for now (mitcad#2324).
    if (m_tool && m_tool->snaps() && m_tool->bodySnaps()) {
      sectionGeometry();
    }
  }
}

const BodyGeometry& SketchController::sectionGeometry() {
  if (!isActive() || isDrawingSketch() || m_host.modelBusy()) {
    return m_section;
  }
  const QString key = QStringLiteral("%1 %2").arg(m_uid, geometryKey());
  if (key != m_sectionKey) {
    // The bodies changed: nothing of the old section is offered while the
    // new one is read.
    if (!m_section.items().empty()) {
      m_section.clear();
    }
    readSectionLater(key);
  }
  return m_section;
}

void SketchController::readSectionLater(const QString& key) {
  if (m_sectionReading == key) {
    return; // under way
  }
  m_sectionReading = key;
  // Read into BodyItems on the model's worker, as the items out of the
  // plane are (readOutOfPlaneLater).
  auto items = std::make_shared<std::vector<BodyItem>>();
  const auto read = [items](const QJsonValue& answer) {
    BodyGeometry geometry;
    geometry.load(answer.toArray(), &curveFromJson);
    *items = geometry.items();
  };
  QPointer<SketchController> self(this);
  // A host that reads it at once answers inside the call.
  auto inside = std::make_shared<bool>(true);
  const auto done = [self, key, items, inside](bool read, const QString& error) {
    if (!self) {
      return;
    }
    if (self->m_sectionReading == key) {
      self->m_sectionReading.clear();
    }
    if (!read && error.isEmpty()) {
      return; // gave way: asked again by the tool's next look
    }
    self->takeSection(key, std::move(*items), error, !*inside);
  };
  const QJsonObject query{{QStringLiteral("query"), QStringLiteral("plane_geometry")},
                          {QStringLiteral("sketch"), m_uid},
                          {QStringLiteral("section"), true}};
  const bool started = m_host.queryInBackground(query, read, this, done);
  *inside = false;
  if (!started && m_sectionReading == key) {
    m_sectionReading.clear(); // the model computes: asked again later
  }
}

void SketchController::takeSection(const QString& key, std::vector<BodyItem> items, const QString& error,
                                   bool later) {
  // Read for another sketch or bodies that changed meanwhile: not these.
  if (!isActive() || m_host.modelBusy() || key != QStringLiteral("%1 %2").arg(m_uid, geometryKey())) {
    return;
  }
  m_sectionKey = key;
  if (!error.isEmpty()) {
    qDebug().noquote() << QStringLiteral("Sketch section geometry not read: %1").arg(logname::text(error));
  }
  m_section.set(std::move(items));
  // For UI tests: the section snaps are offered from now on.
  qDebug().noquote() << QStringLiteral("Sketch section geometry: %1 curve(s)")
                            .arg(static_cast<qulonglong>(m_section.items().size()));
  // Read off the UI thread, after the tool looked: snapped again where the
  // pointer is (which also asks for the items out of the plane, if their
  // read waited for this one).
  if (later && m_tool && m_cursorValid) {
    updateCursor(m_cursor);
    if (m_cursorValid) {
      moveTool();
    }
    m_overlay->update();
  }
}

QString SketchController::geometryKey() {
  const QString revision = QStringLiteral("%1 %2").arg(m_uid, m_revision);
  if (revision != m_geometryRevision) {
    m_geometryRevision = revision;
    try {
      const QJsonObject answer = m_host.queryObject(
          {{QStringLiteral("query"), QStringLiteral("plane_geometry_key")}, {QStringLiteral("sketch"), m_uid}});
      m_geometryKey = answer.value(QStringLiteral("key")).toString();
    } catch (const std::exception&) {
      m_geometryKey.clear();
    }
    // Without a key (a sketch with no plane yet): the revision, as before.
    if (m_geometryKey.isEmpty()) {
      m_geometryKey = QStringLiteral("revision ") + m_revision;
    }
  }
  return m_geometryKey;
}

const std::vector<SketchController::BodyScreen>& SketchController::bodyScreens() const {
  // Read again when the items or the camera changed: where the sketch's
  // origin, its axes' points 100 mm out and a point 100 mm above it are in
  // the view tells both (and the view's size).
  const std::array<QPointF, 4> camera{toScreen(V2{}), toScreen(V2{100.0, 0.0}), toScreen(V2{0.0, 100.0}),
                                      toScreen(V2{}, 100.0)};
  if (m_bodyScreenRevision != m_body.revision() || camera != m_bodyScreenView) {
    m_bodyScreenRevision = m_body.revision();
    m_bodyScreenView = camera;
    m_bodyScreen.assign(m_body.items().size(), BodyScreen());
    for (std::size_t i = 0; i < m_body.items().size(); ++i) {
      const BodyItem& item = m_body.items()[i];
      if (item.inPlane) {
        continue;
      }
      BodyScreen& place = m_bodyScreen[i];
      place.line = bodyPath(item);
      place.box = place.line.boundingRect();
      if (item.hasCenter()) {
        place.center = toScreen(item.curve.center, item.height);
      }
    }
  }
  return m_bodyScreen;
}

void SketchController::outOfPlaneAt(const QPointF& screen, bool points, double reach, double tie, QString& best,
                                    double& bestDistance) const {
  // Those near enough to win, nearest first; each is tested for sight (a
  // ray to the eye against the shown bodies) only until one is in sight.
  struct Candidate {
    double distance;
    QString id;
    gp_Pnt at;
  };
  std::vector<Candidate> candidates;
  const std::vector<BodyScreen>& screens = bodyScreens();
  const auto lifted = [this](const V2& at, double height) {
    return m_model.place(at).Translated(gp_Vec(m_model.normalAt(at)) * height);
  };
  for (std::size_t i = 0; i < m_body.items().size(); ++i) {
    const BodyItem& item = m_body.items()[i];
    if (item.inPlane || item.isPoint() != points) {
      if (points && !item.inPlane && item.hasCenter()) {
        // A circle's or an arc's centre, at its height.
        const BodyScreen* seen = i < screens.size() ? &screens[i] : nullptr;
        const double d = seen != nullptr ? screenDistance(seen->center, screen) : reach + 1.0;
        if (d <= reach && d + tie < bestDistance) {
          candidates.push_back({d, BodyGeometry::itemId(i) + QStringLiteral(":center"),
                                lifted(item.curve.center, item.height)});
        }
      }
      continue;
    }
    const BodyScreen* seen = i < screens.size() ? &screens[i] : nullptr;
    if (seen == nullptr || seen->line.isEmpty() ||
        !seen->box.adjusted(-reach, -reach, reach, reach).contains(screen)) {
      continue;
    }
    // The nearest place on the path in the view, and the point of the item
    // there: on a line exactly, on a curve its nearest sample (a point of
    // the curve, not of the chord between two).
    double d = std::numeric_limits<double>::max();
    BodyItem::Lifted at = item.path.front();
    if (seen->line.size() == 1) {
      d = screenDistance(seen->line.front(), screen);
    }
    for (int k = 1; k < seen->line.size(); ++k) {
      const QPointF a = seen->line.at(k - 1);
      const QPointF step = seen->line.at(k) - a;
      const double length2 = step.x() * step.x() + step.y() * step.y();
      const double along = (screen.x() - a.x()) * step.x() + (screen.y() - a.y()) * step.y();
      const double t = length2 > 0.0 ? std::clamp(along / length2, 0.0, 1.0) : 0.0;
      const double here = screenDistance(a + step * t, screen);
      if (here >= d) {
        continue;
      }
      d = here;
      const BodyItem::Lifted& p0 = item.path[static_cast<std::size_t>(k - 1)];
      const BodyItem::Lifted& p1 = item.path[static_cast<std::size_t>(k)];
      if (item.path.size() == 2) {
        at = {p0.at + (p1.at - p0.at) * t, p0.height + (p1.height - p0.height) * t};
      } else {
        at = t < 0.5 ? p0 : p1;
      }
    }
    if (d <= reach && d + tie < bestDistance) {
      candidates.push_back({d, BodyGeometry::itemId(i), lifted(at.at, at.height)});
    }
  }
  std::sort(candidates.begin(), candidates.end(),
            [](const Candidate& x, const Candidate& y) { return x.distance < y.distance; });
  // A few at most: what is hidden there is behind faces anyway.
  constexpr std::size_t kSightTests = 4;
  for (std::size_t k = 0; k < candidates.size() && k < kSightTests; ++k) {
    if (m_viewer.inSight(candidates[k].at)) {
      best = candidates[k].id;
      bestDistance = candidates[k].distance + tie;
      return;
    }
  }
}

void SketchController::setHover(const QString& entity) {
  if (entity != m_hover) {
    m_hover = entity;
    m_overlay->update();
    // Also where the view never paints (Windows session 0, mitcad#946).
    m_overlay->logHighlights();
    followReveal(); // a rest on it starts again (mitcad#3205)
  }
}

void SketchController::setConflict(const QString& source, const QStringList& items) {
  if (items.isEmpty() && source == QStringLiteral("action")) {
    // The refusal's Replace goes with its painting (mitcad#2090).
    dropReplaceOffer();
  }
  if (m_conflicts.value(source) == items) {
    return;
  }
  if (items.isEmpty()) {
    m_conflicts.remove(source);
    m_conflictHovered.remove(source);
  } else {
    m_conflicts.insert(source, items);
  }
  conflictChanged();
}

void SketchController::setConflictHovered(const QString& source, bool hovered) {
  const bool on = hovered && m_conflicts.contains(source);
  if (on == m_conflictHovered.contains(source)) {
    return;
  }
  if (on) {
    m_conflictHovered.insert(source);
  } else {
    m_conflictHovered.remove(source);
  }
  conflictChanged();
}

QStringList SketchController::conflicts() const {
  QStringList items;
  const auto add = [&items](const QString& id) {
    if (!items.contains(id)) {
      items << id;
    }
  };
  // In a fixed order of the sources, so the log line does not depend on
  // the hash's.
  for (const QString& source : {QStringLiteral("panel"), QStringLiteral("action")}) {
    for (const QString& id : m_conflicts.value(source)) {
      add(id);
    }
  }
  // A sketch that does not solve: its own conflicts' constraints and
  // dimensions (not the fixed entities they name).
  for (const QStringList& set : m_model.conflicts) {
    for (const QString& id : set) {
      if (m_model.constraint(id) != nullptr || m_model.dimension(id) != nullptr) {
        add(id);
      }
    }
  }
  // A line distance between lines that are not parallel holds only the
  // middle of one of them (mitcad#1774): drawn as in conflict, its lines
  // painted on hover.
  for (const QString& id : m_model.notParallel) {
    if (m_model.dimension(id) != nullptr) {
      add(id);
    }
  }
  return items;
}

QStringList SketchController::conflictEntities() const {
  QStringList entities;
  for (const QString& id : conflicts()) {
    QStringList refs;
    if (const ConstraintData* k = m_model.constraint(id)) {
      refs = k->refs;
    } else if (const DimensionData* d = m_model.dimension(id)) {
      refs = d->refs;
    }
    for (const QString& ref : std::as_const(refs)) {
      if (!entities.contains(ref) && (m_model.point(ref) != nullptr || m_model.curve(ref) != nullptr)) {
        entities << ref;
      }
    }
  }
  return entities;
}

int SketchController::selectConflicts() {
  Selection items;
  for (const QString& id : conflicts()) {
    SelectionItem item;
    item.owner = m_uid;
    item.name = id;
    if (m_model.constraint(id) != nullptr) {
      item.kind = SelectKind::SketchConstraint;
    } else if (m_model.dimension(id) != nullptr) {
      item.kind = SelectKind::SketchDimension;
    } else {
      continue;
    }
    items.append(item);
  }
  m_host.setSelection(items);
  m_overlay->update();
  return static_cast<int>(items.size());
}

void SketchController::conflictChanged() {
  const QStringList items = conflicts();
  const QString logged =
      items.isEmpty() ? QStringLiteral("none")
                      : QStringLiteral("%1 on %2%3")
                            .arg(items.join(QStringLiteral(", ")),
                                 conflictEntities().join(QStringLiteral(", ")),
                                 conflictHovered() ? QStringLiteral(" (hovered)") : QString());
  if (logged != m_loggedConflict) {
    m_loggedConflict = logged;
    // "Sketch conflict painted: k5 on c3, c6", for UI tests.
    qDebug().noquote() << QStringLiteral("Sketch conflict painted: %1").arg(logged);
  }
  m_overlay->update();
  emit viewRefreshed(); // the item list marks them (mitcad#1492)
}

void SketchController::setPaused(bool paused) {
  if (paused) {
    // A command's panel picks with the view's own list (mitcad#2957).
    closePickList(QStringLiteral("command started"));
    clearReveal(QStringLiteral("a command started")); // mitcad#3205
  }
  m_paused = paused;
  if (m_tool) {
    // Its own panel (openToolPanel, mitcad#6990): the view's clicks are the
    // panel's picks meanwhile, and nothing of the pointer's last place stays.
    m_dwellTimer.stop();
    m_snap = Snap();
    m_guideOnlySnap = Snap();
    setToolInput(!paused);
  }
  m_axisPress.clear();
  // A command's snaps and handle (mitcad#1563) are not the next one's.
  endCommandPicks();
  // An axis hovered for a command's input (mitcad#876) is not the next
  // one's, nor sketch mode's; nor is one a click would select (mitcad#899)
  // a command's.
  if (axisHovered()) {
    setHover(QString());
  }
  if (!paused) {
    setSpacingPreview({});
    setStalePreview({});
    setPreviewOriginal(std::nullopt, QString());
  }
  // The axes a command's input held are no longer drawn as selected.
  m_overlay->update();
}

QString SketchController::axisAt(const QPointF& screen) const {
  // Always as its pick id, also where the model made its line: a
  // command's preview may have made it and takes it back before it runs
  // again; the command names the axis ("x", "y") and the model makes the
  // line or takes the one there is. Curves only: the input takes a line,
  // and the origin (or a point on the axis) would win a click on the axis
  // near it.
  const QString axis = m_model.axisOf(entityAt(screen, PickCurves | PickAxes));
  return axis.isEmpty() ? QString() : axisPick(axis);
}

QString SketchController::axisSelectionAt(const QPointF& screen, std::optional<bool> annotationThere) {
  // A dimension or a constraint's symbol there is the click's.
  if (annotationThere ? *annotationThere : m_overlay->hitTest(screen).valid()) {
    return QString();
  }
  // The sketch's own points and curves win, as in the tools.
  const QString pick = m_model.axisSelectionPick(entityAt(screen, PickAll | PickAxes));
  if (pick.isEmpty()) {
    return QString();
  }
  // So does what the view picks there itself: a text, a body edge or
  // vertex in sight, and one behind faces, which the selection filter's
  // rules (Shift) decide on; not a face or a profile under the axis.
  return m_viewer.claimsClick(screen) ? QString() : pick;
}

bool SketchController::axisHovered() const {
  return m_hover == originPick() || !m_model.axisOf(m_hover).isEmpty();
}

bool SketchController::dimensionPickEvent(QEvent* event) {
  const QEvent::Type type = event->type();
  if (type != QEvent::MouseButtonPress && type != QEvent::MouseButtonRelease) {
    return false;
  }
  const auto* e = static_cast<const QMouseEvent*>(event);
  if (e->button() != Qt::LeftButton || !m_host.sketchDimensionsPickable() ||
      m_viewer.isOnOrientationCube(e->position())) {
    return false;
  }
  const SketchOverlay::Hit hit = m_overlay->hitTest(e->position());
  if (hit.kind != SketchOverlay::Hit::Kind::Dimension) {
    return false;
  }
  if (type == QEvent::MouseButtonPress) {
    // The view's picks of earlier clicks first, in the order of the clicks
    // (mitcad#488). For UI tests: the dimension a click picked.
    m_host.deliverPendingPicks();
    qDebug().noquote() << QStringLiteral("Sketch dimension picked for the command: %1").arg(hit.id);
    selectAnnotation(QStringLiteral("dimension"), hit.id, e->modifiers());
  }
  return true;
}

bool SketchController::axisPickEvent(QEvent* event, bool selecting, std::optional<bool> annotationThere) {
  const QEvent::Type type = event->type();
  if (type != QEvent::MouseMove && type != QEvent::MouseButtonPress && type != QEvent::MouseButtonRelease) {
    return false;
  }
  const auto* e = static_cast<const QMouseEvent*>(event);
  // With no tool running, an axis or the origin the selection takes
  // (mitcad#899); while a command's panel runs, an axis for the input that
  // takes the axes (mitcad#876).
  const auto pickAt = [this, selecting, annotationThere](const QPointF& at) {
    if (selecting) {
      return axisSelectionAt(at, annotationThere);
    }
    return m_host.sketchAxesPickable() ? axisAt(at) : QString();
  };
  switch (type) {
  case QEvent::MouseMove: {
    if (!m_axisPress.isEmpty() && screenDistance(e->position(), m_pressPosition) > kDragPixels) {
      // A drag from the axis: the view's (a window, an orbit), from where
      // it was pressed. The axis itself is never dragged (mitcad#899).
      m_axisPress.clear();
      QMouseEvent press(QEvent::MouseButtonPress, m_pressPosition, m_viewer.viewWidget().mapToGlobal(m_pressPosition),
                        Qt::LeftButton, Qt::LeftButton, m_pressModifiers);
      m_forwarding = true;
      QCoreApplication::sendEvent(&m_viewer.viewWidget(), &press);
      m_forwarding = false;
    }
    const bool held = (e->buttons() & Qt::LeftButton) != 0;
    const QString axis = held ? QString() : pickAt(e->position());
    // The hover of the view's own picks is the view's (the hovered signal).
    if (!axis.isEmpty() || axisHovered()) {
      setHover(axis);
    }
    return false;
  }
  case QEvent::MouseButtonPress: {
    if (e->button() != Qt::LeftButton || m_viewer.isOnOrientationCube(e->position())) {
      return false;
    }
    const QString axis = pickAt(e->position());
    if (axis.isEmpty()) {
      return false;
    }
    // Sketch mode's selection filter (mitcad#217): the axes and the origin
    // count as construction geometry there.
    if (selecting && !m_host.sketchClickable(axisSelectionItem(m_uid, axis, m_host.sketchOccurrence(m_uid)),
                                             e->modifiers().testFlag(Qt::ShiftModifier))) {
      return false;
    }
    m_axisPress = axis;
    m_pressPosition = e->position();
    m_pressModifiers = e->modifiers();
    return true;
  }
  case QEvent::MouseButtonRelease: {
    if (e->button() != Qt::LeftButton || m_axisPress.isEmpty()) {
      return false;
    }
    const QString axis = std::exchange(m_axisPress, QString());
    const SelectionItem item = axisSelectionItem(m_uid, axis, m_host.sketchOccurrence(m_uid));
    if (selecting) {
      // The view's picks of earlier clicks first, so that the selection is
      // in the order of the clicks (mitcad#488).
      m_host.deliverPendingPicks();
      // For UI tests: the axis or the origin a click selected; nothing is
      // made until a tool uses it.
      if (axis == originPick()) {
        qDebug().noquote() << QStringLiteral("Sketch origin selected: %1").arg(axis);
      } else {
        qDebug().noquote() << QStringLiteral("Sketch axis selected: %1 (%2 axis)").arg(axis, m_model.axisOf(axis));
      }
    } else {
      qDebug().noquote() << QStringLiteral("Sketch axis picked for the command: %1 (%2 axis)")
                                .arg(axis, m_model.axisOf(axis));
    }
    m_host.pick({item}, m_pressModifiers);
    m_overlay->update();
    return true;
  }
  default:
    return false;
  }
}

void SketchController::setPicked(const QStringList& entities, PickedLook look) {
  m_picked = entities;
  m_pickedLook = look;
  m_overlay->update();
  // The picks' colour in the log (mitcad#3648), also where the view never
  // paints (Windows session 0, mitcad#946).
  m_overlay->logHighlights();
}

void SketchController::refreshView() {
  // Any other selection forgets the one a constraint kept, so the same items
  // selected again are the person's own choice, which that constraint takes
  // (mitcad#6369).
  if (!m_keptConstraintSelection.isEmpty() && m_host.selection() != m_keptConstraintSelection) {
    keepConstraintSelection(QString(), Selection());
  }
  // What was selected while the step list revealed it stays revealed
  // (mitcad#3647).
  followStepSelection();
  m_overlay->update();
  // The selection's highlights (mitcad#946), also where the view never
  // paints (Windows session 0).
  m_overlay->logHighlights();
  updateConvertAction();
  // The item list in the timeline's place marks the selection (mitcad#1492).
  emit viewRefreshed();
}

QString withToolKeys(const QString& prompt) {
  if (prompt.isEmpty()) {
    return prompt;
  }
  //: The tail of every sketch tool's prompt on the hint line (mitcad#5804).
  const QString keys = SketchController::tr("Esc ends the tool; Enter accepts typed values.");
  return prompt.endsWith(keys) ? prompt : QStringLiteral("%1 %2").arg(prompt, keys);
}

void SketchController::hint(const QString& message) {
  // A running tool's prompt ends with how Esc and Enter act (mitcad#5804:
  // the palette's tool row that said so is gone).
  const QString prompt = m_tool ? withToolKeys(message) : message;
  if (m_tool) {
    // The prompt of the menu's action for the next point (mitcad#8194) stands
    // until it ends; a notice comes before it.
    m_toolPrompt = message;
    if (m_once.hinted && m_notice.isEmpty()) {
      return;
    }
    m_once.hinted = false;
  }
  if (m_notice.isEmpty()) {
    m_host.showHint(prompt);
    return;
  }
  // The prompt that follows a notice keeps it in front, once, at the
  // notice's level (mitcad#1051).
  showNotice(QStringLiteral("%1 %2").arg(m_notice, prompt), m_noticeLevel);
  m_notice.clear();
  m_noticeLevel = NoticeLevel::Hint;
}

void SketchController::notice(const QString& message, NoticeLevel level) {
  m_notice = message.endsWith(QLatin1Char('.')) ? message : message + QLatin1Char('.');
  m_noticeLevel = level;
  qDebug().noquote() << QStringLiteral("Sketch notice: %1").arg(logname::text(m_notice));
  if (level != NoticeLevel::Hint) {
    qDebug().noquote() << QStringLiteral("Sketch notice level: %1").arg(noticeLevelName(level));
  }
  showNotice(m_notice, level);
}

void SketchController::showNotice(const QString& message, NoticeLevel level) {
  if (level == NoticeLevel::Error) {
    // With its source (mitcad#1621), so that it goes with the tool.
    m_host.showSourceError(message, m_tool ? kToolSource : kSketchSource);
    return;
  }
  m_host.showNotice(message, level);
}

void SketchController::clearToolError() { m_host.closeMessageSource(kToolSource); }

void SketchController::error(const QString& message) {
  // Its source (mitcad#1621): the running tool, or sketch mode itself.
  sourceError(message, m_tool ? kToolSource : kSketchSource);
}

void SketchController::sourceError(const QString& message, const QString& source) {
  m_notice.clear();
  m_noticeLevel = NoticeLevel::Hint;
  m_host.showSourceError(message, source);
}

void SketchController::updateCursor(const QPointF& position) {
  m_cursor = position;
  auto raw = sketchAt(position);
  // A tool that places points takes none where the view leaves a part out
  // (mitcad#6318: the gap of a break); a dimension's value may lie there.
  if (raw && m_tool && m_tool->snaps() && leftOut(*raw)) {
    raw.reset();
  }
  m_cursorValid = raw.has_value();
  if (!raw) {
    setPointerText(QString());
    return;
  }
  if (m_tool && m_tool->snaps()) {
    SnapSettings settings;
    settings.model = &m_model;
    settings.toScreen = snapPlaces();
    settings.grid = m_gridSnap;
    settings.gridStep = m_gridStep > 0.0 ? m_gridStep : m_viewer.gridStep(); // the lines shown
    // Body snaps: the edges and vertices in the plane (read now), the
    // centres of circular edges out of it and where the plane cuts the
    // bodies (mitcad#2324: each read off the UI thread once per geometry
    // key, the section after the others, as the model takes one job at a
    // time). The first look of a drawing tool in an opened sketch starts
    // them; the snaps are offered once they are read.
    // Hidden bodies (mitcad#3236) give none; faded ones do.
    const bool bodySnaps = m_tool->bodySnaps() && !bodiesHidden();
    settings.body = bodySnaps ? &bodyGeometry(true) : nullptr;
    settings.section = bodySnaps ? &sectionGeometry() : nullptr;
    settings.axes = true; // mitcad#948
    // The acquired lines' extensions (mitcad#2035) and level and plumb with
    // the acquired points (mitcad#4282); not while the key chosen in
    // Preferences (Pause alignment hints with: Alt or Shift by default,
    // mitcad#4771) is held.
    const bool hintsPaused = pausesAlignmentHints(QGuiApplication::keyboardModifiers());
    settings.extensions = objectSnapRuns(QStringLiteral("extension")) && !hintsPaused;
    settings.acquired = m_acquired;
    settings.alignment = m_pointAlignment && !hintsPaused;
    settings.alignPoints = m_alignPoints;
    // The snaps unchecked in the Object snap menu, all of them for None
    // (mitcad#8194).
    if (!m_tool->picksCurve()) {
      settings.off = m_snapChoices.off(m_once.action == SnapOnce::None);
    }
    // Preferences › Sketch › Snap to alignment guides off (mitcad#5755):
    // the guides near the cursor are drawn, from a snap of their own, and
    // the tool's snap leaves them out (no position, marker or constraint).
    Snap guideOnly;
    if (settings.alignment && !m_alignPoints.isEmpty() && !snapToAlignmentGuides()) {
      const Snap shown = snap(settings, *raw, position);
      if (shown.aligned()) {
        guideOnly = shown;
      }
      settings.alignment = false;
    }
    m_guideOnlySnap = guideOnly;
    // For UI tests: the guides shown without a snap, when that changes.
    const QString guideText = guideOnly.aligned() ? guideOnly.describe() : QString();
    if (guideText != m_loggedGuideOnly) {
      m_loggedGuideOnly = guideText;
      qDebug().noquote() << QStringLiteral("Alignment guides shown without snapping: %1")
                                .arg(guideText.isEmpty() ? QStringLiteral("none") : guideText);
    }
    trackSnapOnce(settings);
    m_snap = snap(settings, *raw, position);
    applySnapOnce(*raw, settings.gridStep);
  } else {
    m_snap = Snap();
    m_snap.at = *raw;
    m_snap.screen = position;
    m_guideOnlySnap = Snap();
  }
  // Snapped to a point (not onto a curve or the grid): the cursor shows it.
  m_viewer.setSketchSnapping(m_tool && m_snap.onGeometry() && !m_snap.alongCurve());
  setPointerText(pointerTextAt(m_snap.at));
}

void SketchController::holdPlacedPress(const QPointF& position) {
  if (m_tool && m_cursorValid && m_placedPress && screenDistance(position, m_placedPressAt) <= kDragPixels) {
    m_snap = *m_placedPress;
  }
}

Snap SketchController::placedSnap() const {
  return m_tool && m_snap.aligned() ? m_tool->placedSnap(m_snap) : m_snap;
}

void SketchController::showPlacedSnap() {
  if (!m_tool || !m_cursorValid || !m_snap.aligned()) {
    return;
  }
  if (const Snap placed = placedSnap(); placed.aligned()) {
    setPointerText(pointerTextAt(placed.at));
  }
}

QString SketchController::pointerTextAt(const V2& at, int decimals) const {
  // Never "-0.0000" (lengthText).
  const NumberStyle places = decimals >= 0 ? NumberStyle(decimals) : m_lengthStyle;
  return QStringLiteral("x %1, y %2 %3")
      .arg(lengthText(at.x, m_unitScale, places), lengthText(at.y, m_unitScale, places), m_unit);
}

void SketchController::setPointerText(const QString& text) {
  if (text == m_pointerText) {
    return;
  }
  m_pointerText = text;
  m_overlay->update();
  // The pointer's place over the badge, also where the view never paints
  // (Windows session 0, mitcad#1787).
  m_overlay->placeBadge();
  if (!text.isEmpty()) {
    m_movedPointer = text;
    m_pointerTimer.start(); // again: logged once the pointer rests
  }
}

void SketchController::logPointer() {
  // For UI tests: what the view showed for the place the pointer was moved
  // to last, also when it has left the view since. Moves posted to the
  // window (the Windows UI tests in session 0, where no real pointer is
  // over it) are followed by a Leave at once, which hides the place before
  // the pointer rests.
  if (isActive()) {
    logFieldPlaces();
  }
  if (!isActive() || m_movedPointer.isEmpty() || m_movedPointer == m_loggedPointer) {
    return;
  }
  m_loggedPointer = m_movedPointer;
  qDebug().noquote() << QStringLiteral("Sketch pointer %1").arg(m_movedPointer);
}

// ---------------------------------------------------------------------------
// Mouse

bool SketchController::eventFilter(QObject* watched, QEvent* event) {
  // The view is being destroyed (mitcad#5845): its widget's destructor
  // still sends events (a synthetic Enter or Leave) to it and to the fields
  // on it, and the view's sketch view part is gone by then.
  if (m_viewerLife.expired()) {
    return QObject::eventFilter(watched, event);
  }
  // The view's window paints next (watchFrames, mitcad#8159).
  if (m_frameWindow != nullptr && watched == m_frameWindow.data()) {
    if (event->type() == QEvent::UpdateRequest) {
      beforeFrame();
    }
    if (watched != m_viewWidget.data()) {
      return QObject::eventFilter(watched, event);
    }
  }
  // Any other input, also a value field's key, finds the pointer where a
  // waiting move put it (mitcad#8159).
  if (m_heldMove != nullptr && event->type() != QEvent::MouseMove && event->type() != QEvent::HoverMove &&
      (event->isInputEvent() || event->type() == QEvent::Leave || event->type() == QEvent::WindowBlocked)) {
    giveHeldMove();
  }
  if (watched == m_viewWidget.data()) {
    return viewerEvent(event);
  }
  if (auto* edit = qobject_cast<QLineEdit*>(watched)) {
    return fieldEvent(edit, event);
  }
  // A field's fx button and step buttons (mitcad#2327) take their presses
  // themselves.
  if (auto* button = qobject_cast<QWidget*>(watched)) {
    if (auto* edit = qobject_cast<QLineEdit*>(button->parentWidget())) {
      return fieldMouse(edit, button, event);
    }
  }
  return QObject::eventFilter(watched, event);
}

bool SketchController::viewerEvent(QEvent* event) {
  if (event->type() == QEvent::Resize) {
    // Drawn again for the view's new size with its next frame.
    m_overlay->update();
    return false;
  }
  if (event->type() == QEvent::WindowBlocked) {
    m_toolTurn.blocked();
    interruptDrag();
    return false;
  }
  // Input while the view glides into the sketch (mitcad#4293) ends the
  // glide at its end first: a click, a wheel step or a key works on the
  // sketch's view, as the tools and the picks expect, not on a camera half
  // way there. Pointer moves leave it gliding (the hover follows).
  switch (event->type()) {
  case QEvent::MouseButtonPress:
  case QEvent::MouseButtonDblClick:
  case QEvent::Wheel:
  case QEvent::KeyPress:
  case QEvent::TabletPress:
  case QEvent::TouchBegin:
    m_viewer.endSketchGlideForInput();
    break;
  default:
    break;
  }
  // The pointer's place shows also while a command's panel runs in the
  // sketch (mitcad#254).
  if (isActive() && m_paused && !m_forwarding) {
    if (event->type() == QEvent::MouseMove) {
      const auto at = sketchAt(static_cast<QMouseEvent*>(event)->position());
      setPointerText(at ? pointerTextAt(*at) : QString());
    } else if (event->type() == QEvent::Leave) {
      setPointerText(QString());
    }
  }
  // A command that takes the pointer itself (mitcad#2674: Trace Image)
  // takes its mouse events and keys here.
  if (isActive() && m_paused && !m_forwarding && commandPointerEvent(event)) {
    return true;
  }
  // A command's handle in the sketch and an input that picks points with
  // the sketch's snaps take their mouse events here (mitcad#1563).
  if (isActive() && m_paused && !m_forwarding && (handleEvent(event) || snapPickEvent(event))) {
    return true;
  }
  // A command's input that takes the sketch's axes picks them here
  // (mitcad#876): the view does not show them.
  if (isActive() && m_paused && !m_forwarding && axisPickEvent(event, false)) {
    return true;
  }
  // A command's input that takes the sketch's dimensions picks them by
  // their values here (mitcad#3525): the view does not pick them.
  if (isActive() && m_paused && !m_forwarding && dimensionPickEvent(event)) {
    return true;
  }
  // Else a click on a dimension puts its parameter's name into the panel's
  // value field that has the keyboard (mitcad#5999).
  if (isActive() && m_paused && !m_forwarding && dimensionInsertEvent(event)) {
    return true;
  }
  if (!isActive() || m_forwarding || m_paused || m_viewer.inputTaken()) {
    return false;
  }
  // The left button while the tool's own handler still computes: after it
  // (mitcad#6161).
  if (buttonWaitsForTool(*event)) {
    return true;
  }
  // A key the tool takes while the view has the keyboard (mitcad#2178:
  // Extend to Meet's Tab), before the view moves the focus with it.
  if (event->type() == QEvent::KeyPress && m_tool != nullptr) {
    const auto* key = static_cast<const QKeyEvent*>(event);
    if (m_tool->viewKey(key->key(), key->modifiers())) {
      m_overlay->update();
      return true;
    }
  }
  // A tool's or a value editor's press while a job holds the model waits
  // for it, with its moves and its release (mitcad#6114); a tool's hover
  // may have started that job (Horizontal/Vertical's direction).
  const bool cube = event->type() == QEvent::MouseButtonPress &&
                    m_viewer.isOnOrientationCube(static_cast<QMouseEvent*>(event)->position());
  if ((m_tool || m_editor) && !cube && !m_viewer.cubeInteraction() &&
      m_waitingPresses.keep(m_host, this, m_viewer, *event, [this](QEvent* kept) { viewerEvent(kept); })) {
    return true;
  }
  // The orientation cube is the view's: clicks turn the view, drags orbit (U5).
  if (event->type() == QEvent::MouseButtonPress &&
      static_cast<QMouseEvent*>(event)->button() == Qt::LeftButton &&
      m_viewer.isOnOrientationCube(static_cast<QMouseEvent*>(event)->position())) {
    return false;
  }
  if ((event->type() == QEvent::MouseMove || event->type() == QEvent::MouseButtonRelease) &&
      m_viewer.cubeInteraction()) {
    return false;
  }
  // The dimension or constraint under the pointer, when the selection
  // filter lets a click take it (with Shift: its empty rows too; mitcad#217).
  const auto ifClickable = [this](SketchOverlay::Hit hit, Qt::KeyboardModifiers modifiers) {
    if (hit.valid() &&
        !m_host.sketchClickable(annotationItem(m_uid, hit), modifiers.testFlag(Qt::ShiftModifier))) {
      hit = SketchOverlay::Hit();
    }
    return hit;
  };
  const auto clickableHit = [this, &ifClickable](const QPointF& position, Qt::KeyboardModifiers modifiers) {
    return ifClickable(m_overlay->hitTest(position), modifiers);
  };
  // The pick list of sketch editing (mitcad#2957, SketchPickListView.cpp):
  // the moves and the release of the press that opened it are its own.
  if (pickListEvent(event)) {
    return true;
  }
  switch (event->type()) {
  case QEvent::Leave:
    m_cursorValid = false;
    setPointerText(QString());
    showDimensionTooltip(QString(), QPointF());
    // An axis or the origin a click would select (mitcad#899).
    if (!m_tool && axisHovered()) {
      setHover(QString());
    }
    // Its symbol's geometry no longer previewed (mitcad#5820).
    setHoverAnnotation(QString());
    // Out of the view: the hover's reveal ends after its linger, unless the
    // pointer comes back to it (mitcad#3205).
    m_pointerOut = true;
    followReveal();
    m_overlay->update();
    return false;
  case QEvent::MouseMove: {
    auto* e = static_cast<QMouseEvent*>(event);
    // Alt held while a tool or a drag takes the pointer is the placement's
    // (no extension snaps, a dragged point placed freely: dragsFreely,
    // mitcad#1538): its release opens no menu (mitcad#4101, GitHub
    // mitcad/Mitcad#1407), also after a click-move-click placement.
    if (e->modifiers().testFlag(Qt::AltModifier) && (m_tool || m_pressed || m_dragging)) {
      MenuBarReveal::instance().altUsedByGesture();
    }
    if (m_badgePressed) {
      if ((e->buttons() & Qt::LeftButton) == 0) {
        m_badgePressed = false;
      } else if (screenDistance(e->position(), m_pressPosition) <= kDragPixels) {
        return true; // still the badge's click
      } else {
        // A drag from the badge: the view's (a window over the view's
        // corner, an orbit), from where it was pressed.
        m_badgePressed = false;
        QMouseEvent press(QEvent::MouseButtonPress, m_pressPosition, m_viewer.viewWidget().mapToGlobal(m_pressPosition),
                          Qt::LeftButton, Qt::LeftButton, m_pressModifiers);
        m_forwarding = true;
        QCoreApplication::sendEvent(&m_viewer.viewWidget(), &press);
        m_forwarding = false;
        return false;
      }
    }
    // Moves faster than their work (mitcad#8159): the newest one follows once
    // the queue is empty, answered as it would be now.
    if (holdsMove(*e)) {
      return !m_tool || (e->buttons() & Qt::LeftButton) != 0;
    }
    QElapsedTimer moveClock;
    moveClock.start();
    const auto countMove = qScopeGuard([this, &moveClock] {
      if (m_tool || m_dragging) {
        m_moveMs += static_cast<double>(moveClock.nsecsElapsed()) / 1.0e6;
      }
    });
    updateCursor(e->position());
    if ((e->buttons() & Qt::LeftButton) != 0) {
      holdPlacedPress(e->position());
    }
    // Not while a job holds the model (mitcad#6114): a later move starts it.
    if (m_pressed && !m_dragging && screenDistance(e->position(), m_pressPosition) > kDragPixels &&
        m_host.modelReadableNow()) {
      startDrag();
    }
    if (m_dragging) {
      if (m_cursorValid) {
        if (m_dragSnaps) {
          snapDrag(e->position(), e->modifiers()); // mitcad#1538
        }
        m_dragFreely = dragsFreely(e->modifiers());
        m_dragTarget = m_snap.at;
        m_dragPending = true;
        if (!m_dragTimer.isActive()) {
          m_dragTimer.start(m_dragStepUnshown ? kUnshownMs : 0); // framePresented starts it sooner
        }
      }
      return true;
    }
    if (m_tool) {
      // Resting on a line acquires it (mitcad#2035); a drag does not rest.
      if ((e->buttons() & Qt::LeftButton) == 0) {
        restartDwell(e->position(), e->modifiers());
      } else {
        m_dwellTimer.stop();
      }
      moveTool();
      placeFields();
      m_overlay->update();
      return (e->buttons() & Qt::LeftButton) != 0;
    }
    // What lies under the pointer, asked once for the axes, the hover and
    // the tooltip (mitcad#6625).
    const SketchOverlay::Hit under = m_overlay->hitTest(e->position());
    // The axes and the origin hover like construction geometry
    // (mitcad#899); a drag from one is the view's.
    if (!m_editor) {
      axisPickEvent(event, true, under.valid());
    }
    setHoverAnnotation(ifClickable(under, e->modifiers()).id);
    const bool annotation =
        under.kind == SketchOverlay::Hit::Kind::Dimension || under.kind == SketchOverlay::Hit::Kind::Constraint;
    showDimensionTooltip(annotation ? under.id : QString(), e->position(), under.area);
    // A revealed symbol or value under the pointer holds the reveal
    // (mitcad#3205), whatever the selection filter lets a click take.
    m_pointerOut = false;
    m_pointerAnnotation = under.id;
    // A rest on a crowded row's compact mark reveals its row (mitcad#4575).
    m_pointerRow = under.row;
    m_pointerRowMembers = under.members;
    followReveal();
    return m_pressed;
  }
  case QEvent::MouseButtonPress: {
    auto* e = static_cast<QMouseEvent*>(event);
    if (e->button() == Qt::RightButton) {
      m_rightPressPosition = e->position(); // a click or a drag of the view
      return false;
    }
    if (e->button() != Qt::LeftButton) {
      return false;
    }
    std::optional<ToolHandler> handler;
    if (m_tool) {
      handler.emplace(*this, true); // its release may come before it returns
    }
    if (m_editor) {
      // A click on another dimension puts its name into the expression
      // (mitcad#231); elsewhere it accepts.
      const SketchOverlay::Hit hit = m_overlay->hitTest(e->position());
      if (hit.kind == SketchOverlay::Hit::Kind::Dimension) {
        const DimensionData* d = m_model.dimension(hit.id);
        if (hit.id != m_editorDimension && d != nullptr && !d->parameter.isEmpty()) {
          insertIntoEditor(d->parameter);
        }
        return true;
      }
      acceptEditor();
      return true;
    }
    // A click on the degrees of freedom badge with no tool running: Show
    // Unconstrained (mitcad#2026) at its release; a drag from it stays the
    // view's (MouseMove). With a tool the click is the tool's.
    if (!m_tool && m_overlay->badgeAt(e->position())) {
      m_badgePressed = true;
      m_pressPosition = e->position();
      m_pressModifiers = e->modifiers();
      return true;
    }
    updateCursor(e->position());
    m_placedPress.reset();
    if (m_tool) {
      // A click is no rest on a line (mitcad#2035); a point placed on an
      // acquired line's extension, or where one meets another curve,
      // releases the acquired lines.
      m_dwellTimer.stop();
      // The first point of the Object snap menu's action (mitcad#8194) is no
      // point of the tool's, nor is a click with an offset that is no length.
      if (m_cursorValid && (takeSnapOncePick() || snapOnceRefused())) {
        m_guideHeldPress = true;
        m_overlay->update();
        return true;
      }
      // A tutorial's guide step may hold the click back (mitcad#2440): a
      // point it does not wait for, a value box with another value.
      m_guideHeldPress = m_cursorValid && m_guideCheck && m_tool->snaps() && !m_guideCheck(&m_snap);
      if (m_guideHeldPress) {
        m_overlay->update();
        return true;
      }
      const bool onExtension = m_cursorValid && m_snap.onExtension();
      const bool onGuide = m_cursorValid && m_snap.aligned();
      const ToolProgress before = toolProgress();
      if (m_cursorValid) {
        restoreToolFields(false); // mitcad#8194
        if (m_snap.kind == Snap::Kind::Placed) {
          m_placedPress = m_snap;
          m_placedPressAt = e->position();
        }
        // The keys held reach the tool with the place (mitcad#2090).
        m_snap.modifiers = e->modifiers();
        m_tool->press(m_snap);
        m_snap.modifiers = Qt::NoModifier;
        showPlacedSnap();
      }
      if (onExtension) {
        releaseAcquired(QStringLiteral("a point placed on an extension"));
      }
      // A point the tool took releases the acquired points (mitcad#4282),
      // on a guide or off them (mitcad#5755: the next point starts afresh;
      // the tool keeps the snap it took for its commit). A click it
      // refused keeps them.
      if (m_cursorValid) {
        releaseAlignPointsAfter(before, onGuide);
        settleSnapOnce(before);
      }
      placeFields();
      m_overlay->update();
      return true;
    }
    const SketchOverlay::Hit hit = clickableHit(e->position(), e->modifiers());
    if (hit.valid()) {
      if (hit.kind == SketchOverlay::Hit::Kind::Dimension) {
        selectAnnotation(QStringLiteral("dimension"), hit.id, e->modifiers());
        // The label of an offset without a dimension stays where the model
        // puts it (mitcad#7206): a drag of it does nothing.
        if (const DimensionData* d = m_model.dimension(hit.id); d == nullptr || !d->isDerivedOffset()) {
          m_pressed = true;
          m_dragDimension = hit.id;
          m_pressPosition = e->position();
        }
      } else {
        selectAnnotation(QStringLiteral("constraint"),
                         hit.kind == SketchOverlay::Hit::Kind::Fixed ? QStringLiteral("fix:") + hit.id
                                                                       : hit.id,
                         e->modifiers());
      }
      return true;
    }
    // A press on a selected fit point spline's handle tip drags it
    // (mitcad#2627); the selection stays.
    if (const auto tip = tipAt(*this, e->position())) {
      m_pressed = true;
      m_dragEntity = tip->curve;
      m_dragHandlePoint = tip->point;
      m_dragHandleAfter = tip->after;
      m_dragSelection.clear();
      m_pressPosition = e->position();
      m_pressModifiers = e->modifiers();
      return true;
    }
    // A click on an axis or the origin with no tool running selects it
    // like construction geometry (mitcad#899): the view does not show them.
    if (axisPickEvent(event, true)) {
      return true;
    }
    QString entity = entityAt(e->position());
    // A selected text under the press is dragged (mitcad#1911); one not
    // selected is the view's to pick.
    if (entity.isEmpty()) {
      entity = selectedTextAt(e->position());
    }
    // Geometry the selection filter leaves empty is neither dragged nor
    // clicked here: the press is the view's (a window, mitcad#217).
    SelectionItem pressed;
    pressed.kind = m_model.point(entity) != nullptr ? SelectKind::SketchPoint : SelectKind::SketchCurve;
    pressed.owner = m_uid;
    pressed.name = entity;
    if (!entity.isEmpty() && !(e->modifiers() & (Qt::ControlModifier | Qt::ShiftModifier)) &&
        m_host.sketchClickable(pressed, false)) {
      m_pressed = true;
      m_dragEntity = entity;
      // A press on one of several selected curves and points drags them
      // all (mitcad#837); on anything else only what is under the mouse.
      // The press does not change the selection.
      m_dragSelection = selectionDraggedWith(entity);
      m_pressPosition = e->position();
      m_pressModifiers = e->modifiers();
      // Held still on a curve, the press lists the curves under it when
      // several lie there (mitcad#2957, GitHub mitcad/Mitcad#966); on a
      // point, the points there and the curves when several points lie
      // there (mitcad#3182, GitHub mitcad/Mitcad#1103).
      if (m_model.curve(entity) != nullptr || m_model.point(entity) != nullptr) {
        armPickList(e->position());
      }
      return true;
    }
    return false;
  }
  case QEvent::MouseButtonRelease: {
    auto* e = static_cast<QMouseEvent*>(event);
    if (m_badgePressed && e->button() == Qt::LeftButton) {
      m_badgePressed = false; // the badge's click, not the view's pick
      qDebug() << "Sketch badge clicked";
      selectUnconstrained();
      return true;
    }
    if (e->button() == Qt::RightButton && !m_tool && !m_editor &&
        screenDistance(e->position(), m_rightPressPosition) <= kDragPixels) {
      // A right click on a dimension or a constraint's symbol selects it,
      // unless it is selected already, as a right click on geometry does:
      // the view's context menu, which comes after, then offers its
      // commands (Edit Dimension, Edit Equal Spacing).
      const SketchOverlay::Hit hit = clickableHit(e->position(), Qt::NoModifier);
      if (hit.valid() && !m_host.selection().contains(annotationItem(m_uid, hit))) {
        m_host.pick({annotationItem(m_uid, hit)}, Qt::NoModifier);
        m_overlay->update();
      }
      return false;
    }
    if (e->button() != Qt::LeftButton) {
      return false;
    }
    if (m_tool) {
      updateCursor(e->position());
      holdPlacedPress(e->position());
      m_placedPress.reset();
      // The release of a press a guide step held back is held back too.
      const bool held = std::exchange(m_guideHeldPress, false);
      if (m_cursorValid && !held) {
        const ToolHandler handler(*this);
        m_tool->release(m_snap);
      }
      m_overlay->update();
      return true;
    }
    // The release of a press on an axis or the origin selects it
    // (mitcad#899).
    if (axisPickEvent(event, true)) {
      return true;
    }
    if (m_dragging) {
      if (m_dragSnaps) {
        // The drop snaps as the moves did, with the modifiers held at the
        // release (mitcad#1538); endDrag holds the point there.
        updateCursor(e->position());
        if (m_cursorValid) {
          snapDrag(e->position(), e->modifiers());
          if (m_dragPending || dist(m_snap.at, m_dragLast) > 0.0) {
            m_dragTarget = m_snap.at;
            m_dragPending = true;
          }
          m_dropSnap = m_snap;
        }
      } else if (!m_dragFreely && dragsFreely(e->modifiers())) {
        // Shift or Alt pressed since the last move: the curve goes where the
        // pointer puts it, touching nothing (mitcad#8098).
        m_dragFreely = true;
        m_dragPending = m_dragPending || m_dragContact.has_value();
      }
      m_dropContact = true;
      endDrag();
      return true;
    }
    if (m_pressed) {
      m_pressed = false;
      // A click on a handle's tip keeps the selection (mitcad#2627).
      if (!m_dragEntity.isEmpty() && std::exchange(m_dragHandlePoint, QString()).isEmpty()) {
        forwardClick(e);
      }
      m_dragEntity.clear();
      m_dragSelection.clear();
      m_dragDimension.clear();
      return true;
    }
    return false;
  }
  case QEvent::MouseButtonDblClick: {
    auto* e = static_cast<QMouseEvent*>(event);
    if (e->button() != Qt::LeftButton) {
      return false;
    }
    if (m_tool) {
      updateCursor(e->position());
      // Not the second point of the Object snap menu's action (mitcad#8194):
      // a double-click picks its first.
      if (m_once.action != SnapOnce::Off) {
        m_guideHeldPress = true;
        return true;
      }
      // The second press of a double-click, as a press (mitcad#2440).
      m_guideHeldPress = m_cursorValid && m_guideCheck && m_tool->snaps() && !m_guideCheck(&m_snap);
      if (!m_guideHeldPress) {
        const ToolHandler handler(*this, true);
        m_tool->doubleClick(m_snap);
      }
      m_overlay->update();
      return true;
    }
    // A double-click on a handle's tip makes its fit point's tangent
    // automatic again (mitcad#2627).
    if (const auto tip = tipAt(*this, e->position())) {
      m_pressed = false;
      m_dragEntity.clear();
      m_dragHandlePoint.clear();
      if (tip->own) {
        SketchOp op(*this);
        QJsonObject cmd = op.command(QStringLiteral("sketch.set_spline_tangent"));
        cmd.insert(QStringLiteral("curve"), tip->curve);
        cmd.insert(QStringLiteral("point"), tip->point);
        cmd.insert(QStringLiteral("automatic"), true);
        if (op.run(cmd)) {
          op.commit();
          qDebug().noquote() << QStringLiteral("Tangent of %1 at %2 automatic again").arg(tip->curve, tip->point);
        } else {
          op.rollback();
        }
      }
      return true;
    }
    const SketchOverlay::Hit hit = m_overlay->hitTest(e->position());
    if (hit.kind == SketchOverlay::Hit::Kind::Dimension) {
      m_pressed = false;
      m_dragDimension.clear();
      editDimension(hit.id);
      return true;
    }
    // An equal spacing's symbol (the first click selected it) opens its
    // edit panel (mitcad#221; the choice the step list shares, mitcad#2099).
    if (const QString command =
            hit.kind == SketchOverlay::Hit::Kind::Constraint ? constraintEditCommandOf(hit.id) : QString();
        !command.isEmpty()) {
      qDebug().noquote() << QStringLiteral("Double-click on %1: %2").arg(hit.id, command);
      m_host.trigger(command);
      return true;
    }
    // A text, a pattern's curve or an offset's curve the first click picked
    // opens its edit panel (P3, P4).
    // The view picks a click with its next frame and hands the pick on by a
    // queued call, so under load a click's pick can still be on its way
    // when the double-click is here (mitcad#488). Deliver the ones queued
    // already, before the selection is read: otherwise they reach the
    // command that opens and, in its input that holds the item already,
    // take the item out again (Edit QR Code then has no code to preview).
    m_host.deliverPendingPicks();
    const Selection& selected = m_host.selection();
    // A region a text's contours bound (inside a letter or its counter,
    // mitcad#1369) opens its text's panel too.
    const SelectKind kind = selected.size() == 1 ? selected.first().kind : SelectKind::None;
    if (selected.size() == 1 && selected.first().owner == m_uid &&
        (kind == SelectKind::SketchCurve || kind == SelectKind::SketchPoint || kind == SelectKind::Profile)) {
      const sketch::TextData* text = m_model.textOfPick(selected.first());
      const QString id = text != nullptr ? text->id : selected.first().name;
      // The choice the step list shares (mitcad#2089).
      const QString command = editCommandOf(selected.first());
      if (!command.isEmpty()) {
        m_pressed = false;
        m_dragEntity.clear();
        // The picks of the clicks that the view has not handled yet are
        // dropped for the same reason.
        m_viewer.cancelPointerInteraction();
        qDebug().noquote() << QStringLiteral("Double-click on %1: %2").arg(id, command);
        m_host.trigger(command);
        return true;
      }
      // A spline the first click picked gets a point where it is
      // double-clicked (Insert Point, mitcad#836).
      if (selected.first().kind == SelectKind::SketchCurve && splineAt(e->position()) == id) {
        m_pressed = false;
        m_dragEntity.clear();
        m_viewer.cancelPointerInteraction();
        qDebug().noquote() << QStringLiteral("Double-click on %1: Insert Point").arg(id);
        insertSplinePoint(id, e->position());
        return true;
      }
    }
    // Any other curve selects its closed loop, else its open chain;
    // Ctrl or Shift adds them (mitcad#1541, SketchReveal.cpp).
    if (selectChainAt(e->position(), e->modifiers())) {
      m_pressed = false;
      m_dragEntity.clear();
      m_viewer.cancelPointerInteraction();
      m_overlay->update();
      return true;
    }
    return false;
  }
  default:
    return false;
  }
}

void SketchController::forwardClick(const QMouseEvent* release) {
  // A press on geometry that did not become a drag is a click: the view
  // picks as usual.
  // Where the click was on the sketch plane, for a command that reads the
  // pointer's place on a curve (Blend Curve's ends): the view's pick place
  // is off by up to its pick tolerance.
  noteClickPlace(m_dragEntity, m_pressPosition);
  QMouseEvent press(QEvent::MouseButtonPress, m_pressPosition, m_viewer.viewWidget().mapToGlobal(m_pressPosition),
                    Qt::LeftButton, Qt::LeftButton, m_pressModifiers);
  QMouseEvent up(QEvent::MouseButtonRelease, release->position(), release->globalPosition(),
                 Qt::LeftButton, Qt::NoButton, release->modifiers());
  m_forwarding = true;
  QCoreApplication::sendEvent(&m_viewer.viewWidget(), &press);
  QCoreApplication::sendEvent(&m_viewer.viewWidget(), &up);
  m_forwarding = false;
}

void SketchController::noteClickPlace(const QString& curve, const QPointF& position) {
  if (m_model.curve(curve) == nullptr) {
    return;
  }
  if (const auto at = sketchAtF(position)) {
    constexpr int kClickPlaces = 8;
    if (m_clickPlaces.size() >= kClickPlaces) {
      m_clickPlaces.removeFirst();
    }
    m_clickPlaces.append({curve, *at, pixel()});
  }
}

void SketchController::selectAnnotation(const QString& kind, const QString& id,
                                        Qt::KeyboardModifiers modifiers) {
  SelectionItem item;
  item.kind = kind == QStringLiteral("dimension") ? SelectKind::SketchDimension
                                                  : SelectKind::SketchConstraint;
  item.owner = m_uid;
  item.name = id;
  m_host.pick({item}, modifiers);
  m_overlay->update();
}

bool SketchController::annotationAt(const QPointF& position) const {
  return annotationItemAt(position).isValid();
}

SelectionItem SketchController::annotationItemAt(const QPointF& position) const {
  if (!isActive()) {
    return SelectionItem();
  }
  const SketchOverlay::Hit hit = m_overlay->hitTest(position);
  if (!hit.valid()) {
    return SelectionItem();
  }
  SelectionItem item = annotationItem(m_uid, hit);
  return m_host.sketchClickable(item, false) ? item : SelectionItem();
}

std::vector<ToolMenuEntry> SketchController::toolMenu(const QPointF& position) {
  if (!isActive() || !m_tool || m_editor) {
    return {};
  }
  updateCursor(position);
  if (!m_cursorValid) {
    return {};
  }
  std::vector<ToolMenuEntry> entries = m_tool->menu(m_snap);
  const SketchTool* asked = m_tool.get();
  for (ToolMenuEntry& entry : entries) {
    entry.run = [this, asked, run = std::move(entry.run)] {
      // The menu is modal; a tool another one replaced meanwhile is gone.
      if (m_tool.get() != asked || !run) {
        return;
      }
      run();
      placeFields();
      m_overlay->update();
    };
  }
  return entries;
}

Selection SketchController::annotationsIn(const QRectF& area, bool crossing) const {
  Selection items;
  if (!isActive()) {
    return items;
  }
  ScopedTiming timing("sketch annotations in window");
  for (const SketchOverlay::Hit& hit : m_overlay->hitsIn(area, crossing)) {
    const SelectionItem item = annotationItem(m_uid, hit);
    if (!items.contains(item)) {
      items.append(item);
    }
  }
  return items;
}

// ---------------------------------------------------------------------------
// Drag (the solver's drag mode)

void SketchController::startDrag() {
  m_dragging = true;
  m_dragDepth = undoDepth();
  m_dragSteps = 0;
  m_dragStepUnshown = false;
  m_dragHandleRefusal.clear();
  m_dragStart = sketchAt(m_pressPosition).value_or(V2{});
  m_dragLast = m_dragStart;
  m_dragTarget = m_dragStart;
  if (!m_dragDimension.isEmpty()) {
    m_textOverride = std::make_pair(m_dragDimension, m_dragStart);
  }
  if (m_dragDimension.isEmpty()) {
    emit geometryDragStarted();
    // A value's text dragged is an edit of a revealed dimension; a drag of
    // geometry ends the reveal (mitcad#3205).
    clearReveal(QStringLiteral("a drag started"));
  }
  // A single point (a curve's end included) snaps as the Line tool's
  // points do (mitcad#1538); a curve or a selection moves as before.
  m_dropSnap = Snap();
  m_dragContact.reset();
  m_dragContactShift = V2{};
  m_dragContactSkip = contactsHeld(m_model, m_dragEntity);
  m_dragFreely = false;
  m_dropContact = false;
  m_loggedDragContact.clear();
  m_loggedDragSnap.clear();
  m_dragSkipPoints.clear();
  m_dragSkipCurves.clear();
  // A text (mitcad#1911): its anchor snaps as a point does, away from its
  // frame's rectangle, which moves with it.
  const std::optional<V2> anchor = m_dragDimension.isEmpty() && m_dragSelection.isEmpty()
                                       ? textAnchor(m_model, m_dragEntity)
                                       : std::nullopt;
  m_dragText = anchor.has_value();
  m_dragAnchor = anchor.value_or(V2{});
  m_dragAnchorLast = m_dragAnchor;
  if (const TextData* text = m_dragText ? m_model.text(m_dragEntity) : nullptr) {
    for (const QString& corner : text->frame) {
      m_dragSkipPoints.insert(corner);
    }
    for (const CurveData& c : m_model.curves) {
      if (text->frame.contains(c.start) || text->frame.contains(c.end)) {
        m_dragSkipCurves.insert(c.id);
        m_dragSkipPoints.insert(c.start);
        m_dragSkipPoints.insert(c.end);
      }
    }
  }
  m_dragSnaps = m_dragText || (m_dragDimension.isEmpty() && m_dragSelection.isEmpty() &&
                               m_model.point(m_dragEntity) != nullptr);
  if (m_dragSnaps && !m_dragText) {
    // Not onto itself, its own curves (it is their end, centre or control
    // point) and their other points (a line's end onto its other end
    // would leave nothing of the line), or what holds it already: the
    // points and curves of its active coincident constraints.
    m_dragSkipPoints.insert(m_dragEntity);
    for (const CurveData& c : m_model.curves) {
      if (c.points.contains(m_dragEntity) || c.start == m_dragEntity || c.end == m_dragEntity ||
          c.center == m_dragEntity) {
        m_dragSkipCurves.insert(c.id);
        for (const QString& own : c.points) {
          m_dragSkipPoints.insert(own);
        }
        for (const QString& own : {c.start, c.end, c.center}) {
          if (!own.isEmpty()) {
            m_dragSkipPoints.insert(own);
          }
        }
      }
    }
    for (const ConstraintData& k : m_model.constraints) {
      // The control polygon segment it is held on or at the middle of
      // (mitcad#6573), not the other segments of that spline.
      if (k.active && k.json.value(QStringLiteral("point")).toString() == m_dragEntity &&
          (k.type == QStringLiteral("segment_coincident") || k.type == QStringLiteral("segment_midpoint"))) {
        m_dragSkipCurves.insert(k.json.value(QStringLiteral("segment")).toString());
      }
      if (!k.active || k.type != QStringLiteral("coincident") || !k.refs.contains(m_dragEntity)) {
        continue;
      }
      for (const QString& ref : k.refs) {
        if (m_model.point(ref) != nullptr) {
          m_dragSkipPoints.insert(ref);
        } else if (m_model.curve(ref) != nullptr) {
          m_dragSkipCurves.insert(ref);
        } else if (const QString curve = m_model.midpointCurve(ref); !curve.isEmpty()) {
          // A curve whose midpoint it is held at (mitcad#3356) moves with it.
          m_dragSkipCurves.insert(curve);
        }
      }
    }
  }
  takeDragBodies();
  if (!m_dragHandlePoint.isEmpty()) {
    hint(tr("Drag: the handle sets the fit point's tangent, direction and length; the point stays "
            "(double-click a handle: automatic again)."));
  } else if (m_dragText) {
    // A Position X or Y that follows a formula stays where the formula puts
    // it, as a driven value does; the hint names the formula (mitcad#4328).
    const TextData* text = m_model.text(m_dragEntity);
    QStringList formulas;
    if (text != nullptr && !text->xExpression.isEmpty()) {
      formulas << QStringLiteral("X = %1").arg(text->xExpression);
    }
    if (text != nullptr && !text->yExpression.isEmpty()) {
      formulas << QStringLiteral("Y = %1").arg(text->yExpression);
    }
    if (!formulas.isEmpty()) {
      hint(tr("Drag: the text's position follows %1 and stays there; a number typed into Edit Text's "
              "Position replaces the formula.")
               .arg(formulas.join(QStringLiteral(", "))));
    } else {
      hint(tr("Drag: the text's anchor snaps to points and curves (Shift or Alt: no snap)."));
    }
  } else if (m_dragSnaps) {
    hint(tr("Drag: the point snaps to points and curves and is held where it is dropped "
            "(Shift or Alt: no snap)."));
  } else {
    hint(m_dragSelection.isEmpty()
             ? tr("Drag: the geometry follows as far as its constraints let it.")
             : tr("Drag: the selection moves together as far as its constraints let it."));
  }
}

void SketchController::takeDragBodies() {
  m_dragBody.clear();
  // A text's anchor is no point of the sketch: nothing would hold it on the
  // body (mitcad#1911). Hidden bodies (mitcad#3236) give nothing.
  if (!m_dragSnaps || m_dragText || bodiesHidden()) {
    return;
  }
  // Only what lies in the plane: the edges out of it and the section are
  // read in the background, which each step of the drag would cut short.
  std::vector<BodyItem> items;
  for (const BodyItem& item : bodyGeometry().items()) {
    // Projected already: the sketch's own point or curve there is what the
    // drag snaps to, or what holds the dragged point, which then slides
    // along it.
    if (item.inPlane && !projectedLike(m_model, item)) {
      items.push_back(item);
    }
  }
  m_dragBody.set(std::move(items));
}

void SketchController::snapDrag(const QPointF& pointer, Qt::KeyboardModifiers modifiers) {
  auto raw = sketchAt(pointer);
  if (!raw || leftOut(*raw)) {
    return;
  }
  // A text's anchor follows the pointer from where it was at the press,
  // and snaps where it comes to (mitcad#1911).
  QPointF position = pointer;
  if (m_dragText) {
    raw = m_dragAnchor + (*raw - m_dragStart);
    position = toScreen(*raw);
  }
  const bool unsnapped = dragsFreely(modifiers);
  if (unsnapped) {
    m_snap = Snap();
    m_snap.at = *raw;
    m_snap.screen = position;
  } else {
    SnapSettings settings;
    settings.model = &m_model;
    settings.toScreen = snapPlaces();
    // Not to the grid, nor onto the axes across the view: a drop away from
    // the sketch's points and curves stays where it is dropped, and a
    // point dragged across an axis does not stick to it. The origin is a
    // point to snap to, as for the drawing tools.
    settings.grid = false;
    settings.skipPoints = m_dragSkipPoints;
    settings.skipCurves = m_dragSkipCurves;
    settings.axes = false;
    // The bodies' corners, edges and round edges' centers in the plane, as
    // for the drawing tools: projected and held at the drop (mitcad#6365).
    settings.body = &m_dragBody;
    m_snap = snap(settings, *raw, position);
  }
  // For UI tests: where the dragged point snaps, when that changes.
  const QString snapped = unsnapped ? QStringLiteral("off (Shift or Alt)") : m_snap.describe();
  if (snapped != m_loggedDragSnap) {
    m_loggedDragSnap = snapped;
    qDebug().noquote() << QStringLiteral("Drag snap of %1: %2").arg(m_dragEntity, snapped);
  }
  m_overlay->update();
}

bool SketchController::holdAtDrop(const QString& point, const Snap& snap) {
  SketchOp op(*this);
  const int before = op.mark();
  op.constrain(point, snap);
  // The dragged point's own constraints may keep it off the body's edge: the
  // projection made to hold it goes too (mitcad#6365), the notice stays.
  if (snap.onBody() && op.leftOut()) {
    op.rollbackTo(before);
  }
  const bool held = op.commit();
  // For UI tests; a refusal's reason is the action's notice and logged as
  // "Constraint coincident on … not added: …".
  qDebug().noquote() << QStringLiteral("Drag of %1 dropped on %2: %3")
                            .arg(point, snap.describe(),
                                 held ? QStringLiteral("held there") : QStringLiteral("nothing added"));
  return held;
}

std::optional<CurveContact> SketchController::dragContact(const Curve2& drawn, const V2* pointer,
                                                          const QString& only) const {
  if (m_dragFreely || !addConstraintsWhileDrawing()) {
    return std::nullopt;
  }
  ContactSearch search;
  search.model = &m_model;
  search.family = drawn.type == Curve2::Type::Arc ? ContactFamily::Move : ContactFamily::Radius;
  search.a = drawn.center;
  search.drawn = drawn;
  if (pointer != nullptr) {
    search.pointer = *pointer;
  }
  search.tolerance = kContactPixels * pixel();
  search.picked = only;
  search.skip = m_dragContactSkip;
  auto contact = tangentContact(search);
  return contact && !only.isEmpty() && contact->curve != only ? std::nullopt : contact;
}

bool SketchController::settleDragContact(const QString& other) {
  // Nearer than the model lets an automatic constraint move anything.
  constexpr double kTouching = 5e-10;
  for (int correction = 0;; ++correction) {
    const CurveData* c = m_model.curve(m_dragEntity);
    const auto contact = c != nullptr ? dragContact(c->curve, nullptr, other) : std::nullopt;
    if (!contact) {
      return false;
    }
    if (contact->offset <= kTouching) {
      m_dragContact = contact;
      return true;
    }
    if (correction == 3) {
      return false;
    }
    QJsonObject cmd{{QStringLiteral("cmd"), QStringLiteral("sketch.drag")},
                    {QStringLiteral("sketch"), m_uid},
                    {QStringLiteral("entity"), m_dragEntity}};
    if (c->isCircle()) {
      cmd.insert(QStringLiteral("radius"), contact->made.radius);
    } else {
      cmd.insert(QStringLiteral("by"), xy(contact->made.center - c->curve.center));
    }
    try {
      runModel(cmd);
      ++m_dragSteps;
    } catch (const std::exception&) {
      return false;
    }
    m_host.refreshScene();
  }
}

bool SketchController::holdDragContact(const QString& curve, const CurveContact& contact) {
  SketchOp op(*this);
  op.addAuto(contactTangent(contact.curve, curve));
  const bool held = op.commit();
  // For UI tests; a refusal's reason is in the "Auto constraint skipped" line.
  qDebug().noquote() << QStringLiteral("Drag of %1 dropped touching %2: %3")
                            .arg(curve, contact.curve,
                                 held ? QStringLiteral("held there") : QStringLiteral("nothing added"));
  return held;
}

QStringList SketchController::selectionDraggedWith(const QString& entity) const {
  QStringList ids;
  bool pressed = false;
  for (const SelectionItem& item : m_host.selection()) {
    if (item.owner != m_uid ||
        (item.kind != SelectKind::SketchPoint && item.kind != SelectKind::SketchCurve)) {
      continue;
    }
    if ((m_model.point(item.name) == nullptr && m_model.curve(item.name) == nullptr) ||
        ids.contains(item.name)) {
      continue;
    }
    ids.append(item.name);
    pressed = pressed || item.name == entity;
  }
  if (!pressed || ids.size() < 2) {
    return {};
  }
  return ids;
}

QString SketchController::selectedTextAt(const QPointF& screen) const {
  const auto raw = sketchAtF(screen);
  if (!raw) {
    return QString();
  }
  const double margin = kCurvePixels * pixel();
  for (const SelectionItem& item : m_host.selection()) {
    if (item.owner != m_uid || item.kind != SelectKind::SketchCurve || !textAnchor(m_model, item.name)) {
      continue;
    }
    const TextData* text = m_model.text(item.name);
    if (text == nullptr) {
      continue;
    }
    bool any = false;
    V2 low{0.0, 0.0};
    V2 high{0.0, 0.0};
    for (const Curve2& curve : text->outline) {
      for (const V2& p : {curve.startPoint(), curve.middle(), curve.endPoint()}) {
        low = any ? V2{std::min(low.x, p.x), std::min(low.y, p.y)} : p;
        high = any ? V2{std::max(high.x, p.x), std::max(high.y, p.y)} : p;
        any = true;
      }
    }
    if (any && raw->x >= low.x - margin && raw->x <= high.x + margin && raw->y >= low.y - margin &&
        raw->y <= high.y + margin) {
      return text->id;
    }
  }
  return QString();
}

std::vector<SketchController::HandleTip> SketchController::splineHandleTips() const {
  std::vector<HandleTip> tips;
  if (!isActive()) {
    return tips;
  }
  // A tool that picks handles (mitcad#3619): every editable spline's.
  if (m_tool) {
    if (m_tool->picksHandles()) {
      tips = toolHandleTips();
    }
    return tips;
  }
  QSet<QString> shown;
  for (const SelectionItem& item : m_host.selection()) {
    if (item.owner != m_uid || item.kind != SelectKind::SketchCurve || shown.contains(item.name)) {
      continue;
    }
    const CurveData* c = m_model.curve(item.name);
    // An equation curve's formulas shape it: no handles (mitcad#2741; the
    // model lists none either), so its double-click opens Edit Equation
    // Curve wherever it lands on the curve.
    if (c == nullptr || c->type != QStringLiteral("fitted_spline") || c->reference ||
        m_model.equationOf(c->id) != nullptr) {
      continue;
    }
    shown.insert(c->id);
    for (const SplineHandle& h : c->handles) {
      if (h.drag == QStringLiteral("held")) {
        continue;
      }
      const bool lengthOnly = h.drag == QStringLiteral("length");
      if (h.before) {
        tips.push_back({c->id, h.point, false, *h.before, h.at, h.own, lengthOnly});
      }
      if (h.after) {
        tips.push_back({c->id, h.point, true, *h.after, h.at, h.own, lengthOnly});
      }
    }
  }
  return tips;
}

std::vector<SketchController::HandleTip> SketchController::toolHandleTips() const {
  std::vector<HandleTip> tips;
  for (const CurveData& c : m_model.curves) {
    if (c.type != QStringLiteral("fitted_spline") || c.reference || m_model.equationOf(c.id) != nullptr) {
      continue;
    }
    for (const SplineHandle& h : c.handles) {
      // An end a smooth join holds has no handle (mitcad#6707).
      if (h.drag == QStringLiteral("held")) {
        continue;
      }
      const bool lengthOnly = h.drag == QStringLiteral("length");
      if (h.before) {
        tips.push_back({c.id, h.point, false, *h.before, h.at, h.own, lengthOnly});
      }
      if (h.after) {
        tips.push_back({c.id, h.point, true, *h.after, h.at, h.own, lengthOnly});
      }
    }
  }
  return tips;
}

QString SketchController::handleAt(const QPointF& screen) const {
  QString best;
  double nearest = kPointPixels;
  for (const HandleTip& tip : toolHandleTips()) {
    const double d = screenDistance(toScreen(tip.tip), screen);
    if (d <= nearest) {
      nearest = d;
      best = SketchModel::handleId(tip.curve, tip.point, tip.after);
    }
  }
  return best;
}

QString SketchController::segmentAt(const QPointF& screen, double* pixels) const {
  const auto raw = sketchAtF(screen);
  if (!raw) {
    return QString();
  }
  const double px = pixel();
  QString best;
  double nearest = kCurvePixels;
  for (const CurveData& c : m_model.curves) {
    for (const SketchModel::SegmentPick& s : m_model.editableSegments(c)) {
      const double d = Curve2::line(s.from, s.to).distanceTo(*raw) / px;
      if (d <= nearest) {
        nearest = d;
        best = SketchModel::segmentId(s.curve, s.a, s.b);
      }
    }
  }
  if (pixels != nullptr) {
    *pixels = nearest;
  }
  return best;
}

QString SketchController::segmentOr(const QPointF& screen, const QString& entity, bool takesCurve) const {
  double along = 0.0;
  const QString segment = segmentAt(screen, &along);
  if (segment.isEmpty()) {
    return entity;
  }
  if (entity.isEmpty()) {
    return segment;
  }
  // The sketch's X or Y axis (its pick or the line a step made of it) gives
  // way, as to any of the sketch's own entities at the same place
  // (entityAt's kAxisTiePixels): a segment lying on an axis is picked.
  if (!m_model.axisOf(entity).isEmpty()) {
    return segment;
  }
  const CurveData* c = m_model.curve(entity);
  if (c == nullptr) {
    return entity; // a point, a midpoint, a handle, a body item: kept
  }
  const auto raw = sketchAtF(screen);
  if (!raw) {
    return entity;
  }
  // Within half a pixel the two lie on each other.
  constexpr double kSameSpotPixels = 0.5;
  const double onCurve = c->curve.distanceTo(*raw) / pixel();
  if (along + kSameSpotPixels < onCurve) {
    return segment;
  }
  const bool own = m_model.segment(segment)->curve == c->id;
  if (own && onCurve <= along + kSameSpotPixels && !takesCurve) {
    return segment;
  }
  return entity;
}

QString SketchController::overlappingSegment(const QPointF& screen, const QString& curve) const {
  double along = 0.0;
  const QString segment = segmentAt(screen, &along);
  const CurveData* c = m_model.curve(curve);
  const auto raw = sketchAtF(screen);
  if (segment.isEmpty() || c == nullptr || !raw || m_model.segment(segment)->curve != curve) {
    return QString();
  }
  constexpr double kSameSpotPixels = 1.0;
  return std::abs(c->curve.distanceTo(*raw) / pixel() - along) <= kSameSpotPixels ? segment : QString();
}

// The handle tip under the screen position `screen` (mitcad#2627), the
// nearest within a point's pick distance.
static std::optional<SketchController::HandleTip> tipAt(const SketchController& c, const QPointF& screen) {
  std::optional<SketchController::HandleTip> best;
  double nearest = kPointPixels;
  for (const SketchController::HandleTip& tip : c.splineHandleTips()) {
    const double d = screenDistance(c.toScreen(tip.tip), screen);
    if (d <= nearest) {
      nearest = d;
      best = tip;
    }
  }
  return best;
}

void SketchController::applyDrag() {
  if (!m_dragging || !m_dragPending) {
    return;
  }
  if (m_host.modelBusy()) {
    // A job computes the model (this timer ran out meanwhile): after it.
    m_dragTimer.start(10);
    return;
  }
  m_dragPending = false;
  const V2 target = m_dragTarget;
  if (!m_dragDimension.isEmpty()) {
    m_textOverride = std::make_pair(m_dragDimension, target);
    m_dragStepUnshown = true;
    m_overlay->update();
    return;
  }
  // The circle or arc a dragged one comes to touch (mitcad#8098).
  std::optional<CurveContact> contact;
  // An arc dragged (W-484): its center as the pointer alone would have it, and
  // what this step's contact adds to that.
  std::optional<V2> arcAlone;
  V2 contactAdded;
  QJsonObject cmd{{QStringLiteral("cmd"), QStringLiteral("sketch.drag")},
                  {QStringLiteral("sketch"), m_uid}};
  if (!m_dragHandlePoint.isEmpty()) {
    // A fit point spline's tangent handle (mitcad#2627): its tip to the
    // cursor; the point stays.
    cmd = QJsonObject{{QStringLiteral("cmd"), QStringLiteral("sketch.set_spline_tangent")},
                      {QStringLiteral("sketch"), m_uid},
                      {QStringLiteral("curve"), m_dragEntity},
                      {QStringLiteral("point"), m_dragHandlePoint},
                      {QStringLiteral("side"), m_dragHandleAfter ? QStringLiteral("after") : QStringLiteral("before")},
                      {QStringLiteral("to"), xy(target)}};
  } else if (m_dragText) {
    // A text (mitcad#1911): Move/Copy's model command, by the offset from
    // where the last step put its anchor to where the pointer takes it.
    if (dist(target, m_dragAnchorLast) == 0.0) {
      return;
    }
    cmd = QJsonObject{{QStringLiteral("cmd"), QStringLiteral("sketch.move")},
                      {QStringLiteral("sketch"), m_uid},
                      {QStringLiteral("texts"), QJsonArray{m_dragEntity}},
                      {QStringLiteral("by"), xy(target - m_dragAnchorLast)}};
  } else if (!m_dragSelection.isEmpty()) {
    // The selection together (mitcad#837), in one sketch.drag: by the
    // offset that brings the grabbed point to the cursor, as a curve's
    // single drag does.
    V2 grabbed = m_dragLast;
    if (const auto p = m_model.pointAt(m_dragEntity)) {
      grabbed = *p;
    } else if (const CurveData* c = m_model.curve(m_dragEntity)) {
      grabbed = c->curve.nearest(m_dragLast);
    } else {
      return;
    }
    cmd.insert(QStringLiteral("entities"), QJsonArray::fromStringList(m_dragSelection));
    cmd.insert(QStringLiteral("by"), xy(target - grabbed));
  } else if (m_model.point(m_dragEntity) != nullptr) {
    cmd.insert(QStringLiteral("entity"), m_dragEntity);
    cmd.insert(QStringLiteral("to"), xy(target));
  } else if (const CurveData* c = m_model.curve(m_dragEntity)) {
    cmd.insert(QStringLiteral("entity"), m_dragEntity);
    if (c->isCircle()) {
      const double radius = std::max(dist(target, c->curve.center), 1e-3);
      contact = dragContact(Curve2::circle(c->curve.center, radius), &target);
      cmd.insert(QStringLiteral("radius"), contact ? contact->made.radius : radius);
    } else if (c->isEllipse()) {
      // An ellipse's or elliptical arc's rim (mitcad#3899): the grabbed
      // point and where it goes, so the model can change the radii its
      // held points leave free when the curve cannot move along.
      const V2 grabbed = c->curve.nearest(m_dragLast);
      cmd.insert(QStringLiteral("from"), xy(grabbed));
      cmd.insert(QStringLiteral("to"), xy(target));
    } else if (c->isArc()) {
      // As another curve below, but from where the pointer alone would have
      // the arc: what touching another curve added is taken off first, else a
      // slow drag away from the contact is taken back at each step (W-484).
      Curve2 moved = c->curve;
      moved.center = moved.center - m_dragContactShift;
      arcAlone = moved.center;
      const V2 by = target - moved.nearest(m_dragLast);
      moved.center = moved.center + by;
      contact = dragContact(moved, nullptr);
      if (contact) {
        contactAdded = contact->made.center - moved.center;
      }
      cmd.insert(QStringLiteral("by"),
                 xy(contact ? contact->made.center - c->curve.center : by - m_dragContactShift));
    } else {
      // The point of the curve that was grabbed follows the cursor.
      cmd.insert(QStringLiteral("by"), xy(target - c->curve.nearest(m_dragLast)));
    }
  } else {
    return;
  }
  // One step of the drag (mitcad#670): the model's sketch.drag ("command")
  // and the scene ("refresh"), which reads the sketch once for the view and
  // sketch mode ("sketch query", "sketch reload"; mitcad#679); the frame
  // that shows it follows ("frame").
  ScopedTiming timing("sketch drag step");
  const QString dragged = m_dragEntity;
  timing.setDetail(dragged);
  // How long this thread waited for a processor in the step (mitcad#4899):
  // a loaded machine's part of a slow step, apart from the step's work.
  const double waitedFrom = timingLogged() ? processorWaitMs() : -1.0;
  bool stepped = false;
  try {
    runModel(cmd);
    stepped = true;
    ++m_dragSteps;
    m_dragLast = target;
    if (m_dragText) {
      m_dragAnchorLast = target;
    }
  } catch (const std::exception& e) {
    // Fixed geometry does not move. A handle drag keeps why, which the
    // status line says when the drag ends without a change (mitcad#4728).
    if (!m_dragHandlePoint.isEmpty() && m_dragHandleRefusal.isEmpty()) {
      m_dragHandleRefusal = errorText(e).trimmed();
      const QString refusal = QString(m_dragHandleRefusal).replace(QLatin1Char('\n'), QLatin1Char(' '));
      qDebug().noquote() << QStringLiteral("Handle drag of %1 at %2 refused: %3")
                                .arg(m_dragEntity, m_dragHandlePoint, logname::text(refusal));
    }
  }
  const QScopedValueRollback<bool> refreshing(m_refreshingDrag, true);
  m_dragStepUnshown = true; // the next step after the frame that shows this one
  m_host.refreshScene(); // reloads the sketch being edited
  m_dragContact.reset();
  const auto center = [this] {
    const CurveData* c = m_model.curve(m_dragEntity);
    return c != nullptr ? c->curve.center : V2{};
  };
  if (arcAlone && stepped) {
    // As far as its constraints let it; a refused step leaves it as it was.
    arcAlone = center() - contactAdded;
  }
  const bool settled = !contact || settleDragContact(contact->curve);
  if (arcAlone) {
    m_dragContactShift = center() - *arcAlone; // the corrections included
  }
  if (!settled) {
    // Its constraints keep it from touching: where the pointer puts it, and
    // that curve is not tried again in this drag.
    m_dragContactSkip.insert(contact->curve);
    m_dragPending = true;
    applyDrag();
    return;
  }
  // For UI tests, when it changes.
  const QString touching = m_dragContact ? QStringLiteral("%1 at (%2, %3)")
                                               .arg(m_dragContact->curve)
                                               .arg(m_dragContact->at.x, 0, 'f', 3)
                                               .arg(m_dragContact->at.y, 0, 'f', 3)
                                         : QString();
  if (touching != m_loggedDragContact) {
    m_loggedDragContact = touching;
    qDebug().noquote() << QStringLiteral("Drag tangent of %1: %2")
                              .arg(dragged, touching.isEmpty() ? QStringLiteral("none") : touching);
  }
  if (const double waitedTo = waitedFrom >= 0.0 ? processorWaitMs() : -1.0; waitedTo >= 0.0) {
    timing.setDetail(
        QStringLiteral("%1, waited for a processor %2 ms").arg(dragged).arg(waitedTo - waitedFrom, 0, 'f', 2));
  }
}

// Pointer moves can come many times faster than frames, and the platforms do
// not all merge them: each one's snap, preview or drag step was worked out,
// most of them never seen, while the ones after it waited in the queue
// (mitcad#8159, GitHub mitcad/Mitcad#2161).
bool SketchController::holdsMove(const QMouseEvent& move) {
  if (!m_tool && !m_dragging) {
    return false;
  }
  watchFrames();
  if (m_moveMs < kMoveBudgetMs) {
    return false;
  }
  m_heldMove.reset(static_cast<QMouseEvent*>(move.clone()));
  if (!m_moveTimer.isActive()) {
    m_moveTimer.start(0); // after the moves that wait in the queue, or beforeFrame
  }
  return true;
}

void SketchController::giveHeldMove() {
  m_moveTimer.stop();
  m_moveMs = 0.0;
  const std::unique_ptr<QMouseEvent> move = std::move(m_heldMove);
  if (move != nullptr && isActive()) {
    viewerEvent(move.get());
  }
}

// Hears the view's window being asked to paint (beforeFrame). Looked up at each
// move, for the view can have been moved to another window.
void SketchController::watchFrames() {
  QWidget* const window = m_viewWidget != nullptr ? m_viewWidget->window() : nullptr;
  if (window == m_frameWindow.data()) {
    return;
  }
  stopWatchingFrames();
  m_frameWindow = window;
  if (window != nullptr && window != m_viewWidget.data()) {
    window->installEventFilter(this);
  }
}

void SketchController::stopWatchingFrames() {
  if (m_frameWindow != nullptr && m_frameWindow.data() != m_viewWidget.data()) {
    m_frameWindow->removeEventFilter(this);
  }
  m_frameWindow.clear();
}

// The window is about to paint, but does not yet: what waits for the queue to
// empty goes into this frame. A timer of 0 ms alone can run out after it, and
// the frame then shows the place before the waiting moves (mitcad#8159).
void SketchController::beforeFrame() {
  if (m_heldMove != nullptr) {
    giveHeldMove();
  }
  if (m_dragging && m_dragPending && !m_dragStepUnshown) {
    m_dragTimer.stop();
    applyDrag();
  }
}

// Called as the frame is presented: a step starts from the event loop, not
// inside the view's composition.
void SketchController::framePresented() {
  m_moveMs = 0.0;
  if (std::exchange(m_dragStepUnshown, false) && m_dragging && m_dragPending && m_dragTimer.isActive()) {
    m_dragTimer.start(0);
  }
}

void SketchController::interruptDrag() {
  if (!m_pressed && !m_dragging) {
    return;
  }
  m_pressed = false;
  if (!m_dragging) {
    m_dragEntity.clear();
    m_dragSelection.clear();
    m_dragDimension.clear();
    m_dragHandlePoint.clear();
    return;
  }
  // The steps so far stay; the one waiting is dropped. The drag's last
  // step may be the job now running: what ends it waits for that.
  m_dragging = false;
  m_dragPending = false;
  m_dragTimer.stop();
  qDebug().noquote() << QStringLiteral("Drag of %1 ended by a dialog").arg(
      m_dragEntity.isEmpty() ? m_dragDimension : m_dragEntity);
  m_host.whenIdle(this, [this] {
    if (isActive()) {
      endDrag();
    }
  });
}

void SketchController::endDrag() {
  m_dragTimer.stop();
  applyDrag();
  m_dragging = false;
  m_pressed = false;
  if (!m_dragDimension.isEmpty()) {
    const QString id = m_dragDimension;
    const V2 at = m_textOverride ? m_textOverride->second : m_dragTarget;
    m_dragDimension.clear();
    m_textOverride.reset();
    SketchOp op(*this);
    QJsonObject cmd = op.command(QStringLiteral("sketch.set_dimension_text"));
    cmd.insert(QStringLiteral("dimension"), id);
    cmd.insert(QStringLiteral("text"), xy(at));
    if (op.run(cmd)) {
      op.commit();
      qDebug().noquote() << QStringLiteral("Moved dimension %1 to (%2, %3)").arg(id).arg(at.x).arg(at.y);
    } else {
      op.rollback();
    }
    return;
  }
  const QString entity = m_dragEntity;
  const QStringList together = m_dragSelection;
  const QString handlePoint = std::exchange(m_dragHandlePoint, QString());
  // Where a single point was dropped (mitcad#1538): none when it was not
  // released (a dialog ended the drag), with Shift or Alt, or away from
  // the sketch's points and curves. A text's anchor is not held there
  // (mitcad#1911): it is no point of the sketch.
  const Snap dropped = m_dragText ? Snap() : m_dropSnap;
  m_dropSnap = Snap();
  // Where a circle or an arc was released touching another (mitcad#8098).
  const std::optional<CurveContact> contact =
      std::exchange(m_dropContact, false) ? m_dragContact : std::optional<CurveContact>();
  m_dragContact.reset();
  m_dragContactShift = V2{};
  m_dragContactSkip.clear();
  m_dragSnaps = false;
  m_dragText = false;
  m_snap = Snap();
  m_snap.at = m_dragLast;
  m_dragEntity.clear();
  m_dragSelection.clear();
  if (!together.isEmpty()) {
    qDebug().noquote() << QStringLiteral("Drag of the selection: %1").arg(together.join(QLatin1Char(' ')));
  }
  // Held where it was dropped, in the drag's undo step (merged below).
  const bool held = m_dragSteps > 0 && ((dropped.onGeometry() && holdAtDrop(entity, dropped)) ||
                                       (contact && holdDragContact(entity, *contact)));
  if (m_dragSteps > 1 || held) {
    try {
      runModel({{QStringLiteral("cmd"), QStringLiteral("merge_undo")},
                {QStringLiteral("depth"), m_dragDepth},
                {QStringLiteral("label"), QStringLiteral("Drag in %1").arg(m_model.name)}});
    } catch (const std::exception&) {
      // Each step stays its own.
    }
  }
  if (m_dragSteps == 0 && !handlePoint.isEmpty()) {
    m_host.refreshScene();
    // The model's reason in words when it gave one (its handle dimensions
    // hold the handle, mitcad#4728).
    if (!m_dragHandleRefusal.isEmpty()) {
      hint(tr("The handle did not move: %1").arg(mitcad::modelMessage(m_dragHandleRefusal)));
    } else {
      hint(tr("The tangent did not change: a handle needs a length, and where a tangency holds the "
              "direction it stays on the side the curve runs to."));
    }
    qDebug().noquote() << QStringLiteral("Tangent handle of %1 at %2 did not change").arg(entity, handlePoint);
    return;
  }
  if (m_dragSteps == 0) {
    m_host.refreshScene(); // restore profiles even when the solver refused every step
    hint(tr("Fully constrained or fixed geometry does not move."));
    qDebug().noquote() << QStringLiteral("Drag of %1 did not move it").arg(entity);
    return;
  }
  if (!handlePoint.isEmpty()) {
    // For UI tests (mitcad#2627).
    qDebug().noquote() << QStringLiteral("Dragged the tangent handle of %1 at %2 to (%3, %4)")
                              .arg(entity, handlePoint)
                              .arg(m_dragLast.x, 0, 'f', 3)
                              .arg(m_dragLast.y, 0, 'f', 3);
    m_host.refreshScene();
    return;
  }
  // Where the dragged point is, the curve's point nearest the cursor, or
  // the text's anchor (mitcad#1911).
  V2 at = m_dragLast;
  if (const auto p = m_model.pointAt(entity)) {
    at = *p;
  } else if (const CurveData* c = m_model.curve(entity)) {
    at = c->curve.nearest(m_dragLast);
  } else if (const auto anchor = textAnchor(m_model, entity)) {
    at = *anchor;
  }
  qDebug().noquote() << QStringLiteral("Dragged %1 to (%2, %3)")
                            .arg(entity)
                            .arg(at.x, 0, 'f', 3)
                            .arg(at.y, 0, 'f', 3);
  m_host.refreshScene();
}

// ---------------------------------------------------------------------------
// Typed values

int SketchController::fieldIndex(const QString& id) const {
  for (int i = 0; i < m_fields.size(); ++i) {
    if (m_fields[i].spec.id == id) {
      return i;
    }
  }
  return -1;
}

void SketchController::setFields(const QVector<FieldSpec>& fields) {
  clearFields();
  // Preferences' Value field width, read as the tool starts (mitcad#5161).
  const int characters = valueFieldCharacters();
  for (const FieldSpec& spec : fields) {
    Field field;
    field.spec = spec;
    auto* edit = new QLineEdit(&m_viewer.viewWidget());
    edit->setObjectName(QStringLiteral("sketchField_") + spec.id);
    edit->setStyleSheet(fieldStyle(false));
    // With the fx button (mitcad#567); a longer text widens it (mitcad#1724).
    // A numeric field with room for the characters Value field width asks
    // for, as wide as always by default (mitcad#5161); the Text tool's
    // keeps its own.
    const int numericWidth = valueFieldWidth(characters, edit->fontMetrics());
    field.baseWidth = spec.kind == FieldSpec::Kind::Text ? 140 : numericWidth;
    edit->setFixedWidth(field.baseWidth);
    edit->setToolTip(spec.label);
    edit->setPlaceholderText(spec.label);
    // The native inline editor's rule for the same (mitcad#7294).
    edit->setProperty("nativeInlineLeavesHistory", true);
    auto* label = new QLabel(spec.label, &m_viewer.viewWidget());
    label->setObjectName(QStringLiteral("sketchFieldLabel_") + spec.id);
    label->setStyleSheet(fieldLabelStyle(darkFields()));
    label->setAttribute(Qt::WA_TransparentForMouseEvents);
    label->adjustSize();
    field.label = label;
    edit->installEventFilter(this);
    if (spec.kind != FieldSpec::Kind::Text) {
      // Parameter suggestions and the fx browser (mitcad#567).
      ParameterFieldOptions suggest;
      suggest.kind = spec.kind == FieldSpec::Kind::Angle                                        ? ParameterKind::Angle
                     : spec.kind == FieldSpec::Kind::Count || spec.kind == FieldSpec::Kind::Ratio ? ParameterKind::Unitless
                                                                                                : ParameterKind::Length;
      suggest.sketch = m_uid;
      suggest.label = QStringLiteral("sketch %1").arg(spec.id);
      // Up, Down and the wheel step a plain value (mitcad#1254), down to
      // the tool's minimum: a size the tool refuses at 0 (a circle's
      // diameter, core/sketch/src/tools.rs) above 0; the one count a tool
      // asks for is a polygon's sides, 3 to 256 (tools.rs, polygon).
      // Not a ratio between 0 and 1 (a conic's Rho), whose steps of 1
      // would leave its range at once.
      suggest.steps = spec.kind != FieldSpec::Kind::Ratio;
      suggest.stepLimit.minimum = spec.stepMinimum;
      suggest.stepLimit.above = spec.stepAboveMinimum;
      if (spec.kind == FieldSpec::Kind::Count) {
        // A polygon's sides from 3; a count with a minimum of its own
        // (Control Point Spline's Degree from 1, mitcad#4358) from that.
        suggest.stepLimit.minimum = std::isfinite(spec.stepMinimum) ? spec.stepMinimum : 3.0;
        suggest.stepLimit.above = false;
      }
      // A parameter's row clicked in the Parameters window goes in while
      // this field has the keyboard (mitcad#4577).
      suggest.rowInsert = true;
      ParameterField* stepping = ParameterField::attach(edit, suggest);
      // Its fx button's presses pass to the view as the field's do
      // (fieldMouse(), mitcad#671), and so do its step buttons' until the
      // field is typed into (mitcad#2327). The pointer's moves over the fx
      // button too: Qt drops the moves with no button held over a widget
      // that does not track the mouse, before any filter sees them, so a
      // pointer that jumped onto it was lost to the tool (mitcad#7599).
      for (QToolButton* button : edit->findChildren<QToolButton*>()) {
        button->setMouseTracking(true);
        button->installEventFilter(this);
      }
      if (QWidget* buttons = stepping != nullptr ? stepping->stepButtons() : nullptr) {
        buttons->installEventFilter(this);
        // The value keeps its room beside them.
        field.baseWidth += ParameterField::stepButtonsRoom(edit);
        edit->setFixedWidth(field.baseWidth);
      }
      if (numericWidth != kValueFieldWidth) {
        qDebug().noquote() << QStringLiteral("Sketch field %1 starts %2 px wide, not %3 px: %4 characters")
                                  .arg(spec.id)
                                  .arg(field.baseWidth)
                                  .arg(field.baseWidth - numericWidth + kValueFieldWidth)
                                  .arg(characters);
      }
    }
    const int index = static_cast<int>(m_fields.size());
    connect(edit, &QLineEdit::textEdited, this, [this, index] { fieldEdited(index); });
    field.edit = edit;
    m_fields.append(field);
  }
  placeFields();
  for (const Field& field : m_fields) {
    if (!showNativeInlineEditor(field.edit)) {
      field.edit->show();
    }
  }
  if (!m_fields.isEmpty()) {
    if (!focusNativeInlineEditor(m_fields.first().edit)) {
      m_fields.first().edit->setFocus();
    }
    m_fields.first().edit->selectAll();
  }
}

void SketchController::clearFields() {
  const bool hadFocus =
      std::any_of(m_fields.begin(), m_fields.end(), [](const Field& f) {
        return f.edit && (f.edit->hasFocus() || nativeInlineEditorFocused(f.edit));
      });
  for (Field& field : m_fields) {
    if (field.label) {
      field.label->hide();
      field.label->deleteLater();
    }
    if (field.edit) {
      hideNativeInlineEditor(field.edit);
      field.edit->hide();
      field.edit->deleteLater();
    }
  }
  m_fields.clear();
  m_loggedFieldPlaces.clear();
  if (hadFocus) {
    m_viewer.viewWidget().setFocus();
  }
}

bool SketchController::darkFields() const { return darkValueFields() && m_viewer.backgroundDark(); }

QString SketchController::fieldStyle(bool invalid) const { return valueFieldStyle(invalid, darkFields()); }

void SketchController::restyleFields() {
  const bool dark = darkFields();
  // The placed dimensions' labels follow with them (mitcad#6956).
  m_overlay->update();
  m_overlay->logDimensionHalos();
  const bool open = !m_fields.isEmpty() || !m_editor.isNull();
  for (Field& field : m_fields) {
    if (field.edit) {
      // The fx button and the step arrows follow the field's palette
      // (ParameterField: PaletteChange, StyleChange).
      field.edit->setStyleSheet(fieldStyle(field.typed && !field.valid));
    }
    if (field.label) {
      field.label->setStyleSheet(fieldLabelStyle(dark));
    }
  }
  if (m_editor) {
    m_editor->setStyleSheet(fieldStyle(m_editor->property("nativeInlineInvalid").toBool()));
  }
  if (m_editorLabel) {
    m_editorLabel->setStyleSheet(editorNameStyle(dark));
  }
  if (m_editorSize) {
    const QList<QToolButton*> buttons = m_editorSize->findChildren<QToolButton*>();
    for (QToolButton* button : buttons) {
      button->setStyleSheet(sizeSwitchStyle(dark));
    }
  }
  if (m_editorTolerance) {
    m_editorTolerance->setStyleSheet(sizeSwitchStyle(dark));
  }
  if (open) {
    qDebug().noquote() << QStringLiteral("Sketch value fields restyled %1")
                              .arg(dark ? QStringLiteral("dark") : QStringLiteral("light"));
  }
}

FieldRoom SketchController::fieldRoom() const {
  const QSize view = m_viewer.viewWidget().size();
  const int top = std::clamp(m_viewer.topCardsBottom(), 0, view.height());
  FieldRoom room;
  room.area = QRectF(0.0, top, view.width(), view.height() - top);
  for (const QRect& card : m_viewer.coveredRects()) {
    if (!card.isEmpty()) {
      room.cards.emplace_back(card);
    }
  }
  return room;
}

AlignmentCues SketchController::alignmentCues() const {
  AlignmentCues cues;
  if (m_tool) {
    for (const QString& id : m_alignPoints) {
      const std::optional<V2> at = id == originPick() ? std::optional<V2>(V2{}) : m_model.pointAt(id);
      if (at) {
        cues.sources.push_back(toScreen(*at));
      }
    }
  }
  if (!m_cursorValid) {
    return cues;
  }
  const auto add = [this, &cues](const Snap& snap) {
    for (const auto& [from, to] : alignmentGuides(m_model, snap)) {
      for (const QPolygonF& piece : screenPieces({from, to})) {
        cues.guides.push_back(piece);
      }
    }
  };
  if (m_tool) {
    add(m_guideOnlySnap);
  }
  add(m_snap);
  return cues;
}

void SketchController::placeFields() {
  if (m_fields.isEmpty()) {
    return;
  }
  ToolPreview preview;
  if (m_tool) {
    m_tool->paint(preview);
  }
  const Projection projection{[this](const V2& p) { return toScreen(p); }, pixel(), faceBend()};
  // What the fields keep off (mitcad#4283): the curves and points the
  // tool's next click makes, normal or construction, as the overlay draws
  // them; not its guides nor what it acts on.
  PreviewInk ink;
  for (const ToolPreview::Path& path : preview.paths) {
    if (path.style != ToolPreview::Style::Draw && path.style != ToolPreview::Style::Construction) {
      continue;
    }
    const QPolygonF drawn = screenPath(path.points, path.closed);
    for (int i = 1; i < drawn.size(); ++i) {
      ink.segments.emplace_back(drawn.at(i - 1), drawn.at(i));
    }
  }
  for (const V2& p : preview.points) {
    const QPointF s = toScreen(p);
    ink.points.emplace_back(s.x() - 3.0, s.y() - 3.0, 6.0, 6.0);
  }
  // And Point Alignment's marks and guides on show (mitcad#7600).
  const AlignmentCues cues = alignmentCues();
  QPointF fallback = m_cursor + QPointF(20.0, 16.0);
  QVector<QRectF> occupied;
  // While a drawing tool waits for a point, its next click goes where the
  // pointer is: no field, nor its fx button, may lie there (mitcad#671).
  const bool keepOff = m_tool && m_cursorValid;
  const FieldRoom room = fieldRoom();
  for (Field& field : m_fields) {
    field.valuePlace.reset();
    field.asked = QRectF();
    if (!field.edit) {
      continue;
    }
    const QSize size = field.edit->sizeHint();
    QPointF at = fallback;
    bool geometric = false;
    // Away from what the value measures, from it to the value.
    QPointF outward;
    for (const auto& value : preview.fieldDimensions) {
      if (value.field != field.spec.id) {
        continue;
      }
      const auto shape = dimensionShape(value.dimension, value.model, projection, QString());
      if (shape.valid) {
        at = shape.textAt - QPointF(field.edit->width() / 2.0, size.height() / 2.0);
        geometric = true;
        if (const auto from = measuredFrom(value)) {
          outward = shape.textAt - toScreen(*from);
        }
      }
      break;
    }
    // Clamp the complete labelled row before resolving collisions; a
    // label must never cover its editor at the left edge of the view.
    const int labelWidth = !geometric && field.label ? field.label->width() + 4 : 0;
    const int maxX = std::max(0, m_viewer.viewWidget().width() - field.edit->width());
    const int maxY = std::max(0, m_viewer.viewWidget().height() - size.height());
    int x = std::clamp(static_cast<int>(at.x()), std::min(labelWidth, maxX), maxX);
    int y = std::clamp(static_cast<int>(at.y()), 0, maxY);
    const int height = std::max(size.height(), field.edit->height());
    // Its value's place in the view, where the field lies on its dimension.
    const QPointF valueAt(x + field.edit->width() / 2.0, y + size.height() / 2.0);
    const QRectF onValue(x - labelWidth, y, field.edit->width() + labelWidth, height);
    field.asked = QRectF(at.x() - labelWidth, at.y(), onValue.width(), onValue.height());
    // Off the geometry being drawn (mitcad#4283) and the alignment cues
    // (mitcad#7600): a field that crosses them moves outward, along its
    // dimension's offset, until it is clear, by three field heights at
    // most, and stays in the view.
    if (geometric) {
      const QRectF clear = clearOfInkAndCues(QRectF(x, y, field.edit->width(), height), outward, ink, cues,
                                             kFieldInkPadding, kFieldInkMoveLimit * size.height());
      x = std::clamp(static_cast<int>(std::lround(clear.left())), 0, maxX);
      y = std::clamp(static_cast<int>(std::lround(clear.top())), 0, maxY);
    }
    const auto row = [&](int top) {
      return QRectF(x - labelWidth, top, field.edit->width() + labelWidth, size.height());
    };
    for (const QRectF& other : occupied) {
      if (other.adjusted(-4, -4, 4, 4).intersects(row(y))) {
        const int below = static_cast<int>(other.bottom()) + 7;
        y = below <= maxY ? below : std::max(0, static_cast<int>(other.top()) - size.height() - 7);
      }
    }
    int left = x;
    // The whole editor, as tall as it is shown, with its label.
    const QRectF shown(x - labelWidth, y, field.edit->width() + labelWidth, height);
    if (keepOff && coversPointer(shown, m_cursor)) {
      const QPointF belongs = at + QPointF(field.edit->width() / 2.0, size.height() / 2.0);
      const QRectF clear = clearPlace(shown, belongs - m_cursor, room, occupied, m_cursor);
      left = static_cast<int>(std::lround(clear.left())) + labelWidth;
      y = static_cast<int>(std::lround(clear.top()));
    }
    // Under a card over the view or past the view's edge there: the whole
    // row to the place nearest its value that is off them, off the pointer
    // and the other fields (mitcad#6950). Off the preview too where that
    // moves it no further than mitcad#4283 does. A field away from the
    // cards stays where the rules above put it.
    if (!inRoom(QRectF(left - labelWidth, y, onValue.width(), height), room)) {
      const PlaceTaken taken = [&](const QRectF& place) {
        return overlapsField(place, occupied) || (keepOff && coversPointer(place, m_cursor));
      };
      const PlaceTaken takenOrInk = [&](const QRectF& place) {
        return taken(place) ||
               crossesInk(place.adjusted(-kFieldInkPadding, -kFieldInkPadding, kFieldInkPadding, kFieldInkPadding), ink);
      };
      const PlaceTaken underPointer = [&](const QRectF& place) { return keepOff && coversPointer(place, m_cursor); };
      const QPointF away = m_cursorValid ? onValue.center() - m_cursor : QPointF();
      QRectF placed = placeInRoom(onValue, onValue.width() - fieldButtonsWidth(*field.edit), away, room,
                                  {taken, underPointer});
      if (geometric) {
        const std::optional<QRectF> offInk = nearestPlace(onValue, away, room, takenOrInk);
        if (offInk && moveCost(onValue, *offInk, QPointF()) <=
                          moveCost(onValue, placed, QPointF()) + kFieldInkMoveLimit * size.height()) {
          placed = *offInk;
        }
      }
      left = static_cast<int>(std::lround(placed.left())) + labelWidth;
      y = static_cast<int>(std::lround(placed.top()));
    }
    // Any of these may have put the field, with its label, back over an
    // alignment cue, or the way outward runs along a guide: checked where
    // it ends up (mitcad#7600).
    if (!cues.empty()) {
      const PlaceTaken taken = [&](const QRectF& place) {
        return overlapsField(place, occupied) || (keepOff && coversPointer(place, m_cursor));
      };
      const QPointF away = geometric ? outward : m_cursorValid ? onValue.center() - m_cursor : QPointF();
      const QRectF placed = recheckedOffCues(onValue, QRectF(left - labelWidth, y, onValue.width(), height), away,
                                             room, taken, ink, cues, kFieldInkMoveLimit * size.height());
      left = static_cast<int>(std::lround(placed.left())) + labelWidth;
      y = static_cast<int>(std::lround(placed.top()));
    }
    field.edit->move(left, y);
    occupied.append(QRectF(left - labelWidth, y, field.edit->width() + labelWidth, size.height()));
    field.edit->setProperty("sketchDimensionPreview", geometric);
    // Moved off its value (clear of the preview, of another field or of
    // the pointer): its dimension stays at its value's place, joined to
    // the field by a leader (SketchOverlay::paintPreview).
    if (geometric && fieldLeader(QRectF(left, y, field.edit->width(), height), valueAt)) {
      field.valuePlace = valueAt;
    }
    if (field.label) {
      field.label->setVisible(!geometric);
      field.label->move(std::max(0, left - field.label->width() - 4), y);
      field.label->raise();
    }
    if (!geometric) {
      fallback.ry() += size.height() + 7.0;
    }
  }
}

void SketchController::fieldEdited(int index) {
  if (index < 0 || index >= m_fields.size()) {
    return;
  }
  readField(m_fields[index]);
  if (m_tool) {
    m_tool->fieldsEdited();
  }
  if (m_once.ownFields) {
    updateCursor(m_cursor); // From's offset (mitcad#8194)
    if (m_tool && m_cursorValid) {
      moveTool();
    }
  }
  placeFields();
  m_overlay->update();
}

void SketchController::setFieldText(const QString& id, const QString& text) {
  const int i = fieldIndex(id);
  if (i < 0 || !m_fields[i].edit || m_fields[i].edit->text() == text) {
    return;
  }
  m_fields[i].edit->setText(text);
  readField(m_fields[i]);
  placeFields();
  m_overlay->update();
}

void SketchController::focusFields() {
  if (m_fields.isEmpty() || !m_fields.first().edit) {
    return;
  }
  QLineEdit* edit = m_fields.first().edit;
  // Not as Tab does: what is typed already is not selected.
  if (!focusNativeInlineEditor(edit)) {
    edit->setFocus(Qt::OtherFocusReason);
  }
}

void SketchController::readField(Field& field) {
  const QString text = field.edit ? field.edit->text().trimmed() : QString();
  field.typed = !text.isEmpty();
  field.engaged = field.engaged || field.typed;
  field.valid = false;
  QString problem;
  if (field.typed) {
    field.valid = evaluate(text, field.spec.kind, field.expression, field.value, problem);
  }
  if (field.edit) {
    field.edit->setStyleSheet(fieldStyle(field.typed && !field.valid));
    field.edit->setProperty("nativeInlineInvalid", field.typed && !field.valid);
    field.edit->setProperty("nativeInlineLeavesHistory", !field.typed);
    field.edit->setToolTip(problem);
    fitField(field); // placed below with its new width
  }
  qDebug().noquote() << QStringLiteral("Sketch value %1: %2%3")
                            .arg(field.spec.id, text,
                                 field.valid ? QStringLiteral(" = %1").arg(field.expression)
                                 : field.typed ? QStringLiteral(" is invalid: %1").arg(logname::text(problem))
                                               : QString());
}

bool SketchController::fitField(Field& field) {
  if (!field.edit || field.baseWidth <= 0) {
    return false;
  }
  const int labelWidth = field.label && !field.label->isHidden() ? field.label->width() + 4 : 0;
  const int widest = static_cast<int>(widestPlace(field.edit->sizeHint().height(), fieldRoom())) - labelWidth;
  const FieldFit fit = fieldFit(*field.edit, field.baseWidth, m_viewer.viewWidget().width(), widest);
  if (fit.width == field.edit->width()) {
    return false;
  }
  // placeFields() keeps the wider field inside the view and off the point
  // the next click places (mitcad#671); the native inline editor follows
  // its size.
  field.edit->setFixedWidth(fit.width);
  qDebug().noquote() << QStringLiteral("Sketch field %1 is %2 px wide: its text %3 px, room %4 px")
                            .arg(field.spec.id)
                            .arg(fit.width)
                            .arg(fit.text)
                            .arg(fit.room);
  return true;
}

void SketchController::fitEditor() {
  if (!m_editor || m_editorBaseWidth <= 0) {
    return;
  }
  const int widest = static_cast<int>(widestPlace(m_editor->sizeHint().height(), fieldRoom()));
  const FieldFit fit = fieldFit(*m_editor, m_editorBaseWidth, m_viewer.viewWidget().width(), widest);
  if (fit.width == m_editor->width()) {
    keepEditorClear(); // the R/Ø switch widened it
    return;
  }
  // It grows to the right from where it opened, moved only as far as the
  // view's edges and the cards over the view need.
  m_editor->setFixedWidth(fit.width);
  keepEditorClear();
  qDebug().noquote() << QStringLiteral("Sketch value editor is %1 px wide: its text %2 px, room %3 px")
                            .arg(fit.width)
                            .arg(fit.text)
                            .arg(fit.room);
}

QPoint SketchController::editorPlace(const QLineEdit& edit, const QRectF& box) const {
  const QRectF placed =
      placeInRoom(box, box.width() - fieldButtonsWidth(edit), QPointF(), fieldRoom(), std::vector<PlaceTaken>());
  return {static_cast<int>(std::lround(placed.left())), static_cast<int>(std::lround(placed.top()))};
}

void SketchController::keepEditorClear() {
  if (!m_editor) {
    return;
  }
  const QPoint at = editorPlace(
      *m_editor, QRectF(m_editor->x(), m_editor->y(), m_editor->width(), m_editor->sizeHint().height()));
  if (at == m_editor->pos()) {
    return;
  }
  m_editor->move(at);
  const QPoint middle = m_viewer.viewWidget().mapTo(m_viewer.viewWidget().window(), m_editor->geometry().center());
  qDebug().noquote() << QStringLiteral("Sketch value editor moved into the free view, to %1,%2")
                            .arg(middle.x())
                            .arg(middle.y());
}

bool SketchController::fieldMouse(QLineEdit* edit, QWidget* source, QEvent* event) {
  const QEvent::Type type = event->type();
  if (type != QEvent::MouseMove && type != QEvent::MouseButtonPress && type != QEvent::MouseButtonRelease &&
      type != QEvent::MouseButtonDblClick) {
    return false;
  }
  auto* mouse = static_cast<QMouseEvent*>(event);
  const bool press = type == QEvent::MouseButtonPress || type == QEvent::MouseButtonDblClick;
  if (m_fieldPress != source) {
    // Only a field the user does not type into: placeFields() keeps the
    // fields off the pointer, but one placed for the pointer's last place
    // can still be under it when the pointer jumps there, or under its
    // click (mitcad#671). The pointer resting on it moves it away; the left
    // button is the view's, the right one keeps the field's menu (Insert
    // Parameter…).
    const auto field = std::find_if(m_fields.cbegin(), m_fields.cend(),
                                    [edit](const Field& f) { return f.edit == edit; });
    if (field == m_fields.cend() || field->engaged || !m_tool || !isActive() || m_paused || m_forwarding) {
      return false;
    }
    const bool hover = type == QEvent::MouseMove && mouse->buttons() == Qt::NoButton;
    if (!hover && !(press && mouse->button() == Qt::LeftButton)) {
      return false;
    }
  }
  if (press) {
    m_fieldPress = source;
  } else if (type == QEvent::MouseButtonRelease && mouse->buttons() == Qt::NoButton) {
    m_fieldPress = nullptr;
  }
  const QPointer<QLineEdit> pressed(edit);
  QMouseEvent forwarded(type, source->mapTo(&m_viewer.viewWidget(), mouse->position()), mouse->globalPosition(),
                        mouse->button(), mouse->buttons(), mouse->modifiers(), mouse->pointingDevice());
  QCoreApplication::sendEvent(&m_viewer.viewWidget(), &forwarded);
  // The press gave the field the focus before it came here; a click in the
  // view takes it from the fields instead.
  if (press && pressed && pressed->isVisible() && pressed->hasFocus()) {
    m_viewer.viewWidget().setFocus(Qt::MouseFocusReason);
  }
  return true;
}

void SketchController::logFieldPlaces() {
  if (!uiPlacesLogged()) {
    return;
  }
  QStringList lines;
  for (const Field& field : m_fields) {
    if (field.edit && field.edit->isVisible()) {
      const QPoint at = m_viewer.viewWidget().mapTo(m_viewer.viewWidget().window(), field.edit->geometry().center());
      lines << QStringLiteral("Sketch field %1 at %2,%3").arg(field.spec.id).arg(at.x()).arg(at.y());
      // Moved off its value, with a leader to it (mitcad#4283).
      if (field.valuePlace) {
        const QPoint to = m_viewer.viewWidget().mapTo(m_viewer.viewWidget().window(), field.valuePlace->toPoint());
        lines << QStringLiteral("Sketch field %1 leader to %2,%3").arg(field.spec.id).arg(to.x()).arg(to.y());
      }
    }
  }
  const QString logged = lines.join(QLatin1Char('\n'));
  if (logged == m_loggedFieldPlaces) {
    return;
  }
  m_loggedFieldPlaces = logged;
  for (const QString& line : lines) {
    qDebug().noquote() << line;
  }
}

bool SketchController::fieldEvent(QLineEdit* edit, QEvent* event) {
  if (event->type() == QEvent::ShortcutOverride && liveValueShortcut(edit, static_cast<const QKeyEvent*>(event))) {
    // Let the window's shortcut through while the field shows a live value.
    event->ignore();
    return true;
  }
  if (fieldMouse(edit, edit, event)) {
    return true;
  }
  // The menu key while the field shows a live value: the Object snap menu
  // of the point the tool asks for (mitcad#8194); once something is typed the
  // key is the text's.
  if (event->type() == QEvent::ContextMenu &&
      static_cast<const QContextMenuEvent*>(event)->reason() == QContextMenuEvent::Keyboard && snapPrompt()) {
    const auto field = std::find_if(m_fields.cbegin(), m_fields.cend(), [edit](const Field& f) { return f.edit == edit; });
    if (field != m_fields.cend() && !field->typed) {
      emit snapMenuAsked(edit->mapToGlobal(edit->rect().bottomLeft()));
      return true;
    }
  }
  if (event->type() != QEvent::KeyPress) {
    return false;
  }
  auto* key = static_cast<QKeyEvent*>(event);
  // The tool's own keys first (mitcad#2110).
  if (m_tool != nullptr && m_tool->key(key->key(), key->modifiers())) {
    m_overlay->update();
    return true;
  }
  if (key->key() != Qt::Key_Tab && key->key() != Qt::Key_Backtab) {
    return false;
  }
  // Tab moves between the values.
  int index = -1;
  for (int i = 0; i < m_fields.size(); ++i) {
    if (m_fields[i].edit == edit) {
      index = i;
    }
  }
  if (index < 0 || m_fields.isEmpty()) {
    return false;
  }
  const int step = key->key() == Qt::Key_Backtab ? -1 : 1;
  const int next = (index + step + static_cast<int>(m_fields.size())) % static_cast<int>(m_fields.size());
  m_fields[next].engaged = true;
  if (QLineEdit* target = m_fields[next].edit) {
    if (!focusNativeInlineEditor(target)) {
      target->setFocus();
    }
    target->selectAll();
  }
  return true;
}

bool SketchController::liveValueShortcut(const QLineEdit* edit, const QKeyEvent* key) const {
  // Mid-draw (mitcad#3236): a drawing tool's value field has the keyboard
  // as soon as it shows, with the tool's own value in it. Hide/Show Bodies
  // and Construction still work then. After typing starts, a parameter
  // expression can contain either shortcut letter (mitcad#3691).
  const auto field =
      std::find_if(m_fields.begin(), m_fields.end(), [edit](const Field& f) { return f.edit.data() == edit; });
  if (field == m_fields.end()) {
    return false;
  }
  // Undo and Redo are the design's until something is typed (mitcad#7294),
  // in the Text tool's field too: they are no letters.
  if (fieldLeavesHistoryKey(*edit, field->typed, *key, commandAction(QStringLiteral("edit.undo")),
                            commandAction(QStringLiteral("edit.redo")))) {
    return true;
  }
  // A text's own words (the Text tool) always take their letters.
  if (field->typed || field->spec.kind == FieldSpec::Kind::Text) {
    return false;
  }
  const QKeySequence pressed(key->keyCombination());
  const auto matches = [this, &pressed](const QString& id) {
    const QAction* action = commandAction(id);
    return action != nullptr && action->isEnabled() && action->shortcuts().contains(pressed);
  };
  return matches(QStringLiteral("sketch.toggle_bodies")) || matches(QStringLiteral("sketch.construction"));
}

bool SketchController::typed(const QString& id) const {
  const int i = fieldIndex(id);
  return i >= 0 && m_fields[i].typed && m_fields[i].valid;
}

std::optional<double> SketchController::fieldValue(const QString& id) const {
  const int i = fieldIndex(id);
  if (i < 0 || !m_fields[i].typed || !m_fields[i].valid) {
    return std::nullopt;
  }
  return m_fields[i].value;
}

QString SketchController::fieldExpression(const QString& id) const {
  const int i = fieldIndex(id);
  return i >= 0 && m_fields[i].valid ? m_fields[i].expression : QString();
}

QString SketchController::fieldText(const QString& id) const {
  const int i = fieldIndex(id);
  return i >= 0 && m_fields[i].edit ? m_fields[i].edit->text() : QString();
}

QRectF SketchController::fieldRect(const QString& id) const {
  const int i = fieldIndex(id);
  return i >= 0 && m_fields[i].edit ? QRectF(m_fields[i].edit->geometry()) : QRectF();
}

std::optional<QPointF> SketchController::fieldValuePlace(const QString& id) const {
  const int i = fieldIndex(id);
  return i >= 0 && m_fields[i].edit ? m_fields[i].valuePlace : std::nullopt;
}

SketchController::ValueBox SketchController::valueBox(const QString& id) const {
  ValueBox box;
  const QLineEdit* edit = nullptr;
  if (id == QStringLiteral("editor")) {
    edit = m_editor;
    box.asked = m_editorAsked;
  } else if (const int i = fieldIndex(id); i >= 0) {
    const Field& field = m_fields[i];
    edit = field.edit;
    box.asked = field.asked;
    if (field.label && field.label->isVisible()) {
      box.label = QRectF(field.label->geometry());
    }
  }
  if (edit != nullptr) {
    box.field = QRectF(edit->geometry());
    const FieldFit fit = fieldFit(*edit, edit->width(), 0, 0);
    box.wholeText = fit.text <= fit.room;
  }
  return box;
}

void SketchController::setLive(const QString& id, double value) {
  const int i = fieldIndex(id);
  if (i < 0 || m_fields[i].typed || !m_fields[i].edit) {
    return;
  }
  QString text;
  switch (m_fields[i].spec.kind) {
  case FieldSpec::Kind::Angle:
    text = angleNumberText(value, m_angleStyle); // the design's angle places (mitcad#3618)
    break;
  case FieldSpec::Kind::Count:
    text = QString::number(static_cast<int>(std::lround(value)));
    break;
  case FieldSpec::Kind::Ratio:
    text = QString::number(value, 'g', 6);
    break;
  case FieldSpec::Kind::Length:
    text = formatLength(value); // the unit's places (mitcad#3401)
    break;
  case FieldSpec::Kind::Text:
    return;
  }
  QLineEdit* edit = m_fields[i].edit;
  if (edit->text() != text) {
    edit->setText(text);
    fitField(m_fields[i]); // back to its own width after a longer text (mitcad#1724)
    // Also while another window has the keyboard and the field keeps its
    // window's (mitcad#4577): a parameter's row clicked in Edit Parameters
    // replaces the live value then, as typing does once the window is back.
    if (edit->hasFocus() || edit->window()->focusWidget() == edit || nativeInlineEditorFocused(edit)) {
      edit->selectAll();
    }
  }
}

void SketchController::openValueEditor(const QPointF& at, const QString& text, FieldSpec::Kind kind,
                                       std::function<void(const QString&)> accept, const QString& name,
                                       const ValueStepLimit& stepLimit, bool nameInText) {
  closeEditor();
  auto* edit = new QLineEdit(&m_viewer.viewWidget());
  edit->setObjectName(QStringLiteral("sketchValueEditor"));
  // Shift+Enter accepts too, to replace what blocks a new dimension
  // (mitcad#2090); before ParameterField's filter (see ShiftEnterFilter).
  edit->installEventFilter(new ShiftEnterFilter(edit, [this, edit] {
    if (edit != m_editor) {
      return;
    }
    qDebug().noquote() << QStringLiteral("Sketch value editor accepted with Shift");
    m_editorShift = true;
    acceptEditor();
    m_editorShift = false;
  }));
  edit->setStyleSheet(fieldStyle(false));
  edit->setText(text);
  int width = 110;
  if (nameInText) {
    // The name is in the text (mitcad#1577): room for it.
    width += edit->fontMetrics().horizontalAdvance(namedPrefix(text) + QStringLiteral(" = "));
  } else if (!name.isEmpty()) {
    // The parameter's name before the text, not part of it (mitcad#231).
    auto* label = new QLabel(QStringLiteral("%1 =").arg(name), edit);
    label->setObjectName(QStringLiteral("sketchValueEditorName"));
    label->setStyleSheet(editorNameStyle(darkFields()));
    label->adjustSize();
    edit->setTextMargins(label->width(), 0, 0, 0);
    width += label->width();
    m_editorLabel = label;
    // The native inline editor hides this widget with the label: it shows
    // the name itself (mitcad#250).
    edit->setProperty("nativeInlineName", label->text());
  }
  edit->setToolTip(tr("A value or an expression, such as 20, 2 in or d1 * 2; name = value renames"));
  if (kind != FieldSpec::Kind::Text) {
    // Parameter suggestions, the fx browser, name = value and Create User
    // Parameter (mitcad#567, mitcad#568).
    ParameterFieldOptions suggest;
    suggest.kind = kind == FieldSpec::Kind::Angle                                   ? ParameterKind::Angle
                   : kind == FieldSpec::Kind::Count || kind == FieldSpec::Kind::Ratio ? ParameterKind::Unitless
                                                                                      : ParameterKind::Length;
    suggest.own = name;
    suggest.sketch = m_uid;
    suggest.label = name.isEmpty() ? QStringLiteral("sketch dimension") : QStringLiteral("dimension %1").arg(name);
    suggest.naming = true;
    // The name in the text can be taken off (mitcad#1577).
    suggest.removeName = nameInText;
    // Up, Down and the wheel step a plain value (mitcad#1254); Enter
    // takes it, as a typed one.
    suggest.steps = true;
    suggest.stepLimit = stepLimit;
    // A parameter's row clicked in the Parameters window goes in, the
    // editor staying open for more (mitcad#4577).
    suggest.rowInsert = true;
    ParameterField::attach(edit, suggest);
    // The fx button and the step buttons (mitcad#2327).
    width += 20 + ParameterField::stepButtonsRoom(edit);
  }
  // A longer text, such as an expression it opens with, widens it, and it
  // grows as it is typed (mitcad#1724).
  const int baseWidth = width;
  const QSize size = edit->sizeHint();
  width = fieldFit(*edit, baseWidth, m_viewer.viewWidget().width(),
                   static_cast<int>(widestPlace(size.height(), fieldRoom())))
              .width;
  edit->setFixedWidth(width);
  if (m_editorLabel) {
    m_editorLabel->setFixedHeight(size.height());
  }
  // On the value, or as near it as the whole editor is in the view and off
  // the cards over it (mitcad#6950).
  m_editorAsked = QRectF(static_cast<int>(at.x() - width / 2.0), static_cast<int>(at.y() - size.height() / 2.0),
                         width, size.height());
  edit->move(editorPlace(*edit, m_editorAsked));
  if (!showNativeInlineEditor(edit)) {
    edit->show();
    edit->raise();
    edit->setFocus();
  } else {
    focusNativeInlineEditor(edit);
  }
  if (nameInText) {
    // The value selected, to type over it: the name stays unless it is
    // deleted on purpose (mitcad#1577).
    const int start = expressionStart(text);
    edit->setSelection(start, static_cast<int>(text.size()) - start);
  } else {
    edit->selectAll();
  }
  m_editor = edit;
  m_editorBaseWidth = baseWidth;
  connect(edit, &QLineEdit::textChanged, this, [this, edit] {
    if (edit == m_editor) {
      fitEditor();
    }
  });
  m_editorKind = kind;
  m_editorText = text;
  m_editorName = nameInText ? name : QString();
  m_editorAccept = std::move(accept);
  m_editorToolSession = m_tool ? std::optional<int>(m_toolSession) : std::nullopt;
  const QPoint corner = m_viewer.viewWidget().mapTo(m_viewer.viewWidget().window(), edit->geometry().center());
  qDebug().noquote() << QStringLiteral("Sketch value editor at %1,%2 with %3%4")
                            .arg(corner.x())
                            .arg(corner.y())
                            .arg(name.isEmpty() || nameInText ? QString() : QStringLiteral("%1 = ").arg(name), text);
}

void SketchController::insertIntoEditor(const QString& name) {
  if (!m_editor || name.isEmpty()) {
    return;
  }
  // Into a value not edited yet, the name replaces it, as typing would; a
  // name before it stays (mitcad#1577).
  if (m_editor->text() == m_editorText) {
    const int start = m_editorName.isEmpty() ? 0 : expressionStart(m_editorText);
    m_editor->setSelection(start, static_cast<int>(m_editorText.size()) - start);
  }
  m_editor->insert(name);
  if (!focusNativeInlineEditor(m_editor)) {
    m_editor->setFocus();
  }
  qDebug().noquote() << QStringLiteral("Sketch value editor: inserted %1, now %2").arg(name, m_editor->text());
}

void SketchController::addEditorSizeSwitch(bool diameter, std::function<QString(bool diameter)> toggled) {
  QLineEdit* edit = m_editor;
  if (edit == nullptr || m_editorSize) {
    return;
  }
  auto* box = new QWidget(edit);
  box->setObjectName(QStringLiteral("sketchValueEditorSize"));
  box->setAccessibleName(tr("Radius or diameter"));
  auto* row = new QHBoxLayout(box);
  row->setContentsMargins(2, 1, 1, 1);
  row->setSpacing(1);
  const QString key = QKeySequence(Qt::CTRL | Qt::Key_D).toString(QKeySequence::NativeText);
  auto* group = new QButtonGroup(box);
  group->setExclusive(true);
  QToolButton* diameterButton = nullptr;
  QToolButton* radiusButton = nullptr;
  for (const bool measuresDiameter : {false, true}) {
    auto* button = new QToolButton(box);
    button->setObjectName(measuresDiameter ? QStringLiteral("sketchValueEditorDiameter")
                                           : QStringLiteral("sketchValueEditorRadius"));
    button->setText(measuresDiameter ? QStringLiteral("Ø") : QStringLiteral("R"));
    button->setCheckable(true);
    button->setChecked(measuresDiameter == diameter);
    // The field keeps the keyboard: Ctrl+D switches from there.
    button->setFocusPolicy(Qt::NoFocus);
    button->setCursor(Qt::ArrowCursor);
    button->setStyleSheet(sizeSwitchStyle(darkFields()));
    button->setAccessibleName(measuresDiameter ? tr("Diameter") : tr("Radius"));
    button->setToolTip(measuresDiameter ? tr("Measure the diameter (%1 switches)").arg(key)
                                        : tr("Measure the radius (%1 switches)").arg(key));
    group->addButton(button);
    row->addWidget(button);
    (measuresDiameter ? diameterButton : radiusButton) = button;
  }
  const int height = edit->sizeHint().height();
  box->setFixedHeight(height);
  box->adjustSize();
  box->move(0, 0);
  // The parameter's name after it, and the text after both.
  int left = box->width();
  if (m_editorLabel) {
    m_editorLabel->move(left, 0);
    left += m_editorLabel->width();
  }
  QMargins margins = edit->textMargins();
  margins.setLeft(left);
  edit->setTextMargins(margins);
  m_editorBaseWidth += box->width();
  edit->setFixedWidth(edit->width() + box->width());
  fitEditor();
  box->show();
  m_editorSize = box;
  m_editorDiameter = diameterButton;
  m_editorSizeText = edit->text();
  QPointer<QLineEdit> guarded(edit);
  connect(diameterButton, &QToolButton::toggled, this, [this, guarded, toggled](bool on) {
    if (!guarded || guarded != m_editor) {
      return;
    }
    // The text follows while it is what the last switch showed; a text
    // typed since stays.
    const bool untouched = guarded->text() == m_editorSizeText;
    const QString text = toggled ? toggled(on) : QString();
    if (untouched && !text.isEmpty()) {
      guarded->setText(text);
      const int start = m_editorName.isEmpty() ? 0 : expressionStart(text);
      guarded->setSelection(start, static_cast<int>(text.size()) - start);
      m_editorSizeText = text;
    }
    m_overlay->update();
    qDebug().noquote() << QStringLiteral("Sketch value editor: %1, now %2")
                              .arg(on ? QStringLiteral("diameter") : QStringLiteral("radius"), guarded->text());
  });
  // One of the group is always on: the other one is checked.
  const QPointer<QToolButton> radius(radiusButton);
  edit->installEventFilter(new FieldKeyFilter(edit, Qt::Key_D, [this, guarded, radius] {
    if (guarded && guarded == m_editor && m_editorDiameter && radius) {
      (m_editorDiameter->isChecked() ? radius.data() : m_editorDiameter.data())->setChecked(true);
    }
  }));
  qDebug().noquote() << QStringLiteral("Sketch value editor size switch: %1")
                            .arg(diameter ? QStringLiteral("diameter") : QStringLiteral("radius"));
}

std::optional<bool> SketchController::editorSizeSwitch() const {
  if (!m_editor || !m_editorDiameter) {
    return std::nullopt;
  }
  return m_editorDiameter->isChecked();
}

// The ± button of a placed dimension's value editor (mitcad#8219), after the
// R/Ø switch and before the parameter's name; Ctrl+T does the same from the
// keyboard.
void SketchController::addEditorTolerance() {
  QLineEdit* edit = m_editor;
  if (edit == nullptr || m_editorTolerance) {
    return;
  }
  const QString key = QKeySequence(Qt::CTRL | Qt::Key_T).toString(QKeySequence::NativeText);
  auto* button = new QToolButton(edit);
  button->setObjectName(QStringLiteral("sketchValueEditorTolerance"));
  button->setText(QStringLiteral("±"));
  button->setAccessibleName(tr("Tolerance…"));
  button->setToolTip(tr("Tolerance…: the dimension's own, shown beside its value (%1)").arg(key));
  // The field keeps the keyboard, as beside the R/Ø switch.
  button->setFocusPolicy(Qt::NoFocus);
  button->setCursor(Qt::ArrowCursor);
  button->setStyleSheet(sizeSwitchStyle(darkFields()));
  button->setFixedHeight(edit->sizeHint().height());
  button->adjustSize();
  const int width = button->width();
  button->move(m_editorSize ? m_editorSize->width() : 0, 0);
  if (m_editorLabel) {
    m_editorLabel->move(m_editorLabel->x() + width, 0);
  }
  QMargins margins = edit->textMargins();
  margins.setLeft(margins.left() + width);
  edit->setTextMargins(margins);
  m_editorBaseWidth += width;
  edit->setFixedWidth(edit->width() + width);
  fitEditor();
  button->show();
  m_editorTolerance = button;
  // After the click or the key: the editor, the button's parent, closes.
  const QPointer<QLineEdit> guarded(edit);
  const auto open = [this, guarded] {
    QTimer::singleShot(0, this, [this, guarded] {
      if (guarded && guarded == m_editor) {
        editorTolerance();
      }
    });
  };
  connect(button, &QToolButton::clicked, this, open);
  edit->installEventFilter(new FieldKeyFilter(edit, Qt::Key_T, open));
  const QPoint at = button->mapTo(m_viewer.viewWidget().window(), button->rect().center());
  qDebug().noquote() << QStringLiteral("Sketch value editor tolerance button at %1,%2").arg(at.x()).arg(at.y());
}

// Tolerance… in the value editor: a value typed or a size switched before
// is taken first, a step of its own, so that the dialog names the new
// value; a refused one keeps its message and opens nothing.
void SketchController::editorTolerance() {
  const QString id = m_editorDimension;
  const DimensionData* d = m_model.dimension(id);
  if (!m_editor || d == nullptr) {
    return;
  }
  const std::optional<bool> size = editorSizeSwitch();
  const bool switched = size.has_value() && *size != (d->type == QStringLiteral("diameter"));
  if (switched || m_editor->text().trimmed() != m_editorText.trimmed()) {
    const QJsonObject before = d->json;
    acceptEditor();
    d = m_model.dimension(id);
    if (m_editor || d == nullptr || d->json == before) {
      return;
    }
  } else {
    closeEditor();
  }
  editDimensionTolerance(id);
}

void SketchController::editDimensionTolerance(const QString& id) {
  const DimensionData* d = m_model.dimension(id);
  if (d == nullptr || d->isDerivedOffset()) {
    return;
  }
  if (!waitForModel(QStringLiteral("Tolerance"), [this, id] { editDimensionTolerance(id); })) {
    return;
  }
  // The dimension as its value reads without a tolerance.
  DimensionData nominal = *d;
  nominal.toleranceText.clear();
  const QString what = tr("Dimension %1").arg(m_overlay->dimensionText(nominal));
  const QJsonValue current = d->json.value(QStringLiteral("tolerance"));
  const std::optional<QJsonValue> chosen =
      askAnnotationTolerance(m_viewer.viewWidget().window(), current, d->isAngle(), what, m_unit);
  // The sketch may have changed or ended while the dialog was open.
  if (!chosen || m_model.dimension(id) == nullptr || (chosen->isNull() && !current.isObject()) || *chosen == current) {
    return;
  }
  SketchOp op(*this);
  QJsonObject cmd = op.command(QStringLiteral("sketch.set_dimension"));
  cmd.insert(QStringLiteral("dimension"), id);
  cmd.insert(QStringLiteral("tolerance"), *chosen);
  if (!op.run(cmd)) {
    const QString reason = op.error();
    op.rollback();
    error(reason);
    return;
  }
  op.commit();
  const DimensionData* changed = m_model.dimension(id);
  // As the model has it now, for UI tests:
  // `Dimension k5 tolerance set: {"type":"symmetric","value":0.127}`.
  const QJsonObject kept =
      changed != nullptr ? changed->json.value(QStringLiteral("tolerance")).toObject() : QJsonObject();
  qDebug().noquote() << QStringLiteral("Dimension %1 tolerance set: %2")
                            .arg(id, QString::fromUtf8(QJsonDocument(kept).toJson(QJsonDocument::Compact)));
}

void SketchController::acceptEditor() {
  if (!m_editor) {
    return;
  }
  const ToolHandler handler(*this);
  // A tool is retired before its deferred deletion, so checking only its
  // lifetime would still allow a callback into a tool that has ended.
  if (m_editorToolSession && (!m_tool || *m_editorToolSession != m_toolSession)) {
    closeEditor();
    return;
  }
  QString text = m_editor->text().trimmed();
  // `name = value` renames the parameter as it sets it (mitcad#231): the
  // name (mitcad#6560) and the value are checked here.
  QString rename;
  if (m_editorKind != FieldSpec::Kind::Text) {
    static const QRegularExpression named(QStringLiteral(R"(^(\w+)\s*=(?!=)\s*(.*)$)"),
                                          QRegularExpression::UseUnicodePropertiesOption);
    const QRegularExpressionMatch match = named.match(text);
    if (match.hasMatch()) {
      rename = match.captured(1);
      text = match.captured(2).trimmed();
      // `name = value` typed over the selected value of an editor that
      // shows the name (`w = h = 30`, mitcad#1577) names it as it did over
      // a label: the name typed wins.
      const QRegularExpressionMatch typedName = named.match(text);
      if (rename == m_editorName && typedName.hasMatch()) {
        rename = typedName.captured(1);
        text = typedName.captured(2).trimmed();
      }
    }
  }
  // The rounded value it showed, unchanged: the exact number or the
  // expression it stands for (mitcad#3401), not the rounded one.
  if (!m_editorExact.isEmpty() && text == m_editorRounded) {
    qDebug().noquote() << QStringLiteral("Sketch value editor: %1 unchanged, sends %2").arg(text, m_editorExact);
    text = m_editorExact;
  }
  QString expression;
  double value = 0.0;
  QString problem;
  const QString badName = rename.isEmpty() ? QString() : parameterNameProblem(rename);
  if (!badName.isEmpty() || !evaluate(text, m_editorKind, expression, value, problem)) {
    m_editor->setStyleSheet(fieldStyle(true));
    m_editor->setProperty("nativeInlineInvalid", true);
    // The editor's own error, until it closes (mitcad#1621); with what was
    // typed before it, never an empty text and a colon.
    sourceError(!badName.isEmpty() ? badName : text.isEmpty() ? problem : tr("%1: %2").arg(text, problem),
                kEditorSource);
    return;
  }
  if (!rename.isEmpty()) {
    expression = QStringLiteral("%1 = %2").arg(rename, expression);
  }
  auto accept = std::move(m_editorAccept);
  // A refused name keeps the editor open with what was typed.
  const QPointer<QLineEdit> editor = m_editor;
  const QString typed = editor->text();
  const QString dimension = m_editorDimension;
  // The name the text opened with, deleted: refused when the dimension
  // keeps it (mitcad#1577), except when the text is that bare name, which
  // keeps it on purpose, as a user parameter (mitcad#1608).
  const QString removed =
      rename.isEmpty() && expression.trimmed() != m_editorName ? m_editorName : QString();
  hideNativeInlineEditor(editor);
  editor->hide();
  if (accept) {
    accept(expression);
  }
  // Only an existing dimension's editor knows its dimension: the Dimension
  // tool adds one and leaves no id here (mitcad#352).
  // A placed dimension switched between radius and diameter may have a new
  // parameter now, under another name (mitcad#3213): no refused name.
  if ((!rename.isEmpty() || !removed.isEmpty()) && !dimension.isEmpty() && editor && editor == m_editor &&
      !m_editorSizeApplied) {
    const DimensionData* d = m_model.dimension(dimension);
    if (d == nullptr || (!rename.isEmpty() && d->parameter != rename) ||
        (!removed.isEmpty() && d->parameter == removed)) {
      m_editorAccept = std::move(accept);
      editor->setText(typed);
      editor->setStyleSheet(fieldStyle(true));
      editor->setProperty("nativeInlineInvalid", true);
      if (!showNativeInlineEditor(editor)) {
        editor->show();
        editor->setFocus();
      } else {
        focusNativeInlineEditor(editor);
      }
      qDebug().noquote() << QStringLiteral("Sketch value editor kept open with %1").arg(typed);
      return;
    }
  }
  if (editor && editor == m_editor) {
    closeEditor();
  }
}

void SketchController::closeEditor() {
  if (m_editor) {
    hideNativeInlineEditor(m_editor);
    m_editor->hide();
    m_editor->deleteLater();
    m_editor = nullptr;
    m_viewer.viewWidget().setFocus();
    qDebug().noquote() << QStringLiteral("Sketch value editor closed");
    // The hover's reveal held while its value was edited (mitcad#3205):
    // its linger starts afresh, as if the pointer had just left.
    if (!m_revealed.isEmpty() && m_revealLinger.isActive()) {
      m_revealLinger.start();
    }
    // Closed, or its value taken: its error goes (mitcad#1621).
    m_host.closeMessageSource(kEditorSource);
  }
  m_editorAccept = nullptr;
  m_editorToolSession.reset();
  m_editorDimension.clear();
  m_editorName.clear();
  m_editorLabel = nullptr;
  m_editorBaseWidth = 0;
  m_editorSize = nullptr;
  m_editorDiameter = nullptr;
  m_editorTolerance = nullptr;
  m_editorSizeText.clear();
  m_editorSizeApplied = false;
  m_editorRounded.clear();
  m_editorExact.clear();
}

bool SketchController::evaluate(const QString& text, FieldSpec::Kind kind, QString& expression,
                                double& value, QString& problem) const {
  if (kind == FieldSpec::Kind::Text) {
    expression = text;
    if (text.isEmpty()) {
      problem = tr("Enter some text."); // what the error says (mitcad#1621)
    }
    return !text.isEmpty();
  }
  if (text.trimmed().isEmpty()) {
    problem = tr("Enter a value.");
    return false;
  }
  try {
    refuseWhileHeld(m_host);
    const QJsonObject answer = m_host.queryObject({{QStringLiteral("query"), QStringLiteral("evaluate")},
                                                   {QStringLiteral("expression"), text},
                                                   {QStringLiteral("kind"), kindKey(kind)}});
    value = answer.value(QStringLiteral("value")).toDouble();
    const QString shown = answer.value(QStringLiteral("text")).toString();
    // With decimal points where commas were typed (mitcad#2).
    const QString typed = answer.value(QStringLiteral("expression")).toString(text);
    const bool isNumber = parsePlainNumber(text).has_value();
    const int space = static_cast<int>(shown.lastIndexOf(QLatin1Char(' ')));
    expression = isNumber && space > 0 && kind != FieldSpec::Kind::Count && kind != FieldSpec::Kind::Ratio
                     ? typed + shown.mid(space)
                     : typed;
    return true;
  } catch (const std::exception& e) {
    problem = errorText(e);
    return false;
  }
}

QString SketchController::formatLength(double mm) const { return lengthText(mm, m_unitScale, m_lengthStyle); }

QString SketchController::formatAngle(double radians) const {
  return angleNumberText(radians, m_angleStyle) + QStringLiteral("°");
}

void SketchController::setEditorExact(const QString& rounded, const QString& exact) {
  if (m_editor == nullptr) {
    return;
  }
  m_editorRounded = rounded.trimmed();
  m_editorExact = exact.trimmed();
}

// ---------------------------------------------------------------------------
// Model

QJsonObject SketchController::runModel(const QJsonObject& command) {
  // A drawing sketch (mitcad#5845): the command names it by its drawing,
  // view and sketch in place of a sketch feature's uid (mitcad#5837), every
  // tool's and action's alike.
  if (isDrawingSketch() && command.value(QStringLiteral("sketch")).toString() == m_uid) {
    QJsonObject redirected = command;
    redirected.remove(QStringLiteral("sketch"));
    redirected.insert(QStringLiteral("drawing_sketch"), m_drawingSketch);
    return m_host.modelCommand(redirected);
  }
  return m_host.modelCommand(command);
}

int SketchController::undoDepth() const {
  return m_host.queryObject({{QStringLiteral("query"), QStringLiteral("document")}})
      .value(QStringLiteral("undo_depth"))
      .toInt();
}

QString SketchController::undoLabel() const {
  return m_host.queryObject({{QStringLiteral("query"), QStringLiteral("document")}})
      .value(QStringLiteral("undo"))
      .toString();
}

bool SketchController::waitForModel(const QString& action, std::function<void()> again) {
  if (m_host.modelReadableNow()) {
    return true;
  }
  // Asked for again (the key pressed twice): the edit waits once.
  if (m_waitingEdits.contains(action)) {
    qInfo().noquote() << QStringLiteral("Sketch %1 waits already").arg(action);
    return false;
  }
  m_waitingEdits.insert(action);
  qInfo().noquote() << QStringLiteral("Sketch %1 waits until the model is idle").arg(action);
  hint(tr("The model is still computing: the change is made once it is done."));
  m_host.whenIdle(this, [this, action, sketch = m_uid, again = std::move(again)] {
    m_waitingEdits.remove(action);
    if (!isActive() || m_uid != sketch) {
      qInfo().noquote() << QStringLiteral("Sketch %1 not done: the sketch was closed while the model computed").arg(action);
      return;
    }
    qInfo().noquote() << QStringLiteral("Sketch %1 goes on: the model is idle").arg(action);
    again();
  });
  return false;
}

} // namespace mitcad::sketch
