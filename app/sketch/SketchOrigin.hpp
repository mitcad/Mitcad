// SPDX-License-Identifier: MIT
// A sketch's origin chosen on its plane (mitcad#3204, GitHub
// mitcad/Mitcad#775, app/COMMANDS.md "A sketch's origin on its plane"):
// what Create Sketch and Redefine Sketch Plane send as `origin`
// (core/model-api/src/reference/sketch-geometry.md "A sketch's origin on its plane") for a
// picked vertex, circular or straight edge or construction point, or for a
// planar face's center, and the item that shows a definition's origin.
// Plain Qt Core; read by the unit test sketch_origin.
#pragma once

#include <functional>
#include <optional>
#include <utility>

#include <QJsonValue>
#include <QString>

#include "../framework/Selection.hpp"

namespace mitcad::sketch {

// `"face_center"`: the center of the planar face the sketch lies on.
QString faceCenterOrigin();

// Whether a definition's origin is the face's center.
bool isFaceCenterOrigin(const QJsonValue& origin);

// Whether a picked item can be a sketch's origin: a vertex of a body, a
// circular edge (its center) or a straight one (its middle), or a
// construction point. Not the design's origin point: it is the plane's own
// origin already where the plane runs through it, else its projection.
bool isOriginPick(const SelectionItem& item);

// The model's `origin` of such an item (`{"vertex", "body"}`, `{"edge",
// "body"}`, `{"point"}`), also of an edge read back by originItem (no curve
// type); null for anything else.
QJsonValue originRef(const SelectionItem& item);

// A definition's origin as the item that shows it, placed at
// `occurrence`: a vertex, an edge or a construction point; none for the
// face's center, no origin, or anything it cannot read.
std::optional<SelectionItem> originItem(const QJsonValue& origin, const QString& occurrence = QString());

// Create Sketch's selection of a plane or planar face (`isSupport`) with a
// point beside it to be the sketch's origin, in either order: the indices
// of the support and of the point. None for any other selection, and for
// a point of another occurrence than the support's (the model finds the
// origin in the sketch's own component).
std::optional<std::pair<int, int>> supportAndOrigin(const Selection& selection,
                                                    const std::function<bool(const SelectionItem&)>& isSupport);

} // namespace mitcad::sketch
