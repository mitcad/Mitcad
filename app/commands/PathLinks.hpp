// SPDX-License-Identifier: MIT
#pragma once

// Paths along curves of another component (mitcad#5438, mitcad#5456,
// app/COMMANDS.md "Path links in the Loft panel and an edited Sweep's
// auxiliary curve"): the `datum_links` a Pipe, a Sweep or a Loft panel writes
// for a path, a rail or a centre line picked in an occurrence of another
// component, the picks put back where they were picked when a saved feature
// is edited, and the link of an edited feature's auxiliary curve, which the
// panels keep without showing; the Surface Sweep and Surface Loft panels
// alike (mitcad#5487). Plain Qt Core: read by SweepCommands.cpp,
// SurfaceCommands.cpp and the unit test path_links_edit.

#include <functional>

#include <QJsonObject>
#include <QJsonValue>
#include <QString>

#include "../framework/Selection.hpp"

namespace mitcad::cmd {

// The sketch, 3D sketch or curve feature a saved path runs along (the key
// of its link in `datum_links`): `feature`, `spatial_sketch` or `sketch`
// of the path; empty for edges, fixed curves and a helix.
QString pathLinkKey(const QJsonValue& path);

// The component a path's links lead to and the occurrence it is seen at.
struct PathLinkHome {
  QString component = QStringLiteral("C0");
  QString occurrence; // empty: the root
};

// Where the links of a feature's path lead (mitcad#6471), from the
// `components` query: an edited feature's saved target (`keptLinks`, its
// `datum_links`; empty for a new feature) while that occurrence is in the
// design, none when its links name none; else the active component where the
// view shows it (seenOccurrencePath).
PathLinkHome pathLinkHome(const QJsonObject& components, const QJsonObject& keptLinks);

// Adds to `datumLinks` the link of each pick of `items` that is a curve
// feature, a sketch or a sketch curve of another component than `active`
// (`componentOf` gives an occurrence path's component): from the
// occurrence it was picked at (`source`) to `home`, where the active
// component is seen (`target`; left out when empty, the root). Picks of
// `active`'s own curves, edges and features already linked add nothing.
void addPickLinks(const Selection& items, const QString& active, const QString& home,
                  const std::function<QString(const QString&)>& componentOf, QJsonObject& datumLinks);

// Puts each pick of `items` whose feature `datumLinks` links back in the
// occurrence its link was made from, so that an edited feature shows it
// there and links it again as it was. Whether a pick changed.
bool relinkPicks(Selection& items, const QJsonObject& datumLinks);

// Adds to `datumLinks` the saved link (from `keptLinks`, the edited
// feature's `datum_links`) of the curve the saved `frame` runs along, when
// it is an auxiliary curve (`{"type": "auxiliary", "curve": <path>}`) of
// another component: the panels keep such a frame without showing it.
void addFrameLink(const QJsonObject& frame, const QJsonObject& keptLinks, QJsonObject& datumLinks);

// The frame an edited Surface Sweep writes again (mitcad#5487): its saved
// `frame` (made through the API, not shown in the panel) while the sweep
// stays `perpendicular`, its auxiliary curve's link added to `datumLinks`
// from `keptLinks` (addFrameLink); empty when it turns parallel or had
// none, which adds no link.
QJsonObject keptFrame(const QJsonObject& frame, bool perpendicular, const QJsonObject& keptLinks,
                      QJsonObject& datumLinks);

} // namespace mitcad::cmd
