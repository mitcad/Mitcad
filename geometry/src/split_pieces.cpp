// SPDX-License-Identifier: MIT
#include "split_pieces.hpp"

#include <algorithm>
#include <optional>

#include <BRepAdaptor_Curve.hxx>
#include <BRepBuilderAPI_Copy.hxx>
#include <BRepTools_History.hxx>
#include <BRep_Builder.hxx>
#include <BRep_Tool.hxx>
#include <NCollection_IndexedDataMap.hxx>
#include <NCollection_List.hxx>
#include <NCollection_Map.hxx>
#include <Precision.hxx>
#include <ShapeUpgrade_UnifySameDomain.hxx>
#include <Standard_ErrorHandler.hxx>
#include <Standard_Failure.hxx>
#include <TopExp.hxx>
#include <TopExp_Explorer.hxx>
#include <TopTools_ShapeMapHasher.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Compound.hxx>
#include <TopoDS_Edge.hxx>
#include <TopoDS_Face.hxx>
#include <gp_Pnt.hxx>

#include "history.hpp"
#include "measured_distance.hpp"
#include "util.hpp"

namespace mitcad::geometry::detail {
namespace {

using ShapeList = NCollection_List<TopoDS_Shape>;
using ShapeSet = NCollection_Map<TopoDS_Shape, TopTools_ShapeMapHasher>;

double distance_to(const gp_Pnt& point, DistanceTo& shape) {
  return shape.distance(point).value_or(Precision::Infinite());
}

// The seam of a face: its edges that it holds twice.
struct Seam {
  int face = 0;
  TopoDS_Compound edges;
  double tolerance = 1.0e-6;
};

// The seams of the chosen faces that have one.
std::vector<Seam> seams_of(const Shape& body, const std::vector<int>& chosen) {
  std::vector<Seam> seams;
  for (const int f : chosen) {
    const TopoDS_Face& face = body.face(f);
    BRep_Builder builder;
    Seam seam;
    seam.face = f;
    builder.MakeCompound(seam.edges);
    bool seamed = false;
    for (TopExp_Explorer it(face, TopAbs_EDGE); it.More(); it.Next()) {
      const TopoDS_Edge& edge = TopoDS::Edge(it.Current());
      if (BRep_Tool::IsClosed(edge, face)) {
        builder.Add(seam.edges, edge);
        seamed = true;
        seam.tolerance = std::max(seam.tolerance, 10.0 * BRep_Tool::Tolerance(edge));
      }
    }
    if (seamed) {
      seams.push_back(seam);
    }
  }
  return seams;
}

// A split's result with the pieces joined across their faces' seams, and
// the history from the split's result to it.
struct Joined {
  TopoDS_Shape shape;
  occ::handle<BRepTools_History> history;
};

// The pieces of the split faces that lie side by side across the seam of
// their face joined into one face each (mitcad#1853): a region of the tool
// that crosses the seam of a cylinder's or a cone's side (a square of a
// sketch on the face drawn over it, half a cylinder between two silhouette
// lines) comes out of OCCT's split as two pieces, one on either side of the
// seam, which are one region on the face. Only the pieces of the seam that
// lie between two pieces of one split face are merged across (OCCT's
// ShapeUpgrade_UnifySameDomain with every other edge kept), so the tool's
// own cuts stay, and a cut of the tool that runs along the seam (`cuts`)
// keeps its pieces apart. None when no region crosses a seam, or when the
// merge fails or leaves an invalid shape: the split's pieces then stay as
// they are.
std::optional<Joined> joined_across_seams(const TopoDS_Shape& split, BRepBuilderAPI_MakeShape& splitter,
                                          const Shape& body, const std::vector<int>& chosen,
                                          const TopoDS_Shape& cuts) {
  try {
    OCC_CATCH_SIGNALS
    const std::vector<Seam> seams = seams_of(body, chosen);
    if (seams.empty()) {
      return std::nullopt;
    }
    // On a copy: the merge writes p-curves into the edges it keeps, which
    // the split shares with the body (a cached result).
    BRepBuilderAPI_Copy copier(split);
    const TopoDS_Shape shape = copier.Shape();
    NCollection_IndexedDataMap<TopoDS_Shape, ShapeList, TopTools_ShapeMapHasher> faces_of;
    TopExp::MapShapesAndUniqueAncestors(shape, TopAbs_EDGE, TopAbs_FACE, faces_of);
    ShapeSet across;
    DistanceTo to_cuts(cuts);
    for (const Seam& seam : seams) {
      // The face's pieces in the copy.
      ShapeSet pieces;
      for (const TopoDS_Shape& piece : splitter.Modified(body.face(seam.face))) {
        for (const TopoDS_Shape& copy : copier.Modified(piece)) {
          pieces.Add(copy);
        }
      }
      DistanceTo to_seam(seam.edges);
      // An edge between two of them on the seam, not along a cut.
      for (int i = 1; i <= faces_of.Extent(); ++i) {
        const ShapeList& faces = faces_of(i);
        if (faces.Extent() != 2 || faces.First().IsSame(faces.Last()) || !pieces.Contains(faces.First()) ||
            !pieces.Contains(faces.Last())) {
          continue;
        }
        const TopoDS_Edge& edge = TopoDS::Edge(faces_of.FindKey(i));
        if (BRep_Tool::Degenerated(edge)) {
          continue;
        }
        const BRepAdaptor_Curve curve(edge);
        const gp_Pnt middle = curve.Value(0.5 * (curve.FirstParameter() + curve.LastParameter()));
        if (distance_to(middle, to_seam) <= seam.tolerance &&
            (cuts.IsNull() || distance_to(middle, to_cuts) > seam.tolerance)) {
          across.Add(edge);
        }
      }
    }
    if (across.IsEmpty()) {
      return std::nullopt;
    }
    ShapeSet keep;
    for (int i = 1; i <= faces_of.Extent(); ++i) {
      if (!across.Contains(faces_of.FindKey(i))) {
        keep.Add(faces_of.FindKey(i));
      }
    }
    ShapeUpgrade_UnifySameDomain unify(shape, false, true, false);
    unify.KeepShapes(keep);
    unify.SetSafeInputMode(true);
    unify.AllowInternalEdges(false);
    unify.Build();
    const TopoDS_Shape result = unify.Shape();
    if (result.IsNull() || unify.History().IsNull() || !is_valid(result)) {
      return std::nullopt;
    }
    ShapeList arguments;
    arguments.Append(split);
    const occ::handle<BRepTools_History> history = new BRepTools_History(arguments, copier);
    history->Merge(unify.History());
    return Joined{result, history};
  } catch (const Standard_Failure&) {
    return std::nullopt;
  }
}

} // namespace

ShapePtr named_split(const TopoDS_Shape& split, BRepBuilderAPI_MakeShape& splitter, const Shape& body,
                     const std::vector<int>& chosen, const TopoDS_Shape& cuts) {
  FaceNamer pieces(split);
  pieces.carry(splitter, body);
  if (const std::optional<Joined> joined = joined_across_seams(split, splitter, body, chosen, cuts)) {
    FaceNamer namer(joined->shape);
    namer.adopt(pieces, [&joined](const TopoDS_Shape& face) -> TopoDS_Shape {
      const ShapeList& images = joined->history->Modified(face);
      return images.IsEmpty() ? TopoDS_Shape() : images.First();
    });
    namer.finish();
    require_valid(namer.result(), "the split");
    return namer.shape();
  }
  pieces.finish();
  require_valid(pieces.result(), "the split");
  return pieces.shape();
}

} // namespace mitcad::geometry::detail
