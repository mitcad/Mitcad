// SPDX-License-Identifier: MIT
#include "left_beyond.hpp"

#include <BRepAdaptor_Curve.hxx>
#include <BRepAdaptor_Surface.hxx>
#include <BRepBndLib.hxx>
#include <BRepTools.hxx>
#include <BRepTopAdaptor_FClass2d.hxx>
#include <BRep_Tool.hxx>
#include <Bnd_Box.hxx>
#include <GeomAbs_SurfaceType.hxx>
#include <OSD_Exception.hxx>
#include <OSD_Signal.hxx>
#include <Precision.hxx>
#include <Standard_Failure.hxx>
#include <Standard_OutOfMemory.hxx>
#include <TopAbs_State.hxx>
#include <TopExp_Explorer.hxx>
#include <TopLoc_Location.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Edge.hxx>
#include <TopoDS_Face.hxx>
#include <gp_Dir.hxx>
#include <gp_Pnt.hxx>
#include <gp_Pnt2d.hxx>
#include <gp_Vec.hxx>

#include "convert.hpp"
#include "mitcad/analysis/common.hpp"

namespace mitcad::analysis::detail {

namespace {

// The pieces an edge is looked at the ends of, and a curved face's
// parameters each way at the middles of.
constexpr int kEdgePieces = 8;
constexpr int kGrid = 16;

// The side of the plane its normal points to, past the margin.
struct Beyond {
  gp_Pnt origin;
  gp_Dir normal;
  double margin = 0.0;

  bool holds(const gp_Pnt& point) const { return gp_Vec(origin, point).Dot(gp_Vec(normal)) > margin; }

  // Whether a corner of the box is there.
  bool reached_by(const Bnd_Box& box) const {
    if (box.IsVoid()) {
      return false;
    }
    double x0 = 0.0;
    double y0 = 0.0;
    double z0 = 0.0;
    double x1 = 0.0;
    double y1 = 0.0;
    double z1 = 0.0;
    box.Get(x0, y0, z0, x1, y1, z1);
    return holds(gp_Pnt(normal.X() > 0.0 ? x1 : x0, normal.Y() > 0.0 ? y1 : y0, normal.Z() > 0.0 ? z1 : z0));
  }
};

// Whether a point of the face lies beyond.
bool face_beyond(const TopoDS_Face& face, const Beyond& beyond) {
  TopLoc_Location location;
  if (BRep_Tool::Surface(face, location).IsNull()) {
    return false; // a mesh face
  }
  // Most faces of a clip lie behind the plane: told from OCCT's quick box.
  Bnd_Box box;
  BRepBndLib::Add(face, box, false);
  if (!beyond.reached_by(box)) {
    return false;
  }
  for (TopExp_Explorer it(face, TopAbs_EDGE); it.More(); it.Next()) {
    const TopoDS_Edge& edge = TopoDS::Edge(it.Current());
    if (BRep_Tool::Degenerated(edge)) {
      continue;
    }
    const BRepAdaptor_Curve curve(edge, face);
    const double first = curve.FirstParameter();
    const double last = curve.LastParameter();
    if (Precision::IsInfinite(first) || Precision::IsInfinite(last)) {
      continue;
    }
    for (int i = 0; i <= kEdgePieces; ++i) {
      if (beyond.holds(curve.Value(first + (last - first) * i / kEdgePieces))) {
        return true;
      }
    }
  }
  const BRepAdaptor_Surface surface(face, false);
  if (surface.GetType() == GeomAbs_Plane) {
    return false; // a flat face reaches farthest on its edges
  }
  double u0 = 0.0;
  double u1 = 0.0;
  double v0 = 0.0;
  double v1 = 0.0;
  BRepTools::UVBounds(face, u0, u1, v0, v1);
  if (Precision::IsInfinite(u0) || Precision::IsInfinite(u1) || Precision::IsInfinite(v0) ||
      Precision::IsInfinite(v1)) {
    return false;
  }
  const BRepTopAdaptor_FClass2d inside(face, Precision::PConfusion());
  for (int i = 0; i < kGrid; ++i) {
    const double u = u0 + (u1 - u0) * (i + 0.5) / kGrid;
    for (int j = 0; j < kGrid; ++j) {
      const double v = v0 + (v1 - v0) * (j + 0.5) / kGrid;
      if (beyond.holds(surface.Value(u, v)) && inside.Perform(gp_Pnt2d(u, v)) == TopAbs_IN) {
        return true;
      }
    }
  }
  return false;
}

} // namespace

bool left_beyond(const TopoDS_Shape& shape, const Plane& plane, double margin) {
  if (shape.IsNull()) {
    return false;
  }
  const Beyond beyond{pnt(plane.origin), gp_Dir(plane.normal.x, plane.normal.y, plane.normal.z), margin};
  for (TopExp_Explorer it(shape, TopAbs_FACE); it.More(); it.Next()) {
    try {
      if (face_beyond(TopoDS::Face(it.Current()), beyond)) {
        return true;
      }
    } catch (const OSD_Exception&) {
      throw; // a crash inside OCCT is the caller's to report (mitcad#392)
    } catch (const OSD_Signal&) {
      throw;
    } catch (const Standard_OutOfMemory&) {
      throw;
    } catch (const Standard_Failure&) {
      // A face OCCT cannot evaluate says nothing.
    }
  }
  return false;
}

} // namespace mitcad::analysis::detail
