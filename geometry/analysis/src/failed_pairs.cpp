// SPDX-License-Identifier: MIT
#include "failed_pairs.hpp"

#include <algorithm>
#include <utility>
#include <vector>

#include <BOPAlgo_Alerts.hxx>
#include <BRepAdaptor_Surface.hxx>
#include <BRep_Tool.hxx>
#include <Bnd_Box.hxx>
#include <GeomAbs_SurfaceType.hxx>
#include <Message_Alert.hxx>
#include <Message_Gravity.hxx>
#include <Precision.hxx>
#include <Standard_DomainError.hxx>
#include <Standard_Type.hxx>
#include <TopExp_Explorer.hxx>
#include <TopLoc_Location.hxx>
#include <TopoDS.hxx>
#include <TopoDS_AlertWithShape.hxx>
#include <TopoDS_Face.hxx>
#include <TopoDS_Iterator.hxx>
#include <TopoDS_Shape.hxx>
#include <gp_Ax3.hxx>
#include <gp_Pln.hxx>
#include <gp_Trsf.hxx>

#include "mitcad/analysis/common.hpp"
#include "mitcad/analysis/trimmed_box.hpp"

namespace mitcad::analysis::detail {

namespace {

// The largest tolerance of the face, its edges and its vertices: a boolean
// takes what lies within it as touching.
double largest_tolerance(const TopoDS_Face& face) {
  return std::max({Precision::Confusion(), BRep_Tool::Tolerance(face), BRep_Tool::MaxTolerance(face, TopAbs_EDGE),
                   BRep_Tool::MaxTolerance(face, TopAbs_VERTEX)});
}

// The box of the face's own points, not of its surface beyond its boundary
// (mitcad#6330): OCCT's optimal box, which bounds() takes, is that of the
// surface over the parameters the boundary spans, and a face that ends
// short of the plane read as one that crosses it. A face whose inside cannot
// be searched has OCCT's box, which holds it.
Bounds extent(const TopoDS_Face& face) {
  Bnd_Box box;
  try {
    box = trimmed_face_box(face);
  } catch (const Standard_DomainError&) {
    return bounds(face);
  }
  Bounds result;
  if (!box.IsVoid()) {
    box.Get(result.min.x, result.min.y, result.min.z, result.max.x, result.max.y, result.max.z);
    result.empty = false;
  }
  return result;
}

// Whether `other` lies on one side of the plane of `flat`, reaching it at
// most, or beside `flat` in that plane; false when `flat` has no plane.
bool passes(const TopoDS_Face& flat, const TopoDS_Face& other) {
  const BRepAdaptor_Surface surface(flat, false);
  if (surface.GetType() != GeomAbs_Plane) {
    return false;
  }
  // Both in the plane's axes, a location only: right-handed ones, also of
  // a mirrored plane, which a location cannot take.
  const gp_Pln plane = surface.Plane();
  gp_Trsf into;
  into.SetTransformation(gp_Ax3(plane.Location(), plane.Axis().Direction(), plane.XAxis().Direction()));
  const TopLoc_Location there(into);
  // As the boolean takes the tolerance of a pair of faces: both together.
  const double margin = largest_tolerance(flat) + largest_tolerance(other);
  try {
    const Bounds box = extent(TopoDS::Face(other.Moved(there)));
    if (box.empty) {
      return false;
    }
    if (box.min.z >= -margin || box.max.z <= margin) {
      return true;
    }
    if (!TopExp_Explorer(flat, TopAbs_EDGE).More()) {
      return false; // the whole plane
    }
    const Bounds own = extent(TopoDS::Face(flat.Moved(there)));
    return !own.empty && (box.min.x >= own.max.x - margin || box.max.x <= own.min.x + margin ||
                          box.min.y >= own.max.y - margin || box.max.y <= own.min.y + margin);
  } catch (const Standard_DomainError&) {
    // A face that cannot be boxed (extent): nothing says that it passes.
    return false;
  }
}

} // namespace

std::vector<std::pair<TopoDS_Face, TopoDS_Face>> failed_face_pairs(const occ::handle<Message_Report>& report) {
  std::vector<std::pair<TopoDS_Face, TopoDS_Face>> pairs;
  if (report.IsNull()) {
    return pairs;
  }
  for (const occ::handle<Message_Alert>& alert : report->GetAlerts(Message_Warning)) {
    if (!alert->IsKind(STANDARD_TYPE(BOPAlgo_AlertIntersectionOfPairOfShapesFailed))) {
      continue;
    }
    const occ::handle<TopoDS_AlertWithShape> with = occ::down_cast<TopoDS_AlertWithShape>(alert);
    if (with.IsNull() || with->GetShape().IsNull()) {
      continue;
    }
    // The alert's shape is a compound of the two that failed.
    std::vector<TopoDS_Face> faces;
    for (TopoDS_Iterator it(with->GetShape()); it.More(); it.Next()) {
      if (it.Value().ShapeType() == TopAbs_FACE) {
        faces.push_back(TopoDS::Face(it.Value()));
      }
    }
    if (faces.size() == 2) {
      pairs.emplace_back(faces[0], faces[1]);
    }
  }
  return pairs;
}

bool crossing_lost(const occ::handle<Message_Report>& report) {
  const std::vector<std::pair<TopoDS_Face, TopoDS_Face>> pairs = failed_face_pairs(report);
  return std::any_of(pairs.begin(), pairs.end(), [](const std::pair<TopoDS_Face, TopoDS_Face>& pair) {
    return !passes(pair.first, pair.second) && !passes(pair.second, pair.first);
  });
}

} // namespace mitcad::analysis::detail
