// SPDX-License-Identifier: MIT
// The Weld panel's figure and reference values (mitcad#6571): see
// WeldFigure.hpp.
#include "WeldFigure.hpp"

#include <algorithm>
#include <cmath>

#include <QCoreApplication>
#include <QObject>
#include <QRegularExpression>

namespace mitcad::cmd {
namespace {

constexpr double kDegree = 3.14159265358979323846 / 180.0;

double degreesOf(double y, double x) { return std::atan2(y, x) / kDegree; }

NoteFigure::Area box(double left, double bottom, double right, double top, bool made = false) {
  return {{QPointF(left, bottom), QPointF(right, bottom), QPointF(right, top), QPointF(left, top)}, made};
}

// The points from `from` to `to` round the arc whose middle lies `rise` to the
// left of the straight way between them (less than 0: to the right).
std::vector<QPointF> arcPoints(const QPointF& from, const QPointF& to, double rise) {
  std::vector<QPointF> points{from};
  const QPointF side = to - from;
  const double length = std::hypot(side.x(), side.y());
  if (std::abs(rise) > 1e-9) {
    const QPointF left(-side.y() / length, side.x() / length);
    const double radius = (length * length / 4.0 + rise * rise) / (2.0 * std::abs(rise));
    const double half = 2.0 * std::atan(2.0 * std::abs(rise) / length);
    const double sign = rise > 0.0 ? 1.0 : -1.0;
    const QPointF center = (from + to) / 2.0 + left * sign * (std::abs(rise) - radius);
    constexpr int kSteps = 16;
    for (int i = 1; i < kSteps; ++i) {
      const double angle = half * (2.0 * i / kSteps - 1.0);
      points.push_back(center + radius * (std::cos(angle) * sign * left + std::sin(angle) / length * side));
    }
  }
  points.push_back(to);
  return points;
}

// The plate the other part is, the part standing on it, the bead in the
// corner: z1 up the part, z2 along the plate, s under the part, the bevel up
// to c, the gap g high and t deep, and h where the face bulges.
NoteFigure filletFigure(double rise, bool filled) {
  const QPointF root(55, 26);
  const QPointF top(55, 52);
  const QPointF toe(77, 26);
  const QPointF under(43, 26);
  const QPointF bevel(55, 43);
  const QPointF gap(28, 26);
  const QPointF gapTop(28, 33);
  // Where the gap's top meets the bevel.
  const QPointF meets = under + (bevel - under) * (gapTop.y() - gap.y()) / (bevel.y() - under.y());
  const double alpha = degreesOf(top.y() - toe.y(), toe.x() - top.x());
  const double beta = degreesOf(bevel.y() - under.y(), bevel.x() - under.x());
  // The throat square to the bead's surface, its line moved along it.
  const QPointF surface = toe - top;
  const QPointF way = surface / std::hypot(surface.x(), surface.y());
  const QPointF off = root - top;
  // The unit vector out of the bead's face.
  const QPointF out(-way.y(), way.x());
  const QPointF foot = top + (off.x() * way.x() + off.y() * way.y()) * way + rise * out;
  // From the toe up to the top the bead is on the left.
  std::vector<QPointF> bead = arcPoints(toe, top, -rise);
  bead.push_back(bevel);
  if (filled) {
    bead.insert(bead.end(), {meets, gapTop, gap});
  } else {
    bead.push_back(under);
  }
  NoteFigure figure;
  figure.id = QStringLiteral("fillet");
  figure.title = QObject::tr("Section of a fillet weld with its sizes");
  figure.bounds = QRectF(0, -1, 112, 81);
  figure.areas = {box(0, 0, 112, 26),
                  {{QPointF(12, 26), gap, gapTop, meets, bevel, QPointF(55, 79), QPointF(12, 79)}, false},
                  {bead, true}};
  figure.dashed = {{root, bevel}};
  figure.sizes = {
      {top, toe, QPointF(38, 0), QStringLiteral("z1"), QPointF(87.5, 39)},
      {top, toe, QPointF(0, 9), QStringLiteral("z2"), QPointF(84, 61)},
      {under, root, QPointF(0, -8), QStringLiteral("s"), QPointF(49, 13)},
      {bevel, root, QPointF(-49, 0), QStringLiteral("c"), QPointF(9.5, 34.5)},
      {gapTop, gap, QPointF(-6, 0), QStringLiteral("g"), QPointF(18, 29.5)},
      {gap, root, QPointF(0, -20), QStringLiteral("t"), QPointF(36, 10.5)},
      {root, foot, 22.0 * way, QStringLiteral("a"), QPointF(80, 10), true},
  };
  if (rise != 0.0) {
    const QPointF middle = (top + toe) / 2.0;
    figure.sizes.push_back({middle, middle + rise * out, 36.0 * way, QStringLiteral("h"),
                            rise > 0.0 ? QPointF(99, 12) : QPointF(95, 12)});
  }
  figure.angles = {
      {toe, 46, 180 - alpha, 180, QStringLiteral("Alpha"), QPointF(27, 50), true},
      {under, 60, 0, beta, QStringLiteral("Beta"), QPointF(104, 58), true},
  };
  figure.names = {{QObject::tr("Part"), QPointF(33, 74)}, {QObject::tr("Other Part"), QPointF(14, 12)}};
  return figure;
}

// Two plates end to end, the V between them: s deep, each part's bevel and
// its root gap from the joint, the dashed line (mitcad#6702), the gap under
// the root down to t, and h and c where a cap lies over it.
NoteFigure grooveFigure(double rise, bool filled) {
  const QPointF root(55, 12);
  const QPointF surface(55, 30);
  const QPointF rootLeft(48, 12);
  const QPointF rootRight(65, 12);
  const QPointF gapLeft(48, 4);
  const QPointF gapMiddle(55, 4);
  const QPointF gapRight(65, 4);
  const QPointF left(37, 30);
  const QPointF right(72, 30);
  const double beta1 = degreesOf(rootLeft.x() - left.x(), left.y() - rootLeft.y());
  const double beta2 = degreesOf(right.x() - rootRight.x(), right.y() - rootRight.y());
  // Where the groove's sides would meet below its root: the whole angle's
  // place, its lines drawn from the surface up.
  const double slope1 = std::tan(beta1 * kDegree);
  const double slope2 = std::tan(beta2 * kDegree);
  const double below = (rootRight.x() - rootLeft.x()) / (slope1 + slope2);
  const QPointF meet(rootLeft.x() + below * slope1, root.y() - below);
  const double toSurface = std::hypot(left.x() - meet.x(), left.y() - meet.y());
  const double overlap = rise > 0.0 ? 7.0 : 0.0;
  const QPointF toeLeft = left - QPointF(overlap, 0);
  const QPointF toeRight = right + QPointF(overlap, 0);
  std::vector<QPointF> bead = arcPoints(toeLeft, toeRight, rise);
  bead.insert(bead.end(), {right, rootRight});
  if (filled) {
    bead.insert(bead.end(), {gapRight, gapLeft});
  }
  bead.insert(bead.end(), {rootLeft, left});
  NoteFigure figure;
  figure.id = QStringLiteral("groove");
  figure.title = QObject::tr("Section of a groove weld with its sizes");
  figure.bounds = QRectF(0, -28, 112, 108);
  figure.areas = {{{QPointF(0, 0), QPointF(55, 0), gapMiddle, gapLeft, rootLeft, left, QPointF(0, 30)}, false},
                  {{QPointF(55, 0), QPointF(112, 0), QPointF(112, 30), right, rootRight, gapRight, gapMiddle}, false},
                  {bead, true}};
  figure.dashed = {{gapMiddle, surface}};
  figure.sizes = {
      {left, rootLeft, QPointF(-17, 0), QStringLiteral("s"), QPointF(16, 21)},
      {left, gapLeft, QPointF(-27, 0), QStringLiteral("t"), QPointF(6, 17)},
      {gapLeft, gapMiddle, QPointF(0, -9), QStringLiteral("g1"), QPointF(49, -11)},
      {gapMiddle, gapRight, QPointF(0, -9), QStringLiteral("g2"), QPointF(62, -11)},
      {left, surface, QPointF(0, 12), QStringLiteral("n1"), QPointF(46, 46), true},
      {surface, right, QPointF(0, 12), QStringLiteral("n2"), QPointF(63.5, 46), true},
      {toeLeft, toeRight, QPointF(0, -48), QStringLiteral("e"), QPointF(55, -24), true},
  };
  if (rise > 0.0) {
    const QPointF middle = (toeLeft + toeRight) / 2.0;
    figure.sizes.push_back({toeLeft, left, QPointF(0, 12), QStringLiteral("c"), QPointF(33.5, 46)});
    figure.sizes.push_back({middle, middle + QPointF(0, rise), QPointF(34, 0), QStringLiteral("h"), QPointF(94, 34)});
  }
  figure.angles = {
      {rootLeft, 44, 90, 90 + beta1, QStringLiteral("Beta1"), QPointF(36, 61)},
      {rootRight, 44, 90 - beta2, 90, QStringLiteral("Beta2"), QPointF(71, 61)},
      {meet, 76, 90 - beta2, 90 + beta1, QObject::tr("Groove Angle"), QPointF(55, 76), true, toSurface},
  };
  figure.names = {{QObject::tr("Part"), QPointF(38, 8)}, {QObject::tr("Other Part"), QPointF(97, 15)}};
  return figure;
}

// Two sheets lapped, two nuggets between them.
NoteFigure spotFigure() {
  NoteFigure figure;
  figure.id = QStringLiteral("spot");
  figure.title = QObject::tr("Section of spot welds with their sizes");
  figure.bounds = QRectF(0, -16, 112, 70);
  figure.areas = {box(0, 0, 112, 18), box(0, 18, 112, 36), box(24, 13, 42, 23, true), box(70, 13, 88, 23, true)};
  figure.sizes = {
      {QPointF(24, 23), QPointF(42, 23), QPointF(0, 21), QObject::tr("Diameter"), QPointF(33, 49)},
      {QPointF(33, 13), QPointF(79, 13), QPointF(0, -20), QObject::tr("Spot Pitch"), QPointF(56, -12)},
  };
  figure.names = {{QObject::tr("Part"), QPointF(12, 27)}, {QObject::tr("Other Part"), QPointF(97, 9)}};
  return figure;
}

// A web under a plate, the weld through the plate its width into the web.
NoteFigure stakeFigure() {
  NoteFigure figure;
  figure.id = QStringLiteral("stake");
  figure.title = QObject::tr("Section of a stake weld with its sizes");
  figure.bounds = QRectF(0, -1, 112, 79);
  figure.areas = {box(0, 40, 112, 58), box(38, 0, 72, 40), box(49, 28, 61, 58, true)};
  figure.dashed = {{QPointF(49, 40), QPointF(61, 40)}};
  figure.sizes = {
      {QPointF(49, 58), QPointF(61, 58), QPointF(0, 9), QObject::tr("Width"), QPointF(55, 72)},
      {QPointF(61, 40), QPointF(61, 28), QPointF(20, 0), QObject::tr("Width"), QPointF(92, 34)},
  };
  figure.names = {{QObject::tr("Part"), QPointF(55, 10)}, {QObject::tr("Other Part"), QPointF(20, 49)}};
  return figure;
}

QString angleText(double degrees) {
  return std::isfinite(degrees) ? QString::number(degrees, 'f', 1) + QChar(0x00B0) : QString(QChar(0x2013));
}

// To 0.1 mm, in another unit with the decimals that show as much.
QString sizeText(double millimetres, const LengthFormat& units) {
  if (!std::isfinite(millimetres)) {
    return QString(QChar(0x2013));
  }
  if (units.display != LengthDisplay::Decimal) {
    return lengthInUnit(millimetres, units);
  }
  const QString unit = units.unit.isEmpty() ? QStringLiteral("mm") : units.unit;
  const double size = lengthUnitSize(unit);
  const int decimals = std::clamp(static_cast<int>(std::ceil(std::log10(size / 0.1) - 1e-9)), 0, 9);
  return QString::number(millimetres / size, 'f', decimals) + QChar(0x00A0) + unit;
}

NoteTable::Line lineOf(const QString& name, const QString& value, const QString& tooltip) {
  NoteTable::Line line;
  line.name = name;
  line.cells = {value};
  line.tooltip = tooltip;
  return line;
}

// The contour a face has that bulges by `rise`.
NoteTable::Line contourLine(double rise) {
  const QString value = !std::isfinite(rise) ? QString(QChar(0x2013))
                        : rise > 0.0         ? QCoreApplication::translate("Choice", "Convex")
                        : rise < 0.0         ? QCoreApplication::translate("Choice", "Concave")
                                             : QCoreApplication::translate("Choice", "Flush");
  return lineOf(QObject::tr("Contour"), value, QObject::tr("The bead's face as the contour and its height h make it"));
}

} // namespace

NoteFigure weldFigure(const QString& type, const QString& contour, bool filled) {
  const bool convex = contour == QStringLiteral("convex");
  if (type == QStringLiteral("fillet")) {
    return filletFigure(convex ? 7.0 : contour == QStringLiteral("concave") ? -5.0 : 0.0, filled);
  }
  if (type == QStringLiteral("groove")) {
    return grooveFigure(convex ? 7.0 : 0.0, filled);
  }
  if (type == QStringLiteral("spot")) {
    return spotFigure();
  }
  if (type == QStringLiteral("stake")) {
    return stakeFigure();
  }
  return {};
}

FilletReference filletReference(double z1, double z2, double penetration, double corner,
                                std::optional<double> bevelHeight, double rise) {
  // In the section: the joint edge at the origin, the other part's face
  // along x, the part's side face `corner` from it.
  const double x = z1 * std::cos(corner * kDegree);
  const double y = z1 * std::sin(corner * kDegree);
  FilletReference reference;
  reference.alpha = degreesOf(y, z2 - x);
  // The bevel ends at its own height, else at the top of z1; one that ends at
  // the joint edge leaves nothing of the bead under the part.
  const bool none = bevelHeight && *bevelHeight <= 1e-9;
  const double bevel = bevelHeight && !none ? *bevelHeight / z1 : 1.0;
  reference.beta = degreesOf(bevel * y, bevel * x + (none ? 0.0 : penetration));
  const double side = std::hypot(z2 - x, y);
  reference.throat = z2 * y / side;
  reference.rise = rise;
  if (rise != 0.0) {
    // The nearest place of the arc from the joint edge.
    const double height = std::abs(rise);
    const double radius = (side * side / 4.0 + height * height) / (2.0 * height);
    const double half = 2.0 * std::atan(2.0 * height / side);
    // The unit vectors out of the bead and from the arc's center to its middle.
    const QPointF out(y / side, (z2 - x) / side);
    const QPointF middle = rise < 0.0 ? -out : out;
    const QPointF center = QPointF((z2 + x) / 2.0, y / 2.0) + (height - radius) * middle;
    const double off = std::hypot(center.x(), center.y());
    const double turn = std::acos(std::clamp(-(center.x() * middle.x() + center.y() * middle.y()) / off, -1.0, 1.0));
    reference.throat = off > 0.0 && turn <= half ? std::abs(radius - off) : std::min(z1, z2);
    if (!std::isfinite(off)) {
      reference.throat = off;
    }
  }
  return reference;
}

GrooveReference grooveReference(double depth, double beta1, double beta2, double gap1, double gap2, double overlap,
                                double rise) {
  GrooveReference reference;
  reference.angle = beta1 + beta2;
  reference.n1 = gap1 + depth * std::tan(beta1 * kDegree);
  reference.n2 = gap2 + depth * std::tan(beta2 * kDegree);
  reference.width = reference.n1 + reference.n2 + 2.0 * overlap;
  reference.rise = rise;
  return reference;
}

NoteTable filletReferenceTable(const FilletReference& reference, const LengthFormat& units) {
  NoteTable table;
  table.lines = {
      lineOf(QObject::tr("Alpha"), angleText(reference.alpha),
             QObject::tr("The angle between the other part's face and the bead's surface; follows from the legs")),
      lineOf(QObject::tr("Beta"), angleText(reference.beta),
             QObject::tr("The angle of the bead's side in the part; follows from c and s")),
      lineOf(QObject::tr("Throat a"), sizeText(reference.throat, units),
             QObject::tr("From the joint edge to the bead's surface; follows from the legs and h")),
      contourLine(reference.rise),
  };
  return table;
}

NoteTable grooveReferenceTable(const GrooveReference& reference, const LengthFormat& units) {
  NoteTable table;
  table.lines = {
      lineOf(QObject::tr("Groove Angle"), angleText(reference.angle),
             QObject::tr("The angle between the groove's sides: Beta1 and Beta2 together")),
      lineOf(QStringLiteral("n1"), sizeText(reference.n1, units),
             QObject::tr("How far the groove opens into the part at the surface: g1 and what Beta1 opens")),
      lineOf(QStringLiteral("n2"), sizeText(reference.n2, units),
             QObject::tr("How far the groove opens into the other part at the surface: g2 and what Beta2 opens")),
      lineOf(QObject::tr("Bead Width e"), sizeText(reference.width, units),
             QObject::tr("The bead's width at the surface: n1, n2 and the cap's overlap on both sides")),
      contourLine(reference.rise),
  };
  return table;
}

QString halfOf(const QString& expression) {
  static const QRegularExpression number(QStringLiteral(R"(^\s*(\d+\.?\d*|\.\d+)\s*(deg|rad|°|mm|cm|m|in|ft)?\s*$)"));
  const auto match = number.match(expression);
  if (!match.hasMatch()) {
    return QStringLiteral("(%1) / 2").arg(expression.trimmed());
  }
  const QString half = QString::number(match.captured(1).toDouble() / 2.0, 'g', 15);
  return match.captured(2).isEmpty() ? half : half + QLatin1Char(' ') + match.captured(2);
}

} // namespace mitcad::cmd
