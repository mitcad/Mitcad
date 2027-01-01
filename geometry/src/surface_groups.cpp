// SPDX-License-Identifier: MIT
#include "surface_groups.hpp"

#include <algorithm>
#include <array>
#include <cstddef>
#include <iterator>
#include <limits>
#include <map>
#include <memory>
#include <numeric>
#include <optional>
#include <stdexcept>
#include <utility>

#include <BRepAdaptor_Curve.hxx>
#include <BRep_Builder.hxx>
#include <BRep_Tool.hxx>
#include <NCollection_DataMap.hxx>
#include <NCollection_IndexedDataMap.hxx>
#include <NCollection_Map.hxx>
#include <TopExp.hxx>
#include <TopTools_ShapeMapHasher.hxx>
#include <TopoDS.hxx>
#include <gp_Pnt.hxx>

#include "history.hpp"
#include "measured_distance.hpp"
#include "util.hpp"

namespace mitcad::geometry::detail {
namespace {

using Faces = NCollection_List<TopoDS_Shape>;
using FaceSet = NCollection_Map<TopoDS_Shape, TopTools_ShapeMapHasher>;

// Which edges of a split's result are the tool's cuts. An edge on the tool is
// one, except where the tool lies on the faces at it: there it covers an edge
// that joined them before, and cuts them along its own boundary only.
class Cuts {
public:
  Cuts(BRepAlgoAPI_Splitter& splitter, const std::vector<TopoDS_Shape>& tools, double within)
      : m_tool(compound_or_single(tools)), m_within(within) {
    for (const TopoDS_Shape& tool : tools) {
      ToolPart& own = *m_parts.emplace_back(std::make_unique<ToolPart>(tool));
      // A face of the result that lies on it is an image of both.
      own.covers.Add(tool);
      m_covered.Add(tool);
      for (const TopoDS_Shape& image : splitter.Modified(tool)) {
        own.covers.Add(image);
        m_covered.Add(image);
      }
    }
  }

  bool part(const TopoDS_Edge& edge, const Faces& faces) {
    const auto beside = [&](const TopoDS_Shape& face) { return !face.IsSame(faces.First()); };
    if (std::none_of(faces.begin(), faces.end(), beside) || BRep_Tool::Degenerated(edge)) {
      return false;
    }
    const BRepAdaptor_Curve curve(edge);
    const double from = curve.FirstParameter();
    const double length = curve.LastParameter() - from;
    const std::array<gp_Pnt, 3> points{curve.Value(from + 0.25 * length), curve.Value(from + 0.5 * length),
                                       curve.Value(from + 0.75 * length)};
    const double within = std::max(m_within, BRep_Tool::Tolerance(edge));
    const auto lies_on = [&](DistanceTo& tool) {
      return std::all_of(points.begin(), points.end(), [&](const gp_Pnt& point) {
        const std::optional<double> gap = tool.distance(point);
        return gap && *gap <= within;
      });
    };
    if (!lies_on(m_tool)) {
      return false;
    }
    const auto in = [](const FaceSet& set) {
      return [&set](const TopoDS_Shape& face) { return set.Contains(face); };
    };
    if (!std::all_of(faces.begin(), faces.end(), in(m_covered))) {
      return true;
    }
    // Under the tool on both sides: only a tool face across them cuts there.
    return std::any_of(m_parts.begin(), m_parts.end(), [&](const std::unique_ptr<ToolPart>& tool) {
      return std::none_of(faces.begin(), faces.end(), in(tool->covers)) && lies_on(tool->distance);
    });
  }

private:
  struct ToolPart {
    explicit ToolPart(const TopoDS_Shape& tool) : distance(tool) {}
    DistanceTo distance;
    FaceSet covers; // the result's faces that lie on it
  };

  DistanceTo m_tool;
  double m_within;
  std::vector<std::unique_ptr<ToolPart>> m_parts;
  FaceSet m_covered;
};

} // namespace

std::vector<std::vector<TopoDS_Shape>> joined_faces(const TopoDS_Shape& shape, const PartsFaces& parts) {
  ShapeMap faces;
  TopExp::MapShapes(shape, TopAbs_FACE, faces);
  std::vector<std::size_t> parent(static_cast<std::size_t>(faces.Extent()));
  std::iota(parent.begin(), parent.end(), std::size_t{0});
  const auto root = [&parent](std::size_t i) {
    while (parent[i] != i) {
      parent[i] = parent[parent[i]];
      i = parent[i];
    }
    return i;
  };
  NCollection_IndexedDataMap<TopoDS_Shape, NCollection_List<TopoDS_Shape>, TopTools_ShapeMapHasher> edges;
  TopExp::MapShapesAndAncestors(shape, TopAbs_EDGE, TopAbs_FACE, edges);
  for (int e = 1; e <= edges.Extent(); ++e) {
    if (parts(TopoDS::Edge(edges.FindKey(e)), edges.FindFromIndex(e))) {
      continue;
    }
    std::size_t first = std::numeric_limits<std::size_t>::max();
    for (const TopoDS_Shape& face : edges.FindFromIndex(e)) {
      const std::size_t index = static_cast<std::size_t>(faces.FindIndex(face) - 1);
      if (first == std::numeric_limits<std::size_t>::max()) {
        first = index;
      } else {
        parent[root(index)] = root(first);
      }
    }
  }
  std::map<std::size_t, std::vector<TopoDS_Shape>> groups;
  for (int f = 1; f <= faces.Extent(); ++f) {
    groups[root(static_cast<std::size_t>(f - 1))].push_back(faces.FindKey(f));
  }
  std::vector<std::vector<TopoDS_Shape>> pieces;
  for (auto& entry : groups) {
    pieces.push_back(std::move(entry.second));
  }
  return pieces;
}

std::vector<std::vector<TopoDS_Shape>> sheets_of(const TopoDS_Shape& shape) {
  return joined_faces(shape, [](const TopoDS_Edge&, const Faces&) { return false; });
}

std::vector<std::vector<TopoDS_Shape>> divided_sheets(BRepAlgoAPI_Splitter& splitter, const TopoDS_Shape& body,
                                                      const TopoDS_Shape& result,
                                                      const std::vector<TopoDS_Shape>& tools, double within) {
  // What each sheet of the body became. Each is grouped on its own: where two
  // sheets touch, a tool along both may leave them one edge.
  const std::vector<std::vector<TopoDS_Shape>> sheets = sheets_of(body);
  NCollection_DataMap<TopoDS_Shape, std::size_t, TopTools_ShapeMapHasher> sheet_of;
  for (std::size_t s = 0; s < sheets.size(); ++s) {
    for (const TopoDS_Shape& face : sheets[s]) {
      if (!sheet_of.IsBound(face)) {
        sheet_of.Bind(face, s);
      }
      for (const TopoDS_Shape& image : splitter.Modified(face)) {
        if (!sheet_of.IsBound(image)) {
          sheet_of.Bind(image, s);
        }
      }
    }
  }
  std::vector<std::vector<TopoDS_Shape>> parts(sheets.size());
  ShapeMap faces;
  TopExp::MapShapes(result, TopAbs_FACE, faces);
  for (int f = 1; f <= faces.Extent(); ++f) {
    const std::size_t* sheet = sheet_of.Seek(faces.FindKey(f));
    if (sheet == nullptr) {
      throw std::runtime_error("a face of the cut surface comes from no face that it had before");
    }
    parts[*sheet].push_back(faces.FindKey(f));
  }
  Cuts cuts(splitter, tools, within);
  bool divided = false;
  std::vector<std::vector<TopoDS_Shape>> pieces;
  for (const std::vector<TopoDS_Shape>& part : parts) {
    std::vector<std::vector<TopoDS_Shape>> groups = joined_faces(
        compound_of(part), [&cuts](const TopoDS_Edge& edge, const Faces& at) { return cuts.part(edge, at); });
    divided = divided || groups.size() > 1;
    std::move(groups.begin(), groups.end(), std::back_inserter(pieces));
  }
  if (!divided) {
    pieces.clear();
  }
  return pieces;
}

TopoDS_Shell shell_of(const std::vector<TopoDS_Shape>& faces) {
  BRep_Builder builder;
  TopoDS_Shell shell;
  builder.MakeShell(shell);
  for (const TopoDS_Shape& face : faces) {
    builder.Add(shell, face);
  }
  shell.Closed(BRep_Tool::IsClosed(shell));
  return shell;
}

OwnSheet own_sheet(const Shape& all, const std::vector<TopoDS_Shape>& faces) {
  const TopoDS_Shell shell = shell_of(faces);
  const InputCopy copy(shell);
  OwnSheet sheet;
  sheet.shape = copy.shape();
  for (const TopoDS_Shape& face : faces) {
    sheet.faces.push_back({copy.of(face), all.names_of_face(face)});
  }
  ShapeMap edges;
  TopExp::MapShapes(shell, TopAbs_EDGE, edges);
  for (const Shape::NamedOpenEdge& edge : all.named_open_edges()) {
    if (edges.Contains(edge.edge)) {
      sheet.open_edges.push_back({copy.of(edge.edge), edge.names});
    }
  }
  return sheet;
}

} // namespace mitcad::geometry::detail
