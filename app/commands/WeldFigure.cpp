// SPDX-License-Identifier: MIT
// The Weld panel's figure and reference values (mitcad#6571): see
// WeldFigure.hpp.
#include "WeldFigure.hpp"

#include <algorithm>
#include <cmath>

#include <QObject>
#include <QRegularExpression>

namespace mitcad::cmd {
namespace {

constexpr double kDegree = 3.14159265358979323846 / 180.0;

double degreesOf(double y, double x) { return std::atan2(y, x) / kDegree; }

NoteFigure::Area box(double left, double bottom, double right, double top, bool made = false) {
  return {{QPointF(left, bottom), QPointF(right, bottom), QPointF(right, top), QPointF(left, top)}, made};
}

// The plate the other part is, the part standing on it, the bead in the
// corner: z1 up the part, z2 along the plate, s under the part.
NoteFigure filletFigure() {
  const QPointF root(55, 26);
  const QPointF top(55, 48);
  const QPointF toe(69, 26);
  const QPointF under(43, 26);
  const double alpha = degreesOf(top.y() - toe.y(), toe.x() - top.x());
  const double beta = degreesOf(top.y() - under.y(), top.x() - under.x());
  // The throat square to the bead's surface, its line moved along it.
  const QPointF surface = toe - top;
  const QPointF way = surface / std::hypot(surface.x(), surface.y());
  const QPointF off = root - top;
  const QPointF foot = top + (off.x() * way.x() + off.y() * way.y()) * way;
  NoteFigure figure;
  figure.id = QStringLiteral("fillet");
  figure.title = QObject::tr("Section of a fillet weld with its sizes");
  figure.bounds = QRectF(0, -1, 112, 81);
  figure.areas = {box(0, 0, 112, 26), box(29, 26, 55, 79), {{under, toe, top}, true}};
  figure.dashed = {{root, top}};
  figure.sizes = {
      {top, toe, QPointF(26, 0), QStringLiteral("z1"), QPointF(86.5, 37)},
      {top, toe, QPointF(0, 12), QStringLiteral("z2"), QPointF(74.5, 60)},
      {under, root, QPointF(0, -13), QStringLiteral("s"), QPointF(49, 8)},
      {root, foot, 22.0 * way, QStringLiteral("a"), QPointF(74.5, 5), true},
  };
  figure.angles = {
      {toe, 46, 180 - alpha, 180, QStringLiteral("Alpha"), QPointF(14, 50), true},
      {under, 54, 0, beta, QStringLiteral("Beta"), QPointF(101, 52), true},
  };
  figure.names = {{QObject::tr("Part"), QPointF(42, 74)}, {QObject::tr("Other Part"), QPointF(18, 12)}};
  return figure;
}

// Two plates end to end, the V between them: s deep, each part's bevel and
// its root gap from the joint, the dashed line (mitcad#6702).
NoteFigure grooveFigure() {
  const QPointF root(55, 6);
  const QPointF surface(55, 30);
  const QPointF rootLeft(48, 6);
  const QPointF rootRight(65, 6);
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
  NoteFigure figure;
  figure.id = QStringLiteral("groove");
  figure.title = QObject::tr("Section of a groove weld with its sizes");
  figure.bounds = QRectF(0, -15, 112, 92);
  figure.areas = {box(0, 0, 55, 30), box(55, 0, 112, 30), {{left, rootLeft, rootRight, right}, true}};
  figure.dashed = {{root, surface}};
  figure.sizes = {
      {left, rootLeft, QPointF(-9, 0), QStringLiteral("s"), QPointF(23, 18)},
      {rootLeft, root, QPointF(0, -11), QStringLiteral("g1"), QPointF(49, -11)},
      {root, rootRight, QPointF(0, -11), QStringLiteral("g2"), QPointF(62, -11)},
      {left, surface, QPointF(0, 10), QStringLiteral("n1"), QPointF(42, 44.5), true},
      {surface, right, QPointF(0, 10), QStringLiteral("n2"), QPointF(60, 44.5), true},
  };
  figure.angles = {
      {rootLeft, 46, 90, 90 + beta1, QStringLiteral("Beta1"), QPointF(36, 56.5)},
      {rootRight, 46, 90 - beta2, 90, QStringLiteral("Beta2"), QPointF(71, 57)},
      {meet, 84, 90 - beta2, 90 + beta1, QObject::tr("Groove Angle"), QPointF(55, 72), true, toSurface},
  };
  figure.names = {{QObject::tr("Part"), QPointF(12, 15)}, {QObject::tr("Other Part"), QPointF(92, 15)}};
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

} // namespace

NoteFigure weldFigure(const QString& type) {
  if (type == QStringLiteral("fillet")) {
    return filletFigure();
  }
  if (type == QStringLiteral("groove")) {
    return grooveFigure();
  }
  if (type == QStringLiteral("spot")) {
    return spotFigure();
  }
  if (type == QStringLiteral("stake")) {
    return stakeFigure();
  }
  return {};
}

FilletReference filletReference(double z1, double z2, double penetration, double corner) {
  // In the section: the joint edge at the origin, the other part's face
  // along x, the part's side face `corner` from it.
  const double x = z1 * std::cos(corner * kDegree);
  const double y = z1 * std::sin(corner * kDegree);
  FilletReference reference;
  reference.alpha = degreesOf(y, z2 - x);
  reference.beta = degreesOf(y, x + penetration);
  reference.throat = z2 * y / std::hypot(z2 - x, y);
  return reference;
}

GrooveReference grooveReference(double depth, double beta1, double beta2, double gap1, double gap2) {
  GrooveReference reference;
  reference.angle = beta1 + beta2;
  reference.n1 = gap1 + depth * std::tan(beta1 * kDegree);
  reference.n2 = gap2 + depth * std::tan(beta2 * kDegree);
  return reference;
}

NoteTable filletReferenceTable(const FilletReference& reference, const LengthFormat& units) {
  NoteTable table;
  table.lines = {
      lineOf(QObject::tr("Alpha"), angleText(reference.alpha),
             QObject::tr("The angle between the other part's face and the bead's surface; follows from the legs")),
      lineOf(QObject::tr("Beta"), angleText(reference.beta),
             QObject::tr("The angle of the bead's side in the part; follows from z1 and s")),
      lineOf(QObject::tr("Throat a"), sizeText(reference.throat, units),
             QObject::tr("From the joint edge to the bead's surface; follows from the legs")),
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
