// SPDX-License-Identifier: MIT
#pragma once

// Where a pattern's elements are, as the model reports them in its preview
// (`element_points`, core/model-api/src/commands.md "Where a pattern's
// elements are"): the Suppressed dots at the copies (mitcad#3050), and the
// place the Direction arrows and the Total Angle ring start from, the
// original's (mitcad#3144).

#include <optional>
#include <vector>

#include <QJsonObject>

#include <gp_Pnt.hxx>

namespace mitcad::cmd {

// Where a pattern's elements are, by element number (element 0 the
// original), from its preview's `element_points` (mitcad#3050): the model
// places each at its copy as built, or at the original moved there for a
// suppressed element; none for one the model has no place of.
std::vector<std::optional<gp_Pnt>> elementPointsOf(const QJsonObject& preview);

// Where a pattern's handles start (mitcad#3144): the original's place the
// model reports in the preview (element 0 of `element_points`), which for a
// joined feature is its own extrusion's middle, not that of the body faces
// it merged into; `picked` (the middle of the picked objects) while no
// preview reports one.
std::optional<gp_Pnt> patternSeedOf(const QJsonObject& preview, const std::optional<gp_Pnt>& picked);

} // namespace mitcad::cmd
