// SPDX-License-Identifier: MIT
#include "ending_roundings.hpp"

#include <algorithm>
#include <array>
#include <cmath>
#include <cstddef>
#include <optional>
#include <sstream>
#include <stdexcept>
#include <string>
#include <utility>
#include <vector>

#include <BRepAdaptor_Curve.hxx>
#include <BRepAlgoAPI_Cut.hxx>
#include <BRepAlgoAPI_Defeaturing.hxx>
#include <BRepCheck_Analyzer.hxx>
#include <BRepTools_History.hxx>
#include <BRep_Tool.hxx>
#include <ChFi3d.hxx>
#include <NCollection_IndexedDataMap.hxx>
#include <NCollection_List.hxx>
#include <Precision.hxx>
#include <Standard_ErrorHandler.hxx>
#include <Standard_Failure.hxx>
#include <TopExp.hxx>
#include <TopExp_Explorer.hxx>
#include <TopTools_ShapeMapHasher.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Edge.hxx>
#include <TopoDS_Face.hxx>
#include <TopoDS_Vertex.hxx>
#include <gp_Dir.hxx>
#include <gp_Pnt.hxx>

#include "face_select.hpp"
#include "history.hpp"
#include "measured_distance.hpp"
#include "mitcad/geometry/cancel.hpp"
#include "util.hpp"

namespace mitcad::geometry::detail {
namespace {

using ShapeList = NCollection_List<TopoDS_Shape>;
using EdgesAt = NCollection_IndexedDataMap<TopoDS_Shape, ShapeList, TopTools_ShapeMapHasher>;

// Where a face's normal is taken along an edge that ends at the point the
// face narrows to: this far into the edge (relative), where the surface
// still has a normal.
constexpr double kBesidePoint = 1.0e-3;
// How far (radians) a face's normal turns between its two edges at a vertex
// where it narrows to the end of a sharp edge there, at least, and in every
// other face at that vertex at most: an edge a rounding is asked for turns
// further than the first, a face's normal is one at a vertex but for the
// thousandth of the edges above.
constexpr double kTurned = 0.1;
// Up to this angle (radians) between their normals, at a tenth, the middle
// and nine tenths of an edge, two faces count as tangent there: the
// kernel's corner faces are laid against their neighbours only nearly so.
// (A corner face of a 3 mm rounding meets the bend beside it at 5.6
// degrees and the rounding below it at 1.8, another of the same body its
// neighbour at 7.2; is_smooth's thousandth of a radian found no rounding
// there.) What the faces are is told by the point the sharp edge ends in,
// and what is built from them is checked.
constexpr double kNearlyTangent = 0.2;
// The most faces an earlier rounding is followed over from the point.
constexpr std::size_t kMostFaces = 8;

bool holds(const std::vector<int>& list, int item) { return std::find(list.begin(), list.end(), item) != list.end(); }

void add_once(std::vector<int>& list, int item) {
  if (!holds(list, item)) {
    list.push_back(item);
  }
}

bool ends_at(const TopoDS_Edge& edge, const TopoDS_Vertex& vertex) {
  TopoDS_Vertex first;
  TopoDS_Vertex last;
  TopExp::Vertices(edge, first, last);
  return (!first.IsNull() && first.IsSame(vertex)) || (!last.IsNull() && last.IsSame(vertex));
}

bool meet(const TopoDS_Edge& a, const TopoDS_Edge& b) {
  TopoDS_Vertex first;
  TopoDS_Vertex last;
  TopExp::Vertices(a, first, last);
  return (!first.IsNull() && ends_at(b, first)) || (!last.IsNull() && ends_at(b, last));
}

gp_Pnt middle_of(const TopoDS_Edge& edge) {
  const BRepAdaptor_Curve curve(edge);
  return curve.Value(0.5 * (curve.FirstParameter() + curve.LastParameter()));
}

double distance_to(const gp_Pnt& p, DistanceTo& shape) { return shape.distance(p).value_or(Precision::Infinite()); }

double distance_to(const gp_Pnt& p, const TopoDS_Shape& shape) {
  DistanceTo to_shape(shape);
  return distance_to(p, to_shape);
}

// The body's edges and faces as the search below asks for them.
class Around {
public:
  explicit Around(const Shape& body) : m_body(body), m_faces(body) {
    TopExp::MapShapesAndUniqueAncestors(body.occt(), TopAbs_VERTEX, TopAbs_EDGE, m_edges_at);
  }

  // The edges at a vertex, those with a length only.
  std::vector<int> edges_at(const TopoDS_Vertex& vertex) const {
    std::vector<int> found;
    if (m_edges_at.Contains(vertex)) {
      for (const TopoDS_Shape& edge : m_edges_at.FindFromKey(vertex)) {
        const int e = m_body.edge_index(edge);
        if (e >= 0 && !BRep_Tool::Degenerated(TopoDS::Edge(edge))) {
          add_once(found, e);
        }
      }
    }
    return found;
  }

  // The edges round a face, those with a length only.
  std::vector<int> edges_of(int face) const {
    std::vector<int> found;
    for (TopExp_Explorer ex(m_body.face(face), TopAbs_EDGE); ex.More(); ex.Next()) {
      const int e = m_body.edge_index(ex.Current());
      if (e >= 0 && !BRep_Tool::Degenerated(TopoDS::Edge(ex.Current()))) {
        add_once(found, e);
      }
    }
    return found;
  }

  // The face across an edge from `face`; -1 at a seam or a free edge.
  int across(int edge, int face) const {
    const std::vector<int> faces = m_faces.at(edge);
    if (faces.size() != 2 || faces[0] == faces[1]) {
      return -1;
    }
    return faces[0] == face ? faces[1] : faces[1] == face ? faces[0] : -1;
  }

  std::vector<int> faces_at(int edge) const { return m_faces.at(edge); }

  // The largest angle between the two faces' normals along the edge; none
  // where it has not two faces, or one of them has no normal along it.
  std::optional<double> angle_along(int edge) const {
    const std::vector<int> faces = m_faces.at(edge);
    if (faces.size() != 2 || faces[0] == faces[1]) {
      return std::nullopt;
    }
    double largest = 0.0;
    try {
      for (const double t : {0.1, 0.5, 0.9}) {
        largest = std::max(largest, normal_angle(TopoDS::Edge(m_body.edge(edge)), m_body.face(faces[0]),
                                                 m_body.face(faces[1]), t));
      }
    } catch (const std::runtime_error&) {
      return std::nullopt;
    }
    return largest;
  }

  // Whether the edge lies between two faces tangent there, or nearly.
  bool smooth(int edge) const {
    const std::optional<double> angle = angle_along(edge);
    return angle && *angle <= kNearlyTangent;
  }

  // Whether a face has the vertex for a whole side, narrowing to a point
  // there.
  bool pointed(const TopoDS_Vertex& vertex) const {
    if (m_edges_at.Contains(vertex)) {
      for (const TopoDS_Shape& edge : m_edges_at.FindFromKey(vertex)) {
        if (BRep_Tool::Degenerated(TopoDS::Edge(edge))) {
          return true;
        }
      }
    }
    return false;
  }

  // The edges at the vertex with the angles along them in degrees, for the
  // trace.
  std::string angles_at(const TopoDS_Vertex& vertex) const {
    std::string words;
    for (const int e : edges_at(vertex)) {
      const std::optional<double> angle = angle_along(e);
      words += (words.empty() ? "" : ", ") + (angle ? std::to_string(*angle * 180.0 / 3.14159265358979) : "none");
    }
    return words;
  }

  // How far the face's normal turns at `vertex` from its edge `from` to its
  // edge `to` there; none where it has no normal near it.
  std::optional<double> turn(int face, int from, int to, const TopoDS_Vertex& vertex) const {
    const auto normal = [&](int e) {
      const TopoDS_Edge& edge = TopoDS::Edge(m_body.edge(e));
      const bool first = TopExp::FirstVertex(edge).IsSame(vertex);
      return normal_near_edge(m_body.face(face), edge, first ? kBesidePoint : 1.0 - kBesidePoint);
    };
    const std::optional<gp_Dir> a = normal(from);
    const std::optional<gp_Dir> b = normal(to);
    if (!a || !b) {
      return std::nullopt;
    }
    return a->Angle(*b);
  }

private:
  const Shape& m_body;
  EdgeFaces m_faces;
  EdgesAt m_edges_at;
};

// An earlier rounding a selected edge ends in: its faces from the point on,
// the faces along its two sides, and the face it ends on.
struct Ending {
  std::vector<int> faces;
  std::vector<int> beside;
};

// The rounding the selected edge `edge` ends in at `vertex`; none where it
// ends otherwise.
std::optional<Ending> ending_at(const Shape& body, const Around& around, const std::vector<int>& owner, int edge,
                                const TopoDS_Vertex& vertex) {
  const std::vector<int> pair = around.faces_at(edge);
  const std::vector<int> edges = around.edges_at(vertex);
  if (pair.size() != 2 || edges.size() < 3) {
    return std::nullopt;
  }
  for (const int e : edges) {
    if (e != edge && (owner[static_cast<std::size_t>(e)] >= 0 || !around.smooth(e))) {
      return std::nullopt;
    }
  }
  // From the edge's one face round the vertex to its other: each face with
  // the edges it is entered and left by.
  Ending out;
  int narrowing = -1;
  int entered = edge;
  int face = pair[0];
  std::vector<int> passed = {edge};
  while (true) {
    int left = -1;
    int count = 0;
    for (const int e : around.edges_of(face)) {
      if (ends_at(TopoDS::Edge(body.edge(e)), vertex) && e != entered) {
        left = e;
        ++count;
      }
    }
    if (count != 1) {
      return std::nullopt;
    }
    if (face == pair[0] || face == pair[1]) {
      out.beside.push_back(face);
    } else {
      const std::optional<double> turned = around.turn(face, entered, left, vertex);
      if (!turned) {
        return std::nullopt;
      }
      if (*turned > kTurned) {
        if (narrowing >= 0) {
          return std::nullopt;
        }
        narrowing = face;
      } else {
        out.beside.push_back(face);
      }
    }
    if (left == edge) {
      break;
    }
    if (holds(passed, left)) {
      return std::nullopt;
    }
    passed.push_back(left);
    entered = left;
    face = around.across(left, face);
    if (face < 0) {
      return std::nullopt;
    }
  }
  if (face != pair[1] || narrowing < 0 || passed.size() != edges.size()) {
    return std::nullopt;
  }
  // The rounding on from the point: in the face that narrows to it one edge
  // across, which does not end there; in every next face one edge that does
  // not meet the edge it was entered by.
  int entry = -1;
  face = narrowing;
  while (true) {
    out.faces.push_back(face);
    int far = -1;
    std::vector<int> sides;
    for (const int e : around.edges_of(face)) {
      if (e == entry) {
        continue;
      }
      const TopoDS_Edge& candidate = TopoDS::Edge(body.edge(e));
      const bool side = entry < 0 ? ends_at(candidate, vertex) : meet(candidate, TopoDS::Edge(body.edge(entry)));
      if (side) {
        sides.push_back(e);
      } else if (far < 0) {
        far = e;
      } else {
        return std::nullopt;
      }
    }
    if (far < 0 || sides.size() != 2 || !around.smooth(sides[0]) || !around.smooth(sides[1])) {
      return std::nullopt;
    }
    for (const int side : sides) {
      const int next = around.across(side, face);
      if (next < 0 || holds(out.faces, next)) {
        return std::nullopt;
      }
      add_once(out.beside, next);
    }
    const int next = around.across(far, face);
    if (next < 0) {
      return std::nullopt;
    }
    if (!around.smooth(far)) {
      add_once(out.beside, next);
      return out;
    }
    if (holds(out.faces, next) || holds(out.beside, next) || out.faces.size() >= kMostFaces) {
      return std::nullopt;
    }
    entry = far;
    face = next;
  }
}

// The edge of `on` that runs where `edge` runs: its ends at the edge's
// ends and its middle on it; -1 where there is none.
int edge_at_place(const Shape& on, const TopoDS_Edge& edge, double tolerance) {
  const auto ends = [](const TopoDS_Edge& e) {
    const BRepAdaptor_Curve curve(e);
    return std::array<gp_Pnt, 2>{curve.Value(curve.FirstParameter()), curve.Value(curve.LastParameter())};
  };
  const std::array<gp_Pnt, 2> own = ends(edge);
  for (int i = 0; i < on.edge_count(); ++i) {
    const TopoDS_Edge& candidate = TopoDS::Edge(on.edge(i));
    if (BRep_Tool::Degenerated(candidate)) {
      continue;
    }
    const std::array<gp_Pnt, 2> theirs = ends(candidate);
    const bool along = own[0].Distance(theirs[0]) <= tolerance && own[1].Distance(theirs[1]) <= tolerance;
    const bool against = own[0].Distance(theirs[1]) <= tolerance && own[1].Distance(theirs[0]) <= tolerance;
    if ((along || against) && distance_to(middle_of(candidate), edge) <= tolerance) {
      return i;
    }
  }
  return -1;
}

int solid_count(const TopoDS_Shape& shape) {
  int solids = 0;
  for (TopExp_Explorer ex(shape, TopAbs_SOLID); ex.More(); ex.Next()) {
    ++solids;
  }
  return solids;
}

std::optional<EndingRoundings> filled(const Shape& body, const std::vector<int>& owner, std::string& why) {
  if (solid_count(body.occt()) != 1) {
    return std::nullopt;
  }
  const Around around(body);
  std::vector<int> taken;
  std::vector<int> beside;
  std::vector<int> ending; // the selected edges that end so
  for (int e = 0; e < body.edge_count() && e < static_cast<int>(owner.size()); ++e) {
    if (owner[static_cast<std::size_t>(e)] < 0) {
      continue;
    }
    const TopoDS_Edge& edge = TopoDS::Edge(body.edge(e));
    const std::vector<int> pair = around.faces_at(e);
    if (BRep_Tool::Degenerated(edge) || pair.size() != 2 || pair[0] == pair[1] ||
        ChFi3d::DefineConnectType(edge, body.face(pair[0]), body.face(pair[1]), 1.0e-4, false) != ChFiDS_Convex) {
      continue;
    }
    TopoDS_Vertex first;
    TopoDS_Vertex last;
    TopExp::Vertices(edge, first, last);
    if (first.IsNull() || last.IsNull() || first.IsSame(last)) {
      continue;
    }
    for (const TopoDS_Vertex& vertex : {first, last}) {
      const std::optional<Ending> found = ending_at(body, around, owner, e, vertex);
      if (!found) {
        // (Said where a face narrows to the point the edge ends in: the
        // rounding there is one this does not follow.)
        if (around.pointed(vertex)) {
          why = "a face narrows to the point a selected edge ends in, but no rounding is followed from it; "
                "degrees along the edges there: " +
                around.angles_at(vertex);
        }
        continue;
      }
      add_once(ending, e);
      for (const int f : found->faces) {
        add_once(taken, f);
      }
      for (const int f : found->beside) {
        add_once(beside, f);
      }
    }
  }
  if (taken.empty()) {
    return std::nullopt;
  }
  throw_if_cancelled();
  const std::string found = std::to_string(ending.size()) + " edge(s), " + std::to_string(taken.size()) +
                            " face(s) of an earlier rounding: ";
  why = found + "failed taking the faces away";
  // The body without those faces: the faces beside them continued along
  // their own surfaces until they meet in the sharp edge.
  ShapeList faces;
  for (const int f : taken) {
    faces.Append(body.face(f));
  }
  BRepAlgoAPI_Defeaturing removal;
  removal.SetShape(body.occt());
  removal.AddFacesToRemove(faces);
  removal.SetRunParallel(false);
  removal.SetToFillHistory(true);
  build(removal);
  if (!removal.IsDone() || removal.HasErrors() || removal.HasWarnings()) {
    std::ostringstream said;
    removal.DumpErrors(said);
    removal.DumpWarnings(said);
    why = found + "the faces cannot be taken away: " + said.str();
    std::replace(why.begin(), why.end(), '\n', ' ');
    return std::nullopt;
  }
  const TopoDS_Shape whole = removal.Shape();
  const double before = std::abs(closed_volume_of(body.occt()));
  const double least = 1.0e-9 * std::max(1.0, before);
  if (solid_count(whole) != 1 || !BRepCheck_Analyzer(whole).IsValid() ||
      std::abs(closed_volume_of(whole)) <= before + least) {
    why = found + "without the faces no valid larger solid: " + std::to_string(solid_count(whole)) +
          " solid(s), volume " + std::to_string(std::abs(closed_volume_of(whole))) + " after " + std::to_string(before);
    return std::nullopt;
  }
  // The space filled.
  why = found + "failed cutting out the space filled";
  BRepAlgoAPI_Cut cut;
  ShapeList arguments;
  ShapeList tools;
  arguments.Append(whole);
  tools.Append(body.occt());
  cut.SetArguments(arguments);
  cut.SetTools(tools);
  cut.SetNonDestructive(true);
  cut.SetRunParallel(false);
  build(cut);
  if (!cut.IsDone() || cut.HasErrors()) {
    return std::nullopt;
  }
  std::vector<TopoDS_Shape> spaces;
  double space = 0.0;
  for (TopExp_Explorer ex(cut.Shape(), TopAbs_SOLID); ex.More(); ex.Next()) {
    const double volume = std::abs(closed_volume_of(ex.Current()));
    if (volume > least) {
      spaces.push_back(ex.Current());
      space += volume;
    }
  }
  // (All of it, and nothing of the body gone: what is cut out again leaves
  // the body as it was.)
  if (spaces.empty() ||
      std::abs(std::abs(closed_volume_of(whole)) - before - space) > 1.0e-6 * std::max(1.0, before)) {
    why = found + "the space filled is not what was added: volume " + std::to_string(space) + ", added " +
          std::to_string(std::abs(closed_volume_of(whole)) - before);
    return std::nullopt;
  }
  why = found + "failed naming the body filled";
  FaceNamer namer(whole);
  namer.carry(*removal.History(), body);
  namer.finish();
  EndingRoundings out;
  out.cutouts.body = namer.shape();
  out.cutouts.recut = compound_of(spaces);
  out.cutouts.faces = beside;
  for (const int f : taken) {
    add_once(out.cutouts.faces, f);
  }
  // The selected edges there, each with the edges that go on from it where
  // it ended before: sharp edges off the body as it was.
  const Shape& on = *out.cutouts.body;
  const double tolerance = std::max(1.0e-6, 2.0 * BRep_Tool::MaxTolerance(body.occt(), TopAbs_VERTEX));
  std::vector<int>& sets = out.cutouts.owner;
  sets.assign(static_cast<std::size_t>(on.edge_count()), -1);
  std::vector<std::pair<int, int>> ended; // (image, the input's edge)
  for (int e = 0; e < body.edge_count() && e < static_cast<int>(owner.size()); ++e) {
    const int set = owner[static_cast<std::size_t>(e)];
    if (set < 0 || BRep_Tool::Degenerated(TopoDS::Edge(body.edge(e)))) {
      continue;
    }
    const int image = edge_at_place(on, TopoDS::Edge(body.edge(e)), tolerance);
    if (image < 0) {
      why = found + "a selected edge is not on the body filled";
      return std::nullopt;
    }
    sets[static_cast<std::size_t>(image)] = set;
    if (holds(ending, e)) {
      ended.emplace_back(image, e);
    }
  }
  const EdgeContinuations continuations(on);
  DistanceTo to_body(body.occt());
  for (const auto& [image, e] : ended) {
    const int set = owner[static_cast<std::size_t>(e)];
    std::vector<int> run = {image};
    for (std::size_t k = 0; k < run.size(); ++k) {
      for (const int next : continuations.next(run[k])) {
        if (sets[static_cast<std::size_t>(next)] >= 0 ||
            distance_to(middle_of(TopoDS::Edge(on.edge(next))), to_body) <= tolerance) {
          continue;
        }
        sets[static_cast<std::size_t>(next)] = set;
        run.push_back(next);
        out.carried_on.emplace_back(next, e);
      }
    }
  }
  if (out.carried_on.empty()) {
    why = found + "no sharp edge goes on from the selected edge on the body filled";
    return std::nullopt;
  }
  why.clear();
  return out;
}

} // namespace

std::optional<EndingRoundings> fill_ending_roundings(const Shape& body, const std::vector<int>& owner,
                                                     std::string& why) {
  why.clear();
  throw_if_cancelled();
  try {
    OCC_CATCH_SIGNALS
    return filled(body, owner, why);
  } catch (const Cancelled&) {
    throw;
  } catch (const Standard_Failure&) {
    return std::nullopt;
  } catch (const std::bad_alloc&) {
    throw;
  } catch (const std::exception&) {
    return std::nullopt;
  }
}

} // namespace mitcad::geometry::detail
