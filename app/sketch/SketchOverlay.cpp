// SPDX-License-Identifier: MIT
#include "SketchOverlay.hpp"

#include "../OcctViewer.hpp"

#include <algorithm>
#include <cmath>
#include <cstddef>
#include <limits>
#include <map>
#include <utility>
#include <vector>

#include <QDebug>
#include <QFontMetricsF>
#include <QJsonArray>
#include <QPaintDevice>
#include <QPainter>
#include <QPainterPath>
#include <QRegularExpression>
#include <QSet>
#include <QWindow>

#include "ConstraintSymbolStrokes.hpp"
#include "DimensionReach.hpp"
#include "FieldClearance.hpp"
#include "GlyphRows.hpp"
#include "PointMarkers.hpp"
#include "SketchController.hpp"
#include "SketchLengthText.hpp"
#include "SketchPreferences.hpp"
#include "SketchReadouts.hpp"
#include "SketchTool.hpp"
#include "SnapMarkers.hpp"
#include "SymbolFilter.hpp"
#include "SymbolHover.hpp"
#include "../framework/Cursors.hpp"
#include "../framework/Diagnostics.hpp"
#include "../framework/GlassCard.hpp"
#include "../framework/TestSync.hpp"
#include "../framework/Theme.hpp"
#include "../framework/UiSizes.hpp"
#include "../view/ConstrainedCurveLook.hpp"
#include "../view/PlaneAndConstructionColors.hpp"
#include "../view/ProjectedCurveWidth.hpp"
#include "../view/SelectionLook.hpp"
#include "../view/SketchDashes.hpp"
#include "../view/ViewPaintLayer.hpp"

namespace mitcad::sketch {
namespace {

// The sketch's roles of the role table (mitcad#1041), one value for the 3D
// view and this overlay; selection and hover as everywhere.
QColor sketchRole(ColorRole role, bool dark = false) { return viewColor(role, dark); }

// What a body hides of the edited sketch (mitcad#1762): its dimensions
// and constraint symbols drawn at about a third of their opacity, as the
// view draws its curves and points; an item found behind a body is found
// again where it moved this many pixels.
constexpr double kThroughOpacity = 0.35;
constexpr double kSightMovePixels = 2.0;

const QColor kDimensionColor = sketchRole(ColorRole::SketchDimension);
const QColor kDrivenColor = sketchRole(ColorRole::SketchDriven);
// The lines of the two above on a dark background; their values in their
// boxes are DimensionLabelLook's.
const QColor kDimensionColorDark = sketchRole(ColorRole::SketchDimension, true);
const QColor kDrivenColorDark = sketchRole(ColorRole::SketchDriven, true);
// Inactive constraints and dimensions (mitcad#721): pink, apart from the
// conflict red and the driven grey; the lines lighter on a dark background.
const QColor kInactiveColor = sketchRole(ColorRole::SketchInactive);
const QColor kInactiveColorDark = sketchRole(ColorRole::SketchInactive, true);
const QColor kInactiveFill = sketchRole(ColorRole::SketchInactiveFill);
// The selection's: Preferences › Display › Selection color (mitcad#1803),
// the selection role's blue by default.
QColor selectedColor() { return selectionColor(); }
// The hover's: Preferences › Display › Hover color (mitcad#3270), the
// hover role's by default.
QColor hoveredColor() { return hoverColor(); }
const QColor kPreviewColor = sketchRole(ColorRole::SketchPreview);
// The construction preview: Preferences › Sketch › Construction curve color
// (mitcad#4680), the SketchConstruction orange by default.
QColor constructionPreview() { return constructionCurveColor(); }
const QColor kRemoveColor = sketchRole(ColorRole::SketchTrim);
const QColor kGuideColor = sketchRole(ColorRole::SketchGuide);
const QColor kSnapColor = sketchRole(ColorRole::Handle);
const QColor kPickColor = sketchRole(ColorRole::SketchPicked);
// The sketch's axes and origin (mitcad#254): the origin axes' colour, the
// lines across the view half transparent, light enough on any background.
const QColor kAxisColor = sketchRole(ColorRole::SketchAxis);
const QColor kAxisLineColor = [] {
  QColor line = sketchRole(ColorRole::SketchAxis);
  line.setAlpha(0x90);
  return line;
}();
// The ink and the boxes of labels over the view, and the free blue of a
// sketch text's words. The readouts at the lower corner (the solve
// status, the pointer's place, the view's size) take the app theme's
// colors instead (SketchReadouts.hpp, mitcad#4493).
const QColor kInk = sketchRole(ColorRole::ViewInk);
const QColor kStatusFree = sketchRole(ColorRole::SketchPreview);
// The constraints and dimensions that block a refused edit, and the curves
// and points they are on (mitcad#1566): the error's lines and fill.
const QColor kConflictColor = themeColor(ColorRole::ErrorBorder, false);
const QColor kConflictFill = themeColor(ColorRole::ErrorFill, false);

// A label's light box, `alpha` opaque.
QColor labelBox(int alpha) {
  QColor box = sketchRole(ColorRole::Surface);
  box.setAlpha(alpha);
  return box;
}
// A sketch origin this near the design's (mm) is the design's.
constexpr double kOriginTolerance = 1e-6;

// Where the sketch's badge with the pointer's place above it (`block`)
// goes in the Floating layout (mitcad#1756): clear of the cards and rows
// floating over the view (`covered`, OcctViewer::coveredRects) with a gap,
// within `free`, as the version watermark keeps clear of them. A card
// along the left edge in its way (the Browser's) puts it right of the
// card, where the view has the room; anything else in its way (the
// navigation bar, the status pill), or a left card too wide to pass, puts
// it above. With no room clear of them it stays where it was.
QRectF clearOfCards(QRectF block, const QRectF& free, const std::vector<QRect>& covered) {
  constexpr qreal kGap = 8.0;
  const QRectF start = block;
  for (int step = 0; step < 16 && free.contains(block); ++step) {
    const QRectF around = block.adjusted(-kGap, -kGap, kGap, kGap);
    const auto hit = std::find_if(covered.begin(), covered.end(),
                                  [&around](const QRect& card) { return QRectF(card).intersects(around); });
    if (hit == covered.end()) {
      return block;
    }
    const QRectF card(*hit);
    if (card.left() <= block.left() && card.right() + kGap + block.width() <= free.right()) {
      block.moveLeft(card.right() + kGap);
    } else {
      block.moveBottom(card.top() - kGap);
    }
  }
  return start;
}

constexpr double kArrowLength = 8.0;

QRectF glyphRect(const QPointF& center) {
  return QRectF(center.x() - kGlyphSize / 2, center.y() - kGlyphSize / 2, kGlyphSize, kGlyphSize);
}

// The halo under the dimensions' lines and arrowheads (mitcad#633): 3 px
// under the 1 px lines, and a 2 px outline round the arrowheads. Thinner
// than the geometry's 6 px halo (mitcad#302), so that the dimensions stay
// lighter than the geometry.
constexpr double kDimensionHaloWidth = 3.0;
constexpr double kArrowHaloWidth = 2.0;

QPointF unitOf(const QPointF& p) {
  const double n = std::hypot(p.x(), p.y());
  return n > 1e-12 ? QPointF(p.x() / n, p.y() / n) : QPointF(1, 0);
}

// The arrowhead with its tip at `tip`, pointing along `towards`.
QPolygonF arrowHead(const QPointF& tip, const QPointF& towards) {
  const QPointF dir = unitOf(towards);
  const QPointF side(-dir.y(), dir.x());
  QPolygonF head;
  head << tip << tip - dir * kArrowLength + side * (kArrowLength * 0.32)
       << tip - dir * kArrowLength - side * (kArrowLength * 0.32);
  return head;
}

// A dimension's lines and arrow tips moved by less than a device pixel so
// that the 1 px lines cover whole device pixels (mitcad#633). Painted
// anti-aliased at a whole pixel, a level line straddles two rows at half
// its tone and its 3 px halo spreads over four: the line blurs into its
// halo and shows in neither its own tone nor the halo's. Aligned, a level
// or upright line takes one row (two at a device pixel ratio of 2) between
// whole rows of its halo; the halo and the line get the same points, so
// the line stays in the halo's middle. Oblique lines are anti-aliased
// anyway and move by less than a pixel.
DimensionShape onDevicePixels(const DimensionShape& shape, const QPainter& painter) {
  const double ratio = painter.device() != nullptr ? painter.device()->devicePixelRatioF() : 1.0;
  // The line, `ratio` device pixels wide, from a whole device pixel.
  const auto aligned = [ratio](double v) {
    return (std::floor(v * ratio - ratio / 2.0 + 0.5) + ratio / 2.0) / ratio;
  };
  const auto point = [&aligned](const QPointF& p) { return QPointF(aligned(p.x()), aligned(p.y())); };
  DimensionShape out = shape;
  for (QLineF& line : out.lines) {
    line = QLineF(point(line.p1()), point(line.p2()));
  }
  for (auto& arrow : out.arrows) {
    arrow.first = point(arrow.first);
  }
  return out;
}

// The straight pieces a dimension's halo is painted along (mitcad#4948):
// its lines, its arcs' pieces and its arrowheads' outlines.
std::vector<QLineF> haloPieces(const DimensionShape& shape) {
  std::vector<QLineF> pieces(shape.lines.begin(), shape.lines.end());
  for (const QPolygonF& arc : shape.arcs) {
    appendPieces(pieces, arc);
  }
  for (const auto& [tip, towards] : shape.arrows) {
    appendPieces(pieces, arrowHead(tip, towards), true);
  }
  return pieces;
}

// The bounds of a dimension's halo, view pixels.
QRectF haloBounds(const DimensionShape& shape) {
  QRectF bounds;
  for (const QLineF& line : shape.lines) {
    bounds |= QRectF(line.p1(), line.p2()).normalized();
  }
  for (const QPolygonF& arc : shape.arcs) {
    bounds |= arc.boundingRect();
  }
  for (const auto& [tip, towards] : shape.arrows) {
    bounds |= arrowHead(tip, towards).boundingRect();
  }
  // A level or upright line has no area of its own; its halo has.
  const double grow = kDimensionHaloWidth / 2.0 + 1.0;
  return bounds.adjusted(-grow, -grow, grow, grow);
}

// The part of the line through `at` along `direction` (not zero) inside
// `area`, from its end against the direction to the other.
std::optional<QLineF> lineAcross(const QPointF& at, const QPointF& direction, const QRectF& area) {
  double low = -std::numeric_limits<double>::infinity();
  double high = std::numeric_limits<double>::infinity();
  const auto clip = [&low, &high](double from, double along, double first, double last) {
    if (std::abs(along) < 1e-12) {
      return from >= first && from <= last;
    }
    double t0 = (first - from) / along;
    double t1 = (last - from) / along;
    if (t0 > t1) {
      std::swap(t0, t1);
    }
    low = std::max(low, t0);
    high = std::min(high, t1);
    return low < high;
  };
  if (!clip(at.x(), direction.x(), area.left(), area.right()) ||
      !clip(at.y(), direction.y(), area.top(), area.bottom())) {
    return std::nullopt;
  }
  return QLineF(at + direction * low, at + direction * high);
}

// Points of a dimension's model geometry.
struct Resolver {
  const SketchModel& model;

  std::optional<V2> point(const QJsonObject& d, const char* key) const {
    return model.pointAt(d.value(QLatin1String(key)).toString());
  }
  const CurveData* curve(const QJsonObject& d, const char* key) const {
    return model.curve(d.value(QLatin1String(key)).toString());
  }
};

bool plainNumber(const QString& expression) {
  static const QRegularExpression number(
      QStringLiteral(R"(^\s*[-+]?(\d+\.?\d*|\.\d+)([eE][-+]?\d+)?\s*(mm|cm|m|um|in|ft|deg|rad|°)?\s*$)"));
  // A fractional inch literal is one number too (mitcad#3252): `1 5/8"`,
  // `1 5/8`, `5/8"`, `10' 2 1/2"`, `10'-2 1/2"`; a fraction without the
  // inch mark is a division.
  static const QRegularExpression fractional(QStringLiteral(
      R"re(^\s*[-+]?(\d+\s*'-?\s*)?(\d+\s+\d+/\d+|\d+/\d+\s*(?="|'')|\d+(\.\d*)?)\s*("|''|in)?\s*$)re"));
  return expression.isEmpty() || number.match(expression).hasMatch() || fractional.match(expression).hasMatch();
}

// The two points a linear dimension measures between, and its direction.
// `lineB`: the line `b` is the foot on, which may lie beyond its ends; the
// extension line then starts from the line's nearest end.
struct Linear {
  V2 a, b, u;
  const Curve2* lineB = nullptr;
};

// The line a dimension's extension line starts on: none for the line that
// stands for a sketch axis (mitcad#500), which is drawn across the view, so
// that the extension starts at the foot on it.
const Curve2* lineOf(const CurveData& line) { return line.axis.isEmpty() ? &line.curve : nullptr; }

// A tangent dimension to a circle's far side (mitcad#2451).
bool isFar(const DimensionData& d) { return d.json.value(QStringLiteral("side")).toString() == QStringLiteral("far"); }

std::optional<Linear> linearOf(const DimensionData& d, const SketchModel& model, const V2& text) {
  const Resolver r{model};
  const QString& t = d.type;
  if (t == QStringLiteral("distance") || t == QStringLiteral("horizontal_distance") ||
      t == QStringLiteral("vertical_distance")) {
    const auto a = r.point(d.json, "a");
    const auto b = r.point(d.json, "b");
    if (!a || !b) {
      return std::nullopt;
    }
    V2 u = unit(*b - *a);
    if (t == QStringLiteral("horizontal_distance")) {
      u = {1, 0};
    } else if (t == QStringLiteral("vertical_distance")) {
      u = {0, 1};
    }
    return Linear{*a, *b, u};
  }
  if (t == QStringLiteral("length")) {
    const CurveData* line = r.curve(d.json, "line");
    if (line == nullptr || !line->isLine()) {
      return std::nullopt;
    }
    return Linear{line->curve.a, line->curve.b, unit(line->curve.b - line->curve.a)};
  }
  if (t == QStringLiteral("point_line_distance")) {
    const auto p = r.point(d.json, "point");
    const CurveData* line = r.curve(d.json, "line");
    if (!p || line == nullptr || !line->isLine()) {
      return std::nullopt;
    }
    const V2 dir = unit(line->curve.b - line->curve.a);
    const V2 foot = line->curve.a + dir * dot(*p - line->curve.a, dir);
    const V2 u = dist(foot, *p) > 1e-9 ? unit(foot - *p) : perp(dir);
    return Linear{*p, foot, u, lineOf(*line)};
  }
  if (t == QStringLiteral("line_distance")) {
    const CurveData* a = r.curve(d.json, "a");
    const CurveData* b = r.curve(d.json, "b");
    if (a == nullptr || b == nullptr || !a->isLine() || !b->isLine()) {
      return std::nullopt;
    }
    const V2 p = a->curve.nearest(text);
    const V2 dir = unit(b->curve.b - b->curve.a);
    const V2 foot = b->curve.a + dir * dot(p - b->curve.a, dir);
    const V2 u = dist(foot, p) > 1e-9 ? unit(foot - p) : perp(dir);
    return Linear{p, foot, u, lineOf(*b)};
  }
  // An offset of an ellipse or a spline (mitcad#7206): across the gap where
  // the model puts it, from the source to the copy.
  if (d.isDerivedOffset()) {
    const QJsonArray from = d.json.value(QStringLiteral("from")).toArray();
    const QJsonArray to = d.json.value(QStringLiteral("to")).toArray();
    if (from.size() != 2 || to.size() != 2) {
      return std::nullopt;
    }
    const V2 a{from.at(0).toDouble(), from.at(1).toDouble()};
    const V2 b{to.at(0).toDouble(), to.at(1).toDouble()};
    return Linear{a, b, dist(a, b) > 1e-9 ? unit(b - a) : V2{1, 0}};
  }
  if (t == QStringLiteral("tangent_distance")) {
    const CurveData* circle = r.curve(d.json, "circle");
    const CurveData* line = r.curve(d.json, "line");
    if (circle == nullptr || line == nullptr || !circle->isCircular() || !line->isLine()) {
      return std::nullopt;
    }
    // From the circle's nearest point to the line, along the perpendicular;
    // far (mitcad#2451), from its farthest point.
    const V2 dir = unit(line->curve.b - line->curve.a);
    const V2 centre = circle->curve.center;
    const V2 foot = line->curve.a + dir * dot(centre - line->curve.a, dir);
    const V2 towards = dist(foot, centre) > 1e-9 ? unit(foot - centre) : perp(dir);
    double toSide = isFar(d) ? -circle->curve.radius : circle->curve.radius;
    // Inside (mitcad#3901), a line that cuts the circle: from the side of
    // the circle across the line, an arc's the side its middle is on (the
    // centre's own side once a depth past the radius took the centre
    // across), as the model measures it.
    if (d.json.value(QStringLiteral("side")).toString() == QStringLiteral("inside") && circle->isArc()) {
      const Curve2& arc = circle->curve;
      const V2 middle = centre + polar(arc.start + sweep(arc.start, arc.end) / 2.0, arc.radius);
      if (dot(middle - foot, towards) < 0.0) {
        toSide = -circle->curve.radius;
      }
    }
    return Linear{centre + towards * toSide, foot, towards, lineOf(*line)};
  }
  if (t == QStringLiteral("tangent_point_distance")) {
    // From the circle's side nearest the point (mitcad#1540), along the
    // line of the centre and the point; inside, from the point outwards.
    const CurveData* circle = r.curve(d.json, "circle");
    const auto p = r.point(d.json, "point");
    if (circle == nullptr || !circle->isCircular() || !p) {
      return std::nullopt;
    }
    const V2 centre = circle->curve.center;
    const V2 u = dist(*p, centre) > 1e-9 ? unit(*p - centre) : V2{1, 0};
    // Far (mitcad#2451): from the side away from the point.
    const double toSide = isFar(d) ? -circle->curve.radius : circle->curve.radius;
    return Linear{centre + u * toSide, *p, u};
  }
  if (t == QStringLiteral("tangent_circle_distance")) {
    // Between the nearest sides along the line of the centres (mitcad#1540):
    // outside, each side facing the other circle; inside, the inner
    // circle's far side and the outer circle beyond it.
    const CurveData* a = r.curve(d.json, "a");
    const CurveData* b = r.curve(d.json, "b");
    if (a == nullptr || b == nullptr || !a->isCircular() || !b->isCircular()) {
      return std::nullopt;
    }
    if (d.json.value(QStringLiteral("side")).toString() == QStringLiteral("inside")) {
      const CurveData* outer = a->curve.radius >= b->curve.radius ? a : b;
      const CurveData* inner = outer == a ? b : a;
      const V2 apart = inner->curve.center - outer->curve.center;
      const V2 u = norm(apart) > 1e-9 ? unit(apart)
                   : dist(text, outer->curve.center) > 1e-9 ? unit(text - outer->curve.center)
                                                             : V2{1, 0};
      return Linear{inner->curve.center + u * inner->curve.radius, outer->curve.center + u * outer->curve.radius,
                    u};
    }
    const V2 apart = b->curve.center - a->curve.center;
    const V2 u = norm(apart) > 1e-9 ? unit(apart) : V2{1, 0};
    // Far (mitcad#2451): between the outer tangents, each circle's side
    // away from the other; near_far: from `a`'s near side to `b`'s far one.
    const QString side = d.json.value(QStringLiteral("side")).toString();
    const bool farA = side == QStringLiteral("far");
    const bool farB = farA || side == QStringLiteral("near_far");
    return Linear{a->curve.center + u * (farA ? -a->curve.radius : a->curve.radius),
                  b->curve.center + u * (farB ? b->curve.radius : -b->curve.radius), u};
  }
  if (t == QStringLiteral("concentric_distance")) {
    // Between the rims along the radius toward the value (mitcad#445).
    const CurveData* a = r.curve(d.json, "a");
    const CurveData* b = r.curve(d.json, "b");
    if (a == nullptr || b == nullptr || !a->isCircular() || !b->isCircular()) {
      return std::nullopt;
    }
    const V2 centre = a->curve.center;
    const V2 u = dist(text, centre) > 1e-9 ? unit(text - centre) : V2{1, 0};
    return Linear{centre + u * a->curve.radius, b->curve.center + u * b->curve.radius, u};
  }
  if (t == QStringLiteral("linear_diameter")) {
    const CurveData* axis = r.curve(d.json, "axis");
    const QString entity = d.json.value(QStringLiteral("entity")).toString();
    if (axis == nullptr || !axis->isLine()) {
      return std::nullopt;
    }
    std::optional<V2> p = model.pointAt(entity);
    if (!p) {
      if (const CurveData* other = model.curve(entity); other != nullptr && other->isLine()) {
        p = other->curve.nearest(text);
      }
    }
    if (!p) {
      return std::nullopt;
    }
    const V2 dir = unit(axis->curve.b - axis->curve.a);
    const V2 foot = axis->curve.a + dir * dot(*p - axis->curve.a, dir);
    const V2 mirrored = foot * 2.0 - *p;
    const V2 u = dist(mirrored, *p) > 1e-9 ? unit(mirrored - *p) : perp(dir);
    return Linear{*p, mirrored, u};
  }
  // A spline's tangent handle (mitcad#3619): from its fit point to its tip.
  if (t == QStringLiteral("handle_length")) {
    const auto h = model.handle(d.json.value(QStringLiteral("handle")).toString());
    if (!h || dist(h->at, h->tip) <= 1e-12) {
      return std::nullopt;
    }
    return Linear{h->at, h->tip, unit(h->tip - h->at)};
  }
  // A control polygon segment (mitcad#4706): between its two control
  // points.
  if (t == QStringLiteral("segment_length")) {
    const auto s = model.segment(d.json.value(QStringLiteral("segment")).toString());
    if (!s || dist(s->from, s->to) <= 1e-12) {
      return std::nullopt;
    }
    return Linear{s->from, s->to, unit(s->to - s->from)};
  }
  if (t == QStringLiteral("spacing")) {
    // An equal spacing's common spacing (mitcad#221), drawn on its first
    // interval as the constraint measures it.
    const ConstraintData* k = model.constraint(d.json.value(QStringLiteral("constraint")).toString());
    if (k == nullptr || k->refs.size() < 2) {
      return std::nullopt;
    }
    const auto a = model.anchorAt(k->refs.at(0));
    const auto b = model.anchorAt(k->refs.at(1));
    if (!a || !b) {
      return std::nullopt;
    }
    const QString mode = k->json.value(QStringLiteral("mode")).toString();
    V2 u = dist(*a, *b) > 1e-9 ? unit(*b - *a) : V2{1, 0};
    if (mode == QStringLiteral("horizontal")) {
      u = {1, 0};
    } else if (mode == QStringLiteral("vertical")) {
      u = {0, 1};
    } else if (mode == QStringLiteral("along")) {
      const CurveData* line = model.curve(k->json.value(QStringLiteral("direction")).toString());
      if (line != nullptr && line->isLine()) {
        u = unit(line->curve.b - line->curve.a);
      }
    }
    return Linear{*a, *b, u};
  }
  return std::nullopt;
}

// Whether an angle dimension says which rays it measures; one stored
// without (before mitcad#296) measures the angle closer to its value.
bool hasSide(const DimensionData& d) {
  return d.json.contains(QStringLiteral("reverse_a")) || d.json.contains(QStringLiteral("reverse_b"));
}

// A curve's own length: exact for lines, circles and arcs, else that of
// its points (`sampled`, the length of curve.sample's polyline, fine
// enough for ellipses and splines).
double curveLength(const Curve2& curve, double sampled) {
  switch (curve.type) {
  case Curve2::Type::Line:
    return dist(curve.a, curve.b);
  case Curve2::Type::Circle:
  case Curve2::Type::Arc:
    return curve.radius * (curve.t1() - curve.t0());
  case Curve2::Type::Ellipse:
  case Curve2::Type::EllipticalArc:
  case Curve2::Type::Spline:
    break;
  }
  return sampled;
}

// The pieces of a dashed or dash-dot curve's highlight (mitcad#3076):
// `points` (curve.sample's, in sketch coordinates) cut as the view cuts the
// curve's line (view/SketchDashes.hpp: the same period, measured along the
// curve from the same place), so that the highlight's dashes cover the
// view's and its gaps are the view's gaps, whatever the camera does.
std::vector<std::vector<V2>> laidDashes(const Curve2& curve, const std::vector<V2>& points, Qt::PenStyle style,
                                        double period) {
  std::vector<std::vector<V2>> pieces;
  if (points.size() < 2) {
    return pieces;
  }
  std::vector<double> along(points.size(), 0.0);
  for (std::size_t i = 1; i < points.size(); ++i) {
    along[i] = along[i - 1] + dist(points[i - 1], points[i]);
  }
  scaleAlong(along, curveLength(curve, along.back()));
  // Closed where the view's edge is (its ends within OCCT's confusion
  // distance, 1e-7 mm).
  const bool closed = points.size() > 2 && dist(points.front(), points.back()) <= 1e-7;
  const SketchDash dash = style == Qt::DashDotLine ? SketchDash::DashDot : SketchDash::Dashed;
  cutAlong(
      points, along, sketchDashSpans(dash, along.back(), period, closed),
      [](const V2& a, const V2& b, double t) { return a + (b - a) * t; }, pieces);
  return pieces;
}

} // namespace

std::optional<AngleRays> angleRays(const DimensionData& d, const SketchModel& model, bool byValue) {
  const Resolver r{model};
  // From a spline's tangent handle (mitcad#3619), about its fit point, to
  // a line's direction (reversed with `reverse`) or another handle's.
  if (d.type == QStringLiteral("handle_angle")) {
    const auto h = model.handle(d.json.value(QStringLiteral("handle")).toString());
    if (!h || dist(h->at, h->tip) <= 1e-12) {
      return std::nullopt;
    }
    const QString to = d.json.value(QStringLiteral("to")).toString();
    std::optional<V2> direction;
    if (const auto other = model.handle(to); other && dist(other->at, other->tip) > 1e-12) {
      direction = unit(other->tip - other->at);
    } else {
      direction = model.lineDirection(to);
    }
    if (!direction) {
      return std::nullopt;
    }
    const double sign = d.json.value(QStringLiteral("reverse")).toBool() ? -1.0 : 1.0;
    return AngleRays{h->at, unit(h->tip - h->at), *direction * sign};
  }
  // From a control polygon segment (mitcad#4706), about its middle, to a
  // line's direction (reversed with `reverse`) or another segment's.
  if (d.type == QStringLiteral("segment_angle")) {
    const auto s = model.segment(d.json.value(QStringLiteral("segment")).toString());
    if (!s || dist(s->from, s->to) <= 1e-12) {
      return std::nullopt;
    }
    const QString to = d.json.value(QStringLiteral("to")).toString();
    std::optional<V2> direction;
    if (const auto other = model.segment(to); other && dist(other->from, other->to) > 1e-12) {
      direction = unit(other->to - other->from);
    } else {
      direction = model.lineDirection(to);
    }
    if (!direction) {
      return std::nullopt;
    }
    const double sign = d.json.value(QStringLiteral("reverse")).toBool() ? -1.0 : 1.0;
    return AngleRays{(s->from + s->to) / 2.0, unit(s->to - s->from), *direction * sign};
  }
  const CurveData* a = r.curve(d.json, "a");
  const CurveData* b = r.curve(d.json, "b");
  if (a == nullptr || b == nullptr || !a->isLine() || !b->isLine()) {
    return std::nullopt;
  }
  const V2 da = unit(a->curve.b - a->curve.a);
  const V2 db = unit(b->curve.b - b->curve.a);
  const double c = cross(da, db);
  if (std::abs(c) < 1e-9) {
    return std::nullopt;
  }
  const double t = cross(b->curve.a - a->curve.a, db) / c;
  const V2 corner = a->curve.a + da * t;
  if (hasSide(d)) {
    const double sa = d.json.value(QStringLiteral("reverse_a")).toBool() ? -1.0 : 1.0;
    const double sb = d.json.value(QStringLiteral("reverse_b")).toBool() ? -1.0 : 1.0;
    return AngleRays{corner, da * sa, db * sb};
  }
  if (!byValue) {
    return AngleRays{corner, da, db};
  }
  const double between = std::acos(std::clamp(dot(da, db), -1.0, 1.0));
  const bool supplement = std::abs(kPi - between - d.measured) < std::abs(between - d.measured);
  AngleRays rays{corner, da, supplement ? -db : db};
  if (d.text && dot(rays.da + rays.db, *d.text - corner) < 0.0) {
    rays.da = -rays.da;
    rays.db = -rays.db;
  }
  return rays;
}

std::optional<double> measure(const DimensionData& d, const SketchModel& model) {
  const Resolver r{model};
  const QString& t = d.type;
  if (const auto linear = linearOf(d, model, V2{})) {
    if (t == QStringLiteral("line_distance")) {
      const CurveData* a = r.curve(d.json, "a");
      const CurveData* b = r.curve(d.json, "b");
      const V2 dir = unit(b->curve.b - b->curve.a);
      return std::abs(cross(dir, a->curve.a - b->curve.a));
    }
    // A horizontal or vertical distance is shown as its size; the side its
    // point is on is the dimension's stored direction (mitcad#5804).
    return std::abs(dot(linear->b - linear->a, linear->u));
  }
  if (t == QStringLiteral("angle") || t == QStringLiteral("handle_angle") ||
      t == QStringLiteral("segment_angle")) {
    // As the model measures it: without a side, between the directions.
    if (const auto rays = angleRays(d, model, false)) {
      return std::acos(std::clamp(dot(rays->da, rays->db), -1.0, 1.0));
    }
    return std::nullopt;
  }
  if (t == QStringLiteral("radius") || t == QStringLiteral("diameter")) {
    const CurveData* c = r.curve(d.json, "curve");
    if (c == nullptr || !c->isCircular()) {
      return std::nullopt;
    }
    return t == QStringLiteral("radius") ? c->curve.radius : 2.0 * c->curve.radius;
  }
  if (t == QStringLiteral("arc_length")) {
    const CurveData* c = r.curve(d.json, "arc");
    if (c == nullptr || !c->isArc()) {
      return std::nullopt;
    }
    return c->curve.radius * sweep(c->curve.start, c->curve.end);
  }
  // An arc's sweep (mitcad#3389), counter-clockwise from its start.
  if (t == QStringLiteral("arc_angle")) {
    const CurveData* c = r.curve(d.json, "arc");
    if (c == nullptr || !c->isArc()) {
      return std::nullopt;
    }
    return sweep(c->curve.start, c->curve.end);
  }
  if (t == QStringLiteral("major_radius") || t == QStringLiteral("minor_radius")) {
    const CurveData* c = r.curve(d.json, "ellipse");
    if (c == nullptr || !c->isEllipse()) {
      return std::nullopt;
    }
    return t == QStringLiteral("major_radius") ? c->curve.radius : c->curve.minor;
  }
  return std::nullopt;
}

namespace {

// A dimension's value as most values draw in the view ("fx: Ø12.50"),
// in view pixels: the default places of circles' values keep this far
// apart (mitcad#1673).
constexpr double kValueWidth = 84.0;
constexpr double kValueHeight = 22.0;

// The full circle a radius or diameter dimension measures, if it does.
const CurveData* dimensionedCircle(const DimensionData& d, const Resolver& r) {
  if (d.type != QStringLiteral("radius") && d.type != QStringLiteral("diameter")) {
    return nullptr;
  }
  const CurveData* c = r.curve(d.json, "curve");
  return c != nullptr && c->isCircular() && !c->isArc() ? c : nullptr;
}

// The default place of a full circle's radius or diameter value
// (mitcad#1673): outside the circle at 45 degrees, unless another value
// already lies there in the view, a placed one's or the default one of a
// dimension of a circle with the same centre that comes before it (a
// concentric circle dimensioned before, a concentric distance). Then the
// first free place of 225, 135 and 315 degrees, and of the four further
// out; the first place when none is free.
V2 circleTextPosition(const DimensionData& d, const SketchModel& model, const Projection& projection) {
  const Resolver r{model};
  const CurveData* circle = dimensionedCircle(d, r);
  const double px = projection.pixel;
  const auto place = [px](const CurveData& c, int i) {
    static constexpr double kAngles[] = {kPi / 4.0, 5.0 * kPi / 4.0, 3.0 * kPi / 4.0, 7.0 * kPi / 4.0};
    return c.curve.center + polar(kAngles[i % 4], c.curve.radius + (26.0 + 30.0 * (i / 4)) * px);
  };
  if (circle == nullptr || !projection.toScreen) {
    return circle != nullptr ? place(*circle, 0) : V2{};
  }
  const V2 centre = circle->curve.center;
  const auto here = [&](const V2& p) { return dist(p, centre) <= 2.0 * px; };
  std::vector<QPointF> taken;
  for (const DimensionData& other : model.dimensions) {
    if (other.text && other.id != d.id) {
      taken.push_back(projection.toScreen(*other.text));
    }
  }
  const auto isFree = [&](const V2& p) {
    const QPointF at = projection.toScreen(p);
    return std::none_of(taken.begin(), taken.end(), [&at](const QPointF& value) {
      return std::abs(value.x() - at.x()) < kValueWidth && std::abs(value.y() - at.y()) < kValueHeight;
    });
  };
  const auto placed = [&](const CurveData& c) {
    for (int i = 0; i < 16; ++i) {
      if (const V2 p = place(c, i); isFree(p)) {
        return p;
      }
    }
    return place(c, 0);
  };
  // The dimensions before it, in order, each placed as it is drawn.
  for (const DimensionData& other : model.dimensions) {
    if (!d.id.isEmpty() && other.id == d.id) {
      break;
    }
    if (other.text) {
      continue;
    }
    if (other.type == QStringLiteral("concentric_distance")) {
      const CurveData* a = r.curve(other.json, "a");
      if (a != nullptr && a->isCircular() && here(a->curve.center)) {
        taken.push_back(projection.toScreen(defaultTextPosition(other, model, projection)));
      }
    } else if (const CurveData* c = dimensionedCircle(other, r); c != nullptr && here(c->curve.center)) {
      taken.push_back(projection.toScreen(placed(*c)));
    }
  }
  return placed(*circle);
}

} // namespace

V2 defaultTextPosition(const DimensionData& d, const SketchModel& model, const Projection& projection) {
  const Resolver r{model};
  const QString& t = d.type;
  const double pixel = projection.pixel;
  const double off = 26.0 * pixel;
  if (t == QStringLiteral("concentric_distance")) {
    // On the radius at 45 degrees, between the rims.
    const CurveData* a = r.curve(d.json, "a");
    const CurveData* b = r.curve(d.json, "b");
    if (a != nullptr && b != nullptr && a->isCircular() && b->isCircular()) {
      return a->curve.center + polar(kPi / 4.0, (a->curve.radius + b->curve.radius) / 2.0);
    }
  }
  if (const auto linear = linearOf(d, model, V2{})) {
    const V2 middle = (linear->a + linear->b) / 2.0;
    if (t == QStringLiteral("horizontal_distance")) {
      return {middle.x, std::max(linear->a.y, linear->b.y) + off};
    }
    if (t == QStringLiteral("vertical_distance")) {
      return {std::max(linear->a.x, linear->b.x) + off, middle.y};
    }
    V2 n = perp(linear->u);
    if (t == QStringLiteral("length") || t == QStringLiteral("distance")) {
      // Outside a closed shape is usually away from the sketch's middle.
      V2 centre;
      for (const PointData& p : model.points) {
        centre = centre + p.at;
      }
      if (!model.points.empty()) {
        centre = centre / static_cast<double>(model.points.size());
      }
      if (dot(middle - centre, n) < 0.0) {
        n = -n;
      }
      return middle + n * off;
    }
    return middle + n * off;
  }
  if (t == QStringLiteral("angle") || t == QStringLiteral("handle_angle") ||
      t == QStringLiteral("segment_angle")) {
    if (const auto rays = angleRays(d, model)) {
      return rays->corner + unit(rays->da + rays->db) * (60.0 * pixel);
    }
  }
  const CurveData* c = r.curve(d.json, t == QStringLiteral("arc_length") || t == QStringLiteral("arc_angle") ? "arc"
                                      : t.endsWith(QStringLiteral("radius")) &&
                                              t != QStringLiteral("radius")
                                          ? "ellipse"
                                          : "curve");
  if (c != nullptr) {
    if (c->isArc()) {
      const double middle = c->curve.start + sweep(c->curve.start, c->curve.end) / 2.0;
      // An arc's sweep (mitcad#3389) a value's width farther out, clear
      // of its radius's value there, which Center Point Arc adds with it.
      const double out = t == QStringLiteral("arc_angle") ? off + (kValueWidth + 8.0) * pixel : off;
      return c->curve.center + polar(middle, c->curve.radius + out);
    }
    if (c->isEllipse()) {
      const double angle = c->curve.rotation + (t == QStringLiteral("minor_radius") ? kPi / 2 : 0.0);
      const double length = t == QStringLiteral("minor_radius") ? c->curve.minor : c->curve.radius;
      return c->curve.center + polar(angle, length / 2.0) + perp(polar(angle)) * (14.0 * pixel);
    }
    if (dimensionedCircle(d, r) != nullptr) {
      return circleTextPosition(d, model, projection);
    }
    return c->curve.center + polar(kPi / 4.0, c->curve.radius + off);
  }
  return {};
}

DimensionShape dimensionShape(const DimensionData& d, const SketchModel& model,
                              const Projection& projection, const QString& text,
                              const std::optional<QRectF>& reach) {
  DimensionShape shape;
  shape.text = text;
  const double px = projection.pixel;
  const V2 at = d.text ? *d.text : defaultTextPosition(d, model, projection);
  const auto& S = projection.toScreen;
  shape.textAt = S(at);
  const Resolver r{model};
  const QString& t = d.type;

  const auto arrow = [&](const V2& tip, const V2& towards) {
    shape.arrows.emplace_back(S(tip), S(tip + towards * px) - S(tip));
  };
  // A polyline of sketch points in the view: on a sketch's curved face
  // (mitcad#1853) with points put between them, so that it bends with the
  // face as the sketch's curves do.
  const auto path = [&](const std::vector<V2>& points) {
    QPolygonF drawn;
    for (const V2& p : projection.bend > 0.0 ? densified(points, projection.bend) : points) {
      drawn << S(p);
    }
    return drawn;
  };
  // An extension or dimension line: straight on a plane, on a curved face
  // laid onto the face (one of the arcs).
  const auto segment = [&](const V2& from, const V2& to) {
    if (projection.bend > 0.0) {
      shape.arcs.push_back(path({from, to}));
    } else {
      shape.lines.emplace_back(S(from), S(to));
    }
  };
  // An arc dimension's arc about `center` at `radius` from `start` through
  // `span`, just drawn (the last of the arcs), run on from its nearer end
  // to a value placed beyond its sweep (arcRunOn, mitcad#4437), in the same
  // pen. Returns the arc with its run-on as one path in the view, along
  // which a value out of reach is drawn (mitcad#2809).
  const auto runOn = [&](const V2& center, double radius, double start, double span) {
    QPolygonF whole = shape.arcs.back();
    if (dist(at, center) <= 1e-9) {
      return whole;
    }
    const std::optional<ArcRunOn> run = arcRunOn(start, span, angleOf(at - center));
    if (!run) {
      return whole;
    }
    const auto points = [&](double from, double to) {
      const int n = std::max(2, static_cast<int>(std::ceil(std::abs(to - from) / (kPi / 64.0))));
      std::vector<V2> arc;
      for (int i = 0; i <= n; ++i) {
        arc.push_back(center + polar(from + (to - from) * i / n, radius));
      }
      return arc;
    };
    shape.arcs.push_back(path(points(run->from, run->to)));
    return path(run->atStart ? points(run->to, start + span) : points(start, run->to));
  };

  if (const auto linear = linearOf(d, model, at)) {
    const V2 u = linear->u;
    const V2 n = perp(u);
    const double s1 = dot(at - linear->a, n);
    const double s2 = dot(at - linear->b, n);
    const V2 d1 = linear->a + n * s1;
    const V2 d2 = linear->b + n * s2;
    const auto extension = [&](const V2& from, const V2& to) {
      const double s = dot(to - from, n);
      if (std::abs(s) < 3.0 * px) {
        return;
      }
      const double sign = s > 0 ? 1.0 : -1.0;
      segment(from + n * (sign * 3.0 * px), to + n * (sign * 5.0 * px));
    };
    extension(linear->a, d1);
    extension(linear->lineB != nullptr ? linear->lineB->nearest(d2) : linear->b, d2);
    segment(d1, d2);
    // A value placed beyond the ends gets the dimension line to it.
    const double along = dot(at - d1, unit(d2 - d1));
    const double length = dist(d1, d2);
    if (length > 1e-9) {
      const V2 dir = unit(d2 - d1);
      if (along < 0.0) {
        segment(d1 + dir * along, d1);
      } else if (along > length) {
        segment(d2, d1 + dir * along);
      }
      arrow(d1, -dir);
      arrow(d2, dir);
    }
    shape.valid = true;
    return shape;
  }
  if (t == QStringLiteral("angle") || t == QStringLiteral("handle_angle") ||
      t == QStringLiteral("segment_angle")) {
    const auto rays = angleRays(d, model);
    if (!rays) {
      return shape;
    }
    const double radius = std::max(dist(at, rays->corner), 12.0 * px);
    const double start = angleOf(rays->da);
    const double span = std::atan2(cross(rays->da, rays->db), dot(rays->da, rays->db));
    std::vector<V2> arc;
    for (int i = 0; i <= 32; ++i) {
      arc.push_back(rays->corner + polar(start + span * i / 32.0, radius));
    }
    shape.arcs.push_back(path(arc));
    // A value placed beyond the arrows gets the arc run on to it
    // (mitcad#4437).
    const QPolygonF along = runOn(rays->corner, radius, start, span);
    // A value placed out of the view while its arc crosses the view is
    // drawn on the arc's part in it (mitcad#2809), its run-on included;
    // the arc, its side and the placed value stay.
    if (reach) {
      if (const std::optional<QPointF> moved = valueInReach(along, shape.textAt, *reach)) {
        shape.textAt = *moved;
        shape.valueMoved = true;
      }
    }
    const double sign = span >= 0 ? 1.0 : -1.0;
    arrow(rays->corner + polar(start, radius), -perp(polar(start)) * sign);
    arrow(rays->corner + polar(start + span, radius), perp(polar(start + span)) * sign);
    // Extension lines from the lines to the arc where it lies beyond them;
    // a handle's (mitcad#3619) from its fit point.
    if (t == QStringLiteral("handle_angle")) {
      const auto h = model.handle(d.json.value(QStringLiteral("handle")).toString());
      if (h && dist(h->at, h->tip) < radius) {
        segment(h->tip, rays->corner + rays->da * (radius + 4.0 * px));
      }
      const CurveData* line = r.curve(d.json, "to");
      if (line != nullptr && line->isLine() && line->axis.isEmpty()) {
        const V2 end = rays->corner + rays->db * radius;
        if (line->curve.distanceTo(end) > 2.0 * px) {
          segment(line->curve.nearest(end), end + rays->db * (4.0 * px));
        }
      } else if (model.isHandle(d.json.value(QStringLiteral("to")).toString())) {
        segment(rays->corner, rays->corner + rays->db * (radius + 4.0 * px));
      }
      shape.valid = true;
      return shape;
    }
    // A control polygon segment's (mitcad#4706): the segment runs on past
    // its end where the arc lies beyond it; the other direction is drawn
    // from the segment's middle, as the segment lies elsewhere.
    if (t == QStringLiteral("segment_angle")) {
      const auto s = model.segment(d.json.value(QStringLiteral("segment")).toString());
      if (s && dist(s->from, s->to) / 2.0 < radius) {
        segment(s->to, rays->corner + rays->da * (radius + 4.0 * px));
      }
      segment(rays->corner, rays->corner + rays->db * (radius + 4.0 * px));
      shape.valid = true;
      return shape;
    }
    const CurveData* a = r.curve(d.json, "a");
    const CurveData* b = r.curve(d.json, "b");
    for (const auto& [line, dir] : {std::pair{a, rays->da}, std::pair{b, rays->db}}) {
      const V2 end = rays->corner + dir * radius;
      if (line->axis.isEmpty() && line->curve.distanceTo(end) > 2.0 * px) {
        segment(line->curve.nearest(end), end + dir * (4.0 * px));
      }
    }
    shape.valid = true;
    return shape;
  }
  if (t == QStringLiteral("radius") || t == QStringLiteral("diameter")) {
    const CurveData* c = r.curve(d.json, "curve");
    if (c == nullptr || !c->isCircular()) {
      return shape;
    }
    const V2 center = c->curve.center;
    const double radius = c->curve.radius;
    const V2 dir = dist(at, center) > 1e-9 ? unit(at - center) : polar(kPi / 4.0);
    const V2 edge = center + dir * radius;
    const V2 from = t == QStringLiteral("diameter") ? center - dir * radius : center;
    segment(from, edge);
    if (dist(at, center) > radius) {
      segment(edge, at);
    }
    arrow(edge, dir);
    if (t == QStringLiteral("diameter")) {
      arrow(from, -dir);
    }
    if (c->isArc() && !c->curve.contains(angleOf(dir))) {
      // The arc's circle, dashed in spirit: a short extension to the value.
      std::vector<V2> extension;
      const double startAngle = angleOf(dir);
      const double end = std::abs(normalizeAngle(c->curve.start - startAngle)) <
                                 std::abs(normalizeAngle(startAngle - c->curve.end))
                             ? c->curve.start
                             : c->curve.end;
      double delta = std::remainder(end - startAngle, kTwoPi);
      for (int i = 0; i <= 12; ++i) {
        extension.push_back(center + polar(startAngle + delta * i / 12.0, radius));
      }
      shape.arcs.push_back(path(extension));
    }
    shape.valid = true;
    return shape;
  }
  if (t == QStringLiteral("arc_length")) {
    const CurveData* c = r.curve(d.json, "arc");
    if (c == nullptr || !c->isArc()) {
      return shape;
    }
    const double radius = std::max(dist(at, c->curve.center), 1e-6);
    const double span = d.previewSweep.value_or(sweep(c->curve.start, c->curve.end));
    std::vector<V2> arc;
    for (int i = 0; i <= 32; ++i) {
      arc.push_back(c->curve.center + polar(c->curve.start + span * i / 32.0, radius));
    }
    shape.arcs.push_back(path(arc));
    // A value placed beyond the arrows gets the arc run on to it
    // (mitcad#4437).
    runOn(c->curve.center, radius, c->curve.start, span);
    for (const double angle : {c->curve.start, c->curve.start + span}) {
      segment(c->curve.center + polar(angle, c->curve.radius), c->curve.center + polar(angle, radius));
    }
    const double sign = span >= 0.0 ? 1.0 : -1.0;
    arrow(c->curve.center + polar(c->curve.start, radius), -perp(polar(c->curve.start)) * sign);
    arrow(c->curve.center + polar(c->curve.start + span, radius), perp(polar(c->curve.start + span)) * sign);
    shape.valid = true;
    return shape;
  }
  // An arc's sweep (mitcad#3389): an arc about its centre through the
  // value, between lines from the centre through the arc's ends, the whole
  // sweep also at 180 degrees and more.
  if (t == QStringLiteral("arc_angle")) {
    const CurveData* c = r.curve(d.json, "arc");
    if (c == nullptr || !c->isArc()) {
      return shape;
    }
    const V2 center = c->curve.center;
    const double radius = std::max(dist(at, center), 12.0 * px);
    const double start = c->curve.start;
    const double span = sweep(start, c->curve.end);
    std::vector<V2> arc;
    for (int i = 0; i <= 48; ++i) {
      arc.push_back(center + polar(start + span * i / 48.0, radius));
    }
    shape.arcs.push_back(path(arc));
    // A value placed beyond the arrows gets the arc run on to it, as an
    // angle's (mitcad#4437).
    const QPolygonF along = runOn(center, radius, start, span);
    // A value placed out of the view while its arc crosses the view is
    // drawn on the arc's part in it, its run-on included, as an angle's
    // (mitcad#2809).
    if (reach) {
      if (const std::optional<QPointF> moved = valueInReach(along, shape.textAt, *reach)) {
        shape.textAt = *moved;
        shape.valueMoved = true;
      }
    }
    for (const double angle : {start, start + span}) {
      segment(center, center + polar(angle, radius + 4.0 * px));
    }
    arrow(center + polar(start, radius), -perp(polar(start)));
    arrow(center + polar(start + span, radius), perp(polar(start + span)));
    shape.valid = true;
    return shape;
  }
  if (t == QStringLiteral("major_radius") || t == QStringLiteral("minor_radius")) {
    const CurveData* c = r.curve(d.json, "ellipse");
    if (c == nullptr || !c->isEllipse()) {
      return shape;
    }
    const bool minor = t == QStringLiteral("minor_radius");
    const V2 dir = polar(c->curve.rotation + (minor ? kPi / 2.0 : 0.0));
    const V2 end = c->curve.center + dir * (minor ? c->curve.minor : c->curve.radius);
    segment(c->curve.center, end);
    arrow(end, dir);
    shape.valid = true;
    return shape;
  }
  return shape;
}

SketchOverlay::SketchOverlay(SketchController& controller, SketchView& view)
    : QObject(&view.viewWidget()), m_c(controller), m_view(view), m_font(view.viewWidget().font()) {
  setObjectName(QStringLiteral("sketchOverlay"));
  m_font.setPointSizeF(9.0 * uiTextScale()); // at Text size (mitcad#1556)
  m_layouts = std::make_unique<Layouts>(
      Layouts::Makers{[this] { return layOutDimensions(); },
                      [this](const std::vector<DimensionLayout>& dimensions) { return layOutGlyphs(dimensions); },
                      [this](const std::vector<Glyph>& symbols) { return shownGlyphs(symbols); }});
  // Drawn by the view itself (mitcad#2296).
  m_layer = view.addSketchLayer(QStringLiteral("sketch overlay"), [this](QPainter& painter) { paint(painter); }, this);
  connect(&m_c.viewer().viewSignals(), &SketchViewSignals::backgroundToneChanged, this, &SketchOverlay::logDimensionHalos);
  // The halo's and the lines' tone follow the background.
  connect(&m_c.viewer().viewSignals(), &SketchViewSignals::backgroundToneChanged, this, &SketchOverlay::update);
  // The badge keeps clear of the cards over the view (mitcad#1756): it
  // follows them as they move, grow and fold.
  connect(&m_c.viewer().viewSignals(), &SketchViewSignals::coveredChanged, this, &SketchOverlay::update);
  connect(&m_c.viewer().viewSignals(), &SketchViewSignals::overlayInsetsChanged, this, &SketchOverlay::update);
  // The colours of the theme (the badge's box, the selection's).
  connect(&m_c.viewer().viewSignals(), &SketchViewSignals::themeChanged, this, &SketchOverlay::update);
  // The dimensions' halos keep off the curves at their widths (mitcad#4948).
  connect(&ProjectedCurveWidthNotifier::instance(), &ProjectedCurveWidthNotifier::changed, this,
          &SketchOverlay::update);
  connect(&ConstrainedCurveLookNotifier::instance(), &ConstrainedCurveLookNotifier::changed, this,
          &SketchOverlay::update);
  // Painted once more when a navigation ends, which logs what the paints
  // during it did not (paint: nothing that depends on the camera is logged
  // while the view is navigated, mitcad#2296).
  connect(&m_c.viewer().viewSignals(), &SketchViewSignals::navigationFinished, this, &SketchOverlay::update);
  // What lies behind the bodies (mitcad#1762) is found again once the
  // camera rests (not on every frame of an orbit) and when the bodies
  // change (Hide Above Sketch, an edit).
  m_sightTimer.setSingleShot(true);
  m_sightTimer.setInterval(150);
  connect(&m_sightTimer, &QTimer::timeout, this, [this] {
    m_behind.clear();
    m_sightCamera = cameraKey();
    update();
  });
  TestSync::watch(&m_sightTimer);
  connect(&m_c.viewer().viewSignals(), &SketchViewSignals::viewChanged, this, [this] {
    if (m_c.isActive() && cameraKey() != m_sightCamera) {
      m_sightTimer.start();
    }
  });
  connect(&m_c.viewer().viewSignals(), &SketchViewSignals::bodiesChanged, this, [this] {
    m_behind.clear();
    update();
  });
  // Show viewport size (mitcad#3234) turned on or off in Preferences while
  // a sketch is open: its row shown or taken away with the next frame (and
  // placed at once where the view never paints).
  m_showViewportSize = showViewportSize();
  connect(&SketchPreferenceNotifier::instance(), &SketchPreferenceNotifier::viewportSizeChanged, this,
          [this](bool on) {
            if (on == m_showViewportSize) {
              return;
            }
            m_showViewportSize = on;
            if (m_c.isActive() && isVisible()) {
              update();
              placeBadge();
            }
          });
}

void SketchOverlay::show() {
  m_showViewportSize = showViewportSize(); // mitcad#3234: as saved now
  ++m_showings;
  m_layer->setShown(true);
}

void SketchOverlay::hide() {
  if (!m_layer->isShown()) {
    return;
  }
  ++m_showings;
  m_layer->setShown(false);
  m_loggedAxes.clear(); // the next sketch edit logs its axes again
  m_loggedHighlights.clear(); // and its highlights
  m_loggedBadge.clear();      // and its badge's place
  m_loggedViewportSize.clear(); // and its viewport size (mitcad#3234)
  m_loggedReadoutPaint.clear();
  m_loggedThrough.clear();    // and what it draws dimmed (mitcad#1762)
  m_loggedDimensionsOnFace.clear(); // and its dimensions on a curved face (mitcad#1853)
  m_loggedControlPolygons.clear();  // and its control polygons (mitcad#4358)
  m_loggedOpenEnds.clear();         // and its open ends (mitcad#6296)
  m_loggedTouchingEnds.clear();     // and its touching ends (mitcad#7657)
  m_behind.clear();
  m_badgeRoom = 0;
  m_view.setBadgeWidth(0); // no badge: the status pill may use the corner
  m_badgeArea = QRect();
  m_view.setBadgeArea(QRect()); // nor does a moved cube keep off it (mitcad#3347)
}

bool SketchOverlay::isVisible() const { return m_layer->isShown(); }

void SketchOverlay::update() { m_layer->update(); }

QRect SketchOverlay::rect() const { return QRect(QPoint(0, 0), m_view.viewWidget().size()); }

int SketchOverlay::width() const { return m_view.viewWidget().width(); }

int SketchOverlay::height() const { return m_view.viewWidget().height(); }

QString SketchOverlay::cameraKey() const {
  // The view's camera (SketchView::sketchCameraKey) at its size.
  return QStringLiteral("%1 %2x%3").arg(m_view.sketchCameraKey()).arg(width()).arg(height());
}

bool SketchOverlay::behindBodies(const QString& key, const QPointF& at) {
  const auto known = m_behind.find(key);
  // While the camera moves or geometry is dragged, as it was found last.
  if (known != m_behind.end() && (m_sightTimer.isActive() || m_c.draggingGeometry() ||
                                  QLineF(known->second.first, at).length() < kSightMovePixels)) {
    return known->second.second;
  }
  if (m_behind.empty()) {
    m_sightCamera = cameraKey();
  }
  bool behind = false;
  if (const std::optional<V2> point = m_c.sketchAtF(at)) {
    behind = !m_c.viewer().inSight(m_c.model().place(*point));
  }
  m_behind[key] = {at, behind};
  return behind;
}

void SketchOverlay::logThrough(int dimensions, int glyphs) {
  const QString line =
      QStringLiteral("%1 dimension(s), %2 constraint symbol(s) dimmed").arg(dimensions).arg(glyphs);
  if (line != m_loggedThrough) {
    m_loggedThrough = line;
    qDebug().noquote() << QStringLiteral("Sketch overlay through the bodies: %1").arg(line);
  }
}

bool SketchOverlay::glyphRevealed(const Glyph& g) const {
  // A fixed entity's Fix symbol by the entity, any other by its constraint.
  return m_c.annotationRevealed(g.constraint.isEmpty() ? g.entity : g.constraint);
}

bool SketchOverlay::glyphShown(const Glyph& g) const {
  // Also a constraint the step list reveals (mitcad#3647), and one a
  // snap's point alignment just added (mitcad#4282).
  return m_c.showConstraints() || glyphRevealed(g) || m_c.stepRevealed(g.constraint) ||
         m_c.constraintFlashed(g.constraint);
}

std::vector<SketchOverlay::Glyph> SketchOverlay::shownGlyphs(std::vector<Glyph> laidOut) const {
  // The collapsed rows unfolded now (mitcad#4575): one of their symbols is
  // drawn on its own.
  QSet<QString> unfolded;
  for (const Glyph& g : laidOut) {
    if (g.collapsed && (glyphRevealed(g) || m_c.stepRevealed(g.constraint) || m_c.constraintFlashed(g.constraint))) {
      unfolded.insert(g.row);
    }
  }
  const bool all = m_c.showConstraints();
  laidOut.erase(std::remove_if(laidOut.begin(), laidOut.end(),
                               [&](const Glyph& g) {
                                 if (g.mark) {
                                   return !all;
                                 }
                                 if (g.collapsed) {
                                   return !unfolded.contains(g.row) || !(all || glyphShown(g));
                                 }
                                 return !glyphShown(g);
                               }),
                laidOut.end());
  return laidOut;
}

QRectF SketchOverlay::glyphBounds(const Glyph& g) {
  return g.mark ? g.rect.adjusted(-kGlyphMarkFrame, -kGlyphMarkFrame, kGlyphMarkFrame, kGlyphMarkFrame) : g.rect;
}

QRectF SketchOverlay::glyphPickArea(const Glyph& g) {
  return glyphBounds(g).adjusted(-1, -1, 1, 1);
}

SketchOverlay::Hit SketchOverlay::glyphHit(const Glyph& g) {
  Hit hit;
  hit.kind = g.constraint.isEmpty() ? Hit::Kind::Fixed : Hit::Kind::Constraint;
  hit.id = g.constraint.isEmpty() ? g.entity : g.constraint;
  hit.area = glyphPickArea(g);
  if (g.mark) {
    hit.row = g.row;
    hit.members = g.members;
  }
  return hit;
}

void SketchOverlay::logStepRevealDrawn(const std::vector<Glyph>& drawn) {
  if (!m_c.isActive()) {
    return;
  }
  // The symbols drawn only because the step list reveals them
  // (mitcad#3647), by their constraints' ids.
  QStringList ids;
  if (!m_c.showConstraints()) {
    for (const Glyph& g : drawn) {
      if (m_c.stepRevealed(g.constraint) && !glyphRevealed(g) && !ids.contains(g.constraint)) {
        ids << g.constraint;
      }
    }
  }
  const QString line = ids.isEmpty() ? QStringLiteral("none") : ids.join(QLatin1Char(' '));
  // "none" only after something was drawn so.
  if (line == (m_loggedStepRevealDrawn.isEmpty() ? QStringLiteral("none") : m_loggedStepRevealDrawn)) {
    return;
  }
  m_loggedStepRevealDrawn = ids.isEmpty() ? QString() : line;
  // "Sketch step reveal drawn: k9", "Sketch step reveal drawn: none".
  qDebug().noquote() << QStringLiteral("Sketch step reveal drawn: %1").arg(line);
}

bool SketchOverlay::dimensionShown(const QString& id) const {
  return m_c.showDimensions() || m_c.annotationRevealed(id);
}

void SketchOverlay::logRevealDrawn(int dimensions, int glyphs, const QStringList& highlighted) {
  QString line;
  if (!m_c.revealedEntity().isEmpty()) {
    // In the ids' order ("k2" before "k10"), "fix" for a Fix symbol.
    QStringList ids = highlighted;
    std::sort(ids.begin(), ids.end(), [](const QString& a, const QString& b) {
      return a.size() != b.size() ? a.size() < b.size() : a < b;
    });
    // Named by its curve or point: two that show the same are two lines.
    line = QStringLiteral("for %1: %2 dimension(s), %3 constraint symbol(s); highlighted %4")
               .arg(m_c.revealedEntity())
               .arg(dimensions)
               .arg(glyphs)
               .arg(ids.isEmpty() ? QStringLiteral("none") : ids.join(QLatin1Char(' ')));
  } else if (m_loggedRevealDrawn.isEmpty()) {
    return; // nothing revealed, and nothing logged since the last reveal
  } else {
    line = QStringLiteral("none");
  }
  if (line != m_loggedRevealDrawn) {
    m_loggedRevealDrawn = line == QStringLiteral("none") ? QString() : line;
    // "Sketch hover reveal drawn for c5: ...", "Sketch hover reveal drawn: none".
    qDebug().noquote() << QStringLiteral("Sketch hover reveal drawn%1%2")
                              .arg(line == QStringLiteral("none") ? QStringLiteral(": ") : QStringLiteral(" "), line);
  }
}

void SketchOverlay::logDimensionHalos() {
  if (!m_c.isActive() || !m_c.showDimensions()) {
    return;
  }
  logDimensionHaloCount(laidOut()->dimensions().size());
}

void SketchOverlay::logDimensionHaloCount(std::size_t count) {
  if (!m_c.isActive() || !m_c.showDimensions()) {
    return;
  }
  // How many dimensions have a halo, and its tone.
  const QColor halo = m_c.viewer().sketchHaloColor();
  const QString line = QStringLiteral("%1 %2")
                           .arg(count)
                           .arg(halo.lightnessF() < 0.5 ? QStringLiteral("dark") : QStringLiteral("light"));
  if (line != m_loggedDimensionHalos) {
    m_loggedDimensionHalos = line;
    qDebug().noquote() << QStringLiteral("Sketch dimension halos: %1").arg(line);
  }
  const bool dark = m_c.darkFields();
  const DimensionLabelLook look = dimensionLabelLook(kDimensionColor, {}, dark);
  const QString labels = QStringLiteral("%1 %2, %3 on %4")
                             .arg(count)
                             .arg(dark ? QStringLiteral("dark") : QStringLiteral("light"), look.text.name(),
                                  look.box.name());
  if (labels != m_loggedDimensionLabels) {
    m_loggedDimensionLabels = labels;
    qDebug().noquote() << QStringLiteral("Sketch dimension labels: %1").arg(labels);
  }
}

void SketchOverlay::logDimensionHalosOffCurves(std::size_t count, int clipped) {
  if (!m_c.isActive() || !m_c.showDimensions()) {
    return;
  }
  // "2 of 3, projected curves 4 px" (mitcad#4948).
  const QString line = QStringLiteral("%1 of %2, projected curves %3 px")
                           .arg(clipped)
                           .arg(count)
                           .arg(projectedCurveWidth(m_c.viewer().projectedLineWidth()));
  if (line != m_loggedHalosOffCurves) {
    m_loggedHalosOffCurves = line;
    qDebug().noquote() << QStringLiteral("Sketch dimension halos off curves: %1").arg(line);
  }
}

void SketchOverlay::logDimensionsOnFace() {
  if (!m_c.isActive() || !m_c.model().surface || !m_c.showDimensions()) {
    return;
  }
  // The lines laid onto the face (arcs of the shape), those still drawn
  // straight, and those of the laid ones that bend more than a pixel away
  // from the straight line between their ends (a count that changes with
  // the zoom only now and then, unlike the bend itself).
  const auto laidOutNow = laidOut();
  const std::vector<DimensionLayout>& layouts = laidOutNow->dimensions();
  int laid = 0;
  int straight = 0;
  int bent = 0;
  for (const DimensionLayout& layout : layouts) {
    straight += static_cast<int>(layout.shape.lines.size());
    for (const QPolygonF& piece : layout.shape.arcs) {
      ++laid;
      if (piece.isEmpty()) {
        continue;
      }
      const QLineF chord(piece.first(), piece.last());
      const double length = chord.length();
      double off = 0.0;
      for (const QPointF& at : piece) {
        const QPointF d = at - chord.p1();
        off = std::max(off, length > 1e-9 ? std::abs(d.x() * chord.dy() - d.y() * chord.dx()) / length
                                          : std::hypot(d.x(), d.y()));
      }
      bent += off > 1.0 ? 1 : 0;
    }
  }
  const QString line = QStringLiteral("%1 drawn, %2 line(s) laid onto it, %3 straight, %4 bent with it")
                           .arg(layouts.size())
                           .arg(laid)
                           .arg(straight)
                           .arg(bent);
  if (line != m_loggedDimensionsOnFace) {
    m_loggedDimensionsOnFace = line;
    qDebug().noquote() << QStringLiteral("Sketch dimensions on its face: %1").arg(line);
  }
}

Projection SketchOverlay::projection() const {
  // Bent with a curved face's sketch (mitcad#1853).
  return {[this](const V2& p) { return m_c.toScreen(p); }, m_c.pixel(), m_c.faceBend()};
}

namespace {

// As SketchController::formatLength and formatAngle write them: the unit's
// decimal places (mitcad#3401), or with a fractional display of lengths
// (mitcad#3252) as `2 1/2"`; angles in degrees with the design's angle
// places (mitcad#3618), each fixed or without trailing zeros.
QString shownLength(double mm, double lengthScale, NumberStyle decimals, LengthDisplay display) {
  const QString fractional = fractionalLengthText(mm, display);
  if (!fractional.isEmpty()) {
    return fractional;
  }
  return lengthText(mm, lengthScale, decimals);
}
QString angleText(double radians, NumberStyle style) { return angleNumberText(radians, style) + QStringLiteral("°"); }

} // namespace

QString SketchOverlay::dimensionText(const DimensionData& d) const {
  return dimensionText(d, m_c.lengthScale(), static_cast<int>(m_c.dimensionTextMode()), m_c.lengthStyle(),
                       m_c.lengthDisplay(), m_c.angleStyle());
}

QString SketchOverlay::dimensionTooltip(const DimensionData& d) const {
  return dimensionTooltip(d, m_c.lengthScale(), m_c.lengthUnit(), m_c.lengthStyle(), m_c.lengthDisplay(),
                          m_c.angleStyle());
}

QString SketchOverlay::dimensionText(const DimensionData& d, double lengthScale, int textMode, NumberStyle decimals,
                                     LengthDisplay display, NumberStyle angleStyle) {
  const bool angle = d.isAngle();
  // Rounded after the unit's conversion; a value that rounds to zero is
  // "0.0000", never "-0.0000" (mitcad#3401). A horizontal or vertical
  // distance shows its size: a value below zero (an expression such as
  // r * cos(a)) only puts its point on the other side (mitcad#5804).
  const double measured = d.isAxisDistance() ? std::abs(d.measured) : d.measured;
  QString value = angle ? angleText(measured, angleStyle) : shownLength(measured, lengthScale, decimals, display);
  QString mark;
  if (d.type == QStringLiteral("radius")) {
    mark = QStringLiteral("R");
  } else if (d.type == QStringLiteral("diameter") || d.type == QStringLiteral("linear_diameter")) {
    mark = QStringLiteral("Ø");
  } else if (d.type == QStringLiteral("arc_length")) {
    mark = QStringLiteral("⌒");
  }
  // With its own tolerance (mitcad#8219): after the value, or for limits the
  // two sizes in its place, as an annotation has them.
  const QString tolerance = d.toleranceText.isEmpty() ? QString() : QStringLiteral(" ") + d.toleranceText;
  value = mark + (d.toleranceLimits && !tolerance.isEmpty() ? d.toleranceText : value + tolerance);
  // A formula, or a parameter's name alone (mitcad#7410), whose expression
  // may well be a number.
  if (!d.driven && (d.parameterLink || !plainNumber(d.expression))) {
    value = QStringLiteral("fx: ") + value;
  }
  // The name instead of the value, or before it (mitcad#231).
  if (!d.parameter.isEmpty()) {
    switch (static_cast<SketchController::DimensionText>(textMode)) {
    case SketchController::DimensionText::Value:
      break;
    case SketchController::DimensionText::Name:
      value = d.parameter + tolerance;
      break;
    case SketchController::DimensionText::NameValue:
      value = QStringLiteral("%1 = %2").arg(d.parameter, value);
      break;
    }
  }
  return d.driven ? QStringLiteral("(%1)").arg(value) : value;
}

QString SketchOverlay::dimensionTooltip(const DimensionData& d, double lengthScale, const QString& lengthUnit,
                                        NumberStyle decimals, LengthDisplay display, NumberStyle angleStyle) {
  const bool angle = d.type == QStringLiteral("angle") || d.type == QStringLiteral("arc_angle") ||
                     d.type == QStringLiteral("handle_angle") || d.type == QStringLiteral("segment_angle");
  // A fractional value has its inch mark (mitcad#3252), a decimal the unit;
  // a horizontal or vertical distance its size (mitcad#5804).
  const double measured = d.isAxisDistance() ? std::abs(d.measured) : d.measured;
  const QString fractional = angle ? QString() : fractionalLengthText(measured, display);
  const QString value =
      angle                  ? angleText(measured, angleStyle)
      : !fractional.isEmpty() ? fractional
                              : QStringLiteral("%1 %2").arg(lengthText(measured, lengthScale, decimals), lengthUnit);
  QString text = d.parameter.isEmpty() ? QString() : d.parameter + QStringLiteral(" = ");
  if (d.driven) {
    // A reference's comment already says it (mitcad#231).
    text += d.comment.endsWith(QStringLiteral("(driven)")) ? value : value + QStringLiteral(", driven");
  } else if (!plainNumber(d.expression)) {
    text += QStringLiteral("%1 → %2").arg(d.expression, value);
  } else {
    text += value;
  }
  if (!d.comment.isEmpty()) {
    text += QStringLiteral(" (%1)").arg(d.comment);
  }
  // A limit of its parameter took effect (mitcad#665).
  if (!d.limited.isEmpty()) {
    const QString mark = d.limited == QStringLiteral("max")   ? QStringLiteral("▲max")
                         : d.limited == QStringLiteral("min") ? QStringLiteral("▼min")
                                                              : QStringLiteral("◆step");
    text += QStringLiteral(" %1\n%2").arg(mark, d.limitMessage);
  }
  // Inactive (mitcad#721): why, first.
  const QString inactive = inactiveTooltip(d.active, d.inactiveReason);
  return inactive.isEmpty() ? text : inactive + QLatin1Char('\n') + text;
}

QString SketchOverlay::inactiveTooltip(bool active, const QString& reason) {
  if (active) {
    return QString();
  }
  return reason.isEmpty() ? tr("Not applied: inactive; Activate applies it")
                          : tr("Not applied: %1").arg(reason);
}

std::vector<std::pair<QString, SketchOverlay::GlyphPlace>> SketchOverlay::constraintGlyphPlaces() const {
  std::vector<std::pair<QString, GlyphPlace>> places;
  // A collapsed row's symbols where its reveal draws them; its compact
  // mark is compactMarks()' (mitcad#4575).
  const auto laid = laidOut();
  for (const Glyph& g : laid->symbols()) {
    if (!g.constraint.isEmpty() && !g.mark) {
      places.emplace_back(g.constraint, GlyphPlace{g.rect, g.type, g.entity});
    }
  }
  return places;
}

std::vector<SketchOverlay::CompactMark> SketchOverlay::compactMarks() const {
  std::vector<CompactMark> marks;
  const auto laid = laidOut();
  for (const Glyph& g : laid->symbols()) {
    if (g.mark) {
      marks.push_back(CompactMark{glyphBounds(g), g.row, g.members});
    }
  }
  return marks;
}

std::vector<std::pair<QString, QRectF>> SketchOverlay::fixGlyphPlaces() const {
  std::vector<std::pair<QString, QRectF>> places;
  const auto laid = laidOut();
  for (const Glyph& g : laid->symbols()) {
    if (g.constraint.isEmpty() && !g.mark) {
      places.emplace_back(g.entity, g.rect);
    }
  }
  return places;
}

std::vector<QRectF> SketchOverlay::constraintGlyphBounds() const {
  std::vector<QRectF> bounds;
  if (m_c.showConstraints()) {
    // As drawn with Show constraints on: a collapsed row's mark, not its
    // symbols (mitcad#4575).
    const auto laid = laidOut();
    for (const Glyph& g : laid->symbols()) {
      if (!g.collapsed) {
        bounds.push_back(glyphBounds(g));
      }
    }
  }
  return bounds;
}

std::vector<SketchOverlay::DrawnAnnotation> SketchOverlay::drawnAnnotations() const {
  std::vector<DrawnAnnotation> drawn;
  if (!m_c.isActive()) {
    return drawn;
  }
  // As paint() and hitTest() take them: the values, then the symbols.
  const bool revealing = !m_c.revealedEntity().isEmpty();
  const auto laid = laidOut();
  if (m_c.showDimensions() || revealing) {
    for (const DimensionLayout& d : laid->dimensions()) {
      if (dimensionShown(d.id)) {
        DrawnAnnotation a;
        a.hit.kind = Hit::Kind::Dimension;
        a.hit.id = d.id;
        a.rect = d.textRect;
        a.revealed = m_c.annotationRevealed(d.id);
        drawn.push_back(a);
      }
    }
  }
  if (m_c.showConstraints() || revealing || m_c.stepRevealing()) {
    for (const Glyph& g : laid->shownSymbols()) {
      DrawnAnnotation a;
      a.hit = glyphHit(g);
      a.rect = glyphBounds(g);
      a.revealed = glyphRevealed(g);
      drawn.push_back(a);
    }
  }
  return drawn;
}

void SketchOverlay::logInactive() {
  if (!m_c.isActive()) {
    return;
  }
  const SketchModel& model = m_c.model();
  QStringList drawn;
  if (m_c.showConstraints()) {
    for (const ConstraintData& k : model.constraints) {
      // Not a type the symbol filter hides (mitcad#3239).
      if (!k.active && m_c.symbolFilter().shows(k.type)) {
        drawn << QStringLiteral("%1 constraint").arg(k.id);
      }
    }
  }
  if (m_c.showDimensions()) {
    for (const DimensionData& d : model.dimensions) {
      if (!d.active) {
        drawn << QStringLiteral("%1 dimension").arg(d.id);
      }
    }
  }
  const QString line = drawn.join(QStringLiteral(", "));
  if (line != m_loggedInactive) {
    m_loggedInactive = line;
    qDebug().noquote() << QStringLiteral("Sketch inactive drawn: %1").arg(line.isEmpty() ? QStringLiteral("none") : line);
  }
}

QRectF SketchOverlay::textRect(const QPointF& at, const QString& text) const {
  return dimensionTextRect(QFontMetricsF(font()), at, text);
}

QRectF SketchOverlay::dimensionTextRect(const QFontMetricsF& metrics, const QPointF& at, const QString& text) {
  const double w = metrics.horizontalAdvance(text) + 8.0;
  const double h = metrics.height() + 2.0;
  return QRectF(at.x() - w / 2.0, at.y() - h / 2.0, w, h);
}

std::vector<SketchOverlay::DimensionLayout> SketchOverlay::layOutDimensions() const {
  std::vector<DimensionLayout> result;
  const SketchModel& model = m_c.model();
  const Projection proj = projection();
  const auto override = m_c.textOverride();
  // Where a value's middle keeps a value of a few digits wholly in the view
  // (mitcad#2809): an angle's value placed outside it is drawn on its arc's
  // part inside it, if any.
  const QFontMetricsF metrics(font());
  const double across = metrics.horizontalAdvance(QStringLiteral("888.8°")) / 2.0 + 6.0;
  const double up = metrics.height() / 2.0 + 3.0;
  const QRectF reach = QRectF(rect()).adjusted(across, up, -across, -up);
  std::vector<std::pair<std::size_t, DimensionLayout>> laid;
  std::vector<bool> drawable(model.dimensions.size(), false);
  for (std::size_t i = 0; i < model.dimensions.size(); ++i) {
    DimensionData d = model.dimensions[i];
    if (override && override->first == d.id) {
      d.text = override->second;
    }
    // What it measures all in a part the view leaves out (mitcad#6318).
    if (m_c.viewer().leavesPartsOut() && !d.refs.isEmpty() &&
        std::all_of(d.refs.cbegin(), d.refs.cend(), [this](const QString& id) { return m_c.entityLeftOut(id); })) {
      continue;
    }
    DimensionLayout layout;
    layout.id = d.id;
    layout.shape = dimensionShape(d, model, proj, dimensionText(d), reach);
    if (!layout.shape.valid) {
      continue;
    }
    drawable[i] = true;
    layout.textRect = textRect(layout.shape.textAt, layout.shape.text);
    laid.emplace_back(i, layout);
  }
  // One label per offset distance (mitcad#3468): an offset's other
  // distance dimensions stay in the sketch, undrawn and not picked.
  const std::vector<bool> drawn = model.drawnDimensions(drawable);
  for (auto& [index, layout] : laid) {
    if (drawn[index]) {
      result.push_back(std::move(layout));
    }
  }
  return result;
}

namespace {

// Where a Perpendicular with a circle, an arc or a spline shows its symbol
// (mitcad#2114): where the curves meet, the meeting nearest the middle of
// the two curves; else, for a line, at the foot of the center on the line,
// and for two circles or arcs where their circles cross; a line and a
// spline at their contact (mitcad#3902, below). None for two lines (their
// symbols stay beside each line) and for other constraints.
std::optional<V2> perpendicularAt(const SketchModel& model, const ConstraintData& k) {
  if (k.type != QStringLiteral("perpendicular") || k.refs.size() != 2) {
    return std::nullopt;
  }
  const CurveData* a = model.curve(k.refs[0]);
  const CurveData* b = model.curve(k.refs[1]);
  if (a == nullptr || b == nullptr) {
    return std::nullopt;
  }
  // A line and a spline (mitcad#3902): at the line's end on the spline
  // (where a Coincident holds it), else where the line, extended, crosses
  // the spline at right angles (the crossing the relation keeps, also one
  // chosen by where the spline was picked, mitcad#3946; of crossings as
  // near a right angle, the one nearest the line's middle), else at the
  // spline's point nearest to the line's nearer end.
  if ((a->isLine() && b->isSpline()) || (a->isSpline() && b->isLine())) {
    const Curve2& line = a->isLine() ? a->curve : b->curve;
    const Curve2& spline = a->isLine() ? b->curve : a->curve;
    const double toStart = spline.distanceTo(line.a);
    const double toEnd = spline.distanceTo(line.b);
    const V2 end = toStart <= toEnd ? line.a : line.b;
    if (std::min(toStart, toEnd) <= 1e-4) {
      return spline.nearest(end);
    }
    const std::vector<V2> crossings = lineCrossings(line, spline);
    const V2 mid = line.middle();
    const V2 u = unit(line.b - line.a);
    // How far from a right angle the spline runs at a crossing.
    const auto slant = [&spline, &u](const V2& p) {
      double t = 0.0;
      spline.nearest(p, &t);
      return std::abs(dot(u, unit(spline.tangent(t))));
    };
    std::optional<V2> best;
    double bestSlant = 0.0;
    for (const V2& p : crossings) {
      const double s = slant(p);
      if (!best || s < bestSlant - 1e-6 || (s <= bestSlant + 1e-6 && dist(p, mid) < dist(*best, mid))) {
        best = p;
        bestSlant = s;
      }
    }
    return best ? *best : spline.nearest(end);
  }
  if (!a->isCircular() && !b->isCircular()) {
    return std::nullopt;
  }
  const V2 middle = (a->curve.middle() + b->curve.middle()) / 2.0;
  const auto nearest = [&middle](const std::vector<V2>& points) -> std::optional<V2> {
    const auto best = std::min_element(points.begin(), points.end(), [&middle](const V2& p, const V2& q) {
      return dist(p, middle) < dist(q, middle);
    });
    return best == points.end() ? std::nullopt : std::optional<V2>(*best);
  };
  if (const auto meet = nearest(intersections(a->curve, b->curve))) {
    return meet;
  }
  if (a->isLine() || b->isLine()) {
    const Curve2& line = a->isLine() ? a->curve : b->curve;
    const V2 center = a->isLine() ? b->curve.center : a->curve.center;
    const V2 u = unit(line.b - line.a);
    return line.a + u * dot(center - line.a, u);
  }
  return nearest(intersections(Curve2::circle(a->curve.center, a->curve.radius),
                               Curve2::circle(b->curve.center, b->curve.radius)));
}

} // namespace

std::vector<SketchOverlay::Glyph> SketchOverlay::glyphEntries() const {
  const SketchModel& model = m_c.model();
  // Glyphs per entity, in order, then laid out in a row beside it.
  // Every constraint keeps at least one glyph of its own, so that each can
  // be seen, selected and deleted in the view (mitcad#1578): two
  // coincidences at one point show two glyphs side by side, as do two
  // tangencies at one point or two midpoints. Only a constraint drawn at
  // several entities leaves out a glyph where another constraint of its
  // type already shows one, while it keeps one elsewhere: a polygon's side
  // equal to both its neighbours shows one "=", which picks the first of
  // them, and each equality still has its glyph at its other side. A
  // Tangent between two curves is the exception (mitcad#5894): it keeps a
  // glyph at each of its curves (tangentPairCurves).
  // An inactive constraint (mitcad#721) has a glyph of its own beside an
  // active one of its type.
  std::vector<Glyph> all;
  const auto add = [&all](const QString& constraint, const QStringList& entities, const QString& type,
                          bool inactive) {
    bool kept = false;
    for (const QString& entity : entities) {
      const bool shown = std::any_of(all.begin(), all.end(), [&](const Glyph& g) {
        return g.entity == entity && g.type == type && g.inactive == inactive;
      });
      if (!shown) {
        all.push_back({constraint, entity, type, QRectF(), inactive, std::nullopt});
        kept = true;
      }
    }
    if (!kept && !entities.isEmpty()) {
      all.push_back({constraint, entities.first(), type, QRectF(), inactive, std::nullopt});
    }
  };
  for (const ConstraintData& k : model.constraints) {
    const QString& t = k.type;
    const bool off = !k.active;
    if (t == QStringLiteral("coincident") || t == QStringLiteral("midpoint")) {
      add(k.id, QStringList{k.json.value(QStringLiteral("point")).toString()}, t, off);
    } else if (t == QStringLiteral("symmetric")) {
      QStringList at{k.json.value(QStringLiteral("a")).toString(), k.json.value(QStringLiteral("b")).toString()};
      // About a center point (mitcad#3394): its symbol at the center too,
      // so that the center shows; a line to mirror about shows none.
      const QString about = k.json.value(QStringLiteral("axis")).toString();
      if (model.point(about) != nullptr || model.isMidpoint(about) || model.isHandle(about)) {
        at << about;
      }
      add(k.id, at, t, off);
    } else if ((t == QStringLiteral("tangent") || t == QStringLiteral("smooth")) &&
               !k.json.value(QStringLiteral("at")).toString().isEmpty()) {
      // Beside the point it applies at (mitcad#783): a curve tangent at
      // both ends shows both.
      add(k.id, QStringList{k.json.value(QStringLiteral("at")).toString()}, t, off);
    } else if (t.startsWith(QStringLiteral("handle_"))) {
      // On a spline's tangent handle (mitcad#3619): the symbol of its kind
      // at the middle of the (first) handle, and beside a line, a circle or
      // an arc it refers to (Equal's and Tangent's, mitcad#6707).
      const QString kind = t.mid(QStringLiteral("handle_").size());
      const QString first = k.json.value(k.json.contains(QStringLiteral("handle")) ? QStringLiteral("handle")
                                                                                   : QStringLiteral("a"))
                                .toString();
      if (const auto h = model.handle(first)) {
        all.push_back({k.id, h->curve, kind, QRectF(), off, (h->at + h->tip) / 2.0});
      }
      for (const char* field : {"to", "b", "curve"}) {
        const QString other = k.json.value(QLatin1String(field)).toString();
        if (!other.isEmpty() && !model.isHandle(other) && model.curve(other) != nullptr) {
          add(k.id, QStringList{other}, kind, off);
        }
      }
    } else if (t.startsWith(QStringLiteral("segment_"))) {
      // On a control polygon segment (mitcad#4706): the symbol of its kind
      // at the middle of the segment, and at the middle of another segment
      // or beside a line it refers to.
      const QString kind = t.mid(QStringLiteral("segment_").size());
      // A point held on a segment or at its middle (mitcad#6573): at the
      // point, as on a line.
      if (k.json.contains(QStringLiteral("point"))) {
        add(k.id, QStringList{k.json.value(QStringLiteral("point")).toString()}, kind, off);
        continue;
      }
      if (const auto s = model.segment(k.json.value(QStringLiteral("segment")).toString())) {
        all.push_back({k.id, s->curve, kind, QRectF(), off, (s->from + s->to) / 2.0});
      }
      const QString to = k.json.value(QStringLiteral("to")).toString();
      if (const auto other = model.segment(to)) {
        all.push_back({k.id, other->curve, kind, QRectF(), off, (other->from + other->to) / 2.0});
      } else if (!to.isEmpty() && model.curve(to) != nullptr) {
        add(k.id, QStringList{to}, kind, off);
      }
    } else if (const std::optional<V2> at = perpendicularAt(model, k)) {
      // One symbol where the curves meet (mitcad#2114).
      all.push_back({k.id, k.refs.first(), t, QRectF(), off, at});
    } else if (const QStringList pair = tangentPairCurves(model, k); !pair.isEmpty()) {
      // A Tangent between two curves (mitcad#5894, GitHub
      // mitcad/Mitcad#1839): a symbol beside each curve, also beside one
      // that already shows another Tangent's (a slot's arc tangent to two
      // lines shows two, each picking its own pair), so that the
      // tangency is seen on both of its curves.
      for (const QString& curve : pair) {
        all.push_back({k.id, curve, t, QRectF(), off, std::nullopt});
      }
    } else {
      // A handle's tip as itself (mitcad#6707).
      add(k.id, symbolPlaces(k), t, off);
    }
  }
  // A fixed entity's "fix" (no constraint of its own): one per entity.
  const QString origin = model.originPoint();
  for (const PointData& p : model.points) {
    if (p.fixed && !p.reference && p.id != origin && p.axis.isEmpty()) {
      add(QString(), QStringList{p.id}, QStringLiteral("fix"), false);
    }
  }
  for (const CurveData& c : model.curves) {
    if (c.fixed && !c.reference && c.axis.isEmpty()) {
      add(QString(), QStringList{c.id}, QStringLiteral("fix"), false);
    }
  }
  // A point where curve ends meet (mitcad#5551): a Coincident symbol of
  // its own ("joint:<point>"), whose Delete separates the curves. One per
  // point, so it is added as it is: `add` looks through every symbol
  // added before, which took the square of a dense drawing's joints.
  // A sketch of more joints than kEveryJointSymbol (a drawing inserted
  // from a DXF has one at each of its tens of thousands of vertices)
  // shows only the joints of its selected points and curves, and a
  // selected joint symbol keeps its own: so many symbols would cover the
  // drawing, and their rows' layout at every paint took minutes.
  constexpr std::size_t kEveryJointSymbol = 500;
  const bool everyJoint = model.joints.size() <= kEveryJointSymbol;
  QSet<QString> picked;
  if (!everyJoint) {
    for (const SelectionItem& item : m_c.host().selection()) {
      if (item.owner != m_c.uid()) {
        continue;
      }
      if (item.kind == SelectKind::SketchPoint || item.kind == SelectKind::SketchCurve) {
        picked.insert(item.name);
      } else if (item.kind == SelectKind::SketchConstraint && !jointPoint(item.name).isEmpty()) {
        picked.insert(jointPoint(item.name));
      }
    }
  }
  if (everyJoint || !picked.isEmpty()) {
    for (const JointData& j : model.joints) {
      const bool shown = everyJoint || picked.contains(j.id) ||
                         std::any_of(j.curves.begin(), j.curves.end(),
                                     [&picked](const QString& curve) { return picked.contains(curve); });
      if (shown) {
        all.push_back({jointItem(j.id), j.id, QStringLiteral("coincident"), QRectF(), false, std::nullopt});
      }
    }
  }
  return all;
}

QStringList SketchOverlay::symbolTypes() const {
  QStringList types;
  for (const Glyph& g : glyphEntries()) {
    const QString type = symbolFilterType(g.type);
    if (!types.contains(type)) {
      types.append(type);
    }
  }
  return types;
}

std::map<QString, int> SketchOverlay::shownSymbols() const {
  std::map<QString, int> counts;
  if (m_c.showConstraints()) {
    // A collapsed row counts its mark, the symbol drawn (mitcad#4575).
    const auto laid = laidOut();
    for (const Glyph& g : laid->symbols()) {
      if (!g.collapsed) {
        ++counts[symbolFilterType(g.type)];
      }
    }
  }
  return counts;
}

OverlayLayoutKey SketchOverlay::layoutKey() const {
  OverlayLayoutKey key;
  // The camera as it is now, not the frames that had another one
  // (cameraChanges): a hit test between a camera move and its frame works
  // with the places toScreen gives.
  key.camera = m_view.sketchCameraKey();
  key.size = rect().size();
  key.pixelRatio = m_view.viewWidget().devicePixelRatioF();
  key.sketch = m_c.modelRevision();
  key.showings = m_showings;
  key.dimensions = m_c.showDimensions();
  key.constraints = m_c.showConstraints();
  key.points = m_c.showPoints();
  key.filter = m_c.symbolFilter();
  key.dimensionText = static_cast<int>(m_c.dimensionTextMode());
  key.lengthScale = m_c.lengthScale();
  key.lengthStyle = m_c.lengthStyle();
  key.angleStyle = m_c.angleStyle();
  key.lengthDisplay = m_c.lengthDisplay();
  key.textOverride = m_c.textOverride();
  key.selection = m_c.host().selection();
  key.revealed = m_c.revealedEntity();
  key.revealedIds = m_c.revealedIds();
  key.stepReveal = m_c.stepReveal();
  key.flashed = m_c.flashedConstraints();
  return key;
}

std::shared_ptr<SketchOverlay::Layouts::Layout> SketchOverlay::laidOut() const { return m_layouts->at(layoutKey()); }

QString SketchOverlay::layoutDifference() const {
  // Within a hundredth of a pixel: the camera's key has 12 digits.
  const auto apart = [](const QRectF& a, const QRectF& b) {
    constexpr double kSame = 0.01;
    return std::abs(a.left() - b.left()) > kSame || std::abs(a.top() - b.top()) > kSame ||
           std::abs(a.right() - b.right()) > kSame || std::abs(a.bottom() - b.bottom()) > kSame;
  };
  const auto kept = laidOut();
  const std::vector<DimensionLayout> dimensions = layOutDimensions();
  const std::vector<DimensionLayout>& keptDimensions = kept->dimensions();
  if (keptDimensions.size() != dimensions.size()) {
    return QStringLiteral("%1 values kept, %2 now").arg(keptDimensions.size()).arg(dimensions.size());
  }
  for (std::size_t i = 0; i < dimensions.size(); ++i) {
    const DimensionLayout& a = keptDimensions[i];
    const DimensionLayout& b = dimensions[i];
    if (a.id != b.id || a.shape.text != b.shape.text || apart(a.textRect, b.textRect)) {
      return QStringLiteral("the value of %1").arg(b.id);
    }
  }
  const std::vector<Glyph> symbols = shownGlyphs(layOutGlyphs(dimensions));
  const std::vector<Glyph>& keptSymbols = kept->shownSymbols();
  if (keptSymbols.size() != symbols.size()) {
    return QStringLiteral("%1 symbols kept, %2 now").arg(keptSymbols.size()).arg(symbols.size());
  }
  for (std::size_t i = 0; i < symbols.size(); ++i) {
    const Glyph& a = keptSymbols[i];
    const Glyph& b = symbols[i];
    if (a.constraint != b.constraint || a.entity != b.entity || a.type != b.type || a.mark != b.mark ||
        apart(a.rect, b.rect)) {
      return QStringLiteral("the symbol of %1").arg(b.constraint.isEmpty() ? b.entity : b.constraint);
    }
  }
  return QString();
}

std::vector<SketchOverlay::Glyph> SketchOverlay::layOutGlyphs(
    const std::vector<DimensionLayout>& laidOutDimensions) const {
  const SketchModel& model = m_c.model();
  std::vector<Glyph> all = glyphEntries();
  // The Sketch Palette's symbol filter (mitcad#3239): the types it leaves
  // out are neither laid out, drawn nor picked; the others are laid out as
  // if they were the only ones, each row with its leader.
  const SymbolFilter& filter = m_c.symbolFilter();
  all.erase(std::remove_if(all.begin(), all.end(), [&filter](const Glyph& g) { return !filter.shows(g.type); }),
            all.end());
  // No symbol to place (mitcad#4966): the outlines below, 65 places of
  // each curve that the rows keep clear of, are not needed. A drawing
  // inserted from a DXF has no constraints and tens of thousands of curves,
  // which this went through at every paint and pointer move.
  if (all.empty()) {
    return {};
  }

  std::vector<QRectF> dimensionRects;
  // Every value that can be drawn, also while Show dimensions hides them
  // (mitcad#3707): the hover draws a hidden one it reveals (mitcad#3205),
  // which so never covers a symbol and takes its click, and the symbols
  // drawn stay where they were as the reveal starts and ends.
  dimensionRects.reserve(laidOutDimensions.size());
  for (const DimensionLayout& d : laidOutDimensions) {
    // The dimension hit box grows by two pixels and a symbol's by one.
    dimensionRects.push_back(d.textRect.adjusted(-3.5, -3.5, 3.5, 3.5));
  }
  // Every curve as the rows keep clear of it (mitcad#1594), its own
  // included; an axis's line runs across the view and is left out.
  std::vector<GlyphCurve> curves;
  for (const CurveData& c : model.curves) {
    if (c.axis.isEmpty()) {
      curves.push_back(glyphCurve(entityOutline(c.id)));
    }
  }
  // Every point the view lets the user pick, as a curve of a single point
  // (mitcad#4564: an Equal symbol inside a small circle lay on its centre
  // and took the clicks and drags meant for it), its own included: as the
  // view shows them (ModelShapes' sketchEntities), not an axis line's far
  // end, of a derived offset's spline only its ends. While Show points is
  // off only the centres keep their markers and the points on no curve
  // their crosses (mitcad#3669); the others are not drawn then. A centre
  // stays in the list also while Show center points hides its marker
  // (mitcad#4705): the symbols keep their places, and one on a small
  // circle's centre still leaves its clicks to it. Projected points the
  // symbol filter hides (mitcad#3239) cannot be picked.
  {
    const bool allPoints = m_c.showPoints();
    const bool projected = filter.showsProjected();
    QSet<QString> centres;
    QSet<QString> ends;
    QSet<QString> onCurves;
    for (const CurveData& c : model.curves) {
      centres.insert(c.center);
      ends << c.start << c.end << c.center;
      for (const QString& id : c.points) {
        onCurves.insert(id);
      }
      onCurves << c.start << c.end << c.center << c.apex;
    }
    for (const PointData& p : model.points) {
      if (!p.axis.isEmpty() || (p.derived && !ends.contains(p.id)) || (p.reference && !projected)) {
        continue;
      }
      if (allPoints || centres.contains(p.id) || !onCurves.contains(p.id)) {
        curves.push_back(glyphCurve({m_c.toScreen(p.at)}));
      }
    }
  }
  // The rows placed so far, which a later row keeps clear of.
  std::vector<QRectF> placedRows;
  // The row each glyph goes into: its entity's, but points at one place
  // (two curve ends a point-to-point coincidence holds together) share one
  // row, so that their glyphs lie side by side rather than over each other
  // (mitcad#1578).
  std::map<QString, QString> rowOf;
  std::vector<std::pair<QPointF, QString>> pointRows;
  // A symbol at a place of its own (mitcad#2114) has a row of its own.
  const auto rowEntity = [](const Glyph& g) -> QString {
    return g.at ? QStringLiteral("@") + g.constraint : g.entity;
  };
  for (const Glyph& g : all) {
    if (g.at) {
      rowOf.emplace(rowEntity(g), rowEntity(g));
      continue;
    }
    if (rowOf.count(g.entity) != 0) {
      continue;
    }
    QString row = g.entity;
    if (const auto p = model.pointAt(g.entity)) {
      const QPointF screen = m_c.toScreen(*p);
      const auto same = std::find_if(pointRows.begin(), pointRows.end(),
                                     [&screen](const std::pair<QPointF, QString>& known) {
                                       return std::abs(known.first.x() - screen.x()) < 0.5 &&
                                              std::abs(known.first.y() - screen.y()) < 0.5;
                                     });
      if (same != pointRows.end()) {
        row = same->second;
      } else {
        pointRows.emplace_back(screen, g.entity);
      }
    }
    rowOf.emplace(g.entity, row);
  }
  struct RowPlacement {
    QPointF first;
    QPointF advance;
    // Collapsed into its compact mark (mitcad#4575).
    bool collapsed = false;
  };
  std::map<QString, RowPlacement> placements;
  std::map<QString, int> counts;
  // Each row's symbols' ids (a Fix by its entity), which its compact mark
  // reveals (mitcad#4575).
  std::map<QString, QStringList> members;
  for (const Glyph& g : all) {
    const QString& rowKey = rowOf[rowEntity(g)];
    ++counts[rowKey];
    const QString id = g.constraint.isEmpty() ? g.entity : g.constraint;
    if (!members[rowKey].contains(id)) {
      members[rowKey] << id;
    }
  }
  std::map<QString, int> placed;
  std::vector<Glyph> result;
  for (Glyph g : all) {
    const QString& rowKey = rowOf[rowEntity(g)];
    const int index = placed[rowKey]++;
    auto [placement, inserted] = placements.try_emplace(rowKey);
    RowPlacement& row = placement->second;
    if (inserted) {
      const int count = counts[rowKey];
      QPointF anchor;
      QPointF along(1.0, 0.0);
      QPointF normal(0.0, -1.0);
      QPointF start(12.0, -12.0);
      // Where a lone symbol of the row would be: a crowded row's compact
      // mark starts there (mitcad#4575).
      QPointF single = start;
      std::vector<QPointF> own;
      if (const auto p = g.at ? g.at : model.pointAt(g.entity)) {
        // None beside what the view leaves out (mitcad#6318).
        if (m_c.leftOut(*p)) {
          placements.erase(placement);
          continue;
        }
        anchor = m_c.toScreen(*p);
        own.push_back(anchor);
      } else if (const CurveData* c = model.curve(g.entity)) {
        const double middle = c->curve.isClosed() ? 3.0 * kPi / 4.0 : (c->curve.t0() + c->curve.t1()) / 2.0;
        // At the shown place of the curve nearest its middle (mitcad#6318:
        // a view's break can take the middle out).
        const std::optional<double> place = shownParameter(*c, middle);
        if (!place) {
          placements.erase(placement);
          continue;
        }
        const double t = *place;
        // An axis's line (mitcad#500): beside the axis near the origin,
        // where the axis is drawn.
        const V2 point =
            c->axis.isEmpty() ? c->curve.at(t) : unit(c->curve.b - c->curve.a) * (60.0 * m_c.pixel());
        anchor = m_c.toScreen(point);
        along = unitOf(m_c.toScreen(point + unit(c->curve.tangent(t))) - anchor);
        if (along.x() < 0) {
          along = -along;
        }
        normal = QPointF(along.y(), -along.x());
        start = normal * 14.0 - along * ((count - 1) / 2.0 * glyphRowStep(along));
        single = normal * 14.0;
        own = entityOutline(g.entity);
      } else {
        placements.erase(placement);
        continue;
      }
      // A single origin and advance for the whole row, even when the points
      // it groups project to slightly different positions.
      const double step = glyphRowStep(along);
      row.first = anchor + start;
      row.advance = along * step;
      const QRectF bounds = glyphRect(row.first).united(glyphRect(row.first + row.advance * (count - 1)));
      const GlyphRowPlace full = glyphRowPlace(bounds, normal, dimensionRects, placedRows, curves, own);
      const QPointF offset = full.offset;
      // A row of several symbols with no place nearby collapses into its
      // first symbol in a square frame when that finds one (mitcad#4575);
      // its symbols keep their displaced place, where the reveal draws
      // them, and later rows keep clear of both.
      const QRectF markFrame = glyphRect(anchor + single)
                                   .adjusted(-kGlyphMarkFrame, -kGlyphMarkFrame, kGlyphMarkFrame, kGlyphMarkFrame);
      std::vector<QRectF> symbols;
      for (int i = 0; i < count; ++i) {
        symbols.push_back(glyphRect(row.first + row.advance * i));
      }
      const std::optional<QPointF> markOffset =
          compactMarkOffset(full, symbols, markFrame, normal, dimensionRects, placedRows, curves, own);
      row.first += offset;
      placedRows.push_back(bounds.translated(offset));
      if (markOffset) {
        const QRectF frame = markFrame.translated(*markOffset);
        placedRows.push_back(frame);
        row.collapsed = true;
        Glyph mark = g;
        mark.rect = glyphRect(frame.center());
        mark.mark = true;
        mark.row = rowKey;
        mark.members = members[rowKey];
        result.push_back(mark);
        // The unfolded row's leader runs from the drawn mark to its nearest
        // symbol.
        const double nearest = QPointF::dotProduct(frame.center() - row.first, along) / step;
        const int member = qRound(std::clamp(nearest, 0.0, static_cast<double>(count - 1)));
        const QRectF symbol = glyphRect(row.first + row.advance * member);
        const QPointF from(std::clamp(symbol.center().x(), frame.left(), frame.right()),
                           std::clamp(symbol.center().y(), frame.top(), frame.bottom()));
        const QPointF to(std::clamp(frame.center().x(), symbol.left(), symbol.right()),
                         std::clamp(frame.center().y(), symbol.top(), symbol.bottom()));
        g.markLeader = QLineF(from, to);
      }
      if (std::hypot(offset.x(), offset.y()) > kGlyphMoveLimit) {
        const double nearest = QPointF::dotProduct(anchor - row.first, along) / step;
        const int member = qRound(std::clamp(nearest, 0.0, static_cast<double>(count - 1)));
        const QRectF symbol = glyphRect(row.first + row.advance * member);
        const QPointF edge(std::clamp(anchor.x(), symbol.left(), symbol.right()),
                           std::clamp(anchor.y(), symbol.top(), symbol.bottom()));
        g.leader = QLineF(anchor, edge);
      }
    }
    g.rect = glyphRect(row.first + row.advance * index);
    g.row = rowKey;
    g.collapsed = row.collapsed;
    result.push_back(g);
  }
  return result;
}

std::optional<double> SketchOverlay::shownParameter(const CurveData& c, double t) const {
  if (!c.axis.isEmpty() || !m_c.leftOut(c.curve.at(t))) {
    return t;
  }
  constexpr int kSteps = 64;
  const double t0 = c.curve.t0();
  const double t1 = c.curve.t1();
  for (int i = 1; i <= kSteps; ++i) {
    const double step = (t1 - t0) * i / kSteps;
    for (const double at : {t - step, t + step}) {
      if (at >= t0 && at <= t1 && !m_c.leftOut(c.curve.at(at))) {
        return at;
      }
    }
  }
  return std::nullopt;
}

std::vector<QPointF> SketchOverlay::entityOutline(const QString& entity) const {
  const SketchModel& model = m_c.model();
  std::vector<QPointF> outline;
  if (const auto p = model.pointAt(entity)) {
    if (!m_c.leftOut(*p)) {
      outline.push_back(m_c.toScreen(*p));
    }
  } else if (const CurveData* c = model.curve(entity)) {
    if (!c->axis.isEmpty()) {
      return outline; // an axis's line runs across the view
    }
    constexpr int kSamples = 64;
    const double t0 = c->curve.t0();
    const double t1 = c->curve.t1();
    for (int i = 0; i <= kSamples; ++i) {
      const V2 at = c->curve.at(t0 + (t1 - t0) * i / kSamples);
      if (!m_c.leftOut(at)) {
        outline.push_back(m_c.toScreen(at));
      }
    }
  }
  return outline;
}

SketchOverlay::Hit SketchOverlay::hitTest(const QPointF& position) const {
  Hit hit;
  if (!m_c.isActive()) {
    return hit;
  }
  // A hidden kind's ones too while the hover reveals them (mitcad#3205).
  const bool revealing = !m_c.revealedEntity().isEmpty();
  const auto laid = laidOut();
  if (m_c.showDimensions() || revealing) {
    for (const DimensionLayout& d : laid->dimensions()) {
      if (dimensionShown(d.id) && d.textRect.adjusted(-2, -2, 2, 2).contains(position)) {
        hit.kind = Hit::Kind::Dimension;
        hit.id = d.id;
        hit.area = d.textRect.adjusted(-2, -2, 2, 2);
        return hit;
      }
    }
  }
  // A constraint the step list reveals too (mitcad#3647).
  if (m_c.showConstraints() || revealing || m_c.stepRevealing()) {
    // What is drawn (mitcad#4575: a collapsed row's mark, its symbols only
    // while unfolded).
    for (const Glyph& g : laid->shownSymbols()) {
      if (glyphPickArea(g).contains(position)) {
        return glyphHit(g);
      }
    }
  }
  return hit;
}

std::vector<SketchOverlay::Hit> SketchOverlay::hitsIn(const QRectF& area, bool crossing) const {
  std::vector<Hit> hits;
  if (!m_c.isActive()) {
    return hits;
  }
  const auto held = [&area, crossing](const QRectF& rect) {
    return crossing ? area.intersects(rect) : area.contains(rect);
  };
  // A hidden kind's ones too while the hover reveals them (mitcad#3205).
  const bool revealing = !m_c.revealedEntity().isEmpty();
  const auto laid = laidOut();
  if (m_c.showDimensions() || revealing) {
    for (const DimensionLayout& d : laid->dimensions()) {
      if (dimensionShown(d.id) && held(d.textRect)) {
        Hit hit;
        hit.kind = Hit::Kind::Dimension;
        hit.id = d.id;
        hits.push_back(hit);
      }
    }
  }
  if (m_c.showConstraints() || revealing || m_c.stepRevealing()) {
    // What is drawn, as hitTest takes it (mitcad#4575).
    for (const Glyph& g : laid->shownSymbols()) {
      if (held(glyphBounds(g))) {
        Hit hit = glyphHit(g);
        hit.area = QRectF();
        hits.push_back(hit);
      }
    }
  }
  return hits;
}

QRectF SketchOverlay::dimensionTextRect(const QString& id) const {
  const auto laid = laidOut();
  for (const DimensionLayout& d : laid->dimensions()) {
    if (d.id == id) {
      return d.textRect;
    }
  }
  return QRectF();
}

bool SketchOverlay::isSelected(const QString& kind, const QString& id) const {
  for (const SelectionItem& item : m_c.host().selection()) {
    if (item.owner != m_c.uid()) {
      continue;
    }
    if (kind == QStringLiteral("constraint") && item.kind == SelectKind::SketchConstraint &&
        item.name == id) {
      return true;
    }
    if (kind == QStringLiteral("dimension") && item.kind == SelectKind::SketchDimension &&
        item.name == id) {
      return true;
    }
    if (kind == QStringLiteral("fix") && item.kind == SelectKind::SketchConstraint &&
        item.name == QStringLiteral("fix:") + id) {
      return true;
    }
  }
  return false;
}

void SketchOverlay::paintGlyph(QPainter& painter, const Glyph& glyph, bool selected,
                               bool hovered, bool conflicted) const {
  const QRectF r = glyph.rect;
  // An inactive constraint's (mitcad#721): pink, its frame dashed. One
  // that blocks a refused edit (mitcad#1566): the error's frame and fill.
  painter.setPen(conflicted       ? QPen(kConflictColor, 2.0)
                 : glyph.inactive ? QPen(kInactiveColor, 1.0, Qt::DashLine)
                                  : QPen(kGuideColor, 1.0));
  if (glyph.mark) {
    // A crowded row's compact mark (mitcad#4575): a square round the
    // symbol's box, in the box's pen, says that it stands for more.
    painter.setBrush(Qt::NoBrush);
    const double inset = 0.5; // the 1 px line inside the frame's bounds
    painter.drawRect(r.adjusted(-kGlyphMarkFrame + inset, -kGlyphMarkFrame + inset, kGlyphMarkFrame - inset,
                                kGlyphMarkFrame - inset));
  }
  painter.setBrush(selected           ? selectedColor()
                   : hovered          ? hoveredColor().lighter(150)
                   : conflicted       ? kConflictFill
                   : glyph.inactive   ? kInactiveFill
                                      : labelBox(225));
  painter.drawRoundedRect(r, 2.5, 2.5);
  const QColor ink = selected         ? QColor(Qt::white)
                     : conflicted     ? kConflictColor
                     : glyph.inactive ? kInactiveColor
                                      : kInk;
  painter.setPen(QPen(ink, 1.4, Qt::SolidLine, Qt::RoundCap, Qt::RoundJoin));
  painter.setBrush(Qt::NoBrush);
  // The symbol's strokes, shared with the 2D drafting's constraint
  // symbols (mitcad#4753).
  paintConstraintSymbolStrokes(painter, r.center(), r.width() / 2.0 - 3.0, glyph.type, ink);
}

void SketchOverlay::paintDimensionHalo(QPainter& painter, const DimensionShape& placed,
                                       const QColor& halo) {
  const DimensionShape shape = onDevicePixels(placed, painter);
  painter.setPen(QPen(halo, kDimensionHaloWidth, Qt::SolidLine, Qt::RoundCap, Qt::RoundJoin));
  painter.setBrush(Qt::NoBrush);
  for (const QLineF& line : shape.lines) {
    painter.drawLine(line);
  }
  for (const QPolygonF& arc : shape.arcs) {
    painter.drawPolyline(arc);
  }
  // The arrowheads outlined, then filled by `paintDimension`.
  painter.setPen(QPen(halo, kArrowHaloWidth, Qt::SolidLine, Qt::RoundCap, Qt::RoundJoin));
  painter.setBrush(halo);
  for (const auto& [tip, towards] : shape.arrows) {
    painter.drawPolygon(arrowHead(tip, towards));
  }
}

QRectF SketchOverlay::dimensionHalosBounds(const std::vector<HaloItem>& halos) {
  QRectF bounds;
  for (const HaloItem& item : halos) {
    if (item.shape != nullptr) {
      bounds |= haloBounds(*item.shape);
    }
  }
  return bounds;
}

std::vector<CurveStroke> SketchOverlay::curveStrokes(const SketchModel& model, const Projection& projection,
                                                     const SketchView& viewer, const QRectF& area) {
  std::vector<CurveStroke> strokes;
  if (area.isEmpty() || !projection.toScreen || projection.pixel <= 0.0) {
    return strokes;
  }
  const ConstrainedCurveLook& constrainedLook = viewer.constrainedCurveLook();
  const double projectedWidth = projectedCurveWidth(viewer.projectedLineWidth());
  // About 2 pixels apart, as the overlay's highlights sample them; on a
  // curved face no longer than its straight pieces (mitcad#1853).
  const double fine = projection.bend > 0.0 ? std::min(2.0 * projection.pixel, projection.bend)
                                            : 2.0 * projection.pixel;
  // A first look about 24 pixels apart finds the curves far from every
  // halo without sampling them finely: a chord that long strays from its
  // curve by less than its length.
  constexpr double kCoarsePixels = 24.0;
  const double coarse = std::max(fine, kCoarsePixels * projection.pixel);
  for (const CurveData& c : model.curves) {
    // Nor a body edge that Sketch Dimension's preview can pick
    // (mitcad#7744): the view draws it as a body's edge, which keeps the
    // halo over it, and a threaded body has thousands to sample.
    if (!c.axis.isEmpty() || BodyGeometry::isBodyId(c.id)) {
      continue;
    }
    // As OcctViewer::sketchCurveWidth draws it.
    const double width = c.reference                               ? projectedWidth
                         : constrainedLook.custom && c.constrained ? constrainedCurveWidth(constrainedLook.width)
                                                                   : kPlainCurveWidth;
    QPolygonF rough;
    for (const V2& p : c.curve.sample(coarse)) {
      rough << projection.toScreen(p);
    }
    const double grow = kCoarsePixels + width;
    if (rough.isEmpty() || !rough.boundingRect().adjusted(-grow, -grow, grow, grow).intersects(area)) {
      continue;
    }
    QPolygonF path;
    for (const V2& p : c.curve.sample(fine)) {
      path << projection.toScreen(p);
    }
    strokes.push_back(curveStroke(std::move(path), width));
  }
  return strokes;
}

int SketchOverlay::paintDimensionHalos(QPainter& painter, const std::vector<HaloItem>& halos, const QColor& halo,
                                       const std::vector<CurveStroke>& curves, const QRectF& view) {
  // Those that reach no curve painted as before; those that do into a
  // layer of their own, which the curves' strokes are cut out of.
  std::vector<const HaloItem*> meeting;
  QRectF area;
  const double opacity = painter.opacity();
  for (const HaloItem& item : halos) {
    if (item.shape == nullptr) {
      continue;
    }
    if (!curves.empty() && haloMeetsCurves(haloPieces(*item.shape), kDimensionHaloWidth, curves)) {
      meeting.push_back(&item);
      area |= haloBounds(*item.shape);
      continue;
    }
    painter.setOpacity(item.opacity);
    paintDimensionHalo(painter, *item.shape, halo);
  }
  painter.setOpacity(opacity);
  if (meeting.empty()) {
    return 0;
  }
  HaloLayer layer(painter, area & view);
  if (layer.isNull()) {
    return static_cast<int>(meeting.size()); // off the view: nothing of them shows
  }
  for (const HaloItem* item : meeting) {
    layer.painter().setOpacity(item->opacity);
    paintDimensionHalo(layer.painter(), *item->shape, halo);
  }
  layer.keepOff(curves);
  layer.drawOnto(painter);
  return static_cast<int>(meeting.size());
}

void SketchOverlay::paintDimension(QPainter& painter, const DimensionShape& placed,
                                   const QRectF& rect, const DimensionLabelLook& look, const QColor& lines,
                                   bool inactive) {
  paintDimensionLines(painter, placed, lines, inactive);
  painter.setPen(QPen(look.frame, 1.0));
  painter.setBrush(look.box);
  painter.drawRoundedRect(rect, 3, 3);
  painter.setPen(look.text);
  painter.drawText(rect, Qt::AlignCenter, placed.text);
}

void SketchOverlay::paintDimensionLines(QPainter& painter, const DimensionShape& placed, const QColor& lines,
                                        bool inactive) {
  const DimensionShape shape = onDevicePixels(placed, painter);
  // An inactive one (mitcad#721) dashed, its value on pink.
  painter.setPen(QPen(lines, 1.0, inactive ? Qt::DashLine : Qt::SolidLine));
  painter.setBrush(Qt::NoBrush);
  for (const QLineF& line : shape.lines) {
    painter.drawLine(line);
  }
  for (const QPolygonF& arc : shape.arcs) {
    painter.drawPolyline(arc);
  }
  painter.setPen(QPen(lines, 1.0));
  painter.setBrush(lines);
  for (const auto& [tip, towards] : shape.arrows) {
    painter.drawPolygon(arrowHead(tip, towards));
  }
}

std::pair<QColor, QColor> SketchOverlay::dimensionColors(bool driven, bool inactive, bool hovered, bool dark) {
  const QColor color = hovered    ? hoveredColor()
                       : inactive ? kInactiveColor
                       : driven   ? kDrivenColor
                                  : kDimensionColor;
  const QColor lines = !dark || hovered ? color
                       : inactive       ? kInactiveColorDark
                       : driven         ? kDrivenColorDark
                                        : kDimensionColorDark;
  return {color, lines};
}

std::vector<std::pair<QString, QColor>> SketchOverlay::idleHighlights() const {
  std::vector<std::pair<QString, QColor>> highlighted;
  // The palette's Show › Unconstrained (mitcad#5804): what is not fully
  // constrained, as the last solve says, under every other highlight (the
  // first layer), at the highlight's width in the SketchUnconstrained
  // role, see-through: a halo round the curve, not a selection. Free
  // points only while Show points is on.
  for (const QString& entity : unconstrainedHighlights()) {
    highlighted.emplace_back(entity, unconstrainedColor());
  }
  // The selected curves and points, over OCCT's highlight, which only
  // recolours them in lines one pixel wide on macOS. A tool takes the
  // clicks and the view shows no selection then.
  if (m_c.tool() == nullptr) {
    for (const SelectionItem& item : m_c.host().selection()) {
      if (item.owner == m_c.uid() &&
          (item.kind == SelectKind::SketchCurve || item.kind == SelectKind::SketchPoint)) {
        highlighted.emplace_back(item.name, selectedColor());
      }
    }
  }
  // The axes a command's input holds (Mirror's line, mitcad#876), which
  // the view's highlight cannot show.
  for (const QString& axis : m_c.host().sketchAxisPicks()) {
    highlighted.emplace_back(axis, selectedColor());
  }
  // What a refused edit's blocking constraints and dimensions are on
  // (mitcad#1566), in the hover's colour while the pointer is over its
  // message.
  const QColor conflict = m_c.conflictHovered() ? hoveredColor() : kConflictColor;
  for (const QString& entity : m_c.conflictEntities()) {
    highlighted.emplace_back(entity, conflict);
  }
  // A block open for an edit in place (mitcad#2110): its geometry in the
  // block's colour, apart from the rest of the sketch.
  if (const BlockInstanceData* open = m_c.openInstance()) {
    const QColor block = sketchRole(ColorRole::SelectLine);
    for (const QString& member : open->entities) {
      highlighted.emplace_back(member, block);
    }
  }
  // What a picking tool points at and has picked: a geometric
  // constraint's picks in the selection's colour (mitcad#3648), other
  // command inputs in the pick role's.
  const QColor pick = pickedColor();
  for (const QString& entity : m_c.picked()) {
    highlighted.emplace_back(entity, pick);
  }
  for (const auto& hovered : hoverHighlights()) {
    highlighted.push_back(hovered);
  }
  return highlighted;
}

QStringList SketchOverlay::unconstrainedHighlights() const {
  QStringList ids;
  if (!m_c.isActive() || !m_c.showUnconstrained()) {
    return ids;
  }
  const SketchModel& model = m_c.model();
  for (const QString& id : m_c.unconstrainedEntities()) {
    if (model.point(id) != nullptr && !m_c.showPoints()) {
      continue;
    }
    if (m_c.host().sketchItemPreviewed(id)) {
      continue; // a command's preview made it: not the sketch's yet (mitcad#6690)
    }
    ids << id;
  }
  return ids;
}

QColor SketchOverlay::unconstrainedColor() const {
  return sketchUnconstrainedHighlight(m_c.viewer().backgroundDark());
}

std::vector<std::pair<QString, QColor>> SketchOverlay::hoverHighlights() const {
  std::vector<std::pair<QString, QColor>> highlighted;
  if (!m_c.hover().isEmpty()) {
    highlighted.emplace_back(m_c.hover(), hoveredColor());
    // A block's instance is hovered as one (mitcad#2110).
    for (const QString& member : m_c.instanceMembers(m_c.hover())) {
      if (member != m_c.hover()) {
        highlighted.emplace_back(member, hoveredColor());
      }
    }
  }
  // The geometry of the hovered constraint symbol (mitcad#5820, GitHub
  // mitcad/Mitcad#1821), as a hovered curve or point is drawn.
  for (const QString& entity : symbolHoverEntities()) {
    if (entity != m_c.hover()) {
      highlighted.emplace_back(entity, hoveredColor());
    }
  }
  return highlighted;
}

QStringList SketchOverlay::symbolHoverEntities() const {
  QStringList entities;
  const QString symbol = m_c.hoverAnnotation();
  // Not while a tool or a command's panel takes the view's picks: the
  // symbol under the pointer is not what a click there does then.
  if (symbol.isEmpty() || !m_c.isActive() || m_c.tool() != nullptr || m_c.paused()) {
    return entities;
  }
  const SketchModel& model = m_c.model();
  // Projected geometry the Sketch Palette's filter hides stays hidden
  // (mitcad#3239).
  const bool projectedHidden = !m_c.projectedShown();
  for (const QString& entity : symbolParticipants(model, symbol)) {
    if (!(projectedHidden && projectedEntity(model, entity))) {
      entities << entity;
    }
  }
  return entities;
}

void SketchOverlay::logSymbolHover() {
  const QStringList entities = symbolHoverEntities();
  // "Sketch symbol hover: k12 shows c5 c7 in #e040e0", "joint:p3 shows p3
  // c5 c6 in ...", "p4 shows p4 in ..." (a Fix symbol), or "none".
  const QString line = entities.isEmpty() ? QStringLiteral("none")
                                          : QStringLiteral("%1 shows %2 in %3")
                                                .arg(m_c.hoverAnnotation(), entities.join(QLatin1Char(' ')),
                                                     hoveredColor().name());
  if (line != m_loggedSymbolHover) {
    m_loggedSymbolHover = line;
    qDebug().noquote() << QStringLiteral("Sketch symbol hover: %1").arg(line);
  }
}

QColor SketchOverlay::pickedColor() const {
  return m_c.pickedLook() == SketchController::PickedLook::Selection ? selectedColor() : kPickColor;
}

HighlightLayers SketchOverlay::highlightLayers(const std::vector<std::pair<QString, QColor>>& entities,
                                               HighlightSummary* summary) const {
  const SketchModel& model = m_c.model();
  // A body edge or vertex in the sketch plane (mitcad#256) as a sketch entity.
  const BodyGeometry& body = m_c.bodyGeometryShown();
  HighlightLayers layers;
  // As wide as Preferences › Display › Selected line width says (mitcad#1803).
  layers.strokeWidth = selectedEdgeWidth(savedSelectionLook().width);
  QStringList stroked;    // the entities drawn as strokes, once each
  QStringList balled;     // the entities drawn as balls, once each
  QStringList curves;     // the sketch curves among them, whose points get markers
  QSet<QString> points;   // the sketch points highlighted: their balls, no plain marker
  QStringList curveLines; // the sketch curves' line types, once per curve (mitcad#1619)
  const auto strokeOf = [&layers, &stroked](const QString& id, const QPolygonF& path, const QColor& tone,
                                            Qt::PenStyle pattern) {
    layers.strokes.push_back({path, tone, false, pattern, {}});
    if (!stroked.contains(id)) {
      stroked << id;
    }
  };
  const auto ballOf = [&layers, &balled](const QString& id, const QPointF& at, const QColor& tone) {
    layers.balls.push_back({at, tone});
    if (!balled.contains(id)) {
      balled << id;
    }
  };
  for (const auto& [entity, color] : entities) {
    const bool onBody = BodyGeometry::isBodyId(entity);
    // The sketch's origin and axes as picks (mitcad#500): the origin before
    // it has a point, an axis across the view.
    if (entity == originPick()) {
      if (!m_c.leftOut(V2{})) {
        ballOf(entity, m_c.toScreen(V2{}), color);
      }
      continue;
    }
    if (const QString axis = onBody ? QString() : model.axisOf(entity); !axis.isEmpty()) {
      if (m_c.viewer().leavesPartsOut()) {
        const AxesShape shape = axesShape();
        for (const QLineF& piece : axis == QStringLiteral("x") ? shape.xPieces : shape.yPieces) {
          strokeOf(entity, QPolygonF(QVector<QPointF>{piece.p1(), piece.p2()}), color, Qt::SolidLine);
        }
        continue;
      }
      const QPointF origin = m_c.toScreen(V2{});
      const double step = 100.0 * m_c.pixel();
      const QPointF along = m_c.screenAlong(axis == QStringLiteral("x") ? V2{1.0, 0.0} : V2{0.0, 1.0}, step);
      if (std::hypot(along.x(), along.y()) >= 1.0) {
        if (const std::optional<QLineF> line = lineAcross(origin, along, rect())) {
          QPolygonF across;
          across << line->p1() << line->p2();
          strokeOf(entity, across, color, Qt::SolidLine);
        }
      }
      continue;
    }
    // A body edge or vertex out of the plane (mitcad#866): where it is, thin
    // and dashed, and below what it projects to, as for one in the plane.
    if (const BodyItem* item = onBody ? body.item(entity) : nullptr; item != nullptr && !item->inPlane) {
      layers.strokes.push_back({m_c.bodyPath(*item), color, true, Qt::SolidLine, {}});
    }
    // A tangent handle (mitcad#3619): paintSplineHandles draws it in the
    // hover's or the pick's color.
    if (!onBody && model.isHandle(entity)) {
      continue;
    }
    if (const auto p = onBody ? body.pointAt(entity) : model.pointAt(entity)) {
      if (m_c.leftOut(*p)) {
        continue; // in a part the view leaves out (mitcad#6318)
      }
      ballOf(entity, m_c.toScreen(*p), color);
      if (!onBody) {
        points.insert(entity);
      }
      continue;
    }
    const CurveData* c = onBody ? nullptr : model.curve(entity);
    if (const Curve2* curve = onBody ? body.curve(entity) : c != nullptr ? &c->curve : nullptr) {
      // Bent with a curved face's sketch (mitcad#1768).
      const std::vector<V2> samples = curve->sample(2.0 * m_c.pixel());
      // Cut where the view leaves parts out (mitcad#6318); one path else.
      const std::vector<QPolygonF> pieces = m_c.screenPieces(samples);
      if (pieces.empty()) {
        continue;
      }
      // A sketch curve's highlight in the curve's own line type
      // (mitcad#1619): a selected or hovered construction line stays
      // dashed, a centre line dash-dot; a body's edge solid.
      const Qt::PenStyle lineStyle = c != nullptr ? sketchCurvePenStyle(c->construction, c->centerline) : Qt::SolidLine;
      strokeOf(entity, pieces.front(), color, lineStyle);
      // Its dashes the view's own pieces of the curve (mitcad#3076): one
      // clean stroke over the curve's dashes, not Qt's pattern from the
      // curve's start, which lengthens with the pen.
      if (lineStyle != Qt::SolidLine) {
        for (const std::vector<V2>& piece :
             laidDashes(*curve, samples, lineStyle, m_c.viewer().sketchDashPeriod())) {
          for (const QPolygonF& shown : m_c.screenPieces(piece)) {
            layers.strokes.back().dashes.push_back(shown);
          }
        }
      } else {
        for (std::size_t i = 1; i < pieces.size(); ++i) {
          strokeOf(entity, pieces[i], color, lineStyle);
        }
      }
      if (c != nullptr && !curves.contains(entity)) {
        curves << entity;
        curveLines << penStyleName(lineStyle);
      }
    }
  }
  // The highlighted curves' end, centre, fit and control points as the view
  // shows them (ModelShapes' sketchEntities: not an axis line's far end, of
  // a derived offset's spline only its ends), each once, unless highlighted
  // itself. While Show points is off (mitcad#1705) only their centres
  // (mitcad#3669), and those only while Show center points is on
  // (mitcad#4705): the view draws no marker under the others either
  // (sketchPointMarkerKind decides for both).
  const bool dark = m_c.viewer().backgroundDark();
  const bool allPoints = m_c.showPoints();
  const bool centres = m_c.viewer().sketchCentresShown();
  QSet<QString> marked;
  for (const QString& id : curves) {
    const CurveData* c = model.curve(id);
    if (c == nullptr) {
      continue;
    }
    for (const QString& pointId : c->points) {
      const PointData* point = model.point(pointId);
      if (point == nullptr || marked.contains(pointId) || points.contains(pointId) || !point->axis.isEmpty() ||
          m_c.leftOut(point->at) ||
          (point->derived && pointId != c->start && pointId != c->end && pointId != c->center) ||
          sketchPointMarkerKind(allPoints, centres, pointId == c->center, false) != PointMarkerKind::Marker) {
        continue;
      }
      marked.insert(pointId);
      const PointState state = point->reference      ? PointState::Reference
                               : point->construction ? PointState::Construction
                               : point->constrained  ? PointState::Constrained
                                                     : PointState::Free;
      layers.markers.push_back({m_c.toScreen(point->at), pointMarkerLook(state, dark)});
    }
  }
  if (summary != nullptr) {
    summary->curves = static_cast<int>(stroked.size());
    summary->points = static_cast<int>(balled.size());
    summary->markers = static_cast<int>(layers.markers.size());
    summary->curveLines = curveLines;
    for (const HighlightStroke& stroke : layers.strokes) {
      if (!stroke.dashes.empty()) {
        ++summary->laidStrokes;
        summary->laidPieces += static_cast<int>(stroke.dashes.size());
      }
    }
    // The order paintHighlightLayers paints in.
    summary->markersOver = markersOverHighlights(highlightPassOrder());
  }
  return layers;
}

void SketchOverlay::paintHighlights(QPainter& painter,
                                    const std::vector<std::pair<QString, QColor>>& entities) const {
  paintHighlightLayers(painter, highlightLayers(entities, nullptr));
}

void SketchOverlay::logHighlights() {
  if (!m_c.isActive()) {
    return;
  }
  HighlightSummary summary;
  const std::vector<std::pair<QString, QColor>> highlighted = idleHighlights();
  highlightLayers(highlighted, &summary);
  logHighlightSummary(summary);
  // The hovered symbol's geometry (mitcad#5820): gone as a tool starts.
  logSymbolHover();
  // "Sketch overlay hover: c1 in #e040e0" (mitcad#3270): the entity under
  // the pointer and the colour the overlay paints it in (the last of its
  // highlights, drawn over the others), or "none".
  QString hover = QStringLiteral("none");
  if (!m_c.hover().isEmpty()) {
    for (const auto& [entity, color] : highlighted) {
      if (entity == m_c.hover()) {
        hover = QStringLiteral("%1 in %2").arg(entity, color.name());
      }
    }
  }
  if (hover != m_loggedHover) {
    m_loggedHover = hover;
    qDebug().noquote() << QStringLiteral("Sketch overlay hover: %1").arg(hover);
  }
  // "Sketch overlay picks: c3 in #00ffff" (mitcad#3648): a picking tool's
  // accepted picks and the colour the overlay paints them in, or "none".
  const QString picks = m_c.picked().isEmpty()
                            ? QStringLiteral("none")
                            : QStringLiteral("%1 in %2").arg(m_c.picked().join(QStringLiteral(", ")),
                                                             pickedColor().name());
  if (picks != m_loggedPicks) {
    m_loggedPicks = picks;
    qDebug().noquote() << QStringLiteral("Sketch overlay picks: %1").arg(picks);
  }
  // "Sketch overlay unconstrained: c4, p5 in #005c5c" (mitcad#5804): what
  // Show › Unconstrained highlights now and in which colour (without its
  // see-through), or "none"; after each solve, as constraints change.
  const QStringList freeIds = unconstrainedHighlights();
  const QString unconstrained =
      freeIds.isEmpty() ? QStringLiteral("none")
                     : QStringLiteral("%1 in %2").arg(freeIds.join(QStringLiteral(", ")),
                                                      sketchRole(ColorRole::SketchUnconstrained,
                                                                 m_c.viewer().backgroundDark())
                                                          .name());
  if (unconstrained != m_loggedUnconstrained) {
    m_loggedUnconstrained = unconstrained;
    qDebug().noquote() << QStringLiteral("Sketch overlay unconstrained: %1").arg(unconstrained);
  }
}

void SketchOverlay::logPreviewedDimensions() {
  if (!m_c.isActive()) {
    return;
  }
  QStringList previewedIds;
  if (m_c.showDimensions()) {
    for (const DimensionData& d : m_c.model().dimensions) {
      if (m_c.host().sketchItemPreviewed(d.id)) {
        previewedIds << d.id;
      }
    }
  }
  const QString previewed =
      previewedIds.isEmpty()
          ? QStringLiteral("none")
          : QStringLiteral("%1 in %2").arg(previewedIds.join(QStringLiteral(", ")), kPreviewColor.name());
  if (previewed != m_loggedPreviewed) {
    m_loggedPreviewed = previewed;
    qDebug().noquote() << QStringLiteral("Sketch dimensions of the preview: %1").arg(previewed);
  }
}

void SketchOverlay::logHighlightSummary(const HighlightSummary& summary) {
  const QString line =
      QStringLiteral("point markers %1 highlights; %2 curve%3, %4 point%5 highlighted, %6 marker%7 over them")
          .arg(summary.markersOver ? QStringLiteral("over") : QStringLiteral("under"))
          .arg(summary.curves)
          .arg(summary.curves == 1 ? QString() : QStringLiteral("s"))
          .arg(summary.points)
          .arg(summary.points == 1 ? QString() : QStringLiteral("s"))
          .arg(summary.markers)
          .arg(summary.markers == 1 ? QString() : QStringLiteral("s"));
  if (line != m_loggedHighlights) {
    m_loggedHighlights = line;
    qDebug().noquote() << QStringLiteral("Sketch overlay: %1").arg(line);
  }
  // "Sketch overlay lines: 1 dashed" (mitcad#1619): how many highlighted
  // sketch curves are drawn in each line type.
  QStringList counts;
  for (const Qt::PenStyle pattern : {Qt::SolidLine, Qt::DashLine, Qt::DashDotLine}) {
    const QString name = penStyleName(pattern);
    const int count = static_cast<int>(summary.curveLines.count(name));
    if (count > 0) {
      counts << QStringLiteral("%1 %2").arg(count).arg(name);
    }
  }
  const QString lines = counts.isEmpty() ? QStringLiteral("none") : counts.join(QStringLiteral(", "));
  if (lines != m_loggedHighlightLines) {
    m_loggedHighlightLines = lines;
    qDebug().noquote() << QStringLiteral("Sketch overlay lines: %1").arg(lines);
  }
  // "Sketch overlay laid dashes: 2 strokes, 14 pieces" (mitcad#3076): the
  // highlights of dashed and dash-dot curves painted as the view's pieces
  // of the curve (the hover over the selection is a second stroke).
  const QString laid = summary.laidStrokes == 0
                           ? QStringLiteral("none")
                           : QStringLiteral("%1 stroke%2, %3 pieces")
                                 .arg(summary.laidStrokes)
                                 .arg(summary.laidStrokes == 1 ? QString() : QStringLiteral("s"))
                                 .arg(summary.laidPieces);
  if (laid != m_loggedLaidDashes) {
    m_loggedLaidDashes = laid;
    qDebug().noquote() << QStringLiteral("Sketch overlay laid dashes: %1").arg(laid);
  }
  // "Sketch overlay highlight look: 4 px, selection color #1f7aff"
  // (mitcad#1803): the width the highlighted curves are painted with and
  // the selection's colour, as Preferences › Display says.
  const QString look = QStringLiteral("%1 px, selection color %2")
                           .arg(selectedEdgeWidth(savedSelectionLook().width))
                           .arg(selectedColor().name());
  if (look != m_loggedHighlightLook) {
    m_loggedHighlightLook = look;
    qDebug().noquote() << QStringLiteral("Sketch overlay highlight look: %1").arg(look);
  }
  // "Sketch overlay hover color: #e040e0" (mitcad#3270): the colour the
  // overlay paints hovered curves, points, constraint symbols and
  // dimensions in, as Preferences › Display says.
  const QString hover = hoveredColor().name();
  if (hover != m_loggedHoverColor) {
    m_loggedHoverColor = hover;
    qDebug().noquote() << QStringLiteral("Sketch overlay hover color: %1").arg(hover);
  }
}

void SketchOverlay::paintChain(QPainter& painter, const QStringList& anchors, const QColor& color) const {
  const SketchModel& model = m_c.model();
  QPolygonF chain;
  for (const QString& id : anchors) {
    if (const auto p = model.anchorAt(id)) {
      chain << m_c.toScreen(*p);
    }
  }
  painter.setPen(QPen(color, 1.5, Qt::DashLine, Qt::RoundCap, Qt::RoundJoin));
  painter.setBrush(Qt::NoBrush);
  painter.drawPolyline(chain);
  for (int i = 0; i < chain.size(); ++i) {
    const QPointF at = chain.at(i);
    painter.setPen(QPen(color, 1.0));
    painter.setBrush(color);
    painter.drawEllipse(at, 3.0, 3.0);
    const QString number = QString::number(i + 1);
    const QRectF rect = textRect(at + QPointF(-12.0, 14.0), number);
    painter.setBrush(labelBox(230));
    painter.drawRoundedRect(rect, 3, 3);
    painter.drawText(rect, Qt::AlignCenter, number);
  }
}

void SketchOverlay::paintPreviewHalo(QPainter& painter, const DimensionShape& shape, const SketchModel& model) const {
  const std::vector<HaloItem> halos{{&shape, painter.opacity()}};
  const Projection proj = projection();
  SketchView& viewer = m_c.viewer();
  paintDimensionHalos(painter, halos, viewer.sketchHaloColor(),
                      curveStrokes(model, proj, viewer, dimensionHalosBounds(halos)), QRectF(rect()));
}

void SketchOverlay::paintPreview(QPainter& painter, const ToolPreview& preview) const {
  for (const ToolPreview::Path& path : preview.paths) {
    QColor color = kPreviewColor;
    Qt::PenStyle style = Qt::SolidLine;
    double width = 2.0;
    switch (path.style) {
    case ToolPreview::Style::Draw:
      if (m_c.construction()) {
        color = constructionPreview();
        style = Qt::DashLine;
      }
      break;
    case ToolPreview::Style::Construction:
      color = constructionPreview();
      style = Qt::DashLine;
      break;
    case ToolPreview::Style::Highlight:
      color = kPickColor;
      width = 3.5;
      break;
    case ToolPreview::Style::Remove:
      color = kRemoveColor;
      width = 3.5;
      style = Qt::DashLine;
      break;
    case ToolPreview::Style::Guide:
      color = kGuideColor;
      width = 1.0;
      style = Qt::DashLine;
      break;
    }
    painter.setPen(QPen(color, width, style, Qt::RoundCap, Qt::RoundJoin));
    painter.setBrush(Qt::NoBrush);
    // Bent with a curved face's sketch (mitcad#1768).
    for (const QPolygonF& piece : m_c.screenPieces(path.points, path.closed)) {
      painter.drawPolyline(piece);
    }
  }
  painter.setPen(QPen(kPreviewColor, 1.2));
  painter.setBrush(Qt::white);
  for (const V2& p : preview.points) {
    if (m_c.leftOut(p)) {
      continue;
    }
    const QPointF s = m_c.toScreen(p);
    painter.drawRect(QRectF(s.x() - 3, s.y() - 3, 6, 6));
  }
  for (const auto& [at, text] : preview.labels) {
    const QRectF rect = textRect(m_c.toScreen(at), text);
    painter.setPen(QPen(kPreviewColor, 1.0));
    painter.setBrush(labelBox(230));
    painter.drawRoundedRect(rect, 3, 3);
    painter.drawText(rect, Qt::AlignCenter, text);
  }
  // A dimension being placed is drawn as it will be, in the preview's colour.
  const DimensionLabelLook previewLook =
      dimensionLabelLook(kPreviewColor, {false, false, false, true}, m_c.darkFields());
  if (preview.dimension) {
    const DimensionData& d = *preview.dimension;
    const SketchModel& model = preview.model != nullptr ? *preview.model : m_c.model();
    const DimensionShape shape = dimensionShape(d, model, projection(), dimensionText(d));
    if (shape.valid) {
      paintPreviewHalo(painter, shape, model);
      const QRectF box = textRect(shape.textAt, shape.text);
      paintDimension(painter, shape, box, previewLook, kPreviewColor);
      // Where the value was shown, for the log of where the placing click
      // puts it (mitcad#4792).
      m_previewValue = box.center();
      // Sketch Dimension's value moved off a second pick under the pointer
      // (mitcad#4689): joined to the pointer by the fields' leader, which
      // stops short of what the pointer is over.
      if (preview.dimensionLeaderTo) {
        if (const auto leader = pointerLeader(box, m_c.toScreen(*preview.dimensionLeaderTo))) {
          painter.setPen(QPen(kPreviewColor, 1.0, Qt::DashLine, Qt::RoundCap));
          painter.setBrush(Qt::NoBrush);
          painter.drawLine(*leader);
        }
      }
    }
  }
  for (const auto& value : preview.fieldDimensions) {
    const QRectF field = m_c.fieldRect(value.field);
    // A field moved off its value (mitcad#4283): the dimension stays at the
    // value's place, joined to the field by a thin dashed leader in its
    // colour; else it is drawn through the field.
    const std::optional<QPointF> valuePlace = m_c.fieldValuePlace(value.field);
    const auto at = m_c.sketchAtF(valuePlace.value_or(field.center()));
    if (field.isEmpty() || !at) {
      continue;
    }
    DimensionData dimension = value.dimension;
    dimension.text = *at;
    const auto shape = dimensionShape(dimension, value.model, projection(), QString());
    if (!shape.valid) {
      continue;
    }
    paintPreviewHalo(painter, shape, value.model);
    if (!valuePlace) {
      paintDimension(painter, shape, field, previewLook, kPreviewColor);
      continue;
    }
    paintDimensionLines(painter, shape, kPreviewColor);
    if (const auto leader = fieldLeader(field, shape.textAt)) {
      painter.setPen(QPen(kPreviewColor, 1.0, Qt::DashLine, Qt::RoundCap));
      painter.setBrush(Qt::NoBrush);
      painter.drawLine(*leader);
    }
  }
  if (!preview.glyph.isEmpty() && m_c.cursorInView()) {
    Glyph glyph;
    glyph.type = preview.glyph;
    // Beside the geometry it constrains, or above left of the cursor (the
    // typed values are below right of it).
    const QPointF at = preview.glyphAt ? m_c.toScreen(*preview.glyphAt) + QPointF(8, -24)
                                       : m_c.cursor() + QPointF(-34, -30);
    glyph.rect = QRectF(at.x(), at.y(), kGlyphSize, kGlyphSize);
    paintGlyph(painter, glyph, false, true);
  }
  // The auto constraints the next click adds, in a row below right of
  // their place (the inferred glyph is above it).
  if (!preview.marks.isEmpty() && preview.marksAt && m_c.cursorInView()) {
    const QPointF at = m_c.toScreen(*preview.marksAt) + QPointF(8, 8);
    for (int i = 0; i < preview.marks.size(); ++i) {
      Glyph glyph;
      glyph.type = preview.marks.at(i);
      glyph.rect = QRectF(at.x() + i * (kGlyphSize + 3), at.y(), kGlyphSize, kGlyphSize);
      paintGlyph(painter, glyph, false, true);
    }
  }
}

void SketchOverlay::paintSnap(QPainter& painter) const {
  // The lines a drawing tool acquired for their extensions (mitcad#2035):
  // a small cross at each one's middle, while the tool runs.
  if (m_c.tool() != nullptr) {
    painter.setPen(QPen(kGuideColor, 1.5));
    for (const QString& id : m_c.acquiredLines()) {
      const CurveData* line = m_c.model().curve(id);
      if (line == nullptr || !line->isLine()) {
        continue;
      }
      const QPointF m = m_c.toScreen(line->curve.middle());
      constexpr double arm = 4.0;
      painter.drawLine(QPointF(m.x() - arm, m.y()), QPointF(m.x() + arm, m.y()));
      painter.drawLine(QPointF(m.x(), m.y() - arm), QPointF(m.x(), m.y() + arm));
    }
  }
  // The points acquired for their alignment guides (mitcad#4282): a level
  // and a plumb stroke through each, longer than a point's marker. They and
  // the dashed guides below are what the value fields keep off too
  // (mitcad#7600).
  const AlignmentCues cues = m_c.alignmentCues();
  if (!cues.sources.empty()) {
    painter.setPen(QPen(kGuideColor, 1.5));
    for (const QPointF& source : cues.sources) {
      for (const QLineF& stroke : sourceStrokes(source)) {
        painter.drawLine(stroke);
      }
    }
  }
  // A constraint tool's pick of a line's or arc's midpoint (mitcad#3356):
  // the drawing tools' midpoint marker where the pointer is over it.
  if (m_c.tool() != nullptr && m_c.cursorInView() && m_c.model().isMidpoint(m_c.hover())) {
    if (const auto mid = m_c.model().pointAt(m_c.hover())) {
      paintSnapMarker(painter, SnapMarker::Midpoint, m_c.toScreen(*mid), kSnapColor);
    }
  }
  // Level or plumb with an acquired point (mitcad#4282): a dashed guide, in
  // the tools' Guide style, from the point to the snapped point, both at a
  // crossing of two guides. With Preferences › Sketch › Snap to alignment
  // guides off (mitcad#5755) they are drawn the same near the point's
  // lines, but without a marker; the tool's own snap is drawn below.
  if (!cues.guides.empty()) {
    painter.setPen(QPen(kGuideColor, 1.0, Qt::DashLine, Qt::RoundCap, Qt::RoundJoin));
    painter.setBrush(Qt::NoBrush);
    for (const QList<QPointF>& guide : cues.guides) {
      painter.drawPolyline(guide.constData(), static_cast<int>(guide.size()));
    }
  }
  // On a guide, where the tool puts its point (mitcad#7599).
  const Snap snap = m_c.placedSnap();
  // What the Object snap menu's action for the next point picked
  // (mitcad#8194), and a dashed line from its first point to the place it
  // gives (From's offset) or to the second (Mid Between 2 Points).
  if (const std::vector<Snap> picks = m_c.snapOnceMarks(); !picks.empty()) {
    if (snap.kind == Snap::Kind::Placed && m_c.cursorInView()) {
      ToolPreview preview;
      preview.line(picks.front().at, picks.size() > 1 ? picks.back().at : snap.at, ToolPreview::Style::Guide);
      paintPreview(painter, preview);
    }
    for (const Snap& pick : picks) {
      const SnapMarker marker = snapMarkerOf(pick);
      paintSnapMarker(painter, marker == SnapMarker::None ? SnapMarker::Point : marker, m_c.toScreen(pick.at), kSnapColor);
    }
  }
  if (!snap.onGeometry() || !m_c.cursorInView()) {
    return;
  }
  // On an acquired line's extension: dashed guides from the line's nearer
  // end to the snapped point, in the tools' Guide style.
  if (const auto guides = extensionGuides(m_c.model(), snap); !guides.empty()) {
    ToolPreview preview;
    for (const auto& [from, to] : guides) {
      preview.line(from, to, ToolPreview::Style::Guide);
    }
    paintPreview(painter, preview);
  }
  // Where the plane cuts a body, or a circular edge out of the plane
  // (mitcad#2324): the curve snapped to is drawn while it is hovered, in
  // the tools' Guide style; the sections are never drawn otherwise.
  if (snap.onSection() || (snap.kind == Snap::Kind::BodyEdgeCenter && !snap.bodyItem.inPlane)) {
    ToolPreview preview;
    preview.curve(snap.bodyItem.curve, 2.0 * m_c.pixel(), ToolPreview::Style::Guide);
    paintPreview(painter, preview);
  }
  // The snap's marker (mitcad#4442, SnapMarkers.hpp): thin, one scale for
  // every kind.
  paintSnapMarker(painter, snapMarkerOf(snap), m_c.toScreen(snap.at), kSnapColor);
}

void SketchOverlay::paintPointerBadges(QPainter& painter) const {
  // A drawing tool with Sketch precision cross off (mitcad#4442): the
  // tool's badge and the Construction badge beside the view's arrow, as
  // the cross carried them (framework/Cursors.hpp).
  const SketchView& viewer = m_c.viewer();
  if (m_c.tool() == nullptr || !m_c.cursorInView() || !viewer.sketchBadgesAtArrow()) {
    return;
  }
  mitcad::paintPointerBadges(painter, m_c.cursor(), viewer.sketchToolIcon(), viewer.sketchConstructionBadge());
}

void SketchOverlay::paintCommandPicks(QPainter& painter) const {
  std::vector<QPointF> places;
  for (const QString& pick : m_c.host().sketchSnapPicks()) {
    if (const auto at = pickPlace(m_c.model(), pick)) {
      places.push_back(m_c.toScreen(*at));
    }
  }
  painter.save();
  if (places.size() >= 2) {
    painter.setPen(QPen(kPickColor, 1.5, Qt::DashLine));
    painter.drawLine(places[0], places[1]);
  }
  painter.setPen(QPen(kPickColor, 1.5));
  painter.setBrush(kPickColor);
  for (const QPointF& place : places) {
    painter.drawEllipse(place, 3.5, 3.5);
  }
  // What a command that takes the pointer draws (mitcad#2674: Trace
  // Image's live path, brushed bands, dragged box and fixed points).
  for (const SketchGuide& guide : m_c.host().sketchGuides()) {
    std::vector<V2> points;
    points.reserve(guide.points.size());
    for (const auto& p : guide.points) {
      points.push_back(V2{p[0], p[1]});
    }
    if (points.empty()) {
      continue;
    }
    painter.setBrush(Qt::NoBrush);
    switch (guide.style) {
    case SketchGuide::Style::Line:
      painter.setPen(QPen(kPreviewColor, 2.0, Qt::SolidLine, Qt::RoundCap, Qt::RoundJoin));
      painter.drawPolyline(m_c.screenPath(points, guide.closed));
      break;
    case SketchGuide::Style::Band: {
      QColor band = kPickColor;
      band.setAlpha(70);
      const double width = std::max(2.0, guide.width / std::max(m_c.pixel(), 1e-9));
      painter.setPen(QPen(band, width, Qt::SolidLine, Qt::RoundCap, Qt::RoundJoin));
      const QPolygonF path = m_c.screenPath(points, guide.closed);
      if (path.size() == 1) {
        painter.drawPoint(path.first());
      } else {
        painter.drawPolyline(path);
      }
      break;
    }
    case SketchGuide::Style::Outline:
      painter.setPen(QPen(kGuideColor, 1.5, Qt::DashLine));
      painter.drawPolyline(m_c.screenPath(points, guide.closed));
      break;
    case SketchGuide::Style::Points:
      painter.setPen(QPen(kPickColor, 1.5));
      painter.setBrush(kPickColor);
      for (const V2& p : points) {
        painter.drawEllipse(m_c.toScreen(p), 3.5, 3.5);
      }
      break;
    }
  }
  if (const auto shape = m_c.handleShape()) {
    // Each arrow from its start (the square's center, or a pattern's first
    // copy, mitcad#1640), with its head at the tip; the part dragged in the
    // selection's color. An arrow that drags nothing (a pattern's direction
    // of Quantity 1) is not drawn (mitcad#3895: no handle is shown that
    // cannot be dragged).
    const auto arrow = [&painter](const QPointF& from, const QPointF& tip, bool dragged, bool hidden) {
      if (hidden) {
        return;
      }
      const QColor color = dragged ? selectedColor() : kSnapColor;
      painter.setPen(QPen(color, 2.0, Qt::SolidLine, Qt::RoundCap));
      painter.drawLine(from, tip);
      const QPointF back = from - tip;
      const double length = std::hypot(back.x(), back.y());
      if (length <= 0.0) {
        return;
      }
      const QPointF unit = back / length;
      const QPointF across(-unit.y(), unit.x());
      constexpr double head = 9.0;
      painter.setBrush(color);
      painter.drawPolygon(QPolygonF{tip, tip + unit * head + across * (head * 0.45),
                                    tip + unit * head - across * (head * 0.45)});
    };
    arrow(shape->xFrom, shape->xTip, shape->dragged == 'x' || shape->dragged == 'b', shape->hidden[0]);
    arrow(shape->yFrom, shape->yTip, shape->dragged == 'y' || shape->dragged == 'b', shape->hidden[1]);
    if (shape->square) {
      const QColor square = shape->dragged == 'b' ? selectedColor() : kSnapColor;
      painter.setPen(QPen(square, 1.5));
      painter.setBrush(shape->dragged == 'b' ? QBrush(square) : QBrush(labelBox(220)));
      painter.drawRect(QRectF(shape->center.x() - 5.0, shape->center.y() - 5.0, 10.0, 10.0));
    }
  }
  painter.restore();
  if (m_c.commandSnapping()) {
    paintSnap(painter);
  }
}

void SketchOverlay::paintCurvatureComb(QPainter& painter) const {
  const CurvatureCombDrawing& comb = m_c.curvatureComb();
  // Also a command's preview combs (mitcad#4133).
  if (!m_c.curvatureCombShown() || comb.empty()) {
    return;
  }
  // What an inspection points at (the role table's PreviewTarget), by the
  // view's background.
  const QColor color = sketchRole(ColorRole::PreviewTarget, m_c.viewer().backgroundDark());
  const auto at = [this](const CombPoint& p) { return m_c.toScreen(V2{p[0], p[1]}); };
  painter.save();
  painter.setRenderHint(QPainter::Antialiasing, true);
  painter.setBrush(Qt::NoBrush);
  painter.setPen(QPen(color, 1.0));
  for (const auto& [from, to] : comb.teethLines()) {
    painter.drawLine(at(from), at(to));
  }
  painter.setPen(QPen(color, 1.6));
  for (const auto& [from, to] : comb.envelopeLines()) {
    painter.drawLine(at(from), at(to));
  }
  // A kept analysis' teeth and portions under its Radius Limit
  // (mitcad#5804) in the under-limit color, as the view's overlay draws
  // them outside the sketch.
  const QColor under = sketchRole(ColorRole::PrintThin, m_c.viewer().backgroundDark());
  painter.setPen(QPen(under, 1.0));
  for (const auto& [from, to] : comb.underTeethLines()) {
    painter.drawLine(at(from), at(to));
  }
  painter.setPen(QPen(under, 2.4));
  for (const auto& [from, to] : comb.portionLines()) {
    painter.drawLine(at(from), at(to));
  }
  // An inflection: a ring round the point, with the background's tone
  // inside, so it reads over the curve and the teeth.
  painter.setPen(QPen(color, 2.0));
  painter.setBrush(m_c.viewer().sketchHaloColor());
  for (const CombPoint& p : comb.inflections) {
    painter.drawEllipse(at(p), 5.0, 5.0);
  }
  painter.restore();
}

void SketchOverlay::paintSplineHandles(QPainter& painter) const {
  const std::vector<SketchController::HandleTip> tips = m_c.splineHandleTips();
  if (tips.empty()) {
    return;
  }
  // Manipulators take the handles' role (docs/ui-conventions.md): a line
  // from the fit point to each tip, solid with a filled grip where the
  // point has a tangent of its own, dashed with a hollow one where it is
  // automatic.
  const QColor color = sketchRole(ColorRole::Handle, m_c.viewer().backgroundDark());
  painter.save();
  painter.setRenderHint(QPainter::Antialiasing, true);
  for (const SketchController::HandleTip& tip : tips) {
    const QPointF at = m_c.toScreen(tip.at);
    const QPointF to = m_c.toScreen(tip.tip);
    // A handle a tool picks (mitcad#3619) in the hover or selection color,
    // as the tool's other picks.
    const QString id = SketchModel::handleId(tip.curve, tip.point, tip.after);
    const QColor shown = m_c.picked().contains(id) ? selectedColor() : m_c.hover() == id ? hoveredColor() : color;
    painter.setPen(QPen(shown, 1.2, tip.own ? Qt::SolidLine : Qt::DashLine));
    painter.setBrush(Qt::NoBrush);
    painter.drawLine(at, to);
    painter.setPen(QPen(shown, 1.5));
    painter.setBrush(tip.own ? QBrush(shown) : QBrush(m_c.viewer().sketchHaloColor()));
    painter.drawEllipse(to, SketchController::kHandleGripPixels, SketchController::kHandleGripPixels);
  }
  painter.restore();
}

void SketchOverlay::paintOpenEnds(QPainter& painter) {
  const std::vector<OpenEndData>& ends = m_c.model().openEnds;
  const std::vector<V2>& touching = m_c.model().touchingEnds;
  const bool shown = m_c.showOpenEnds();
  const bool dark = m_c.viewer().backgroundDark();
  if (shown && (!ends.empty() || !touching.empty())) {
    // A hollow square (mitcad#5753: the request's red squares) a few
    // pixels wider than a point's marker, whatever the zoom: the point and
    // its curve show inside it and are picked through it as ever (the
    // overlay takes no clicks). Its red is SketchOpenEnd's, told apart
    // from an error by the shape.
    constexpr double kHalf = 6.0;
    const QColor color = sketchRole(ColorRole::SketchOpenEnd, dark);
    painter.save();
    painter.setRenderHint(QPainter::Antialiasing, true);
    painter.setPen(QPen(color, 2.0, Qt::SolidLine, Qt::SquareCap, Qt::MiterJoin));
    painter.setBrush(Qt::NoBrush);
    for (const OpenEndData& end : ends) {
      const QPointF at = m_c.toScreen(end.at);
      painter.drawRect(QRectF(at.x() - kHalf, at.y() - kHalf, 2.0 * kHalf, 2.0 * kHalf));
    }
    // A hollow circle as wide round each end that touches a curve but is not
    // attached (mitcad#7657): the join is there, but nothing holds it.
    for (const V2& end : touching) {
      painter.drawEllipse(m_c.toScreen(end), kHalf, kHalf);
    }
    painter.restore();
  }
  // "Sketch open ends drawn: 6 on a dark background" (or "none"), and the
  // same of the touching ends, for UI tests.
  const auto logDrawn = [shown, dark](const QString& what, std::size_t count, QString& logged) {
    const QString line = shown && count > 0
                             ? QStringLiteral("Sketch %1 drawn: %2 on a %3 background")
                                   .arg(what)
                                   .arg(static_cast<qulonglong>(count))
                                   .arg(dark ? QStringLiteral("dark") : QStringLiteral("light"))
                             : QStringLiteral("Sketch %1 drawn: none").arg(what);
    if (line != logged) {
      logged = line;
      qDebug().noquote() << line;
    }
  };
  logDrawn(QStringLiteral("open ends"), ends.size(), m_loggedOpenEnds);
  logDrawn(QStringLiteral("touching ends"), touching.size(), m_loggedTouchingEnds);
}

void SketchOverlay::paintControlPolygons(QPainter& painter) {
  const SketchModel& model = m_c.model();
  const bool dark = m_c.viewer().backgroundDark();
  QStringList logged;
  QStringList shown;
  // The segments the constraint or dimension under the pointer and the
  // selected ones name (mitcad#4706).
  const auto namedBy = [&model](const QString& id) {
    QStringList out;
    QJsonObject json;
    if (const ConstraintData* k = model.constraint(id)) {
      json = k->json;
    } else if (const DimensionData* d = model.dimension(id)) {
      json = d->json;
    }
    for (const char* field : {"segment", "to"}) {
      const QString s = json.value(QLatin1String(field)).toString();
      if (model.isSegment(s)) {
        out << s;
      }
    }
    return out;
  };
  QSet<QString> namedHovered;
  QSet<QString> namedSelected;
  for (const QString& s : namedBy(m_c.hoverAnnotation())) {
    namedHovered.insert(s);
  }
  for (const SelectionItem& item : m_c.host().selection()) {
    if (item.owner == m_c.uid() &&
        (item.kind == SelectKind::SketchConstraint || item.kind == SelectKind::SketchDimension)) {
      for (const QString& s : namedBy(item.name)) {
        namedSelected.insert(s);
      }
    }
  }
  painter.save();
  painter.setRenderHint(QPainter::Antialiasing, true);
  painter.setBrush(Qt::NoBrush);
  for (const CurveData& curve : model.curves) {
    // A control point spline lists its control points in order; a conic
    // (its own type) and a fit point spline have none.
    if (curve.type != QStringLiteral("spline")) {
      continue;
    }
    QPolygonF polygon;
    QStringList places;
    for (const QString& id : curve.points) {
      if (const PointData* point = model.point(id)) {
        polygon << m_c.toScreen(point->at);
        places << QStringLiteral("(%1, %2)").arg(point->at.x, 0, 'f', 2).arg(point->at.y, 0, 'f', 2);
      }
    }
    if (polygon.size() < 2) {
      continue;
    }
    // The curve's own colour as the view draws it (OcctViewer's
    // sketchCurveColor), dimmed: a guide, not geometry.
    const ColorRole role = curve.reference      ? ColorRole::SketchProjected
                           : curve.construction ? (curve.constrained ? ColorRole::SketchFixed
                                                                     : ColorRole::SketchConstruction)
                           : curve.centerline   ? ColorRole::SketchCenterline
                           : curve.constrained  ? ColorRole::SketchFixed
                                                : ColorRole::SketchFree;
    // A free construction curve's in Construction curve color (mitcad#4680).
    QColor color = role == ColorRole::SketchConstruction ? constructionPreview() : sketchRole(role, dark);
    color.setAlphaF(0.55F);
    painter.setPen(QPen(color, 1.0, Qt::DashLine));
    painter.drawPolyline(polygon);
    logged << QStringLiteral("%1 %2").arg(curve.id, places.join(QLatin1Char(' ')));
    // A segment a tool picked or has under the pointer (mitcad#4706): the
    // straight span solid, in the selection or hover color, as the tool's
    // other picks.
    // So is one a selected constraint or dimension names, or one under the
    // pointer: the span it holds.
    for (const SketchModel::SegmentPick& s : model.segmentsOf(curve)) {
      const QString id = SketchModel::segmentId(s.curve, s.a, s.b);
      const bool picked = m_c.picked().contains(id) || namedSelected.contains(id);
      if (!picked && m_c.hover() != id && !namedHovered.contains(id)) {
        continue;
      }
      painter.setPen(QPen(picked ? pickedColor() : hoveredColor(), 2.0));
      painter.drawLine(m_c.toScreen(s.from), m_c.toScreen(s.to));
      shown << QStringLiteral("%1 %2").arg(id, picked ? QStringLiteral("picked") : QStringLiteral("hover"));
    }
  }
  painter.restore();
  if (const QString line = shown.join(QStringLiteral("; ")); line != m_loggedSegments) {
    m_loggedSegments = line;
    qDebug().noquote() << QStringLiteral("Sketch control polygon segments shown: %1")
                              .arg(line.isEmpty() ? QStringLiteral("none") : line);
  }
  // A sketch without control point splines logs nothing; "none" once its
  // last one went.
  const QString line = logged.join(QStringLiteral("; "));
  if (line != m_loggedControlPolygons) {
    m_loggedControlPolygons = line;
    qDebug().noquote() << QStringLiteral("Sketch control polygons: %1")
                              .arg(line.isEmpty() ? QStringLiteral("none") : line);
  }
}

void SketchOverlay::paint(QPainter& painter) {
  if (!m_c.isActive()) {
    return;
  }
  // Painted with the frame that moved the camera, before the view's
  // viewChanged: what lies behind the bodies is kept while it moves
  // (behindBodies), as it was found before.
  if (cameraKey() != m_sightCamera && !m_behind.empty()) {
    m_sightTimer.start();
  }
  // While the view is navigated, nothing that depends on the camera is
  // logged here: once it rests (mitcad#2296).
  const bool navigating = m_view.isNavigating();
  painter.setFont(m_font);
  const SketchModel& model = m_c.model();

  // Its axes are logged with the "Sketch view" line (logAxes).
  paintAxes(painter);

  // Texts the view shows as their glyph outlines; a text without them (no
  // fonts, a sketch that did not evaluate) as plain text at its anchor.
  painter.save();
  for (const TextData& t : model.texts) {
    if (t.outlined) {
      continue;
    }
    const QPointF at = m_c.toScreen(t.at);
    const QPointF along = m_c.toScreen(t.at + polar(t.angle, 1.0)) - at;
    const double perMm = std::hypot(along.x(), along.y());
    if (perMm <= 0.0 || t.height * perMm < 2.0) {
      continue;
    }
    QFont font = painter.font();
    font.setPixelSize(std::max(1, static_cast<int>(std::lround(t.height * perMm))));
    painter.setFont(font);
    painter.setPen(kStatusFree);
    painter.save();
    painter.translate(at);
    painter.rotate(std::atan2(along.y(), along.x()) * 180.0 / kPi);
    painter.drawText(QPointF(0, 0), t.text);
    painter.restore();
  }
  painter.restore();

  // The control point splines' control polygons (mitcad#4358), under the
  // highlights and the point markers.
  paintControlPolygons(painter);

  // The curvature comb under the highlights (mitcad#2520).
  paintCurvatureComb(painter);

  // The selection's, the picks' and the hover's highlights, with the
  // highlighted curves' point markers over them (paintHighlights,
  // mitcad#946): painted after OCCT's scene, a highlight would cover the
  // view's markers whatever OCCT's layers are.
  HighlightSummary summary;
  paintHighlightLayers(painter, highlightLayers(idleHighlights(), &summary));
  logHighlightSummary(summary);
  // The selected fit point splines' tangent handles over them (mitcad#2627).
  paintSplineHandles(painter);
  // Show Open Ends' squares and circles over the curves, the highlights and
  // the points (mitcad#5753, mitcad#7657).
  paintOpenEnds(painter);

  const QString hover = m_c.hoverAnnotation();
  // A refused edit's blocking constraints and dimensions (mitcad#1566).
  const QStringList conflicts = m_c.conflicts();
  const bool conflictHovered = m_c.conflictHovered();
  // Those behind a body drawn dimmed through it (mitcad#1762); a selected,
  // hovered or conflicting one as before.
  int dimmedDimensions = 0;
  int dimmedGlyphs = 0;
  // The constraints and dimensions of the curve or point the pointer rests
  // on (mitcad#3205): highlighted in the hover's colour, and drawn also
  // where Show constraints or Show dimensions hides their kind; the others
  // as those settings say. Laid out as when all are shown, so that a
  // revealed symbol is where it always is.
  const bool revealing = !m_c.revealedEntity().isEmpty();
  // The kept layout (laidOut, mitcad#6625): a paint of the same camera and
  // sketch lays out nothing, at a pointer move or a tool's preview
  // (mitcad#2997). The dimensions' drawing, the rows of symbols that keep
  // clear of them (all of them, also while Show dimensions hides them,
  // mitcad#3707) and the halos' line take the same one.
  // A constraint the step list reveals (mitcad#3647) is drawn so too, with
  // the usual hover and selection look.
  const bool symbolsDrawn = m_c.showConstraints() || revealing || m_c.stepRevealing() || m_c.flashing();
  const auto laid = laidOut();
  // A crowded row's compact mark, its symbols while unfolded (mitcad#4575),
  // as hitTest and hitsIn take them.
  static const std::vector<Glyph> kNoGlyphs;
  const std::vector<Glyph>& constraintGlyphs = symbolsDrawn ? laid->shownSymbols() : kNoGlyphs;
  QStringList revealedDrawn;
  const auto noteRevealed = [&revealedDrawn](const QString& id) {
    if (!revealedDrawn.contains(id)) {
      revealedDrawn << id;
    }
  };
  int dimensionsDrawn = 0;
  // A distant row keeps a dotted leader to its point or curve. Paint it
  // below the dimension labels and symbols so their text and ink stay clear.
  painter.setPen(QPen(kGuideColor, 1.0, Qt::DotLine));
  for (const Glyph& g : constraintGlyphs) {
    // An unfolded row's from its compact mark while that is drawn
    // (mitcad#4575).
    const std::optional<QLineF>& leader = g.markLeader && m_c.showConstraints() ? g.markLeader : g.leader;
    if (leader) {
      painter.drawLine(*leader);
    }
  }
  if (m_c.showDimensions() || revealing) {
    const bool dark = m_c.viewer().backgroundDark();
    std::vector<const DimensionLayout*> layouts;
    layouts.reserve(laid->dimensions().size());
    for (const DimensionLayout& layout : laid->dimensions()) {
      if (dimensionShown(layout.id)) {
        layouts.push_back(&layout);
      }
    }
    dimensionsDrawn = static_cast<int>(layouts.size());
    std::vector<bool> dimmed;
    dimmed.reserve(layouts.size());
    for (const DimensionLayout* item : layouts) {
      const DimensionLayout& layout = *item;
      const bool marked = isSelected(QStringLiteral("dimension"), layout.id) || hover == layout.id ||
                          conflicts.contains(layout.id) || m_c.annotationRevealed(layout.id);
      dimmed.push_back(!marked && behindBodies(QStringLiteral("dimension ") + layout.id, layout.textRect.center()));
      dimmedDimensions += dimmed.back() ? 1 : 0;
    }
    // All the halos first, then the lines, so that a halo never cuts
    // another dimension's line (mitcad#633); kept off the sketch's curves
    // (mitcad#4948).
    const QColor halo = m_c.viewer().sketchHaloColor();
    std::vector<HaloItem> halos;
    halos.reserve(layouts.size());
    for (std::size_t i = 0; i < layouts.size(); ++i) {
      halos.push_back({&layouts[i]->shape, dimmed[i] ? kThroughOpacity : 1.0});
    }
    const std::vector<CurveStroke> curves =
        curveStrokes(model, projection(), m_c.viewer(), dimensionHalosBounds(halos) & QRectF(rect()));
    painter.setOpacity(1.0);
    const int offCurves = paintDimensionHalos(painter, halos, halo, curves, QRectF(rect()));
    painter.setOpacity(1.0);
    if (!navigating) {
      logDimensionHaloCount(layouts.size());
      logDimensionHalosOffCurves(layouts.size(), offCurves);
    }
    const bool darkLabels = m_c.darkFields();
    for (std::size_t i = 0; i < layouts.size(); ++i) {
      const DimensionLayout& layout = *layouts[i];
      const DimensionData* d = model.dimension(layout.id);
      const bool selected = isSelected(QStringLiteral("dimension"), layout.id);
      const bool driven = d != nullptr && d->driven;
      const bool inactive = d != nullptr && !d->active;
      const bool conflicted = conflicts.contains(layout.id);
      const bool revealed = m_c.annotationRevealed(layout.id);
      if (revealed) {
        noteRevealed(layout.id);
      }
      const bool hovered = hover == layout.id || (conflicted && conflictHovered) || revealed;
      // A command's applied preview made it (mitcad#6690): as a dimension
      // being placed is drawn, until OK keeps it.
      const bool previewed = m_c.host().sketchItemPreviewed(layout.id);
      const bool marked = selected || hovered || conflicted || previewed;
      painter.setOpacity(dimmed[i] ? kThroughOpacity : 1.0);
      const QColor color = selected ? selectedColor()
                           : hovered ? hoveredColor()
                           : conflicted ? kConflictColor
                           : previewed ? kPreviewColor
                           : inactive ? kInactiveColor
                           : driven ? kDrivenColor
                                    : kDimensionColor;
      const QColor lines = !dark || marked ? color
                           : inactive      ? kInactiveColorDark
                           : driven        ? kDrivenColorDark
                                           : kDimensionColorDark;
      const DimensionLabelState state{driven, inactive, conflicted, selected || hovered || (previewed && !conflicted)};
      paintDimension(painter, layout.shape, layout.textRect, dimensionLabelLook(color, state, darkLabels), lines,
                     inactive);
    }
    painter.setOpacity(1.0);
  }
  logInactive();
  if (!constraintGlyphs.empty()) {
    for (const Glyph& g : constraintGlyphs) {
      bool selected = g.constraint.isEmpty() ? isSelected(QStringLiteral("fix"), g.entity)
                                             : isSelected(QStringLiteral("constraint"), g.constraint);
      bool conflicted = !g.constraint.isEmpty() && conflicts.contains(g.constraint);
      // A compact mark (mitcad#4575) shows its row's selection and
      // conflicts.
      if (g.mark) {
        for (const QString& id : g.members) {
          const bool constraint = model.constraint(id) != nullptr;
          selected = selected || isSelected(constraint ? QStringLiteral("constraint") : QStringLiteral("fix"), id);
          conflicted = conflicted || (constraint && conflicts.contains(id));
        }
      }
      const bool revealed = glyphRevealed(g);
      if (revealed) {
        noteRevealed(g.constraint.isEmpty() ? QStringLiteral("fix") : g.constraint);
      }
      const bool hovered = (g.constraint.isEmpty() ? hover == g.entity : hover == g.constraint) ||
                           (conflicted && conflictHovered) || revealed;
      const QString sight = QStringLiteral("glyph %1 %2 %3").arg(g.constraint, g.entity, g.type) +
                            (g.mark ? QStringLiteral(" mark") : QString());
      const bool dimmed = !selected && !hovered && !conflicted && behindBodies(sight, g.rect.center());
      dimmedGlyphs += dimmed ? 1 : 0;
      // Added by a snap's point alignment a moment ago (mitcad#4282): drawn
      // as hovered, in a frame of the snaps' colour, for 500 ms.
      const bool flashed = !g.constraint.isEmpty() && m_c.constraintFlashed(g.constraint);
      painter.setOpacity(dimmed && !flashed ? kThroughOpacity : 1.0);
      paintGlyph(painter, g, selected, hovered || flashed, conflicted);
      if (flashed) {
        painter.setPen(QPen(kSnapColor, 2.5));
        painter.setBrush(Qt::NoBrush);
        painter.drawRoundedRect(glyphBounds(g).adjusted(-2.0, -2.0, 2.0, 2.0), 3.5, 3.5);
      }
    }
    painter.setOpacity(1.0);
  }
  // Found again once the camera rests (m_sightTimer), which paints again.
  if (!navigating) {
    logThrough(dimmedDimensions, dimmedGlyphs);
    logRevealDrawn(dimensionsDrawn, static_cast<int>(constraintGlyphs.size()), revealedDrawn);
    logStepRevealDrawn(constraintGlyphs);
  }
  // Equal spacings' chains (mitcad#221), numbered in the order the model
  // keeps: a selected or hovered one's, and the one an Equal Spacing panel
  // previews (its objects in the panel's order until the model has it).
  const QStringList previewed = m_c.spacingPreview();
  const QSet<QString> previewSet(previewed.begin(), previewed.end());
  bool previewShown = false;
  for (const ConstraintData& k : model.constraints) {
    if (k.type != QStringLiteral("equal_spacing")) {
      continue;
    }
    const bool mine = !previewSet.isEmpty() && QSet<QString>(k.refs.begin(), k.refs.end()) == previewSet;
    previewShown = previewShown || mine;
    const bool marked = (m_c.showConstraints() || m_c.annotationRevealed(k.id) || m_c.stepRevealed(k.id)) &&
                        (isSelected(QStringLiteral("constraint"), k.id) || hover == k.id);
    if (mine || marked) {
      paintChain(painter, k.refs, mine ? kPreviewColor : selectedColor());
    }
  }
  if (!previewShown && previewed.size() >= 2) {
    paintChain(painter, previewed, kGuideColor);
  }

  if (SketchTool* tool = m_c.tool()) {
    // The auto constraints' reference while the pointer is over the
    // palette's section (mitcad#189); the tools show it while previewing.
    if (m_c.autoHover()) {
      const QString reference = m_c.autoReference();
      if (!reference.isEmpty()) {
        std::vector<std::pair<QString, QColor>> referenced;
        referenced.emplace_back(reference, kPickColor);
        paintHighlights(painter, referenced);
      }
    }
    ToolPreview preview;
    tool->paint(preview);
    m_previewValue.reset();
    paintPreview(painter, preview);
    // While a dimension is placed, what the pointer is on and a click
    // would pick (Sketch Dimension's second pick, mitcad#4792) over the
    // preview's lines, halo and value and over the dimensions shown, so
    // that it stays in sight.
    QString hoverOverPreview;
    if (preview.dimension && !m_c.hover().isEmpty()) {
      paintHighlights(painter, hoverHighlights());
      hoverOverPreview = m_c.hover();
    }
    if (hoverOverPreview != m_loggedHoverOverPreview) {
      m_loggedHoverOverPreview = hoverOverPreview;
      qDebug().noquote() << QStringLiteral("Sketch overlay hover over the preview: %1")
                                .arg(hoverOverPreview.isEmpty() ? QStringLiteral("none") : hoverOverPreview);
    }
    paintSnap(painter);
    paintPointerBadges(painter);
  } else if (m_c.draggingGeometry()) {
    // A single point dragged snaps as the tools' points do (mitcad#1538),
    // with the same marker.
    if (const std::optional<CurveContact>& contact = m_c.dragContactShown()) {
      // A dragged circle or arc touching another (mitcad#8098), as the
      // drawing tools preview it.
      ToolPreview touching;
      if (const CurveData* other = m_c.model().curve(contact->curve)) {
        touching.curve(other->curve, 2.0 * m_c.pixel(), ToolPreview::Style::Highlight);
      }
      touching.glyph = QStringLiteral("tangent");
      touching.glyphAt = contact->at;
      paintPreview(painter, touching);
    }
    paintSnap(painter);
  }
  // Simplify Spline's spline as it was (mitcad#5550), dashed in the guide
  // color behind the previewed one.
  if (const std::optional<Curve2>& original = m_c.previewOriginal(); original) {
    ToolPreview behind;
    behind.curve(*original, 2.0 * m_c.pixel(), ToolPreview::Style::Guide);
    paintPreview(painter, behind);
  }
  // What a Clean Up Stale Projections preview removes and trims
  // (mitcad#252): the removed curves as they were and the pieces cut off,
  // dashed in the remove colour, over the trimmed lines highlighted.
  const SketchController::StalePreview& stale = m_c.stalePreview();
  if (!stale.empty()) {
    std::vector<std::pair<QString, QColor>> trimmed;
    for (const QString& line : stale.trimmed) {
      trimmed.emplace_back(line, kPickColor);
    }
    paintHighlights(painter, trimmed);
    ToolPreview removal;
    for (const Curve2& curve : stale.removed) {
      removal.curve(curve, 2.0 * m_c.pixel(), ToolPreview::Style::Remove);
    }
    for (const auto& [from, to] : stale.cut) {
      removal.line(from, to, ToolPreview::Style::Remove);
    }
    paintPreview(painter, removal);
  }
  // A command's points picked with the sketch's snaps and its handle
  // (mitcad#1563).
  paintCommandPicks(painter);

  const BadgeLayout layout = badgeLayout();
  if (layout.room != m_badgeRoom) {
    // The room it takes moves the navigation bar and the cards: after the
    // view's frame, not while it is drawn.
    m_badgeRoom = layout.room;
    QMetaObject::invokeMethod(
        this,
        [this] {
          if (isVisible()) {
            m_view.setBadgeWidth(m_badgeRoom);
          }
        },
        Qt::QueuedConnection);
  }
  // The block a moved orientation cube keeps off (mitcad#3347), the same way.
  const QRect badgeArea = layout.badge.united(layout.place).united(layout.sizePlace).toAlignedRect();
  if (badgeArea != m_badgeArea) {
    m_badgeArea = badgeArea;
    QMetaObject::invokeMethod(
        this,
        [this] {
          if (isVisible()) {
            m_view.setBadgeArea(m_badgeArea);
          }
        },
        Qt::QueuedConnection);
  }
  // The readouts in the app's theme (mitcad#4493), read at each paint so
  // that a switch of Light and Dark repaints them (themeChanged), whatever
  // the view's own background: one fill, one text color for all three; a
  // conflict says so in its words and with the error's wider outline.
  const ReadoutLook look = readoutLook(isDarkTheme());
  int paintedReadouts = 0;
  const auto readout = [&painter, &look, &paintedReadouts](const QRectF& box, const QString& text, bool conflict) {
    painter.setPen(conflict ? QPen(look.conflict, kReadoutConflictOutline) : QPen(look.outline, kReadoutOutline));
    painter.setBrush(look.fill);
    painter.drawRoundedRect(box, 4, 4);
    painter.setPen(look.text);
    painter.drawText(box, Qt::AlignCenter, text);
    ++paintedReadouts;
  };
  readout(layout.badge, layout.status, layout.conflict);
  if (!layout.pointer.isEmpty()) {
    readout(layout.place, layout.pointer, false);
  }
  // The view's size (mitcad#3234), as the pointer's place is drawn; also
  // while the pointer is outside the view.
  if (!layout.size.isEmpty()) {
    readout(layout.sizePlace, layout.size, false);
  }
  // The UI test confirms the colors used by a frame after a theme change
  // with the sketch still open (mitcad#4543).
  static const bool logReadoutPaint = qEnvironmentVariableIsSet("MITCAD_TEST_INPUT");
  if (logReadoutPaint) {
    const QString line = QStringLiteral("Sketch readouts painted: %1, fill %2, text %3")
                             .arg(paintedReadouts)
                             .arg(look.fill.name(QColor::HexArgb), look.text.name());
    if (line != m_loggedReadoutPaint) {
      m_loggedReadoutPaint = line;
      qDebug().noquote() << line;
    }
  }
  logBadge(layout.status, layout.badge.toAlignedRect(), layout.place.toAlignedRect());
  if (!navigating) {
    logViewportSize(layout);
  }
}

SketchOverlay::BadgeLayout SketchOverlay::badgeLayout() const {
  const SketchModel& model = m_c.model();
  BadgeLayout out;
  // Degrees of freedom, as the sketch palette shows them.
  QString status = model.fullyConstrained()
                       ? tr("%1: fully constrained").arg(model.name)
                       : tr("%1: %n degree(s) of freedom", nullptr, model.dof).arg(model.name);
  // A conflict is an error (mitcad#1041): its words and the error's
  // outline round the badge (mitcad#4493), in the same text color.
  if (!model.error.isEmpty() || !model.conflicts.empty()) {
    status = tr("%1: conflicting constraints").arg(model.name);
    out.conflict = true;
  }
  out.status = status;
  const QFontMetricsF metrics(font());
  // Above what floats over the bottom of the view (the timeline card).
  const int bottomInset = m_view.overlayInsets().bottom();
  const int topInset = m_view.overlayInsets().top();
  const std::vector<QRect> covered = m_view.coveredRects();
  const QString pointer = m_c.pointerText();
  out.pointer = pointer;
  // The pointer's place in the sketch's coordinates (mitcad#254), above the
  // badge, at least as wide as a place of three digits with the unit's
  // decimal places (mitcad#3401) so that it does not jump as the pointer
  // moves.
  // Trimmed trailing zeros (mitcad#3618) still reserve the most places.
  const int places = m_c.lengthStyle().places;
  const QString digits =
      QStringLiteral("-000") + (places > 0 ? QStringLiteral(".") + QString(places, QLatin1Char('0')) : QString());
  const qreal pointerWidth =
      std::max(metrics.horizontalAdvance(pointer),
               metrics.horizontalAdvance(QStringLiteral("x %1, y %1 ").arg(digits) + m_c.lengthUnit())) +
      14.0;
  const qreal badgeWidth = metrics.horizontalAdvance(status) + 14.0;
  const qreal rowHeight = metrics.height() + 6.0;
  // The view's size (mitcad#3234): a row of its own between the pointer's
  // place and the badge, at least as wide as a size of four digits each
  // way so that it does not jump as the view zooms. Off: no row.
  QString size;
  qreal sizeWidth = 0.0;
  if (m_showViewportSize) {
    const QSizeF extent = m_view.visibleSize();
    if (std::isfinite(extent.width()) && std::isfinite(extent.height()) && extent.width() > 0.0 &&
        extent.height() > 0.0) {
      // The view's size, not a length of the sketch: two places whatever
      // Sketch length decimal places says (mitcad#3401).
      size = viewportSizeText(lengthText(extent.width(), m_c.lengthScale(), 2),
                              lengthText(extent.height(), m_c.lengthScale(), 2));
      sizeWidth = std::max(metrics.horizontalAdvance(size),
                           metrics.horizontalAdvance(
                               viewportSizeText(QStringLiteral("0000.00"), QStringLiteral("0000.00")))) +
                  14.0;
    }
  }
  out.size = size;
  const bool sizeShown = !size.isEmpty();
  const int rows = sizeShown ? 3 : 2;
  constexpr qreal kRowGap = 4.0;
  const qreal blockHeight = rows * rowHeight + (rows - 1) * kRowGap;
  // One width for every row shown (mitcad#4493): the widest of the
  // measured texts and the minimums above, so that the pointer's motion
  // and the zoom do not resize the stack; the view size's row counts only
  // while it is shown. Painted, reserved and clicked the same.
  const qreal stackWidth = readoutWidth(badgeWidth, pointerWidth, sizeWidth, sizeShown);
  ReadoutRows stack;
  if (bottomInset > 0) {
    // Floating: at the lower left, above the timeline card, the pointer's
    // place above the badge (the view's size between them); all clear of
    // the cards and rows over the view (mitcad#1756: the Browser card, the
    // navigation bar, the chat panel), as the version watermark is.
    QRectF block(14.0, height() - bottomInset - 8.0 - blockHeight, stackWidth, blockHeight);
    const QRectF free(0.0, topInset, width(), height() - topInset - bottomInset);
    block = clearOfCards(block, free, covered);
    stack = readoutRowsFromTop(block.topLeft(), stackWidth, rowHeight, sizeShown, kRowGap);
    // The navigation bar and the status pill keep right of it.
    out.room = static_cast<int>(std::ceil(block.right()));
  } else {
    // Docked: at the lower right, clear of the command card on the right;
    // the view's size above the badge and the pointer's place above that,
    // all right-aligned at one width.
    const QPointF bottomRight(width() - 8.0, height() - metrics.height() - 14.0 + rowHeight);
    stack = readoutRowsFromBottomRight(bottomRight, stackWidth, rowHeight, sizeShown, kRowGap);
    out.room = 0;
  }
  out.badge = stack.badge;
  out.place = stack.pointer;
  out.sizePlace = stack.size;
  return out;
}

QString SketchOverlay::viewportSizeText(const QString& width, const QString& height) const {
  // In perspective the view spans more far away and less near: the size
  // holds at the depth of the camera's target.
  return m_view.isPerspective()
             ? tr("view %1 × %2 %3 at the target depth").arg(width, height, m_c.lengthUnit())
             : tr("view %1 × %2 %3").arg(width, height, m_c.lengthUnit());
}

void SketchOverlay::logViewportSize(const BadgeLayout& layout) {
  if (!uiPlacesLogged()) {
    return;
  }
  // In the main window's coordinates, as the badge's line.
  if (m_view.viewWidget().window() == nullptr || !m_view.viewWidget().window()->isVisible()) {
    return;
  }
  QString line = QStringLiteral("Sketch viewport size hidden");
  if (!layout.size.isEmpty()) {
    const QSizeF extent = m_view.visibleSize();
    const QRect place = layout.sizePlace.toAlignedRect();
    const QPoint at = GlassCard::mapToHost(&m_view.viewWidget(), place.topLeft());
    const double perPixelX = width() > 0 ? extent.width() / width() : 0.0;
    const double perPixelY = height() > 0 ? extent.height() / height() : 0.0;
    line = QStringLiteral("Sketch viewport size '%1' at %2,%3 %4x%5, extent %6 x %7 mm %8, per pixel %9 x %10, "
                          "sketch pixel %11")
               .arg(layout.size)
               .arg(at.x())
               .arg(at.y())
               .arg(place.width())
               .arg(place.height())
               .arg(extent.width(), 0, 'f', 4)
               .arg(extent.height(), 0, 'f', 4)
               .arg(m_view.isPerspective() ? QStringLiteral("perspective") : QStringLiteral("orthographic"))
               .arg(perPixelX, 0, 'g', 6)
               .arg(perPixelY, 0, 'g', 6)
               .arg(m_c.pixel(), 0, 'g', 6);
  }
  if (line != m_loggedViewportSize) {
    m_loggedViewportSize = line;
    qDebug().noquote() << line;
  }
}

void SketchOverlay::placeBadge() {
  // An exposed window's view draws the overlay with its frames, and the
  // paint places and logs the badge.
  const QWindow* handle = m_view.viewWidget().window()->windowHandle();
  if (!m_c.isActive() || !isVisible() || (handle != nullptr && handle->isExposed())) {
    return;
  }
  const BadgeLayout layout = badgeLayout();
  m_badgeRoom = layout.room;
  m_view.setBadgeWidth(layout.room);
  m_badgeArea = layout.badge.united(layout.place).united(layout.sizePlace).toAlignedRect();
  m_view.setBadgeArea(m_badgeArea); // a moved cube keeps off it (mitcad#3347)
  logBadge(layout.status, layout.badge.toAlignedRect(), layout.place.toAlignedRect());
  logViewportSize(layout);
}

void SketchOverlay::logBadge(const QString& status, const QRect& badge, const QRect& place) {
  if (!uiPlacesLogged()) {
    return;
  }
  // In the main window's coordinates, as the floating cards log theirs.
  if (m_view.viewWidget().window() == nullptr || !m_view.viewWidget().window()->isVisible()) {
    return;
  }
  const QPoint at = GlassCard::mapToHost(&m_view.viewWidget(), badge.topLeft());
  const QPoint above = GlassCard::mapToHost(&m_view.viewWidget(), place.topLeft());
  const QPoint view = GlassCard::mapToHost(&m_view.viewWidget(), QPoint(0, 0));
  const QString line = QStringLiteral("Sketch badge '%1' at %2,%3 %4x%5, pointer place %6,%7 %8x%9, view "
                                      "%10,%11 %12x%13")
                           .arg(status)
                           .arg(at.x())
                           .arg(at.y())
                           .arg(badge.width())
                           .arg(badge.height())
                           .arg(above.x())
                           .arg(above.y())
                           .arg(place.width())
                           .arg(place.height())
                           .arg(view.x())
                           .arg(view.y())
                           .arg(width())
                           .arg(height());
  if (line != m_loggedBadge) {
    m_loggedBadge = line;
    qDebug().noquote() << line;
    // Where a click on it selects what is not fully constrained
    // (mitcad#2026), for UI tests.
    const QPoint middle = GlassCard::mapToHost(&m_view.viewWidget(), badge.center());
    qDebug().noquote() << QStringLiteral("Sketch badge middle at %1,%2").arg(middle.x()).arg(middle.y());
  }
}

bool SketchOverlay::badgeAt(const QPointF& position) const {
  return m_c.isActive() && isVisible() && badgeLayout().badge.contains(position);
}

SketchOverlay::AxesShape SketchOverlay::axesShape() const {
  AxesShape shape;
  shape.origin = m_c.toScreen(V2{});
  const QRectF area = rect();
  if (m_c.viewer().leavesPartsOut()) {
    // Cut where the view leaves parts out, each piece within the view.
    const auto inView = [this, &area](const QString& axis) {
      std::vector<QLineF> pieces;
      for (const QLineF& piece : m_c.axisPieces(axis)) {
        if (piece.length() < 1e-6) {
          continue;
        }
        const std::optional<QLineF> across = lineAcross(piece.p1(), piece.p2() - piece.p1(), area);
        if (!across) {
          continue;
        }
        const QPointF u = unitOf(piece.p2() - piece.p1());
        const auto along = [&piece, &u](const QPointF& p) { return QPointF::dotProduct(p - piece.p1(), u); };
        const double from = std::max(0.0, along(across->p1()));
        const double to = std::min(piece.length(), along(across->p2()));
        if (to > from) {
          pieces.emplace_back(piece.p1() + u * from, piece.p1() + u * to);
        }
      }
      return pieces;
    };
    shape.originShown = !m_c.leftOut(V2{});
    shape.xPieces = inView(QStringLiteral("x"));
    shape.yPieces = inView(QStringLiteral("y"));
    if (!shape.xPieces.empty()) {
      shape.x = shape.xPieces.back();
    }
    if (!shape.yPieces.empty()) {
      shape.y = shape.yPieces.back();
    }
    return shape;
  }
  // Each axis's direction in the view from a point about 100 pixels along it.
  const double step = 100.0 * m_c.pixel();
  const QPointF alongX = m_c.screenAlong(V2{1.0, 0.0}, step);
  const QPointF alongY = m_c.screenAlong(V2{0.0, 1.0}, step);
  // None for the sketch plane seen edge on.
  if (std::hypot(alongX.x(), alongX.y()) >= 1.0) {
    shape.x = lineAcross(shape.origin, alongX, area);
  }
  if (std::hypot(alongY.x(), alongY.y()) >= 1.0) {
    shape.y = lineAcross(shape.origin, alongY, area);
  }
  return shape;
}

void SketchOverlay::logAxes() {
  if (!uiPlacesLogged()) {
    return;
  }
  if (!m_c.isActive() || rect().isEmpty()) {
    return;
  }
  const AxesShape shape = axesShape();
  const QPoint offset = m_view.viewWidget().mapTo(m_view.viewWidget().window(), QPoint(0, 0));
  const auto windowPlace = [&offset](const QPointF& p) {
    return QStringLiteral("%1,%2").arg(qRound(p.x() + offset.x())).arg(qRound(p.y() + offset.y()));
  };
  // Hidden while the Sketch Palette's Show axes is off (mitcad#4352): the
  // lines the view draws when nothing reveals them.
  const bool hidden = !m_c.showAxes();
  const auto axisText = [&windowPlace, hidden](const std::optional<QLineF>& drawn) {
    return hidden  ? QStringLiteral("hidden")
           : drawn ? QStringLiteral("%1 to %2").arg(windowPlace(drawn->p1()), windowPlace(drawn->p2()))
                   : QStringLiteral("none");
  };
  const bool inView = QRectF(rect()).contains(shape.origin);
  const QString text = QStringLiteral("origin at %1 %2; x axis %3; y axis %4")
                           .arg(windowPlace(shape.origin),
                                inView ? QStringLiteral("in the view") : QStringLiteral("outside the view"),
                                axisText(shape.x), axisText(shape.y));
  if (text != m_loggedAxes) {
    m_loggedAxes = text;
    qDebug().noquote() << QStringLiteral("Sketch axes drawn: %1").arg(text);
  }
}

void SketchOverlay::paintAxes(QPainter& painter) const {
  const SketchModel& model = m_c.model();
  const QRectF area = rect();
  // Drawn whatever the Origin folder's light bulb says (mitcad#739): the
  // sketch's own reference, which the tools snap to and pick.
  const AxesShape shape = axesShape();
  const QPointF origin = shape.origin;
  painter.save();
  painter.setBrush(Qt::NoBrush);

  // The axes across the view, each named at its positive end. With the
  // Sketch Palette's Show axes off (mitcad#4352), only one the pointer,
  // a snap, the selection or a tool's input reveals (axisRevealed).
  QFont bold = painter.font();
  bold.setBold(true);
  const std::pair<const std::optional<QLineF>*, QString> axes[] = {{&shape.x, QStringLiteral("X")},
                                                                   {&shape.y, QStringLiteral("Y")}};
  QStringList revealed;
  for (const auto& [drawn, name] : axes) {
    if (!*drawn) {
      continue;
    }
    if (!m_c.showAxes()) {
      if (!axisRevealed(name.toLower())) {
        continue;
      }
      revealed << name.toLower();
    }
    const QLineF& line = **drawn;
    painter.setPen(QPen(kAxisLineColor, 1.0));
    const std::vector<QLineF>& pieces = name == QStringLiteral("X") ? shape.xPieces : shape.yPieces;
    if (pieces.empty()) {
      painter.drawLine(line);
    }
    for (const QLineF& piece : pieces) {
      painter.drawLine(piece);
    }
    const QPointF u = unitOf(line.p2() - line.p1());
    const QPointF at = line.p2() - u * 14.0 + QPointF(-u.y(), u.x()) * 10.0;
    painter.setFont(bold);
    painter.setPen(kAxisColor);
    painter.drawText(QRectF(at.x() - 8.0, at.y() - 8.0, 16.0, 16.0), Qt::AlignCenter, name);
  }
  painter.setFont(font());
  // For UI tests: "Sketch hidden axes drawn: x" while Show axes is off and
  // something reveals the x axis, "none" when nothing does; nothing while
  // it is on.
  const QString hiddenDrawn = m_c.showAxes()      ? QString()
                              : revealed.isEmpty() ? QStringLiteral("none")
                                                   : revealed.join(QStringLiteral(", "));
  if (hiddenDrawn != m_loggedHiddenAxes) {
    m_loggedHiddenAxes = hiddenDrawn;
    if (!hiddenDrawn.isEmpty()) {
      qDebug().noquote() << QStringLiteral("Sketch hidden axes drawn: %1").arg(hiddenDrawn);
    }
  }

  // The sketch origin, which drawing snaps to: ringed in the axes' colour.
  // Drawn also while Show axes is off (mitcad#4352): the sketch's
  // reference stays marked.
  if (shape.originShown) {
    painter.setPen(QPen(kAxisColor, 1.5));
    painter.drawEllipse(origin, 7.0, 7.0);
    painter.setPen(QPen(kInk, 1.2));
    painter.setBrush(sketchRole(ColorRole::DatumPlane));
    painter.drawEllipse(origin, 3.5, 3.5);
    painter.setBrush(Qt::NoBrush);
  }

  // A sketch whose origin is not the design's (on a face, a construction
  // plane, a component placed elsewhere): its origin's place in the
  // design beside it, and the design origin seen along the sketch's normal.
  const gp_Pnt& placed = model.frame.origin;
  painter.setPen(kAxisColor);
  if (placed.XYZ().Modulus() > kOriginTolerance) {
    painter.drawText(origin + QPointF(10.0, -10.0),
                     tr("Sketch origin at %1, %2, %3 %4")
                         .arg(m_c.formatLength(placed.X()), m_c.formatLength(placed.Y()),
                              m_c.formatLength(placed.Z()), m_c.lengthUnit()));
  }
  const V2 design = toSketch(model.frame, gp_Pnt(0.0, 0.0, 0.0));
  const QPointF at = m_c.toScreen(design);
  // Not on a curved face (mitcad#1768): the design origin lies on no
  // normal of it that the view could show.
  if (!model.surface && norm(design) > kOriginTolerance && area.adjusted(-10.0, -10.0, 10.0, 10.0).contains(at)) {
    painter.setPen(QPen(kAxisColor, 1.5));
    painter.drawEllipse(at, 5.0, 5.0);
    painter.drawLine(at - QPointF(8.0, 0.0), at + QPointF(8.0, 0.0));
    painter.drawLine(at - QPointF(0.0, 8.0), at + QPointF(0.0, 8.0));
    painter.drawText(at + QPointF(10.0, -8.0), tr("Design origin"));
  }
  painter.restore();
}

bool SketchOverlay::axisRevealed(const QString& axis) const {
  const SketchModel& model = m_c.model();
  // An axis's pick id or the line the model made for it.
  const auto isAxis = [&model, &axis](const QString& id) { return !id.isEmpty() && model.axisOf(id) == axis; };
  if (isAxis(m_c.hover())) {
    return true;
  }
  // A drawing tool's snap onto it, as paintSnap draws the snap.
  const Snap& snap = m_c.snapped();
  if (snap.onGeometry() && m_c.cursorInView() && snap.axis == axis) {
    return true;
  }
  // A command's input (Mirror's line) or a picking tool's pick.
  for (const QString& id : m_c.host().sketchAxisPicks()) {
    if (isAxis(id)) {
      return true;
    }
  }
  for (const QString& id : m_c.picked()) {
    if (isAxis(id)) {
      return true;
    }
  }
  // Selected with no tool running (mitcad#899).
  if (m_c.tool() == nullptr) {
    for (const SelectionItem& item : m_c.host().selection()) {
      if (item.owner == m_c.uid() && isAxis(item.name)) {
        return true;
      }
    }
  }
  return false;
}

} // namespace mitcad::sketch
