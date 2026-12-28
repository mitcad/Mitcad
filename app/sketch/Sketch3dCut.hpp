// SPDX-License-Identifier: MIT
#pragma once

// Trim, Extend, Break, Split at Point and Offset of a 3D sketch without the
// view (mitcad#6979): the `sketch3d.trim`, `.extend`, `.break` and `.offset`
// commands a pick sends (with `preview`, which changes nothing, for what the
// view shows before the click), their previews read, the pieces a drag of
// Trim has crossed and the chain Offset takes from one pick. The model works out every piece, extension and copy
// (core/sketch/src/spatial_edit/). Local coordinates (mm). Plain Qt Core, so
// the unit tests need no view.

#include <functional>
#include <optional>
#include <utility>
#include <vector>

#include <QJsonObject>
#include <QJsonValue>
#include <QPointF>
#include <QString>
#include <QStringList>

#include "Sketch3dModel.hpp"

namespace mitcad::sketch {

// A place on a curve of the sketch.
struct CurvePick3 {
  QString curve;
  Xyz at{};
};

using Path3 = std::vector<Xyz>;

// A curve of the sketch as points along it.
struct CurvePath3 {
  QString curve;
  Path3 points;
  bool construction = false;
};

// sketch3d.trim of the pieces at the picks, as one step.
QJsonObject trimCommand(const QString& sketch, const std::vector<CurvePick3>& picks, bool preview = false);
// sketch3d.extend of the end nearest the pick, to the next curve or to
// `target` ({"construction": "F3"}, {"face": …}, {"sketch": "F4"}).
QJsonObject extendCommand(const QString& sketch, const CurvePick3& pick, const QJsonObject& target = {},
                          bool preview = false);
// sketch3d.break where curves cross on either side of the pick (Break), or
// with `atPoint` at the pick itself (Split at Point).
QJsonObject breakCommand(const QString& sketch, const CurvePick3& pick, bool atPoint, bool preview = false);
// sketch3d.break at a point of the sketch that lies on the curve.
QJsonObject breakAtPointCommand(const QString& sketch, const QString& curve, const QString& point);
// sketch3d.offset; `by` a number (mm) or the typed expression, to the
// side of the place `toward` when there is one.
QJsonObject offsetCommand(const QString& sketch, const QStringList& curves, const QJsonValue& by,
                          const std::optional<Xyz>& toward, bool roundCorners,
                          bool preview = false);

// The `paths` and the `places` of a preview's answer.
std::vector<Path3> previewPaths(const QJsonObject& answer);
std::vector<Xyz> previewPlaces(const QJsonObject& answer);
std::optional<Xyz> previewNormal(const QJsonObject& answer);

// The same piece of a curve: the previews of two picks on it.
bool samePiece(const Path3& a, const Path3& b);

// Where a path on the screen is nearest to `pointer`.
struct ScreenPlace {
  Xyz at{};
  double pixels = 1e300;
};
using Project3 = std::function<QPointF(const Xyz&)>;
ScreenPlace nearestOnScreen(const Path3& path, const QPointF& pointer, const Project3& project);
// Where the pointer's way from `from` to `to` crosses the path on the
// screen: how far along the way (0 to 1), and the place on the path.
std::vector<std::pair<double, Xyz>> screenCrossings(const Path3& path, const QPointF& from, const QPointF& to,
                                                    const Project3& project);

// The curves joined end to end with `picked`, in the sketch's order: from
// each end on while exactly one other curve ends there, ordinary with
// ordinary and construction with construction ones.
QStringList joinedChain(const std::vector<CurvePath3>& curves, const QString& picked);
// How far `at` is from the nearest of the paths (1e300 for none).
double distanceToPaths(const std::vector<Path3>& paths, const Xyz& at);

} // namespace mitcad::sketch
