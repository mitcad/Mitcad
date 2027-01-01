// SPDX-License-Identifier: MIT
// The names of a section's clipped body (mitcad#6991): each edge and vertex
// a section leaves is named as the whole body's edge or vertex it is a
// piece of, so that a pick on the clip is one of the body's.
//
// The body of tools/ui-scripts/section-selected-face.json without its
// fillet and its tapped hole: a disc 300 mm across and 40 thick with a round groove (a torus)
// in its top. The groove meets the top in two circles, radius 48.363 and
// 141.637, between faces of the same names, so the body's edges there are
// numbered; every circle's own vertex is at +X.
//   1. y > -20 kept, where the circles' vertices are: each circle is left as
//      two arcs, both named as the one circle. Named after the clip's own
//      faces they were numbered 0 to 3.
//   2. y < -60 kept: the inner circle is gone and the outer one a single
//      arc, which keeps its number. It had lost it, and the name then stood
//      for both circles.
// In both every edge and vertex left has a name that finds, on the whole
// body, one edge or vertex, the one it lies on; those the cut made have
// none. The same of a section round's own copy of the body.

#include <cmath>
#include <cstdio>
#include <memory>
#include <set>
#include <string>
#include <vector>

#include <BRepAdaptor_Curve.hxx>
#include <BRepAdaptor_Surface.hxx>
#include <BRepAlgoAPI_Cut.hxx>
#include <BRepBuilderAPI_MakeVertex.hxx>
#include <BRepExtrema_DistShapeShape.hxx>
#include <BRepPrimAPI_MakeCylinder.hxx>
#include <BRepPrimAPI_MakeTorus.hxx>
#include <BRep_Tool.hxx>
#include <GeomAbs_SurfaceType.hxx>
#include <TopAbs_ShapeEnum.hxx>
#include <TopExp_Explorer.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Edge.hxx>
#include <TopoDS_Face.hxx>
#include <TopoDS_Shape.hxx>
#include <TopoDS_Vertex.hxx>
#include <gp_Ax2.hxx>
#include <gp_Dir.hxx>
#include <gp_Pln.hxx>
#include <gp_Pnt.hxx>

#include "bridge/analysis.hpp"
#include "bundled_test.hpp"
#include "mitcad/geometry/geometry.hpp"
#include "mitcad_bridge/kernel/analysis.h"
#include "rust/cxx.h"

namespace {

using mitcad::bridge::AnalysisPlane;
using mitcad::geometry::Shape;

constexpr double kNear = 1e-6;
// On the cut's plane: its curves through the groove are approximated.
constexpr double kOnPlane = 1e-3;
constexpr double kTop = 40.0;
const double kGrooveOuter = 95.0 + std::sqrt(80.0 * 80.0 - 65.0 * 65.0);

int failures = 0;

void check(bool condition, const char* expression, const std::string& what, int line) {
  if (!condition) {
    std::fprintf(stderr, "test_section_piece_names.cpp:%d: %s: check failed: %s\n", line, what.c_str(), expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, what, __LINE__)

// The grooved disc, its faces named as the design's: both pieces of the top
// have the one name.
Shape grooved_disc() {
  const TopoDS_Shape disc =
      BRepPrimAPI_MakeCylinder(gp_Ax2(gp_Pnt(0, 0, 0), gp_Dir(0, 0, 1), gp_Dir(1, 0, 0)), 150.0, kTop).Shape();
  const TopoDS_Shape ring =
      BRepPrimAPI_MakeTorus(gp_Ax2(gp_Pnt(0, 0, 105), gp_Dir(0, 0, 1), gp_Dir(1, 0, 0)), 95.0, 80.0).Shape();
  const TopoDS_Shape body = BRepAlgoAPI_Cut(disc, ring).Shape();
  std::vector<Shape::NamedFace> faces;
  for (TopExp_Explorer it(body, TopAbs_FACE); it.More(); it.Next()) {
    const BRepAdaptor_Surface surface(TopoDS::Face(it.Current()));
    std::string name = "F2:side(c1)";
    if (surface.GetType() == GeomAbs_Torus) {
      name = "F4:side(c1)";
    } else if (surface.GetType() == GeomAbs_Plane) {
      name = surface.Plane().Location().Z() > 0.5 * kTop ? "F2:end(r{c1})" : "F2:start(r{c1})";
    }
    faces.push_back({it.Current(), {name}});
  }
  return Shape(body, faces);
}

gp_Pnt middle_of(const TopoDS_Edge& edge) {
  const BRepAdaptor_Curve curve(edge);
  return curve.Value(0.5 * (curve.FirstParameter() + curve.LastParameter()));
}

bool on_groove_outer(const gp_Pnt& point) {
  return std::abs(std::hypot(point.X(), point.Y()) - kGrooveOuter) < 1e-3 && std::abs(point.Z() - kTop) < 1e-3;
}

// What the clip at y = `at` left of `whole`, name by name; `arcs`: how many
// pieces of the groove's outer circle it has.
void check_names(const Shape& whole, const Shape& clip, double at, int arcs, const std::string& what) {
  std::set<std::string> groove;
  int pieces = 0;
  int cut_edges = 0;
  for (int i = 0; i < clip.edge_count(); ++i) {
    const TopoDS_Edge& edge = clip.edge(i);
    if (BRep_Tool::Degenerated(edge)) {
      continue;
    }
    const gp_Pnt middle = middle_of(edge);
    const std::string& name = clip.edge_name(i);
    if (std::abs(middle.Y() - at) < kOnPlane) {
      CHECK(name.empty()); // the cap's
      ++cut_edges;
      continue;
    }
    CHECK(!name.empty());
    const std::vector<int> found = whole.find_edges(name);
    CHECK(found.size() == 1);
    if (found.size() == 1) {
      const BRepExtrema_DistShapeShape distance(BRepBuilderAPI_MakeVertex(middle).Vertex(), whole.edge(found.front()));
      CHECK(distance.IsDone() && distance.Value() < kNear);
    }
    if (on_groove_outer(middle)) {
      ++pieces;
      groove.insert(name);
    }
  }
  CHECK(cut_edges > 0);
  CHECK(pieces == arcs);
  CHECK(groove.size() == 1);
  for (int i = 0; i < clip.vertex_count(); ++i) {
    const gp_Pnt point = BRep_Tool::Pnt(clip.vertex(i));
    const std::string& name = clip.vertex_name(i);
    if (std::abs(point.Y() - at) < kOnPlane) {
      CHECK(name.empty());
      continue;
    }
    CHECK(!name.empty());
    const std::vector<int> found = whole.find_vertices(name);
    CHECK(found.size() == 1);
    CHECK(found.size() == 1 && BRep_Tool::Pnt(whole.vertex(found.front())).Distance(point) < kNear);
  }
}

} // namespace

MITCAD_BUNDLED_TEST(section_piece_names) {
  const Shape whole = grooved_disc();
  std::string what = "the whole body";
  int circles = 0;
  for (int i = 0; i < whole.edge_count(); ++i) {
    if (!BRep_Tool::Degenerated(whole.edge(i)) && on_groove_outer(middle_of(whole.edge(i)))) {
      ++circles;
      // Numbered: the inner circle lies between faces of the same names.
      CHECK(whole.edge_name(i).find('#') != std::string::npos);
    }
  }
  CHECK(circles == 1);

  // As a section round clips it: a copy kept for the sections.
  const std::shared_ptr<Shape> copy = mitcad::geometry::independent_copy(whole);
  copy->set_section_source();
  struct Case {
    const char* what;
    double at;     // the plane's y
    double normal; // its normal along Y, towards what goes
    int arcs;
  };
  const Case cases[] = {{"the half with the circles' own vertices", -20.0, -1.0, 2},
                        {"the part past the inner circle", -60.0, 1.0, 1}};
  for (const Case& one : cases) {
    AnalysisPlane plane{};
    plane.origin = {0.0, one.at, 0.0};
    plane.normal = {0.0, one.normal, 0.0};
    for (const Shape* body : {&whole, static_cast<const Shape*>(copy.get())}) {
      what = std::string(one.what) + (body == &whole ? "" : ", in a round");
      const std::shared_ptr<Shape> clip = mitcad::bridge::analysis_clip(*body, plane);
      CHECK(clip != nullptr && clip->face_count() > 0);
      if (clip) {
        check_names(whole, *clip, one.at, one.arcs, what);
      }
    }
  }

  if (failures == 0) {
    std::printf("section_piece_names: all checks passed\n");
  }
  return failures == 0 ? 0 : 1;
}
