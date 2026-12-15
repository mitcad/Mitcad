// SPDX-License-Identifier: MIT
#include "MoveDragMotion.hpp"

#include <algorithm>
#include <cmath>
#include <limits>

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
  // tiny and c is ill-defined.
  const double halfTurn = kFullTurn / 2.0;
  double zs[2] = {wanted.rz, wanted.rz};
  int count = 1;
  if (std::hypot(rotation.Value(1, 1), rotation.Value(2, 1)) > 1e-9) {
    const double z = std::atan2(rotation.Value(2, 1), rotation.Value(1, 1));
    // The other set: Rz(c + pi) Ry(pi - b) Rx(a + pi) is the same R.
    zs[0] = nearTurn(z, wanted.rz);
    zs[1] = nearTurn(z + halfTurn, wanted.rz);
    count = 2;
  }
  FreeMove best = wanted;
  double bestApart = std::numeric_limits<double>::infinity();
  for (int i = 0; i < count; ++i) {
    gp_Mat unturned;
    unturned.SetRotation(gp_XYZ(0, 0, 1), -zs[i]);
    // Ry(b) Rx(a): rows (cos b, sin b sin a, sin b cos a),
    // (0, cos a, -sin a), (-sin b, cos b sin a, cos b cos a).
    const gp_Mat yx = unturned.Multiplied(rotation);
    FreeMove move = wanted;
    move.rz = zs[i];
    move.rx = nearTurn(std::atan2(-yx.Value(2, 3), yx.Value(2, 2)), wanted.rx);
    move.ry = nearTurn(std::atan2(-yx.Value(3, 1), yx.Value(1, 1)), wanted.ry);
    const double apart = std::abs(move.rx - wanted.rx) + std::abs(move.ry - wanted.ry) + std::abs(move.rz - wanted.rz);
    if (apart < bestApart) {
      bestApart = apart;
      best = move;
    }
  }
  return best;
}

FreeMove freeRingTurn(const FreeMove& start, int axis, double angle) {
  if (axis < 0 || axis > 2 || !std::isfinite(angle)) {
    return start;
  }
  gp_Mat turn;
  turn.SetRotation(gp_XYZ(axis == 0 ? 1 : 0, axis == 1 ? 1 : 0, axis == 2 ? 1 : 0), angle);
  // After the turn the inputs had: about the ring's axis as it is drawn.
  const gp_Mat turned = turn.Multiplied(freeRotation(start.rx, start.ry, start.rz).VectorialPart());
  // Read nearest the angles the dragged one alone would give: where they
  // make the same turn (all angles 0 but the dragged one, any Z ring drag,
  // a Y ring drag with the Z Angle 0) they are the result as they are.
  FreeMove alone = start;
  (axis == 0 ? alone.rx : axis == 1 ? alone.ry : alone.rz) += angle;
  return freeAnglesNear(turned, alone);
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
    if (std::abs(angles[i] - state.value(id)) <= 1e-9) {
      continue; // as it is: its text kept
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
