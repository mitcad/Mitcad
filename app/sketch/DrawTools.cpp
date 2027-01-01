// SPDX-License-Identifier: MIT
// The drawing tools of sketch mode (the sketch CREATE menu): each
// click places a point of the shape, the shape follows the cursor until
// the last one, typed values fix its sizes and become dimensions, and the
// points that snapped onto geometry are constrained there.
#include <algorithm>
#include <array>
#include <cmath>
#include <optional>
#include <utility>
#include <vector>

#include <QGuiApplication>
#include <QObject>
#include <QtLogging>

#include "../mcp/LogNames.hpp"
#include "CurveContact.hpp"
#include "DrawingConstraints.hpp"
#include "LineArcs.hpp"
#include "LineAxisAngle.hpp"
#include "PointerDirection.hpp"
#include "SketchController.hpp"
#include "SketchPreferences.hpp"
#include "SketchTool.hpp"
#include "SplineDegree.hpp"
#include "TextCommands.hpp"
#include "ToolSupport.hpp"

namespace mitcad::sketch {

std::optional<Curve2> arcThrough(const V2& a, const V2& m, const V2& b) {
  const auto center = circumcenter(a, m, b);
  if (!center) {
    return std::nullopt;
  }
  const double r = dist(*center, a);
  const double sa = angleOf(a - *center);
  const double sb = angleOf(b - *center);
  const double sm = angleOf(m - *center);
  // Counter-clockwise from a to b when m lies on that way.
  if (normalizeAngle(sm - sa) <= normalizeAngle(sb - sa)) {
    return Curve2::arc(*center, r, sa, sb);
  }
  return Curve2::arc(*center, r, sb, sa);
}

std::vector<LeavingCurve> leavingCurves(const SketchModel& model, const QString& point, bool construction) {
  std::vector<LeavingCurve> leaving;
  for (const CurveData& c : model.curves) {
    if (!c.curve.isOpen() || !c.axis.isEmpty() || (c.construction && !construction)) {
      continue;
    }
    if (c.end == point) {
      leaving.push_back({c.id, unit(c.curve.tangent(c.curve.t1()))});
    } else if (c.start == point) {
      leaving.push_back({c.id, -unit(c.curve.tangent(c.curve.t0()))});
    }
  }
  return leaving;
}

std::optional<V2> leavingDirection(const SketchModel& model, const QString& point, QString* curve,
                                   const std::optional<V2>& toward, bool construction) {
  const std::vector<LeavingCurve> leaving = leavingCurves(model, point, construction);
  if (leaving.empty()) {
    return std::nullopt;
  }
  std::size_t chosen = 0;
  const auto at = model.pointAt(point);
  if (toward && at && leaving.size() > 1) {
    std::vector<V2> directions;
    directions.reserve(leaving.size());
    for (const LeavingCurve& l : leaving) {
      directions.push_back(l.direction);
    }
    chosen = static_cast<std::size_t>(std::max(0, nearestLeaving(directions, *at, *toward)));
  }
  if (curve != nullptr) {
    *curve = leaving[chosen].curve;
  }
  return leaving[chosen].direction;
}

namespace {

using Style = ToolPreview::Style;

// Feed drawing geometry through the placed-dimension renderer, so the
// extension lines and arrows describe exactly the value being entered.
void fieldCurve(ToolPreview& preview, const QString& field, const QString& type,
                const Curve2& curve, const V2& text) {
  ToolPreview::FieldDimension value;
  value.field = field;
  value.dimension.type = type;
  value.dimension.text = text;
  const QString key = type == QStringLiteral("length") ? QStringLiteral("line")
                     : type.endsWith(QStringLiteral("_radius")) ? QStringLiteral("ellipse")
                                                                 : QStringLiteral("curve");
  value.dimension.json.insert(key, QStringLiteral("preview"));
  CurveData geometry;
  geometry.id = QStringLiteral("preview");
  geometry.type = curve.type == Curve2::Type::Line ? QStringLiteral("line")
                  : curve.type == Curve2::Type::Ellipse ? QStringLiteral("ellipse") : QStringLiteral("circle");
  geometry.curve = curve;
  value.model.curves.push_back(geometry);
  preview.fieldDimensions.push_back(std::move(value));
}

void fieldLength(ToolPreview& preview, const SketchController& c, const QString& field,
                 const V2& a, const V2& b, double offset = 36.0) {
  if (dist(a, b) <= 1e-9) {
    return;
  }
  const V2 direction = unit(b - a);
  const V2 text = (a + b) / 2.0 + perp(direction) * (offset * c.pixel());
  fieldCurve(preview, field, QStringLiteral("length"), Curve2::line(a, b), text);
}

void fieldRadius(ToolPreview& preview, const SketchController& c, const QString& field,
                 const V2& center, double radius, const V2& direction, bool diameter = false) {
  if (radius <= 1e-9) {
    return;
  }
  fieldCurve(preview, field, diameter ? QStringLiteral("diameter") : QStringLiteral("radius"),
             Curve2::circle(center, radius), center + unit(direction) * (radius + 65.0 * c.pixel()));
}

// The angle `field` measures, between the rays `first` and `second` from
// `center` ("angle" for most tools; Printable Circle's Rotation has its
// own, mitcad#5821).
void fieldAngle(ToolPreview& preview, const SketchController& c, const V2& center,
                const V2& first, const V2& second, double radius, const char* field = "angle") {
  if (std::abs(cross(first, second)) < 1e-9) {
    return;
  }
  ToolPreview::FieldDimension value;
  value.field = QString::fromLatin1(field);
  value.dimension.type = QStringLiteral("angle");
  value.dimension.json = {{QStringLiteral("a"), QStringLiteral("a")},
                          {QStringLiteral("b"), QStringLiteral("b")},
                          {QStringLiteral("reverse_a"), false},
                          {QStringLiteral("reverse_b"), false}};
  value.dimension.measured = std::acos(std::clamp(dot(unit(first), unit(second)), -1.0, 1.0));
  value.dimension.text = center + unit(unit(first) + unit(second)) * std::max(radius, 85.0 * c.pixel());
  for (const auto& item : {std::pair{QStringLiteral("a"), first}, std::pair{QStringLiteral("b"), second}}) {
    CurveData line;
    line.id = item.first;
    line.type = QStringLiteral("line");
    line.curve = Curve2::line(center, center + item.second);
    value.model.curves.push_back(line);
  }
  preview.fieldDimensions.push_back(std::move(value));
}

void fieldSweep(ToolPreview& preview, const SketchController& c, const Curve2& arc, double angle) {
  ToolPreview::FieldDimension value;
  value.field = QStringLiteral("angle");
  // Arc-length dimensions have the same sector graphics, including a
  // reflex sector, whereas a two-line angle measures the smaller angle.
  value.dimension.type = QStringLiteral("arc_length");
  value.dimension.previewSweep = angle;
  value.dimension.json = {{QStringLiteral("arc"), QStringLiteral("preview")}};
  value.dimension.text = arc.center + polar(arc.start + angle / 2.0,
                                           std::max(arc.radius + 40.0 * c.pixel(), 85.0 * c.pixel()));
  CurveData geometry;
  geometry.id = QStringLiteral("preview");
  geometry.type = QStringLiteral("arc");
  geometry.curve = arc;
  value.model.curves.push_back(geometry);
  preview.fieldDimensions.push_back(std::move(value));
}

double screenDistance(const QPointF& a, const QPointF& b) {
  return std::hypot(a.x() - b.x(), a.y() - b.y());
}

// Points that snapped onto existing points become those points; elsewhere
// a snap only places them. A projected point is not shared (mitcad#3182):
// the new point there is held on it by a Coincident.
bool shares(const Snap& snap) { return snap.sharesPoint() || snap.kind == Snap::Kind::Origin; }

// The existing point a snap is at, for a constraint that holds a new curve
// through it: the point itself, the projected one too, or the origin's.
QString pointAtSnap(SketchOp& op, const Snap& snap) {
  if (snap.atPoint()) {
    return snap.point;
  }
  return snap.kind == Snap::Kind::Origin ? op.pointInput(snap).toString() : QString();
}

// The point a command made at `at` (the nearest new one of `result`, where
// it really is), held where `snap` put it, as the line tool does
// (mitcad#353). `shared`: the command took an existing point for a click
// that snapped onto one (pointInput), so there is nothing to hold; without
// it (commands that take coordinates only) a snapped existing point gets a
// coincident constraint. Returns the point held, empty when none was.
QString holdPoint(SketchOp& op, const QJsonObject& result, const V2& at, const Snap& snap, bool shared) {
  if (!snap.onGeometry() || (shared && shares(snap))) {
    return {};
  }
  const SketchModel& model = op.model();
  const QString point = pointNear(model, result, at);
  const auto where = model.pointAt(point);
  if (point.isEmpty() || !where || dist(*where, at) > 1e-6) {
    return {};
  }
  op.constrain(point, snap);
  return point;
}

// `curve` held through the place `snap` put a click on it that is no point
// of the curve's own (an ellipse's rim click, mitcad#6370): through the
// existing point, the origin's or a body corner's projection there, as the
// circle tool's clicks, and elsewhere through a new sketch point held at the
// place itself (a line's midpoint, a crossing).
void holdThrough(SketchOp& op, const QString& curve, const Snap& snap) {
  if (curve.isEmpty()) {
    return;
  }
  if (!op.addsDrawingConstraints()) {
    SketchOp::logDrawingConstraintSkipped(curve, snap.describe());
    return;
  }
  QString point = snap.kind == Snap::Kind::BodyVertex ? op.projectBody(snap.bodyItem).point : pointAtSnap(op, snap);
  if (point.isEmpty()) {
    QJsonObject cmd = op.command(QStringLiteral("sketch.add_point"));
    cmd.insert(QStringLiteral("at"), xy(snap.at));
    QJsonObject result;
    if (!op.run(cmd, &result)) {
      return;
    }
    point = entities(result).value(0);
    op.constrain(point, snap);
  }
  op.addConstraint({{QStringLiteral("type"), QStringLiteral("coincident")},
                    {QStringLiteral("point"), point},
                    {QStringLiteral("entity"), curve}});
  // For UI tests.
  qDebug().noquote() << QStringLiteral("Curve %1 held through %2").arg(curve, snap.describe());
}

// A point of a shape a tool builds from positions (a rectangle's corner or
// centre, a polygon's centre or corner, a slot's end centre or middle, an
// ellipse's major end) at `at`: its position, and while Add constraints
// while drawing is off (mitcad#4465) the existing sketch point one of
// `clicks` snapped onto there, which the shape then takes as its own, as
// the line tool's ends do (pointInput: the origin's fixed point gives a
// free point at (0, 0) instead). On, the position: the shape's point there
// is held on the snapped point by a Coincident (SketchOp::constrain).
// `shared` (optional) tells whether an existing point was taken.
QJsonValue shapePoint(SketchOp& op, const V2& at, const std::vector<Snap>& clicks, bool* shared = nullptr) {
  if (shared != nullptr) {
    *shared = false;
  }
  if (op.addsDrawingConstraints()) {
    return xy(at);
  }
  for (const Snap& s : clicks) {
    if (!shares(s) || dist(s.at, at) > 1e-6) {
      continue;
    }
    const QJsonValue input = op.pointInput(s);
    if (shared != nullptr) {
      *shared = input.isString();
    }
    return input;
  }
  return xy(at);
}

// A snap at a position the tool moved the point to (typed values,
// inference): no longer on what it snapped to.
Snap at(const Snap& snap, const V2& position) {
  if (dist(snap.at, position) <= 1e-9) {
    return snap;
  }
  Snap free;
  free.at = position;
  free.screen = snap.screen;
  return free;
}

// Horizontal or vertical for a two-click tool's second click at `p`, from
// its first click `from` (the Midpoint Line tool, mitcad#1393, and the
// straight slots, mitcad#5470), as the Line tool infers: within 6 px of
// level (or plumb) while the cursor snapped onto nothing (or the grid) or
// a length is typed, exactly otherwise; nothing within 4 px of `from`.
// On the grid, measured at the pointer's own place too (mitcad#5638):
// zoomed out, the grid node the end snapped to lies up to half a step off
// the level the pointer keeps to (PointerDirection.hpp); levelOrPlumb then
// keeps the node's coordinate along the axis.
QString stepAxisInference(const SketchController& c, const Snap& snap, const V2& from, const V2& p,
                          bool lengthTyped) {
  const bool free = snap.kind == Snap::Kind::None || snap.kind == Snap::Kind::Grid;
  const V2 pointer = dist(p, snap.at) <= 1e-9 ? snap.pointerAt() : p;
  return axisDirection(from, p, pointer, c.pixel(), free || lengthTyped ? 6.0 : 1e-6);
}

// `p` moved level (horizontal) or plumb (vertical) with `from`.
V2 levelOrPlumb(const V2& from, V2 p, const QString& inferred) {
  if (inferred == QStringLiteral("horizontal")) {
    p.y = from.y;
  } else if (inferred == QStringLiteral("vertical")) {
    p.x = from.x;
  }
  return p;
}

void refuse(SketchController& c, SketchOp& op, const QString& what) {
  const QString reason = op.error();
  op.rollback();
  c.error(QObject::tr("%1 not added: %2").arg(what, reason));
}

// The auto constraints' reference (mitcad#189) highlighted in a preview,
// also before the next entity's first click.
void previewReference(ToolPreview& preview, const SketchController& c, const std::optional<AutoPlan>& plan) {
  if (!plan) {
    return;
  }
  if (const CurveData* reference = c.model().curve(plan->reference.id)) {
    preview.curve(reference->curve, 2.0 * c.pixel(), Style::Highlight);
  }
}

// The auto constraints in a preview: their reference highlighted, and
// their glyphs beside `at` (the centre alignment as the side it takes for
// a circle centred at `center`).
void previewAuto(ToolPreview& preview, const SketchController& c, const AutoPlan& plan, const V2& at,
                 const V2& center) {
  previewReference(preview, c, plan);
  preview.marks.clear();
  for (const QString& type : plan.types) {
    if (type == QStringLiteral("horizontal_vertical")) {
      preview.marks << (alignsHorizontally(plan.reference.center, center) ? QStringLiteral("horizontal_points")
                                                                          : QStringLiteral("vertical_points"));
    } else {
      preview.marks << type;
    }
  }
  preview.marksAt = at;
}

// The user cancelled a new entity whose auto constraints were refused.
void takenBack(SketchController& c, SketchOp& op, const QString& what) {
  op.rollback();
  c.hint(QObject::tr("%1 taken back: its auto constraints were refused.").arg(what));
}

// The curve a `sketch.arc` from the end point `point` leaves, as the model
// finds it (an open curve that ends there, a construction curve only for a
// construction arc; of several, the first here: the Line tool chooses
// among them by the drag, chooseSource, mitcad#6010), and the direction it
// leaves `point` with.
std::optional<V2> arcSource(const SketchModel& model, const QString& point, bool construction, QString* curve) {
  return leavingDirection(model, point, curve, std::nullopt, construction);
}

// A Tangent Arc's start partway along a curve (mitcad#6025): where a click
// snapped onto a line, an arc, a circle, an ellipse or an elliptical arc of
// the sketch anywhere along it (on it, its middle, a quadrant, where it
// crosses another curve), or onto a point of the sketch that lies on one
// and ends no curve (mitcad#6119), or onto the sketch's origin on one while
// the sketch has no point there (mitcad#6135), not on a line's extension, a
// sketch axis or a body edge; a construction curve only for a construction
// arc, as at a curve's end. The curve, the place on it, its direction there
// (Curve2::tangent) and the sketch's point there, if any.
struct CurveStart {
  QString curve;
  V2 at;
  V2 tangent;
  QString point;
};

// How far (mm) a point may lie off a curve an arc from it leaves partway:
// the model's ON_CURVE_TOLERANCE (core/sketch/src/tools.rs).
constexpr double kOnCurveTolerance = 0.01;

// Whether a Tangent Arc can leave `c` partway along it.
bool leavesPartway(const CurveData& c, bool construction) {
  return c.axis.isEmpty() && (c.isLine() || c.isCircular() || c.isEllipse()) && (!c.construction || construction);
}

// The start at `at`, a place on a curve partway along it: the sketch's
// point `point`, or the origin without one (`point` empty). Of several
// curves through it, the one running nearest the way to `toward`
// (nearestAlong), else the first.
std::optional<CurveStart> placeStart(const SketchModel& model, const V2& at, const QString& point, bool construction,
                                     const std::optional<V2>& toward) {
  std::vector<CurveStart> starts;
  std::vector<V2> tangents;
  for (const CurveData& c : model.curves) {
    if (!leavesPartway(c, construction)) {
      continue;
    }
    double t = 0.0;
    if (dist(c.curve.nearest(at, &t), at) > kOnCurveTolerance) {
      continue;
    }
    const V2 tangent = c.curve.tangent(t);
    if (norm(tangent) > 0.0) {
      starts.push_back({c.id, at, tangent, point});
      tangents.push_back(tangent);
    }
  }
  if (starts.empty()) {
    return std::nullopt;
  }
  return starts[static_cast<std::size_t>(std::max(0, nearestAlong(tangents, at, toward.value_or(at))))];
}

// The start at the sketch's point `point`, which lies on a curve partway
// along it (mitcad#6119); none where a curve ends at the point: the arc
// continues that one (leavingDirection).
std::optional<CurveStart> pointStart(const SketchModel& model, const QString& point, bool construction,
                                     const std::optional<V2>& toward) {
  const auto at = model.pointAt(point);
  if (!at || !leavingCurves(model, point, construction).empty()) {
    return std::nullopt;
  }
  return placeStart(model, *at, point, construction, toward);
}

// `toward`: where the arc goes, which chooses among the curves through a
// point or the origin.
std::optional<CurveStart> curveStart(const SketchModel& model, const Snap& snap, bool construction,
                                     const std::optional<V2>& toward = std::nullopt) {
  if (snap.atPoint()) {
    return pointStart(model, snap.point, construction, toward);
  }
  // The origin's snap wins over the curve through it (SketchSnap.cpp).
  if (snap.kind == Snap::Kind::Origin) {
    return placeStart(model, snap.at, QString(), construction, toward);
  }
  const bool along = snap.kind == Snap::Kind::OnCurve || snap.kind == Snap::Kind::Midpoint ||
                     snap.kind == Snap::Kind::Quadrant || snap.kind == Snap::Kind::Intersection;
  if (!along || snap.curve.isEmpty() || snap.extended || !snap.axis.isEmpty()) {
    return std::nullopt;
  }
  const CurveData* c = model.curve(snap.curve);
  if (c == nullptr || !leavesPartway(*c, construction)) {
    return std::nullopt;
  }
  double t = 0.0;
  const V2 on = c->curve.nearest(snap.at, &t);
  const V2 tangent = c->curve.tangent(t);
  if (norm(tangent) <= 0.0) {
    return std::nullopt;
  }
  return CurveStart{c->id, on, tangent, QString()};
}

// The circle or arc a drawing tool's circle or arc will touch (mitcad#8098):
// found for each place of the pointer, shown by the preview and held by a
// Tangent at the commit.
struct ToolContact {
  CurveContact contact;
  // The next click's place, where the contact moves it.
  std::optional<V2> through;
};

// Whether the tools look for one: Add constraints while drawing is on, the
// Object snap menu has Tangent checked (mitcad#8194) and the key that pauses
// the alignment hints is not held.
bool infersContact(const SketchController& c) {
  return addConstraintsWhileDrawing() && c.objectSnapRuns(QStringLiteral("tangent")) &&
         !pausesAlignmentHints(QGuiApplication::keyboardModifiers());
}

// The search from `snap`. A place picked on the sketch's or a body's geometry
// stays on the circle; one along the curve touched may move along it, and
// so may one on an axis when the click makes no end that is held there.
ContactSearch contactSearch(const SketchController& c, const Snap& snap, bool end) {
  ContactSearch search;
  search.model = &c.model();
  search.tolerance = kContactPixels * c.pixel();
  search.pointer = snap.at;
  if (snap.kind == Snap::Kind::Grid || (!snap.axis.isEmpty() && c.gridSnap())) {
    search.unrounded = snap.unrounded;
  }
  const bool along = snap.kind == Snap::Kind::OnCurve && !snap.segment && !snap.extended && !snap.aligned();
  if (along && snap.axis.isEmpty()) {
    search.picked = snap.curve;
  }
  if (snap.onGeometry() && (end || !along || snap.axis.isEmpty())) {
    search.keep = snap.at;
  }
  return search;
}

// The contact in a preview: the curve touched highlighted, and the Tangent
// symbol beside the place when the next click makes the relation.
void previewContact(ToolPreview& preview, const SketchController& c, const CurveContact& contact, bool symbol) {
  if (const CurveData* other = c.model().curve(contact.curve)) {
    preview.curve(other->curve, 2.0 * c.pixel(), Style::Highlight);
  }
  if (symbol) {
    preview.glyph = QStringLiteral("tangent");
    preview.glyphAt = contact.at;
  }
}

// For UI tests, when it changes.
void logContact(const std::optional<ToolContact>& contact, QString& logged) {
  const QString shown =
      contact ? QStringLiteral("%1 at %2").arg(contact->contact.curve, text(contact->contact.at)) : QString();
  if (shown != logged) {
    logged = shown;
    qDebug().noquote() << QStringLiteral("Tangent preview: %1").arg(shown.isEmpty() ? QStringLiteral("none") : shown);
  }
}

// The Tangent of the new `curve` at the contact the preview showed, where
// the curve touches there as it was made.
void holdContact(SketchOp& op, const QString& curve, const CurveContact& contact) {
  const CurveData* drawn = op.model().curve(curve);
  if (drawn == nullptr) {
    return;
  }
  for (const CurveContact& now : curveContacts(op.model(), drawn->curve, {curve})) {
    if (now.curve == contact.curve) {
      op.addAuto(contactTangent(contact.curve, curve));
      return;
    }
  }
}

// ---------------------------------------------------------------------------
// Line

// A drag from the chain's end, or from the end of a line or an arc pressed
// to start a chain (mitcad#1393), draws an arc instead of a line: tangent
// to the curve when the drag leaves along it, normal to it when it leaves
// across (LineArcs.hpp); the choice is made once the drag is 8 px from the
// point, and made again when it comes back within them. Radius and Sweep
// fields place the arc; a typed radius becomes its radius dimension.
class LineTool : public SketchTool {
public:
  using SketchTool::SketchTool;

  bool usesConstruction() const override { return true; } // mitcad#3652

  QString name() const override { return QObject::tr("Line"); }
  AutoKind autoKind() const override { return AutoKind::Line; }
  QStringList infersSnaps() const override {
    return {QStringLiteral("tangent"), QStringLiteral("perpendicular"), QStringLiteral("parallel")};
  }

  void start() override { m_c.hint(QObject::tr("Line: click the start point.")); }

  // The chain's start once it has one (mitcad#5755); each line it adds
  // commits an action.
  int pointsHeld() const override { return m_state == State::First ? 0 : 1; }

  Snap placedSnap(const Snap& snap) const override {
    return m_state == State::Chain && snap.aligned() ? heldEnd(snap) : snap;
  }

  void move(const Snap& snap) override {
    m_snap = snap;
    if (m_state == State::First) {
      return;
    }
    if (m_arcPress && m_state == State::Chain && screenDistance(snap.screen, m_arcPressAt) > 4.0) {
      startArc();
    }
    if (m_state == State::Arc) {
      chooseArc();
      updateArc();
      return;
    }
    // The line the cursor passed last: parallel and perpendicular to it.
    if (m_state == State::Chain) {
      const QString passed = m_c.entityAt(snap.screen, PickCurves);
      const CurveData* c = m_c.model().curve(passed);
      if (c != nullptr && c->isLine() && passed != m_previous) {
        m_reference = passed;
      }
    }
    update();
  }

  void press(const Snap& snap) override {
    m_snap = snap;
    if (m_state == State::First) {
      m_startSnap = snap;
      m_startAxes = axesAt(m_c.model(), snap);
      m_start = snap.at;
      m_state = State::Chain;
      m_end = m_start;
      m_hold.reset();
      m_c.setFields(fields());
      m_c.hint(QObject::tr("Line: click the end point, or type the length (Tab: angle). "
                           "Drag from the end for an arc; a right-click ends the chain."));
      // On the end of a line or an arc (mitcad#1393): a drag draws an arc
      // from that curve, a click starts the chain there as before.
      if (snap.atPoint() && arcSource(m_c.model(), snap.point, m_c.construction(), nullptr)) {
        m_arcPress = true;
        m_arcFromFirst = true;
        m_arcPressAt = snap.screen;
      }
      return;
    }
    if (m_state != State::Chain) {
      return;
    }
    // A place worked out from picks lies away from the pointer (mitcad#8194).
    const QPointF clicked = snap.kind == Snap::Kind::Placed ? m_c.toScreen(snap.at) : snap.screen;
    if (!m_startPoint.isEmpty() && screenDistance(clicked, m_c.toScreen(m_start)) <= 8.0) {
      // On the chain's end: a click ends the chain, a drag draws an arc.
      m_arcPress = true;
      m_arcPressAt = snap.screen;
      return;
    }
    commitLine(m_snap);
  }

  void release(const Snap& snap) override {
    if (!m_arcPress) {
      return;
    }
    m_arcPress = false;
    if (m_state == State::Arc) {
      m_snap = snap;
      updateArc();
      m_state = State::Chain;
      commitArc(snap);
    } else if (m_arcFromFirst) {
      // A click on a curve's end: the chain starts there.
      m_arcFromFirst = false;
    } else {
      endChain();
    }
  }

  void doubleClick(const Snap& snap) override {
    Q_UNUSED(snap);
    endChain();
  }

  bool confirm() override {
    if (m_state == State::Arc) {
      // Enter with the button still down: the arc of the typed values.
      m_arcPress = false;
      updateArc();
      m_state = State::Chain;
      commitArc(m_snap);
      return true;
    }
    if (m_state != State::Chain) {
      return false;
    }
    if (m_c.typed(QStringLiteral("length")) || m_c.typed(QStringLiteral("angle"))) {
      update();
      Snap free;
      free.at = m_end;
      commitLine(free);
    } else {
      endChain();
    }
    return true;
  }

  bool cancel() override {
    if (m_state == State::First) {
      return false;
    }
    if (m_state == State::Arc && !m_arcFromFirst) {
      // Esc during the drag: no arc; the chain goes on.
      m_arcPress = false;
      m_state = State::Chain;
      m_c.setFields(fields());
      m_c.hint(QObject::tr("Line: click the end point; double-click, Esc or a right-click ends the chain."));
      return true;
    }
    endChain();
    return true;
  }

  void fieldsEdited() override {
    if (m_state == State::Arc) {
      updateArc();
      return;
    }
    update();
  }

  void paint(ToolPreview& preview) const override {
    if (m_state == State::Chain && dist(m_start, m_end) > 0.0) {
      if (m_plan) {
        previewAuto(preview, m_c, *m_plan, (m_start + m_end) / 2.0, V2{});
      }
      preview.line(m_start, m_end);
      fieldLength(preview, m_c, QStringLiteral("length"), m_start, m_end);
      if (m_previous.isEmpty()) {
        const double angle = m_c.fieldValue(QStringLiteral("angle")).value_or(displayAngle());
        if (std::abs(angle) > 1e-9) {
          fieldSweep(preview, m_c, Curve2::arc(m_start, dist(m_start, m_end) * 0.4,
                                              0.0, angleOf(m_end - m_start)), angle);
        }
      } else {
        fieldAngle(preview, m_c, m_start, m_prevDir, m_end - m_start, dist(m_start, m_end) * 0.65);
      }
      preview.points.push_back(m_end);
      if (const QString direction = shownDirection(); !direction.isEmpty()) {
        preview.glyph = direction;
        preview.glyphAt = (m_start + m_end) / 2.0;
      }
    } else if (m_state == State::Arc) {
      const LineArcKind kind = arcKind();
      if (const auto arc = lineArc(kind, m_start, m_prevDir, m_arcEnd, m_snap.at)) {
        preview.curve(*arc, 2.0 * m_c.pixel());
        preview.glyph = kind == LineArcKind::Normal ? QStringLiteral("perpendicular") : QStringLiteral("tangent");
        preview.glyphAt = m_start;
        preview.points.push_back(m_arcEnd);
        fieldRadius(preview, m_c, QStringLiteral("radius"), arc->center, arc->radius, m_arcEnd - arc->center);
        fieldSweep(preview, m_c, *arc, m_c.fieldValue(QStringLiteral("angle")).value_or(sweep(arc->start, arc->end)));
      }
    } else if (m_state == State::First) {
      previewReference(preview, m_c, m_c.autoPlan());
    }
  }

private:
  enum class State { First, Chain, Arc };
  struct Inference {
    QString type;
    QString other;
    V2 at;
  };

  // The direction whose symbol the preview shows: not while Add constraints
  // while drawing is off (mitcad#4341), as nothing would be added.
  QString shownDirection() const {
    return m_inference && addConstraintsWhileDrawing() ? m_inference->type : QString();
  }

  // What holds the end where the tool put it, for the cursor's `snap`.
  Snap heldEnd(const Snap& snap) const { return m_hold ? *m_hold : at(snap, m_end); }

  // For UI tests, when it changes on an acquired point's guide: the symbol
  // the preview shows and what holds the end (mitcad#7599).
  void logGuideEnd() {
    QString shown;
    if (m_snap.aligned()) {
      const QString direction = shownDirection();
      const Snap placed = heldEnd(m_snap);
      shown = QStringLiteral("%1, %2").arg(direction.isEmpty() ? QStringLiteral("no direction") : direction,
                                           placed.aligned() ? placed.describe() : QStringLiteral("off the guide"));
    }
    if (shown == m_loggedGuideEnd) {
      return;
    }
    m_loggedGuideEnd = shown;
    if (!shown.isEmpty()) {
      qDebug().noquote() << QStringLiteral("Line preview on a guide: %1").arg(shown);
    }
  }

  static QVector<FieldSpec> fields() {
    return {{QStringLiteral("length"), QObject::tr("Length"), FieldSpec::Kind::Length},
            {QStringLiteral("angle"), QObject::tr("Angle"), FieldSpec::Kind::Angle}};
  }

  // The arc's values (mitcad#1393): its radius, then its sweep.
  static QVector<FieldSpec> arcFields() {
    return {{QStringLiteral("radius"), QObject::tr("Radius"), FieldSpec::Kind::Length, 0.0, true},
            {QStringLiteral("angle"), QObject::tr("Sweep"), FieldSpec::Kind::Angle, 0.0, true}};
  }

  // The drag left the point: an arc from it. Pressed on a curve's end to
  // start a chain, the arc leaves that curve.
  void startArc() {
    if (m_arcFromFirst) {
      m_startPoint = m_startSnap.point;
      if (const auto p = m_c.model().pointAt(m_startPoint)) {
        m_start = *p;
      }
      if (!chooseSource()) {
        m_startPoint.clear();
        m_arcPress = false;
        m_arcFromFirst = false;
        return;
      }
    }
    m_state = State::Arc;
    m_arcKind.reset();
    m_arcEnd = m_snap.at;
    m_c.setFields(arcFields());
    m_c.hint(QObject::tr("Line: release where the arc ends, or type the radius (Tab: sweep). "
                         "Along the curve: a tangent arc; across it: a normal arc."));
  }

  // The curve an arc pressed on the end of curves leaves (mitcad#6010): of
  // the curves that end there, the one leaving nearest the drag's way on
  // the screen (as dragKind measures it), chosen again with the kind. False
  // when none ends there.
  bool chooseSource() {
    const std::vector<LeavingCurve> leaving = leavingCurves(m_c.model(), m_startPoint, m_c.construction());
    if (leaving.empty()) {
      return false;
    }
    const QPointF at = m_c.toScreen(m_start);
    std::vector<V2> onScreen;
    onScreen.reserve(leaving.size());
    for (const LeavingCurve& l : leaving) {
      const QPointF along = m_c.toScreen(m_start + l.direction * (20.0 * m_c.pixel())) - at;
      onScreen.push_back(V2{along.x(), along.y()});
    }
    const QPointF drag = m_snap.screen - at;
    const int chosen = std::max(0, nearestLeaving(onScreen, V2{0.0, 0.0}, V2{drag.x(), drag.y()}));
    const LeavingCurve& source = leaving[static_cast<std::size_t>(chosen)];
    if (source.curve != m_previous) {
      qDebug().noquote() << QStringLiteral("Line: an arc from the end %1 of %2").arg(m_startPoint, source.curve);
    }
    m_prevDir = source.direction;
    m_previous = source.curve;
    const CurveData* curve = m_c.model().curve(source.curve);
    m_prevArc = curve == nullptr || !curve->isLine();
    return true;
  }

  // Whether the curve the arc leaves takes a normal arc: a line or an arc.
  bool normalAllowed() const {
    const CurveData* source = m_c.model().curve(m_previous);
    return source != nullptr && (source->isLine() || source->isArc());
  }

  // The kind chosen, or the one the drag gives now while it is still near
  // the point.
  LineArcKind arcKind() const { return m_arcKind.value_or(dragKind()); }

  // The kind the pointer's way from the point gives, on the screen: the
  // snapped position (a grid point, mitcad#1393's first UI run) can lie
  // in another direction than the drag's first pixels.
  LineArcKind dragKind() const {
    const QPointF at = m_c.toScreen(m_start);
    const QPointF along = m_c.toScreen(m_start + m_prevDir * (20.0 * m_c.pixel())) - at;
    const QPointF drag = m_snap.screen - at;
    return lineArcKind(V2{along.x(), along.y()}, V2{drag.x(), drag.y()}, normalAllowed());
  }

  // Chosen once the drag is 8 px from the point; chosen again after it
  // comes back within them.
  void chooseArc() {
    if (screenDistance(m_snap.screen, m_c.toScreen(m_start)) <= 8.0) {
      m_arcKind.reset();
      return;
    }
    if (!m_arcKind) {
      if (m_arcFromFirst) {
        chooseSource();
      }
      m_arcKind = dragKind();
      qDebug().noquote() << QStringLiteral("Line arc: %1")
                                .arg(*m_arcKind == LineArcKind::Normal ? QStringLiteral("normal")
                                                                        : QStringLiteral("tangent"));
    }
  }

  // The arc's end from the cursor and the typed values, and the values it
  // has shown in the fields. The arc leaves toward the cursor's side, also
  // when a typed sweep of 180 degrees or more puts its end on the other
  // (mitcad#1608).
  void updateArc() {
    const LineArcKind kind = arcKind();
    const V2 direction = lineArcDirection(kind, m_prevDir, m_start, m_snap.at);
    m_arcEnd = lineArcEnd(m_start, direction, m_snap.at, m_c.fieldValue(QStringLiteral("radius")),
                          m_c.fieldValue(QStringLiteral("angle")));
    if (const auto arc = lineArc(kind, m_start, m_prevDir, m_arcEnd, m_snap.at)) {
      m_c.setLive(QStringLiteral("radius"), arc->radius);
      m_c.setLive(QStringLiteral("angle"), sweep(arc->start, arc->end));
    }
  }

  // The direction of a typed angle: from the sketch x axis for the first
  // line, from the previous line (as an angle dimension measures it) for
  // the next, on the cursor's side.
  V2 typedDirection(double angle, const V2& cursor) const {
    if (m_previous.isEmpty()) {
      return polar(angle);
    }
    const double base = angleOf(m_prevDir);
    const V2 a = polar(base + angle);
    const V2 b = polar(base - angle);
    const V2 want = unit(cursor - m_start);
    return dot(a, want) >= dot(b, want) ? a : b;
  }

  // A typed Angle of a chain's first line kept as its angle dimension
  // (mitcad#3598): from the sketch's x axis (made now when the sketch lacks
  // it), the reference typedDirection placed the line from, to the line,
  // over the sector the line lies in (`reverse_a` and `reverse_b` false, so
  // that a new value keeps the side): the typed angle above the axis, 360
  // degrees less it below, the typed expression kept (axisAngleDimension).
  // Not for a line along an axis, which Horizontal or Vertical holds; a
  // refused one is left out and said (SketchOp::attempt).
  void dimensionAxisAngle(SketchOp& op, const QString& line, double angle) {
    const auto dimension = axisAngleDimension(angle, m_c.fieldExpression(QStringLiteral("angle")));
    if (!dimension || op.model().curve(line) == nullptr) {
      return;
    }
    const QString axis = op.axisInput(axisPick(QStringLiteral("x")));
    if (axis.isEmpty()) {
      qDebug().noquote() << QStringLiteral("Line %1: no sketch x axis for its angle dimension: %2")
                                .arg(line, logname::text(op.error()));
      return;
    }
    op.addDimension({{QStringLiteral("type"), QStringLiteral("angle")},
                     {QStringLiteral("a"), axis},
                     {QStringLiteral("b"), line},
                     {QStringLiteral("reverse_a"), false},
                     {QStringLiteral("reverse_b"), false}},
                    dimension->expression);
    // For UI tests.
    qDebug().noquote() << QStringLiteral("Line %1: angle dimension %2 deg from the sketch x axis (%3)")
                              .arg(line, QString::number(dimension->value * 180.0 / kPi, 'g', 10),
                                   dimension->expression);
  }

  double displayAngle() const {
    const V2 d = m_end - m_start;
    if (norm(d) <= 0.0) {
      return 0.0;
    }
    if (m_previous.isEmpty()) {
      return normalizeAngle(angleOf(d));
    }
    return std::acos(std::clamp(dot(unit(d), m_prevDir), -1.0, 1.0));
  }

  // A direction for the end `p` within 6 px, measured at the end and at
  // the pointer's own place `pointer`, which differ when the end snapped
  // to the grid (mitcad#5638, PointerDirection.hpp): the end then goes on
  // the direction with its grid coordinate along it.
  std::optional<Inference> infer(const V2& p, const V2& pointer) const {
    const V2 d = p - m_start;
    const double px = m_c.pixel();
    if (norm(d) < 4.0 * px) {
      return std::nullopt;
    }
    // A direction the auto constraints give replaces the inferred one.
    if (m_plan && (m_plan->has(QStringLiteral("parallel")) || m_plan->has(QStringLiteral("perpendicular")))) {
      return std::nullopt;
    }
    struct Option {
      QString type;
      QString other;
      V2 dir;
      bool forward;
    };
    std::vector<Option> options = {{QStringLiteral("horizontal"), QString(), {1, 0}, false},
                                   {QStringLiteral("vertical"), QString(), {0, 1}, false}};
    // As the Object snap menu has them checked (mitcad#8194).
    const bool perpendicular = m_c.objectSnapRuns(QStringLiteral("perpendicular"));
    if (!m_previous.isEmpty()) {
      if (m_prevArc && m_c.objectSnapRuns(QStringLiteral("tangent"))) {
        options.push_back({QStringLiteral("tangent"), m_previous, m_prevDir, true});
      } else if (!m_prevArc && perpendicular) {
        options.push_back({QStringLiteral("perpendicular"), m_previous, perp(m_prevDir), false});
      }
    }
    const CurveData* reference = m_c.model().curve(m_reference);
    if (reference != nullptr && reference->isLine() && m_reference != m_previous) {
      const V2 r = unit(reference->curve.b - reference->curve.a);
      if (m_c.objectSnapRuns(QStringLiteral("parallel"))) {
        options.push_back({QStringLiteral("parallel"), m_reference, r, false});
      }
      if (perpendicular) {
        options.push_back({QStringLiteral("perpendicular"), m_reference, perp(r), false});
      }
    }
    std::optional<Inference> best;
    double bestOffset = 6.0;
    for (const Option& o : options) {
      const auto offset = directionOffset(m_start, o.dir, p, pointer, px, o.forward);
      if (offset && *offset <= bestOffset) {
        bestOffset = *offset - 1e-9; // the first of equal options wins
        best = Inference{o.type, o.other, onDirection(m_start, o.dir, p)};
      }
    }
    return best;
  }

  void update() {
    if (m_state != State::Chain) {
      return;
    }
    m_inference.reset();
    m_hold.reset();
    // The auto constraints (mitcad#189) to the session's first or last
    // line, not to a line the cursor passed: a direction they give
    // replaces the inferred one.
    m_plan = m_c.autoPlan();
    V2 end = m_snap.at;
    const auto length = m_c.fieldValue(QStringLiteral("length"));
    const auto angle = m_c.fieldValue(QStringLiteral("angle"));
    const bool free = m_snap.kind == Snap::Kind::None || m_snap.kind == Snap::Kind::Grid;
    // Touching a circle or arc of the sketch (mitcad#1024): the end goes to
    // the touching point when the cursor is that near, as an inferred
    // direction moves it, and the line takes a tangent there.
    std::optional<Snap> touch;
    const bool ontoCurve = m_snap.kind == Snap::Kind::OnCurve && m_snap.axis.isEmpty();
    if (!angle && !length && !m_plan && (free || ontoCurve) &&
        m_c.objectSnapRuns(QStringLiteral("tangent"))) {
      QSet<QString> skip;
      if (!m_previous.isEmpty()) {
        skip.insert(m_previous);
      }
      touch = tangentTouch(m_c.model(), m_start, end, 6.0 * m_c.pixel(), skip);
    }
    // Onto a line of the sketch, along it (mitcad#2771): an inferred
    // direction ends the line where it crosses that line. Not with the
    // palette's Auto constraints, whose direction moves the end on.
    const CurveData* onto = ontoCurve && !m_snap.onExtension() ? m_c.model().curve(m_snap.curve) : nullptr;
    // A control polygon segment is a line here too (mitcad#6573).
    const bool lineSnap = !m_plan && ((ontoCurve && m_snap.segment) ||
                                      (onto != nullptr && onto->isLine() && onto->axis.isEmpty()));
    if (angle) {
      const V2 dir = typedDirection(*angle, end);
      end = m_start + dir * (length ? *length : std::max(0.0, dot(end - m_start, dir)));
      // The typed angle has the last word; an end it leaves on the guide
      // (Angle 0 to a plumb one) stays held there (mitcad#7599).
      if (!length && !m_plan) {
        const auto crossing = alignedGuideSnap(m_snap, m_start, end, 6.0 * m_c.pixel());
        if (crossing && dist(crossing->at, end) <= 1e-9) {
          m_hold = crossing;
          end = crossing->at;
        }
      }
    } else if (touch) {
      m_inference = Inference{QStringLiteral("tangent"), touch->curve, touch->at};
      m_hold = touch;
      end = touch->at;
    } else {
      if (free || length) {
        if (const auto inference = infer(end, m_snap.pointerAt())) {
          m_inference = inference;
          end = inference->at;
        }
      } else if (const auto inference = infer(end, end)) {
        // Onto a sketch line (mitcad#2771, GitHub mitcad/Mitcad#846) or an
        // acquired point's one guide (mitcad#7599, GitHub
        // mitcad/Mitcad#2053) with a direction near: the end goes to where
        // the direction crosses it, which the preview shows and the click
        // holds on the line or level or plumb with the point, with the
        // direction kept; the crossing within the curves' snapping
        // distance (6 px) of the snapped place. Without such a crossing
        // (off the segment, parallel, too far) and on every other snap (a
        // point, two guides, a guide across a curve), only what the
        // snapped place already meets: the direction when it is exact
        // there, as the click would add it.
        std::optional<Snap> crossing;
        if (dist(inference->at, end) <= 2.0 * m_c.pixel()) {
          if (lineSnap) {
            crossing = alignedLineSnap(m_c.model(), m_snap, m_start, inference->at, 6.0 * m_c.pixel());
          } else if (!m_plan) {
            crossing = alignedGuideSnap(m_snap, m_start, inference->at, 6.0 * m_c.pixel());
          }
        }
        if (crossing && dist(crossing->at, m_start) >= 4.0 * m_c.pixel()) {
          m_inference = inference;
          m_inference->at = crossing->at;
          m_hold = crossing;
          end = crossing->at;
        } else if (dist(inference->at, end) <= 1e-9) {
          m_inference = inference;
          m_inference->at = end;
        }
      }
      if (length) {
        const V2 d = end - m_start;
        end = m_start + (norm(d) > 0.0 ? unit(d) : V2{1.0, 0.0}) * *length;
      }
      if (m_plan) {
        end = autoLineEnd(m_start, end, m_plan->reference, m_plan->types, length.has_value());
      }
    }
    m_end = end;
    m_c.setLive(QStringLiteral("length"), dist(m_start, m_end));
    m_c.setLive(QStringLiteral("angle"), displayAngle());
    logGuideEnd();
  }

  void commitLine(const Snap& snap) {
    update();
    if (dist(m_start, m_end) <= 1e-9) {
      return;
    }
    // An end moved onto the circle or arc it touches, or along the line or
    // the guide it snapped onto, is held there.
    const Snap endSnap = heldEnd(snap);
    SketchOp op(m_c);
    QJsonObject cmd = op.command(QStringLiteral("sketch.add_line"));
    const QJsonValue startInput = m_startPoint.isEmpty() ? op.pointInput(m_startSnap) : QJsonValue(m_startPoint);
    const QJsonValue endInput = op.pointInput(endSnap);
    if (startInput == endInput) {
      op.rollback();
      return;
    }
    cmd.insert(QStringLiteral("start"), startInput);
    cmd.insert(QStringLiteral("end"), endInput);
    cmd.insert(QStringLiteral("construction"), m_c.construction());
    QJsonObject result;
    if (!op.run(cmd, &result)) {
      refuse(m_c, op, name());
      return;
    }
    const QString line = made(result).value(0);
    QString startPoint;
    QString endPoint;
    V2 drawnStart = m_start;
    V2 drawnEnd = m_end;
    if (const CurveData* c = op.model().curve(line)) {
      startPoint = c->start;
      endPoint = c->end;
      drawnStart = c->curve.a;
      drawnEnd = c->curve.b;
    }
    QString inferred;
    const auto angle = m_c.fieldValue(QStringLiteral("angle"));
    if (m_inference) {
      inferred = m_inference->type;
    } else if (!angle || m_previous.isEmpty()) {
      // Exactly level or plumb as drawn, a typed angle of the first line
      // included (mitcad#1024); a typed angle to the previous line is its
      // angle dimension's.
      inferred = axisAlignment(drawnStart, drawnEnd);
    }
    // A line along an axis both its ends lie on (mitcad#948): the end held
    // on the axis and a horizontal or vertical constraint would say the
    // same twice, and the model refuses the second. An end that snapped
    // onto the axis is kept there by the direction from a start on it; at
    // an existing point on the axis (the origin), the direction is the
    // axis's already.
    const QString endAxes = axesAt(m_c.model(), endSnap);
    const QString along = inferred == QStringLiteral("horizontal") ? QStringLiteral("x")
                          : inferred == QStringLiteral("vertical") ? QStringLiteral("y")
                                                                   : QString();
    const bool onAxis = !along.isEmpty() && m_startAxes.contains(along) && endAxes.contains(along);
    const bool endOnAxis = onAxis && endSnap.kind == Snap::Kind::OnCurve;
    if (m_startPoint.isEmpty() && !shares(m_startSnap)) {
      op.constrain(startPoint, m_startSnap);
    }
    if (!shares(endSnap) && !endOnAxis) {
      op.constrain(endPoint, endSnap);
    }
    if (m_c.typed(QStringLiteral("length"))) {
      op.addDimension({{QStringLiteral("type"), QStringLiteral("length")}, {QStringLiteral("line"), line}},
                      m_c.fieldExpression(QStringLiteral("length")));
    }
    if (angle && !m_previous.isEmpty() && !m_prevArc) {
      op.addDimension({{QStringLiteral("type"), QStringLiteral("angle")},
                       {QStringLiteral("a"), m_previous},
                       {QStringLiteral("b"), line}},
                      m_c.fieldExpression(QStringLiteral("angle")));
    } else if (angle && m_previous.isEmpty() && inferred.isEmpty()) {
      dimensionAxisAngle(op, line, *angle);
    }
    if (!m_c.applyAutoConstraints(op, line, QObject::tr("line"))) {
      takenBack(m_c, op, name());
      return;
    }
    // The inferred direction after the typed dimensions and the palette's
    // Auto constraints, which the user chose (mitcad#1024): one they make
    // redundant (a line the palette's perpendicular makes plumb) is
    // skipped, not the user's.
    if (onAxis && !endOnAxis) {
      qDebug().noquote() << QStringLiteral("Line %1 lies on the sketch %2 axis: no %3 constraint")
                                .arg(line, along, inferred);
    } else if (inferred == QStringLiteral("horizontal") || inferred == QStringLiteral("vertical")) {
      // Only when safe: a direction the line has only nearly (an end
      // snapped a pixel off level) is not forced on it.
      op.addAuto({{QStringLiteral("type"), inferred}, {QStringLiteral("line"), line}});
    } else if (!inferred.isEmpty() && m_inference) {
      op.addAuto({{QStringLiteral("type"), inferred},
                  {QStringLiteral("a"), m_inference->other},
                  {QStringLiteral("b"), line}});
    }
    // Tangent where an end lies on a circle or arc and the line runs
    // along it there.
    op.addTangents(line);
    op.commit();
    m_c.recordAutoEntity(line);
    const V2 from = m_start;
    V2 to = m_end;
    if (const CurveData* c = m_c.model().curve(line)) {
      to = c->curve.b;
      m_prevDir = unit(c->curve.b - c->curve.a);
    } else {
      m_prevDir = unit(m_end - m_start);
    }
    qDebug().noquote() << QStringLiteral("Added line %1 from %2 to %3%4")
                              .arg(line, text(from), text(to),
                                   inferred.isEmpty() ? QString() : QStringLiteral(" (%1)").arg(inferred));
    // Where its ends lie in the design (mitcad#505: on the sketch's face
    // where the view shows it).
    const auto designText = [this](const V2& p) {
      const gp_Pnt at = m_c.model().place(p);
      return QStringLiteral("(%1, %2, %3)")
          .arg(QString::number(at.X(), 'f', 6), QString::number(at.Y(), 'f', 6), QString::number(at.Z(), 'f', 6));
    };
    qDebug().noquote() << QStringLiteral("Line %1 in the design from %2 to %3").arg(line, designText(from), designText(to));
    m_previous = line;
    m_prevArc = false;
    m_start = to;
    m_startPoint = endPoint;
    m_startAxes = endAxes;
    if (m_chainStart.isEmpty()) {
      m_chainStart = startPoint;
    }
    m_reference.clear();
    if (endPoint == m_chainStart) {
      qDebug() << "Line chain closed";
      endChain();
      return;
    }
    m_c.setFields(fields());
    m_end = m_start;
  }

  // A refused or straight arc (released straight ahead of the curve, or
  // straight across for a normal arc): the chain goes on from where it
  // was; one an arc from a curve's end was to start starts with a line
  // from that point, as after a click there.
  void arcNotMade() {
    qDebug().noquote() << QStringLiteral("Line: no arc from %1").arg(m_startPoint);
    if (m_arcFromFirst) {
      m_arcFromFirst = false;
      m_startPoint.clear();
      m_previous.clear();
      m_prevArc = false;
      m_prevDir = V2{1.0, 0.0};
      m_end = m_start;
    }
    m_arcKind.reset();
    m_c.setFields(fields());
    m_c.hint(QObject::tr("Line: click the end point; double-click, Esc or a right-click ends the chain."));
  }

  void commitArc(const Snap& snap) {
    const LineArcKind kind = arcKind();
    const bool normal = kind == LineArcKind::Normal;
    const auto preview = lineArc(kind, m_start, m_prevDir, m_arcEnd, m_snap.at);
    if (!preview) {
      arcNotMade();
      return;
    }
    // Moved by typed values: no longer on what it snapped to.
    const Snap endSnap = at(snap, m_arcEnd);
    SketchOp op(m_c);
    QJsonObject cmd = op.command(QStringLiteral("sketch.arc"));
    cmd.insert(QStringLiteral("mode"), normal ? QStringLiteral("normal") : QStringLiteral("tangent"));
    cmd.insert(QStringLiteral("from"), m_startPoint);
    // The curve the preview leaves (mitcad#6010): other curves may end at
    // the same point.
    if (!m_previous.isEmpty()) {
      cmd.insert(QStringLiteral("curve"), m_previous);
    }
    cmd.insert(QStringLiteral("end"), op.pointInput(endSnap));
    if (normal) {
      // The side the preview leaves toward (mitcad#1608): past 180 degrees
      // the end is on the other side.
      const V2 leaving = lineArcDirection(kind, m_prevDir, m_start, m_snap.at);
      cmd.insert(QStringLiteral("toward"), xy(m_start + leaving));
    }
    cmd.insert(QStringLiteral("construction"), m_c.construction());
    QJsonObject result;
    if (!op.run(cmd, &result)) {
      refuse(m_c, op, normal ? QObject::tr("Normal arc") : QObject::tr("Tangent arc"));
      arcNotMade();
      return;
    }
    const QString arc = made(result).value(0);
    QString chainEnd;
    if (const CurveData* c = op.model().curve(arc)) {
      chainEnd = c->start == m_startPoint ? c->end : c->start;
    }
    if (!shares(endSnap)) {
      op.constrain(chainEnd, endSnap);
    }
    const bool dimensioned = m_c.typed(QStringLiteral("radius"));
    if (dimensioned) {
      op.addDimension({{QStringLiteral("type"), QStringLiteral("radius")}, {QStringLiteral("curve"), arc}},
                      m_c.fieldExpression(QStringLiteral("radius")));
    }
    op.addTangents(arc);
    op.commit();
    if (m_chainStart.isEmpty()) {
      m_chainStart = m_startPoint;
    }
    if (const auto p = m_c.model().pointAt(chainEnd)) {
      m_start = *p;
    }
    // The chain goes on from the arc just made, also where other curves end
    // at its end point (mitcad#6010).
    for (const LeavingCurve& l : leavingCurves(m_c.model(), chainEnd)) {
      if (l.curve == arc) {
        m_prevDir = l.direction;
      }
    }
    double radius = preview->radius;
    double swept = sweep(preview->start, preview->end);
    if (const CurveData* c = m_c.model().curve(arc)) {
      radius = c->curve.radius;
      swept = sweep(c->curve.start, c->curve.end);
    }
    qDebug().noquote() << QStringLiteral("Added %1 arc %2 to %3, radius %4 mm%5")
                              .arg(normal ? QStringLiteral("normal") : QStringLiteral("tangent"), arc, text(m_start))
                              .arg(radius, 0, 'f', 3)
                              .arg(dimensioned ? QStringLiteral(", dimensioned") : QString());
    // How far round it goes, for UI tests (mitcad#1608: a typed sweep of
    // 180 degrees or more).
    qDebug().noquote() << QStringLiteral("Line arc %1 sweeps %2 degrees").arg(arc).arg(swept * 180.0 / kPi, 0, 'f', 1);
    m_previous = arc;
    m_prevArc = true;
    m_arcFromFirst = false;
    m_startPoint = chainEnd;
    m_startAxes = axesAt(m_c.model(), endSnap);
    m_end = m_start;
    m_c.setFields(fields());
    m_c.hint(QObject::tr("Line: click the end point; double-click, Esc or a right-click ends the chain."));
  }

  void endChain() {
    if (m_state != State::First) {
      // The chain's end by any of its ways: a double-click, a click on its
      // last point, Enter, Esc or a right-click (mitcad#1085).
      qDebug() << "Line chain ended";
    }
    m_state = State::First;
    m_previous.clear();
    m_startPoint.clear();
    m_chainStart.clear();
    m_reference.clear();
    m_arcPress = false;
    m_arcFromFirst = false;
    m_arcKind.reset();
    m_inference.reset();
    m_hold.reset();
    m_loggedGuideEnd.clear();
    m_c.clearFields();
    m_c.hint(QObject::tr("Line: click the start point."));
  }

  State m_state = State::First;
  Snap m_snap;
  Snap m_startSnap;
  V2 m_start;
  V2 m_end;
  QString m_startPoint; // the point the next line starts from
  QString m_startAxes;  // the axes it lies on (axesAt, mitcad#948)
  QString m_chainStart;
  QString m_previous; // the chain's last curve
  V2 m_prevDir{1.0, 0.0};
  bool m_prevArc = false;
  QString m_reference;
  std::optional<Inference> m_inference;
  // The snap that holds an end the tool moved: onto the circle or arc it
  // touches (mitcad#1024), or to where its direction crosses the sketch
  // line (mitcad#2771) or the guide (mitcad#7599) it snapped onto.
  std::optional<Snap> m_hold;
  QString m_loggedGuideEnd;
  std::optional<AutoPlan> m_plan; // the auto constraints of the next line
  bool m_arcPress = false;
  QPointF m_arcPressAt;
  // Pressed on the end of a line or an arc to start the chain (mitcad#1393).
  bool m_arcFromFirst = false;
  std::optional<LineArcKind> m_arcKind; // chosen once the drag left the point
  V2 m_arcEnd;                          // where the arc ends
};

// ---------------------------------------------------------------------------
// A tool of a few clicks; the subclasses say what each click means.

class StepTool : public SketchTool {
public:
  using SketchTool::SketchTool;

  void start() override {
    m_clicks.clear();
    m_c.hint(prompt(0));
  }

  // The clicks taken so far (mitcad#5755); the last one commits.
  int pointsHeld() const override { return static_cast<int>(m_clicks.size()); }

  void move(const Snap& snap) override {
    m_snap = snap;
    if (!m_clicks.empty()) {
      live();
    }
  }

  void press(const Snap& snap) override {
    m_snap = snap;
    if (!m_clicks.empty()) {
      live();
    }
    // Typed values fix where the click lands.
    Snap placed = snap;
    if (!m_clicks.empty()) {
      placed = placedAt(snap);
    }
    m_clicks.push_back(placed);
    if (static_cast<int>(m_clicks.size()) >= clicks()) {
      finish();
      return;
    }
    m_c.setFields(fields(static_cast<int>(m_clicks.size())));
    m_c.hint(prompt(static_cast<int>(m_clicks.size())));
    live();
  }

  bool confirm() override {
    if (m_clicks.empty()) {
      return false;
    }
    Snap placed;
    placed.at = cursor();
    placed.screen = m_snap.screen;
    press(placed);
    return true;
  }

  bool cancel() override {
    if (m_clicks.empty()) {
      return false;
    }
    m_clicks.pop_back();
    m_c.clearFields();
    if (!m_clicks.empty()) {
      m_c.setFields(fields(static_cast<int>(m_clicks.size())));
    }
    m_c.hint(prompt(static_cast<int>(m_clicks.size())));
    return true;
  }

  void fieldsEdited() override { live(); }

protected:
  // The number of clicks.
  virtual int clicks() const = 0;
  virtual QString prompt(int clicked) const = 0;
  virtual QVector<FieldSpec> fields(int clicked) const {
    Q_UNUSED(clicked);
    return {};
  }
  // The position of the next click: the cursor, moved by typed values.
  virtual V2 cursor() const { return m_snap.at; }
  // What the next click takes at `cursor()`: `snap` where it is there still.
  virtual Snap placedAt(const Snap& snap) const { return at(snap, cursor()); }
  // Shows the cursor's values in the fields.
  virtual void live() {}
  // The last click: makes the shape.
  virtual void commit() = 0;

  void finish() {
    commit();
    m_clicks.clear();
    m_c.clearFields();
    m_c.hint(prompt(0));
  }

  V2 click(int i) const { return m_clicks[static_cast<std::size_t>(i)].at; }
  const Snap& snapOf(int i) const { return m_clicks[static_cast<std::size_t>(i)]; }
  int clicked() const { return static_cast<int>(m_clicks.size()); }
  double step() const { return 2.0 * m_c.pixel(); }

  std::vector<Snap> m_clicks;
  Snap m_snap;
};

// ---------------------------------------------------------------------------
// Midpoint Line (mitcad#1393)

// The first click is the line's middle, the second one end; the line runs
// as far on the other side, and its middle is a sketch point held there by
// a midpoint constraint (`sketch.add_line` with `midpoint`). Length and
// Angle fields as the Line tool's first line has; horizontal, vertical and
// the snapped points held as the Line tool holds them.
class MidpointLineTool : public StepTool {
public:
  using StepTool::StepTool;

  bool usesConstruction() const override { return true; } // mitcad#3652

  QString name() const override { return QObject::tr("Midpoint Line"); }
  QStringList infersSnaps() const override { return {QStringLiteral("tangent")}; } // mitcad#8194

  void paint(ToolPreview& preview) const override {
    if (clicked() == 0) {
      return;
    }
    const V2 middle = click(0);
    const V2 end = cursor();
    if (dist(middle, end) <= 0.0) {
      return;
    }
    const V2 start = middle * 2.0 - end;
    preview.line(start, end);
    preview.points = {start, middle, end};
    fieldLength(preview, m_c, QStringLiteral("length"), start, end);
    const double angle = m_c.fieldValue(QStringLiteral("angle")).value_or(normalizeAngle(angleOf(end - middle)));
    if (std::abs(angle) > 1e-9) {
      fieldSweep(preview, m_c, Curve2::arc(middle, dist(middle, end) * 0.4, 0.0, angleOf(end - middle)), angle);
    }
    const QString inferred = inference(m_snap.at);
    // Not while Add constraints while drawing is off (mitcad#4341).
    if (!inferred.isEmpty() && addConstraintsWhileDrawing()) {
      preview.glyph = inferred;
      preview.glyphAt = (middle + end) / 2.0;
    }
  }

protected:
  int clicks() const override { return 2; }

  QString prompt(int clicked) const override {
    return clicked == 0 ? QObject::tr("Midpoint Line: click the midpoint.")
                        : QObject::tr("Midpoint Line: click an end, or type the length (Tab: angle).");
  }

  QVector<FieldSpec> fields(int clicked) const override {
    if (clicked == 0) {
      return {};
    }
    return {{QStringLiteral("length"), QObject::tr("Length"), FieldSpec::Kind::Length, 0.0, true},
            {QStringLiteral("angle"), QObject::tr("Angle"), FieldSpec::Kind::Angle}};
  }

  // Horizontal or vertical: the end within 6 px of level (or plumb) with
  // the middle, while no angle is typed and the end snapped onto nothing
  // (or the grid), as the Line tool infers.
  QString inference(const V2& p) const {
    if (clicked() == 0 || m_c.fieldValue(QStringLiteral("angle"))) {
      return QString();
    }
    return stepAxisInference(m_c, m_snap, click(0), p, m_c.fieldValue(QStringLiteral("length")).has_value());
  }

  V2 cursor() const override {
    V2 p = m_snap.at;
    if (clicked() == 0) {
      return p;
    }
    const V2 middle = click(0);
    const auto length = m_c.fieldValue(QStringLiteral("length"));
    V2 direction = unit(p - middle);
    if (const auto angle = m_c.fieldValue(QStringLiteral("angle"))) {
      // The end on the cursor's side of the middle.
      direction = polar(*angle);
      if (dot(p - middle, direction) < 0.0) {
        direction = -direction;
      }
      p = middle + direction * std::max(0.0, dot(p - middle, direction));
    } else {
      p = levelOrPlumb(middle, p, inference(p));
      direction = unit(p - middle);
    }
    if (length) {
      p = middle + direction * (*length / 2.0);
    }
    return p;
  }

  void live() override {
    if (clicked() != 1) {
      return;
    }
    const V2 end = cursor();
    m_c.setLive(QStringLiteral("length"), 2.0 * dist(click(0), end));
    m_c.setLive(QStringLiteral("angle"), normalizeAngle(angleOf(end - click(0))));
  }

  void commit() override {
    const V2 middle = click(0);
    const V2 end = click(1);
    if (dist(middle, end) <= 1e-9) {
      return;
    }
    SketchOp op(m_c);
    QJsonObject cmd = op.command(QStringLiteral("sketch.add_line"));
    cmd.insert(QStringLiteral("mode"), QStringLiteral("midpoint"));
    cmd.insert(QStringLiteral("center"), op.pointInput(snapOf(0)));
    cmd.insert(QStringLiteral("end"), op.pointInput(snapOf(1)));
    cmd.insert(QStringLiteral("construction"), m_c.construction());
    QJsonObject result;
    if (!op.run(cmd, &result)) {
      refuse(m_c, op, name());
      return;
    }
    const QString line = made(result).value(0);
    V2 drawnStart = middle * 2.0 - end;
    V2 drawnEnd = end;
    if (const CurveData* c = op.model().curve(line)) {
      drawnStart = c->curve.a;
      drawnEnd = c->curve.b;
    }
    // The points that snapped onto geometry held there: the middle (a new
    // point unless it snapped to one) and the end.
    holdPoint(op, result, middle, snapOf(0), true);
    holdPoint(op, result, end, snapOf(1), true);
    if (m_c.typed(QStringLiteral("length"))) {
      op.addDimension({{QStringLiteral("type"), QStringLiteral("length")}, {QStringLiteral("line"), line}},
                      m_c.fieldExpression(QStringLiteral("length")));
    }
    // Exactly level or plumb as drawn, a typed angle included: only when
    // safe (SketchOp::addAuto).
    const QString inferred = axisAlignment(drawnStart, drawnEnd);
    if (!inferred.isEmpty()) {
      op.addAuto({{QStringLiteral("type"), inferred}, {QStringLiteral("line"), line}});
    }
    op.addTangents(line);
    op.commit();
    qDebug().noquote() << QStringLiteral("Added midpoint line %1 from %2 to %3 about %4%5")
                              .arg(line, text(drawnStart), text(drawnEnd), text(middle),
                                   inferred.isEmpty() ? QString() : QStringLiteral(" (%1)").arg(inferred));
  }
};

// ---------------------------------------------------------------------------
// Rectangle

// The 2-Point and Center Rectangle also come with rounded corners
// (mitcad#867): a Corner Radius field beside Width and Height, and the
// model's `sketch.rectangle` with `radius` (four tangent arcs, Equal, one
// radius dimension).
class RectangleTool : public StepTool {
public:
  RectangleTool(SketchController& c, const QString& mode, bool rounded = false)
      : StepTool(c), m_mode(mode), m_rounded(rounded) {}

  bool usesConstruction() const override { return true; } // mitcad#3652

  QString name() const override {
    if (m_rounded) {
      return m_mode == QStringLiteral("center") ? QObject::tr("Center Rounded Rectangle")
                                                : QObject::tr("2-Point Rounded Rectangle");
    }
    if (m_mode == QStringLiteral("three_point")) {
      return QObject::tr("3-Point Rectangle");
    }
    return m_mode == QStringLiteral("center") ? QObject::tr("Center Rectangle")
                                              : QObject::tr("2-Point Rectangle");
  }
  QStringList infersSnaps() const override { return {QStringLiteral("tangent")}; } // mitcad#8194

  void paint(ToolPreview& preview) const override {
    if (clicked() == 0) {
      return;
    }
    const auto corners = cornersFor(cursor());
    if (corners.empty()) {
      preview.line(click(0), cursor());
      fieldLength(preview, m_c, QStringLiteral("length"), click(0), cursor());
      return;
    }
    if (m_rounded) {
      paintRounded(preview, corners);
    } else {
      preview.add({corners.begin(), corners.end()}, Style::Draw, true);
    }
    if (m_mode != QStringLiteral("three_point")) {
      fieldLength(preview, m_c, QStringLiteral("width"), corners[2], corners[3], -36.0);
    }
    fieldLength(preview, m_c, QStringLiteral("height"), corners[1], corners[2], -68.0);
    if (m_mode == QStringLiteral("center")) {
      preview.line(corners[0], corners[2], Style::Construction);
    }
  }

protected:
  int clicks() const override { return m_mode == QStringLiteral("three_point") ? 3 : 2; }

  QString prompt(int clicked) const override {
    if (m_rounded) {
      if (m_mode == QStringLiteral("center")) {
        return clicked == 0 ? QObject::tr("Center Rounded Rectangle: click the center.")
                            : QObject::tr("Center Rounded Rectangle: click a corner, or type the width "
                                          "(Tab: height, corner radius).");
      }
      return clicked == 0 ? QObject::tr("Rounded Rectangle: click the first corner.")
                          : QObject::tr("Rounded Rectangle: click the opposite corner, or type the width "
                                        "(Tab: height, corner radius).");
    }
    if (m_mode == QStringLiteral("center")) {
      return clicked == 0 ? QObject::tr("Center Rectangle: click the center.")
                          : QObject::tr("Center Rectangle: click a corner, or type the width (Tab: height).");
    }
    if (m_mode == QStringLiteral("three_point")) {
      return clicked == 0   ? QObject::tr("3-Point Rectangle: click the first corner.")
             : clicked == 1 ? QObject::tr("3-Point Rectangle: click the end of the first side.")
                            : QObject::tr("3-Point Rectangle: click the opposite side, or type the height.");
    }
    return clicked == 0 ? QObject::tr("Rectangle: click the first corner.")
                        : QObject::tr("Rectangle: click the opposite corner, or type the width (Tab: height).");
  }

  QVector<FieldSpec> fields(int clicked) const override {
    if (m_mode == QStringLiteral("three_point")) {
      if (clicked == 1) {
        return {{QStringLiteral("length"), QObject::tr("Length"), FieldSpec::Kind::Length}};
      }
      return {{QStringLiteral("height"), QObject::tr("Height"), FieldSpec::Kind::Length}};
    }
    QVector<FieldSpec> result = {{QStringLiteral("width"), QObject::tr("Width"), FieldSpec::Kind::Length},
                                 {QStringLiteral("height"), QObject::tr("Height"), FieldSpec::Kind::Length}};
    if (m_rounded) {
      result.push_back(
          FieldSpec(QStringLiteral("radius"), QObject::tr("Corner Radius"), FieldSpec::Kind::Length).placingNothing());
    }
    return result;
  }

  // The corner radius: the typed one, else the last one used.
  double radius() const {
    if (const auto typed = m_c.fieldValue(QStringLiteral("radius"))) {
      return *typed;
    }
    return m_radius;
  }

  // The outline with its corners (counter-clockwise) rounded by radius(),
  // sharp while the radius does not fit (the model refuses it), and the
  // radius field at the second corner.
  void paintRounded(ToolPreview& preview, const std::vector<V2>& corners) const {
    const double shorter = std::min(dist(corners[0], corners[1]), dist(corners[1], corners[2]));
    const double r = radius();
    const bool fits = r > 0.0 && r < shorter / 2.0;
    if (!fits) {
      preview.add({corners.begin(), corners.end()}, Style::Draw, true);
    }
    std::vector<V2> outline;
    for (std::size_t i = 0; i < corners.size(); ++i) {
      const V2& corner = corners[i];
      const V2 back = unit(corners[(i + 3) % 4] - corner);
      const V2 ahead = unit(corners[(i + 1) % 4] - corner);
      const double shown = fits ? r : shorter / 2.0;
      const V2 center = corner + (back + ahead) * shown;
      if (i == 1) {
        fieldRadius(preview, m_c, QStringLiteral("radius"), center, shown, corner - center);
      }
      if (!fits) {
        continue;
      }
      const Curve2 arc =
          Curve2::arc(center, r, angleOf(corner + back * r - center), angleOf(corner + ahead * r - center));
      const std::vector<V2> points = arc.sample(step());
      outline.insert(outline.end(), points.begin(), points.end());
    }
    if (fits) {
      preview.add(std::move(outline), Style::Draw, true);
    }
  }

  V2 cursor() const override {
    V2 p = m_snap.at;
    if (clicked() == 0) {
      return p;
    }
    const V2 a = click(0);
    if (m_mode == QStringLiteral("three_point")) {
      if (clicked() == 1) {
        if (const auto length = m_c.fieldValue(QStringLiteral("length"))) {
          p = a + unit(p - a) * *length;
        }
        return p;
      }
      if (const auto height = m_c.fieldValue(QStringLiteral("height"))) {
        const V2 n = perp(unit(click(1) - a));
        const double side = dot(p - click(1), n) >= 0 ? 1.0 : -1.0;
        p = click(1) + n * (side * *height);
      }
      return p;
    }
    const double scale = m_mode == QStringLiteral("center") ? 0.5 : 1.0;
    if (const auto width = m_c.fieldValue(QStringLiteral("width"))) {
      p.x = a.x + (p.x >= a.x ? 1.0 : -1.0) * *width * scale;
    }
    if (const auto height = m_c.fieldValue(QStringLiteral("height"))) {
      p.y = a.y + (p.y >= a.y ? 1.0 : -1.0) * *height * scale;
    }
    return p;
  }

  void live() override {
    const V2 p = cursor();
    const V2 a = click(0);
    if (m_mode == QStringLiteral("three_point")) {
      if (clicked() == 1) {
        m_c.setLive(QStringLiteral("length"), dist(a, p));
      } else {
        m_c.setLive(QStringLiteral("height"), std::abs(dot(p - click(1), perp(unit(click(1) - a)))));
      }
      return;
    }
    const double scale = m_mode == QStringLiteral("center") ? 2.0 : 1.0;
    m_c.setLive(QStringLiteral("width"), std::abs(p.x - a.x) * scale);
    m_c.setLive(QStringLiteral("height"), std::abs(p.y - a.y) * scale);
    if (m_rounded) {
      m_c.setLive(QStringLiteral("radius"), m_radius);
    }
  }

  std::vector<V2> cornersFor(const V2& p) const {
    const V2 a = click(0);
    if (m_mode == QStringLiteral("three_point")) {
      if (clicked() < 2) {
        return {};
      }
      const V2 b = click(1);
      const V2 n = perp(unit(b - a));
      const V2 h = n * dot(p - b, n);
      return {a, b, b + h, a + h};
    }
    if (m_mode == QStringLiteral("center")) {
      const V2 d{std::abs(p.x - a.x), std::abs(p.y - a.y)};
      return {{a.x - d.x, a.y - d.y}, {a.x + d.x, a.y - d.y}, {a.x + d.x, a.y + d.y}, {a.x - d.x, a.y + d.y}};
    }
    return {{std::min(a.x, p.x), std::min(a.y, p.y)},
            {std::max(a.x, p.x), std::min(a.y, p.y)},
            {std::max(a.x, p.x), std::max(a.y, p.y)},
            {std::min(a.x, p.x), std::max(a.y, p.y)}};
  }

  void commit() override {
    SketchOp op(m_c);
    QJsonObject cmd = op.command(QStringLiteral("sketch.rectangle"));
    cmd.insert(QStringLiteral("mode"), m_mode);
    const int last = clicked() - 1;
    // While Add constraints while drawing is off (mitcad#4465), a clicked
    // corner or centre on an existing sketch point is that point, so the
    // rectangle joins what it was drawn on. A rounded rectangle's corners
    // are not on its outline (Sketch Fillet keeps them as points held on
    // its lines): they stay positions.
    bool sharedClick[2] = {false, false};
    const auto input = [&](int i) {
      return m_rounded ? QJsonValue(xy(click(i))) : shapePoint(op, click(i), {snapOf(i)}, &sharedClick[i]);
    };
    if (m_mode == QStringLiteral("center")) {
      cmd.insert(QStringLiteral("center"), input(0));
      cmd.insert(QStringLiteral("corner"), input(1));
    } else {
      cmd.insert(QStringLiteral("a"), input(0));
      cmd.insert(QStringLiteral("b"), input(1));
      if (m_mode == QStringLiteral("three_point")) {
        cmd.insert(QStringLiteral("c"), xy(click(2)));
      }
    }
    cmd.insert(QStringLiteral("construction"), m_c.construction());
    if (m_rounded) {
      if (m_c.typed(QStringLiteral("radius"))) {
        cmd.insert(QStringLiteral("radius"), m_c.fieldExpression(QStringLiteral("radius")));
      } else {
        cmd.insert(QStringLiteral("radius"), m_radius);
      }
    }
    QJsonObject result;
    if (!op.run(cmd, &result)) {
      refuse(m_c, op, name());
      return;
    }
    // A rounded rectangle's lines, then its arcs.
    const QStringList curves = made(result);
    const QStringList lines = m_rounded ? curves.mid(0, 4) : curves;
    const SketchModel& model = op.model();
    // A rounded rectangle's corners (kept as points on its lines), counter-
    // clockwise from the first.
    QStringList cornerPoints;
    if (m_rounded) {
      for (const V2& p : cornersFor(click(1))) {
        cornerPoints << pointNear(model, result, p);
      }
    }
    // Each clicked corner (or centre) is constrained where it snapped.
    std::vector<std::pair<QString, Snap>> constrained;
    for (int i = 0; i <= last; ++i) {
      const Snap& s = snapOf(i);
      if (!s.onGeometry() || (m_mode == QStringLiteral("three_point") && i == 2) || (i < 2 && sharedClick[i])) {
        continue;
      }
      constrained.emplace_back(pointNear(model, result, s.at), s);
    }
    // Width and height on the first two sides (from the first corner).
    QString widthLine;
    QString heightLine;
    if (lines.size() == 4) {
      if (m_mode == QStringLiteral("three_point")) {
        for (const QString& id : lines) {
          const CurveData* c = model.curve(id);
          if (c == nullptr) {
            continue;
          }
          const bool first = (dist(c->curve.a, click(0)) < 1e-6 && dist(c->curve.b, click(1)) < 1e-6) ||
                             (dist(c->curve.b, click(0)) < 1e-6 && dist(c->curve.a, click(1)) < 1e-6);
          const bool fromB = !first && (dist(c->curve.a, click(1)) < 1e-6 || dist(c->curve.b, click(1)) < 1e-6);
          if (first) {
            widthLine = id;
          } else if (fromB) {
            heightLine = id;
          }
        }
      } else {
        widthLine = lines[0];
        heightLine = lines[1];
      }
    }
    QJsonObject widthDimension;
    QJsonObject heightDimension;
    const auto lengthOf = [](const QString& line) {
      return QJsonObject{{QStringLiteral("type"), QStringLiteral("length")}, {QStringLiteral("line"), line}};
    };
    if (!widthLine.isEmpty()) {
      widthDimension = lengthOf(widthLine);
    }
    if (!heightLine.isEmpty()) {
      heightDimension = lengthOf(heightLine);
    }
    if (cornerPoints.size() == 4) {
      // The lines end at the arcs: the sizes are between the corners.
      const auto distance = [&cornerPoints](int a, int b) {
        return QJsonObject{{QStringLiteral("type"), QStringLiteral("distance")},
                           {QStringLiteral("a"), cornerPoints[a]},
                           {QStringLiteral("b"), cornerPoints[b]}};
      };
      widthDimension = distance(0, 1);
      heightDimension = distance(1, 2);
    }
    for (const auto& [point, s] : constrained) {
      op.constrain(point, s);
    }
    const QString widthField =
        m_mode == QStringLiteral("three_point") ? QStringLiteral("length") : QStringLiteral("width");
    if (m_c.typed(widthField) && !widthDimension.isEmpty()) {
      op.addDimension(widthDimension, m_c.fieldExpression(widthField));
    }
    if (m_c.typed(QStringLiteral("height")) && !heightDimension.isEmpty()) {
      op.addDimension(heightDimension, m_c.fieldExpression(QStringLiteral("height")));
    }
    // Sides that touch a circle or arc where a corner lies on it
    // (mitcad#1024).
    for (const QString& side : lines) {
      op.addTangents(side);
    }
    op.commit();
    if (m_rounded) {
      // The next rounded rectangle starts with this radius.
      m_radius = radius();
      const auto cornerAt = [this, &cornerPoints](int i) {
        return m_c.model().pointAt(cornerPoints.value(i)).value_or(V2{});
      };
      qDebug().noquote() << QStringLiteral("Added rounded rectangle %1 x %2 mm, corner radius %3 mm at (%4, %5) [%6]")
                                .arg(dist(cornerAt(0), cornerAt(1)))
                                .arg(dist(cornerAt(1), cornerAt(2)))
                                .arg(m_radius)
                                .arg(cornerAt(0).x)
                                .arg(cornerAt(0).y)
                                .arg(curves.join(QStringLiteral(", ")));
      return;
    }
    // The size from the made lines.
    double width = 0.0;
    double height = 0.0;
    V2 corner;
    if (lines.size() == 4) {
      const CurveData* first = m_c.model().curve(lines[0]);
      const CurveData* second = m_c.model().curve(lines[1]);
      if (first != nullptr && second != nullptr) {
        width = dist(first->curve.a, first->curve.b);
        height = dist(second->curve.a, second->curve.b);
        corner = first->curve.a;
      }
    }
    qDebug().noquote() << QStringLiteral("Added rectangle %1 x %2 mm at (%3, %4) [%5]")
                              .arg(width)
                              .arg(height)
                              .arg(corner.x)
                              .arg(corner.y)
                              .arg(lines.join(QStringLiteral(", ")));
  }

private:
  QString m_mode;
  bool m_rounded = false;
  // The corner radius while none is typed: the last one used, at first
  // that of a new Sketch Fillet.
  double m_radius = 2.0;
};

// ---------------------------------------------------------------------------
// Circle

class CircleTool : public StepTool {
public:
  CircleTool(SketchController& c, const QString& mode) : StepTool(c), m_mode(mode) {}

  bool usesConstruction() const override { return true; } // mitcad#3652

  QString name() const override {
    if (m_mode == QStringLiteral("two_point")) {
      return QObject::tr("2-Point Circle");
    }
    if (m_mode == QStringLiteral("three_point")) {
      return QObject::tr("3-Point Circle");
    }
    if (m_mode == QStringLiteral("two_tangent")) {
      return QObject::tr("2-Tangent Circle");
    }
    if (m_mode == QStringLiteral("three_tangent")) {
      return QObject::tr("3-Tangent Circle");
    }
    return QObject::tr("Center Diameter Circle");
  }

  bool snaps() const override { return !tangent() || m_lines.size() >= 2; }
  QStringList infersSnaps() const override { return {QStringLiteral("tangent")}; } // mitcad#8194
  // Tangent circles are placed by their lines: no auto constraints.
  AutoKind autoKind() const override { return tangent() ? AutoKind::None : AutoKind::Circular; }

  void move(const Snap& snap) override {
    if (tangent() && pickingLines()) {
      m_snap = snap;
      const QString line = lineAt(snap);
      m_c.setHover(line);
      return;
    }
    StepTool::move(snap);
  }

  void press(const Snap& snap) override {
    if (tangent() && pickingLines()) {
      const QString line = lineAt(snap);
      if (line.isEmpty() || m_lines.contains(line)) {
        return;
      }
      m_lines << line;
      m_c.setPicked(m_lines);
      m_c.setHover(QString());
      if (m_mode == QStringLiteral("three_tangent") && m_lines.size() == 3) {
        commitTangent3();
        return;
      }
      m_c.hint(prompt(0));
      if (!pickingLines()) {
        m_c.setFields({{QStringLiteral("diameter"), QObject::tr("Diameter"), FieldSpec::Kind::Length, 0.0, true}});
      }
      return;
    }
    StepTool::press(snap);
  }

  bool cancel() override {
    if (tangent() && !m_lines.isEmpty()) {
      m_lines.removeLast();
      m_c.setPicked(m_lines);
      m_c.clearFields();
      m_c.hint(prompt(0));
      return true;
    }
    m_contact.reset();
    logContact(m_contact, m_loggedContact);
    return StepTool::cancel();
  }

  void paint(ToolPreview& preview) const override {
    if (tangent()) {
      if (!pickingLines()) {
        if (const auto c = tangentCircle(m_snap.at)) {
          preview.curve(Curve2::circle(c->first, c->second), step());
          fieldRadius(preview, m_c, QStringLiteral("diameter"), c->first, c->second,
                       m_snap.at - c->first, true);
        }
      }
      return;
    }
    const auto plan = m_c.autoPlan();
    if (clicked() == 0) {
      previewReference(preview, m_c, plan);
      return;
    }
    const auto c = placedCircle(cursor(), plan);
    if (c && c->radius > 0.0) {
      if (plan) {
        previewAuto(preview, m_c, *plan, c->center, c->center);
      }
      preview.curve(Curve2::circle(c->center, c->radius), step());
      fieldRadius(preview, m_c, QStringLiteral("diameter"), c->center, c->radius,
                   cursor() - c->center, true);
    } else {
      preview.line(click(clicked() - 1), cursor(), Style::Guide);
    }
    if (m_mode == QStringLiteral("center")) {
      preview.line(c ? c->center : click(0), cursor(), Style::Guide);
    }
    if (m_contact) {
      previewContact(preview, m_c, m_contact->contact, true);
    }
  }

protected:
  bool tangent() const {
    return m_mode == QStringLiteral("two_tangent") || m_mode == QStringLiteral("three_tangent");
  }
  bool pickingLines() const {
    return m_lines.size() < (m_mode == QStringLiteral("three_tangent") ? 3 : 2);
  }

  QString lineAt(const Snap& snap) const {
    const QString id = m_c.entityAt(snap.screen, PickCurves);
    const CurveData* c = m_c.model().curve(id);
    return c != nullptr && c->isLine() ? id : QString();
  }

  int clicks() const override {
    if (m_mode == QStringLiteral("three_point")) {
      return 3;
    }
    return tangent() ? 1 : 2;
  }

  QString prompt(int clicked) const override {
    if (tangent()) {
      return pickingLines() ? QObject::tr("%1: pick line %2.").arg(name()).arg(m_lines.size() + 1)
                            : QObject::tr("%1: click near where the circle goes, or type its diameter.").arg(name());
    }
    if (m_mode == QStringLiteral("center")) {
      return clicked == 0 ? QObject::tr("Circle: click the center.")
                          : QObject::tr("Circle: click a point on the circle, or type the diameter.");
    }
    if (m_mode == QStringLiteral("two_point")) {
      return clicked == 0 ? QObject::tr("2-Point Circle: click one end of a diameter.")
                          : QObject::tr("2-Point Circle: click the other end, or type the diameter.");
    }
    return QObject::tr("3-Point Circle: click point %1.").arg(clicked + 1);
  }

  QVector<FieldSpec> fields(int clicked) const override {
    if (m_mode == QStringLiteral("three_point") || clicked == 0) {
      return {};
    }
    return {{QStringLiteral("diameter"), QObject::tr("Diameter"), FieldSpec::Kind::Length, 0.0, true}};
  }

  V2 cursor() const override {
    if (m_contact && m_contact->through) {
      return *m_contact->through;
    }
    V2 p = m_snap.at;
    if (clicked() == 1 && m_mode != QStringLiteral("three_point")) {
      if (const auto d = m_c.fieldValue(QStringLiteral("diameter"))) {
        const double r = m_mode == QStringLiteral("center") ? *d / 2.0 : *d;
        p = click(0) + unit(p - click(0)) * r;
      }
    }
    return p;
  }

  void live() override {
    updateContact();
    if (clicked() == 1 && m_mode != QStringLiteral("three_point")) {
      const double d = dist(click(0), cursor());
      m_c.setLive(QStringLiteral("diameter"), m_mode == QStringLiteral("center") ? 2.0 * d : d);
    }
    if (tangent() && !pickingLines()) {
      if (const auto c = tangentCircle(m_snap.at)) {
        m_c.setLive(QStringLiteral("diameter"), 2.0 * c->second);
      }
    }
  }

  // The circle or arc this one comes to touch (mitcad#8098). A typed
  // diameter and the palette's Auto constraints go first.
  void updateContact() {
    m_contact.reset();
    const bool three = m_mode == QStringLiteral("three_point");
    if (!tangent() && clicked() == (three ? 2 : 1) && infersContact(m_c) && !m_c.autoPlan() &&
        !m_c.fieldValue(QStringLiteral("diameter"))) {
      const V2 p = m_snap.at;
      if (const auto drawn = circleFor(p)) {
        ContactSearch search = contactSearch(m_c, m_snap, false);
        search.drawn = *drawn;
        search.a = click(0);
        if (three) {
          search.family = ContactFamily::Chord;
          search.b = click(1);
        } else if (m_mode == QStringLiteral("two_point")) {
          search.family = ContactFamily::Ray;
          search.b = p - click(0);
          search.turns = true;
        }
        if (const auto contact = tangentContact(search)) {
          const V2 center = contact->made.center;
          const V2 through = m_mode == QStringLiteral("two_point")
                                 ? center * 2.0 - click(0)
                                 : center + unit(p - center) * contact->made.radius;
          m_contact = ToolContact{*contact, through};
        }
      }
    }
    logContact(m_contact, m_loggedContact);
  }

  std::optional<Curve2> circleFor(const V2& p) const {
    if (m_mode == QStringLiteral("center")) {
      return dist(click(0), p) > 0.0 ? std::optional<Curve2>(Curve2::circle(click(0), dist(click(0), p)))
                                     : std::nullopt;
    }
    if (m_mode == QStringLiteral("two_point")) {
      return dist(click(0), p) > 0.0
                 ? std::optional<Curve2>(Curve2::circle((click(0) + p) / 2.0, dist(click(0), p) / 2.0))
                 : std::nullopt;
    }
    if (clicked() < 2) {
      return std::nullopt;
    }
    const auto center = circumcenter(click(0), click(1), p);
    return center ? std::optional<Curve2>(Curve2::circle(*center, dist(*center, p))) : std::nullopt;
  }

  // The circle of the clicks and `p`, moved and sized for the auto
  // constraints (mitcad#189): a centre circle keeps going through `p`.
  std::optional<AutoCircle> placedCircle(const V2& p, const std::optional<AutoPlan>& plan) const {
    const auto c = circleFor(p);
    if (!c) {
      return std::nullopt;
    }
    const AutoCircle drawn{c->center, c->radius};
    if (!plan) {
      return drawn;
    }
    const std::optional<V2> rim = m_mode == QStringLiteral("center") ? std::optional<V2>(p) : std::nullopt;
    return autoCircle(drawn, plan->reference, plan->types, m_c.typed(QStringLiteral("diameter")), rim);
  }

  // The circle tangent to the two lines whose centre is nearest the cursor.
  std::optional<std::pair<V2, double>> tangentCircle(const V2& p) const {
    if (m_lines.size() < 2) {
      return std::nullopt;
    }
    const CurveData* a = m_c.model().curve(m_lines[0]);
    const CurveData* b = m_c.model().curve(m_lines[1]);
    if (a == nullptr || b == nullptr) {
      return std::nullopt;
    }
    const V2 da = unit(a->curve.b - a->curve.a);
    const V2 db = unit(b->curve.b - b->curve.a);
    const double c = cross(da, db);
    const auto signedDistance = [](const Curve2& line, const V2& dir, const V2& q) {
      return cross(dir, q - line.a);
    };
    if (std::abs(c) < 1e-9) {
      // Parallel: the radius is half their distance, the centre midway.
      const double half = signedDistance(b->curve, db, a->curve.a) / 2.0;
      const V2 foot = a->curve.a + da * dot(p - a->curve.a, da);
      return std::make_pair(foot - perp(db) * half, std::abs(half));
    }
    if (const auto given = m_c.fieldValue(QStringLiteral("diameter"))) {
      // The centre on the bisector of the cursor's quadrant at that radius.
      const double r = *given / 2.0;
      const double sa = signedDistance(a->curve, da, p) >= 0 ? 1.0 : -1.0;
      const double sb = signedDistance(b->curve, db, p) >= 0 ? 1.0 : -1.0;
      // Solve cross(da, x - a0) = sa r, cross(db, x - b0) = sb r.
      const double ra = sa * r + cross(da, -a->curve.a) * -1.0;
      const double rb = sb * r + cross(db, -b->curve.a) * -1.0;
      // cross(d, x) = d.x * x.y - d.y * x.x
      const double det = da.x * (-db.y) - (-da.y) * db.x;
      if (std::abs(det) < 1e-12) {
        return std::nullopt;
      }
      // [ -da.y  da.x ] [x]   [ra]
      // [ -db.y  db.x ] [y] = [rb]
      const double x = (ra * db.x - da.x * rb) / (-da.y * db.x + db.y * da.x);
      const double y = (-da.y * rb + db.y * ra) / (-da.y * db.x + db.y * da.x);
      return std::make_pair(V2{x, y}, r);
    }
    const double t = cross(b->curve.a - a->curve.a, db) / c;
    const V2 corner = a->curve.a + da * t;
    // The bisector of the quadrant the cursor is in.
    const V2 ua = dot(p - corner, da) >= 0 ? da : -da;
    const V2 ub = dot(p - corner, db) >= 0 ? db : -db;
    const V2 bisector = unit(ua + ub);
    const double along = std::max(dot(p - corner, bisector), 1e-6);
    const V2 center = corner + bisector * along;
    return std::make_pair(center, std::abs(cross(da, center - a->curve.a)));
  }

  void commitTangent3() {
    SketchOp op(m_c);
    QJsonObject cmd = op.command(QStringLiteral("sketch.circle"));
    cmd.insert(QStringLiteral("mode"), m_mode);
    cmd.insert(QStringLiteral("lines"), QJsonArray::fromStringList(m_lines));
    cmd.insert(QStringLiteral("construction"), m_c.construction());
    QJsonObject result;
    if (!op.run(cmd, &result)) {
      refuse(m_c, op, name());
    } else {
      op.commit();
      logCircle(made(result).value(0));
    }
    m_lines.clear();
    m_c.setPicked({});
    m_c.clearFields();
    m_c.hint(prompt(0));
  }

  void commit() override {
    const std::optional<ToolContact> contact = std::exchange(m_contact, std::nullopt);
    m_loggedContact.clear();
    // Where the auto constraints put the circle, when they move or size
    // it: made there, so that it already satisfies them.
    std::optional<AutoCircle> placed;
    bool freeCenter = false;
    if (const auto plan = tangent() ? std::optional<AutoPlan>() : m_c.autoPlan()) {
      const V2 p = click(clicked() - 1);
      const auto drawn = circleFor(p);
      const auto circle = placedCircle(p, plan);
      if (drawn && circle && circle->radius > 1e-9) {
        // A centre moved off its snap, or one concentric to the
        // reference's: a point of its own.
        freeCenter = dist(circle->center, drawn->center) > 1e-9 || plan->has(QStringLiteral("concentric"));
        if (freeCenter || std::abs(circle->radius - drawn->radius) > 1e-9) {
          placed = circle;
        }
      }
    }
    SketchOp op(m_c);
    QJsonObject cmd = op.command(QStringLiteral("sketch.circle"));
    cmd.insert(QStringLiteral("mode"), m_mode);
    cmd.insert(QStringLiteral("construction"), m_c.construction());
    if (tangent()) {
      const auto c = tangentCircle(click(0));
      if (!c) {
        op.rollback();
        return;
      }
      cmd.insert(QStringLiteral("lines"), QJsonArray::fromStringList(m_lines));
      cmd.insert(QStringLiteral("radius"), c->second);
      cmd.insert(QStringLiteral("near"), xy(c->first));
    } else if (placed) {
      cmd.insert(QStringLiteral("mode"), QStringLiteral("center"));
      cmd.insert(QStringLiteral("center"), freeCenter || m_mode != QStringLiteral("center")
                                               ? QJsonValue(xy(placed->center))
                                               : op.pointInput(snapOf(0)));
      cmd.insert(QStringLiteral("radius"), placed->radius);
    } else if (m_mode == QStringLiteral("center")) {
      cmd.insert(QStringLiteral("center"), op.pointInput(snapOf(0)));
      cmd.insert(QStringLiteral("radius"), dist(click(0), click(1)));
    } else {
      cmd.insert(QStringLiteral("a"), xy(click(0)));
      cmd.insert(QStringLiteral("b"), xy(click(1)));
      if (m_mode == QStringLiteral("three_point")) {
        cmd.insert(QStringLiteral("c"), xy(click(2)));
      }
    }
    QJsonObject result;
    if (!op.run(cmd, &result)) {
      refuse(m_c, op, name());
      m_lines.clear();
      m_c.setPicked({});
      return;
    }
    const QString circle = made(result).value(0);
    QString center;
    if (const CurveData* c = op.model().curve(circle)) {
      center = c->center;
    }
    if (m_mode == QStringLiteral("center") && !freeCenter && !shares(snapOf(0))) {
      op.constrain(center, snapOf(0));
    }
    // Clicks on the circle that snapped to points keep it through them
    // (when the auto constraints left it there); through a body corner, its
    // projection (mitcad#1967). Not while Add constraints while drawing is
    // off (mitcad#4341).
    const int first = m_mode == QStringLiteral("center") ? 1 : 0;
    if (!tangent()) {
      for (int i = first; i < clicked(); ++i) {
        const Snap& s = snapOf(i);
        const bool on = !placed || std::abs(dist(s.at, placed->center) - placed->radius) <= 1e-6;
        if (!on) {
          continue;
        }
        if (!op.addsDrawingConstraints()) {
          if (s.atPoint() || s.kind == Snap::Kind::Origin || s.kind == Snap::Kind::BodyVertex) {
            SketchOp::logDrawingConstraintSkipped(circle, s.describe());
          }
          continue;
        }
        QString point;
        if (s.atPoint() || s.kind == Snap::Kind::Origin) {
          point = pointAtSnap(op, s);
        } else if (s.kind == Snap::Kind::BodyVertex) {
          point = op.projectBody(s.bodyItem).point;
        }
        if (!point.isEmpty()) {
          op.addConstraint({{QStringLiteral("type"), QStringLiteral("coincident")},
                            {QStringLiteral("point"), point},
                            {QStringLiteral("entity"), circle}});
        }
      }
    }
    if (m_c.typed(QStringLiteral("diameter"))) {
      op.addDimension({{QStringLiteral("type"), QStringLiteral("diameter")}, {QStringLiteral("curve"), circle}},
                      m_c.fieldExpression(QStringLiteral("diameter")));
    }
    if (!m_c.applyAutoConstraints(op, circle, QObject::tr("circle"))) {
      takenBack(m_c, op, name());
      m_lines.clear();
      m_c.setPicked({});
      return;
    }
    if (contact) {
      holdContact(op, circle, contact->contact);
    }
    op.commit();
    m_c.recordAutoEntity(circle);
    logCircle(circle);
    m_lines.clear();
    m_c.setPicked({});
  }

  void logCircle(const QString& id) const {
    if (const CurveData* c = m_c.model().curve(id)) {
      qDebug().noquote() << QStringLiteral("Added circle, diameter %1 mm at (%2, %3) [%4]")
                                .arg(2.0 * c->curve.radius)
                                .arg(c->curve.center.x)
                                .arg(c->curve.center.y)
                                .arg(id);
    }
  }

private:
  QString m_mode;
  QStringList m_lines;
  std::optional<ToolContact> m_contact;
  QString m_loggedContact;
};

// ---------------------------------------------------------------------------
// Arc

class ArcTool : public StepTool {
public:
  ArcTool(SketchController& c, const QString& mode) : StepTool(c), m_mode(mode) {}

  bool usesConstruction() const override { return true; } // mitcad#3652

  QString name() const override {
    if (m_mode == QStringLiteral("center")) {
      return QObject::tr("Center Point Arc");
    }
    return m_mode == QStringLiteral("tangent") ? QObject::tr("Tangent Arc") : QObject::tr("3-Point Arc");
  }
  QStringList infersSnaps() const override { return {QStringLiteral("tangent")}; } // mitcad#8194
  bool picksCurve() const override { return m_mode == QStringLiteral("tangent") && clicked() == 0; }
  // A tangent arc is placed by the curve it leaves: no auto constraints.
  AutoKind autoKind() const override {
    return m_mode == QStringLiteral("tangent") ? AutoKind::None : AutoKind::Circular;
  }

  void move(const Snap& snap) override {
    // The sweep of a centre point arc follows the cursor around.
    if (m_mode == QStringLiteral("center") && clicked() == 2) {
      const V2 c = click(0);
      const double before = angleOf(m_snap.at - c);
      const double now = angleOf(snap.at - c);
      m_sweep += std::remainder(now - before, kTwoPi);
    }
    StepTool::move(snap);
  }

  void press(const Snap& snap) override {
    if (m_mode == QStringLiteral("tangent") && clicked() == 0) {
      // At the end of a curve, or partway along a line, an arc, a circle
      // or an ellipse (mitcad#6025), also at a point there (mitcad#6119)
      // or at the origin (mitcad#6135).
      const bool atEnd =
          snap.atPoint() && leavingDirection(m_c.model(), snap.point, nullptr, std::nullopt, m_c.construction());
      if (!atEnd && !curveStart(m_c.model(), snap, m_c.construction())) {
        m_c.hint(QObject::tr("Tangent Arc: click along a line, an arc, a circle or an ellipse, or at the end "
                             "of a curve."));
        return;
      }
    }
    if (m_mode == QStringLiteral("center") && clicked() == 1) {
      m_sweep = 0.0;
    }
    // A centre point arc's radius is typed in the second step; its field
    // is gone at the last click, so what was typed is kept for its
    // dimension (mitcad#3320), as a slot keeps its length.
    if (m_mode == QStringLiteral("center")) {
      if (clicked() == 0) {
        m_radius.clear();
      } else if (clicked() == 1) {
        m_radius = m_c.typed(QStringLiteral("radius")) ? m_c.fieldExpression(QStringLiteral("radius")) : QString();
      }
    }
    StepTool::press(snap);
  }

  bool cancel() override {
    m_contact.reset();
    logContact(m_contact, m_loggedContact);
    return StepTool::cancel();
  }

  void paint(ToolPreview& preview) const override {
    const auto plan = m_c.autoPlan();
    if (clicked() == 0) {
      previewReference(preview, m_c, plan);
      return;
    }
    if (const auto arc = placedArc(cursor(), plan)) {
      if (plan) {
        previewAuto(preview, m_c, *plan, arc->center, arc->center);
      }
      preview.curve(*arc, step());
      if (m_mode == QStringLiteral("center") && clicked() == 2 &&
          std::abs(m_c.fieldValue(QStringLiteral("angle")).value_or(m_sweep)) > 1e-9) {
        const double angle = m_c.fieldValue(QStringLiteral("angle")).value_or(std::abs(m_sweep));
        const double start = angleOf(click(1) - arc->center);
        fieldSweep(preview, m_c, Curve2::arc(arc->center, arc->radius, start, angleOf(cursor() - arc->center)),
                    m_sweep >= 0 ? angle : -angle);
      }
    } else {
      preview.line(click(clicked() - 1), cursor(), Style::Guide);
    }
    if (m_mode == QStringLiteral("center")) {
      preview.line(click(0), click(clicked() == 1 ? 0 : 1), Style::Guide);
      preview.line(click(0), cursor(), Style::Guide);
      if (clicked() == 1) {
        fieldRadius(preview, m_c, QStringLiteral("radius"), click(0), dist(click(0), cursor()),
                     cursor() - click(0));
      }
    }
    if (m_contact) {
      // At a centre point arc's second click the arc itself is still open:
      // the symbol only where its start is the contact.
      const bool sized = m_mode == QStringLiteral("center") && clicked() == 1;
      previewContact(preview, m_c, m_contact->contact, !sized || dist(cursor(), m_contact->contact.at) <= 1e-9);
    }
  }

protected:
  int clicks() const override { return m_mode == QStringLiteral("tangent") ? 2 : 3; }

  QString prompt(int clicked) const override {
    if (m_mode == QStringLiteral("center")) {
      return clicked == 0   ? QObject::tr("Center Point Arc: click the center.")
             : clicked == 1 ? QObject::tr("Center Point Arc: click the start, or type the radius.")
                            : QObject::tr("Center Point Arc: click the end, or type the angle.");
    }
    if (m_mode == QStringLiteral("tangent")) {
      return clicked == 0 ? QObject::tr("Tangent Arc: click a line, an arc or a circle.")
                          : QObject::tr("Tangent Arc: click the end point.");
    }
    return clicked == 0   ? QObject::tr("3-Point Arc: click the start point.")
           : clicked == 1 ? QObject::tr("3-Point Arc: click the end point.")
                          : QObject::tr("3-Point Arc: click a point on the arc.");
  }

  QVector<FieldSpec> fields(int clicked) const override {
    if (m_mode == QStringLiteral("center")) {
      if (clicked == 1) {
        return {{QStringLiteral("radius"), QObject::tr("Radius"), FieldSpec::Kind::Length}};
      }
      return {{QStringLiteral("angle"), QObject::tr("Angle"), FieldSpec::Kind::Angle}};
    }
    return {};
  }

  V2 cursor() const override {
    if (m_contact && m_contact->through) {
      return *m_contact->through;
    }
    V2 p = m_snap.at;
    if (m_mode == QStringLiteral("center")) {
      if (clicked() == 1) {
        if (const auto r = m_c.fieldValue(QStringLiteral("radius"))) {
          p = click(0) + unit(p - click(0)) * *r;
        }
      } else if (clicked() == 2) {
        if (const auto a = m_c.fieldValue(QStringLiteral("angle"))) {
          const double start = angleOf(click(1) - click(0));
          p = click(0) + polar(start + (m_sweep >= 0 ? *a : -*a), dist(click(0), click(1)));
        }
      }
    }
    return p;
  }

  void live() override {
    updateContact();
    if (m_mode != QStringLiteral("center")) {
      return;
    }
    if (clicked() == 1) {
      m_c.setLive(QStringLiteral("radius"), dist(click(0), cursor()));
    } else if (clicked() == 2) {
      m_c.setLive(QStringLiteral("angle"), std::abs(m_sweep));
    }
  }

  // An end at the contact is held on the curve touched there.
  Snap placedAt(const Snap& snap) const override {
    const V2 p = cursor();
    if (!m_contact || !m_contact->through || dist(m_contact->contact.at, p) > 1e-9 ||
        (snap.onGeometry() && dist(snap.at, p) <= 1e-9)) {
      return StepTool::placedAt(snap);
    }
    Snap held;
    held.kind = Snap::Kind::OnCurve;
    held.curve = m_contact->contact.curve;
    held.at = p;
    held.screen = snap.screen;
    return held;
  }

  // The circle or arc this arc comes to touch (mitcad#8098). A typed
  // radius and the palette's Auto constraints go first. A centre point
  // arc's radius comes to touch at its second click, and the relation is
  // made when the arc then runs through that place.
  void updateContact() {
    m_contact.reset();
    if (clicked() > 0 && infersContact(m_c) && !m_c.autoPlan() && !radiusTyped()) {
      if (m_mode == QStringLiteral("center")) {
        clicked() == 1 ? sizeToContact() : passContact();
      } else if (m_mode == QStringLiteral("tangent")) {
        endAtContact();
      } else if (clicked() == 2) {
        bendToContact();
      }
    }
    logContact(m_contact, m_loggedContact);
  }

  bool nearPointer(const V2& place) const { return dist(place, m_snap.at) <= kContactPixels * m_c.pixel(); }

  // A centre point arc's start: at the contact when the pointer is there,
  // else at the radius that touches. A start picked on the curve touched
  // stays on it.
  void sizeToContact() {
    m_sizedTo.clear();
    const V2 p = m_snap.at;
    if (dist(click(0), p) <= 0.0) {
      return;
    }
    ContactSearch search = contactSearch(m_c, m_snap, true);
    search.a = click(0);
    search.drawn = Curve2::circle(click(0), dist(click(0), p));
    const auto contact = tangentContact(search);
    if (!contact) {
      return;
    }
    const bool there = nearPointer(contact->at);
    if (!there && contact->curve == search.picked) {
      return;
    }
    m_sizedTo = contact->curve;
    m_contact = ToolContact{*contact, there ? contact->at : click(0) + unit(p - click(0)) * contact->made.radius};
  }

  // The curve a centre point arc touches as it runs now.
  void passContact() {
    const auto arc = std::abs(m_sweep) > 1e-9 ? arcFor(cursor()) : std::nullopt;
    if (!arc) {
      return;
    }
    const std::vector<CurveContact> contacts = curveContacts(m_c.model(), *arc);
    for (const CurveContact& contact : contacts) {
      if (contacts.size() == 1 || contact.curve == m_sizedTo) {
        m_contact = ToolContact{contact, std::nullopt};
      }
    }
  }

  // A 3-point arc through its two ends.
  void bendToContact() {
    const V2 p = m_snap.at;
    const auto drawn = arcFor(p);
    if (!drawn) {
      return;
    }
    ContactSearch search = contactSearch(m_c, m_snap, false);
    search.family = ContactFamily::Chord;
    search.a = click(0);
    search.b = click(1);
    search.drawn = *drawn;
    search.shape = [this, p](const V2& center, double radius, const V2&) {
      return arcFor(center + unit(p - center) * radius);
    };
    if (const auto contact = tangentContact(search)) {
      const V2 center = contact->made.center;
      m_contact = ToolContact{*contact, center + unit(p - center) * contact->made.radius};
    }
  }

  // A tangent arc's end, the arc still leaving its curve along it: at the
  // contact when the pointer is there, else where the pointer is round the
  // arc that touches. An end picked on the curve touched stays on it.
  void endAtContact() {
    const V2 p = m_snap.at;
    const auto drawn = arcFor(p);
    if (!drawn) {
      return;
    }
    V2 from = click(0);
    QString source;
    if (const auto start = curveStart(m_c.model(), snapOf(0), m_c.construction(), p)) {
      from = start->at;
      source = start->curve;
    } else {
      leavingDirection(m_c.model(), snapOf(0).point, &source, p, m_c.construction());
    }
    ContactSearch search = contactSearch(m_c, m_snap, true);
    search.family = ContactFamily::Ray;
    search.a = from;
    search.b = drawn->center - from;
    search.drawn = *drawn;
    search.skip.insert(source);
    const auto endOf = [this, p](const V2& center, double radius, const V2& at) {
      return nearPointer(at) ? at : center + unit(p - center) * radius;
    };
    search.shape = [this, endOf](const V2& center, double radius, const V2& at) {
      return arcFor(endOf(center, radius, at));
    };
    const auto contact = tangentContact(search);
    if (contact && (nearPointer(contact->at) || contact->curve != search.picked)) {
      m_contact = ToolContact{*contact, endOf(contact->made.center, contact->made.radius, contact->at)};
    }
  }

  std::optional<Curve2> arcFor(const V2& p) const {
    if (m_mode == QStringLiteral("tangent")) {
      // Partway along a curve (mitcad#6025): along it toward `p`, the
      // sense, and at a point the curve (mitcad#6119), chosen again as the
      // cursor moves.
      if (const auto start = curveStart(m_c.model(), snapOf(0), m_c.construction(), p)) {
        return tangentArc(start->at, alongCurveLeaving(start->tangent, start->at, p), p);
      }
      // Of the curves that end at the start, the one leaving nearest the
      // way to `p` (mitcad#6010), chosen again as the cursor moves.
      const auto dir = leavingDirection(m_c.model(), snapOf(0).point, nullptr, p, m_c.construction());
      return dir ? tangentArc(click(0), *dir, p) : std::nullopt;
    }
    if (m_mode == QStringLiteral("center")) {
      if (clicked() < 2) {
        return std::nullopt;
      }
      const V2 c = click(0);
      const double r = dist(c, click(1));
      const double start = angleOf(click(1) - c);
      const double end = angleOf(p - c);
      return m_sweep >= 0 ? Curve2::arc(c, r, start, end) : Curve2::arc(c, r, end, start);
    }
    if (clicked() < 2) {
      return std::nullopt;
    }
    return arcThrough(click(0), p, click(1));
  }

  // The arc of the clicks and `p`, moved and sized for the auto
  // constraints (mitcad#189): a centre point arc keeps starting where its
  // start was clicked and sweeps to `p` about its new centre; a 3-point
  // arc keeps its angles.
  std::optional<Curve2> placedArc(const V2& p, const std::optional<AutoPlan>& plan) const {
    const auto arc = arcFor(p);
    if (!arc || !plan) {
      return arc;
    }
    const bool center = m_mode == QStringLiteral("center");
    const AutoCircle circle =
        autoCircle({arc->center, arc->radius}, plan->reference, plan->types, radiusTyped(),
                   center ? std::optional<V2>(click(1)) : std::nullopt);
    if (circle.radius <= 1e-9) {
      return arc;
    }
    if (center) {
      const double start = angleOf(click(1) - circle.center);
      const double end = angleOf(p - circle.center);
      return m_sweep >= 0 ? Curve2::arc(circle.center, circle.radius, start, end)
                          : Curve2::arc(circle.center, circle.radius, end, start);
    }
    return Curve2::arc(circle.center, circle.radius, arc->start, arc->end);
  }

  void commit() override {
    const std::optional<ToolContact> contact = std::exchange(m_contact, std::nullopt);
    m_loggedContact.clear();
    // Where the auto constraints put the arc, when they move or size it:
    // made there from its centre, so that it already satisfies them.
    std::optional<Curve2> placed;
    bool freeCenter = false;
    if (const auto plan = m_c.autoPlan()) {
      const V2 p = click(clicked() - 1);
      const auto drawn = arcFor(p);
      const auto arc = placedArc(p, plan);
      if (drawn && arc) {
        freeCenter = dist(arc->center, drawn->center) > 1e-9 || plan->has(QStringLiteral("concentric"));
        if (freeCenter || std::abs(arc->radius - drawn->radius) > 1e-9) {
          placed = arc;
        }
      }
    }
    SketchOp op(m_c);
    QJsonObject cmd = op.command(QStringLiteral("sketch.arc"));
    cmd.insert(QStringLiteral("mode"), m_mode);
    cmd.insert(QStringLiteral("construction"), m_c.construction());
    if (placed) {
      cmd.insert(QStringLiteral("mode"), QStringLiteral("center"));
      cmd.insert(QStringLiteral("center"), freeCenter || m_mode != QStringLiteral("center")
                                               ? QJsonValue(xy(placed->center))
                                               : op.pointInput(snapOf(0)));
      cmd.insert(QStringLiteral("start"), xy(placed->startPoint()));
      cmd.insert(QStringLiteral("end"), xy(placed->endPoint()));
      cmd.insert(QStringLiteral("clockwise"), false);
    } else if (m_mode == QStringLiteral("three_point")) {
      cmd.insert(QStringLiteral("start"), op.pointInput(snapOf(0)));
      cmd.insert(QStringLiteral("end"), op.pointInput(snapOf(1)));
      cmd.insert(QStringLiteral("through"), xy(click(2)));
    } else if (m_mode == QStringLiteral("center")) {
      cmd.insert(QStringLiteral("center"), op.pointInput(snapOf(0)));
      cmd.insert(QStringLiteral("start"), op.pointInput(snapOf(1)));
      cmd.insert(QStringLiteral("end"), xy(click(2)));
      cmd.insert(QStringLiteral("clockwise"), m_sweep < 0);
    } else if (const auto start = curveStart(m_c.model(), snapOf(0), m_c.construction(), click(1))) {
      // Partway along the curve (mitcad#6025): the model makes the start
      // there, or takes the point clicked (mitcad#6119) or the origin's,
      // made in this step (mitcad#6135), held on the curve, and the arc
      // tangent to it; the curve is not split.
      QJsonValue from = xy(start->at);
      if (!start->point.isEmpty()) {
        from = start->point;
      } else if (snapOf(0).kind == Snap::Kind::Origin) {
        from = op.pointInput(snapOf(0));
      }
      cmd.insert(QStringLiteral("from"), from);
      cmd.insert(QStringLiteral("curve"), start->curve);
      cmd.insert(QStringLiteral("end"), op.pointInput(snapOf(1)));
      qDebug().noquote() << QStringLiteral("Tangent Arc: leaves %1 partway at %2")
                                .arg(start->curve, from.isString() ? from.toString() : text(start->at));
    } else {
      cmd.insert(QStringLiteral("from"), snapOf(0).point);
      // The curve the preview continued (mitcad#6010).
      QString curve;
      if (leavingDirection(m_c.model(), snapOf(0).point, &curve, click(1), m_c.construction())) {
        cmd.insert(QStringLiteral("curve"), curve);
        qDebug().noquote() << QStringLiteral("Tangent Arc: continues %1 at %2").arg(curve, snapOf(0).point);
      }
      cmd.insert(QStringLiteral("end"), op.pointInput(snapOf(1)));
    }
    QJsonObject result;
    if (!op.run(cmd, &result)) {
      refuse(m_c, op, name());
      return;
    }
    const QString arc = made(result).value(0);
    // The points clicked where the cursor snapped onto geometry are held
    // there (mitcad#353); not when the auto constraints placed the arc.
    if (!placed) {
      const bool tangent = m_mode == QStringLiteral("tangent");
      if (!tangent) {
        holdPoint(op, result, click(0), snapOf(0), true);
      }
      holdPoint(op, result, click(1), snapOf(1), true);
      holdLastClick(op, result, arc);
    }
    // The typed Radius and Angle become the arc's dimensions (mitcad#3320,
    // mitcad#3389); a refused one is left out and said (SketchOp::attempt).
    if (!m_radius.isEmpty() && m_mode == QStringLiteral("center")) {
      op.addDimension({{QStringLiteral("type"), QStringLiteral("radius")}, {QStringLiteral("curve"), arc}}, m_radius);
    }
    if (m_mode == QStringLiteral("center") && m_c.typed(QStringLiteral("angle"))) {
      dimensionSweep(op, arc);
    }
    if (!m_c.applyAutoConstraints(op, arc, QObject::tr("arc"))) {
      takenBack(m_c, op, name());
      return;
    }
    if (contact) {
      holdContact(op, arc, contact->contact);
    }
    // Tangent where an end lies on a circle, an arc or a line and the arc
    // runs along it there (mitcad#1024).
    op.addTangents(arc);
    op.commit();
    m_c.recordAutoEntity(arc);
    if (const CurveData* c = m_c.model().curve(arc)) {
      qDebug().noquote() << QStringLiteral("Added arc %1, radius %2 mm at %3")
                                .arg(arc)
                                .arg(c->curve.radius)
                                .arg(text(c->curve.center));
    }
  }

private:
  // The radius typed for the arc: its field while it shows, then what was
  // kept of it.
  bool radiusTyped() const {
    return clicked() >= 2 ? !m_radius.isEmpty() : m_c.typed(QStringLiteral("radius"));
  }

  // A typed Angle as the arc's sweep dimension (mitcad#3389): the angle
  // from its start to its end as the arc runs, below 180 degrees and also
  // at 180 degrees and more, which an angle between two lines does not
  // measure (mitcad#3320 kept those between construction lines from the
  // centre, which sketches drawn then still have). The arc is stored
  // counter-clockwise, so one drawn clockwise has the same sweep.
  void dimensionSweep(SketchOp& op, const QString& arc) {
    const auto angle = m_c.fieldValue(QStringLiteral("angle"));
    if (!angle || op.model().curve(arc) == nullptr) {
      return;
    }
    op.addDimension({{QStringLiteral("type"), QStringLiteral("arc_angle")}, {QStringLiteral("arc"), arc}},
                    m_c.fieldExpression(QStringLiteral("angle")));
    qDebug().noquote() << QStringLiteral("Arc %1: sweep dimension %2 deg").arg(arc).arg(*angle * 180.0 / kPi);
  }

  // The last click held where its snap marker showed (mitcad#1645), as
  // the circle tool holds its clicks: a 3-point arc's middle click on an
  // existing point keeps the arc through that point; a centre point arc's
  // end on a point or a curve, where the end landed there, is held there.
  // That click gives the end's direction only, the end lies at the start's
  // radius: along a curve the click snapped onto, the end is held on the
  // curve wherever it landed on it (mitcad#7597, GitHub
  // mitcad/Mitcad#2050), as on a line from the centre.
  void holdLastClick(SketchOp& op, const QJsonObject& result, const QString& arc) {
    if (clicked() < 3) {
      return;
    }
    const Snap& last = snapOf(2);
    if (m_mode == QStringLiteral("three_point") && (last.atPoint() || last.kind == Snap::Kind::Origin)) {
      // Not while Add constraints while drawing is off (mitcad#4341).
      if (!op.addsDrawingConstraints()) {
        SketchOp::logDrawingConstraintSkipped(arc, last.describe());
        return;
      }
      const QString point = pointAtSnap(op, last);
      if (point.isEmpty() || arc.isEmpty()) {
        return;
      }
      op.addConstraint({{QStringLiteral("type"), QStringLiteral("coincident")},
                        {QStringLiteral("point"), point},
                        {QStringLiteral("entity"), arc}});
      // For UI tests.
      qDebug().noquote() << QStringLiteral("Arc %1 held through %2").arg(arc, last.describe());
    } else if (m_mode == QStringLiteral("center")) {
      // The end as drawn, also of a clockwise arc, which is stored from it.
      const QString end = result.value(QStringLiteral("inputs")).toObject().value(QStringLiteral("end")).toString();
      const SketchModel& model = op.model();
      const auto where = model.pointAt(end);
      const auto held = where ? snapHeldAt(model, last, *where) : std::nullopt;
      if (!held) {
        return;
      }
      op.constrain(end, *held);
      if (op.addsDrawingConstraints()) {
        qDebug().noquote() << QStringLiteral("Arc %1 end %2 dropped on %3").arg(arc, end, held->describe());
      }
    }
  }

  QString m_mode;
  std::optional<ToolContact> m_contact;
  QString m_sizedTo; // the curve a centre point arc's radius touches
  QString m_loggedContact;
  double m_sweep = 0.0; // a centre point arc's sweep so far, signed
  QString m_radius;     // a centre point arc's typed radius, kept past its step (mitcad#3320)
};

// ---------------------------------------------------------------------------
// Polygon

class PolygonTool : public StepTool {
public:
  PolygonTool(SketchController& c, const QString& mode) : StepTool(c), m_mode(mode) {}

  bool usesConstruction() const override { return true; } // mitcad#3652

  QString name() const override {
    if (m_mode == QStringLiteral("inscribed")) {
      return QObject::tr("Inscribed Polygon");
    }
    return m_mode == QStringLiteral("edge") ? QObject::tr("Edge Polygon")
                                            : QObject::tr("Circumscribed Polygon");
  }

  void press(const Snap& snap) override {
    // Edge Polygon's length field is gone when the third click chooses
    // the side, so keep its typed expression for the dimension.
    if (clicked() == 0) {
      m_length.clear();
    } else if (clicked() == 1 && m_mode == QStringLiteral("edge")) {
      m_length = m_c.typed(QStringLiteral("length")) ? m_c.fieldExpression(QStringLiteral("length")) : QString();
    }
    StepTool::press(snap);
  }

  void paint(ToolPreview& preview) const override {
    if (clicked() == 0) {
      return;
    }
    const auto shape = corners(cursor());
    if (clicked() == 1) {
      if (m_mode == QStringLiteral("edge")) {
        fieldLength(preview, m_c, QStringLiteral("length"), click(0), cursor());
      } else {
        fieldRadius(preview, m_c, QStringLiteral("radius"), click(0), dist(click(0), cursor()),
                     cursor() - click(0));
      }
    }
    if (shape.empty()) {
      preview.line(click(0), cursor(), Style::Guide);
      return;
    }
    preview.add({shape.begin(), shape.end()}, Style::Draw, true);
  }

protected:
  int clicks() const override { return m_mode == QStringLiteral("edge") ? 3 : 2; }

  QString prompt(int clicked) const override {
    if (m_mode == QStringLiteral("edge")) {
      return clicked == 0   ? QObject::tr("Edge Polygon: click the start of an edge.")
             : clicked == 1 ? QObject::tr("Edge Polygon: click the end of the edge (Tab: sides).")
                            : QObject::tr("Edge Polygon: click the side the polygon is on.");
    }
    return clicked == 0 ? QObject::tr("%1: click the center.").arg(name())
                        : QObject::tr("%1: click the size, or type the radius (Tab: sides).").arg(name());
  }

  QVector<FieldSpec> fields(int clicked) const override {
    if (clicked == 2) {
      return {{QStringLiteral("sides"), QObject::tr("Sides"), FieldSpec::Kind::Count}};
    }
    if (m_mode == QStringLiteral("edge")) {
      return {{QStringLiteral("length"), QObject::tr("Length"), FieldSpec::Kind::Length},
              {QStringLiteral("sides"), QObject::tr("Sides"), FieldSpec::Kind::Count}};
    }
    return {{QStringLiteral("radius"), QObject::tr("Radius"), FieldSpec::Kind::Length},
            {QStringLiteral("sides"), QObject::tr("Sides"), FieldSpec::Kind::Count}};
  }

  int sides() const {
    if (const auto n = m_c.fieldValue(QStringLiteral("sides"))) {
      m_sides = std::clamp(static_cast<int>(std::lround(*n)), 3, 256);
    }
    return m_sides;
  }

  V2 cursor() const override {
    V2 p = m_snap.at;
    if (clicked() == 1) {
      const char* field = m_mode == QStringLiteral("edge") ? "length" : "radius";
      if (const auto r = m_c.fieldValue(QLatin1String(field))) {
        p = click(0) + unit(p - click(0)) * *r;
      }
    }
    return p;
  }

  void live() override {
    if (clicked() == 1) {
      m_c.setLive(m_mode == QStringLiteral("edge") ? QStringLiteral("length") : QStringLiteral("radius"),
                  dist(click(0), cursor()));
    }
    m_c.setLive(QStringLiteral("sides"), sides());
  }

  // The centre and a vertex of the polygon, as the model takes them.
  std::optional<std::pair<V2, V2>> placement(const V2& p) const {
    const int n = sides();
    if (m_mode == QStringLiteral("edge")) {
      if (clicked() < 2) {
        return std::nullopt;
      }
      const V2 a = click(0);
      const V2 b = click(1);
      const double length = dist(a, b);
      if (length <= 0.0) {
        return std::nullopt;
      }
      const V2 normal = perp(unit(b - a));
      const double side = dot(p - a, normal) >= 0 ? 1.0 : -1.0;
      const V2 center = (a + b) / 2.0 + normal * (side * length / 2.0 / std::tan(kPi / n));
      return std::make_pair(center, a);
    }
    if (dist(click(0), p) <= 0.0) {
      return std::nullopt;
    }
    return std::make_pair(click(0), p);
  }

  std::vector<V2> corners(const V2& p) const {
    if (m_mode == QStringLiteral("edge") && clicked() == 1) {
      return {};
    }
    const auto place = placement(p);
    if (!place) {
      return {};
    }
    const int n = sides();
    const V2 center = place->first;
    V2 vertex = place->second;
    if (m_mode == QStringLiteral("circumscribed")) {
      // The vertex given is a side's middle.
      const double r = dist(center, vertex) / std::cos(kPi / n);
      vertex = center + polar(angleOf(vertex - center) + kPi / n, r);
    }
    std::vector<V2> result;
    const double r = dist(center, vertex);
    const double a0 = angleOf(vertex - center);
    for (int i = 0; i < n; ++i) {
      result.push_back(center + polar(a0 + kTwoPi * i / n, r));
    }
    return result;
  }

  void commit() override {
    const auto place = placement(click(clicked() - 1));
    if (!place) {
      return;
    }
    SketchOp op(m_c);
    QJsonObject cmd = op.command(QStringLiteral("sketch.polygon"));
    const bool byEdge = m_mode == QStringLiteral("edge");
    // While Add constraints while drawing is off (mitcad#4465), a clicked
    // centre or corner on an existing sketch point is that point: the
    // centre of an inscribed or circumscribed polygon, an inscribed one's
    // first corner, and an edge polygon's first clicked end, or its second
    // end when only that one is on a point (any corner may be the first one
    // the model is given). A circumscribed polygon's click is the middle of
    // a side, not a corner: a position.
    bool sharedCenter = false;
    bool sharedVertex = false;
    V2 vertex = place->second;
    if (byEdge) {
      if (!op.addsDrawingConstraints() && !shares(snapOf(0)) && shares(snapOf(1))) {
        vertex = click(1);
      }
      cmd.insert(QStringLiteral("center"), xy(place->first));
      cmd.insert(QStringLiteral("vertex"), shapePoint(op, vertex, {snapOf(0), snapOf(1)}, &sharedVertex));
    } else {
      cmd.insert(QStringLiteral("center"), shapePoint(op, place->first, {snapOf(0)}, &sharedCenter));
      cmd.insert(QStringLiteral("vertex"), m_mode == QStringLiteral("circumscribed")
                                               ? QJsonValue(xy(vertex))
                                               : shapePoint(op, vertex, {snapOf(1)}, &sharedVertex));
    }
    cmd.insert(QStringLiteral("sides"), sides());
    cmd.insert(QStringLiteral("inscribed"), m_mode != QStringLiteral("circumscribed"));
    cmd.insert(QStringLiteral("construction"), m_c.construction());
    QJsonObject result;
    if (!op.run(cmd, &result)) {
      refuse(m_c, op, name());
      return;
    }
    const SketchModel& model = op.model();
    QString sizeCurve;
    if (m_mode == QStringLiteral("edge")) {
      // The model orders the corners counter-clockwise. The clicked edge
      // can therefore be the first or last side, depending on the third
      // click; find it by both ends rather than by the returned order.
      for (const QString& id : made(result)) {
        const CurveData* c = model.curve(id);
        if (c != nullptr && c->isLine() &&
            ((dist(c->curve.a, click(0)) < 1e-6 && dist(c->curve.b, click(1)) < 1e-6) ||
             (dist(c->curve.b, click(0)) < 1e-6 && dist(c->curve.a, click(1)) < 1e-6))) {
          sizeCurve = id;
          break;
        }
      }
      // The edge's two ends, where the cursor snapped onto geometry
      // (mitcad#353): the polygon starts at the first click. An end that
      // is the existing point itself (mitcad#4465) has nothing to hold.
      holdPoint(op, result, click(0), snapOf(0), sharedVertex && dist(vertex, click(0)) <= 1e-9);
      holdPoint(op, result, click(1), snapOf(1), sharedVertex && dist(vertex, click(1)) <= 1e-9);
    }
    if (m_mode != QStringLiteral("edge")) {
      // The first construction circle is the one measured by Radius:
      // the inner circle for Circumscribed, the outer one for Inscribed.
      for (const QString& id : entities(result)) {
        const CurveData* c = model.curve(id);
        if (c != nullptr && c->isCircle()) {
          sizeCurve = id;
          if (snapOf(0).onGeometry() && !sharedCenter) {
            op.constrain(c->center, snapOf(0));
          }
          break;
        }
      }
    }
    QString dimensionLog;
    const bool edge = m_mode == QStringLiteral("edge");
    const QString expression = edge ? m_length
                                   : (m_c.typed(QStringLiteral("radius"))
                                          ? m_c.fieldExpression(QStringLiteral("radius")) : QString());
    if (!expression.isEmpty() && !sizeCurve.isEmpty()) {
      const auto before = op.model().dimensions.size();
      op.addDimension({{QStringLiteral("type"), edge ? QStringLiteral("length") : QStringLiteral("radius")},
                       {edge ? QStringLiteral("line") : QStringLiteral("curve"), sizeCurve}},
                      expression);
      const auto& dimensions = op.model().dimensions;
      if (dimensions.size() > before) {
        const DimensionData& dimension = dimensions.back();
        dimensionLog = QStringLiteral(", dimension %1 = %2 mm")
                           .arg(dimension.parameter)
                           .arg(dimension.measured, 0, 'g', 8);
      }
    }
    op.commit();
    qDebug().noquote() << QStringLiteral("Added polygon (%1 sides) at %2 [%3]%4")
                              .arg(sides())
                              .arg(text(place->first))
                              .arg(made(result).join(QStringLiteral(", ")), dimensionLog);
  }

private:
  QString m_mode;
  QString m_length;
  mutable int m_sides = 6;
};

// ---------------------------------------------------------------------------
// Slot

class SlotTool : public StepTool {
public:
  SlotTool(SketchController& c, const QString& mode) : StepTool(c), m_mode(mode) {}

  bool usesConstruction() const override { return true; } // mitcad#3652

  QString name() const override {
    if (m_mode == QStringLiteral("overall")) {
      return QObject::tr("Overall Slot");
    }
    if (m_mode == QStringLiteral("center_point")) {
      return QObject::tr("Center Point Slot");
    }
    if (m_mode == QStringLiteral("three_point_arc")) {
      return QObject::tr("Three Point Arc Slot");
    }
    if (m_mode == QStringLiteral("center_point_arc")) {
      return QObject::tr("Center Point Arc Slot");
    }
    return QObject::tr("Center to Center Slot");
  }

  void press(const Snap& snap) override {
    // A straight slot's length is typed in the second step; its field is
    // gone at the last click, so what was typed is kept for its dimension
    // (mitcad#1225).
    if (clicked() == 0) {
      m_length.clear();
    } else if (clicked() == 1 && !arcSlot()) {
      m_length = m_c.typed(QStringLiteral("length")) ? m_c.fieldExpression(QStringLiteral("length")) : QString();
    }
    StepTool::press(snap);
  }

  void paint(ToolPreview& preview) const override {
    if (clicked() == 0) {
      return;
    }
    if (clicked() < clicks() - 1) {
      preview.line(click(clicked() - 1), cursor(), Style::Guide);
      if (!arcSlot() && clicked() == 1) {
        fieldLength(preview, m_c, QStringLiteral("length"), click(0), cursor());
        // The inferred direction of the centre line, at the guide's middle,
        // as the Midpoint Line tool shows it; not while Add constraints
        // while drawing is off (mitcad#5470).
        const QString inferred = inference(m_snap.at);
        if (!inferred.isEmpty() && addConstraintsWhileDrawing()) {
          preview.glyph = inferred;
          preview.glyphAt = (click(0) + cursor()) / 2.0;
        }
      }
      if (arcSlot() && clicked() == 2) {
        if (const auto axis = axisArc(cursor())) {
          preview.curve(*axis, step(), Style::Construction);
        }
      }
      return;
    }
    const double w = width(cursor());
    if (arcSlot()) {
      const auto axis = axisArc(click(clicks() - 2));
      if (!axis || w <= 0.0) {
        return;
      }
      preview.curve(*axis, step(), Style::Construction);
      const double middle = axis->start + sweep(axis->start, axis->end) / 2.0;
      const V2 radial = polar(middle);
      fieldLength(preview, m_c, QStringLiteral("width"),
                   axis->center + radial * (axis->radius - w / 2.0),
                   axis->center + radial * (axis->radius + w / 2.0), 68.0);
      for (const double r : {axis->radius - w / 2.0, axis->radius + w / 2.0}) {
        if (r > 0.0) {
          preview.curve(Curve2::arc(axis->center, r, axis->start, axis->end), step());
        }
      }
      for (const double a : {axis->start, axis->end}) {
        preview.curve(Curve2::circle(axis->center + polar(a, axis->radius), w / 2.0), step(), Style::Guide);
      }
      return;
    }
    const auto ends = centers();
    if (!ends || w <= 0.0) {
      return;
    }
    const V2 u = unit(ends->second - ends->first);
    const V2 n = perp(u) * (w / 2.0);
    fieldLength(preview, m_c, QStringLiteral("width"), ends->second - n, ends->second + n, -68.0);
    preview.line(ends->first + n, ends->second + n);
    preview.line(ends->first - n, ends->second - n);
    const double a = angleOf(n);
    preview.curve(Curve2::arc(ends->second, w / 2.0, a - kPi, a), step());
    preview.curve(Curve2::arc(ends->first, w / 2.0, a, a + kPi), step());
    preview.line(ends->first, ends->second, Style::Construction);
  }

protected:
  bool arcSlot() const {
    return m_mode == QStringLiteral("three_point_arc") || m_mode == QStringLiteral("center_point_arc");
  }

  int clicks() const override { return arcSlot() ? 4 : 3; }

  QString prompt(int clicked) const override {
    if (clicked == clicks() - 1) {
      return QObject::tr("%1: click the width, or type it.").arg(name());
    }
    if (m_mode == QStringLiteral("center_point")) {
      return clicked == 0 ? QObject::tr("Center Point Slot: click the center.")
                          : QObject::tr("Center Point Slot: click the center of an end.");
    }
    if (m_mode == QStringLiteral("three_point_arc")) {
      return clicked == 0   ? QObject::tr("Three Point Arc Slot: click the start.")
             : clicked == 1 ? QObject::tr("Three Point Arc Slot: click the end.")
                            : QObject::tr("Three Point Arc Slot: click a point on the arc.");
    }
    if (m_mode == QStringLiteral("center_point_arc")) {
      return clicked == 0   ? QObject::tr("Center Point Arc Slot: click the center.")
             : clicked == 1 ? QObject::tr("Center Point Arc Slot: click the start.")
                            : QObject::tr("Center Point Arc Slot: click the end.");
    }
    return clicked == 0 ? QObject::tr("%1: click the first end.").arg(name())
                        : QObject::tr("%1: click the other end, or type the length.").arg(name());
  }

  QVector<FieldSpec> fields(int clicked) const override {
    if (clicked == clicks() - 1) {
      return {{QStringLiteral("width"), QObject::tr("Width"), FieldSpec::Kind::Length, 0.0, true}};
    }
    if (!arcSlot() && clicked == 1) {
      return {{QStringLiteral("length"), QObject::tr("Length"), FieldSpec::Kind::Length}};
    }
    return {};
  }

  // A straight slot's second click within 6 px of level (or plumb) with
  // the first, as the Midpoint Line tool infers (mitcad#5470): the click
  // lands level, so its centre line gets Horizontal (Vertical) at commit.
  QString inference(const V2& p) const {
    if (arcSlot() || clicked() != 1) {
      return QString();
    }
    return stepAxisInference(m_c, m_snap, click(0), p, m_c.fieldValue(QStringLiteral("length")).has_value());
  }

  V2 cursor() const override {
    V2 p = m_snap.at;
    if (!arcSlot() && clicked() == 1) {
      p = levelOrPlumb(click(0), p, inference(p));
      if (const auto length = m_c.fieldValue(QStringLiteral("length"))) {
        p = click(0) + unit(p - click(0)) * *length;
      }
    }
    return p;
  }

  void live() override {
    if (!arcSlot() && clicked() == 1) {
      m_c.setLive(QStringLiteral("length"), dist(click(0), cursor()));
    }
    if (clicked() == clicks() - 1) {
      m_c.setLive(QStringLiteral("width"), width(cursor()));
    }
  }

  double width(const V2& p) const {
    if (const auto w = m_c.fieldValue(QStringLiteral("width"))) {
      return *w;
    }
    if (arcSlot()) {
      const auto axis = axisArc(click(clicks() - 2));
      return axis ? 2.0 * std::abs(dist(p, axis->center) - axis->radius) : 0.0;
    }
    const V2 a = click(0);
    const V2 b = click(1);
    const V2 n = perp(unit(b - a));
    return 2.0 * std::abs(dot(p - a, n));
  }

  // The centres of the slot's ends (straight slots).
  std::optional<std::pair<V2, V2>> centers() const {
    if (clicked() < 2) {
      return std::nullopt;
    }
    V2 a = click(0);
    V2 b = click(1);
    if (m_mode == QStringLiteral("center_point")) {
      a = click(0) * 2.0 - click(1);
    } else if (m_mode == QStringLiteral("overall")) {
      const double w = width(cursor());
      const V2 u = unit(b - a);
      a = a + u * (w / 2.0);
      b = b - u * (w / 2.0);
      if (dot(b - a, u) <= 0.0) {
        return std::nullopt;
      }
    }
    return std::make_pair(a, b);
  }

  // The slot's centre arc, counter-clockwise.
  std::optional<Curve2> axisArc(const V2& third) const {
    if (m_mode == QStringLiteral("three_point_arc")) {
      if (clicked() < 2) {
        return std::nullopt;
      }
      return arcThrough(click(0), third, click(1));
    }
    if (clicked() < 2) {
      return std::nullopt;
    }
    const V2 c = click(0);
    const double r = dist(c, click(1));
    return Curve2::arc(c, r, angleOf(click(1) - c), angleOf(third - c));
  }

  void commit() override {
    const double w = width(click(clicks() - 1));
    if (w <= 0.0) {
      return;
    }
    SketchOp op(m_c);
    QJsonObject cmd = op.command(QStringLiteral("sketch.slot"));
    cmd.insert(QStringLiteral("width"), w);
    // Construction (X) makes the whole outline construction (mitcad#3321);
    // the centre line or arc is construction either way.
    cmd.insert(QStringLiteral("construction"), m_c.construction());
    // While Add constraints while drawing is off (mitcad#4465), a clicked
    // end centre, middle or arc centre on an existing sketch point is that
    // point. Not an overall slot's clicks (its ends are not points of the
    // slot) nor an arc slot's far end centre (the model takes a direction
    // there).
    const std::vector<Snap> placing = {snapOf(0), snapOf(1)};
    std::vector<V2> taken; // where an existing point became the slot's
    const auto input = [&](const V2& at) {
      bool shared = false;
      const QJsonValue value = shapePoint(op, at, placing, &shared);
      if (shared) {
        taken.push_back(at);
      }
      return value;
    };
    if (arcSlot()) {
      const auto axis = axisArc(click(2));
      if (!axis) {
        op.rollback();
        return;
      }
      cmd.insert(QStringLiteral("mode"), QStringLiteral("arc"));
      cmd.insert(QStringLiteral("center"), input(axis->center));
      cmd.insert(QStringLiteral("start"), input(axis->startPoint()));
      cmd.insert(QStringLiteral("end"), xy(axis->endPoint()));
    } else if (m_mode == QStringLiteral("center_point")) {
      cmd.insert(QStringLiteral("mode"), QStringLiteral("center_point"));
      cmd.insert(QStringLiteral("center"), input(click(0)));
      cmd.insert(QStringLiteral("end"), input(click(1)));
    } else {
      const auto ends = centers();
      if (!ends) {
        op.rollback();
        return;
      }
      cmd.insert(QStringLiteral("mode"), QStringLiteral("center_to_center"));
      if (m_mode == QStringLiteral("overall")) {
        cmd.insert(QStringLiteral("a"), xy(ends->first));
        cmd.insert(QStringLiteral("b"), xy(ends->second));
      } else {
        cmd.insert(QStringLiteral("a"), input(ends->first));
        cmd.insert(QStringLiteral("b"), input(ends->second));
      }
    }
    QJsonObject result;
    if (!op.run(cmd, &result)) {
      refuse(m_c, op, name());
      return;
    }
    // The end centres (and the first centre) clicked where the cursor
    // snapped onto geometry are held there, an existing point by a
    // coincident, as the slot command takes coordinates here (mitcad#353);
    // a click whose existing point the slot took has nothing to hold.
    // An overall slot's ends are not its clicks.
    const auto wasTaken = [&taken](const V2& at) {
      return std::any_of(taken.begin(), taken.end(), [&at](const V2& t) { return dist(t, at) <= 1e-6; });
    };
    if (m_mode != QStringLiteral("overall")) {
      holdPoint(op, result, click(0), snapOf(0), wasTaken(click(0)));
      holdPoint(op, result, click(1), snapOf(1), wasTaken(click(1)));
    }
    // A straight slot's construction centre line.
    QString axis;
    QString along;
    if (!arcSlot()) {
      const SketchModel& now = op.model();
      for (const QString& id : entities(result)) {
        const CurveData* c = now.curve(id);
        if (c == nullptr || !c->isLine() || !c->construction) {
          continue;
        }
        axis = id;
        along = axisAlignment(c->curve.a, c->curve.b);
        break;
      }
    }
    // The typed sizes become the slot's dimensions, as the other tools'
    // typed values do (mitcad#1225), so that a slot drawn with typed values
    // keeps only its place free. The width is an end arc's diameter; the
    // length a Center to Center Slot's centre line, a Center Point Slot's
    // from its centre to an end's, and an Overall Slot's the typed overall
    // length itself, between the far sides of its end arcs (mitcad#2622):
    // the value shown is the one typed, and a changed width moves the end
    // centres, not the ends.
    QStringList dimensionLog;
    const auto dimension = [&op, &dimensionLog](const QJsonObject& what, const QString& value) {
      const auto before = op.model().dimensions.size();
      op.addDimension(what, value);
      const auto& dimensions = op.model().dimensions;
      if (dimensions.size() <= before) {
        return QString();
      }
      const DimensionData& added = dimensions.back();
      dimensionLog << QStringLiteral("%1 = %2 mm").arg(added.parameter).arg(added.measured, 0, 'g', 8);
      return added.parameter;
    };
    const QStringList outline = made(result);
    if (m_c.typed(QStringLiteral("width")) && outline.size() == 4) {
      dimension({{QStringLiteral("type"), QStringLiteral("diameter")}, {QStringLiteral("curve"), outline[1]}},
                m_c.fieldExpression(QStringLiteral("width")));
    }
    if (!m_length.isEmpty()) {
      if (m_mode == QStringLiteral("overall")) {
        // From the far side of the arc at the first end (the outline's
        // fourth curve) to the far side of the arc at the second end (its
        // second), along the slot.
        if (outline.size() == 4) {
          dimension({{QStringLiteral("type"), QStringLiteral("tangent_circle_distance")},
                     {QStringLiteral("a"), outline[3]},
                     {QStringLiteral("b"), outline[1]},
                     {QStringLiteral("side"), QStringLiteral("far")}},
                    m_length);
        }
      } else if (m_mode == QStringLiteral("center_point")) {
        const QString middle = pointNear(op.model(), result, click(0));
        const QString end = pointNear(op.model(), result, click(1));
        if (!middle.isEmpty() && !end.isEmpty() && middle != end) {
          dimension({{QStringLiteral("type"), QStringLiteral("distance")},
                     {QStringLiteral("a"), middle},
                     {QStringLiteral("b"), end}},
                    m_length);
        }
      } else if (!axis.isEmpty()) {
        dimension({{QStringLiteral("type"), QStringLiteral("length")}, {QStringLiteral("line"), axis}}, m_length);
      }
    }
    // A straight slot drawn exactly level or plumb keeps its direction
    // (mitcad#1024): on its centre line.
    if (!along.isEmpty()) {
      op.addAuto({{QStringLiteral("type"), along}, {QStringLiteral("line"), axis}});
    }
    op.commit();
    const QString dimensionText =
        dimensionLog.isEmpty()
            ? QString()
            : QStringLiteral(", %1 %2").arg(dimensionLog.size() == 1 ? QStringLiteral("dimension")
                                                                     : QStringLiteral("dimensions"),
                                            dimensionLog.join(QStringLiteral(", ")));
    qDebug().noquote() << QStringLiteral("Added slot, width %1 mm [%2]%3%4")
                              .arg(w)
                              .arg(made(result).join(QStringLiteral(", ")), dimensionText,
                                   m_c.construction() ? QStringLiteral(", construction") : QString());
  }

private:
  QString m_mode;
  QString m_length; // a straight slot's typed length, as typed
};

// ---------------------------------------------------------------------------
// Ellipse

class EllipseTool : public StepTool {
public:
  using StepTool::StepTool;

  bool usesConstruction() const override { return true; } // mitcad#3652

  QString name() const override { return QObject::tr("Ellipse"); }

  void press(const Snap& snap) override {
    // The major radius is typed in the second step; its fields are gone at
    // the last click, so what was typed is kept for its dimension.
    if (clicked() == 0) {
      m_major.clear();
    } else if (clicked() == 1) {
      m_major = m_c.typed(QStringLiteral("major")) ? m_c.fieldExpression(QStringLiteral("major")) : QString();
    }
    StepTool::press(snap);
  }

  // Enter without a typed radius takes the ellipse the preview shows, also
  // one through the place the pointer snapped to (mitcad#6370).
  bool confirm() override {
    if (clicked() == 2 && through(m_snap)) {
      const Snap place = m_snap;
      press(place);
      return true;
    }
    return StepTool::confirm();
  }

  void paint(ToolPreview& preview) const override {
    if (clicked() == 0) {
      return;
    }
    preview.line(click(0), clicked() == 1 ? cursor() : click(1), Style::Guide);
    if (clicked() == 1) {
      const double radius = dist(click(0), cursor());
      if (radius > 1e-9) {
        Curve2 e;
        e.type = Curve2::Type::Ellipse;
        e.center = click(0);
        e.radius = radius;
        e.rotation = angleOf(cursor() - click(0));
        // Beside the axis it measures, not on it: the axis ends where the
        // next click goes (mitcad#671).
        fieldCurve(preview, QStringLiteral("major"), QStringLiteral("major_radius"), e,
                    (click(0) + cursor()) / 2.0 + perp(unit(cursor() - click(0))) * (36.0 * m_c.pixel()));
      }
    } else {
      const V2 n = perp(unit(click(1) - click(0)));
      if (const auto e = ellipse(m_snap)) {
        const QString type = minor(m_snap) > dist(click(0), click(1))
                                 ? QStringLiteral("major_radius") : QStringLiteral("minor_radius");
        fieldCurve(preview, QStringLiteral("minor"), type, *e,
                    click(0) + n * (minor(m_snap) / 2.0) + perp(n) * (36.0 * m_c.pixel()));
      }
    }
    if (clicked() == 2) {
      if (const auto e = ellipse(m_snap)) {
        preview.curve(*e, step());
      }
    }
  }

protected:
  int clicks() const override { return 3; }

  QString prompt(int clicked) const override {
    return clicked == 0   ? QObject::tr("Ellipse: click the center.")
           : clicked == 1 ? QObject::tr("Ellipse: click the end of the major axis.")
                          : QObject::tr("Ellipse: click a point on the ellipse, or type the minor radius.");
  }

  QVector<FieldSpec> fields(int clicked) const override {
    if (clicked == 1) {
      return {{QStringLiteral("major"), QObject::tr("Major radius"), FieldSpec::Kind::Length}};
    }
    return {{QStringLiteral("minor"), QObject::tr("Minor radius"), FieldSpec::Kind::Length, 0.0, true}};
  }

  V2 cursor() const override {
    V2 p = m_snap.at;
    if (clicked() == 1) {
      if (const auto r = m_c.fieldValue(QStringLiteral("major"))) {
        p = click(0) + unit(p - click(0)) * *r;
      }
    }
    return p;
  }

  // The radius of the ellipse that runs through the place the rim click
  // snapped to (mitcad#6370), with the clicked end where it is: the place is
  // held on the ellipse then (holdThrough). None for a typed radius, a place
  // past the clicked end (no such ellipse), and a click anywhere along a
  // curve or on a guide, which is no place of its own.
  std::optional<double> through(const Snap& rim) const {
    if (m_c.fieldValue(QStringLiteral("minor")) || !rim.onGeometry() || rim.alongCurve() ||
        rim.kind == Snap::Kind::Aligned) {
      return std::nullopt;
    }
    const double first = dist(click(0), click(1));
    if (first <= 1e-9) {
      return std::nullopt;
    }
    const V2 u = unit(click(1) - click(0));
    const V2 d = rim.at - click(0);
    const double along = dot(u, d) / first;
    const double rest = 1.0 - along * along;
    if (rest <= 1e-9) {
      return std::nullopt;
    }
    return std::abs(cross(u, d)) / std::sqrt(rest);
  }

  // The radius across the clicked end's: typed, through the snapped place,
  // else the rim click's distance from the axis.
  double minor(const Snap& rim) const {
    if (const auto r = m_c.fieldValue(QStringLiteral("minor"))) {
      return *r;
    }
    if (const auto r = through(rim)) {
      return *r;
    }
    return std::abs(cross(unit(click(1) - click(0)), rim.at - click(0)));
  }

  void live() override {
    if (clicked() == 1) {
      m_c.setLive(QStringLiteral("major"), dist(click(0), cursor()));
    } else if (clicked() == 2) {
      m_c.setLive(QStringLiteral("minor"), minor(m_snap));
    }
  }

  std::optional<Curve2> ellipse(const Snap& rim) const {
    const double major = dist(click(0), click(1));
    const double r = minor(rim);
    if (major <= 0.0 || r <= 0.0) {
      return std::nullopt;
    }
    Curve2 e;
    e.type = Curve2::Type::Ellipse;
    e.center = click(0);
    e.radius = std::max(major, r);
    e.minor = std::min(major, r);
    e.rotation = angleOf(click(1) - click(0)) + (r > major ? kPi / 2.0 : 0.0);
    return e;
  }

  void commit() override {
    const Snap& rim = snapOf(2);
    const auto e = ellipse(rim);
    if (!e) {
      return;
    }
    const double first = dist(click(0), click(1));
    const double other = minor(rim);
    // A rim click farther than the clicked end turns the axes, and the end
    // is then the minor one, which has no point. An end that snapped onto
    // geometry stays the ellipse's own point (`major`) whichever radius is
    // the larger, so that it is held where the marker showed (mitcad#6370).
    const bool swapped = other > first && !snapOf(1).onGeometry();
    const bool typedOther = m_c.typed(QStringLiteral("minor"));
    V2 majorEnd = click(1);
    if (swapped) {
      majorEnd = e->center + polar(e->rotation, e->radius);
      // On the rim click's side where that click snapped, to be held there.
      if (!typedOther && rim.onGeometry() && dot(majorEnd - e->center, rim.at - e->center) < 0.0) {
        majorEnd = e->center - polar(e->rotation, e->radius);
      }
    }
    // The click at the major end.
    const Snap& end = swapped ? rim : snapOf(1);
    SketchOp op(m_c);
    QJsonObject cmd = op.command(QStringLiteral("sketch.ellipse"));
    cmd.insert(QStringLiteral("center"), op.pointInput(snapOf(0)));
    // The major axis's end: while Add constraints while drawing is off
    // (mitcad#4465), the existing sketch point the click there snapped onto
    // (shapePoint).
    bool sharedMajor = false;
    cmd.insert(QStringLiteral("major"), shapePoint(op, majorEnd, {end}, &sharedMajor));
    cmd.insert(QStringLiteral("minor_radius"), swapped ? first : other);
    cmd.insert(QStringLiteral("construction"), m_c.construction());
    QJsonObject result;
    if (!op.run(cmd, &result)) {
      refuse(m_c, op, name());
      return;
    }
    const QString id = made(result).value(0);
    // The centre and the end of the major axis clicked where the cursor
    // snapped onto geometry are held there (mitcad#353). A rim click that
    // snapped is held too (mitcad#6370): as the major end where it is that
    // end, else with the ellipse through its place.
    holdPoint(op, result, click(0), snapOf(0), true);
    if (!swapped || !typedOther) {
      holdPoint(op, result, end.at, end, sharedMajor);
    }
    const bool rimIsEnd = swapped && dist(majorEnd, rim.at) <= 1e-6;
    if (!rimIsEnd && through(rim)) {
      holdThrough(op, id, rim);
    }
    // A typed radius dimensions the axis it was typed for: the clicked
    // major radius is the ellipse's minor one when the axes turned
    // (mitcad#356).
    if (!m_major.isEmpty()) {
      op.addDimension({{QStringLiteral("type"), swapped ? QStringLiteral("minor_radius") : QStringLiteral("major_radius")},
                       {QStringLiteral("ellipse"), id}},
                      m_major);
    }
    if (m_c.typed(QStringLiteral("minor"))) {
      op.addDimension({{QStringLiteral("type"), swapped ? QStringLiteral("major_radius") : QStringLiteral("minor_radius")},
                       {QStringLiteral("ellipse"), id}},
                      m_c.fieldExpression(QStringLiteral("minor")));
    }
    op.commit();
    qDebug().noquote() << QStringLiteral("Added ellipse %1, radii %2 and %3 mm").arg(id).arg(e->radius).arg(e->minor);
  }

private:
  QString m_major; // the typed major radius, as typed
};

// ---------------------------------------------------------------------------
// Conic Curve (mitcad#2236)

// Three clicks: the start, the end and the shoulder, where the conic's end
// tangents meet. Its Rho (0.5 a parabola, less an ellipse, more a
// hyperbola) is a field from the start, kept from one conic to the next; a
// typed expression of parameters makes the conic follow them. The preview
// is the conic itself, the rational quadratic Bezier of the three points
// with the middle weight Rho / (1 - Rho), with dashed lines from its ends
// to the shoulder.
class ConicTool : public StepTool {
public:
  using StepTool::StepTool;

  bool usesConstruction() const override { return true; } // mitcad#3652

  QString name() const override { return QObject::tr("Conic Curve"); }

  void start() override {
    StepTool::start();
    showRho();
  }

  void press(const Snap& snap) override {
    keepRho();
    StepTool::press(snap);
    // Made (or not): the next conic starts with the same Rho field.
    if (clicked() == 0) {
      showRho();
    }
  }

  bool cancel() override {
    const bool handled = StepTool::cancel();
    if (handled && clicked() == 0) {
      showRho();
    }
    return handled;
  }

  void fieldsEdited() override {
    StepTool::fieldsEdited();
    keepRho();
  }

  void paint(ToolPreview& preview) const override {
    if (clicked() == 0) {
      return;
    }
    if (clicked() == 1) {
      preview.line(click(0), cursor(), Style::Guide);
      return;
    }
    const V2 apex = cursor();
    preview.line(click(0), apex, Style::Guide);
    preview.line(click(1), apex, Style::Guide);
    if (const auto conic = conicThrough(apex)) {
      preview.curve(*conic, step());
    }
  }

protected:
  int clicks() const override { return 3; }

  QString prompt(int clicked) const override {
    return clicked == 0   ? QObject::tr("Conic Curve: click the start (Tab: Rho).")
           : clicked == 1 ? QObject::tr("Conic Curve: click the end.")
                          : QObject::tr("Conic Curve: click the shoulder, where the end tangents meet.");
  }

  QVector<FieldSpec> fields(int clicked) const override {
    Q_UNUSED(clicked);
    return {{QStringLiteral("rho"), QObject::tr("Rho"), FieldSpec::Kind::Ratio}};
  }

  void live() override {
    if (const auto typed = m_c.fieldValue(QStringLiteral("rho")); typed && *typed > 0.0 && *typed < 1.0) {
      return;
    }
    m_c.setLive(QStringLiteral("rho"), m_rho);
  }

  // The Rho the preview and the conic take: the typed one when it lies
  // between 0 and 1, else the last.
  double rho() const {
    if (const auto typed = m_c.fieldValue(QStringLiteral("rho")); typed && *typed > 0.0 && *typed < 1.0) {
      return *typed;
    }
    return m_rho;
  }

  // The conic from the first two clicks to `apex`; none while the apex is
  // on the line through the ends or at one of them.
  std::optional<Curve2> conicThrough(const V2& apex) const {
    const V2 a = click(0);
    const V2 b = click(1);
    const double chord = dist(a, b);
    if (chord <= 1e-9 || std::abs(cross(b - a, apex - a)) <= 1e-9 * chord * std::max(1.0, chord)) {
      return std::nullopt;
    }
    const double r = rho();
    Curve2 conic;
    conic.type = Curve2::Type::Spline;
    conic.degree = 2;
    conic.control = {a, apex, b};
    conic.weights = {1.0, r / (1.0 - r), 1.0};
    conic.knots = {0.0, 0.0, 0.0, 1.0, 1.0, 1.0};
    return conic;
  }

  void commit() override {
    SketchOp op(m_c);
    QJsonObject cmd = op.command(QStringLiteral("sketch.conic"));
    cmd.insert(QStringLiteral("start"), op.pointInput(snapOf(0)));
    cmd.insert(QStringLiteral("end"), op.pointInput(snapOf(1)));
    cmd.insert(QStringLiteral("apex"), op.pointInput(snapOf(2)));
    const QJsonValue rhoInput = m_rhoText.isEmpty() ? QJsonValue(m_rho) : conicRhoValue(m_rhoText);
    cmd.insert(QStringLiteral("rho"), rhoInput);
    cmd.insert(QStringLiteral("construction"), m_c.construction());
    QJsonObject result;
    if (!op.run(cmd, &result)) {
      refuse(m_c, op, name());
      return;
    }
    const QString id = made(result).value(0);
    // The clicks that snapped onto geometry are held there (mitcad#353).
    for (int i = 0; i < 3; ++i) {
      holdPoint(op, result, click(i), snapOf(i), true);
    }
    op.commit();
    // "Added conic c6, Rho 0.7", for the UI tests.
    qDebug().noquote() << QStringLiteral("Added conic %1, Rho %2")
                              .arg(id, rhoInput.isDouble() ? QString::number(rhoInput.toDouble(), 'g', 6)
                                                           : rhoInput.toString());
  }

private:
  // The Rho field again, showing the Rho kept.
  void showRho() {
    m_c.setFields(fields(0));
    m_c.setLive(QStringLiteral("rho"), m_rho);
  }

  // What was typed in the Rho field, kept before its field is made again
  // at the next click.
  void keepRho() {
    if (const auto typed = m_c.fieldValue(QStringLiteral("rho")); typed && *typed > 0.0 && *typed < 1.0) {
      m_rho = *typed;
      m_rhoText = m_c.fieldExpression(QStringLiteral("rho"));
    }
  }

  double m_rho = 0.5;
  QString m_rhoText; // as typed: a number or an expression of parameters
};

// ---------------------------------------------------------------------------
// Spline

// The degree Control Point Spline's Degree field last took (mitcad#4358):
// the next Control Point Spline starts with it.
int& rememberedSplineDegree() {
  static int degree = kSplineDegreeDefault;
  return degree;
}

class SplineTool : public SketchTool {
public:
  SplineTool(SketchController& c, bool control) : SketchTool(c), m_control(control) {}

  bool usesConstruction() const override { return true; } // mitcad#3652

  QString name() const override {
    return m_control ? QObject::tr("Control Point Spline") : QObject::tr("Fit Point Spline");
  }

  void start() override {
    if (m_control) {
      showDegree();
      controlHint();
    } else {
      m_c.hint(QObject::tr("%1: click points, or drag to set a point's tangent; double-click or Enter "
                           "finishes; click the first point to close.")
                   .arg(name()));
    }
  }

  void move(const Snap& snap) override {
    m_snap = snap;
    // A drag from the point just placed sets its tangent (mitcad#2627):
    // the handle's tip follows the cursor.
    if (m_pressing && !m_points.empty() &&
        (m_tangentDrag || screenDistance(snap.screen, m_pressScreen) > kTangentDragPixels)) {
      if (!m_tangentDrag) {
        qDebug().noquote() << QStringLiteral("%1: dragging the tangent of point %2").arg(name()).arg(m_points.size());
      }
      m_tangentDrag = true;
      const V2 v = snap.at - m_points.back().at;
      m_drags.back() = norm(v) > 0.0 ? std::optional<V2>(v) : std::nullopt;
      return;
    }
    // For the UI tests: when a click would close it (mitcad#783).
    const bool closing = closes(snap);
    if (closing && !m_closing) {
      qDebug().noquote() << QStringLiteral("%1: a click here closes it").arg(name());
    }
    m_closing = closing;
  }

  // Its points so far (mitcad#5755); finishing commits.
  int pointsHeld() const override { return static_cast<int>(m_points.size()); }

  void press(const Snap& snap) override {
    if (closes(snap)) {
      finish(true);
      return;
    }
    if (!m_points.empty() && dist(m_points.back().at, snap.at) <= 1e-9) {
      return;
    }
    m_points.push_back(snap);
    m_drags.push_back(std::nullopt);
    // A fit point's tangent is set by a drag from it (mitcad#2627).
    m_pressing = !m_control;
    m_tangentDrag = false;
    m_pressScreen = snap.screen;
    if (m_control) {
      controlHint(); // the degree these points make
    }
  }

  void fieldsEdited() override {
    if (!m_control) {
      return;
    }
    // A whole degree from 1 to 5 is kept for this spline and the next
    // ones; another value leaves the last one and the hint says why.
    if (const auto typed = m_c.fieldValue(QStringLiteral("degree"))) {
      if (const auto degree = splineDegreeOf(*typed)) {
        if (*degree != rememberedSplineDegree()) {
          qDebug().noquote() << QStringLiteral("%1: degree %2").arg(name()).arg(*degree);
        }
        rememberedSplineDegree() = *degree;
      }
    }
    controlHint();
  }

  void release(const Snap& snap) override {
    if (!m_pressing) {
      return;
    }
    if (m_tangentDrag) {
      move(snap);
      if (m_drags.back()) {
        const V2 v = *m_drags.back();
        qDebug().noquote() << QStringLiteral("%1: tangent of point %2 set along (%3, %4)")
                                  .arg(name())
                                  .arg(m_points.size())
                                  .arg(v.x, 0, 'f', 3)
                                  .arg(v.y, 0, 'f', 3);
      }
    }
    m_pressing = false;
    m_tangentDrag = false;
  }

  void doubleClick(const Snap& snap) override {
    Q_UNUSED(snap);
    m_pressing = false;
    m_tangentDrag = false;
    finish(false);
  }

  bool confirm() override {
    if (m_points.empty()) {
      return false;
    }
    finish(false);
    return true;
  }

  bool cancel() override {
    if (m_points.empty()) {
      return false;
    }
    m_points.pop_back();
    m_drags.pop_back();
    m_pressing = false;
    m_tangentDrag = false;
    if (m_control) {
      controlHint();
    }
    return true;
  }

  void paint(ToolPreview& preview) const override {
    std::vector<V2> points;
    for (const Snap& s : m_points) {
      points.push_back(s.at);
    }
    if (points.empty()) {
      return;
    }
    const bool tangents = std::any_of(m_drags.begin(), m_drags.end(),
                                      [](const std::optional<V2>& v) { return v.has_value(); });
    if (m_tangentDrag) {
      // A point's tangent being dragged (mitcad#2627): the curve so far
      // with it, and its handle, mirrored before the point.
      preview.add(tangentFitSplinePreview(points, ownTangents(points, false), false));
      if (const auto v = m_drags.back()) {
        const V2 at = points.back();
        preview.line(points.size() > 1 ? at - *v : at, at + *v, Style::Guide);
      }
    } else if (closes(m_snap)) {
      // The closed spline a click there makes (mitcad#783), and a ring on
      // the first point: the click closes it.
      preview.add(tangents ? tangentFitSplinePreview(points, ownTangents(points, true), true)
                           : closedFitSplinePreview(points));
      const double r = 6.0 * m_c.pixel();
      preview.curve(Curve2::circle(points.front(), r), r / 4.0, Style::Highlight);
    } else {
      if (dist(points.back(), m_snap.at) > 0.0) {
        points.push_back(m_snap.at);
      }
      if (m_control) {
        preview.add(points, Style::Guide);
        preview.add(controlSplinePreview(points, madeSplineDegree(degree(), points.size())));
      } else if (tangents) {
        preview.add(tangentFitSplinePreview(points, ownTangents(points, false), false));
      } else {
        preview.add(fitSplinePreview(points));
      }
    }
    for (const Snap& s : m_points) {
      preview.points.push_back(s.at);
    }
  }

private:
  // The Degree field (mitcad#4358), showing the degree last chosen, with
  // the keyboard: at the start and again after each spline, as Conic
  // Curve's Rho field.
  void showDegree() {
    m_c.setFields({{QStringLiteral("degree"), QObject::tr("Degree"), FieldSpec::Kind::Count,
                    static_cast<double>(kSplineDegreeMin)}});
    m_c.setLive(QStringLiteral("degree"), rememberedSplineDegree());
  }

  // The degree chosen (mitcad#4358): the one typed in the Degree field when
  // it is a whole number from 1 to 5, else the one last chosen.
  int degree() const {
    if (const auto typed = m_c.fieldValue(QStringLiteral("degree"))) {
      if (const auto chosen = splineDegreeOf(*typed)) {
        return *chosen;
      }
    }
    return rememberedSplineDegree();
  }

  // Control Point Spline's prompt, with what the degree does: a typed
  // value out of its range, or fewer points than the degree needs, which
  // make a spline of a lower degree (mitcad#4358).
  void controlHint() {
    QString text = QObject::tr("%1: click control points; double-click or Enter finishes (Tab: Degree).").arg(name());
    // A value that does not evaluate shows its own error in the field.
    const auto typed = m_c.fieldValue(QStringLiteral("degree"));
    const int chosen = degree();
    const std::size_t placed = m_points.size();
    if (typed && !splineDegreeOf(*typed)) {
      text += QLatin1Char(' ') + QObject::tr("The degree is a whole number from 1 to 5; it stays %1.").arg(chosen);
    } else if (placed >= 2 && splineDegreeLowered(chosen, placed)) {
      text += QLatin1Char(' ') + QObject::tr("With %1 points the spline is of degree %2: degree %3 needs at least "
                                             "%4 points.")
                                     .arg(placed)
                                     .arg(madeSplineDegree(chosen, placed))
                                     .arg(chosen)
                                     .arg(chosen + 1);
    }
    m_c.hint(text);
  }

  // Whether a click at `snap` closes a fit point spline (mitcad#783): on
  // its first point, after at least three points.
  bool closes(const Snap& snap) const {
    if (m_control || m_points.size() < 3) {
      return false;
    }
    const Snap& first = m_points.front();
    return (!first.point.isEmpty() && snap.point == first.point) || dist(snap.at, first.at) <= 6.0 * m_c.pixel();
  }

  // The placed points' own tangents dC/ds (mitcad#2627) along `places`
  // (the placed points, perhaps with the cursor's next one after them): a
  // drag v from a point puts its handle's tip after it at the point plus v,
  // so its tangent is 3 v over the chord to the next point; the last
  // point of an open spline has none after it, and its tip before it is
  // the point minus v.
  std::vector<std::optional<V2>> ownTangents(const std::vector<V2>& places, bool closed) const {
    std::vector<std::optional<V2>> out(places.size());
    const std::size_t n = places.size();
    for (std::size_t i = 0; i < m_drags.size() && i < n; ++i) {
      if (!m_drags[i] || n < 2) {
        continue;
      }
      const bool last = i + 1 == n;
      const double chord = last && !closed ? dist(places[i - 1], places[i]) : dist(places[i], places[(i + 1) % n]);
      if (chord > 0.0) {
        out[i] = *m_drags[i] * (3.0 / chord);
      }
    }
    return out;
  }

  void finish(bool closed) {
    if (m_points.size() < 2) {
      m_points.clear();
      m_drags.clear();
      return;
    }
    SketchOp op(m_c);
    QJsonObject cmd = op.command(QStringLiteral("sketch.spline"));
    QJsonArray points;
    for (const Snap& s : m_points) {
      points.append(op.pointInput(s));
    }
    cmd.insert(QStringLiteral("points"), points);
    // The degree chosen in the Degree field, lowered to the points' count
    // less one when fewer points were placed (mitcad#4358).
    const int chosen = degree();
    const int madeDegree = madeSplineDegree(chosen, m_points.size());
    if (m_control) {
      cmd.insert(QStringLiteral("degree"), madeDegree);
    }
    if (closed) {
      cmd.insert(QStringLiteral("closed"), true);
    }
    // The points' own tangents set by drags (mitcad#2627).
    if (!m_control) {
      std::vector<V2> places;
      for (const Snap& s : m_points) {
        places.push_back(s.at);
      }
      const std::vector<std::optional<V2>> own = ownTangents(places, closed);
      if (std::any_of(own.begin(), own.end(), [](const std::optional<V2>& d) { return d.has_value(); })) {
        QJsonArray tangents;
        for (const std::optional<V2>& d : own) {
          tangents.append(d ? QJsonValue(QJsonArray{d->x, d->y}) : QJsonValue());
        }
        cmd.insert(QStringLiteral("tangents"), tangents);
      }
    }
    cmd.insert(QStringLiteral("construction"), m_c.construction());
    QJsonObject result;
    const std::size_t count = m_points.size();
    const std::vector<Snap> snaps = std::move(m_points);
    m_points.clear();
    m_drags.clear();
    if (!op.run(cmd, &result)) {
      refuse(m_c, op, name());
      return;
    }
    // Points clicked where the cursor snapped onto geometry are held there
    // (mitcad#353).
    for (const Snap& s : snaps) {
      holdPoint(op, result, s.at, s, true);
    }
    op.commit();
    qDebug().noquote() << QStringLiteral("Added %1spline %2 through %3 points%4")
                              .arg(closed ? QStringLiteral("closed ") : QString(), made(result).value(0))
                              .arg(count)
                              .arg(m_control ? QStringLiteral(", degree %1").arg(madeDegree) : QString());
    if (m_control) {
      // Fewer points than the degree needs made a lower degree: said in
      // front of the next prompt (mitcad#4358).
      if (madeDegree < chosen) {
        m_c.notice(QObject::tr("%1: made of degree %2, as degree %3 needs at least %4 points")
                       .arg(name())
                       .arg(madeDegree)
                       .arg(chosen)
                       .arg(chosen + 1));
      }
      showDegree();
      controlHint();
    }
  }

  // How far (pixels) a press moves before it drags a tangent.
  static constexpr double kTangentDragPixels = 4.0;

  bool m_control;
  std::vector<Snap> m_points;
  // Each placed point's tangent drag (mitcad#2627): from the point to the
  // handle's tip, none for an automatic tangent.
  std::vector<std::optional<V2>> m_drags;
  // The press that placed the last point is held, and whether it drags.
  bool m_pressing = false;
  bool m_tangentDrag = false;
  QPointF m_pressScreen;
  Snap m_snap;
  bool m_closing = false;
};

// ---------------------------------------------------------------------------
// Point and text

class PointTool : public SketchTool {
public:
  using SketchTool::SketchTool;

  ~PointTool() override {
    // The preview ends with the tool (mitcad#4539).
    if (m_preview) {
      qDebug().noquote() << QStringLiteral("Point preview: none");
    }
  }

  QString name() const override { return QObject::tr("Point"); }
  void start() override { m_c.hint(QObject::tr("Point: click where it goes.")); }

  // The point a click would place, under the pointer (mitcad#4539): in
  // the drawing tools' pending-point style, at the snapped place, beside
  // the snap's marker; none where a click adds nothing and while the
  // pointer is out of the view.
  void paint(ToolPreview& preview) const override {
    if (m_preview && m_c.cursorInView()) {
      preview.points.push_back(*m_preview);
    }
  }

  void move(const Snap& snap) override {
    showPreview(m_c.cursorInView() ? placedAt(snap) : std::nullopt);
    // The hint says what a body snap does; the marker is a point's or a
    // midpoint's.
    const QString onBody =
        body(snap) ? QStringLiteral("%1 %2").arg(static_cast<int>(snap.kind)).arg(snap.bodyItem.source) : QString();
    if (onBody == m_onBody) {
      return;
    }
    m_onBody = onBody;
    if (snap.kind == Snap::Kind::BodyVertex) {
      m_c.hint(QObject::tr("Point: on the body's corner; placing it projects the corner into the sketch (linked)."));
    } else if (snap.kind == Snap::Kind::BodyMidpoint) {
      m_c.hint(QObject::tr("Point: at the middle of the body's edge; placing it projects the edge into the sketch "
                           "(linked)."));
    } else if (snap.kind == Snap::Kind::BodyOnEdge) {
      m_c.hint(QObject::tr("Point: on the body's edge; placing it projects the edge into the sketch (linked)."));
    } else if (snap.kind == Snap::Kind::BodyEdgeCenter) {
      m_c.hint(QObject::tr("Point: at the center of the body's round edge; placing it projects the edge into the "
                           "sketch (linked)."));
    } else if (snap.onSection()) {
      m_c.hint(QObject::tr("Point: where the sketch plane cuts the body; placing it adds the face's section curves "
                           "to the sketch (linked)."));
    } else {
      start();
    }
  }

  void press(const Snap& snap) override {
    // The point is placed where the preview showed it; until the pointer
    // moves on, it is there and the preview is not (mitcad#4539).
    showPreview(std::nullopt);
    // While Add constraints while drawing is off (mitcad#4341, mitcad#4465),
    // the sketch's fixed origin point is not "a point there already": a
    // click on it gives a free point at the origin, as a snap to the origin
    // does, unless the sketch has a free point there (pointInput).
    const bool atOrigin = snap.kind == Snap::Kind::Origin ||
                          (snap.sharesPoint() && !snap.point.isEmpty() && snap.point == m_c.model().originPoint());
    if (atOrigin && !addConstraintsWhileDrawing()) {
      SketchOp op(m_c);
      const QJsonValue there = op.pointInput(snap);
      if (there.isString()) {
        op.rollback();
        qDebug().noquote() << QStringLiteral("Point: %1 is at the origin already").arg(there.toString());
        return;
      }
      QJsonObject cmd = op.command(QStringLiteral("sketch.add_point"));
      cmd.insert(QStringLiteral("at"), there);
      QJsonObject result;
      if (!op.run(cmd, &result)) {
        refuse(m_c, op, name());
        return;
      }
      const QString point = entities(result).value(0);
      op.commit();
      qDebug().noquote() << QStringLiteral("Added point %1 at %2").arg(point, text(V2{0.0, 0.0}));
      return;
    }
    if (snap.atPoint()) {
      return; // a point is there already
    }
    // The origin is one fixed point of the sketch, made when something
    // first snaps there (mitcad#355): not a free point held on it. While
    // Add constraints while drawing is off (mitcad#4341), a free point
    // there, as below.
    if (snap.kind == Snap::Kind::Origin && addConstraintsWhileDrawing()) {
      if (!m_c.model().originPoint().isEmpty()) {
        return; // the origin's point is there already
      }
      SketchOp op(m_c);
      const QString point = op.pointInput(snap).toString();
      if (point.isEmpty()) {
        refuse(m_c, op, name());
        return;
      }
      op.commit();
      qDebug().noquote() << QStringLiteral("Added point %1 at %2").arg(point, text(snap.at));
      return;
    }
    // A point already on the projected corner: nothing to add, as at a
    // point of the sketch.
    if (snap.kind == Snap::Kind::BodyVertex) {
      if (const auto projected = existingProjection(m_c.model(), snap.bodyItem);
          projected && !coincidentPoint(m_c.model(), projected->point).isEmpty()) {
        qDebug().noquote() << QStringLiteral("Point: %1 is on %2 already")
                                  .arg(coincidentPoint(m_c.model(), projected->point), snap.bodyItem.describe());
        return;
      }
    }
    SketchOp op(m_c);
    // A body corner or edge is projected first (linked, or an existing
    // projection taken), then the point is added and held on it; while
    // Add constraints while drawing is off (mitcad#4341), only added there.
    ProjectedItem projected;
    const bool held = op.addsDrawingConstraints();
    if (body(snap) && held) {
      projected = op.projectBody(snap.bodyItem);
      if (projected.empty()) {
        refuse(m_c, op, name());
        return;
      }
    }
    QJsonObject cmd = op.command(QStringLiteral("sketch.add_point"));
    cmd.insert(QStringLiteral("at"), xy(snap.at));
    QJsonObject result;
    if (!op.run(cmd, &result)) {
      refuse(m_c, op, name());
      return;
    }
    const QString point = entities(result).value(0);
    op.constrain(point, snap);
    op.commit();
    qDebug().noquote() << QStringLiteral("Added point %1 at %2").arg(point, text(snap.at));
    if (!held) {
      return;
    }
    if (snap.kind == Snap::Kind::BodyVertex) {
      qDebug().noquote() << QStringLiteral("Point %1 coincident with %2, the projected corner %3")
                                .arg(point, projected.point, snap.bodyItem.source);
    } else if (snap.kind == Snap::Kind::BodyMidpoint) {
      qDebug().noquote() << QStringLiteral("Point %1 at the midpoint of %2, the projected edge %3")
                                .arg(point, projected.curve, snap.bodyItem.source);
    } else if (snap.kind == Snap::Kind::BodyOnEdge) {
      qDebug().noquote() << QStringLiteral("Point %1 on %2, the projected edge %3")
                                .arg(point, projected.curve, snap.bodyItem.source);
    } else if (snap.kind == Snap::Kind::BodyEdgeCenter || snap.onSection()) {
      // At the centre of a round body edge, or where the plane cuts a body
      // (mitcad#2324): what holds it, logged by SketchOp::constrain.
      qDebug().noquote() << QStringLiteral("Point %1 at %2 of %3").arg(point, snap.describe(), projected.curve);
    }
  }

private:
  static bool body(const Snap& snap) { return snap.onBody(); }

  // Where a click at `snap` places a point, as press() decides it; none
  // where it adds nothing (a point there already, the origin's point made,
  // a point on the projected corner already).
  std::optional<V2> placedAt(const Snap& snap) const {
    const SketchModel& model = m_c.model();
    const bool atOrigin = snap.kind == Snap::Kind::Origin ||
                          (snap.sharesPoint() && !snap.point.isEmpty() && snap.point == model.originPoint());
    if (atOrigin && !addConstraintsWhileDrawing()) {
      // A free point at the origin, unless the sketch has one there
      // (SketchOp::pointInput).
      for (const PointData& p : model.points) {
        if (!p.fixed && !p.reference && p.axis.isEmpty() && dist(p.at, V2{0.0, 0.0}) < 1e-9 &&
            !model.convertible(p.id)) {
          return std::nullopt;
        }
      }
      return V2{0.0, 0.0};
    }
    if (snap.atPoint()) {
      return std::nullopt;
    }
    if (snap.kind == Snap::Kind::Origin && !model.originPoint().isEmpty()) {
      return std::nullopt; // the origin's point is there already
    }
    if (snap.kind == Snap::Kind::BodyVertex) {
      if (const auto projected = existingProjection(model, snap.bodyItem);
          projected && !coincidentPoint(model, projected->point).isEmpty()) {
        return std::nullopt;
      }
    }
    return snap.at;
  }

  // The preview point shown from now on; logged when it changes, for the
  // UI tests ("Point preview at (x, y)", "Point preview: none"), also
  // where the view never paints.
  void showPreview(const std::optional<V2>& at) {
    const bool same = at.has_value() == m_preview.has_value() && (!at || dist(*at, *m_preview) == 0.0);
    m_preview = at;
    if (same) {
      return;
    }
    const QString logged = at ? QStringLiteral("Point preview at %1").arg(text(*at))
                              : QStringLiteral("Point preview: none");
    if (logged != m_loggedPreview) {
      m_loggedPreview = logged;
      qDebug().noquote() << logged;
    }
  }

  QString m_onBody;           // the body snap the hint is about
  std::optional<V2> m_preview; // the point a click would place (mitcad#4539)
  QString m_loggedPreview;
};

// Text: a click places a text that starts there; a drag draws its
// frame (a construction rectangle the text fills, its lines wrapped to the
// frame's width, mitcad#2029). Its text and height are then typed in the
// view or in the tool's panel (`sketch.place_text`, mitcad#6990), which
// opens with all of Edit Text's settings: the two fields and the panel's
// Text and Height show the same. Enter or OK adds the text with all of
// them as one undo step; Esc or Cancel adds nothing. The tool then waits
// for the next text. Where no panel opens, Enter adds the text with the
// other settings at their defaults.
class TextTool : public SketchTool {
public:
  using SketchTool::SketchTool;

  QString name() const override { return QObject::tr("Text"); }
  void start() override {
    m_c.hint(QObject::tr("Text: click where the text starts, or drag its frame. Its settings then open in the panel."));
  }

  void move(const Snap& snap) override { m_cursor = snap.at; }

  // Its place, from the press that starts it (mitcad#5755); Enter commits.
  int pointsHeld() const override { return m_pressed || m_placed ? 1 : 0; }

  void press(const Snap& snap) override {
    if (m_placed) {
      return;
    }
    m_at = snap.at;
    m_atSnap = snap;
    m_cursor = snap.at;
    m_pressed = true;
  }

  void release(const Snap& snap) override {
    if (!m_pressed) {
      return;
    }
    m_pressed = false;
    // A drag of a few pixels or more is a frame.
    const V2 d = snap.at - m_at;
    m_framed = std::abs(d.x) > 6 * m_c.pixel() && std::abs(d.y) > 6 * m_c.pixel();
    m_diagonal = snap.at;
    m_diagonalSnap = snap;
    m_turn = 0.0;
    m_placed = true;
    m_c.setFields({{QStringLiteral("text"), QObject::tr("Text"), FieldSpec::Kind::Text},
                   FieldSpec(QStringLiteral("height"), QObject::tr("Height"), FieldSpec::Kind::Length).placingNothing()});
    m_c.setLive(QStringLiteral("height"), kDefaultHeight);
    m_shownHeight = m_c.fieldText(QStringLiteral("height"));
    m_panelText.clear();
    m_panelHeight = defaultHeightText();
    m_lineBreaks = false;
    prompt();
    m_c.setNewText(newText(m_at, m_diagonal, m_framed, kDefaultHeight));
    m_c.openToolPanel(QStringLiteral("sketch.place_text"));
  }

  // The panel opened: what was typed in the view meanwhile goes into it.
  void panelOpened() override {
    m_panel = true;
    fieldsEdited();
    prompt();
  }

  // The view's fields into the panel's Text and Height.
  void fieldsEdited() override {
    if (!m_panel) {
      return;
    }
    QString content = m_c.fieldText(QStringLiteral("text"));
    if (m_lineBreaks) {
      content.replace(kLineBreak, QLatin1Char('\n'));
    }
    if (content != m_panelText) {
      m_panelText = content;
      m_c.host().setToolPanelInput(QStringLiteral("content"), content);
    }
    // Nothing typed is the default height, exactly.
    QString height = m_c.fieldText(QStringLiteral("height")).trimmed();
    if (height.isEmpty() || height == m_shownHeight) {
      height = defaultHeightText();
    }
    if (height != m_panelHeight) {
      m_panelHeight = height;
      m_c.host().setToolPanelInput(QStringLiteral("height"), height);
    }
  }

  // The panel's Text and Height into the view's fields, and its Angle into
  // the frame drawn. What came from the fields is known already.
  void panelEdited(const QString& input, const QString& text, double value) override {
    if (input == QStringLiteral("content")) {
      if (text == m_panelText) {
        return;
      }
      m_panelText = text;
      // The view's field has one line: a line break shows as its sign.
      m_lineBreaks = text.contains(QLatin1Char('\n'));
      m_c.setFieldText(QStringLiteral("text"), QString(text).replace(QLatin1Char('\n'), kLineBreak));
    } else if (input == QStringLiteral("height")) {
      if (text == m_panelHeight) {
        return;
      }
      m_panelHeight = text;
      m_c.setFieldText(QStringLiteral("height"), text);
    } else if (input == QStringLiteral("angle") && std::isfinite(value)) {
      m_turn = value;
    }
  }

  void panelEnded(bool committed) override {
    m_panel = false;
    const std::optional<NewText> placed = m_c.takeNewText();
    m_placed = false;
    m_c.clearFields();
    if (!committed || !placed) {
      start();
      return;
    }
    // The step OK kept, and the holds of the frame's corners with it.
    SketchOp op(m_c);
    op.continueLast();
    added(op, placed->answer);
  }

  bool confirm() override {
    if (!m_placed) {
      return false;
    }
    if (m_panel) {
      return true; // the panel's OK adds it
    }
    const QString content = m_c.fieldText(QStringLiteral("text"));
    if (content.trimmed().isEmpty()) {
      m_c.hint(QObject::tr("Text: type the text first."));
      return true;
    }
    const double height = m_c.fieldValue(QStringLiteral("height")).value_or(kDefaultHeight);
    SketchOp op(m_c);
    QJsonObject cmd = op.command(QStringLiteral("sketch.add_text"));
    cmd.insert(QStringLiteral("text"), content);
    // A frame's text at its top, wrapped to its width (mitcad#2029); a
    // click's at its point.
    insertNewTextPlace(cmd, m_at, m_diagonal, m_framed);
    // The typed Height as its expression, so that a parameter or a formula
    // stays with the text (mitcad#4328); the default without one.
    const QString heightExpression = m_c.fieldExpression(QStringLiteral("height"));
    if (!m_c.typed(QStringLiteral("height")) || heightExpression.trimmed().isEmpty()) {
      cmd.insert(QStringLiteral("height"), height);
    } else {
      cmd.insert(QStringLiteral("height"), heightExpression);
    }
    QJsonObject result;
    m_placed = false;
    m_c.takeNewText(); // no panel opens for it any more
    m_c.clearFields();
    if (!op.run(cmd, &result)) {
      refuse(m_c, op, name());
      return true;
    }
    added(op, result);
    return true;
  }

  bool cancel() override {
    if (m_panel || (!m_placed && !m_pressed)) {
      return false; // the panel's Cancel is its own
    }
    m_placed = false;
    m_pressed = false;
    m_c.takeNewText();
    m_c.clearFields();
    return true;
  }

  void paint(ToolPreview& preview) const override {
    if (!m_placed && !m_pressed) {
      return;
    }
    preview.points.push_back(m_at);
    if (m_placed) {
      const double height = m_c.fieldValue(QStringLiteral("height")).value_or(kDefaultHeight);
      fieldLength(preview, m_c, QStringLiteral("height"), m_at, m_at + V2{0, height}, 68.0);
    }
    if (m_pressed || m_framed) {
      const std::array<V2, 4> corners = frameCorners(m_at, m_pressed ? m_cursor : m_diagonal, m_pressed ? 0.0 : m_turn);
      preview.add(std::vector<V2>(corners.begin(), corners.end()), ToolPreview::Style::Construction, true);
    }
  }

private:
  static constexpr double kDefaultHeight = 5.0; // mm
  static constexpr QChar kLineBreak{u'\u21B5'}; // the sign of a line break

  void prompt() {
    m_c.hint(m_panel ? QObject::tr("Text: type the text (Tab: height), choose its settings in the panel, and press "
                                   "Enter.")
                     : QObject::tr("Text: type the text (Tab: height) and press Enter."));
  }

  // The default height as the panel's Height shows it, in the design's unit.
  QString defaultHeightText() const { return QString::number(kDefaultHeight / m_c.lengthScale(), 'g', 12); }

  // Ends the step that added the text (`result`: the model's answer).
  void added(SketchOp& op, const QJsonObject& result) {
    if (m_framed) {
      // The frame's corners where they were dropped on a point or a curve
      // are held there, as a drawing tool's points (mitcad#1645), but for
      // one the panel's Angle turned away. A text without a frame has no
      // point at its place to hold.
      for (const Snap* dropped : {&m_atSnap, &m_diagonalSnap}) {
        const QString held = holdPoint(op, result, dropped->at, *dropped, false);
        if (!held.isEmpty()) {
          // For UI tests.
          qDebug().noquote() << QStringLiteral("Text frame corner %1 dropped on %2").arg(held, dropped->describe());
        }
      }
    }
    const QString id = made(result).value(0);
    const TextData* data = op.model().text(id);
    // One log line: its line breaks as \n.
    const QString content =
        data != nullptr ? QString(data->text).replace(QLatin1Char('\n'), QStringLiteral("\\n")) : QString();
    op.commit();
    qDebug().noquote() << QStringLiteral("Added text %1 \"%2\" %3 %4")
                              .arg(id, content,
                                   m_framed ? QStringLiteral("in a frame from") : QStringLiteral("at"),
                                   m_framed ? text(m_at) + QStringLiteral(" to ") + text(m_diagonal) : text(m_at));
    m_c.hint(QObject::tr("Text: click where the next text starts, or drag its frame."));
  }

  V2 m_at;
  V2 m_diagonal;
  // Where the press and the release snapped, for the frame's corners.
  Snap m_atSnap;
  Snap m_diagonalSnap;
  V2 m_cursor;
  bool m_pressed = false;
  bool m_framed = false;
  bool m_placed = false;
  // Its panel (mitcad#6990): open, the text and the height it has as last
  // told either way, the Height the view showed untyped, whether the view's
  // text stands for several lines, and the panel's Angle (radians).
  bool m_panel = false;
  QString m_panelText;
  QString m_panelHeight;
  QString m_shownHeight;
  bool m_lineBreaks = false;
  double m_turn = 0.0;
};

// ---------------------------------------------------------------------------
// Printable Circle (mitcad#3791)

// A circle with a pointed cap, the profile of a hole printed lying down:
// placed as Center Diameter Circle is (the center, then a point on the
// circle or a typed Diameter), with a Cap Angle field, the angle between
// the two flanks at the tip (90 degrees at first, then the last one used),
// and a Rotation field (mitcad#5821), the tip's direction counter-clockwise
// from the sketch's +Y (0 at the start of every placement). The model's
// `sketch.printable_circle` makes the major arc, the two tangent flanks,
// the construction axis to the tip, held in its direction (Vertical,
// Horizontal or an angle from the sketch's y axis), and the driving
// Diameter and Cap Angle dimensions; it refuses a value that makes no
// shape before adding anything.
class PrintableCircleTool : public StepTool {
public:
  using StepTool::StepTool;

  bool usesConstruction() const override { return true; }

  QString name() const override { return QObject::tr("Printable Circle"); }

  void paint(ToolPreview& preview) const override {
    if (clicked() == 0) {
      return;
    }
    const V2 center = click(0);
    const V2 p = cursor();
    const double r = dist(center, p);
    if (r <= 0.0) {
      return;
    }
    preview.line(center, p, Style::Guide);
    fieldRadius(preview, m_c, QStringLiteral("diameter"), center, r, p - center, true);
    const double angle = capAngle();
    if (!(angle > 0.0 && angle < kPi)) {
      // No cap fits: the circle only, as a guide.
      preview.curve(Curve2::circle(center, r), step(), Style::Guide);
      return;
    }
    const Cap cap = capPoints(center, r, angle, rotation());
    preview.curve(Curve2::arc(center, r, angleOf(cap.left - center), angleOf(cap.right - center)), step());
    preview.line(cap.tip, cap.right);
    preview.line(cap.tip, cap.left);
    preview.line(center, cap.tip, Style::Construction);
    fieldAngle(preview, m_c, cap.tip, cap.right - cap.tip, cap.left - cap.tip, dist(cap.tip, cap.right) * 0.65);
    // The Rotation's cue: the sketch's +Y from the centre as a guide and
    // the angle from it to the axis, at the centre, apart from the cap
    // angle's at the tip. Along +Y or -Y it has no angle to show.
    const double reach = dist(center, cap.tip);
    const V2 up{0.0, 1.0};
    if (std::abs(cross(up, cap.tip - center)) >= 1e-9 * reach) {
      preview.line(center, center + up * reach, Style::Guide);
      fieldAngle(preview, m_c, center, up, cap.tip - center, reach * 0.5, "rotation");
    }
  }

protected:
  int clicks() const override { return 2; }

  QString prompt(int clicked) const override {
    return clicked == 0 ? QObject::tr("Printable Circle: click the center; the cap points along the sketch's +Y "
                                      "unless a rotation is typed.")
                        : QObject::tr("Printable Circle: click a point on the circle, or type the diameter "
                                      "(Tab: cap angle, then rotation, counter-clockwise from the sketch's +Y).");
  }

  QVector<FieldSpec> fields(int clicked) const override {
    if (clicked == 0) {
      return {};
    }
    return {{QStringLiteral("diameter"), QObject::tr("Diameter"), FieldSpec::Kind::Length, 0.0, true},
            FieldSpec(QStringLiteral("angle"), QObject::tr("Cap Angle"), FieldSpec::Kind::Angle, 0.0, true)
                .placingNothing(),
            FieldSpec(QStringLiteral("rotation"), QObject::tr("Rotation"), FieldSpec::Kind::Angle).placingNothing()};
  }

  V2 cursor() const override {
    V2 p = m_snap.at;
    if (clicked() == 1) {
      if (const auto d = m_c.fieldValue(QStringLiteral("diameter"))) {
        p = click(0) + unit(p - click(0)) * (*d / 2.0);
      }
    }
    return p;
  }

  void live() override {
    if (clicked() == 1) {
      m_c.setLive(QStringLiteral("diameter"), 2.0 * dist(click(0), cursor()));
      m_c.setLive(QStringLiteral("angle"), m_angle);
      m_c.setLive(QStringLiteral("rotation"), 0.0);
    }
  }

  // The cap angle in radians: the typed one, else the last one used.
  double capAngle() const { return m_c.fieldValue(QStringLiteral("angle")).value_or(m_angle); }

  // The rotation in radians, counter-clockwise from the sketch's +Y: the
  // typed one, else none.
  double rotation() const {
    const double turn = m_c.fieldValue(QStringLiteral("rotation")).value_or(0.0);
    return std::isfinite(turn) ? turn : 0.0;
  }

  // The tip and the tangent points on the right and the left of the
  // centre `center` for the radius `r`, the cap angle `angle` and the
  // rotation `turn` (radians): the upright shape turned about the centre,
  // as the model's `rotated_printable_points` places them.
  struct Cap {
    V2 tip;
    V2 right;
    V2 left;
  };
  static Cap capPoints(const V2& center, double r, double angle, double turn) {
    const double half = angle / 2.0;
    const double s = std::sin(turn);
    const double c = std::cos(turn);
    const auto turned = [&](const V2& v) { return center + V2{v.x * c - v.y * s, v.x * s + v.y * c}; };
    return {turned(V2{0.0, r / std::sin(half)}), turned(V2{r * std::cos(half), r * std::sin(half)}),
            turned(V2{-r * std::cos(half), r * std::sin(half)})};
  }

  void commit() override {
    const double r = dist(click(0), click(1));
    if (r <= 0.0) {
      return;
    }
    SketchOp op(m_c);
    QJsonObject cmd = op.command(QStringLiteral("sketch.printable_circle"));
    // The centre: an existing point it snapped onto is the centre.
    cmd.insert(QStringLiteral("center"), op.pointInput(snapOf(0)));
    cmd.insert(QStringLiteral("diameter"), m_c.typed(QStringLiteral("diameter"))
                                               ? QJsonValue(m_c.fieldExpression(QStringLiteral("diameter")))
                                               : QJsonValue(2.0 * r));
    cmd.insert(QStringLiteral("cap_angle"), m_c.typed(QStringLiteral("angle"))
                                                ? QJsonValue(m_c.fieldExpression(QStringLiteral("angle")))
                                                : QJsonValue(m_angle));
    // The rotation only when typed: without it the tip points along +Y, as
    // before (mitcad#5821).
    const bool turned = m_c.typed(QStringLiteral("rotation"));
    if (turned) {
      cmd.insert(QStringLiteral("rotation"), m_c.fieldExpression(QStringLiteral("rotation")));
    }
    cmd.insert(QStringLiteral("construction"), m_c.construction());
    // The tip as the preview showed it, for the log.
    const double turn = rotation();
    const V2 tip = capPoints(click(0), r, capAngle(), turn).tip;
    QJsonObject result;
    if (!op.run(cmd, &result)) {
      refuse(m_c, op, name());
      return;
    }
    const QStringList outline = made(result);
    QString center;
    if (const CurveData* arc = op.model().curve(outline.value(0))) {
      center = arc->center;
    }
    // A centre that snapped onto geometry without being a point there is
    // held where it snapped, as Center Diameter Circle's is.
    if (!center.isEmpty() && !shares(snapOf(0))) {
      op.constrain(center, snapOf(0));
    }
    op.commit();
    // The next one starts with this cap angle.
    m_angle = capAngle();
    qDebug().noquote() << QStringLiteral("Added printable circle, diameter %1 mm, cap angle %2 deg at (%3, %4) [%5]%6")
                              .arg(2.0 * r, 0, 'g', 10)
                              .arg(m_angle * 180.0 / kPi, 0, 'g', 10)
                              .arg(click(0).x, 0, 'g', 10)
                              .arg(click(0).y, 0, 'g', 10)
                              .arg(outline.join(QStringLiteral(", ")),
                                   m_c.construction() ? QStringLiteral(", construction") : QString());
    // For UI tests: the rotation and the previewed tip, which the test
    // compares with the solved one (mitcad#5821).
    qDebug().noquote() << QStringLiteral("Printable circle rotation %1 deg%2, tip at (%3, %4)")
                              .arg(turn * 180.0 / kPi, 0, 'g', 10)
                              .arg(turned ? QString() : QStringLiteral(" (none typed)"))
                              .arg(tip.x, 0, 'g', 10)
                              .arg(tip.y, 0, 'g', 10);
  }

private:
  // The cap angle while none is typed, radians.
  double m_angle = kPi / 2.0;
};

} // namespace

std::unique_ptr<SketchTool> lineTool(SketchController& c) { return std::make_unique<LineTool>(c); }

std::unique_ptr<SketchTool> midpointLineTool(SketchController& c) { return std::make_unique<MidpointLineTool>(c); }

std::unique_ptr<SketchTool> rectangleTool(SketchController& c, const QString& mode) {
  return std::make_unique<RectangleTool>(c, mode);
}

std::unique_ptr<SketchTool> roundedRectangleTool(SketchController& c, const QString& mode) {
  return std::make_unique<RectangleTool>(c, mode, true);
}

std::unique_ptr<SketchTool> circleTool(SketchController& c, const QString& mode) {
  return std::make_unique<CircleTool>(c, mode);
}

std::unique_ptr<SketchTool> arcTool(SketchController& c, const QString& mode) {
  return std::make_unique<ArcTool>(c, mode);
}

std::unique_ptr<SketchTool> polygonTool(SketchController& c, const QString& mode) {
  return std::make_unique<PolygonTool>(c, mode);
}

std::unique_ptr<SketchTool> slotTool(SketchController& c, const QString& mode) {
  return std::make_unique<SlotTool>(c, mode);
}

std::unique_ptr<SketchTool> ellipseTool(SketchController& c) { return std::make_unique<EllipseTool>(c); }
std::unique_ptr<SketchTool> conicTool(SketchController& c) { return std::make_unique<ConicTool>(c); }

QJsonValue conicRhoValue(const QString& text) {
  bool number = false;
  const double value = QString(text).replace(QLatin1Char(','), QLatin1Char('.')).trimmed().toDouble(&number);
  return number ? QJsonValue(value) : QJsonValue(text.trimmed());
}

std::unique_ptr<SketchTool> splineTool(SketchController& c, bool controlPoints) {
  return std::make_unique<SplineTool>(c, controlPoints);
}

std::unique_ptr<SketchTool> pointTool(SketchController& c) { return std::make_unique<PointTool>(c); }

std::unique_ptr<SketchTool> textTool(SketchController& c) { return std::make_unique<TextTool>(c); }

std::unique_ptr<SketchTool> printableCircleTool(SketchController& c) {
  return std::make_unique<PrintableCircleTool>(c);
}

} // namespace mitcad::sketch
