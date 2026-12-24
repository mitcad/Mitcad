// SPDX-License-Identifier: MIT
#include "MoveDragMotion.hpp"

#include <algorithm>
#include <cmath>

#include <QJsonArray>
#include <QJsonValue>
#include <QString>

#include <gp_Ax1.hxx>
#include <gp_Dir.hxx>
#include <gp_Vec.hxx>
#include <gp_XYZ.hxx>

namespace mitcad::cmd {

gp_Trsf freeRotation(double rx, double ry, double rz) {
  gp_Trsf x;
  x.SetRotation(gp_Ax1(gp_Pnt(0, 0, 0), gp_Dir(1, 0, 0)), rx);
  gp_Trsf y;
  y.SetRotation(gp_Ax1(gp_Pnt(0, 0, 0), gp_Dir(0, 1, 0)), ry);
  gp_Trsf z;
  z.SetRotation(gp_Ax1(gp_Pnt(0, 0, 0), gp_Dir(0, 0, 1)), rz);
  return z * y * x;
}

std::optional<gp_Trsf> moveMotion(const CommandState& state, const gp_Pnt& pivot) {
  const QString type = state.choice(QStringLiteral("type"));
  const auto value = [&state](const char* id) { return state.value(QString::fromLatin1(id)); };
  if (type == QStringLiteral("free")) {
    const double rx = value("rx");
    const double ry = value("ry");
    const double rz = value("rz");
    const gp_XYZ t(value("tx"), value("ty"), value("tz"));
    if (!std::isfinite(rx) || !std::isfinite(ry) || !std::isfinite(rz) || !std::isfinite(t.X()) ||
        !std::isfinite(t.Y()) || !std::isfinite(t.Z())) {
      return std::nullopt;
    }
    // p -> R (p - c) + c + t, as the definition's matrix (transformOf).
    const gp_Trsf rotation = freeRotation(rx, ry, rz);
    gp_XYZ turned = pivot.XYZ();
    rotation.Transforms(turned);
    const gp_XYZ moved = pivot.XYZ() - turned + t;
    gp_Trsf motion;
    motion.SetValues(rotation.Value(1, 1), rotation.Value(1, 2), rotation.Value(1, 3), moved.X(),
                     rotation.Value(2, 1), rotation.Value(2, 2), rotation.Value(2, 3), moved.Y(),
                     rotation.Value(3, 1), rotation.Value(3, 2), rotation.Value(3, 3), moved.Z());
    return motion;
  }
  if (type == QStringLiteral("translate")) {
    const gp_XYZ t(value("x"), value("y"), value("z"));
    if (!std::isfinite(t.X()) || !std::isfinite(t.Y()) || !std::isfinite(t.Z())) {
      return std::nullopt;
    }
    gp_Trsf motion;
    motion.SetTranslation(gp_Vec(t));
    return motion;
  }
  return std::nullopt;
}

namespace {

// Distances along the move's component's axes as a vector of the design
// (mitcad#2305); the identity leaves them exactly as they are.
gp_XYZ inDesign(const gp_XYZ& moved, const gp_Trsf& frame) { return gp_Vec(moved).Transformed(frame).XYZ(); }

} // namespace

gp_Dir moveAxisOf(const gp_Trsf& frame, int axis) {
  return gp_Dir(axis == 0 ? 1 : 0, axis == 1 ? 1 : 0, axis == 0 || axis == 1 ? 0 : 1).Transformed(frame);
}

std::optional<gp_Pnt> freeMovedMiddle(const CommandState& state, const gp_Pnt& pivot, const gp_Trsf& frame) {
  const gp_XYZ moved(state.value(QStringLiteral("tx")), state.value(QStringLiteral("ty")),
                     state.value(QStringLiteral("tz")));
  if (!std::isfinite(moved.X()) || !std::isfinite(moved.Y()) || !std::isfinite(moved.Z())) {
    return std::nullopt;
  }
  return gp_Pnt(pivot.XYZ() + inDesign(moved, frame));
}

std::optional<gp_Pnt> freeArrowOrigin(const CommandState& state, const gp_Pnt& pivot, int axis,
                                      const gp_Trsf& frame) {
  if (axis < 0 || axis > 2) {
    return std::nullopt;
  }
  gp_XYZ moved(state.value(QStringLiteral("tx")), state.value(QStringLiteral("ty")), state.value(QStringLiteral("tz")));
  if (!std::isfinite(moved.X()) || !std::isfinite(moved.Y()) || !std::isfinite(moved.Z())) {
    return std::nullopt;
  }
  // Its own distance left out exactly (not added and taken off again):
  // the start stays the same while its own value is dragged, and the drag
  // keeps its grab (ManipulatorOverlay::setHandles).
  moved.SetCoord(axis + 1, 0.0);
  return gp_Pnt(pivot.XYZ() + inDesign(moved, frame));
}

FreeMove freeMoveOf(const QJsonArray& rows, const gp_Pnt& pivot) {
  const auto at = [&rows](int r, int c) { return rows.at(r).toArray().at(c).toDouble(); };
  // R = Rz Ry Rx.
  FreeMove move;
  move.ry = std::asin(std::clamp(-at(2, 0), -1.0, 1.0));
  move.rx = std::atan2(at(2, 1), at(2, 2));
  move.rz = std::atan2(at(1, 0), at(0, 0));
  // t' = c - R c + t, so t = t' - c + R c.
  gp_XYZ turned = pivot.XYZ();
  freeRotation(move.rx, move.ry, move.rz).Transforms(turned);
  move.moved = gp_XYZ(at(0, 3), at(1, 3), at(2, 3)) - pivot.XYZ() + turned;
  return move;
}

QJsonArray freeMatrixOf(const FreeMove& move, const gp_Pnt& pivot) {
  // Turn about the pivot, then move: p -> R (p - c) + c + t.
  const gp_Trsf rotation = freeRotation(move.rx, move.ry, move.rz);
  gp_XYZ turned = pivot.XYZ();
  rotation.Transforms(turned);
  const gp_XYZ t = pivot.XYZ() - turned + move.moved;
  QJsonArray rows;
  for (int r = 1; r <= 3; ++r) {
    rows.append(QJsonArray{rotation.Value(r, 1), rotation.Value(r, 2), rotation.Value(r, 3), t.Coord(r)});
  }
  return rows;
}

namespace {

// A point or a direction of a basis: [x, y, z]; none unless three finite
// numbers.
std::optional<gp_XYZ> xyzOf(const QJsonValue& value) {
  const QJsonArray array = value.toArray();
  if (array.size() != 3) {
    return std::nullopt;
  }
  const gp_XYZ xyz(array.at(0).toDouble(std::nan("")), array.at(1).toDouble(std::nan("")),
                   array.at(2).toDouble(std::nan("")));
  if (!std::isfinite(xyz.X()) || !std::isfinite(xyz.Y()) || !std::isfinite(xyz.Z())) {
    return std::nullopt;
  }
  return xyz;
}

} // namespace

std::optional<gp_Trsf> basisMotion(const CommandState& state, const QJsonObject& basis) {
  const QString type = state.choice(QStringLiteral("type"));
  if (basis.value(QStringLiteral("type")).toString() != type) {
    return std::nullopt;
  }
  gp_Trsf motion;
  if (type == QStringLiteral("rotate")) {
    const auto origin = xyzOf(basis.value(QStringLiteral("origin")));
    const auto direction = xyzOf(basis.value(QStringLiteral("direction")));
    const double angle = state.value(QStringLiteral("angle"));
    if (!origin || !direction || direction->Modulus() < 1e-12 || !std::isfinite(angle)) {
      return std::nullopt;
    }
    // Right-handed about the axis, as the model's rotation.
    motion.SetRotation(gp_Ax1(gp_Pnt(*origin), gp_Dir(*direction)), angle);
    return motion;
  }
  if (type == QStringLiteral("point_to_point")) {
    const auto from = xyzOf(basis.value(QStringLiteral("from")));
    const auto to = xyzOf(basis.value(QStringLiteral("to")));
    if (!from || !to) {
      return std::nullopt;
    }
    // Along: only that distance, along the axis of the move's component
    // the basis is given in (mitcad#2339), as the model keeps it.
    gp_XYZ moved = *to - *from;
    const QString along = state.choice(QStringLiteral("along"));
    const int axis = along == QStringLiteral("x") ? 1 : along == QStringLiteral("y") ? 2 : along == QStringLiteral("z") ? 3 : 0;
    if (axis != 0) {
      const double kept = moved.Coord(axis);
      moved = gp_XYZ(0, 0, 0);
      moved.SetCoord(axis, kept);
    }
    motion.SetTranslation(gp_Vec(moved));
    return motion;
  }
  if (type == QStringLiteral("point_to_position")) {
    const auto point = xyzOf(basis.value(QStringLiteral("point")));
    const gp_XYZ position(state.value(QStringLiteral("px")), state.value(QStringLiteral("py")),
                          state.value(QStringLiteral("pz")));
    if (!point || !std::isfinite(position.X()) || !std::isfinite(position.Y()) || !std::isfinite(position.Z())) {
      return std::nullopt;
    }
    motion.SetTranslation(gp_Vec(position - *point));
    return motion;
  }
  return std::nullopt;
}

std::optional<gp_Ax1> keptRotateAxis(const QJsonObject& kept, const QJsonValue& axis, const QString& occurrence,
                                     const gp_Trsf& frame) {
  const QJsonObject basis = kept.value(QStringLiteral("basis")).toObject();
  if (basis.value(QStringLiteral("type")).toString() != QStringLiteral("rotate") ||
      kept.value(QStringLiteral("axis")) != axis || kept.value(QStringLiteral("occurrence")).toString() != occurrence) {
    return std::nullopt;
  }
  const auto origin = xyzOf(basis.value(QStringLiteral("origin")));
  const auto direction = xyzOf(basis.value(QStringLiteral("direction")));
  if (!origin || !direction || direction->Modulus() < 1e-12) {
    return std::nullopt;
  }
  return gp_Ax1(gp_Pnt(*origin), gp_Dir(*direction)).Transformed(frame);
}

QJsonObject rotateBasisToKeep(const QJsonObject& report, const QString& type, const QJsonValue& axis,
                              const QString& occurrence) {
  const QJsonObject basis = report.value(QStringLiteral("motion")).toObject();
  if (type != QStringLiteral("rotate") || basis.value(QStringLiteral("type")).toString() != QStringLiteral("rotate") ||
      axis.isNull() || axis.isUndefined()) {
    return QJsonObject();
  }
  return QJsonObject{
      {QStringLiteral("basis"), basis}, {QStringLiteral("axis"), axis}, {QStringLiteral("occurrence"), occurrence}};
}

std::optional<gp_Ax1> rotateRingAxis(const QJsonObject& kept, const QJsonValue& axis, const QString& occurrence,
                                     const gp_Trsf& frame, const std::function<std::optional<gp_Ax1>()>& picked,
                                     const gp_Pnt& center) {
  // The axis the model turns about once a preview reported it, the picked
  // geometry's own until then.
  std::optional<gp_Ax1> line;
  if (!kept.isEmpty()) {
    line = keptRotateAxis(kept, axis, occurrence, frame);
  }
  if (!line && picked) {
    line = picked();
  }
  if (!line) {
    return std::nullopt;
  }
  const gp_Vec along(line->Direction());
  const gp_Pnt foot = line->Location().Translated(along * gp_Vec(line->Location(), center).Dot(along));
  return gp_Ax1(foot, line->Direction());
}

namespace {

constexpr double kFullTurn = 6.283185307179586476925286766559;

// `angle` plus or minus whole turns, nearest `to`.
double nearTurn(double angle, double to) { return angle + kFullTurn * std::round((to - angle) / kFullTurn); }

} // namespace

FreeMove freeAnglesNear(const gp_Mat& rotation, const FreeMove& wanted) {
  // R = Rz(c) Ry(b) Rx(a): its first column is (cos c cos b, sin c cos b,
  // -sin b). The Z Angle first; then Rz(-c) R = Ry(b) Rx(a) gives the
  // other two, so that the three always make R again, also where cos b is
  // tiny and c is ill-defined. The other set, Rz(c + pi) Ry(pi - b)
  // Rx(a + pi), is the same R with the other sign of cos b: the wanted Y
  // Angle's sign tells which of the two it is.
  const double side = std::cos(wanted.ry) < 0.0 ? -1.0 : 1.0;
  FreeMove move = wanted;
  if (std::hypot(rotation.Value(1, 1), rotation.Value(2, 1)) > 1e-9) {
    move.rz = nearTurn(std::atan2(side * rotation.Value(2, 1), side * rotation.Value(1, 1)), wanted.rz);
  }
  gp_Mat unturned;
  unturned.SetRotation(gp_XYZ(0, 0, 1), -move.rz);
  // Ry(b) Rx(a): rows (cos b, sin b sin a, sin b cos a),
  // (0, cos a, -sin a), (-sin b, cos b sin a, cos b cos a).
  const gp_Mat yx = unturned.Multiplied(rotation);
  move.rx = nearTurn(std::atan2(-yx.Value(2, 3), yx.Value(2, 2)), wanted.rx);
  move.ry = nearTurn(std::atan2(-yx.Value(3, 1), yx.Value(1, 1)), wanted.ry);
  return move;
}

FreeMove freeRingTurn(const FreeMove& start, int axis, double angle) {
  if (axis < 0 || axis > 2 || !std::isfinite(angle) || angle == 0.0) {
    return start;
  }
  FreeMove from = start;
  if (axis == 2) {
    from.rz += angle; // Rz(angle) Rz(c) = Rz(c + angle)
    return from;
  }
  constexpr double halfTurn = kFullTurn / 2.0;
  constexpr double tiny = 1e-9;
  if (std::abs(std::cos(start.ry)) <= tiny) {
    // At a Y Angle of +-90 deg only X less Z (at -90 deg X plus Z) counts:
    // of the sets that make the start's turn, the nearest one from which
    // the ring turns the Y Angle alone (below). Any other would have the X
    // and Z Angles leap at the drag's first step.
    const double rz = axis == 0 ? halfTurn / 2.0 : 0.0;
    from.rz = rz + halfTurn * std::nearbyint((start.rz - rz) / halfTurn);
    from.rx += std::sin(start.ry) > 0.0 ? from.rz - start.rz : start.rz - from.rz;
  }
  // The body's own X axis, Rz(c) Ry(b) x, along the ring's axis, over cos b.
  const double along = axis == 0 ? std::cos(from.rz) : std::sin(from.rz);
  if (std::abs(along) <= tiny) {
    // Square to the ring: the ring turns the body about the axis the Y
    // Angle turns about, or against it, on through +-90 deg.
    const bool with = axis == 0 ? std::sin(from.rz) < 0.0 : std::cos(from.rz) > 0.0;
    from.ry += with ? angle : -angle;
    return from;
  }
  gp_Mat turn;
  turn.SetRotation(gp_XYZ(axis == 0 ? 1 : 0, axis == 1 ? 1 : 0, 0), angle);
  // After the turn the inputs had: about the ring's axis as it is drawn.
  const gp_Mat turned = turn.Multiplied(freeRotation(from.rx, from.ry, from.rz).VectorialPart());
  // Else the Y Angle never reaches +-90 deg on the way round, so the angles
  // followed from the start stay in its set: Y within the same half turn, Z
  // within half a turn of its start (the body's X axis never crosses the
  // plane through Z and the ring's axis), and X goes round once for each
  // turn of the ring, with it or against it, never half a turn away from it.
  from.rx += along * std::cos(from.ry) > 0.0 ? angle : -angle;
  return freeAnglesNear(turned, from);
}

void freeRingDragged(int axis, const CommandState& atStart, CommandState& state) {
  static const char* const ids[] = {"rx", "ry", "rz"};
  if (axis < 0 || axis > 2) {
    return;
  }
  const QString key = QLatin1String(ids[axis]);
  FreeMove start;
  start.rx = atStart.value(QStringLiteral("rx"));
  start.ry = atStart.value(QStringLiteral("ry"));
  start.rz = atStart.value(QStringLiteral("rz"));
  const double angle = state.value(key) - atStart.value(key);
  if (!std::isfinite(start.rx) || !std::isfinite(start.ry) || !std::isfinite(start.rz) || !std::isfinite(angle)) {
    return; // an angle that is no number: the dragged one alone, as before
  }
  const FreeMove turned = freeRingTurn(start, axis, angle);
  const double angles[] = {turned.rx, turned.ry, turned.rz};
  constexpr double degreesPerRadian = 57.29577951308232;
  constexpr double radiansPerDegree = 3.14159265358979323846 / 180.0; // as a typed angle reads
  for (int i = 0; i < 3; ++i) {
    const QString id = QLatin1String(ids[i]);
    if (std::abs(angles[i] - atStart.value(id)) <= 1e-9) {
      // As it was when the drag began, also after steps that changed it:
      // its value and text (a parameter, an expression) of then.
      state.setValue(id, atStart.value(id));
      state.setText(id, atStart.text(id));
      continue;
    }
    if (std::abs(angles[i] - state.value(id)) <= 1e-9) {
      continue; // as the drag set it
    }
    double shown = std::round(angles[i] * degreesPerRadian * 100.0) / 100.0;
    if (shown == 0.0) {
      shown = 0.0; // not "-0"
    }
    state.setText(id, QString::number(shown, 'g', 10) + QChar(0x00B0));
    state.setValue(id, shown * radiansPerDegree);
  }
}

} // namespace mitcad::cmd
