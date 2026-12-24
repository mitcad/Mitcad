// SPDX-License-Identifier: MIT
#pragma once

// Move/Copy in a 3D sketch without the view (mitcad#6144, app/COMMANDS.md
// "Move/Copy in a 3D sketch"): the picks of its Origin and Target Point, a
// point of the sketch by its id or a place its snaps found ("@x,y,z" in the
// sketch's frame), as `sketch3d.move` takes them, and where the points of
// the moved entities are, for the preview's log line. Plain Qt Core, so the
// unit tests read it without a view.

#include <optional>

#include <QJsonValue>
#include <QString>
#include <QStringList>

#include "Sketch3dModel.hpp"

namespace mitcad::sketch {

// A place a snap found that is no point of the sketch (the origin, an
// edge's end or middle, a place on a curve) as a pick's name, and back;
// none for another name.
QString placePick3(const Xyz& at);
std::optional<Xyz> pickedPlace3(const QString& id);
// Where a pick of `model` is: a point's place, or a placePick3's; none for
// an id the sketch lacks.
std::optional<Xyz> pickPlace3(const Sketch3dModel& model, const QString& id);
// The pick as the model's `from` and `to`: the point's id or [x, y, z].
QJsonValue pickInput3(const QString& id);

// Where the points of the entities are, each point once, in the sketch's
// order, whatever order the entities were picked in: "p2 (20.000, 4.000,
// 10.000), p3 (40.000, 8.000, 22.000)"; "none" without points.
QString pointPositions3(const Sketch3dModel& model, const QStringList& entities);

} // namespace mitcad::sketch
