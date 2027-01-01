// SPDX-License-Identifier: MIT
#include "sheet_cut.hpp"

#include <algorithm>
#include <cstddef>
#include <memory>
#include <optional>
#include <set>
#include <stdexcept>
#include <utility>
#include <vector>

#include <BOPTools_AlgoTools3D.hxx>
#include <BRepAdaptor_Surface.hxx>
#include <BRepAlgoAPI_Cut.hxx>
#include <BRepAlgoAPI_Splitter.hxx>
#include <BRepBndLib.hxx>
#include <BRepClass3d_SolidClassifier.hxx>
#include <BRepExtrema_DistShapeShape.hxx>
#include <BRepTools.hxx>
#include <BRepTools_History.hxx>
#include <BRepTopAdaptor_FClass2d.hxx>
#include <BRep_Tool.hxx>
#include <Bnd_Box.hxx>
#include <IntTools_Context.hxx>
#include <NCollection_List.hxx>
#include <Precision.hxx>
#include <ShapeUpgrade_UnifySameDomain.hxx>
#include <TopExp.hxx>
#include <TopExp_Explorer.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Edge.hxx>
#include <TopoDS_Face.hxx>
#include <gp_Pnt.hxx>
#include <gp_Pnt2d.hxx>
#include <gp_Vec.hxx>

#include "history.hpp"
#include "measured_distance.hpp"
#include "moved_seams.hpp"
#include "surface_groups.hpp"
#include "util.hpp"

namespace mitcad::geometry::detail {
namespace {

// A point this near the tool's boundary lies on it (mm).
constexpr double kOnBoundary = 1.0e-6;
// How far beside a face on the tool's boundary its two sides are looked at.
constexpr double kBeside = 1.0e-5;
// The most points of one face that are classified.
constexpr std::size_t kPoints = 25;

struct FacePoint {
  gp_Pnt point;
  gp_Vec normal; // of length 0 where the surface has none (a pole)
};

FacePoint face_point(const BRepAdaptor_Surface& surface, const gp_Pnt2d& uv) {
  FacePoint result;
  gp_Vec du;
  gp_Vec dv;
  surface.D1(uv.X(), uv.Y(), result.point, du, dv);
  result.normal = du.Crossed(dv);
  const double length = result.normal.Magnitude();
  result.normal = length > 1.0e-12 ? result.normal / length : gp_Vec();
  return result;
}

// Points inside the face, spread over it: the middles of the cells of a grid
// over its parameters, of a finer one for a narrow face, else the one point
// the kernel's own search finds.
std::vector<FacePoint> points_of(const TopoDS_Face& face) {
  double u0 = 0.0;
  double u1 = 0.0;
  double v0 = 0.0;
  double v1 = 0.0;
  BRepTools::UVBounds(face, u0, u1, v0, v1);
  const BRepAdaptor_Surface surface(face);
  BRepTopAdaptor_FClass2d inside(face, Precision::PConfusion());
  std::vector<gp_Pnt2d> found;
  for (const int cells : {5, 24}) {
    for (int a = 0; a < cells; ++a) {
      for (int b = 0; b < cells; ++b) {
        const gp_Pnt2d uv(u0 + (u1 - u0) * (a + 0.5) / cells, v0 + (v1 - v0) * (b + 0.5) / cells);
        if (inside.Perform(uv) == TopAbs_IN) {
          found.push_back(uv);
        }
      }
    }
    if (!found.empty()) {
      break;
    }
  }
  if (found.empty()) {
    gp_Pnt point;
    gp_Pnt2d uv;
    const occ::handle<IntTools_Context> context = new IntTools_Context();
    if (BOPTools_AlgoTools3D::PointInFace(face, point, uv, context) == 0) {
      found.push_back(uv);
    }
  }
  std::vector<FacePoint> points;
  const std::size_t count = std::min(found.size(), kPoints);
  for (std::size_t k = 0; k < count; ++k) {
    points.push_back(face_point(surface, found[k * found.size() / count]));
  }
  return points;
}

enum class Side { Inside, Boundary, Outside };

// The solids of the tool, to classify the split faces of a sheet against.
class ToolSolids {
public:
  explicit ToolSolids(const TopoDS_Shape& tool) {
    std::vector<TopoDS_Shape> faces;
    for (TopExp_Explorer solid(tool, TopAbs_SOLID); solid.More(); solid.Next()) {
      m_solids.push_back(solid.Current());
      m_classifiers.push_back(std::make_unique<BRepClass3d_SolidClassifier>(solid.Current()));
      for (TopExp_Explorer face(solid.Current(), TopAbs_FACE); face.More(); face.Next()) {
        faces.push_back(face.Current());
      }
    }
    m_faces = compound_of(faces);
    BRepBndLib::Add(m_faces, m_box);
    m_box.Enlarge(kBeside);
  }

  const std::vector<TopoDS_Shape>& solids() const { return m_solids; }

  // The side the whole face lies on. Throws where its points lie on both
  // sides, or none of them can be told.
  Side side_of(const TopoDS_Face& face) {
    Bnd_Box box;
    BRepBndLib::Add(face, box);
    if (m_box.IsOut(box)) {
      return Side::Outside;
    }
    const std::vector<FacePoint> points = points_of(face);
    std::vector<Side> sides;
    sides.reserve(points.size());
    for (const FacePoint& point : points) {
      throw_if_cancelled();
      sides.push_back(side_of(point));
    }
    if (sides.empty()) {
      refuse();
    }
    const auto holds = [&sides](Side side) { return std::find(sides.begin(), sides.end(), side) != sides.end(); };
    if (holds(Side::Inside) && holds(Side::Outside)) {
      // The curve where the two cross is known within its edges' tolerance:
      // a point that near the tool's faces tells nothing.
      double reach = kBeside;
      for (TopExp_Explorer edge(face, TopAbs_EDGE); edge.More(); edge.Next()) {
        reach = std::max(reach, 2.0 * BRep_Tool::Tolerance(TopoDS::Edge(edge.Current())));
      }
      DistanceTo to_faces(m_faces);
      for (std::size_t k = 0; k < points.size(); ++k) {
        throw_if_cancelled();
        const BRepExtrema_DistShapeShape& gap = to_faces.measure(points[k].point);
        if (gap.IsDone() && gap.Value() <= reach) {
          sides[k] = Side::Boundary;
        }
      }
      if (holds(Side::Inside) && holds(Side::Outside)) {
        refuse();
      }
    }
    return holds(Side::Inside) ? Side::Inside : holds(Side::Outside) ? Side::Outside : Side::Boundary;
  }

private:
  [[noreturn]] static void refuse() {
    throw std::runtime_error("the cut could not tell which part of the surface lies inside the cutting shape: the "
                             "geometry kernel did not find where their faces cross; move, turn or resize the cutting "
                             "shape a little and try again");
  }

  Side side_of(const gp_Pnt& point) {
    bool on = false;
    for (const auto& classifier : m_classifiers) {
      classifier->Perform(point, kOnBoundary);
      if (classifier->State() == TopAbs_IN) {
        return Side::Inside;
      }
      on = on || classifier->State() == TopAbs_ON;
    }
    return on ? Side::Boundary : Side::Outside;
  }

  Side side_of(const FacePoint& at) {
    const Side side = side_of(at.point);
    // On a wall two solids of the tool share: inside the two together.
    if (side == Side::Boundary && m_classifiers.size() > 1 && at.normal.Magnitude() > 0.5 &&
        side_of(at.point.Translated(at.normal * kBeside)) == Side::Inside &&
        side_of(at.point.Translated(at.normal * -kBeside)) == Side::Inside) {
      return Side::Inside;
    }
    return side;
  }

  std::vector<TopoDS_Shape> m_solids;
  std::vector<std::unique_ptr<BRepClass3d_SolidClassifier>> m_classifiers;
  TopoDS_Shape m_faces;
  Bnd_Box m_box;
};

// A shell of each such group, the faces as they are.
std::vector<TopoDS_Shape> shells_of(const std::vector<TopoDS_Shape>& faces) {
  std::vector<TopoDS_Shape> shells;
  for (const std::vector<TopoDS_Shape>& sheet : sheets_of(compound_of(faces))) {
    shells.push_back(shell_of(sheet));
  }
  return shells;
}

std::vector<TopoDS_Shape> faces_in(const TopoDS_Shape& shape) {
  ShapeMap map;
  TopExp::MapShapes(shape, TopAbs_FACE, map);
  std::vector<TopoDS_Shape> faces;
  for (int f = 1; f <= map.Extent(); ++f) {
    faces.push_back(map(f));
  }
  return faces;
}

// What a sub-shape became: its images, or itself where it was left alone.
std::vector<TopoDS_Shape> images_of(const BRepTools_History& history, const TopoDS_Shape& part) {
  const NCollection_List<TopoDS_Shape>& modified = history.Modified(part);
  if (!modified.IsEmpty()) {
    return {modified.begin(), modified.end()};
  }
  return history.IsRemoved(part) ? std::vector<TopoDS_Shape>() : std::vector<TopoDS_Shape>{part};
}

// The edges and vertices the sheet had, as the split left them.
ShapeMap own_parts(const TopoDS_Shape& sheet, const BRepTools_History& split) {
  ShapeMap own;
  for (const TopAbs_ShapeEnum type : {TopAbs_EDGE, TopAbs_VERTEX}) {
    ShapeMap parts;
    TopExp::MapShapes(sheet, type, parts);
    for (int i = 1; i <= parts.Extent(); ++i) {
      for (const TopoDS_Shape& image : images_of(split, parts(i))) {
        own.Add(image);
      }
    }
  }
  return own;
}

// Whether the split parted two kept faces along an edge the sheet did not
// have (beside a face on the tool's boundary, along a line where the tool
// only touches): the two are one face of the sheet still.
bool parted(const std::vector<TopoDS_Shape>& kept, const ShapeMap& own) {
  ShapeMap seen;
  for (const TopoDS_Shape& face : kept) {
    ShapeMap edges;
    TopExp::MapShapes(face, TopAbs_EDGE, edges);
    for (int e = 1; e <= edges.Extent(); ++e) {
      if (!own.Contains(edges(e)) && seen.Contains(edges(e))) {
        return true;
      }
    }
    for (int e = 1; e <= edges.Extent(); ++e) {
      seen.Add(edges(e));
    }
  }
  return false;
}

// Takes out the edges the tool left inside the kept faces, bounding nothing
// (it touches a face there along a part of a line). In place: the faces are
// the split's own.
void remove_touching_edges(std::vector<TopoDS_Shape>& kept, const ShapeMap& own) {
  for (TopoDS_Shape& face : kept) {
    bool touching = false;
    for (TopExp_Explorer edge(face, TopAbs_EDGE); edge.More() && !touching; edge.Next()) {
      touching = edge.Current().Orientation() == TopAbs_INTERNAL && !own.Contains(edge.Current());
    }
    if (touching) {
      BRepTools::RemoveInternals(face);
    }
  }
}

SheetCut cut_once(const Shape& sheet, const Shape& tool) {
  // On copies, as the booleans work: the merge below writes curves on
  // surfaces into the edges it gets.
  const std::vector<ShapePtr> copies =
      working_copies({std::make_shared<Shape>(sheet), std::make_shared<Shape>(tool)});
  const Shape& own = *copies.front();
  ToolSolids solids(copies.back()->occt());
  BRepAlgoAPI_Splitter splitter;
  NCollection_List<TopoDS_Shape> arguments;
  arguments.Append(own.occt());
  NCollection_List<TopoDS_Shape> tools;
  for (const TopoDS_Shape& solid : solids.solids()) {
    tools.Append(solid);
  }
  splitter.SetArguments(arguments);
  splitter.SetTools(tools);
  splitter.SetNonDestructive(true);
  splitter.SetRunParallel(true);
  build(splitter);
  if (!splitter.IsDone() || splitter.HasErrors() || splitter.Shape().IsNull() || splitter.History().IsNull()) {
    throw std::runtime_error("the surface could not be split where the cutting shape meets it: move, turn or resize "
                             "the cutting shape a little and try again");
  }
  const occ::handle<BRepTools_History> history = new BRepTools_History();
  history->Merge(splitter.History());
  const std::vector<TopoDS_Shape> split = faces_in(splitter.Shape());
  ShapeMap split_faces;
  for (const TopoDS_Shape& face : split) {
    split_faces.Add(face);
  }
  for (int f = 0; f < own.face_count(); ++f) {
    const std::vector<TopoDS_Shape> images = images_of(*history, own.face(f));
    if (std::none_of(images.begin(), images.end(),
                     [&split_faces](const TopoDS_Shape& image) { return split_faces.Contains(image); })) {
      throw std::runtime_error("the cut lost a face of the surface where the cutting shape meets it: move, turn or "
                               "resize the cutting shape a little and try again");
    }
  }

  SheetCut result;
  std::vector<TopoDS_Shape> kept;
  for (const TopoDS_Shape& face : split) {
    if (solids.side_of(TopoDS::Face(face)) == Side::Inside) {
      result.changed = true;
    } else {
      kept.push_back(face);
    }
  }
  if (!result.changed || kept.empty()) {
    return result;
  }

  const ShapeMap parts = own_parts(own.occt(), *history);
  remove_touching_edges(kept, parts);
  if (parted(kept, parts)) {
    ShapeUpgrade_UnifySameDomain unify(compound_of(shells_of(kept)), true, true, false);
    for (int i = 1; i <= parts.Extent(); ++i) {
      unify.KeepShape(parts(i));
    }
    unify.Build();
    if (unify.Shape().IsNull() || unify.History().IsNull()) {
      throw std::runtime_error("the parts of the surface beside the cutting shape could not be joined again: move, "
                               "turn or resize the cutting shape a little and try again");
    }
    history->Merge(unify.History());
    kept = faces_in(unify.Shape());
  }

  const std::vector<TopoDS_Shape> shells = shells_of(kept);
  FaceNamer namer(compound_or_single(shells));
  namer.carry(*history, own);
  namer.finish();
  const bool valid = is_valid(namer.result());
  if (!valid && !inherited_faults_only(namer.result(), own.occt(), ShapeMap())) {
    require_valid(namer.result(), "the cut");
  }
  const ShapePtr all = namer.shape();

  // The sheet each kept face comes from, of a body of several apart.
  std::vector<std::set<std::size_t>> from(static_cast<std::size_t>(all->face_count()));
  const std::vector<std::vector<TopoDS_Shape>> own_sheets = sheets_of(own.occt());
  for (std::size_t sheet = 0; sheet < own_sheets.size(); ++sheet) {
    for (const TopoDS_Shape& face : own_sheets[sheet]) {
      for (const TopoDS_Shape& image : images_of(*history, face)) {
        if (const int index = all->face_index(image); index >= 0) {
          from[static_cast<std::size_t>(index)].insert(sheet);
        }
      }
    }
  }
  std::vector<std::vector<TopoDS_Shape>> pieces(1);
  std::set<std::size_t> held; // the sheets that have their first piece
  for (const std::size_t k : piece_order(shells)) {
    std::set<std::size_t> sheets;
    for (TopExp_Explorer face(shells[k], TopAbs_FACE); face.More(); face.Next()) {
      const std::set<std::size_t>& of_face = from[static_cast<std::size_t>(all->face_index(face.Current()))];
      sheets.insert(of_face.begin(), of_face.end());
    }
    const bool first =
        pieces.front().empty() ||
        std::any_of(sheets.begin(), sheets.end(), [&held](std::size_t sheet) { return held.count(sheet) == 0; });
    held.insert(sheets.begin(), sheets.end());
    if (first) {
      pieces.front().push_back(shells[k]);
    } else {
      pieces.push_back({shells[k]});
    }
  }
  for (const std::vector<TopoDS_Shape>& piece : pieces) {
    const TopoDS_Shape shape = compound_or_single(piece);
    std::vector<Shape::NamedFace> named;
    for (const TopoDS_Shape& face : faces_in(shape)) {
      named.push_back({face, all->names_of_face(face)});
    }
    auto made = std::make_shared<Shape>(shape, named);
    made->set_open_edge_names(all->named_open_edges());
    if (valid) {
      made->set_checked_valid(true);
    }
    result.pieces.push_back(std::move(made));
  }
  return result;
}

} // namespace

SheetCut cut_sheet(const Shape& sheet, const Shape& tool) {
  // Where the split fails or its result is invalid, once more on the same
  // faces with their seams away from the tool, as the booleans do.
  return with_patches_turned_on_failure([&] { return cut_once(sheet, tool); },
                                        [&]() -> std::optional<SheetCut> {
                                          ShapePtr turned = seams_moved_from(sheet, tool);
                                          if (!turned) {
                                            turned = patches_turned_off_seams(sheet);
                                          }
                                          return turned ? std::optional<SheetCut>(cut_once(*turned, tool))
                                                        : std::nullopt;
                                        });
}

ShapePtr sheet_without(const Shape& before, const Shape& after) {
  const std::vector<ShapePtr> copies =
      working_copies({std::make_shared<Shape>(before), std::make_shared<Shape>(after)});
  BRepAlgoAPI_Cut cut;
  NCollection_List<TopoDS_Shape> arguments;
  arguments.Append(copies.front()->occt());
  NCollection_List<TopoDS_Shape> tools;
  tools.Append(copies.back()->occt());
  cut.SetArguments(arguments);
  cut.SetTools(tools);
  cut.SetNonDestructive(true);
  build(cut);
  if (!cut.IsDone() || cut.HasErrors()) {
    throw std::runtime_error("what the surface lost could not be worked out");
  }
  if (cut.Shape().IsNull() || !TopExp_Explorer(cut.Shape(), TopAbs_FACE).More()) {
    return nullptr;
  }
  FaceNamer namer(cut.Shape());
  namer.carry(cut, *copies.front());
  namer.finish();
  return namer.shape();
}

} // namespace mitcad::geometry::detail
