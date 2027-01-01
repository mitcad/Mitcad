// SPDX-License-Identifier: MIT
#pragma once

// Where a point lies to a solid, told by lines through it (mitcad#6097).

#include <cstddef>
#include <memory>

#include <TopoDS_Shape.hxx>
#include <gp_Pnt.hxx>

class BRepAdaptor_Surface;
class gp_Vec;

namespace mitcad::analysis {

// The lines through points of one solid. A face's search for its crossings with
// lines is set up when a line first comes to its box, and kept for all points; that
// of a long face which winds many turns in stretches, of which a few are kept.
// OCCT's solid classifier sets up a search over the whole of each free-form
// surface it asks for every point (tens of milliseconds along a worm's thread or
// a weld's bead), so many points are asked here first, and of the classifier
// only those of which no line tells.
class SolidLines {
public:
  // What the lines tell of a point. Near: the solid's boundary is no farther
  // than the depth asked. Nothing: every line grazes a face, meets an edge or
  // misses a crossing.
  enum class Told { Nothing, Inside, Outside, Near };

  explicit SolidLines(const TopoDS_Shape& solid);
  SolidLines(SolidLines&& other) noexcept;
  SolidLines& operator=(SolidLines&& other) noexcept;
  ~SolidLines();

  // By the first line that tells, each the whole line through the solid, both
  // ways from the point: its crossings must enter and leave the solid in turn,
  // the first entering and the last leaving, so that one missed or found twice
  // shows. Inside and Outside say nothing of how near the boundary is beside
  // the line. A solid turned inside out is told of no point.
  Told told(const gp_Pnt& point, double depth);

  // How many searches are kept now, each with a mesh of its own (some tenths of a
  // megabyte): one of a face, and at most so many of all faces searched in stretches.
  static constexpr std::size_t kHeldSearches = 32;
  std::size_t held_searches() const;

private:
  class Lines;
  std::unique_ptr<Lines> m_lines;
};

namespace detail {

// The surface's unit normal at (u, v); none at a singular point.
bool unit_normal(const BRepAdaptor_Surface& surface, double u, double v, gp_Vec& normal);

} // namespace detail

} // namespace mitcad::analysis
