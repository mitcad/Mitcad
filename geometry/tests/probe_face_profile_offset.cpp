// SPDX-License-Identifier: MIT
// A probe, not registered as a test (mitcad#3903): a planar body face's
// profile offset step by step, for the faces whose offset made an invalid
// extrusion (a disc's top, a plate's top with a round hole) beside one that
// works (a block's top): where the face and its edges are located, the
// offset's edges (their 3D curves, their 2D curves on the face, how far the
// two lie apart), the face made from them and the prism of it, each with
// what BRepCheck refuses; the same offsets of a face made on its plane
// without a location; and extrude_face itself.
//
//   test_geometry_base probe_face_profile_offset

#include <algorithm>
#include <cmath>
#include <cstddef>
#include <cstdio>
#include <exception>
#include <optional>
#include <sstream>
#include <string>
#include <vector>

#include <BRepAdaptor_Curve.hxx>
#include <BRepAdaptor_Surface.hxx>
#include <BRepBuilderAPI_MakeFace.hxx>
#include <BRepBuilderAPI_Transform.hxx>
#include <BRep_Builder.hxx>
#include <BRepCheck.hxx>
#include <BRepCheck_Analyzer.hxx>
#include <BRepCheck_Result.hxx>
#include <BRepOffsetAPI_MakeOffset.hxx>
#include <BRepPrimAPI_MakePrism.hxx>
#include <BRep_Tool.hxx>
#include <GProp_GProps.hxx>
#include <BRepGProp.hxx>
#include <Geom2d_Curve.hxx>
#include <Geom_Curve.hxx>
#include <Geom_Surface.hxx>
#include <NCollection_IndexedMap.hxx>
#include <Standard_Failure.hxx>
#include <TopExp.hxx>
#include <TopExp_Explorer.hxx>
#include <TopLoc_Location.hxx>
#include <TopTools_ShapeMapHasher.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Compound.hxx>
#include <TopoDS_Edge.hxx>
#include <TopoDS_Face.hxx>
#include <TopoDS_Shape.hxx>
#include <TopoDS_Wire.hxx>
#include <gp_Ax3.hxx>
#include <gp_Pln.hxx>
#include <gp_Trsf.hxx>
#include <gp_Vec.hxx>

#include "../src/sweep.hpp"
#include "bundled_test.hpp"
#include "mitcad/geometry/extrude.hpp"
#include "mitcad/geometry/face_extrude.hpp"
#include "mitcad/geometry/naming.hpp"
#include "mitcad/geometry/profile.hpp"
#include "mitcad/geometry/shape.hpp"

namespace {

using namespace mitcad::geometry;

std::string statuses(const NCollection_List<BRepCheck_Status>& list) {
  std::ostringstream out;
  for (const BRepCheck_Status status : list) {
    if (status != BRepCheck_NoError) {
      BRepCheck::Print(status, out);
    }
  }
  std::string text = out.str();
  std::replace(text.begin(), text.end(), '\n', ' ');
  return text;
}

void check(const TopoDS_Shape& shape, const char* label) {
  const BRepCheck_Analyzer analyzer(shape);
  std::printf("    %s: valid %d\n", label, analyzer.IsValid() ? 1 : 0);
  if (analyzer.IsValid()) {
    return;
  }
  NCollection_IndexedMap<TopoDS_Shape, TopTools_ShapeMapHasher> subs;
  TopExp::MapShapes(shape, subs);
  for (int i = 1; i <= subs.Extent(); ++i) {
    const occ::handle<BRepCheck_Result>& result = analyzer.Result(subs(i));
    if (result.IsNull()) {
      continue;
    }
    for (result->InitContextIterator(); result->MoreShapeInContext(); result->NextShapeInContext()) {
      const std::string text = statuses(result->StatusOnShape());
      if (!text.empty()) {
        std::printf("      sub-shape %d (type %d) in shape of type %d: %s\n", i, static_cast<int>(subs(i).ShapeType()),
                    static_cast<int>(result->ContextualShape().ShapeType()), text.c_str());
      }
    }
  }
}

void describe_edges(const TopoDS_Shape& edges, const TopoDS_Face& face, const char* label) {
  for (TopExp_Explorer e(edges, TopAbs_EDGE); e.More(); e.Next()) {
    const TopoDS_Edge& edge = TopoDS::Edge(e.Current());
    TopLoc_Location location;
    double first = 0.0;
    double last = 0.0;
    const occ::handle<Geom_Curve> curve = BRep_Tool::Curve(edge, location, first, last);
    bool stored = false;
    double f2 = 0.0;
    double l2 = 0.0;
    const occ::handle<Geom2d_Curve> pcurve = BRep_Tool::CurveOnSurface(edge, face, f2, l2, &stored);
    std::printf("    %s edge: orientation %d, closed on face %d, shape location identity %d, curve %s, curve location "
                "identity %d, range %.9g..%.9g, 2D curve %s (stored %d) range %.9g..%.9g, tolerance %.3g\n",
                label, static_cast<int>(edge.Orientation()), BRep_Tool::IsClosed(edge, face) ? 1 : 0,
                edge.Location().IsIdentity() ? 1 : 0, curve.IsNull() ? "none" : curve->DynamicType()->Name(),
                location.IsIdentity() ? 1 : 0, first, last, pcurve.IsNull() ? "none" : pcurve->DynamicType()->Name(),
                stored ? 1 : 0, f2, l2, BRep_Tool::Tolerance(edge));
    if (curve.IsNull() || pcurve.IsNull()) {
      continue;
    }
    const BRepAdaptor_Curve along(edge);
    const BRepAdaptor_Curve on_face(edge, face);
    double worst = 0.0;
    for (int k = 0; k <= 8; ++k) {
      const double t = first + (last - first) * k / 8.0;
      worst = std::max(worst, along.Value(t).Distance(on_face.Value(t)));
    }
    const gp_Pnt mid = along.Value(0.5 * (first + last));
    std::printf("      3D at mid (%.6g, %.6g, %.6g), largest 3D-2D gap %.3g\n", mid.X(), mid.Y(), mid.Z(), worst);
  }
}

void describe_face(const TopoDS_Face& face, const char* label) {
  TopLoc_Location location;
  const occ::handle<Geom_Surface> surface = BRep_Tool::Surface(face, location);
  const gp_Pln plane = BRepAdaptor_Surface(face).Plane();
  std::printf("  %s: orientation %d, shape location identity %d, surface %s, surface location identity %d, plane at "
              "z %.6g\n",
              label, static_cast<int>(face.Orientation()), face.Location().IsIdentity() ? 1 : 0,
              surface->DynamicType()->Name(), location.IsIdentity() ? 1 : 0, plane.Location().Z());
  describe_edges(face, face, "face");
}

// The face's offset made, then a face from its outlines on the source's
// surface (as offset_sweep_face does, before its 2D curves are touched),
// then a prism of 15 along +Z.
void offset_steps(const TopoDS_Face& source, double distance) {
  std::printf("  offset %.3g:\n", distance);
  const TopoDS_Face forward = TopoDS::Face(source.Oriented(TopAbs_FORWARD));
  try {
    BRepOffsetAPI_MakeOffset offset(forward, GeomAbs_Intersection);
    offset.Perform(distance);
    if (!offset.IsDone()) {
      std::printf("    the offset is not done\n");
      return;
    }
    describe_edges(offset.Shape(), forward, "offset");
    std::vector<TopoDS_Wire> wires;
    for (TopExp_Explorer w(offset.Shape(), TopAbs_WIRE); w.More(); w.Next()) {
      wires.push_back(TopoDS::Wire(w.Current()));
    }
    if (wires.empty()) {
      std::printf("    no wires\n");
      return;
    }
    // The largest outline the outer one, as its area tells.
    std::size_t outer = 0;
    double largest = -1.0;
    for (std::size_t i = 0; i < wires.size(); ++i) {
      const BRepBuilderAPI_MakeFace alone(TopoDS::Face(forward.EmptyCopied().Oriented(TopAbs_FORWARD)), wires[i]);
      if (!alone.IsDone()) {
        continue;
      }
      GProp_GProps area;
      BRepGProp::SurfaceProperties(alone.Face(), area);
      if (std::abs(area.Mass()) > largest) {
        largest = std::abs(area.Mass());
        outer = i;
      }
    }
    BRepBuilderAPI_MakeFace maker(TopoDS::Face(forward.EmptyCopied().Oriented(TopAbs_FORWARD)), wires[outer]);
    for (std::size_t i = 0; i < wires.size(); ++i) {
      if (i != outer) {
        maker.Add(TopoDS::Wire(wires[i].Reversed()));
      }
    }
    if (!maker.IsDone()) {
      std::printf("    no face from the outlines\n");
      return;
    }
    TopoDS_Face face = maker.Face();
    GProp_GProps area;
    BRepGProp::SurfaceProperties(face, area);
    std::printf("    face area %.9g\n", area.Mass());
    describe_edges(face, face, "made face");
    check(face, "made face");
    BRepPrimAPI_MakePrism prism(face, gp_Vec(0.0, 0.0, 15.0));
    if (prism.IsDone()) {
      check(prism.Shape(), "prism");
    } else {
      std::printf("    no prism\n");
    }
  } catch (const Standard_Failure& failure) {
    std::printf("    OCCT failure: %s\n", failure.what());
  }
}

// The face moved onto the XY plane (a fix tried first), OCCT's offset of
// it, offset_area's outlines, the outlines moved back, the face made of
// them on the source's surface (before and after its exact 2D curves) with
// what BRepCheck refuses, and offset_sweep_face itself. It showed the
// offset circle off the plane on the moved face too, by the location its
// edge kept: offset_sweep_face now offsets a copy without locations.
void flattened_steps(const TopoDS_Face& face, double distance) {
  std::printf("  flattened offset %.3g:\n", distance);
  const TopoDS_Face source = TopoDS::Face(face.Oriented(TopAbs_FORWARD));
  try {
    const gp_Pln plane = BRepAdaptor_Surface(source, false).Plane();
    const gp_Ax3& axes = plane.Position();
    std::printf("    plane frame direct %d, at (%.6g, %.6g, %.6g), normal (%.6g, %.6g, %.6g), x (%.6g, %.6g, %.6g)\n",
                axes.Direct() ? 1 : 0, axes.Location().X(), axes.Location().Y(), axes.Location().Z(),
                axes.Direction().X(), axes.Direction().Y(), axes.Direction().Z(), axes.XDirection().X(),
                axes.XDirection().Y(), axes.XDirection().Z());
    gp_Trsf to_xy;
    to_xy.SetTransformation(gp_Ax3(plane.Location(), plane.Axis().Direction(), plane.XAxis().Direction()));
    BRepBuilderAPI_Transform flatten(source, to_xy, true);
    const TopoDS_Face flat = TopoDS::Face(flatten.Shape());
    describe_face(flat, "flat face");
    const gp_Ax3 flat_axes = BRepAdaptor_Surface(flat, false).Plane().Position();
    std::printf("    flat frame direct %d, at (%.6g, %.6g, %.6g), y (%.6g, %.6g, %.6g)\n", flat_axes.Direct() ? 1 : 0,
                flat_axes.Location().X(), flat_axes.Location().Y(), flat_axes.Location().Z(),
                flat_axes.YDirection().X(), flat_axes.YDirection().Y(), flat_axes.YDirection().Z());
    {
      BRepOffsetAPI_MakeOffset raw(flat, GeomAbs_Intersection);
      raw.Perform(distance);
      if (raw.IsDone()) {
        describe_edges(raw.Shape(), flat, "raw flat offset");
      } else {
        std::printf("    raw flat offset not done\n");
      }
    }
    std::optional<detail::OffsetArea> found;
    try {
      found.emplace(detail::offset_area(flat, distance, "splits", "face"));
    } catch (const std::exception& error) {
      std::printf("    offset_area: %s\n", error.what());
      return;
    }
    const detail::OffsetArea& area = *found;
    std::printf("    offset_area: %d holes, %d offset edges\n", static_cast<int>(area.holes.size()),
                area.offset_edges.Extent());
    describe_edges(area.outer, flat, "area outer");
    for (const TopoDS_Wire& hole : area.holes) {
      describe_edges(hole, flat, "area hole");
    }
    BRep_Builder builder;
    TopoDS_Compound outlines;
    builder.MakeCompound(outlines);
    builder.Add(outlines, area.outer);
    for (const TopoDS_Wire& hole : area.holes) {
      builder.Add(outlines, hole);
    }
    BRepBuilderAPI_Transform back(outlines, to_xy.Inverted(), true);
    const TopoDS_Wire outer = TopoDS::Wire(back.ModifiedShape(area.outer));
    describe_edges(outer, source, "moved back outer");
    const TopoDS_Face bare = TopoDS::Face(source.EmptyCopied().Oriented(TopAbs_FORWARD));
    BRepBuilderAPI_MakeFace maker(bare, outer);
    for (const TopoDS_Wire& hole : area.holes) {
      const TopoDS_Wire moved = TopoDS::Wire(back.ModifiedShape(hole));
      describe_edges(moved, source, "moved back hole");
      maker.Add(TopoDS::Wire(moved.Reversed()));
    }
    if (!maker.IsDone()) {
      std::printf("    no face from the moved outlines (error %d)\n", static_cast<int>(maker.Error()));
    } else {
      TopoDS_Face made = maker.Face();
      describe_edges(made, made, "moved face");
      check(made, "moved face");
      std::printf("    exact 2D curves set: %d\n", detail::exact_offset_pcurves(made));
      check(made, "moved face, exact 2D curves");
    }
    try {
      const detail::SweepFace swept = detail::offset_sweep_face(detail::SweepFace{face, {}, {}}, distance);
      check(swept.face, "offset_sweep_face");
    } catch (const std::exception& error) {
      std::printf("    offset_sweep_face: %s\n", error.what());
    }
  } catch (const Standard_Failure& failure) {
    std::printf("    OCCT failure: %s\n", failure.what());
  }
}

void extrude_face_steps(const Shape& body, const std::string& top) {
  for (const double offset : {2.0, -2.0, 1.0, -1.0}) {
    FaceExtrudeSpec spec;
    spec.feature = "F3";
    spec.face = top;
    spec.key = top;
    spec.distance1 = 15.0;
    spec.profile_offset = offset;
    try {
      const ShapePtr result = extrude_face(body, spec);
      std::printf("  extrude_face offset %.3g: ok, %d faces\n", offset, result->face_count());
    } catch (const std::exception& error) {
      std::printf("  extrude_face offset %.3g: %s\n", offset, error.what());
    }
  }
}

ShapePtr extruded(const std::string& feature, const Region& region, double end) {
  ExtrudeSpec spec;
  spec.feature = feature;
  spec.regions = {region};
  spec.start = 0.0;
  spec.end = end;
  return extrude(spec);
}

void probe(const char* label, const Region& region, double height) {
  std::printf("== %s\n", label);
  const ShapePtr body = extruded("F2", region, height);
  const std::string top = face_name("F2", "end", region.name);
  const std::vector<int> found = body->find_faces(top);
  if (found.size() != 1) {
    std::printf("  top face not found\n");
    return;
  }
  const TopoDS_Face& face = body->face(found.front());
  describe_face(face, "body's top");
  for (const double distance : {2.0, -2.0}) {
    offset_steps(face, distance);
  }
  for (const double distance : {2.0, -2.0, 1.0, -1.0}) {
    flattened_steps(face, distance);
  }
  // The same outlines on a face made on the top's plane, without a location.
  std::vector<TopoDS_Wire> wires;
  for (TopExp_Explorer w(face, TopAbs_WIRE); w.More(); w.Next()) {
    wires.push_back(TopoDS::Wire(w.Current()));
  }
  BRepBuilderAPI_MakeFace plain(BRepAdaptor_Surface(face).Plane(), wires.front());
  for (std::size_t i = 1; i < wires.size(); ++i) {
    plain.Add(wires[i]);
  }
  if (plain.IsDone()) {
    describe_face(plain.Face(), "plain face on the top's plane");
    for (const double distance : {2.0, -2.0}) {
      offset_steps(plain.Face(), distance);
    }
  }
  extrude_face_steps(*body, top);
}

} // namespace

// The report. It found OCCT's offset of a closed circle edge that carries a
// location placed off the face's plane by that location once more
// (offset_sweep_face now offsets a copy of the face without locations).
void face_profile_offset_report();

MITCAD_BUNDLED_TEST(probe_face_profile_offset) {
  face_profile_offset_report();
  return 0;
}

void face_profile_offset_report() {
  Region block = rectangle_region(0, 0, 40, 30);
  block.name = "block";
  for (std::size_t i = 0; i < block.loops[0].segments.size(); ++i) {
    block.loops[0].segments[i].name = "b" + std::to_string(i);
  }
  probe("block's top (works)", block, 20);

  Region disc = circle_region(0, 0, 10);
  disc.name = "disc";
  disc.loops[0].segments[0].name = "c1";
  probe("disc's top", disc, 10);

  Region plate = rectangle_region(0, 0, 20, 10);
  plate.name = "plate";
  for (std::size_t i = 0; i < plate.loops[0].segments.size(); ++i) {
    plate.loops[0].segments[i].name = "p" + std::to_string(i);
  }
  Region hole = circle_region(10, 5, 2);
  hole.loops[0].segments[0].name = "hole";
  plate.loops.push_back(hole.loops[0]);
  probe("plate's top with a round hole", plate, 5);
  std::fflush(stdout);
}
