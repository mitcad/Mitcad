// SPDX-License-Identifier: MIT
// A probe of a rounding that ends where its block meets another block
// (GitHub mitcad/Mitcad#722, mitcad#2545), for the diagnosis: no ctest, run
// by hand (`test_geometry_fillet_a_e probe_fillet_end_wall_wedge`). Prints,
// never fails.
//
// The right block x 0..20, y 0..20, z 0..10; the left block x -20..0 beside
// it, its front at y = front and its top at z = top, joined to it. The right
// block's front top edge (y 0, z 10, x 0..20) is rounded with r: wherever
// the left block lies, the rounding ends in the plane x = 0, so the body
// loses 20 r^2 (1 - pi / 4). Fronts and tops: flush, the left block's front
// forward or back by w, its top higher or lower by w, and both, for w and r
// around each other.
//
// For each: MitCad's fillet (its error, or validity, closed, solids, faces,
// the volume lost against the exact one, notes and infos), the faces in the
// plane x = 0 (which way they face, their area and extent), faces smaller
// than 1e-3 r^2 anywhere, and OCCT's own fillet of the edge on a copy.
//
// test_geometry_fillet_a_e probe_fillet_end_wall_wedge [w r]...

#include <cmath>
#include <cstdio>
#include <cstdlib>
#include <exception>
#include <string>
#include <vector>

#include <BRepAdaptor_Curve.hxx>
#include <BRepAdaptor_Surface.hxx>
#include <BRepBndLib.hxx>
#include <BRepBuilderAPI_Copy.hxx>
#include <BRepCheck_Analyzer.hxx>
#include <BRepFilletAPI_MakeFillet.hxx>
#include <BRepGProp.hxx>
#include <BRep_Tool.hxx>
#include <Bnd_Box.hxx>
#include <GProp_GProps.hxx>
#include <Standard_ErrorHandler.hxx>
#include <Standard_Failure.hxx>
#include <TopExp_Explorer.hxx>
#include <TopoDS.hxx>
#include <gp_Pln.hxx>
#include <gp_Pnt2d.hxx>

#include "mitcad/geometry/boolean.hpp"
#include "mitcad/geometry/dressup.hpp"
#include "mitcad/geometry/extrude.hpp"
#include "mitcad/geometry/profile.hpp"
#include "bundled_test.hpp"

namespace {

using namespace mitcad::geometry;

constexpr double kPi = 3.14159265358979323846;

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

int solids_of(const TopoDS_Shape& shape) {
  int n = 0;
  for (TopExp_Explorer ex(shape, TopAbs_SOLID); ex.More(); ex.Next()) {
    ++n;
  }
  return n;
}

int faces_of(const TopoDS_Shape& shape) {
  int n = 0;
  for (TopExp_Explorer ex(shape, TopAbs_FACE); ex.More(); ex.Next()) {
    ++n;
  }
  return n;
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

// The right block's front top edge (y 0, z 10, x 0..20), by index; -1
// where there is none.
int front_top_edge(const Shape& body) {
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
    if (along && mid > 0.0 && mid < 20.0) {
      return e;
    }
  }
  return -1;
}

// The faces of `shape` in the plane x = 0 and those smaller than `small`.
void print_faces(const TopoDS_Shape& shape, const char* label, double small) {
  for (TopExp_Explorer ex(shape, TopAbs_FACE); ex.More(); ex.Next()) {
    const TopoDS_Face& face = TopoDS::Face(ex.Current());
    const BRepAdaptor_Surface surface(face);
    Bnd_Box box;
    BRepBndLib::AddOptimal(face, box, false, false);
    double x0 = 0, y0 = 0, z0 = 0, x1 = 0, y1 = 0, z1 = 0;
    box.Get(x0, y0, z0, x1, y1, z1);
    const double area = area_of(face);
    bool in_plane = false;
    double nx = 0.0;
    if (surface.GetType() == GeomAbs_Plane) {
      const gp_Pln plane = surface.Plane();
      gp_Dir normal = plane.Axis().Direction();
      if (face.Orientation() == TopAbs_REVERSED) {
        normal.Reverse();
      }
      nx = normal.X();
      in_plane = std::abs(std::abs(nx) - 1.0) < 1e-9 && std::abs(x0) < 1e-6 && std::abs(x1) < 1e-6;
    }
    if (in_plane) {
      std::printf("  %s: face in x = 0 facing %s x, area %.6f, y %.4f..%.4f, z %.4f..%.4f\n", label,
                  nx > 0 ? "+" : "-", area, y0, y1, z0, z1);
    } else if (area < small) {
      std::printf("  %s: small face (surface type %d), area %.3g, x %.4f..%.4f, y %.4f..%.4f, z %.4f..%.4f\n", label,
                  static_cast<int>(surface.GetType()), area, x0, x1, y0, y1, z0, z1);
    }
  }
}

void run(double w, double r, const char* name, double front, double top) {
  const ShapePtr right = block("F1", 0.0, 20.0, 0.0, 20.0, 10.0);
  const ShapePtr left = block("F2", -20.0, 0.0, front, 20.0, top);
  ShapePtr body;
  try {
    BooleanResult joined = boolean(BooleanOp::Join, {right.get()}, *left);
    if (joined.pieces.size() != 1) {
      std::printf("%s w %.2f r %.2f: the join gave %zu pieces\n", name, w, r, joined.pieces.size());
      return;
    }
    body = joined.pieces.front().shape;
  } catch (const std::exception& error) {
    std::printf("%s w %.2f r %.2f: the join failed: %s\n", name, w, r, error.what());
    return;
  }
  const int edge = front_top_edge(*body);
  if (edge < 0) {
    std::printf("%s w %.2f r %.2f: no edge of the right block's front top alone\n", name, w, r);
    return;
  }
  const double before = volume_of(body->occt());
  const double exact = 20.0 * r * r * (1.0 - kPi / 4.0);
  std::printf("%s w %.2f r %.2f: edge %s, %d faces\n", name, w, r, body->edge_name(edge).c_str(),
              faces_of(body->occt()));
  print_faces(body->occt(), "input", 1e-3 * r * r);
  try {
    FilletSet set;
    set.edges = {body->edge_name(edge)};
    set.radius = r;
    const ShapePtr result = fillet("F3", *body, {set});
    const TopoDS_Shape& shape = result->occt();
    const double lost = before - volume_of(shape);
    std::printf("  mitcad: valid %d, closed %d, solids %d, faces %d, lost %.9f, exact %.9f, off %.3g\n",
                BRepCheck_Analyzer(shape).IsValid() ? 1 : 0, closed(shape) ? 1 : 0, solids_of(shape),
                faces_of(shape), lost, exact, lost - exact);
    for (const std::string& note : result->notes()) {
      std::printf("  mitcad note: %s\n", note.c_str());
    }
    for (const std::string& info : result->infos()) {
      std::printf("  mitcad info: %s\n", info.c_str());
    }
    print_faces(shape, "mitcad", 1e-3 * r * r);
  } catch (const std::exception& error) {
    std::printf("  mitcad: error: %s\n", error.what());
  }
  try {
    OCC_CATCH_SIGNALS
    const TopoDS_Shape copy = BRepBuilderAPI_Copy(body->occt()).Shape();
    BRepFilletAPI_MakeFillet maker(copy);
    // The copy's edge at the same place.
    for (TopExp_Explorer ex(copy, TopAbs_EDGE); ex.More(); ex.Next()) {
      const BRepAdaptor_Curve curve(TopoDS::Edge(ex.Current()));
      const gp_Pnt a = curve.Value(curve.FirstParameter());
      const gp_Pnt b = curve.Value(curve.LastParameter());
      const BRepAdaptor_Curve picked(body->edge(edge));
      const gp_Pnt pa = picked.Value(picked.FirstParameter());
      const gp_Pnt pb = picked.Value(picked.LastParameter());
      if ((a.Distance(pa) < 1e-9 && b.Distance(pb) < 1e-9) || (a.Distance(pb) < 1e-9 && b.Distance(pa) < 1e-9)) {
        maker.Add(r, TopoDS::Edge(ex.Current()));
        break;
      }
    }
    maker.Build();
    if (!maker.IsDone()) {
      std::printf("  occt: not done\n");
      return;
    }
    const TopoDS_Shape& shape = maker.Shape();
    const double lost = before - volume_of(shape);
    std::printf("  occt: valid %d, closed %d, faces %d, lost %.9f, off %.3g\n",
                BRepCheck_Analyzer(shape).IsValid() ? 1 : 0, closed(shape) ? 1 : 0, faces_of(shape), lost,
                lost - exact);
    print_faces(shape, "occt", 1e-3 * r * r);
  } catch (const Standard_Failure& failure) {
    std::printf("  occt: failure: %s\n", failure.what());
  }
}

void run_all(double w, double r) {
  run(w, r, "flush", 0.0, 10.0);
  run(w, r, "forward", -w, 10.0);
  run(w, r, "back", w, 10.0);
  run(w, r, "higher", 0.0, 10.0 + w);
  run(w, r, "lower", 0.0, 10.0 - w);
  run(w, r, "higher forward", -w, 10.0 + w);
  run(w, r, "higher back", w, 10.0 + w);
  run(w, r, "lower forward", -w, 10.0 - w);
  run(w, r, "lower back", w, 10.0 - w);
}

} // namespace

MITCAD_BUNDLED_TEST_ARGS(probe_fillet_end_wall_wedge) {
  if (argc >= 3) {
    for (int i = 1; i + 1 < argc; i += 2) {
      run_all(std::atof(argv[i]), std::atof(argv[i + 1]));
    }
    return 0;
  }
  for (const double w : {0.05, 1.0, 3.0}) {
    for (const double r : {0.5, 1.0, 2.0, 3.0, 4.0}) {
      run_all(w, r);
    }
  }
  return 0;
}
