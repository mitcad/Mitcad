// SPDX-License-Identifier: MIT
#pragma once

// A thread that stands on a flat step (port patch 7980, mitcad#7980): a bar
// with a groove cut round it down to the step's plane, built with OCCT alone,
// for the port's test and for the test of MitCad's own dressups.

#include <algorithm>
#include <cmath>
#include <cstddef>
#include <utility>
#include <vector>

#include <BRepAdaptor_Curve.hxx>
#include <BRepAlgoAPI_Cut.hxx>
#include <BRepAlgoAPI_Fuse.hxx>
#include <BRepBuilderAPI_MakeEdge.hxx>
#include <BRepBuilderAPI_MakePolygon.hxx>
#include <BRepBuilderAPI_MakeWire.hxx>
#include <BRepLib.hxx>
#include <BRepOffsetAPI_MakePipeShell.hxx>
#include <BRepPrimAPI_MakeBox.hxx>
#include <BRepPrimAPI_MakeCylinder.hxx>
#include <Geom2d_Line.hxx>
#include <Geom_CylindricalSurface.hxx>
#include <NCollection_IndexedMap.hxx>
#include <ShapeUpgrade_UnifySameDomain.hxx>
#include <TopAbs_ShapeEnum.hxx>
#include <TopExp.hxx>
#include <TopTools_ShapeMapHasher.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Edge.hxx>
#include <TopoDS_Shape.hxx>
#include <gp_Ax2.hxx>
#include <gp_Ax3.hxx>
#include <gp_Dir.hxx>
#include <gp_Dir2d.hxx>
#include <gp_Pnt.hxx>
#include <gp_Pnt2d.hxx>

namespace thread_on_a_step {

constexpr double kDegree = 0.017453292519943295;
constexpr double kBar    = 12.0; // the bar's radius, the thread's crest
constexpr double kDeep   = 1.5;  // the groove's depth
constexpr double kPitch  = 6.0;
constexpr double kFloor  = 1.2; // the groove's width at its floor
constexpr double kStep   = 8.0; // the step's height, the bar's top 2.2 turns above it
constexpr double kTop    = kStep + 2.2 * kPitch;

inline TopoDS_Shape bar(double from, double to) {
  return BRepPrimAPI_MakeCylinder(gp_Ax2(gp_Pnt(0.0, 0.0, from), gp_Dir(0.0, 0.0, 1.0)), kBar, to - from).Shape();
}

inline TopoDS_Shape block(double from) {
  return BRepPrimAPI_MakeBox(gp_Pnt(-50.0, -50.0, from), 100.0, 100.0, 100.0).Shape();
}

// A bar with a groove cut round it down to the step, its flanks `flank` degrees
// off the plane square to the axis. Null where the groove is not built.
inline TopoDS_Shape threaded_bar(double flank) {
  const double               inner = kBar - kDeep, outer = kBar + 1.0;
  const double               start = kStep - 1.5 * kPitch;
  const double               low   = 0.5 * kFloor;
  const double               high  = low + (outer - inner) * std::tan(flank * kDegree);
  BRepBuilderAPI_MakePolygon outline;
  outline.Add(gp_Pnt(inner, 0.0, start - low));
  outline.Add(gp_Pnt(outer, 0.0, start - high));
  outline.Add(gp_Pnt(outer, 0.0, start + high));
  outline.Add(gp_Pnt(inner, 0.0, start + low));
  outline.Close();

  const occ::handle<Geom_CylindricalSurface> floor =
    new Geom_CylindricalSurface(gp_Ax3(gp_Pnt(0.0, 0.0, start), gp_Dir(0.0, 0.0, 1.0), gp_Dir(1.0, 0.0, 0.0)), inner);
  const double                  turns = 6.0;
  const occ::handle<Geom2d_Line> line = new Geom2d_Line(gp_Pnt2d(0.0, 0.0), gp_Dir2d(360.0 * kDegree, kPitch));
  TopoDS_Edge helix = BRepBuilderAPI_MakeEdge(line, floor, 0.0, turns * std::hypot(360.0 * kDegree, kPitch)).Edge();
  BRepLib::BuildCurves3d(helix);
  BRepOffsetAPI_MakePipeShell groove(BRepBuilderAPI_MakeWire(helix).Wire());
  groove.SetMode(gp_Dir(0.0, 0.0, 1.0));
  groove.Add(outline.Wire());
  groove.Build();
  if (!groove.IsDone() || !groove.MakeSolid()) {
    return TopoDS_Shape();
  }
  // (The groove's ends lie inside the longer bar, which is cut to length after.)
  const TopoDS_Shape grooved = BRepAlgoAPI_Cut(bar(kStep - 4.0 * kPitch, kTop + 6.0 * kPitch), groove.Shape()).Shape();
  const TopoDS_Shape above   = BRepAlgoAPI_Cut(grooved, block(kStep - 100.0)).Shape();
  const TopoDS_Shape thread  = BRepAlgoAPI_Cut(above, block(kTop)).Shape();
  ShapeUpgrade_UnifySameDomain joined(BRepAlgoAPI_Fuse(bar(0.0, kStep), thread).Shape(), true, true, true);
  joined.Build();
  return joined.Shape();
}

// The first piece of each of the crest's two edges above the step, the lower
// edge first: on the bar's side all along, and rising.
inline std::vector<TopoDS_Edge> crest_edges(const TopoDS_Shape& body) {
  std::vector<std::pair<double, TopoDS_Edge>>                   found;
  NCollection_IndexedMap<TopoDS_Shape, TopTools_ShapeMapHasher> edges;
  TopExp::MapShapes(body, TopAbs_EDGE, edges);
  for (int i = 1; i <= edges.Extent(); ++i) {
    const TopoDS_Edge&      edge = TopoDS::Edge(edges(i));
    const BRepAdaptor_Curve curve(edge);
    const double            f = curve.FirstParameter(), l = curve.LastParameter();
    bool                    on = true;
    for (int k = 0; k <= 8 && on; ++k) {
      const gp_Pnt p = curve.Value(f + (l - f) * k / 8.0);
      on             = std::abs(std::hypot(p.X(), p.Y()) - kBar) < 1e-4;
    }
    const gp_Pnt a = curve.Value(f), b = curve.Value(l);
    if (on && std::abs(a.Z() - b.Z()) > 0.5 && std::hypot(a.X() - b.X(), a.Y() - b.Y()) > 0.1) {
      found.push_back({std::min(a.Z(), b.Z()), edge});
    }
  }
  std::sort(found.begin(), found.end(), [](const auto& a, const auto& b) { return a.first < b.first; });
  std::vector<TopoDS_Edge> lowest;
  for (std::size_t i = 0; i < found.size() && i < 2; ++i) {
    lowest.push_back(found[i].second);
  }
  return lowest;
}

} // namespace thread_on_a_step
