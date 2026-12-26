// SPDX-License-Identifier: MIT
// A Contour's Tab Positions (mitcad#6197, GitHub mitcad/Mitcad#1870): the
// panel's picks and the model's `tabs.positions`. A click on an edge or a
// sketch curve is kept as the place clicked, a point of its own
// (fixedPointItem), so that one edge holds several tabs; a vertex or a
// point is kept as itself. A click on a tab placed already takes it out.
#pragma once

#include "framework/Selection.hpp"

#include <functional>

#include <QJsonArray>
#include <QJsonValue>
#include <QString>

namespace mitcad::cam {

// What a click on `clicked` puts in Tab Positions holding `held`: the
// place clicked as a point, or the point held there already (within
// `reach` mm), which the click then takes out; an item that is no edge or
// curve, or without its place, as it is.
SelectionItem tabPosition(const SelectionItem& clicked, const Selection& held, double reach);

// How near a held tab's middle a click is on it (mm): half the Tab Width,
// `width` in mm (not a number: not known yet).
double tabReach(double width);

// The pick of a reference that is a place itself, `{"point": [x, y, z]}` in
// the coordinates of `occurrence`: a tab's, and any point of a setup or an
// operation whose sketch or construction point went when its part became
// the bodies of the component above (mitcad#6681). An invalid item for
// another reference.
SelectionItem placeItem(const QJsonValue& at, const QString& occurrence);

// The picks of an operation's `tabs.positions`, to edit it; `itemsOf`
// gives those that are references to the design.
Selection tabPositionItems(const QJsonArray& positions, const std::function<Selection(const QJsonArray&)>& itemsOf);

} // namespace mitcad::cam
