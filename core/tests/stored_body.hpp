// SPDX-License-Identifier: MIT
// A stored body of a .f3d file as Rust reads it, as the builder takes it
// (test_brep_import.cpp, test_stored_sections.cpp).
#pragma once

#include "mitcad/geometry/brep_import.hpp"
#include "mitcad_bridge/brep_import.h"

namespace mitcad::stored {

inline mitcad::brep::Body to_body(const mitcad::f3d::BrepBodyData& d) {
  mitcad::brep::Body b;
  b.ints.assign(d.ints.begin(), d.ints.end());
  b.reals.assign(d.reals.begin(), d.reals.end());
  for (const auto& g : d.curves) {
    b.curves.push_back({g.kind, g.int_offset, g.int_count, g.real_offset, g.real_count});
  }
  for (const auto& g : d.surfaces) {
    b.surfaces.push_back({g.kind, g.int_offset, g.int_count, g.real_offset, g.real_count});
  }
  b.vertices.assign(d.vertices.begin(), d.vertices.end());
  for (const auto& e : d.edges) {
    b.edges.push_back({e.curve, e.v0, e.v1, e.t0, e.t1, e.tolerance});
  }
  for (const auto& f : d.faces) {
    b.faces.push_back(
        {f.surface, f.reversed, f.double_sided, f.first_loop, f.loop_count, f.first_point_loop, f.point_loop_count});
  }
  for (const auto& l : d.loops) {
    b.loops.push_back({l.first_coedge, l.coedge_count});
  }
  for (const auto& c : d.coedges) {
    b.coedges.push_back({c.edge, c.forward});
  }
  for (const auto& s : d.shells) {
    b.shells.push_back({s.lump, s.first_face, s.face_count, s.closed});
  }
  b.shell_faces.assign(d.shell_faces.begin(), d.shell_faces.end());
  b.point_loops.assign(d.point_loops.begin(), d.point_loops.end());
  b.lump_count = d.lump_count;
  b.transform.assign(d.transform.begin(), d.transform.end());
  return b;
}

} // namespace mitcad::stored
