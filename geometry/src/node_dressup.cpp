// SPDX-License-Identifier: MIT
#include "node_dressup.hpp"

#include <algorithm>
#include <array>
#include <chrono>
#include <cmath>
#include <cstddef>
#include <cstdio>
#include <exception>
#include <map>
#include <memory>
#include <new>
#include <optional>
#include <sstream>
#include <string>
#include <utility>
#include <vector>

#include <BRepAdaptor_Curve.hxx>
#include <BRepAdaptor_Surface.hxx>
#include <BRepAlgoAPI_Common.hxx>
#include <BRepAlgoAPI_Cut.hxx>
#include <BRepAlgoAPI_Fuse.hxx>
#include <BRepBndLib.hxx>
#include <BRepBuilderAPI_MakeVertex.hxx>
#include <BRepCheck_Analyzer.hxx>
#include <BRepExtrema_DistShapeShape.hxx>
#include <BRepFilletAPI_MakeFillet.hxx>
#include <BRepGProp.hxx>
#include <BRepPrimAPI_MakeBox.hxx>
#include <BRepPrimAPI_MakeCylinder.hxx>
#include <BRepPrimAPI_MakeSphere.hxx>
#include <ElCLib.hxx>
#include <BRep_Tool.hxx>
#include <Bnd_Box.hxx>
#include <ChFi3d.hxx>
#include <GProp_GProps.hxx>
#include <GeomAPI_ProjectPointOnCurve.hxx>
#include <NCollection_IndexedDataMap.hxx>
#include <NCollection_List.hxx>
#include <Standard_Failure.hxx>
#include <TopExp.hxx>
#include <TopExp_Explorer.hxx>
#include <TopTools_ShapeMapHasher.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Vertex.hxx>
#include <gp_Ax2.hxx>
#include <gp_Cylinder.hxx>
#include <gp_Lin.hxx>
#include <gp_Pln.hxx>
#include <gp_Vec.hxx>

#include "blend.hpp"
#include "face_select.hpp"
#include "history.hpp"
#include "mitcad/geometry/boolean.hpp"
#include "mitcad/geometry/naming.hpp"
#include "util.hpp"

namespace mitcad::geometry::detail {

// (dressup.cpp: whether the dressups' trace lines are wanted, and one such
// line, mitcad#5148.)
bool chamfer_trace_on();
void trace_line(const std::string& line);

namespace {

// Relative tolerance of equal radii, crossing axes and points on surfaces.
constexpr double kSame = 1.0e-7;
// Axes closer than this to parallel (radians) do not cross.
constexpr double kAngle = 1.0e-3;
// The kernel's fuzzy value (mm) of the cut of a conic re-cut rounding by its
// rods (rounding_less_rods): a hundred times the kernel's own tolerance and
// two hundred times how far the re-cut surface lies off its sections, a
// thousandth of the import's geometric tolerance.
constexpr double kReweightedFuzzy = 1.0e-5;
// How far past a node's facet a rounding runs before it is cut, in radii:
// past where it meets the other roundings at the node, its end inside them
// and the third tube.
constexpr double kPastNode = 3.0;

using AncestorMap = NCollection_IndexedDataMap<TopoDS_Shape, NCollection_List<TopoDS_Shape>, TopTools_ShapeMapHasher>;

// With MITCAD_DRESSUP_TRACE: why the valleys' roundings through the nodes
// were not built, a "dressup-trace: tube node:" line on standard error
// (mitcad#5074: the weighted ones failed where the circular ones built,
// and nothing said which step refused). Null, for the caller to return.
std::nullptr_t refused(const std::string& why) {
  if (chamfer_trace_on()) {
    trace_line("tube node: " + why);
  }
  return nullptr;
}

// The solids of `shape` for the trace, each its volume and the size of its
// box ("12.5 mm3 in 3.1 x 0.2 x 4 mm; ..."): a valley's fill that comes out
// in pieces says which step split it and whether the pieces are slivers
// (mitcad#5074: a design's fill was four solids, and nothing said why).
std::string solids_traced(const TopoDS_Shape& shape) {
  std::string text;
  for (TopExp_Explorer it(shape, TopAbs_SOLID); it.More(); it.Next()) {
    GProp_GProps props;
    BRepGProp::VolumeProperties(it.Current(), props);
    Bnd_Box box;
    BRepBndLib::Add(it.Current(), box);
    double x0 = 0.0;
    double y0 = 0.0;
    double z0 = 0.0;
    double x1 = 0.0;
    double y1 = 0.0;
    double z1 = 0.0;
    if (!box.IsVoid()) {
      box.Get(x0, y0, z0, x1, y1, z1);
    }
    char line[160];
    std::snprintf(line, sizeof(line), "%s%.4g mm3 in %.4g x %.4g x %.4g mm", text.empty() ? "" : "; ",
                  props.Mass(), x1 - x0, y1 - y0, z1 - z0);
    text += line;
  }
  return text.empty() ? std::string("no solid") : text;
}

// The number of solids of `shape`.
int solid_count(const TopoDS_Shape& shape) {
  int solids = 0;
  for (TopExp_Explorer it(shape, TopAbs_SOLID); it.More(); it.Next()) {
    ++solids;
  }
  return solids;
}

// `rolled` less `rods`, the material a valley's rounding adds to its rods,
// cut with the kernel's fuzzy value `fuzzy` (none at 0); its warnings, one
// line, into `warnings` where given. Null where the cut fails. (The face
// and edge pairs on all cores, as the booleans of boolean.cpp are: the same
// result, mitcad#5777.)
TopoDS_Shape rods_cut(const TopoDS_Shape& rolled, const TopoDS_Shape& rods, double fuzzy, std::string* warnings) {
  NCollection_List<TopoDS_Shape> arguments;
  arguments.Append(rolled);
  NCollection_List<TopoDS_Shape> tools;
  tools.Append(rods);
  BRepAlgoAPI_Cut cut;
  cut.SetArguments(arguments);
  cut.SetTools(tools);
  if (fuzzy > 0.0) {
    cut.SetFuzzyValue(fuzzy);
  }
  cut.SetNonDestructive(true);
  cut.SetRunParallel(true);
  cut.Build();
  if (warnings != nullptr && cut.HasWarnings()) {
    std::ostringstream text;
    cut.DumpWarnings(text);
    std::string line = text.str();
    std::replace(line.begin(), line.end(), '\n', ' ');
    *warnings = line.substr(0, 400);
  }
  if (!cut.IsDone() || cut.HasErrors()) {
    return TopoDS_Shape();
  }
  return cut.Shape();
}

// `shape` less `tool` by the kernel's cut, its face and edge pairs on all
// cores; null where it fails.
TopoDS_Shape cut_of(const TopoDS_Shape& shape, const TopoDS_Shape& tool) {
  NCollection_List<TopoDS_Shape> arguments;
  arguments.Append(shape);
  NCollection_List<TopoDS_Shape> tools;
  tools.Append(tool);
  BRepAlgoAPI_Cut cut;
  cut.SetArguments(arguments);
  cut.SetTools(tools);
  cut.SetRunParallel(true);
  cut.Build();
  if (!cut.IsDone() || cut.HasErrors()) {
    return TopoDS_Shape();
  }
  return cut.Shape();
}

// With MITCAD_DRESSUP_TRACE: the time of the construction through the
// nodes at each of its steps, and the step it was at where an exception (a
// cancel, the item's time) left it (mitcad#5074: on a design the retry
// built the valleys' fills and then ran out of the item's time, and
// nothing said in which step).
class NodeSteps final {
public:
  explicit NodeSteps(bool on) : m_on(on && chamfer_trace_on()), m_exceptions(std::uncaught_exceptions()) {}
  NodeSteps(const NodeSteps&) = delete;
  NodeSteps& operator=(const NodeSteps&) = delete;
  ~NodeSteps() {
    if (!m_on || std::uncaught_exceptions() <= m_exceptions) {
      return;
    }
    try {
      trace_line("tube node: left by an exception at " + m_step + ", " + elapsed());
    } catch (...) {
      // (Nothing to say then: the exception goes on.)
    }
  }
  void at(const std::string& step) {
    m_step = step;
    if (m_on) {
      trace_line("tube node: " + step + ", " + elapsed());
    }
  }

private:
  std::string elapsed() const {
    const auto ms =
        std::chrono::duration_cast<std::chrono::milliseconds>(std::chrono::steady_clock::now() - m_start).count();
    return std::to_string(ms) + " ms from the start";
  }
  bool m_on;
  int m_exceptions;
  std::chrono::steady_clock::time_point m_start = std::chrono::steady_clock::now();
  std::string m_step = "the start";
};

// Where the rounding is cut at one end of its edge: by `plane`, keeping the
// side of the edge; on the body's plane `face` at a far end, -1 past a
// node.
struct EndCut {
  gp_Pln plane;
  int face = -1;
  // At a node, the other tubes round its facet: the rounding keeps out of
  // them (inside a tube it adds nothing, and past the node a tube's bore
  // may lie there).
  std::vector<gp_Cylinder> others;
  gp_Pnt at; // the facet's vertex the edge ends at
};

// A valley: its edges (a chain where the booleans split its curve) and
// its rounding's radius.
struct Valley {
  int edge = -1;            // its first edge
  std::vector<int> pieces;  // all of them
  double radius = 0.0;
  double weight = 1.0;      // the tangency weight, 1 for the rolling ball
  std::array<gp_Cylinder, 2> cylinders;
  gp_Pnt crossing; // of the two axes
  gp_Pnt middle;   // of the edge
  std::array<EndCut, 2> ends;
};

// A face's cylinder whose material lies inside it (a tube's outside).
std::optional<gp_Cylinder> convex_cylinder(const TopoDS_Face& face) {
  const BRepAdaptor_Surface surface(face, false);
  if (surface.GetType() != GeomAbs_Cylinder) {
    return std::nullopt;
  }
  const gp_Cylinder cylinder = surface.Cylinder();
  // (The surface's normal points away from the axis for a direct frame.)
  const bool outward = cylinder.Position().Direct() == (face.Orientation() == TopAbs_FORWARD);
  if (!outward) {
    return std::nullopt;
  }
  return cylinder;
}

double axis_distance(const gp_Cylinder& cylinder, const gp_Pnt& p) {
  return gp_Lin(cylinder.Axis()).Distance(p);
}

// The faces of the body at a vertex, each once.
std::vector<TopoDS_Shape> faces_at(const AncestorMap& vertex_faces, const TopoDS_Shape& vertex) {
  std::vector<TopoDS_Shape> faces;
  if (!vertex_faces.Contains(vertex)) {
    return faces;
  }
  for (const TopoDS_Shape& f : vertex_faces.FindFromKey(vertex)) {
    if (std::none_of(faces.begin(), faces.end(), [&](const TopoDS_Shape& g) { return g.IsSame(f); })) {
      faces.push_back(f);
    }
  }
  return faces;
}

// The edge's valley: two convex cylinders of one radius whose axes cross,
// the edge concave between them; its ends not yet set.
std::optional<Valley> valley_of(const Shape& body, const EdgeFaces& edge_faces, const NodeEdge& item) {
  const std::vector<int> faces = edge_faces.at(item.edge);
  if (faces.size() != 2 || faces[0] == faces[1] || !(item.radius > 0.0)) {
    return std::nullopt;
  }
  Valley valley;
  valley.edge = item.edge;
  valley.pieces = {item.edge};
  valley.radius = item.radius;
  valley.weight = item.weight;
  for (std::size_t i = 0; i < 2; ++i) {
    const std::optional<gp_Cylinder> cylinder = convex_cylinder(body.face(faces[i]));
    if (!cylinder) {
      return std::nullopt;
    }
    valley.cylinders[i] = *cylinder;
  }
  const gp_Cylinder& c0 = valley.cylinders[0];
  const gp_Cylinder& c1 = valley.cylinders[1];
  const double r = c0.Radius();
  const double tolerance = kSame * std::max(1.0, r);
  if (std::abs(c1.Radius() - r) > tolerance) {
    return std::nullopt;
  }
  const gp_Dir d0 = c0.Axis().Direction();
  const gp_Dir d1 = c1.Axis().Direction();
  const gp_Vec normal = gp_Vec(d0).Crossed(gp_Vec(d1));
  if (normal.Magnitude() < std::sin(kAngle)) {
    return std::nullopt;
  }
  const gp_Pnt p0 = c0.Axis().Location();
  const gp_Pnt p1 = c1.Axis().Location();
  const gp_Vec between(p0, p1);
  if (std::abs(between.Dot(normal)) / normal.Magnitude() > tolerance) {
    return std::nullopt;
  }
  // (Where the axes cross: on axis 0 at the parameter that meets axis 1.)
  const gp_Vec n1 = gp_Vec(d1).Crossed(normal);
  const double t0 = between.Dot(n1) / gp_Vec(d0).Dot(n1);
  valley.crossing = p0.Translated(gp_Vec(d0) * t0);
  const BRepAdaptor_Curve curve(body.edge(item.edge));
  valley.middle = curve.Value(0.5 * (curve.FirstParameter() + curve.LastParameter()));
  for (const gp_Cylinder& c : valley.cylinders) {
    if (std::abs(axis_distance(c, valley.middle) - r) > 10.0 * tolerance) {
      return std::nullopt;
    }
  }
  // Concave: the two tubes joined there.
  if (ChFi3d::DefineConnectType(body.edge(item.edge), body.face(faces[0]), body.face(faces[1]), 1.0e-4, false) !=
      ChFiDS_Concave) {
    return std::nullopt;
  }
  return valley;
}

// The direction of the edge at its end `e` (0 first, 1 last, as the edge
// is oriented), pointing out of the edge.
gp_Dir leaving(const TopoDS_Edge& edge, int e) {
  const BRepAdaptor_Curve curve(edge);
  gp_Pnt p;
  gp_Vec d;
  const bool first = (e == 0) == (edge.Orientation() != TopAbs_REVERSED);
  curve.D1(first ? curve.FirstParameter() : curve.LastParameter(), p, d);
  return first ? gp_Dir(d.Reversed()) : gp_Dir(d);
}

// The rods' rounding `rounded` (OCCT's rolling ball along their edge
// `along`) re-cut with the conic of the valley's weight (reweight_blends,
// mitcad#5074): each cross-section the conic through the ball's contact
// points, tangent to both cylinders, its ends in the planes that cut the
// rods. For that the rods and their rounding are named here: each rod's
// cylinder after its tube, the rounding after the edge, the planes as ends.
// Null where the conic cannot be built.
TopoDS_Shape conic_rounding(const Valley& valley, const TopoDS_Shape& rods, const TopoDS_Edge& along,
                            const TopoDS_Shape& rounded) {
  const std::string feature = "N";
  const std::string ends = face_name(feature, "end");
  const auto named = [&](const TopoDS_Shape& shape, const std::string& blend) {
    std::vector<Shape::NamedFace> faces;
    for (TopExp_Explorer it(shape, TopAbs_FACE); it.More(); it.Next()) {
      const TopoDS_Face& face = TopoDS::Face(it.Current());
      const BRepAdaptor_Surface surface(face, false);
      std::string name = ends;
      if (surface.GetType() == GeomAbs_Cylinder) {
        const gp_Dir d = surface.Cylinder().Axis().Direction();
        for (std::size_t i = 0; i < 2; ++i) {
          if (d.IsParallel(valley.cylinders[i].Axis().Direction(), kAngle)) {
            name = face_name(feature, "tube", std::to_string(i));
          }
        }
      } else if (surface.GetType() != GeomAbs_Plane) {
        name = blend;
      }
      faces.push_back({face, NameList{name}});
    }
    return std::make_shared<Shape>(shape, faces);
  };
  try {
    const ShapePtr tubes = named(rods, ends);
    const int index = tubes->edge_index(along);
    if (index < 0 || tubes->edge_name(index).empty()) {
      refused("the rods' valley edge has no name for the conic's re-cut");
      return TopoDS_Shape();
    }
    const std::string edge = tubes->edge_name(index);
    const ShapePtr rolled = named(rounded, face_name(feature, "fillet", edge));
    BlendSection section;
    section.weight = valley.weight;
    const std::map<std::string, BlendSection> sections{{edge, section}};
    // (Over the walk's own knots: the cut by the rods and the joins after it
    // intersect this surface, mitcad#6082.)
    return reweight_blends(feature, *tubes, *rolled, sections, nullptr, true)->occt();
  } catch (const Standard_Failure& error) {
    refused(std::string("the conic's re-cut of a valley failed: ") + error.what());
    return TopoDS_Shape();
  } catch (const std::bad_alloc&) {
    throw;
  } catch (const std::exception& error) {
    refused(std::string("the conic's re-cut of a valley failed: ") + error.what());
    return TopoDS_Shape();
  }
}

// The material between the ball and the valley's two cylinders, along the
// valley between its end cuts: OCCT's rounding of the valley edge of the
// two tubes (as solid rods, cut where the rounding ends), less the rods; a
// weighted valley's rounding re-cut with its conic first (conic_rounding).
// Its rounding is named `name` (its edges' roundings), its face on a far
// end's plane that plane's names, its other faces `other`. Null where it
// cannot be built. Its steps are marked in `steps` (mitcad#5777), and
// `taken` gets the fuzzy value its cut by its rods took (0 for the exact
// cut): its faces on the rods lie on them only within that value.
ShapePtr fill_of(const Shape& body, const Valley& valley, double reach, const NameList& name,
                 const std::string& other, NodeSteps& steps, double& taken) {
  taken = 0.0;
  TopoDS_Shape rods;
  {
    std::array<TopoDS_Shape, 2> rod;
    for (std::size_t i = 0; i < 2; ++i) {
      const gp_Cylinder& c = valley.cylinders[i];
      const gp_Dir d = c.Axis().Direction();
      const gp_Pnt start = valley.crossing.Translated(gp_Vec(d) * -reach);
      // (Its seam on the far side from the valley, off the rounding.)
      const gp_Lin axis(c.Axis());
      const gp_Pnt foot = ElCLib::Value(ElCLib::Parameter(axis, valley.middle), axis);
      rod[i] = BRepPrimAPI_MakeCylinder(gp_Ax2(start, d, gp_Dir(gp_Vec(valley.middle, foot))), c.Radius(), 2.0 * reach)
                   .Shape();
    }
    BRepAlgoAPI_Fuse fuse(rod[0], rod[1]);
    if (!fuse.IsDone() || fuse.HasErrors()) {
      return refused("a valley's two rods were not joined");
    }
    rods = fuse.Shape();
  }
  for (const EndCut& end : valley.ends) {
    // A box past the cut, away from the edge.
    gp_Dir outward = end.plane.Axis().Direction();
    if (gp_Vec(end.plane.Location(), valley.middle).Dot(gp_Vec(outward)) > 0.0) {
      outward.Reverse();
    }
    const gp_Ax2 frame(end.plane.Location(), outward);
    const double size = 4.0 * reach;
    const gp_Pnt corner = end.plane.Location().Translated(gp_Vec(frame.XDirection()) * -size +
                                                          gp_Vec(frame.YDirection()) * -size);
    const TopoDS_Shape box =
        BRepPrimAPI_MakeBox(gp_Ax2(corner, outward, frame.XDirection()), 2.0 * size, 2.0 * size, size).Shape();
    BRepAlgoAPI_Cut cut(rods, box);
    if (!cut.IsDone() || cut.HasErrors()) {
      return refused("a valley's rods were not cut at its end");
    }
    rods = cut.Shape();
  }
  // The rods' edge along the valley, through the body's edge.
  const double tolerance = 1.0e-6 * std::max(1.0, valley.cylinders[0].Radius());
  TopoDS_Edge along;
  for (TopExp_Explorer it(rods, TopAbs_EDGE); it.More() && along.IsNull(); it.Next()) {
    const TopoDS_Edge& e = TopoDS::Edge(it.Current());
    double f = 0.0;
    double l = 0.0;
    const occ::handle<Geom_Curve> c = BRep_Tool::Curve(e, f, l);
    if (c.IsNull()) {
      continue;
    }
    GeomAPI_ProjectPointOnCurve projection(valley.middle, c, f, l);
    if (projection.NbPoints() > 0 && projection.LowerDistance() <= tolerance) {
      along = e;
    }
  }
  if (along.IsNull()) {
    return refused("the rods have no edge along the valley");
  }
  steps.at("its rods' rolling ball");
  BRepFilletAPI_MakeFillet rounding(rods);
  ride_as_asked(rounding);
  rounding.Add(valley.radius, along);
  // (In the cancel request's range: a cancel stops the build inside,
  // mitcad#5210.)
  build(rounding);
  if (!rounding.IsDone()) {
    return refused("the rolling ball of a valley's two rods failed");
  }
  TopoDS_Shape rolled = rounding.Shape();
  const bool traced = chamfer_trace_on();
  if (traced && valley.weight != 1.0) {
    refused("a valley's two rods rounded by the rolling ball: " + solids_traced(rolled));
  }
  if (valley.weight != 1.0) {
    steps.at("its conic re-cut");
    rolled = conic_rounding(valley, rods, along, rolled);
    if (rolled.IsNull()) {
      return nullptr;
    }
    if (traced) {
      refused("the rods' rounding re-cut with the conic: " + solids_traced(rolled));
    }
  }
  steps.at("its cut by its rods");
  const RoundingLessRods cut = rounding_less_rods(rolled, rods, valley.weight != 1.0);
  TopoDS_Shape kept = cut.fill;
  if (kept.IsNull()) {
    return refused("a valley's rounding less its rods was not cut");
  }
  taken = cut.fuzzy;
  if (traced && valley.weight != 1.0) {
    char line[160];
    std::snprintf(line, sizeof(line), "a valley's fill, cut by its rods with the fuzzy value of %.3g mm: ", taken);
    refused(line + solids_traced(kept));
  }
  const int before_tubes = solid_count(kept);
  if (traced && before_tubes != 1) {
    refused("a valley's rounding less its rods is in pieces: " + solids_traced(kept));
  }
  steps.at("its cut by the third tubes");
  for (const EndCut& end : valley.ends) {
    for (const gp_Cylinder& c : end.others) {
      const gp_Lin axis(c.Axis());
      const gp_Pnt nearest = ElCLib::Value(ElCLib::Parameter(axis, valley.crossing), axis);
      const gp_Dir d = c.Axis().Direction();
      const TopoDS_Shape rod =
          BRepPrimAPI_MakeCylinder(gp_Ax2(nearest.Translated(gp_Vec(d) * -reach), d), c.Radius(), 2.0 * reach).Shape();
      // (Only about the node: the tube may not run on along its whole axis.)
      const TopoDS_Shape ball = BRepPrimAPI_MakeSphere(end.at, (kPastNode + 2.0) * valley.radius).Shape();
      BRepAlgoAPI_Common local(rod, ball);
      if (!local.IsDone() || local.HasErrors()) {
        return refused("a third tube's rod about the node was not made");
      }
      const TopoDS_Shape out = cut_of(kept, local.Shape());
      if (out.IsNull()) {
        return refused("a valley's fill was not cut by a third tube");
      }
      kept = out;
    }
  }
  // A third tube narrower than the rounding's run past the node cuts
  // through the fill: the piece beyond it lies past where the valley's
  // edge ends, between the rods' continuations, not along the valley. The
  // fill is the piece along the valley's edge (its apex edge is the rods'
  // edge through the valley's middle); the pieces the third tubes cut off
  // are not part of it (mitcad#5074: a design's fill came out in four
  // solids where its tubes meet at a node narrower than the radius).
  if (before_tubes == 1 && solid_count(kept) > 1) {
    const TopoDS_Vertex middle = BRepBuilderAPI_MakeVertex(valley.middle).Vertex();
    const double touching = 1.0e-4 * std::max(1.0, valley.radius);
    TopoDS_Shape along_valley;
    int touching_pieces = 0;
    for (TopExp_Explorer it(kept, TopAbs_SOLID); it.More(); it.Next()) {
      BRepExtrema_DistShapeShape distance(middle, it.Current());
      if (distance.IsDone() && distance.Value() <= touching) {
        along_valley = it.Current();
        ++touching_pieces;
      }
    }
    if (traced) {
      refused("a valley's fill cut by the third tubes into " + std::to_string(solid_count(kept)) +
              " solids, " + std::to_string(touching_pieces) + " along the valley: " + solids_traced(kept));
    }
    if (touching_pieces == 1) {
      kept = along_valley;
    }
  }
  const int solids = solid_count(kept);
  if (solids != 1) {
    return refused("a valley's fill is " + std::to_string(solids) + " solids, not one" +
                   (traced ? " (" + std::to_string(valley.ends[0].others.size() + valley.ends[1].others.size()) +
                                 " other tubes cut it at the nodes): " + solids_traced(kept)
                           : std::string()));
  }
  std::vector<Shape::NamedFace> faces;
  int rounded = 0;
  for (TopExp_Explorer it(kept, TopAbs_FACE); it.More(); it.Next()) {
    const TopoDS_Face& face = TopoDS::Face(it.Current());
    const BRepAdaptor_Surface surface(face, false);
    NameList names{other};
    if (surface.GetType() == GeomAbs_Plane) {
      const gp_Pln plane = surface.Plane();
      for (const EndCut& end : valley.ends) {
        if (end.face >= 0 && plane.Axis().Direction().IsParallel(end.plane.Axis().Direction(), kAngle) &&
            end.plane.Distance(plane.Location()) <= tolerance) {
          names = body.face_names(end.face);
        }
      }
    } else if (surface.GetType() != GeomAbs_Cylinder) {
      names = name;
      ++rounded;
    }
    faces.push_back({face, names});
  }
  if (rounded == 0) {
    return refused("a valley's fill has no rounded face");
  }
  return std::make_shared<Shape>(kept, faces);
}

} // namespace

RoundingLessRods rounding_less_rods(const TopoDS_Shape& rolled, const TopoDS_Shape& rods, bool reweighted) {
  // The rounding's faces touch the rods' cylinders along its contact lines,
  // tangent to them, and a conic re-cut's surface lies within some 5e-8 mm
  // of its sections, not on them: how far from a contact line the two
  // surfaces are taken to part is decided there by the last digits of the
  // operands. The kernel's cut without a fuzzy value then acquires
  // self-intersections and comes out by chance as no solid, as two, or as
  // one of another volume. In geometry.fillet_tube_node one valley gave
  // 85.51 mm3 and a piece of negative volume, its mirror image 87.26 mm3
  // and the rods again, where a fuzzy value of 1e-5 mm gave 83.33 mm3 for
  // both (mitcad#6578: poles 1e-12 off in the curves of the body before it
  // turned a design's cut from no solid into one, and the fills' exact join
  // to the body then left two of their faces on the rods). So a re-cut
  // rounding is always cut with kReweightedFuzzy. The rolling ball's own
  // rounding is cut as it is.
  //
  // Where that does not make one solid, it is made with the kernel's fuzzy
  // values up to 1 micrometre, far within the import's geometric tolerance
  // (0.01 mm, mitcad#224; mitcad#5074). (mitcad#5777: a cut glued by the
  // kernel's gluing of shifted shapes, which takes the contact lines as
  // they are, made fills of the same volume three times faster and their
  // join ten times faster on a design, but their join to the body then
  // failed: it left a seam edge of a tube on its own, the faces tangent
  // there.)
  const bool traced = chamfer_trace_on();
  RoundingLessRods made;
  const double start = reweighted ? kReweightedFuzzy : 0.0;
  std::string warnings;
  made.fill = rods_cut(rolled, rods, start, traced ? &warnings : nullptr);
  made.fuzzy = start;
  if (made.fill.IsNull() || solid_count(made.fill) == 1) {
    return made;
  }
  if (traced) {
    refused("a valley's rounding less its rods, cut " +
            std::string(reweighted ? "with a fuzzy value of 1e-5 mm" : "as it is") + ": " + solids_traced(made.fill) +
            "; the rounding " + (BRepCheck_Analyzer(rolled, true, true).IsValid() ? "valid" : "not valid") +
            (warnings.empty() ? std::string() : "; the cut's warnings: " + warnings));
  }
  const std::array<std::pair<double, const char*>, 3> fuzzy{
      {{1.0e-5, "1e-5"}, {1.0e-4, "1e-4"}, {1.0e-3, "1e-3"}}};
  for (const auto& [value, text] : fuzzy) {
    if (value <= start) {
      continue;
    }
    warnings.clear();
    const TopoDS_Shape again = rods_cut(rolled, rods, value, traced ? &warnings : nullptr);
    const int count = again.IsNull() ? 0 : solid_count(again);
    if (traced) {
      refused(std::string("a valley's rounding less its rods, cut with a fuzzy value of ") + text + " mm: " +
              (again.IsNull() ? std::string("not cut") : solids_traced(again)) +
              (warnings.empty() ? std::string() : "; the cut's warnings: " + warnings));
    }
    if (count == 1) {
      made.fill = again;
      made.fuzzy = value;
      break;
    }
  }
  return made;
}

ShapePtr node_fillet(const std::string& feature, const Shape& body, const std::vector<NodeEdge>& edges) {
  // (Traced from the start for weighted roundings only: the circular ones
  // come here after every failed fillet, mostly not of tubes.)
  const bool weighted =
      std::any_of(edges.begin(), edges.end(), [](const NodeEdge& item) { return item.weight != 1.0; });
  if (weighted) {
    refused("weighted roundings of " + std::to_string(edges.size()) + " edges tried as valleys of tubes");
  }
  NodeSteps steps(weighted);
  if (edges.size() < 3) {
    return weighted ? refused("fewer than three edges") : nullptr;
  }
  const EdgeFaces edge_faces(body);
  AncestorMap vertex_faces;
  TopExp::MapShapesAndAncestors(body.occt(), TopAbs_VERTEX, TopAbs_FACE, vertex_faces);
  std::vector<Valley> valleys;
  // The edges ending at each vertex.
  AncestorMap vertex_edges;
  for (const NodeEdge& item : edges) {
    std::optional<Valley> valley = valley_of(body, edge_faces, item);
    if (!valley || body.edge_name(item.edge).empty()) {
      return weighted ? refused("an edge is not a valley between two tubes of one radius") : nullptr;
    }
    valleys.push_back(std::move(*valley));
    TopoDS_Vertex v0;
    TopoDS_Vertex v1;
    TopExp::Vertices(body.edge(item.edge), v0, v1);
    if (v0.IsNull() || v1.IsNull() || v0.IsSame(v1)) {
      return nullptr;
    }
    for (const TopoDS_Vertex& v : {v0, v1}) {
      if (!vertex_edges.Contains(v)) {
        vertex_edges.Add(v, NCollection_List<TopoDS_Shape>());
      }
      vertex_edges.ChangeFromKey(v).Append(body.edge(item.edge));
    }
  }
  // A node's facet: a face all of whose vertices end exactly one edge of
  // the set, none of its own edges in it.
  const auto facet = [&](const TopoDS_Shape& face) {
    for (TopExp_Explorer it(face, TopAbs_VERTEX); it.More(); it.Next()) {
      if (!vertex_edges.Contains(it.Current()) || vertex_edges.FindFromKey(it.Current()).Extent() != 1) {
        return false;
      }
    }
    for (TopExp_Explorer it(face, TopAbs_EDGE); it.More(); it.Next()) {
      const int index = body.edge_index(it.Current());
      if (std::any_of(edges.begin(), edges.end(), [&](const NodeEdge& item) { return item.edge == index; })) {
        return false;
      }
    }
    return true;
  };
  Bnd_Box box;
  BRepBndLib::Add(body.occt(), box);
  if (box.IsVoid()) {
    return nullptr;
  }
  const double reach = 2.0 * std::sqrt(box.SquareExtent());
  // Edges of one valley that the booleans split: two edges of the set
  // between the same two faces, meeting at a vertex of those faces alone,
  // are one valley.
  for (bool joined = true; joined;) {
    joined = false;
    for (std::size_t i = 0; i < valleys.size() && !joined; ++i) {
      for (std::size_t j = i + 1; j < valleys.size() && !joined; ++j) {
        std::vector<int> fi = edge_faces.at(valleys[i].edge);
        std::vector<int> fj = edge_faces.at(valleys[j].edge);
        std::sort(fi.begin(), fi.end());
        std::sort(fj.begin(), fj.end());
        if (fi != fj) {
          continue;
        }
        for (const int a : valleys[i].pieces) {
          for (const int b : valleys[j].pieces) {
            TopoDS_Vertex a0;
            TopoDS_Vertex a1;
            TopoDS_Vertex b0;
            TopoDS_Vertex b1;
            TopExp::Vertices(body.edge(a), a0, a1);
            TopExp::Vertices(body.edge(b), b0, b1);
            for (const TopoDS_Vertex& v : {a0, a1}) {
              if (joined || !(v.IsSame(b0) || v.IsSame(b1)) || vertex_edges.FindFromKey(v).Extent() != 2) {
                continue;
              }
              const std::vector<TopoDS_Shape> round = faces_at(vertex_faces, v);
              joined = round.size() == 2;
            }
          }
        }
        if (joined && valleys[i].weight != valleys[j].weight) {
          return refused("two pieces of one valley have different weights");
        }
        if (joined) {
          valleys[i].pieces.insert(valleys[i].pieces.end(), valleys[j].pieces.begin(), valleys[j].pieces.end());
          valleys.erase(valleys.begin() + static_cast<std::ptrdiff_t>(j));
        }
      }
    }
  }
  int nodes = 0;
  for (Valley& valley : valleys) {
    // The chain's ends: its edges' vertices that end one of them only.
    std::vector<std::pair<TopoDS_Vertex, gp_Dir>> chain_ends;
    for (const int piece : valley.pieces) {
      const TopoDS_Edge& edge = body.edge(piece);
      for (int e = 0; e < 2; ++e) {
        const TopoDS_Vertex vertex = e == 0 ? TopExp::FirstVertex(edge, true) : TopExp::LastVertex(edge, true);
        int count = 0;
        for (const int other_piece : valley.pieces) {
          TopoDS_Vertex v0;
          TopoDS_Vertex v1;
          TopExp::Vertices(body.edge(other_piece), v0, v1);
          count += (vertex.IsSame(v0) ? 1 : 0) + (vertex.IsSame(v1) ? 1 : 0);
        }
        if (count == 1) {
          chain_ends.emplace_back(vertex, leaving(edge, e));
        }
      }
    }
    if (chain_ends.size() != 2) {
      return weighted ? refused("a valley's chain does not have two ends") : nullptr;
    }
    for (int e = 0; e < 2; ++e) {
      const TopoDS_Vertex& vertex = chain_ends[static_cast<std::size_t>(e)].first;
      std::vector<TopoDS_Shape> third;
      for (const TopoDS_Shape& f : faces_at(vertex_faces, vertex)) {
        const int index = body.face_index(f);
        const std::vector<int> own = edge_faces.at(valley.edge);
        if (std::find(own.begin(), own.end(), index) == own.end()) {
          third.push_back(f);
        }
      }
      if (third.size() != 1) {
        return weighted ? refused("a valley ends where " + std::to_string(third.size()) + " other faces meet, not one")
                        : nullptr;
      }
      EndCut& end = valley.ends[static_cast<std::size_t>(e)];
      const gp_Pnt at = BRep_Tool::Pnt(vertex);
      if (facet(third.front())) {
        // Past the node: square to the edge, the rounding's reach on.
        const gp_Dir& out = chain_ends[static_cast<std::size_t>(e)].second;
        end.plane = gp_Pln(at.Translated(gp_Vec(out) * (kPastNode * valley.radius)), out);
        end.face = -1;
        end.at = at;
        const std::vector<int> own = edge_faces.at(valley.edge);
        for (TopExp_Explorer it(third.front(), TopAbs_EDGE); it.More(); it.Next()) {
          for (const int f : edge_faces.at(body.edge_index(it.Current()))) {
            if (std::find(own.begin(), own.end(), f) != own.end() || body.face(f).IsSame(third.front())) {
              continue;
            }
            const std::optional<gp_Cylinder> c = convex_cylinder(body.face(f));
            if (!c) {
              return weighted ? refused("a node's facet borders a face that is not a tube") : nullptr;
            }
            end.others.push_back(*c);
          }
        }
        if (end.others.empty()) {
          return weighted ? refused("a node's facet borders no other tube") : nullptr;
        }
        ++nodes;
        continue;
      }
      if (vertex_edges.FindFromKey(vertex).Extent() != 1) {
        return weighted ? refused("a valley's far end is shared with another edge") : nullptr;
      }
      const BRepAdaptor_Surface surface(TopoDS::Face(third.front()), false);
      if (surface.GetType() != GeomAbs_Plane) {
        return weighted ? refused("a valley's far end is not on a plane") : nullptr;
      }
      end.plane = surface.Plane();
      end.face = body.face_index(third.front());
    }
  }
  if (nodes == 0) {
    return weighted ? refused("no valley ends at a node's facet") : nullptr;
  }
  // The fills joined first, then joined to the body at once.
  const std::string other = face_name(feature, "node");
  std::vector<ShapePtr> fills;
  NCollection_List<TopoDS_Shape> first;
  NCollection_List<TopoDS_Shape> rest;
  // The largest fuzzy value a fill's cut by its rods took (fill_of).
  double fills_fuzzy = 0.0;
  for (const Valley& valley : valleys) {
    ShapePtr fill;
    double fill_fuzzy = 0.0;
    try {
      NameList names;
      for (const int piece : valley.pieces) {
        names.push_back(face_name(feature, "fillet", body.edge_name(piece)));
      }
      if (weighted) {
        char line[160];
        std::snprintf(line, sizeof(line), "a valley of %zu edges, radius %.6g, weight %.6g, its ends %s and %s",
                      valley.pieces.size(), valley.radius, valley.weight,
                      valley.ends[0].face < 0 ? "past a node" : "on a plane",
                      valley.ends[1].face < 0 ? "past a node" : "on a plane");
        refused(line);
        steps.at("a valley's fill (" + std::to_string(fills.size() + 1) + " of " + std::to_string(valleys.size()) +
                 ")");
      }
      fill = fill_of(body, valley, reach, names, other, steps, fill_fuzzy);
    } catch (const Standard_Failure& error) {
      fill = refused(std::string("a valley's fill failed: ") + error.what());
    }
    if (!fill) {
      return nullptr;
    }
    fills_fuzzy = std::max(fills_fuzzy, fill_fuzzy);
    (fills.empty() ? first : rest).Append(fill->occt());
    fills.push_back(std::move(fill));
  }
  steps.at("the fills joined");
  BRepAlgoAPI_Fuse fuse;
  fuse.SetArguments(first);
  fuse.SetTools(rest);
  // (On all cores, as the booleans of boolean.cpp: the same result,
  // mitcad#5777.)
  fuse.SetRunParallel(true);
  fuse.Build();
  if (!fuse.IsDone() || fuse.HasErrors()) {
    return refused("the valleys' fills were not joined");
  }
  FaceNamer namer(fuse.Shape());
  for (const ShapePtr& fill : fills) {
    namer.carry(fuse, *fill);
  }
  namer.finish();
  const ShapePtr tool = namer.shape();
  steps.at("the fills joined to the body");
  // (mitcad#5777) A fill cut by its rods with a fuzzy value has its faces on
  // the rods, which are the body's tubes, only within that value: the
  // exact join of the fills with the body works those faces out only to
  // the kernel's tolerance. On a design it lost volume, the retry made the
  // join with the fill's fuzzy value of 1e-5 mm, the merge after it broke
  // the result and the join was made a third time without the merge: three
  // runs of the kernel's union, 7.4 s of the rounding's 16.8 s in
  // bundle-dev-1163 (29 of 52 s in another slot of the same check), the
  // third run's result kept. The join starts where that came to
  // (fuzzy_first_join): with the largest fuzzy value a fill's cut took, without
  // the merge, the same run and the same result. (Every
  // weighted valley's cut takes one, mitcad#6578; the rolling ball's fills
  // cut exactly are joined exactly.)
  if (weighted && fills_fuzzy > 0.0) {
    char line[160];
    std::snprintf(line, sizeof(line),
                  "the fills joined to the body with the fuzzy value of %.3g mm a fill's cut by its rods took",
                  fills_fuzzy);
    refused(line);
  }
  const BooleanResult made =
      fills_fuzzy > 0.0 ? fuzzy_first_join(body, *tool, fills_fuzzy) : boolean(BooleanOp::Join, {&body}, *tool);
  if (made.pieces.size() != 1 || made.touched.empty() || !made.touched.front()) {
    return refused("the valleys' fills joined to the body are " + std::to_string(made.pieces.size()) +
                   " pieces, not one");
  }
  const ShapePtr result = made.pieces.front().shape;
  steps.at("the result checked");
  // The fills' faces on the rods and past the nodes lie inside the body or
  // the other fills: none is left; every rounding is.
  int left = 0;
  for (int f = 0; f < result->face_count(); ++f) {
    left += face_matches(result->face_names(f), other) ? 1 : 0;
  }
  if (left > 0) {
    return refused(std::to_string(left) + " faces of the fills on their rods or past the nodes are left");
  }
  for (const NodeEdge& item : edges) {
    const std::string name = face_name(feature, "fillet", body.edge_name(item.edge));
    bool held = false;
    for (int f = 0; f < result->face_count() && !held; ++f) {
      held = face_matches(result->face_names(f), name);
    }
    if (!held) {
      return refused("a valley's rounding is not left in the result");
    }
  }
  if (!BRepCheck_Analyzer(result->occt(), true, true).IsValid()) {
    return refused("the result with the valleys' roundings is not valid");
  }
  steps.at("the valleys' roundings built");
  return result;
}

} // namespace mitcad::geometry::detail
