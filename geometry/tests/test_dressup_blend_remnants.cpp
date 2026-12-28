// SPDX-License-Identifier: MIT
// Pieces of a face a fillet takes away, left between two of its own blend
// faces, closed by a patch at each place (mitcad#1858).
//
// The patch itself (detail::patch_remnants), on a rounding of a block's
// three edges at one corner with its corner face given as the piece: the
// three roundings are cut back a setback from the corner and the corner
// with their near parts replaced by one patch tangent to what is left
// and to the block's faces: one valid closed solid, the patch named as
// the corner at the block's vertex, the roundings and the block's faces
// keeping their names, the volume within 1 % of the rounding's. And the
// same on a block whose edge along x at the corner is split 3 from it
// (two boxes joined at x = 17): that edge's rounding is one face over
// both pieces of the edge, named after both, and is cut back past the
// short piece's end, on along the long one. (The closure on real pieces:
// cli.dressup_blend_remnants_reported.)

#include <algorithm>
#include <cmath>
#include <cstdio>
#include <initializer_list>
#include <memory>
#include <string>
#include <vector>

#include <BRepAdaptor_Surface.hxx>
#include <BRepAlgoAPI_Fuse.hxx>
#include <BRepCheck_Analyzer.hxx>
#include <BRepGProp.hxx>
#include <BRepPrimAPI_MakeBox.hxx>
#include <BRep_Tool.hxx>
#include <GProp_GProps.hxx>
#include <Geom_Plane.hxx>
#include <TopExp.hxx>
#include <TopExp_Explorer.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Edge.hxx>
#include <TopoDS_Vertex.hxx>
#include <gp_Pnt.hxx>

#include "../src/remnant_patch.hpp"
#include "check.hpp"
#include "mitcad/geometry/dressup.hpp"
#include "bundled_test.hpp"
#include "test_time_scale.hpp"

namespace test {
namespace {

using namespace mitcad::geometry;

// The body with its faces named N1, N2, ... in TopExp order.
ShapePtr named(const TopoDS_Shape& body) {
  std::vector<Shape::NamedFace> faces;
  int i = 0;
  for (TopExp_Explorer f(body, TopAbs_FACE); f.More(); f.Next()) {
    faces.push_back({f.Current(), {"N" + std::to_string(++i)}});
  }
  return std::make_shared<Shape>(body, faces);
}

double volume_of(const TopoDS_Shape& shape) {
  GProp_GProps props;
  BRepGProp::VolumeProperties(shape, props);
  return props.Mass();
}

bool closed_valid_solid(const TopoDS_Shape& shape) {
  int solids = 0;
  for (TopExp_Explorer solid(shape, TopAbs_SOLID); solid.More(); solid.Next()) {
    ++solids;
    for (TopExp_Explorer shell(solid.Current(), TopAbs_SHELL); shell.More(); shell.Next()) {
      if (!BRep_Tool::IsClosed(shell.Current())) {
        return false;
      }
    }
  }
  return solids == 1 && BRepCheck_Analyzer(shape).IsValid();
}

bool starts_with(const std::string& name, const std::string& prefix) {
  return name.compare(0, prefix.size(), prefix) == 0;
}

bool any_starts_with(const NameList& names, const std::string& prefix) {
  return std::any_of(names.begin(), names.end(), [&](const std::string& n) { return starts_with(n, prefix); });
}

// How many faces hold the name.
int faces_holding(const Shape& shape, const std::string& name) {
  int count = 0;
  for (int f = 0; f < shape.face_count(); ++f) {
    const NameList& names = shape.face_names(f);
    count += std::find(names.begin(), names.end(), name) != names.end() ? 1 : 0;
  }
  return count;
}

int faces_starting(const Shape& shape, const std::string& prefix) {
  int count = 0;
  for (int f = 0; f < shape.face_count(); ++f) {
    count += any_starts_with(shape.face_names(f), prefix) ? 1 : 0;
  }
  return count;
}

// --- The patch itself ---------------------------------------------------------

// The block (20 x 20 x 20 from the origin, its faces named) rounded with 4
// along the edges at its corner (20, 20, 20); the corner face given as the
// piece. `rounding_faces` of the result are the roundings'.
void patch_at_the_corner_of(const ShapePtr& block, int rounding_faces) {
  std::vector<std::string> edges;
  for (int e = 0; e < block->edge_count(); ++e) {
    TopoDS_Vertex a;
    TopoDS_Vertex b;
    TopExp::Vertices(block->edge(e), a, b);
    for (const TopoDS_Vertex& v : {a, b}) {
      if (BRep_Tool::Pnt(v).Distance(gp_Pnt(20, 20, 20)) < 1e-9) {
        edges.push_back(block->edge_name(e));
      }
    }
  }
  CHECK(edges.size() == 3u);
  const ShapePtr rounded = fillet("K", *block, edges, 4.0);
  // (The roundings run on along the edges' tangent chains.)
  CHECK(rounded != nullptr);
  if (!rounded) {
    return;
  }
  std::vector<int> pieces;
  std::vector<char> made(static_cast<std::size_t>(rounded->face_count()), 0);
  for (int f = 0; f < rounded->face_count(); ++f) {
    const NameList& names = rounded->face_names(f);
    made[static_cast<std::size_t>(f)] = any_starts_with(names, "K:") ? 1 : 0;
    if (any_starts_with(names, "K:corner(")) {
      pieces.push_back(f);
    }
  }
  CHECK(pieces.size() == 1u);
  if (pieces.size() != 1u) {
    return;
  }
  const ShapePtr patched = detail::patch_remnants(*rounded, *block, pieces, made, "K", "fillet", 4.0);
  CHECK(patched != nullptr);
  if (!patched) {
    return;
  }
  CHECK(closed_valid_solid(patched->occt()));
  CHECK(faces_starting(*patched, "K:corner(") == 1);
  // (The patch named after the block's corner: the input's vertex there.)
  for (int f = 0; f < patched->face_count(); ++f) {
    const NameList& names = patched->face_names(f);
    if (!any_starts_with(names, "K:corner(")) {
      continue;
    }
    const std::string& name = names.front();
    const std::string vertex = name.substr(9, name.size() - 10);
    std::vector<int> found;
    try {
      found = block->find_vertices(vertex);
    } catch (const std::exception&) {
      found.clear();
    }
    CHECK(found.size() == 1u);
    if (found.size() == 1u) {
      CHECK(BRep_Tool::Pnt(TopoDS::Vertex(block->vertex(found.front()))).Distance(gp_Pnt(20, 20, 20)) < 1e-9);
    }
  }
  CHECK(faces_starting(*patched, "K:fillet(") == rounding_faces);
  for (int f = 0; f < block->face_count(); ++f) {
    CHECK(faces_holding(*patched, block->face_names(f).front()) >= 1);
  }
  // The patch replaces the corner's sphere and the roundings' near parts.
  for (int f = 0; f < patched->face_count(); ++f) {
    if (any_starts_with(patched->face_names(f), "K:corner(")) {
      CHECK(BRepAdaptor_Surface(patched->face(f)).GetType() != GeomAbs_Sphere);
    }
  }
  CHECK_NEAR_TOL(volume_of(patched->occt()), volume_of(rounded->occt()), 1e-2);
}

void patch_at_a_corner() {
  patch_at_the_corner_of(named(BRepPrimAPI_MakeBox(gp_Pnt(0, 0, 0), 20, 20, 20).Shape()), 3);
}

// The block as two boxes joined at x = 17: its faces across that plane and
// its edges along x in two pieces each, the one at the corner 3 long. The
// cut back of that edge's rounding, the corner's size and half the reach
// past the corner (over 7), runs past the short piece's end, on along the
// long piece (cut_along).
void patch_at_a_corner_past_an_edge_end() {
  const TopoDS_Shape joined = BRepAlgoAPI_Fuse(BRepPrimAPI_MakeBox(gp_Pnt(0, 0, 0), 17, 20, 20).Shape(),
                                               BRepPrimAPI_MakeBox(gp_Pnt(17, 0, 0), 3, 20, 20).Shape())
                                .Shape();
  int      along_x = 0;
  ShapeMap all_edges;
  TopExp::MapShapes(joined, TopAbs_EDGE, all_edges);
  for (int e = 1; e <= all_edges.Extent(); ++e) {
    TopoDS_Vertex a;
    TopoDS_Vertex b;
    TopExp::Vertices(TopoDS::Edge(all_edges(e)), a, b);
    const gp_Pnt p = BRep_Tool::Pnt(a), q = BRep_Tool::Pnt(b);
    along_x += std::abs(p.Y() - 20) < 1e-9 && std::abs(q.Y() - 20) < 1e-9 && std::abs(p.Z() - 20) < 1e-9 &&
                       std::abs(q.Z() - 20) < 1e-9
                   ? 1
                   : 0;
  }
  CHECK(along_x == 2);
  patch_at_the_corner_of(named(joined), 3);
}

} // namespace
} // namespace test

MITCAD_BUNDLED_TEST(dressup_blend_remnants) {
  test::guarded("patch at a corner", test::patch_at_a_corner);
  test::guarded("patch at a corner past an edge end", test::patch_at_a_corner_past_an_edge_end);
  if (test::failures == 0) {
    std::puts("test_dressup_blend_remnants: all checks passed");
  }
  return test::failures == 0 ? 0 : 1;
}
