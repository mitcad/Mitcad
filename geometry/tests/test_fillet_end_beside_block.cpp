// SPDX-License-Identifier: MIT
// A block's top edge rounded up to where a block joined beside it begins
// (GitHub mitcad/Mitcad#722, mitcad#2545).
//
// The right block x 0..20, y 0..20, z 0..10; the left block x -20..0
// beside it, its front at y = front and its top at z = top. The right
// block's front top edge (y 0, z 10, x 0..20) is rounded with r. Wherever
// the left block lies, the rounding ends in the plane x = 0: the body loses
// 20 r^2 (1 - pi / 4), all of it the right block's, and the left block
// stays whole.
//
// The reported case: the left block's front set back by w (or its top
// lower by w) with w < r. The right block's end face at the edge's end is
// then w wide, narrower than the rounding's section, and the face the
// rounding runs along (the top, or the front) goes on past the end into the
// left block. The geometry kernel carried the rounding on into the left
// block's corner (along its whole edge for some sizes, a part of it for
// others), taking up to 25 mm3 more than the rounding does; the left
// block's end in the plane x = 0 beside the rounding's end, a small wedge
// between the rounding's arc, the left block's front (or top) and the right
// block's top (or front), was gone. Now the rounding ends on the end face's
// plane: the wedge is a face facing +x of area
// integral_0^(r - w) (r - sqrt(r^2 - v^2)) dv.
//
// Each placement (flush is one block: no edge of the right block alone),
// for w and r around each other: one valid closed solid without a warning,
// the volume lost exact within 1e-6, the left block wholly within the
// result, the rounding's face named after the edge, the left block's own
// faces keeping their names (mitcad#2585); set back or lower with
// w < r, the wedge's area within 1e-6.

#include <cmath>
#include <cstdio>
#include <exception>
#include <string>
#include <vector>

#include <BRepAdaptor_Curve.hxx>
#include <BRepAdaptor_Surface.hxx>
#include <BRepAlgoAPI_Cut.hxx>
#include <BRepBndLib.hxx>
#include <BRepCheck_Analyzer.hxx>
#include <BRepGProp.hxx>
#include <BRep_Tool.hxx>
#include <Bnd_Box.hxx>
#include <GProp_GProps.hxx>
#include <TopExp_Explorer.hxx>
#include <TopoDS.hxx>
#include <gp_Ax3.hxx>
#include <gp_Pln.hxx>
#include <gp_Pnt2d.hxx>

#include "check.hpp"
#include "mitcad/geometry/boolean.hpp"
#include "mitcad/geometry/dressup.hpp"
#include "mitcad/geometry/extrude.hpp"
#include "mitcad/geometry/profile.hpp"
#include "bundled_test.hpp"

namespace test {
namespace {

using namespace mitcad::geometry;

double volume_of(const TopoDS_Shape& shape) {
  GProp_GProps props;
  BRepGProp::VolumeProperties(shape, props, 1e-9, true);
  return std::abs(props.Mass());
}

double area_of(const TopoDS_Shape& face) {
  GProp_GProps props;
  BRepGProp::SurfaceProperties(face, props);
  return std::abs(props.Mass());
}

bool closed(const TopoDS_Shape& shape) {
  int solids = 0;
  for (TopExp_Explorer solid(shape, TopAbs_SOLID); solid.More(); solid.Next()) {
    ++solids;
    for (TopExp_Explorer shell(solid.Current(), TopAbs_SHELL); shell.More(); shell.Next()) {
      if (!BRep_Tool::IsClosed(shell.Current())) {
        return false;
      }
    }
  }
  return solids == 1;
}

Segment line(const std::string& name, double x0, double y0, double x1, double y1) {
  Segment s;
  s.name = name;
  s.kind = SegmentKind::Line;
  s.start = gp_Pnt2d(x0, y0);
  s.end = gp_Pnt2d(x1, y1);
  return s;
}

// The rectangle x0..x1 by y0..y1 on z = 0 extruded up by `height`.
ShapePtr block(const std::string& feature, double x0, double x1, double y0, double y1, double height) {
  Region region;
  region.name = "r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]}";
  Loop loop;
  loop.segments.push_back(line("c1[c4,c2]", x0, y0, x1, y0));
  loop.segments.push_back(line("c2[c1,c3]", x1, y0, x1, y1));
  loop.segments.push_back(line("c3[c2,c4]", x1, y1, x0, y1));
  loop.segments.push_back(line("c4[c3,c1]", x0, y1, x0, y0));
  region.loops.push_back(loop);
  ExtrudeSpec spec;
  spec.feature = feature;
  spec.frame = Frame();
  spec.direction = gp_Dir(0, 0, 1);
  spec.regions = {std::move(region)};
  spec.start = 0.0;
  spec.end = height;
  return extrude(spec);
}

// The right block's front top edge (y 0, z 10, x 0..20), its name; empty
// where there is none.
std::string front_top_edge(const Shape& body) {
  for (int e = 0; e < body.edge_count(); ++e) {
    const BRepAdaptor_Curve curve(body.edge(e));
    if (curve.GetType() != GeomAbs_Line) {
      continue;
    }
    const gp_Pnt a = curve.Value(curve.FirstParameter());
    const gp_Pnt b = curve.Value(curve.LastParameter());
    const bool along = std::abs(a.Y()) < 1e-7 && std::abs(b.Y()) < 1e-7 && std::abs(a.Z() - 10.0) < 1e-7 &&
                       std::abs(b.Z() - 10.0) < 1e-7;
    const double mid = 0.5 * (a.X() + b.X());
    if (along && mid > 0.0 && mid < 20.0 && std::abs(std::abs(a.X() - b.X()) - 20.0) < 1e-7) {
      return body.edge_name(e);
    }
  }
  return {};
}

// The area of the faces of `shape` in the plane x = 0 facing +x.
double facing_plus_x_at_zero(const TopoDS_Shape& shape) {
  double area = 0.0;
  for (TopExp_Explorer ex(shape, TopAbs_FACE); ex.More(); ex.Next()) {
    const TopoDS_Face& face = TopoDS::Face(ex.Current());
    const BRepAdaptor_Surface surface(face);
    if (surface.GetType() != GeomAbs_Plane) {
      continue;
    }
    gp_Dir normal = surface.Plane().Axis().Direction();
    if (face.Orientation() == TopAbs_REVERSED) {
      normal.Reverse();
    }
    Bnd_Box box;
    BRepBndLib::AddOptimal(face, box, false, false);
    double x0 = 0, y0 = 0, z0 = 0, x1 = 0, y1 = 0, z1 = 0;
    box.Get(x0, y0, z0, x1, y1, z1);
    if (normal.X() > 1.0 - 1e-9 && std::abs(x0) < 1e-6 && std::abs(x1) < 1e-6) {
      area += area_of(face);
    }
  }
  return area;
}

bool holds_face(const Shape& shape, const std::string& name) {
  for (int f = 0; f < shape.face_count(); ++f) {
    for (const std::string& held : shape.face_names(f)) {
      if (held == name || held.compare(0, name.size() + 1, name + "#") == 0) {
        return true;
      }
    }
  }
  return false;
}

// A planar face's plane facing out of the solid.
gp_Pln outward_plane(const TopoDS_Face& face) {
  gp_Pln plane = BRepAdaptor_Surface(face).Plane();
  if (face.Orientation() == TopAbs_REVERSED) {
    gp_Ax3 frame = plane.Position();
    frame.ZReverse();
    plane.SetPosition(frame);
  }
  return plane;
}

// The left block's own faces (each of their names the left block's, "F2:")
// that the result has one face for (on the same plane, facing the same way,
// overlapping it): that face holds each of their names as it is
// (mitcad#2585: the rebuild that ends the rounding on the end plane takes
// the material past the plane off and puts it back, and the faces those
// steps parted and joined again came out with piece indexes, "F2:...#0" and
// "#1" for one face left whole, where the kernel's build keeps the name; the
// items after the rounding, which name its faces, found another piece or
// none). Returns the number of faces compared.
int check_left_names(const char* name, double w, double r, const Shape& body, const Shape& result) {
  int compared = 0;
  for (int f = 0; f < body.face_count(); ++f) {
    const NameList& names = body.face_names(f);
    if (names.empty() || BRepAdaptor_Surface(body.face(f)).GetType() != GeomAbs_Plane) {
      continue;
    }
    bool left_only = true;
    for (const std::string& held : names) {
      left_only = left_only && held.rfind("F2:", 0) == 0;
    }
    if (!left_only) {
      continue;
    }
    const gp_Pln plane = outward_plane(body.face(f));
    Bnd_Box box;
    BRepBndLib::Add(body.face(f), box);
    box.Enlarge(1e-6);
    std::vector<int> on_it;
    for (int g = 0; g < result.face_count(); ++g) {
      if (BRepAdaptor_Surface(result.face(g)).GetType() != GeomAbs_Plane) {
        continue;
      }
      const gp_Pln other = outward_plane(result.face(g));
      if (other.Axis().Direction().Dot(plane.Axis().Direction()) < 1.0 - 1e-9 ||
          plane.Distance(other.Location()) > 1e-6) {
        continue;
      }
      Bnd_Box other_box;
      BRepBndLib::Add(result.face(g), other_box);
      if (!other_box.IsOut(box)) {
        on_it.push_back(g);
      }
    }
    if (on_it.size() != 1) {
      continue;
    }
    ++compared;
    const NameList& kept = result.face_names(on_it.front());
    for (const std::string& held : names) {
      bool found = false;
      for (const std::string& k : kept) {
        found = found || k == held;
      }
      if (!found) {
        std::string list;
        for (const std::string& k : kept) {
          list += " " + k;
        }
        std::fprintf(stderr, "%s w %.2f r %.2f: the face %s is named%s after the rounding\n", name, w, r,
                     held.c_str(), list.c_str());
      }
      CHECK(found);
    }
  }
  return compared;
}

// The wedge left bare beside the rounding's end: integral_0^a (r - sqrt(r^2
// - v^2)) dv with a = r - w.
double wedge_area(double w, double r) {
  const double a = r - w;
  return r * a - (0.5 * a * std::sqrt(r * r - a * a) + 0.5 * r * r * std::asin(a / r));
}

// The left block's front at `front`, its top at `top`; `wedge` the area
// the faces facing +x in x = 0 must have, negative for no check.
void round_beside(const char* name, double w, double r, double front, double top, double wedge) {
  const ShapePtr right = block("F1", 0.0, 20.0, 0.0, 20.0, 10.0);
  const ShapePtr left = block("F2", -20.0, 0.0, front, 20.0, top);
  const BooleanResult joined = boolean(BooleanOp::Join, {right.get()}, *left);
  CHECK(joined.pieces.size() == 1);
  if (joined.pieces.size() != 1) {
    return;
  }
  const ShapePtr body = joined.pieces.front().shape;
  const std::string edge = front_top_edge(*body);
  CHECK(!edge.empty());
  if (edge.empty()) {
    std::fprintf(stderr, "%s w %.2f r %.2f: no edge of the right block's front top\n", name, w, r);
    return;
  }
  FilletSet set;
  set.edges = {edge};
  set.radius = r;
  ShapePtr result;
  try {
    result = fillet("F3", *body, {set});
  } catch (const std::exception& error) {
    std::fprintf(stderr, "%s w %.2f r %.2f: the fillet failed: %s\n", name, w, r, error.what());
    CHECK(false);
    return;
  }
  CHECK(result != nullptr);
  if (!result) {
    return;
  }
  const TopoDS_Shape& shape = result->occt();
  CHECK(closed(shape));
  CHECK(BRepCheck_Analyzer(shape).IsValid());
  for (const std::string& note : result->notes()) {
    std::fprintf(stderr, "%s w %.2f r %.2f: note: %s\n", name, w, r, note.c_str());
  }
  CHECK(result->notes().empty());
  const double lost = volume_of(body->occt()) - volume_of(shape);
  const double exact = 20.0 * r * r * (1.0 - kPi / 4.0);
  std::printf("%s w %.2f r %.2f: lost %.9f, exact %.9f\n", name, w, r, lost, exact);
  CHECK_NEAR_TOL(lost, exact, 1e-6);
  // (The left block wholly kept.)
  BRepAlgoAPI_Cut taken(left->occt(), shape);
  CHECK(taken.IsDone());
  if (taken.IsDone()) {
    const double gone = volume_of(taken.Shape());
    if (gone > 1e-6) {
      std::fprintf(stderr, "%s w %.2f r %.2f: %.9f of the left block taken\n", name, w, r, gone);
    }
    CHECK(gone <= 1e-6);
  }
  CHECK(holds_face(*result, "F3:fillet(" + edge + ")"));
  // (The left block's faces keep their names; at least its far end is its
  // own.)
  CHECK(check_left_names(name, w, r, *body, *result) >= 1);
  if (wedge >= 0.0) {
    const double bare = facing_plus_x_at_zero(shape);
    std::printf("%s w %.2f r %.2f: the wedge %.9f, exact %.9f\n", name, w, r, bare, wedge);
    CHECK_NEAR_TOL(bare, wedge, 1e-6);
  }
}

void round_all(double w, double r) {
  const double wedge = w < r ? wedge_area(w, r) : -1.0;
  round_beside("set back", w, r, w, 10.0, wedge);
  round_beside("lower", w, r, 0.0, 10.0 - w, wedge);
  round_beside("forward", w, r, -w, 10.0, -1.0);
  round_beside("higher", w, r, 0.0, 10.0 + w, -1.0);
  round_beside("higher and forward", w, r, -w, 10.0 + w, -1.0);
  round_beside("higher and set back", w, r, w, 10.0 + w, -1.0);
  round_beside("lower and forward", w, r, -w, 10.0 - w, -1.0);
  round_beside("lower and set back", w, r, w, 10.0 - w, -1.0);
}

void test_rounding_past_a_thin_end() { round_all(0.05, 0.5); }

void test_rounding_twice_as_wide_as_the_end() { round_all(1.0, 2.0); }

void test_rounding_three_times_as_wide_as_the_end() { round_all(1.0, 3.0); }

void test_rounding_a_little_wider_than_the_end() { round_all(3.0, 4.0); }

void test_rounding_narrower_than_the_end() { round_all(3.0, 2.0); }

} // namespace
} // namespace test

MITCAD_BUNDLED_TEST(fillet_end_beside_block) {
  test::guarded("test_rounding_past_a_thin_end", test::test_rounding_past_a_thin_end);
  test::guarded("test_rounding_twice_as_wide_as_the_end", test::test_rounding_twice_as_wide_as_the_end);
  test::guarded("test_rounding_three_times_as_wide_as_the_end",
                test::test_rounding_three_times_as_wide_as_the_end);
  test::guarded("test_rounding_a_little_wider_than_the_end", test::test_rounding_a_little_wider_than_the_end);
  test::guarded("test_rounding_narrower_than_the_end", test::test_rounding_narrower_than_the_end);
  if (test::failures == 0) {
    std::puts("test_fillet_end_beside_block: all checks passed");
  }
  return test::failures == 0 ? 0 : 1;
}
