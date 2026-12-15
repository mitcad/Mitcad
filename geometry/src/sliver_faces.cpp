// SPDX-License-Identifier: MIT
// Faces narrower than a tolerance taken out of a stored body, their sides
// sewn into one edge (mitcad#4822; sliver_faces.hpp).

#include "mitcad/geometry/sliver_faces.hpp"

#include <algorithm>
#include <cmath>
#include <iomanip>
#include <limits>
#include <memory>
#include <optional>
#include <sstream>
#include <stdexcept>
#include <string>
#include <utility>
#include <vector>

#include <BRepAdaptor_Curve.hxx>
#include <BRepBndLib.hxx>
#include <BRepBuilderAPI_Sewing.hxx>
#include <BRepCheck_Analyzer.hxx>
#include <BRepCheck_Result.hxx>
#include <BRepCheck_Status.hxx>
#include <BRepGProp.hxx>
#include <BRep_Builder.hxx>
#include <BRep_Tool.hxx>
#include <Bnd_Box.hxx>
#include <GProp_GProps.hxx>
#include <NCollection_IndexedDataMap.hxx>
#include <NCollection_List.hxx>
#include <Precision.hxx>
#include <ShapeAnalysis_Curve.hxx>
#include <TopAbs.hxx>
#include <TopExp.hxx>
#include <TopExp_Explorer.hxx>
#include <TopTools_ShapeMapHasher.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Compound.hxx>
#include <TopoDS_Iterator.hxx>
#include <TopoDS_Shell.hxx>
#include <TopoDS_Solid.hxx>

#include "history.hpp"
#include "util.hpp"

namespace mitcad::geometry {
namespace {

// Points sampled along each edge of a face, its ends included.
constexpr int kSamples = 16;
// Faces up to this many times the tolerance wide are listed as kept.
constexpr double kListedWidths = 4.0;

using Ancestors = NCollection_IndexedDataMap<TopoDS_Shape, NCollection_List<TopoDS_Shape>, TopTools_ShapeMapHasher>;

// One edge of a face's boundary: its curve, and its box widened by the
// largest distance asked about.
struct BoundaryEdge {
  occ::handle<BRepAdaptor_Curve> curve;
  Bnd_Box box;
};

// A face narrower than the limit asked about.
struct Band {
  // The largest distance of a point of its boundary from its other edges.
  double width = 0.0;
  // Half its perimeter.
  double length = 0.0;
};

// The distance from `p` to the edge's curve; infinite where the point lies
// outside the edge's widened box (farther than the limit it was widened by).
double distance_to(const BoundaryEdge& edge, const gp_Pnt& p) {
  if (edge.box.IsOut(p)) {
    return std::numeric_limits<double>::infinity();
  }
  const ShapeAnalysis_Curve analysis;
  gp_Pnt nearest;
  double parameter = 0.0;
  return analysis.Project(*edge.curve, p, Precision::Confusion(), nearest, parameter, true);
}

// The face as a band no wider than `limit`: every point sampled along every
// edge of its boundary within `limit` of another of its edges, and its area
// at most `limit` times half its perimeter. None for a face that is wider
// somewhere, or that has fewer than two edges with curves.
std::optional<Band> band_of(const TopoDS_Face& face, double limit) {
  ShapeMap edges;
  TopExp::MapShapes(face, TopAbs_EDGE, edges);
  std::vector<BoundaryEdge> boundary;
  for (int i = 1; i <= edges.Extent(); ++i) {
    const TopoDS_Edge& edge = TopoDS::Edge(edges(i));
    if (BRep_Tool::Degenerated(edge)) {
      continue;
    }
    BoundaryEdge entry;
    entry.curve = new BRepAdaptor_Curve(edge);
    BRepBndLib::Add(edge, entry.box, false);
    entry.box.Enlarge(limit);
    boundary.push_back(entry);
  }
  if (boundary.size() < 2) {
    return std::nullopt;
  }
  // The middles first: a face that is no band fails at its first edge's.
  std::vector<int> order;
  order.push_back(kSamples / 2);
  for (int k = 0; k <= kSamples; ++k) {
    if (k != kSamples / 2) {
      order.push_back(k);
    }
  }
  Band band;
  for (std::size_t i = 0; i < boundary.size(); ++i) {
    const BRepAdaptor_Curve& curve = *boundary[i].curve;
    const double first = curve.FirstParameter();
    const double last = curve.LastParameter();
    for (const int k : order) {
      const gp_Pnt p = curve.Value(first + (last - first) * k / kSamples);
      double nearest = std::numeric_limits<double>::infinity();
      for (std::size_t j = 0; j < boundary.size() && nearest > 0.0; ++j) {
        if (j != i) {
          nearest = std::min(nearest, distance_to(boundary[j], p));
        }
      }
      if (!(nearest <= limit)) {
        return std::nullopt;
      }
      band.width = std::max(band.width, nearest);
    }
  }
  GProp_GProps area;
  BRepGProp::SurfaceProperties(face, area);
  GProp_GProps perimeter;
  BRepGProp::LinearProperties(face, perimeter);
  band.length = 0.5 * perimeter.Mass();
  if (!(band.length > 0.0) || std::abs(area.Mass()) > limit * band.length) {
    return std::nullopt;
  }
  return band;
}

// A length for the trace's lines, four digits.
std::string mm(double value) {
  std::ostringstream text;
  text << std::setprecision(4) << value;
  return text.str();
}

// The trace's line of a band: what was done with it, its width and length,
// and why it was kept.
std::string line(const char* what, const Band& band, const char* why) {
  return std::string(what) + ": a band " + mm(band.width) + " mm wide and " + mm(band.length) + " mm long" + why +
         "\n";
}

// Whether a status of the list is a problem.
bool any_problem(const NCollection_List<BRepCheck_Status>& statuses) {
  for (const BRepCheck_Status status : statuses) {
    if (status != BRepCheck_NoError) {
      return true;
    }
  }
  return false;
}

// Whether the shape check of a solid finds a problem at `face`: on the face
// itself, or on a wire, edge or vertex of its boundary (on its own or as
// part of the face).
bool flagged(const BRepCheck_Analyzer& analyzer, const TopoDS_Face& face) {
  const occ::handle<BRepCheck_Result>& own = analyzer.Result(face);
  if (!own.IsNull() && any_problem(own->Status())) {
    return true;
  }
  for (const TopAbs_ShapeEnum type : {TopAbs_WIRE, TopAbs_EDGE, TopAbs_VERTEX}) {
    for (TopExp_Explorer it(face, type); it.More(); it.Next()) {
      const occ::handle<BRepCheck_Result>& result = analyzer.Result(it.Current());
      if (result.IsNull()) {
        continue;
      }
      if (any_problem(result->Status()) ||
          (result->IsStatusOnShape(face) && any_problem(result->StatusOnShape(face)))) {
        return true;
      }
    }
  }
  return false;
}

// A shell of the body: its faces as the solid holds them, and the narrow
// ones among them.
struct ShellFaces {
  TopoDS_Shape shell;
  std::vector<TopoDS_Shape> faces;
  ShapeMap narrow;
};

// The shell without its narrow faces, the faces around them sewn within
// `tolerance` (local to them); throws when it does not close again.
TopoDS_Shell sewn_without(const ShellFaces& shell, double tolerance, BRepBuilderAPI_Sewing& sewing) {
  BRep_Builder builder;
  TopoDS_Shell open;
  builder.MakeShell(open);
  for (const TopoDS_Shape& face : shell.faces) {
    if (!shell.narrow.Contains(face)) {
      builder.Add(open, face);
    }
  }
  // The faces that share a vertex with a narrow face: those along its sides
  // and at its ends.
  Ancestors vertex_faces;
  TopExp::MapShapesAndAncestors(open, TopAbs_VERTEX, TopAbs_FACE, vertex_faces);
  ShapeMap around;
  for (int i = 1; i <= shell.narrow.Extent(); ++i) {
    for (TopExp_Explorer it(shell.narrow(i), TopAbs_VERTEX); it.More(); it.Next()) {
      const int found = vertex_faces.FindIndex(it.Current());
      if (found == 0) {
        continue;
      }
      for (const TopoDS_Shape& face : vertex_faces(found)) {
        around.Add(face);
      }
    }
  }
  if (around.IsEmpty()) {
    throw std::runtime_error("the faces narrower than the tolerance have no faces around them");
  }
  // An edge of a face around not longer than the tolerance is taken out of
  // it: the band's end, which only the band shared.
  sewing.SetMinTolerance(tolerance);
  sewing.Load(open);
  for (int i = 1; i <= around.Extent(); ++i) {
    sewing.Add(around(i));
  }
  detail::interruptible([&](const Message_ProgressRange& range) { sewing.Perform(range); });
  TopoDS_Shell result;
  int shells = 0;
  for (TopExp_Explorer it(sewing.SewedShape(), TopAbs_SHELL); it.More(); it.Next(), ++shells) {
    result = TopoDS::Shell(it.Current());
  }
  if (shells != 1 || !BRep_Tool::IsClosed(result)) {
    throw std::runtime_error("the body does not close again without its faces narrower than the tolerance");
  }
  result.Closed(true);
  return result;
}

// The volume a closed shell bounds, signed by its faces' orientation.
double signed_volume(const TopoDS_Shape& shell) {
  GProp_GProps props;
  BRepGProp::VolumeProperties(shell, props);
  return props.Mass();
}

} // namespace

SliverCleaning clean_sliver_faces(const Shape& body, double tolerance) {
  detail::require_positive("tolerance", tolerance);
  return detail::run("cleaning faces narrower than the tolerance", [&]() -> SliverCleaning {
    SliverCleaning cleaning;
    // The solids of the body, each with its shells.
    std::vector<TopoDS_Shape> solids;
    for (TopExp_Explorer it(body.occt(), TopAbs_SOLID); it.More(); it.Next()) {
      solids.push_back(it.Current());
    }
    if (solids.empty()) {
      return cleaning;
    }
    // Found on the body itself, which nothing here changes.
    ShapeMap narrow;
    for (const TopoDS_Shape& solid : solids) {
      // The bands of the solid narrow enough and between other faces; taken
      // out only where the shape check finds the solid invalid at them.
      std::vector<std::pair<TopoDS_Face, Band>> candidates;
      for (TopoDS_Iterator shells(solid); shells.More(); shells.Next()) {
        const TopoDS_Shape& shell = shells.Value();
        if (shell.ShapeType() != TopAbs_SHELL) {
          continue;
        }
        Ancestors edge_faces;
        TopExp::MapShapesAndAncestors(shell, TopAbs_EDGE, TopAbs_FACE, edge_faces);
        int count = 0;
        for (TopExp_Explorer it(shell, TopAbs_FACE); it.More(); it.Next()) {
          ++count;
        }
        for (TopExp_Explorer it(shell, TopAbs_FACE); it.More(); it.Next()) {
          const TopoDS_Face& face = TopoDS::Face(it.Current());
          const std::optional<Band> band = band_of(face, kListedWidths * tolerance);
          if (!band) {
            continue;
          }
          // Only a face whose every edge another face of its shell shares.
          bool shared = true;
          for (TopExp_Explorer e(face, TopAbs_EDGE); e.More() && shared; e.Next()) {
            const TopoDS_Edge& edge = TopoDS::Edge(e.Current());
            const int found = edge_faces.FindIndex(edge);
            shared = BRep_Tool::Degenerated(edge) || (found != 0 && edge_faces(found).Extent() >= 2);
          }
          const bool between = shared && count > 3;
          if (band->width <= tolerance && between) {
            candidates.emplace_back(face, *band);
          } else {
            cleaning.details += line("kept", *band,
                                     band->width > tolerance ? " (wider than the tolerance)"
                                                             : " (not between other faces)");
          }
        }
      }
      if (candidates.empty()) {
        continue;
      }
      // A valid solid stays as it is, its narrow faces with it: they are
      // faces of its own, not slivers that make it invalid.
      const BRepCheck_Analyzer analyzer(solid);
      const bool valid = analyzer.IsValid();
      for (const auto& [face, band] : candidates) {
        const bool taken = !valid && flagged(analyzer, face);
        if (taken) {
          narrow.Add(face);
          cleaning.details += line("taken out", band, "");
        } else {
          cleaning.details += line("kept", band,
                                   valid ? " (its solid is valid)" : " (the shape check finds nothing wrong with it)");
        }
      }
    }
    if (narrow.IsEmpty()) {
      return cleaning;
    }
    // The new body from a copy, so that the sewing writes into no sub-shape
    // of the body.
    const detail::InputCopy copy(body.occt());
    detail::own_pcurves(copy.shape());
    std::vector<occ::handle<BRepBuilderAPI_Sewing>> sewings;
    BRep_Builder builder;
    std::vector<TopoDS_Shape> rebuilt;
    for (const TopoDS_Shape& solid : solids) {
      TopoDS_Solid made;
      builder.MakeSolid(made);
      for (TopoDS_Iterator shells(solid); shells.More(); shells.Next()) {
        const TopoDS_Shape& shell = shells.Value();
        ShellFaces faces;
        faces.shell = copy.of(shell);
        for (TopoDS_Iterator it(shell); it.More(); it.Next()) {
          if (it.Value().ShapeType() != TopAbs_FACE) {
            continue;
          }
          faces.faces.push_back(copy.of(it.Value()));
          if (narrow.Contains(it.Value())) {
            faces.narrow.Add(copy.of(it.Value()));
            ++cleaning.faces;
          }
        }
        if (faces.narrow.IsEmpty() || shell.ShapeType() != TopAbs_SHELL) {
          builder.Add(made, faces.shell);
          continue;
        }
        occ::handle<BRepBuilderAPI_Sewing> sewing = new BRepBuilderAPI_Sewing(tolerance);
        TopoDS_Shell sewn = sewn_without(faces, tolerance, *sewing);
        // Facing as the shell did in the solid (a cavity's inwards).
        if ((signed_volume(faces.shell) < 0.0) != (signed_volume(sewn) < 0.0)) {
          sewn.Reverse();
        }
        builder.Add(made, sewn);
        sewings.push_back(sewing);
      }
      rebuilt.push_back(made);
    }
    const TopoDS_Shape result = rebuilt.size() == 1 && body.occt().ShapeType() == TopAbs_SOLID
                                    ? rebuilt.front()
                                    : TopoDS_Shape(detail::compound_of(rebuilt));
    // Names: each face's at its image after the sewing; the narrow faces'
    // are gone.
    detail::FaceNamer namer(result);
    const auto image = [&](const TopoDS_Shape& face) {
      for (const occ::handle<BRepBuilderAPI_Sewing>& sewing : sewings) {
        if (sewing->IsModifiedSubShape(face)) {
          return sewing->ModifiedSubShape(face);
        }
      }
      return face;
    };
    for (int f = 0; f < body.face_count(); ++f) {
      if (narrow.Contains(body.face(f))) {
        continue;
      }
      const TopoDS_Shape face = image(copy.of(body.face(f)));
      if (!namer.contains(face)) {
        continue;
      }
      for (const std::string& name : body.face_names(f)) {
        namer.add(face, name);
      }
    }
    namer.finish();
    cleaning.body = namer.shape();
    return cleaning;
  });
}

} // namespace mitcad::geometry
