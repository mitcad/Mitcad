// SPDX-License-Identifier: MIT
#pragma once

// Where a pattern's elements are, as the model reports them in its preview
// (`element_points`, core/model-api/src/reference/solid-features.md "Where a pattern's
// elements are"): the Suppressed dots at the copies (mitcad#3050), and the
// place the Direction arrows and the Total Angle ring start from, the
// original's (mitcad#3144).

#include <optional>
#include <vector>

#include <QJsonObject>

#include <gp_Dir.hxx>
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

// Where a path pattern's copies run along its path (mitcad#3419), from its
// preview's `path_run` (core/model-api/src/reference/solid-features.md "path_pattern",
// "Its run in the preview"): every copy is the original carried as
// the path's point at Start Point moves along the path, so these show where
// that point is, the way the copies go, where the run ends and where the
// path first bends.
struct PathRunPlaces {
  // The path's point at Start Point.
  gp_Pnt start;
  // The way the copies go from there (against the path with Flip).
  std::optional<gp_Dir> direction;
  // The run's end that way (none where there is no copy), and a symmetric
  // run's other end.
  std::optional<gp_Pnt> end;
  std::optional<gp_Pnt> back;
  // Where the path first turns from the run's direction (none where it
  // goes on straight).
  std::optional<gp_Pnt> bend;
};

// The run of a preview's `path_run`; none where the preview has none.
std::optional<PathRunPlaces> pathRunOf(const QJsonObject& preview);

} // namespace mitcad::cmd
