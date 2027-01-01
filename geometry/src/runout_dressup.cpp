// SPDX-License-Identifier: MIT
#include "runout_dressup.hpp"

#include <algorithm>
#include <cmath>
#include <cstdio>
#include <cstdlib>
#include <exception>
#include <initializer_list>
#include <limits>
#include <new>
#include <optional>
#include <string>
#include <tuple>
#include <utility>
#include <vector>

#include <BRepAdaptor_Curve.hxx>
#include <BRepAdaptor_Surface.hxx>
#include <BRepAlgoAPI_Common.hxx>
#include <BRepBndLib.hxx>
#include <BRepBuilderAPI_Copy.hxx>
#include <BRepBuilderAPI_MakeEdge.hxx>
#include <BRepBuilderAPI_MakeFace.hxx>
#include <BRepBuilderAPI_MakeShape.hxx>
#include <BRepBuilderAPI_MakeVertex.hxx>
#include <BRepBuilderAPI_MakeWire.hxx>
#include <BRepCheck_Analyzer.hxx>
#include <BRepClass_FaceClassifier.hxx>
#include <BRepExtrema_DistShapeShape.hxx>
#include <BRepFilletAPI_LocalOperation.hxx>
#include <BRepFilletAPI_MakeChamfer.hxx>
#include <BRepFilletAPI_MakeFillet.hxx>
#include <BRepGProp.hxx>
#include <BRepLProp_CLProps.hxx>
#include <BRepOffsetAPI_ThruSections.hxx>
#include <BRepPrimAPI_MakeBox.hxx>
#include <BRepPrimAPI_MakeCylinder.hxx>
#include <BRepPrimAPI_MakeHalfSpace.hxx>
#include <BRepPrimAPI_MakePrism.hxx>
#include <BRepPrimAPI_MakeRevol.hxx>
#include <BRepTools_WireExplorer.hxx>
#include <BRep_Builder.hxx>
#include <BRep_Tool.hxx>
#include <Bnd_Box.hxx>
#include <ChFi3d.hxx>
#include <ElCLib.hxx>
#include <GCPnts_AbscissaPoint.hxx>
#include <GC_MakeArcOfCircle.hxx>
#include <GProp_GProps.hxx>
#include <Geom_Curve.hxx>
#include <Geom_TrimmedCurve.hxx>
#include <NCollection_IndexedDataMap.hxx>
#include <NCollection_List.hxx>
#include <NCollection_Map.hxx>
#include <TopExp.hxx>
#include <TopExp_Explorer.hxx>
#include <TopTools_ShapeMapHasher.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Compound.hxx>
#include <TopoDS_Edge.hxx>
#include <TopoDS_Face.hxx>
#include <TopoDS_Vertex.hxx>
#include <TopoDS_Wire.hxx>
#include <gce_MakeCirc.hxx>
#include <gp_Ax1.hxx>
#include <gp_Ax2.hxx>
#include <gp_Circ.hxx>
#include <gp_Dir.hxx>
#include <gp_Pln.hxx>
#include <gp_Pnt.hxx>
#include <gp_Vec.hxx>

#include "face_select.hpp"
#include "history.hpp"
#include "mitcad/geometry/boolean.hpp"
#include "mitcad/geometry/naming.hpp"
#include "util.hpp"

namespace mitcad::geometry::detail {

void runout_trace(const std::string& what) {
  static const bool on = [] {
#ifdef _MSC_VER
    char* value = nullptr;
    std::size_t length = 0;
    if (_dupenv_s(&value, &length, "MITCAD_DEBUG_RUNOUT") != 0 || value == nullptr) {
      return false;
    }
    std::free(value);
    return true;
#else
    return std::getenv("MITCAD_DEBUG_RUNOUT") != nullptr;
#endif
  }();
  if (on) {
    std::fprintf(stderr, "runout: %s\n", what.c_str());
  }
}

namespace {

// Null, said on the trace.
ShapePtr failed(const std::string& why) {
  runout_trace(why);
  return nullptr;
}

constexpr double kPi = 3.14159265358979323846;
// How far below the full section the run-out's taper starts at the shared
// vertex, as a share of the dressup's depth: the taper's face then crosses
// the dressup's own face a little way along the next edge, at an angle,
// instead of meeting it along the section through the vertex (where the
// tube's end lies too).
constexpr double kBelow = 0.05;
// The run-out reaches the edge this share of the next edge's length before
// its far vertex: its face then crosses the edge there instead of ending
// on the body's vertex within the loft's approximation (a sliver edge).
constexpr double kEarly = 0.02;
// Sections of a tube or taper along a curved edge (a straight edge takes
// its two ends).
constexpr int kSections = 9;
// The tube's radius: this much more than the dressup's reach from the
// edge, and below the edge's smallest radius of curvature (a tube wider
// than that folds over itself on the inside of the bend).
constexpr double kTubeMargin = 1.3;
constexpr double kTubeLeast = 1.05;
// A sector round an arc too tight for a tube reaches this much more than the
// dressup's reach past the arc and on both sides of its plane: round such an
// arc (as tight as the dressup is deep) the dressup's own contacts may lie
// on curved faces past the plane faces' reach, and the sector cannot fold,
// so it is made wide.
constexpr double kSectorMargin = 2.0;

// The dressup's cross-section at a point of an edge, in the plane normal
// to the edge there.
struct Section {
  gp_Pnt p;      // the point of the edge
  gp_Dir t;      // the edge's direction, along the chain
  gp_Dir bis;    // between the faces, into the wedge the dressup fills
  gp_Pnt c1, c2; // the contact points on the edge's two faces
  bool arc = false;
  gp_Pnt centre; // a rounding's centre
  double radius = 0.0;
  gp_Dir toward;      // from the profile towards the edge
  double depth = 0.0; // from the profile to the edge
  double reach = 0.0; // the contact points' largest distance from the edge
};

gp_Vec unit(const gp_Vec& v) { return v.Normalized(); }

// Whether the material's angle across the edge is less than a half turn.
std::optional<bool> convex(const TopoDS_Edge& edge, const TopoDS_Face& a, const TopoDS_Face& b) {
  const ChFiDS_TypeOfConcavity type = ChFi3d::DefineConnectType(edge, a, b, 1.0e-4, false);
  if (type != ChFiDS_Convex && type != ChFiDS_Concave) {
    return std::nullopt;
  }
  return type == ChFiDS_Convex;
}

// The edge's two faces in the body, the first first as the edge's name has
// them (Shape::edge_faces), else as the body maps them.
std::optional<std::pair<int, int>> two_faces(const Shape& body, int edge) {
  const std::vector<int> faces = faces_at_edge(body, edge);
  if (faces.size() != 2 || faces[0] == faces[1]) {
    return std::nullopt;
  }
  return std::make_pair(faces[0], faces[1]);
}

// The relative parameter (0 or 1) of a vertex on an edge.
double at_vertex(const TopoDS_Edge& edge, const TopoDS_Vertex& vertex) {
  TopoDS_Vertex first;
  TopoDS_Vertex last;
  TopExp::Vertices(edge, first, last);
  return vertex.IsSame(first) ? 0.0 : 1.0;
}

// The section at relative parameter `rel` of the edge between faces a and
// b; `forward` when the chain runs along the edge's parameter, `measured`
// the face (0: a, 1: b, -1: none) a chamfer's first distance lies on.
std::optional<Section> section_at(const TopoDS_Edge& edge, const TopoDS_Face& a, const TopoDS_Face& b,
                                  bool is_convex, const RunOutSize& size, int measured, double rel,
                                  bool forward) {
  const BRepAdaptor_Curve curve(edge);
  const double u = curve.FirstParameter() + rel * (curve.LastParameter() - curve.FirstParameter());
  gp_Pnt p;
  gp_Vec d1;
  curve.D1(u, p, d1);
  if (d1.Magnitude() < 1.0e-12) {
    return std::nullopt;
  }
  gp_Vec t = unit(d1);
  if (!forward) {
    t.Reverse();
  }
  const gp_Vec na(normal_on_edge(a, edge, rel));
  const gp_Vec nb(normal_on_edge(b, edge, rel));
  // Along each face away from the edge: below the other face's tangent
  // plane at a convex edge, above it at a concave one.
  const auto along = [&](const gp_Vec& own, const gp_Vec& other) -> std::optional<gp_Vec> {
    const gp_Vec cross = own.Crossed(t);
    if (cross.Magnitude() < 1.0e-9) {
      return std::nullopt;
    }
    gp_Vec e = unit(cross);
    const double side = e.Dot(other);
    if (std::abs(side) < 1.0e-6) {
      return std::nullopt; // the faces meet tangentially
    }
    if ((side < 0.0) != is_convex) {
      e.Reverse();
    }
    return e;
  };
  const std::optional<gp_Vec> ea = along(na, nb);
  const std::optional<gp_Vec> eb = along(nb, na);
  if (!ea || !eb) {
    return std::nullopt;
  }
  const double wedge = ea->Angle(*eb);
  if (!(wedge > 1.0e-3 && wedge < kPi - 1.0e-3)) {
    return std::nullopt;
  }
  Section s;
  s.p = p;
  s.t = gp_Dir(t);
  s.bis = gp_Dir(*ea + *eb);
  if (size.fillet) {
    const double r = size.radius > 0.0 ? size.radius : size.chord / (2.0 * std::cos(wedge / 2.0));
    if (!(r > 0.0)) {
      return std::nullopt;
    }
    const double setback = r / std::tan(wedge / 2.0);
    s.c1 = p.Translated(*ea * setback);
    s.c2 = p.Translated(*eb * setback);
    s.arc = true;
    s.radius = r;
    s.centre = p.Translated(gp_Vec(s.bis) * (r / std::sin(wedge / 2.0)));
    s.toward = gp_Dir(-gp_Vec(s.bis));
    s.depth = r / std::sin(wedge / 2.0) - r;
    s.reach = setback;
  } else {
    double d1a = size.distance;
    double d2b = size.distance2 > 0.0 ? size.distance2 : size.distance;
    if (size.angle > 0.0) {
      const double third = kPi - wedge - size.angle;
      if (!(third > 1.0e-6)) {
        return std::nullopt;
      }
      d2b = d1a * std::sin(size.angle) / std::sin(third);
    }
    if (measured == 1) {
      std::swap(d1a, d2b);
    }
    if (!(d1a > 0.0 && d2b > 0.0)) {
      return std::nullopt;
    }
    s.c1 = p.Translated(*ea * d1a);
    s.c2 = p.Translated(*eb * d2b);
    const gp_Vec line = unit(gp_Vec(s.c1, s.c2));
    const gp_Vec to_p(s.c1, p);
    const gp_Vec normal = to_p - line * to_p.Dot(line);
    if (normal.Magnitude() < 1.0e-9) {
      return std::nullopt;
    }
    s.toward = gp_Dir(normal);
    s.depth = normal.Magnitude();
    s.reach = std::max(d1a, d2b);
  }
  return s;
}

// The section moved along the edge's direction by `along` (beyond an end
// of the edge, straight on).
Section shifted(Section s, double along) {
  const gp_Vec by = gp_Vec(s.t) * along;
  s.p.Translate(by);
  s.c1.Translate(by);
  s.c2.Translate(by);
  s.centre.Translate(by);
  return s;
}

TopoDS_Edge segment(const gp_Pnt& a, const gp_Pnt& b) { return BRepBuilderAPI_MakeEdge(a, b).Edge(); }

// The taper's section: the dressup's profile moved `tau` towards the edge
// (negative: away from it), and the region on the edge's side of it, `wide`
// across beyond it. Its first edge is the profile.
std::optional<TopoDS_Wire> taper_wire(const Section& s, double tau, double wide) {
  const gp_Vec move = gp_Vec(s.toward) * tau;
  gp_Pnt e1;
  gp_Pnt e2;
  TopoDS_Edge profile;
  if (s.arc) {
    // The rounding's circle, its half towards the edge: past the contact
    // points to where it runs along `toward`, so that the region's sides
    // go on from it tangentially.
    const gp_Vec chord(s.c2, s.c1);
    const gp_Vec across = chord - gp_Vec(s.toward) * chord.Dot(gp_Vec(s.toward));
    if (across.Magnitude() < 1.0e-9) {
      return std::nullopt;
    }
    const gp_Vec q = unit(across) * s.radius;
    const gp_Pnt centre = s.centre.Translated(move);
    e1 = centre.Translated(q);
    e2 = centre.Translated(-q);
    const gp_Pnt middle = centre.Translated(gp_Vec(s.toward) * s.radius);
    GC_MakeArcOfCircle arc(e1, middle, e2);
    if (!arc.IsDone()) {
      return std::nullopt;
    }
    profile = BRepBuilderAPI_MakeEdge(arc.Value()).Edge();
  } else {
    // The bevel's line, a quarter of its width longer at each end.
    const gp_Vec line(s.c1, s.c2);
    const gp_Vec more = line * 0.25;
    e1 = s.c1.Translated(move - more);
    e2 = s.c2.Translated(move + more);
    profile = segment(e1, e2);
  }
  const gp_Vec out = gp_Vec(s.toward) * wide;
  const gp_Pnt f2 = e2.Translated(out);
  const gp_Pnt f1 = e1.Translated(out);
  BRepBuilderAPI_MakeWire wire;
  wire.Add(profile);
  wire.Add(segment(e2, f2));
  wire.Add(segment(f2, f1));
  wire.Add(segment(f1, e1));
  if (!wire.IsDone()) {
    return std::nullopt;
  }
  return wire.Wire();
}

// The tube's section: a circle of `radius` about the edge, starting on the
// side away from the dressup (the same side along the edge).
TopoDS_Wire tube_wire(const Section& s, double radius) {
  const gp_Circ circle(gp_Ax2(s.p, s.t, gp_Dir(-gp_Vec(s.bis))), radius);
  return BRepBuilderAPI_MakeWire(BRepBuilderAPI_MakeEdge(circle).Edge()).Wire();
}

// A solid lofted through the wires, its faces named: the face of the first
// wire's first edge `first_edge`, the end faces `start` and `end`, the
// others `other`. Null when the loft fails.
ShapePtr lofted(const std::vector<TopoDS_Wire>& wires, const std::string& first_edge, const std::string& other,
                const std::string& start, const std::string& end) {
  if (wires.size() < 2) {
    return nullptr;
  }
  BRepOffsetAPI_ThruSections loft(true, false, 1.0e-6);
  loft.CheckCompatibility(false);
  for (const TopoDS_Wire& wire : wires) {
    loft.AddWire(wire);
  }
  build(loft);
  if (!loft.IsDone()) {
    return nullptr;
  }
  FaceNamer namer(loft.Shape());
  bool first = true;
  for (BRepTools_WireExplorer it(wires.front()); it.More(); it.Next()) {
    const TopoDS_Shape face = loft.GeneratedFace(it.Current());
    if (!face.IsNull() && namer.contains(face)) {
      namer.add(face, first ? first_edge : other);
    }
    first = false;
  }
  for (const auto& [cap, name] : {std::make_pair(loft.FirstShape(), start), std::make_pair(loft.LastShape(), end)}) {
    for (TopExp_Explorer it(cap, TopAbs_FACE); it.More(); it.Next()) {
      if (namer.contains(it.Current())) {
        namer.add(it.Current(), name);
      }
    }
  }
  // (A face the loft's history misses is the tool's too.)
  for (TopExp_Explorer it(loft.Shape(), TopAbs_FACE); it.More(); it.Next()) {
    if (!namer.named(it.Current())) {
      namer.add(it.Current(), other);
    }
  }
  namer.finish();
  return namer.shape();
}

// The one solid of a boolean, or null.
ShapePtr single(const BooleanResult& made) {
  if (made.pieces.size() != 1 || !made.pieces.front().shape) {
    return nullptr;
  }
  return made.pieces.front().shape;
}

// The relative parameters of an edge's sections.
std::vector<double> section_parameters(const TopoDS_Edge& edge) {
  const BRepAdaptor_Curve curve(edge);
  const int n = curve.GetType() == GeomAbs_Line ? 2 : kSections;
  std::vector<double> rel;
  for (int i = 0; i < n; ++i) {
    rel.push_back(static_cast<double>(i) / static_cast<double>(n - 1));
  }
  return rel;
}

// One unselected edge of a chain: where it runs, and its sections.
struct Stretch {
  int edge = -1;
  TopoDS_Vertex start; // along the chain
  TopoDS_Vertex end;
  bool from_selected = false; // a selected edge ends at its start
  bool to_selected = false;   // ... at its end
  bool open_start = false;    // the chain's open end is its start
  bool open_end = false;
  std::vector<Section> sections; // from start to end
  std::vector<double> lengths;   // of each section from the start
  double length = 0.0;
  double curvature = 0.0; // the largest
  int prev_edge = -1;     // the chain's edge before it (the body's), -1 for none
  int next_edge = -1;     // ... after it
  bool circle = false;    // the edge is an arc of a circle
  gp_Circ arc;            // that circle
  double u0 = 0.0;        // the edge's parameters on it (radians)
  double u1 = 0.0;
};

// The chain's measured face (0 or 1 of each edge's two faces) along the
// chain, carried from the set's measured face at its first selected edge
// across each vertex to the next edge's face that continues it; -1 for
// equal distances and fillets.
std::vector<int> measured_sides(const Shape& body, const PartialChain& chain) {
  const std::size_t n = chain.edges.size();
  std::vector<int> side(n, -1);
  if (chain.size.fillet || chain.size.measured < 0) {
    return side;
  }
  std::size_t seed = n;
  for (std::size_t i = 0; i < n; ++i) {
    if (chain.selected[i] != 0) {
      seed = i;
      break;
    }
  }
  if (seed == n) {
    return side;
  }
  const auto faces = two_faces(body, chain.edges[seed]);
  if (!faces) {
    return side;
  }
  side[seed] = chain.size.measured == faces->second ? 1 : 0;
  // From edge i to its neighbour j across their common vertex: the face of
  // j whose normal there is nearest the measured face's of i.
  const auto carry = [&](std::size_t i, std::size_t j) {
    const TopoDS_Edge& ei = body.edge(chain.edges[i]);
    const TopoDS_Edge& ej = body.edge(chain.edges[j]);
    TopoDS_Vertex common;
    const auto fi = two_faces(body, chain.edges[i]);
    const auto fj = two_faces(body, chain.edges[j]);
    if (!fi || !fj || side[i] < 0 || !TopExp::CommonVertex(ei, ej, common)) {
      return;
    }
    const int own = side[i] == 0 ? fi->first : fi->second;
    const gp_Dir n = normal_on_edge(body.face(own), ei, at_vertex(ei, common));
    const gp_Dir na = normal_on_edge(body.face(fj->first), ej, at_vertex(ej, common));
    const gp_Dir nb = normal_on_edge(body.face(fj->second), ej, at_vertex(ej, common));
    side[j] = n.Dot(na) >= n.Dot(nb) ? 0 : 1;
  };
  for (std::size_t k = 1; k < n; ++k) {
    const std::size_t i = (seed + k - 1) % n;
    const std::size_t j = (seed + k) % n;
    if (!chain.closed && j < i) {
      break;
    }
    carry(i, j);
  }
  if (!chain.closed) {
    for (std::size_t i = seed; i > 0; --i) {
      carry(i, i - 1);
    }
  }
  return side;
}

// A curve that lies on a circle, and its parameters on that circle
// (radians, u0 < u1, the circle running the curve's way).
struct CircleFit {
  gp_Circ circle;
  double u0 = 0.0;
  double u1 = 0.0;
};

// The circle a curve the kernel gives in another form lies on (a B-spline
// where a rounding ends on a plane, as the arc of a corner rounded before
// along the face it ends on; mitcad#2193): the circle through its ends and
// its middle, where seven more of its points lie on it within 1e-4 of its
// radius (1e-6 mm at least). None for other curves.
std::optional<CircleFit> circle_of(const BRepAdaptor_Curve& curve) {
  const double first = curve.FirstParameter();
  const double last = curve.LastParameter();
  const gp_Pnt a = curve.Value(first);
  const gp_Pnt m = curve.Value(0.5 * (first + last));
  const gp_Pnt b = curve.Value(last);
  const gce_MakeCirc made(a, m, b);
  if (!made.IsDone()) {
    return std::nullopt;
  }
  gp_Circ circle = made.Value();
  const double tolerance = std::max(1.0e-6, 1.0e-4 * circle.Radius());
  const gp_Vec axis(circle.Axis().Direction());
  for (int i = 1; i < 8; ++i) {
    const gp_Pnt p = curve.Value(first + (last - first) * i / 8.0);
    const gp_Vec from_centre(circle.Location(), p);
    if (std::abs(from_centre.Magnitude() - circle.Radius()) > tolerance ||
        std::abs(from_centre.Dot(axis)) > tolerance) {
      return std::nullopt;
    }
  }
  // The parameters of the ends, the middle between them; else the circle
  // runs the other way.
  for (int turn = 0; turn < 2; ++turn) {
    const double u0 = ElCLib::Parameter(circle, a);
    double um = ElCLib::Parameter(circle, m);
    double u1 = ElCLib::Parameter(circle, b);
    while (um < u0) {
      um += 2.0 * kPi;
    }
    while (u1 < u0) {
      u1 += 2.0 * kPi;
    }
    if (um < u1) {
      return CircleFit{circle, u0, u1};
    }
    circle = gp_Circ(gp_Ax2(circle.Location(), circle.Axis().Direction().Reversed(), circle.XAxis().Direction()),
                     circle.Radius());
  }
  return std::nullopt;
}

// The unselected edges of the chain with their sections; nullopt where a
// section cannot be made.
std::optional<std::vector<Stretch>> stretches_of(const Shape& body, const PartialChain& chain) {
  const std::size_t n = chain.edges.size();
  const std::vector<int> measured = measured_sides(body, chain);
  std::vector<Stretch> stretches;
  for (std::size_t i = 0; i < n; ++i) {
    if (chain.selected[i] != 0) {
      continue;
    }
    const TopoDS_Edge& edge = body.edge(chain.edges[i]);
    const std::string& named = body.edge_name(chain.edges[i]);
    const auto faces = two_faces(body, chain.edges[i]);
    if (!faces) {
      runout_trace("unselected " + named + ": not between two faces");
      return std::nullopt;
    }
    const TopoDS_Face& a = body.face(faces->first);
    const TopoDS_Face& b = body.face(faces->second);
    const std::optional<bool> is_convex = convex(edge, a, b);
    if (!is_convex) {
      runout_trace("unselected " + named + ": neither convex nor concave");
      return std::nullopt;
    }
    Stretch stretch;
    stretch.edge = chain.edges[i];
    const bool has_prev = chain.closed || i > 0;
    const bool has_next = chain.closed || i + 1 < n;
    const std::size_t prev = (i + n - 1) % n;
    const std::size_t next = (i + 1) % n;
    TopoDS_Vertex first;
    TopoDS_Vertex last;
    TopExp::Vertices(edge, first, last);
    // The chain's direction along the edge: from the vertex it shares with
    // the edge before it (or away from the one it shares with the next).
    bool forward = true;
    TopoDS_Vertex common;
    if (has_prev && n > 1 && TopExp::CommonVertex(edge, body.edge(chain.edges[prev]), common)) {
      forward = common.IsSame(first);
    } else if (has_next && n > 1 && TopExp::CommonVertex(edge, body.edge(chain.edges[next]), common)) {
      forward = !common.IsSame(first);
    }
    stretch.start = forward ? first : last;
    stretch.end = forward ? last : first;
    stretch.from_selected = has_prev && n > 1 && chain.selected[prev] != 0;
    stretch.to_selected = has_next && n > 1 && chain.selected[next] != 0;
    stretch.open_start = !has_prev;
    stretch.open_end = !has_next;
    stretch.prev_edge = has_prev && n > 1 ? chain.edges[prev] : -1;
    stretch.next_edge = has_next && n > 1 ? chain.edges[next] : -1;
    const BRepAdaptor_Curve curve(edge);
    const double u0 = curve.FirstParameter();
    const double u1 = curve.LastParameter();
    if (curve.GetType() == GeomAbs_Circle) {
      stretch.circle = true;
      stretch.arc = curve.Circle();
      stretch.u0 = u0;
      stretch.u1 = u1;
    } else if (curve.GetType() != GeomAbs_Line) {
      if (const std::optional<CircleFit> fit = circle_of(curve)) {
        stretch.circle = true;
        stretch.arc = fit->circle;
        stretch.u0 = fit->u0;
        stretch.u1 = fit->u1;
      }
    }
    runout_trace("unselected " + named + ": curve type " + std::to_string(static_cast<int>(curve.GetType())) +
                 (stretch.circle ? ", an arc of radius " + std::to_string(stretch.arc.Radius()) : std::string()));
    stretch.length = GCPnts_AbscissaPoint::Length(curve, u0, u1);
    if (!(stretch.length > 1.0e-7)) {
      runout_trace("unselected " + named + ": too short");
      return std::nullopt;
    }
    std::vector<double> rel = section_parameters(edge);
    if (!forward) {
      std::reverse(rel.begin(), rel.end());
    }
    for (const double r : rel) {
      const std::optional<Section> s = section_at(edge, a, b, *is_convex, chain.size, measured[i], r, forward);
      if (!s) {
        runout_trace("unselected " + named + ": no section at " + std::to_string(r));
        return std::nullopt;
      }
      stretch.sections.push_back(*s);
      const double u = u0 + r * (u1 - u0);
      const double along = GCPnts_AbscissaPoint::Length(curve, u0, u);
      stretch.lengths.push_back(forward ? along : stretch.length - along);
      BRepLProp_CLProps props(curve, u, 2, 1.0e-9);
      if (curve.GetType() != GeomAbs_Line) {
        stretch.curvature = std::max(stretch.curvature, std::abs(props.Curvature()));
      }
    }
    stretches.push_back(std::move(stretch));
  }
  return stretches;
}

// The convexity of the chain's dressup: of its first selected edge.
std::optional<bool> chain_convex(const Shape& body, const PartialChain& chain) {
  for (std::size_t i = 0; i < chain.edges.size(); ++i) {
    if (chain.selected[i] == 0) {
      continue;
    }
    const auto faces = two_faces(body, chain.edges[i]);
    if (!faces) {
      return std::nullopt;
    }
    return convex(body.edge(chain.edges[i]), body.face(faces->first), body.face(faces->second));
  }
  return std::nullopt;
}

std::string vertex_or_edge(const Shape& body, const TopoDS_Vertex& vertex, int edge) {
  if (const std::optional<std::string> name = body.name_of_vertex(vertex); name && !name->empty()) {
    return *name;
  }
  return body.edge_name(edge);
}

// The point of a circle at parameter u (radians).
gp_Pnt on_circle(const gp_Circ& circle, double u) {
  return circle.Location().Translated(gp_Vec(circle.XAxis().Direction()) * (circle.Radius() * std::cos(u)) +
                                      gp_Vec(circle.YAxis().Direction()) * (circle.Radius() * std::sin(u)));
}

// The region round an arc too tight for a tube (mitcad#2193): the sector of
// a cylinder about the arc's axis between the planes normal to the arc at
// its two vertices (the planes through the axis), out to `margin` past the
// arc and as far on both sides of its plane. It reaches the axis, so that
// it cannot fold over itself on the inside of the bend as a tube would.
// Its faces in those planes are named `start` and `end` (at the stretch's
// start and end vertex), the others `other`. Null when it cannot be made.
ShapePtr sector(const Stretch& stretch, double margin, const std::string& start, const std::string& end,
                const std::string& other) {
  const gp_Circ& arc = stretch.arc;
  const double angle = stretch.u1 - stretch.u0;
  if (!stretch.circle || !(angle > 1.0e-6 && angle < 2.0 * kPi - 1.0e-6) || !(margin > 0.0)) {
    return failed("sector: an arc of " + std::to_string(angle) + " rad");
  }
  const gp_Vec axis(arc.Axis().Direction());
  const gp_Pnt at_u0 = on_circle(arc, stretch.u0);
  const gp_Pnt at_u1 = on_circle(arc, stretch.u1);
  const gp_Vec from(arc.Location(), at_u0);
  const gp_Vec to(arc.Location(), at_u1);
  BRepPrimAPI_MakeCylinder maker(gp_Ax2(arc.Location().Translated(-axis * margin), gp_Dir(axis), gp_Dir(from)),
                                 arc.Radius() + margin, 2.0 * margin, angle);
  build(maker);
  if (!maker.IsDone()) {
    return failed("sector: the cylinder's sector fails");
  }
  // The stretch's start vertex lies at u0 or at u1.
  const gp_Pnt first = BRep_Tool::Pnt(stretch.start);
  const bool start_at_u0 = first.Distance(at_u0) <= first.Distance(at_u1);
  FaceNamer namer(maker.Shape());
  for (TopExp_Explorer it(maker.Shape(), TopAbs_FACE); it.More(); it.Next()) {
    const TopoDS_Face& face = TopoDS::Face(it.Current());
    std::string name = other;
    const BRepAdaptor_Surface surface(face, false);
    if (surface.GetType() == GeomAbs_Plane &&
        std::abs(gp_Vec(surface.Plane().Axis().Direction()).Dot(axis)) < 1.0e-6) {
      // A face through the axis: the one on the side of u0 or of u1.
      GProp_GProps props;
      BRepGProp::SurfaceProperties(face, props);
      gp_Vec radial(arc.Location(), props.CentreOfMass());
      radial -= axis * radial.Dot(axis);
      const bool at_first = radial.Dot(from) >= radial.Dot(to);
      name = at_first == start_at_u0 ? start : end;
    }
    if (namer.contains(face)) {
      namer.add(face, name);
    }
  }
  namer.finish();
  return namer.shape();
}

// A vertex where a selected edge meets an unselected one, for the face end:
// the name of the kept region's face there, in the plane normal to the edge.
struct Transition {
  int selected = -1; // the body's selected edge
  TopoDS_Vertex vertex;
  std::string cap;
  std::size_t run = 0; // the kept region it bounds (kept_region's list)
};

// No regions, said on the trace.
std::vector<ShapePtr> none(const std::string& why) {
  runout_trace(why);
  return {};
}

// The space on a selected edge's side of the plane normal to the chain at
// the vertex between it and an unselected edge (point `p`, `toward` the
// selected edge), near that vertex: a box `size` deep and twice `size`
// across, its face in that plane named `name`, the others `other`. Null
// when it cannot be made.
ShapePtr selected_side(const gp_Pnt& p, const gp_Dir& toward, double size, const std::string& name,
                       const std::string& other) {
  const gp_Ax2 frame(p, toward);
  const gp_Pnt corner =
      p.Translated(gp_Vec(frame.XDirection()) * -size + gp_Vec(frame.YDirection()) * -size);
  BRepPrimAPI_MakeBox maker(gp_Ax2(corner, toward, frame.XDirection()), 2.0 * size, 2.0 * size, size);
  build(maker);
  if (!maker.IsDone()) {
    return nullptr;
  }
  const TopoDS_Face& in_plane = maker.BottomFace();
  FaceNamer namer(maker.Shape());
  for (TopExp_Explorer it(maker.Shape(), TopAbs_FACE); it.More(); it.Next()) {
    if (namer.contains(it.Current())) {
      namer.add(it.Current(), it.Current().IsSame(in_plane) ? name : other);
    }
  }
  namer.finish();
  return namer.shape();
}

// The regions the result keeps the body's material in, for one
// convexity's chains: the tubes round their unselected edges (sectors
// round arcs too tight for one), less the run-outs' tapers; one region for
// each run of unselected edges that follow each other along a chain (an
// open chain whose selected edge runs on at both its ends into rounded
// corners has a run beyond each end, apart from each other; mitcad#2193).
// With the face end, their faces at the selected edges are named after
// `transitions`, which it lists. No region reaches back across the plane
// normal to the chain at a selected edge's vertex near that vertex (the
// tube round the edge after a corner as tight as the dressup is deep would,
// and put back the body the selected edge's own dressup takes away beside
// it). Empty when they cannot be built.
std::vector<ShapePtr> kept_region(const std::string& feature, const Shape& body,
                                  const std::vector<const PartialChain*>& chains, ChainEnd ending,
                                  const std::string& tool, std::vector<Transition>& transitions) {
  const bool run_out = ending == ChainEnd::RunOut;
  std::vector<ShapePtr> regions; // the runs done
  ShapePtr region;               // the run being built
  // Each selected edge's side of a vertex where it meets a run, cleared of
  // that run's region afterwards.
  struct Side {
    gp_Pnt p;
    gp_Dir toward;
    double size = 0.0;
    std::string name;
    std::size_t run = 0;
  };
  std::vector<Side> sides;
  for (const PartialChain* chain : chains) {
    if (region) {
      regions.push_back(region);
      region = nullptr;
    }
    const std::optional<std::vector<Stretch>> stretches = stretches_of(body, *chain);
    if (!stretches || stretches->empty()) {
      return none("kept region: no sections of the unselected edges");
    }
    // One tube radius for the chain: past every section's reach, inside
    // every edge's bend but those of the arcs too tight for a tube.
    double reach = 0.0;
    double depth = 0.0;
    for (const Stretch& stretch : *stretches) {
      for (const Section& s : stretch.sections) {
        reach = std::max(reach, s.reach);
        depth = std::max(depth, s.depth);
      }
    }
    if (!(reach > 0.0)) {
      return none("kept region: no reach");
    }
    // An arc whose radius leaves no tube radius between kTubeLeast times
    // the reach and the middle of the reach and the arc's radius (the arc
    // as tight as the dressup is deep, a rounding running into a corner
    // rounded with its own radius, mitcad#2193) takes a sector instead;
    // not under a run-out, whose taper folds over itself there the same
    // way.
    const auto tight = [&](const Stretch& stretch) {
      return stretch.circle && 0.5 * (reach + stretch.arc.Radius()) < kTubeLeast * reach;
    };
    double curvature = 0.0;
    for (const Stretch& stretch : *stretches) {
      if (!tight(stretch)) {
        curvature = std::max(curvature, stretch.curvature);
      } else if (run_out) {
        return none("kept region: no run-out over the tight arc " + body.edge_name(stretch.edge));
      }
    }
    double radius = kTubeMargin * reach;
    if (curvature > 0.0) {
      radius = std::min(radius, 0.5 * (reach + 1.0 / curvature));
    }
    if (radius < kTubeLeast * reach) {
      return none("kept region: no tube radius (reach " + std::to_string(reach) + ", curvature " +
                    std::to_string(curvature) + ")");
    }
    // Past the ends of a taper: straight on by a quarter of the tube's
    // radius.
    const double beyond = 0.25 * radius;
    // Past an open chain's end the tube runs on by twice its radius: the
    // chain ends at a sharp corner, and the face beyond it (the dressup's
    // end) may lie at a slant to the edge's normal plane, so that a shorter
    // tube's end would cut into the dressup's material inside the body
    // there and leave a face of its own (up to 63 degrees of slant).
    const double open_beyond = 2.0 * radius;
    const double wide = 2.0 * (radius + depth);
    // A tube or sector joined to the run being built.
    const auto add = [&](const ShapePtr& part) {
      if (!part) {
        return false;
      }
      if (!region) {
        region = part;
        return true;
      }
      region = single(boolean(BooleanOp::Join, {region.get()}, *part));
      return region != nullptr;
    };
    // Each stretch's run: a new one after a selected edge.
    std::vector<std::size_t> run_of;
    for (const Stretch& stretch : *stretches) {
      if (region && stretch.from_selected) {
        regions.push_back(region);
        region = nullptr;
      }
      run_of.push_back(regions.size());
      // The ends at selected edges: the flat end's face, or the face end's
      // cap (one name each); under a run-out the tool's.
      const auto end_name = [&](bool at_selected, const TopoDS_Vertex& vertex, int selected) {
        if (!at_selected || run_out) {
          return tool;
        }
        if (ending == ChainEnd::Flat) {
          return face_name(feature, "runout_end", vertex_or_edge(body, vertex, stretch.edge));
        }
        Transition transition;
        transition.selected = selected;
        transition.vertex = vertex;
        transition.cap = face_name(feature, "runout_cap", std::to_string(transitions.size()));
        transition.run = regions.size();
        transitions.push_back(transition);
        return transition.cap;
      };
      const std::string at_start = end_name(stretch.from_selected, stretch.start, stretch.prev_edge);
      const std::string at_end = end_name(stretch.to_selected, stretch.end, stretch.next_edge);
      // (Past the farthest any tube or sector of the run reaches.)
      const double side_size = (kSectorMargin + 1.0) * reach;
      if (stretch.from_selected) {
        const Section& s = stretch.sections.front();
        sides.push_back({s.p, gp_Dir(-gp_Vec(s.t)), side_size, at_start, regions.size()});
      }
      if (stretch.to_selected) {
        const Section& s = stretch.sections.back();
        sides.push_back({s.p, s.t, side_size, at_end, regions.size()});
      }
      if (tight(stretch)) {
        if (!add(sector(stretch, kSectorMargin * reach, at_start, at_end, tool))) {
          return none("kept region: the sector round " + body.edge_name(stretch.edge) + " does not join");
        }
        // At an open chain's end, a straight tube on past it.
        if (stretch.open_start && !add(lofted({tube_wire(shifted(stretch.sections.front(), -open_beyond), radius),
                                               tube_wire(stretch.sections.front(), radius)},
                                              tool, tool, tool, tool))) {
          return none("kept region: the open start past " + body.edge_name(stretch.edge) + " does not join");
        }
        if (stretch.open_end && !add(lofted({tube_wire(stretch.sections.back(), radius),
                                             tube_wire(shifted(stretch.sections.back(), open_beyond), radius)},
                                            tool, tool, tool, tool))) {
          return none("kept region: the open end past " + body.edge_name(stretch.edge) + " does not join");
        }
        continue;
      }
      std::vector<TopoDS_Wire> wires;
      if (stretch.open_start) {
        wires.push_back(tube_wire(shifted(stretch.sections.front(), -open_beyond), radius));
      }
      for (const Section& s : stretch.sections) {
        wires.push_back(tube_wire(s, radius));
      }
      if (stretch.open_end) {
        wires.push_back(tube_wire(shifted(stretch.sections.back(), open_beyond), radius));
      }
      const ShapePtr tube = lofted(wires, tool, tool, at_start, at_end);
      if (!add(tube)) {
        return none(std::string("kept region: the tube round ") + body.edge_name(stretch.edge) +
                      (tube ? " does not join" : " does not loft"));
      }
    }
    if (region) {
      regions.push_back(region);
      region = nullptr;
    }
    // The selected edges' sides of their vertices cleared of the runs.
    for (const Side& side : sides) {
      if (side.run >= regions.size()) {
        continue;
      }
      const ShapePtr box = selected_side(side.p, side.toward, side.size, side.name, tool);
      if (!box) {
        return none("kept region: no box on the selected edge's side of a vertex");
      }
      const BooleanResult cleared = boolean(BooleanOp::Cut, {regions[side.run].get()}, *box);
      if (!cleared.touched.empty() && !cleared.touched.front()) {
        continue;
      }
      const ShapePtr kept = single(cleared);
      if (!kept) {
        return none("kept region: clearing the selected edge's side of a vertex leaves more than one solid");
      }
      regions[side.run] = kept;
    }
    sides.clear();
    if (!run_out) {
      continue;
    }
    for (std::size_t k = 0; k < stretches->size(); ++k) {
      const Stretch& stretch = (*stretches)[k];
      ShapePtr& run = regions[run_of[k]];
      for (const bool from_start : {true, false}) {
        if (from_start ? !stretch.from_selected : !stretch.to_selected) {
          continue;
        }
        // A run-out over an edge shorter than the dressup is wide: the flat
        // end instead.
        const Section& at_vertex_section = from_start ? stretch.sections.front() : stretch.sections.back();
        if (stretch.length < at_vertex_section.c1.Distance(at_vertex_section.c2)) {
          return none("run-out: " + body.edge_name(stretch.edge) + " is shorter than the dressup is wide");
        }
        // Sections from the selected edge's vertex on: the profile moved
        // towards the edge linearly with the length, from kBelow of the
        // depth below the full section there to the edge just before the
        // far vertex (kEarly).
        std::vector<Section> sections = stretch.sections;
        std::vector<double> lengths = stretch.lengths;
        if (!from_start) {
          std::reverse(sections.begin(), sections.end());
          std::reverse(lengths.begin(), lengths.end());
          for (Section& s : sections) {
            s.t.Reverse();
          }
          for (double& l : lengths) {
            l = stretch.length - l;
          }
        }
        const auto tau = [&](const Section& s, double along) {
          return s.depth * (-kBelow + (1.0 + kBelow) * along / ((1.0 - kEarly) * stretch.length));
        };
        std::vector<TopoDS_Wire> wires;
        const auto push = [&](const Section& s, double along) {
          const std::optional<TopoDS_Wire> wire = taper_wire(s, tau(s, along), wide);
          if (wire) {
            wires.push_back(*wire);
          }
          return wire.has_value();
        };
        bool made = push(shifted(sections.front(), -beyond), -beyond);
        for (std::size_t s = 0; made && s < sections.size(); ++s) {
          made = push(sections[s], lengths[s]);
        }
        made = made && push(shifted(sections.back(), beyond), stretch.length + beyond);
        if (!made) {
          return none("run-out: no taper sections over " + body.edge_name(stretch.edge));
        }
        const ShapePtr taper = lofted(wires, face_name(feature, "runout", body.edge_name(stretch.edge)), tool, tool, tool);
        if (!taper) {
          return none("run-out: the taper over " + body.edge_name(stretch.edge) + " does not loft");
        }
        const BooleanResult cut = boolean(BooleanOp::Cut, {run.get()}, *taper);
        if (!cut.touched.empty() && !cut.touched.front()) {
          continue; // (the taper misses the tube: nothing to take out)
        }
        run = single(cut);
        if (!run) {
          return none("run-out: the taper over " + body.edge_name(stretch.edge) + " does not cut");
        }
      }
    }
  }
  return regions;
}

bool holds_role(const Shape& shape, const std::string& feature, const std::string& role) {
  const std::string prefix = feature + ":" + role;
  for (int f = 0; f < shape.face_count(); ++f) {
    for (const std::string& name : shape.face_names(f)) {
      if (name.compare(0, prefix.size(), prefix) == 0 &&
          (name.size() == prefix.size() || name[prefix.size()] == '(' || name[prefix.size()] == '#')) {
        return true;
      }
    }
  }
  return false;
}

using EdgeFaces = NCollection_IndexedDataMap<TopoDS_Shape, NCollection_List<TopoDS_Shape>, TopTools_ShapeMapHasher>;

// True when one of the names is a face of the feature's own dressup: the
// feature's, and none of the run-out's tools or ends.
bool dressup_face(const NameList& names, const std::string& feature) {
  const std::string prefix = feature + ":";
  return std::any_of(names.begin(), names.end(), [&](const std::string& name) {
    return name.compare(0, prefix.size(), prefix) == 0 && name.compare(prefix.size(), 6, "runout") != 0;
  });
}

// The middle of an edge's curve.
gp_Pnt middle_of_edge(const TopoDS_Edge& edge) {
  const BRepAdaptor_Curve curve(edge);
  return curve.Value(0.5 * (curve.FirstParameter() + curve.LastParameter()));
}

// The face end at a transition's cap (its pieces, faces `caps` of `flat`,
// the result with flat ends; mitcad#2193): the dressup's cross-section in
// the plane normal to the edge at the vertex, exactly as the kernel built
// it there (the cap's edges on the dressup's faces), closed round the edge
// outside the body, and swept on past the vertex. The cross-section's ends
// go out of the material at right angles to the faces they lie on, so the
// tool crosses those faces there. Its face swept from the cross-section
// is <feature>:face_end(<selected edge>), the others
// `tool`. Null when it cannot be made (a concave edge, a cross-section that
// is not one open curve between the edge's two faces).
ShapePtr face_end_sweep(const std::string& feature, const Shape& body, const Shape& flat,
                       const std::vector<int>& caps, const Transition& transition, const EdgeFaces& faces_of,
                       double length, const std::string& tool, bool follow_circle = false) {
  if (caps.empty()) {
    return failed("face end: no cap");
  }
  const TopoDS_Face& face = flat.face(caps.front());
  const BRepAdaptor_Surface surface(face, false);
  if (surface.GetType() != GeomAbs_Plane) {
    return failed("face end: the cap " + transition.cap + " is not planar");
  }
  const gp_Pln plane = surface.Plane();
  const gp_Vec normal(plane.Axis().Direction());
  // The selected edge's faces at the vertex: their directions away from
  // the edge in the plane normal to it (a section of any size gives them).
  const TopoDS_Edge& edge = body.edge(transition.selected);
  const auto faces = two_faces(body, transition.selected);
  if (!faces) {
    return failed("face end: the selected edge is not between two faces");
  }
  const TopoDS_Face& a = body.face(faces->first);
  const TopoDS_Face& b = body.face(faces->second);
  const std::optional<bool> is_convex = convex(edge, a, b);
  if (!is_convex || !*is_convex) {
    return failed("face end: the selected edge is not convex");
  }
  TopoDS_Vertex first;
  TopoDS_Vertex last;
  TopExp::Vertices(edge, first, last);
  if (first.IsSame(last)) {
    return failed("face end: the selected edge is closed");
  }
  RunOutSize one;
  one.fillet = true;
  one.radius = 1.0;
  const std::optional<Section> s = section_at(edge, a, b, true, one, -1, at_vertex(edge, transition.vertex),
                                              transition.vertex.IsSame(last));
  if (!s) {
    return failed("face end: no section of the selected edge at the vertex");
  }
  // Along the edge on past the vertex: the cap's normal, that way.
  gp_Vec along = normal;
  if (along.Dot(gp_Vec(s->t)) < 0.0) {
    along.Reverse();
  }
  if (along.Dot(gp_Vec(s->t)) < 0.99) {
    return failed("face end: the cap does not lie in the plane normal to the edge");
  }
  const gp_Vec ea = unit(gp_Vec(s->p, s->c1));
  const gp_Vec eb = unit(gp_Vec(s->p, s->c2));
  // The cross-section: the edges of the cap's pieces on the dressup's
  // faces (the pieces may meet along the axis of a corner as tight as the
  // dressup is deep, the region kept round it in two parts there), copied
  // together so that they keep their common vertices.
  TopoDS_Compound bundle;
  BRep_Builder builder;
  builder.MakeCompound(bundle);
  int crossing = 0;
  NCollection_Map<TopoDS_Shape, TopTools_ShapeMapHasher> taken;
  for (const int cap : caps) {
    for (TopExp_Explorer it(flat.face(cap), TopAbs_EDGE); it.More(); it.Next()) {
      const int index = faces_of.FindIndex(it.Current());
      if (index == 0 || taken.Contains(it.Current())) {
        continue;
      }
      bool on_dressup = false;
      for (const TopoDS_Shape& next : faces_of(index)) {
        const int f = flat.face_index(next);
        on_dressup = on_dressup || (f >= 0 && dressup_face(flat.face_names(f), feature));
      }
      if (on_dressup) {
        taken.Add(it.Current());
        builder.Add(bundle, it.Current());
        ++crossing;
      }
    }
  }
  if (crossing == 0) {
    std::string around;
    for (const int cap : caps) {
      for (TopExp_Explorer it(flat.face(cap), TopAbs_EDGE); it.More(); it.Next()) {
        const int index = faces_of.FindIndex(it.Current());
        for (const TopoDS_Shape& next : index == 0 ? NCollection_List<TopoDS_Shape>() : faces_of(index)) {
          const int f = flat.face_index(next);
          if (f >= 0 && !flat.face_names(f).empty()) {
            around += " " + flat.face_names(f).front();
          }
        }
      }
    }
    return failed("face end: no edge of the cap on the dressup's faces; the cap's neighbors:" + around);
  }
  BRepBuilderAPI_Copy copy(bundle);
  const TopoDS_Shape cross = copy.Shape();
  // Its two ends: the vertices of one edge each.
  NCollection_IndexedDataMap<TopoDS_Shape, NCollection_List<TopoDS_Shape>, TopTools_ShapeMapHasher> ends;
  TopExp::MapShapesAndAncestors(cross, TopAbs_VERTEX, TopAbs_EDGE, ends);
  std::vector<TopoDS_Vertex> loose;
  for (int i = 1; i <= ends.Extent(); ++i) {
    if (ends(i).Extent() == 1) {
      loose.push_back(TopoDS::Vertex(ends.FindKey(i)));
    }
  }
  if (loose.size() != 2) {
    return failed("face end: the cross-section has " + std::to_string(loose.size()) + " ends (" +
                  std::to_string(crossing) + " edges)");
  }
  const gp_Pnt head = BRep_Tool::Pnt(loose[0]);
  const gp_Pnt tail = BRep_Tool::Pnt(loose[1]);
  // Which end lies on which face: the one nearer to that face's line.
  const auto off_line = [&](const gp_Pnt& q, const gp_Vec& on) {
    const gp_Vec v(s->p, q);
    return (v - on * v.Dot(on)).Magnitude();
  };
  const bool head_on_a = off_line(head, ea) < off_line(head, eb);
  const bool tail_on_a = off_line(tail, ea) < off_line(tail, eb);
  if (head_on_a == tail_on_a) {
    return failed("face end: both ends of the cross-section lie on one face's side");
  }
  // Out of the material at right angles to each face's line, and round
  // the edge outside the body.
  const gp_Vec out_a = unit(ea * ea.Dot(eb) - eb);
  const gp_Vec out_b = unit(eb * ea.Dot(eb) - ea);
  const double reach = std::max(head.Distance(s->p), tail.Distance(s->p));
  if (!(reach > 1.0e-6)) {
    return failed("face end: the cross-section has no size");
  }
  const auto in_plane = [&](const gp_Pnt& q) {
    return q.Translated(-normal * gp_Vec(plane.Location(), q).Dot(normal));
  };
  const gp_Pnt head_out = in_plane(head.Translated((head_on_a ? out_a : out_b) * reach));
  const gp_Pnt tail_out = in_plane(tail.Translated((tail_on_a ? out_a : out_b) * reach));
  const gp_Pnt far = in_plane(s->p.Translated(-unit(ea + eb) * (3.0 * reach)));
  NCollection_List<TopoDS_Shape> curves;
  for (TopExp_Explorer it(cross, TopAbs_EDGE); it.More(); it.Next()) {
    curves.Append(it.Current());
  }
  const TopoDS_Vertex at_head_out = BRepBuilderAPI_MakeVertex(head_out).Vertex();
  const TopoDS_Vertex at_tail_out = BRepBuilderAPI_MakeVertex(tail_out).Vertex();
  const TopoDS_Vertex at_far = BRepBuilderAPI_MakeVertex(far).Vertex();
  BRepBuilderAPI_MakeWire wire;
  wire.Add(curves);
  for (const auto& [from, to] : {std::make_pair(loose[1], at_tail_out), std::make_pair(at_tail_out, at_far),
                                 std::make_pair(at_far, at_head_out), std::make_pair(at_head_out, loose[0])}) {
    BRepBuilderAPI_MakeEdge side(from, to);
    if (!side.IsDone()) {
      return failed("face end: no side of the profile");
    }
    wire.Add(side.Edge());
  }
  if (!wire.IsDone()) {
    return failed("face end: the profile's wire does not close");
  }
  BRepBuilderAPI_MakeFace profile(plane, wire.Wire(), true);
  if (!profile.IsDone()) {
    return failed("face end: no profile face");
  }
  // The cross-section's edges in the profile, by their middles.
  std::vector<gp_Pnt> middles;
  for (TopExp_Explorer it(cross, TopAbs_EDGE); it.More(); it.Next()) {
    middles.push_back(middle_of_edge(TopoDS::Edge(it.Current())));
  }
  const std::string continued = face_name(feature, "face_end", body.edge_name(transition.selected));
  const auto named_sweep = [&](BRepBuilderAPI_MakeShape& maker) -> ShapePtr {
    build(maker);
    if (!maker.IsDone()) {
      return failed("face end: the cross-section does not sweep");
    }
    FaceNamer namer(maker.Shape());
    for (TopExp_Explorer it(profile.Face(), TopAbs_EDGE); it.More(); it.Next()) {
      const gp_Pnt middle = middle_of_edge(TopoDS::Edge(it.Current()));
      const bool on_cross = std::any_of(middles.begin(), middles.end(),
                                        [&](const gp_Pnt& m) { return m.Distance(middle) < 1.0e-6 * (1.0 + reach); });
      namer.generated(maker, it.Current(), on_cross ? continued : tool);
    }
    for (TopExp_Explorer it(maker.Shape(), TopAbs_FACE); it.More(); it.Next()) {
      if (!namer.named(it.Current())) {
        namer.add(it.Current(), tool);
      }
    }
    namer.finish();
    return namer.shape();
  };
  const BRepAdaptor_Curve path(edge);
  if (follow_circle && path.GetType() == GeomAbs_Circle) {
    // At a circular edge the tangent sweep leaves the original cone or
    // torus at the cap. Rotate its section about the same axis so the
    // end continues on that surface until it leaves the body.
    const gp_Circ circle = path.Circle();
    gp_Ax1 axis = circle.Axis();
    const gp_Vec radial(circle.Location(), s->p);
    const gp_Dir outward(radial);
    for (const gp_Pnt& point : {head, tail, head_out, tail_out, far}) {
      if (gp_Vec(circle.Location(), point).Dot(gp_Vec(outward)) <= 1.0e-6) {
        return failed("face end: the cross-section reaches the circular edge's axis");
      }
    }
    if (gp_Vec(axis.Direction()).Crossed(radial).Dot(along) < 0.0) {
      axis.Reverse();
    }
    // The local end must not wrap around to a remote part of the body.
    const double angle = std::min(kPi / 2.0, length / circle.Radius());
    BRepPrimAPI_MakeRevol revol(profile.Face(), axis, angle, true);
    return named_sweep(revol);
  }
  BRepPrimAPI_MakePrism prism(profile.Face(), along * length);
  return named_sweep(prism);
}

// The result with flat ends (`flat`) with each transition's flat end
// carried on as its face end: the face ends' sweeps, each clipped to the
// region kept round the unselected edges it runs on into (`regions`, its
// transition's run: the prism takes away the body's material only there),
// cut away. Null when one cannot be made.
ShapePtr face_ends(const std::string& feature, const Shape& body, const ShapePtr& flat,
                   const std::vector<ShapePtr>& regions, const std::vector<Transition>& transitions,
                   const std::string& tool, bool selected_alone) {
  // The sweeps run on past the regions.
  Bnd_Box box;
  for (const ShapePtr& region : regions) {
    BRepBndLib::Add(region->occt(), box);
  }
  if (box.IsVoid()) {
    return failed("face end: an empty region");
  }
  const double length = std::sqrt(box.SquareExtent()) + 1.0;
  EdgeFaces faces_of;
  TopExp::MapShapesAndAncestors(flat->occt(), TopAbs_EDGE, TopAbs_FACE, faces_of);
  std::vector<std::pair<ShapePtr, std::size_t>> sweeps; // with their runs
  for (const Transition& transition : transitions) {
    if (transition.run >= regions.size()) {
      return failed("face end: a vertex without its region");
    }
    std::vector<int> caps; // the cap's pieces
    const TopoDS_Edge& edge = body.edge(transition.selected);
    gp_Pnt point;
    gp_Vec tangent;
    if (selected_alone) {
      const BRepAdaptor_Curve curve(edge);
      curve.D1(BRep_Tool::Parameter(transition.vertex, edge), point, tangent);
      if (tangent.SquareMagnitude() <= 1.0e-24) {
        return failed("face end: no tangent at the isolated end");
      }
    }
    for (int f = 0; f < flat->face_count(); ++f) {
      if (selected_alone) {
        if (!face_matches(flat->face_names(f), tool)) {
          continue;
        }
        const BRepAdaptor_Surface surface(flat->face(f), false);
        // The clipped body's own cap already exists. It keeps the cutter's
        // name because the material beyond it was joined back before this
        // step. Match it to the transition by its plane.
        if (surface.GetType() != GeomAbs_Plane ||
            !surface.Plane().Axis().Direction().IsParallel(gp_Dir(tangent), 1.0e-9) ||
            surface.Plane().Distance(point) > 1.0e-6 * length) {
          continue;
        }
      } else if (!face_matches(flat->face_names(f), transition.cap)) {
        continue;
      }
      caps.push_back(f);
    }
    if (caps.empty()) {
      return failed("face end: the cap " + transition.cap + " is not in the result with flat ends");
    }
    const ShapePtr sweep =
        face_end_sweep(feature, body, *flat, caps, transition, faces_of, length, tool, selected_alone);
    if (!sweep) {
      return nullptr;
    }
    sweeps.emplace_back(sweep, transition.run);
  }
  ShapePtr result = flat;
  for (const auto& [sweep, run] : sweeps) {
    const BooleanResult clipped = boolean(BooleanOp::Intersect, {sweep.get()}, *regions[run]);
    if (clipped.pieces.empty()) {
      return failed("face end: the sweep misses the region");
    }
    for (const BooleanPiece& piece : clipped.pieces) {
      const BooleanResult made = boolean(BooleanOp::Cut, {result.get()}, *piece.shape);
      if (!made.touched.empty() && !made.touched.front()) {
        continue;
      }
      result = single(made);
      if (!result) {
        return failed("face end: cutting the clipped sweep away gives " + std::to_string(made.pieces.size()) +
                      " pieces");
      }
    }
  }
  return result;
}

} // namespace

namespace {

// The unit direction along `edge` past its vertex `vertex`, continuing the
// edge; none for an edge closed there or without a tangent.
std::optional<gp_Vec> past_end(const TopoDS_Edge& edge, const TopoDS_Vertex& vertex) {
  TopoDS_Vertex first;
  TopoDS_Vertex last;
  TopExp::Vertices(edge, first, last);
  if (first.IsNull() || last.IsNull() || first.IsSame(last) || (!first.IsSame(vertex) && !last.IsSame(vertex))) {
    return std::nullopt;
  }
  // (The curve's own parameters, whatever the edge's orientation: its
  // forward vertex is at the first.)
  const bool at_first = first.IsSame(vertex);
  const BRepAdaptor_Curve curve(edge);
  gp_Pnt p;
  gp_Vec d;
  curve.D1(at_first ? curve.FirstParameter() : curve.LastParameter(), p, d);
  if (d.Magnitude() < 1.0e-12) {
    return std::nullopt;
  }
  d.Normalize();
  return at_first ? -d : d;
}

// Whether a face beside `edge` narrows to nothing at the edge's vertex
// `vertex`: another edge of that face runs into the vertex from the same
// side, the two meeting tangentially (a cusp). The face, else -1.
int vanishing_face(const Shape& body, int edge, const TopoDS_Vertex& vertex, const gp_Vec& past) {
  for (const int f : faces_at_edge(body, edge)) {
    for (TopExp_Explorer it(body.face(f), TopAbs_EDGE); it.More(); it.Next()) {
      const TopoDS_Edge& other = TopoDS::Edge(it.Current());
      if (other.IsSame(body.edge(edge)) || BRep_Tool::Degenerated(other)) {
        continue;
      }
      const std::optional<gp_Vec> along = past_end(other, vertex);
      if (along && along->Angle(past) <= kTangentChainAngle) {
        return f;
      }
    }
  }
  return -1;
}

// The edge no set selects that continues the selected `edge` smoothly at
// its vertex `vertex`, where a face beside `edge` vanishes (mitcad#4087;
// partial_chains); -1 where there is none, or more than one.
int vanishing_continuation(const Shape& body, const EdgeContinuations& continuations, const std::vector<int>& owner,
                           int edge, const TopoDS_Vertex& vertex) {
  const std::optional<gp_Vec> past = past_end(body.edge(edge), vertex);
  if (!past) {
    return -1;
  }
  const int face = vanishing_face(body, edge, vertex, *past);
  if (face < 0) {
    return -1;
  }
  int found = -1;
  for (const int o : continuations.next(edge)) {
    if (owner[static_cast<std::size_t>(o)] >= 0) {
      continue;
    }
    TopoDS_Vertex first;
    TopoDS_Vertex last;
    TopExp::Vertices(body.edge(o), first, last);
    if (!first.IsSame(vertex) && !last.IsSame(vertex)) {
      continue; // (it continues the edge at its other end)
    }
    // (On the faces beyond: not along the face that vanishes.)
    const std::vector<int> faces = faces_at_edge(body, o);
    if (std::find(faces.begin(), faces.end(), face) != faces.end()) {
      continue;
    }
    if (found >= 0) {
      return -1;
    }
    found = o;
  }
  return found;
}

// The chain extended past its first or last edge where that edge ends at
// a vertex at which a face beside it vanishes and an unselected edge not
// in the chain continues it smoothly (vanishing_continuation): that edge
// added as the chain's first or last, unselected, and the chain
// `vanishing`. False, the chain as it was, where neither end is such a
// vertex (or one edge would close the chain round).
bool extend_where_vanishing(const Shape& body, const EdgeContinuations& continuations, const std::vector<int>& owner,
                            PartialChain& chain) {
  const std::size_t n = chain.edges.size();
  if (n == 0 || chain.closed) {
    return false;
  }
  // The chain's two ends: the vertices of its first and last edges that
  // the next edge along it does not share (both of a chain of one edge).
  const auto end_of = [&](bool at_last) {
    const TopoDS_Edge& edge = body.edge(chain.edges[at_last ? n - 1 : 0]);
    TopoDS_Vertex first;
    TopoDS_Vertex last;
    TopExp::Vertices(edge, first, last);
    if (n == 1) {
      return at_last ? last : first;
    }
    TopoDS_Vertex common;
    TopExp::CommonVertex(edge, body.edge(chain.edges[at_last ? n - 2 : 1]), common);
    return first.IsSame(common) ? last : first;
  };
  const auto in_chain = [&](int edge) {
    return std::find(chain.edges.begin(), chain.edges.end(), edge) != chain.edges.end();
  };
  int after = vanishing_continuation(body, continuations, owner, chain.edges[n - 1], end_of(true));
  int before = vanishing_continuation(body, continuations, owner, chain.edges[0], end_of(false));
  after = after >= 0 && in_chain(after) ? -1 : after;
  before = before >= 0 && in_chain(before) ? -1 : before;
  if ((after < 0 && before < 0) || after == before) {
    return false; // (none, or one edge closing the chain round)
  }
  if (after >= 0) {
    chain.edges.push_back(after);
    chain.selected.push_back(0);
    chain.added_last = true;
  }
  if (before >= 0) {
    chain.edges.insert(chain.edges.begin(), before);
    chain.selected.insert(chain.selected.begin(), 0);
    chain.added_first = true;
  }
  chain.vanishing = true;
  std::string listed;
  for (std::size_t i = 0; i < chain.edges.size(); ++i) {
    listed += std::string(chain.selected[i] != 0 ? " [selected] " : " ") + body.edge_name(chain.edges[i]);
  }
  runout_trace(std::string(chain.runs_on ? "a chain running on and " : "a chain ") +
               "ending where a face beside it vanishes:" + listed);
  return true;
}

// partial_chains' chamfer chains of selected edges only, ending at a vertex
// where a face beside the end edge vanishes and an unselected edge
// continues it smoothly (mitcad#4087): the kernel's chain does not run on
// there, as its faces are not tangent to each other across the vertex.
// The chains that run on (`chains`, collect's) are extended the same way
// where their first or last edge ends at such a vertex (mitcad#4156).
void add_vanishing_chains(const Shape& body, const std::vector<int>& owner, const std::vector<char>& chain_off,
                          BRepFilletAPI_LocalOperation& maker, std::vector<PartialChain>& chains) {
  std::optional<EdgeContinuations> continuations;
  for (PartialChain& chain : chains) {
    if (!chain.closed) {
      if (!continuations) {
        continuations.emplace(body);
      }
      extend_where_vanishing(body, *continuations, owner, chain);
    }
  }
  for (int ic = 1; ic <= maker.NbContours(); ++ic) {
    if (maker.Closed(ic) || maker.NbEdges(ic) < 1) {
      continue;
    }
    PartialChain chain;
    bool own = true;
    for (int ie = 1; ie <= maker.NbEdges(ic) && own; ++ie) {
      const int edge = body.edge_index(maker.Edge(ic, ie));
      const int set = edge < 0 ? -1 : owner[static_cast<std::size_t>(edge)];
      own = set >= 0 && (chain.set < 0 || set == chain.set);
      chain.set = set;
      chain.edges.push_back(edge);
      chain.selected.push_back(1);
    }
    if (!own || chain_off[static_cast<std::size_t>(chain.set)] == 0) {
      continue;
    }
    if (!continuations) {
      continuations.emplace(body);
    }
    if (extend_where_vanishing(body, *continuations, owner, chain)) {
      chains.push_back(std::move(chain));
    }
  }
}

} // namespace

PartialChain without_vanishing_ends(const PartialChain& chain) {
  if (!chain.vanishing || !chain.runs_on) {
    return chain;
  }
  PartialChain kernel = chain;
  if (kernel.added_last && !kernel.edges.empty()) {
    kernel.edges.pop_back();
    kernel.selected.pop_back();
  }
  if (kernel.added_first && !kernel.edges.empty()) {
    kernel.edges.erase(kernel.edges.begin());
    kernel.selected.erase(kernel.selected.begin());
  }
  kernel.vanishing = false;
  kernel.added_first = false;
  kernel.added_last = false;
  return kernel;
}

std::vector<PartialChain> partial_chains(const Shape& body, const std::vector<int>& owner,
                                         const std::vector<char>& chain_off, bool chamfer) {
  NCollection_Map<TopoDS_Shape, TopTools_ShapeMapHasher> selected;
  for (int edge = 0; edge < body.edge_count(); ++edge) {
    if (owner[static_cast<std::size_t>(edge)] >= 0) {
      selected.Add(body.edge(edge));
    }
  }
  const auto collect = [&](BRepFilletAPI_LocalOperation& maker) {
    std::vector<PartialChain> chains;
    for (int ic = 1; ic <= maker.NbContours(); ++ic) {
      PartialChain chain;
      bool mixed = false;
      bool unselected = false;
      for (int ie = 1; ie <= maker.NbEdges(ic); ++ie) {
        const int edge = body.edge_index(maker.Edge(ic, ie));
        if (edge < 0) {
          mixed = true;
          break;
        }
        const int own = owner[static_cast<std::size_t>(edge)];
        if (own < 0) {
          unselected = true;
        } else if (chain.set < 0) {
          chain.set = own;
        } else if (own != chain.set) {
          mixed = true;
        }
        chain.edges.push_back(edge);
        chain.selected.push_back(own >= 0 ? 1 : 0);
      }
      if (mixed || !unselected || chain.set < 0 || chain_off[static_cast<std::size_t>(chain.set)] == 0) {
        continue;
      }
      chain.closed = maker.Closed(ic);
      chain.runs_on = true;
      chains.push_back(std::move(chain));
    }
    return chains;
  };
  // As the dressups set their makers up (round_edges, bevel): the chains
  // stop where their edges turn unless the next edge is selected too.
  if (chamfer) {
    BRepFilletAPI_MakeChamfer maker(body.occt());
    maker.StopChainsAtTurns(selected);
    maker.SetTangentEdges(true); // as bevel's (mitcad#3038)
    for (int edge = 0; edge < body.edge_count(); ++edge) {
      if (owner[static_cast<std::size_t>(edge)] >= 0 && maker.Contour(body.edge(edge)) == 0) {
        maker.Add(1.0, body.edge(edge));
      }
    }
    std::vector<PartialChain> chains = collect(maker);
    add_vanishing_chains(body, owner, chain_off, maker, chains);
    return chains;
  }
  BRepFilletAPI_MakeFillet maker(body.occt());
  ride_as_asked(maker);
  maker.StopChainsAtTurns(selected);
  for (int edge = 0; edge < body.edge_count(); ++edge) {
    if (owner[static_cast<std::size_t>(edge)] >= 0 && maker.Contour(body.edge(edge)) == 0) {
      maker.Add(1.0, body.edge(edge));
    }
  }
  return collect(maker);
}

ShapePtr over_selected_edges(const std::string& feature, const Shape& body, const Shape& full,
                             const std::vector<PartialChain>& chains, ChainEnd end, bool selected_alone) {
  const std::string tool = face_name(feature, "runout_tool");
  std::vector<const PartialChain*> convex_chains;
  std::vector<const PartialChain*> concave_chains;
  bool use_isolated_ends = false;
  for (const PartialChain& chain : chains) {
    const std::optional<bool> is_convex = chain_convex(body, chain);
    if (!is_convex) {
      return failed("a chain's selected edge is neither convex nor concave");
    }
    (*is_convex ? convex_chains : concave_chains).push_back(&chain);
    if (selected_alone && !use_isolated_ends) {
      for (std::size_t i = 0; i < chain.edges.size(); ++i) {
        if (chain.selected[i] != 0 && BRepAdaptor_Curve(body.edge(chain.edges[i])).GetType() != GeomAbs_Line) {
          use_isolated_ends = true;
          break;
        }
      }
    }
  }
  // The face end takes material away: convex chains only.
  if (end == ChainEnd::Face && !concave_chains.empty()) {
    return failed("face end: a concave chain");
  }
  const bool run_out = end == ChainEnd::RunOut;
  std::vector<Transition> transitions;
  ShapePtr result = std::make_shared<Shape>(full);
  std::vector<ShapePtr> convex_regions;
  // Convex: the body's material inside the regions put back into the
  // dressup's result.
  if (!convex_chains.empty()) {
    convex_regions = kept_region(feature, body, convex_chains, end, tool, transitions);
    if (convex_regions.empty()) {
      return nullptr;
    }
    // The isolated ends already have the unselected part of the body.
    if (!use_isolated_ends) {
      for (const ShapePtr& region : convex_regions) {
        const BooleanResult kept = boolean(BooleanOp::Intersect, {&body}, *region);
        if (kept.pieces.empty()) {
          return failed("the body has nothing inside a region kept");
        }
        for (const BooleanPiece& piece : kept.pieces) {
          result = single(boolean(BooleanOp::Join, {result.get()}, *piece.shape));
          if (!result) {
            return failed("putting the body back inside a region kept gives more than one solid");
          }
        }
      }
    }
  }
  // Concave: the dressup's material inside the regions outside the body
  // taken away again.
  if (!concave_chains.empty()) {
    const std::vector<ShapePtr> regions = kept_region(feature, body, concave_chains, end, tool, transitions);
    if (regions.empty()) {
      return nullptr;
    }
    for (const ShapePtr& region : regions) {
      const BooleanResult outside = boolean(BooleanOp::Cut, {region.get()}, body);
      for (const BooleanPiece& piece : outside.pieces) {
        const BooleanResult made = boolean(BooleanOp::Cut, {result.get()}, *piece.shape);
        if (!made.touched.empty() && !made.touched.front()) {
          continue;
        }
        result = single(made);
        if (!result) {
          return failed("taking the dressup away outside the body gives more than one solid");
        }
      }
    }
  }
  // The flat ends carried on past their vertices as the face ends.
  if (end == ChainEnd::Face) {
    if (convex_regions.empty() || transitions.empty()) {
      return failed("face end: no vertex to end at");
    }
    result = face_ends(feature, body, result, convex_regions, transitions, tool, use_isolated_ends);
    if (!result) {
      return nullptr;
    }
  }
  // The tools' own faces lie past the dressup: none is left. With the
  // run-out the flat end's face is inside the taper too, and with the face
  // end the caps it carried on are gone (a face end that would cut on into
  // the material past the region, where the faces beyond the vertex turn
  // towards the dressup, leaves the region's or the prism's faces).
  for (const char* role : {"runout_tool", "runout_end", "runout_cap"}) {
    if (std::string(role) == "runout_end" && !run_out) {
      continue;
    }
    if (holds_role(*result, feature, role)) {
      // (For the trace: where each such piece lies, the middle of its box.)
      const std::string prefix = feature + ":" + role;
      for (int f = 0; f < result->face_count(); ++f) {
        const NameList& names = result->face_names(f);
        if (std::none_of(names.begin(), names.end(),
                         [&](const std::string& name) { return name.compare(0, prefix.size(), prefix) == 0; })) {
          continue;
        }
        Bnd_Box box;
        BRepBndLib::Add(result->face(f), box);
        if (box.IsVoid()) {
          continue;
        }
        double x0 = 0.0;
        double y0 = 0.0;
        double z0 = 0.0;
        double x1 = 0.0;
        double y1 = 0.0;
        double z1 = 0.0;
        box.Get(x0, y0, z0, x1, y1, z1);
        runout_trace(std::string("left over, ") + role + " from x " + std::to_string(x0) + " y " +
                     std::to_string(y0) + " z " + std::to_string(z0) + " to x " + std::to_string(x1) + " y " +
                     std::to_string(y1) + " z " + std::to_string(z1));
      }
      return failed(std::string("the result still shows the role ") + role);
    }
  }
  // Each selected edge keeps its dressup (mitcad#2972): where the dressup
  // is about as small as the geometry's tolerances (a 0.00002 bevel), the
  // booleans that put the body back round the unselected edges may merge
  // its faces away and leave the body's sharp edge, a valid solid without
  // the dressup asked for.
  for (const PartialChain& chain : chains) {
    for (std::size_t i = 0; i < chain.edges.size(); ++i) {
      if (chain.selected[i] == 0) {
        continue;
      }
      const std::string edge = body.edge_name(chain.edges[i]);
      // (A face's name, or a piece's: the name and #k.)
      const auto of_edge = [&](const std::string& name, const std::string& role) {
        const std::string own = feature + ":" + role + "(" + edge + ")";
        return name.compare(0, own.size(), own) == 0 && (name.size() == own.size() || name[own.size()] == '#');
      };
      bool kept = false;
      for (int f = 0; f < result->face_count() && !kept; ++f) {
        for (const std::string& name : result->face_names(f)) {
          if (of_edge(name, "fillet") || of_edge(name, "chamfer")) {
            kept = true;
            break;
          }
        }
      }
      if (!kept) {
        return failed("a selected edge's dressup is lost");
      }
    }
  }
  if (!is_valid(result->occt())) {
    return failed("the result is not valid");
  }
  result->copy_notes(full);
  return result;
}

namespace {

// A plane normal to a chain where a selected edge meets an unselected one:
// through the vertex, `out` along the chain away from the selected edge.
struct EndPlane {
  gp_Pnt p;
  gp_Dir out;
};

// The direction along `edge` out of it at its vertex `vertex`; none where
// the edge has no tangent there.
std::optional<gp_Dir> out_of(const TopoDS_Edge& edge, const TopoDS_Vertex& vertex) {
  const BRepAdaptor_Curve curve(edge);
  const double u = BRep_Tool::Parameter(vertex, edge);
  gp_Pnt p;
  gp_Vec d1;
  curve.D1(u, p, d1);
  if (d1.Magnitude() < 1.0e-12) {
    return std::nullopt;
  }
  const bool at_last = std::abs(u - curve.LastParameter()) < std::abs(u - curve.FirstParameter());
  return gp_Dir(at_last ? d1 : -d1);
}

// Points along an edge: its ends and three between.
std::vector<gp_Pnt> points_along(const TopoDS_Edge& edge) {
  const BRepAdaptor_Curve curve(edge);
  std::vector<gp_Pnt> points;
  for (int k = 0; k <= 4; ++k) {
    points.push_back(curve.Value(curve.FirstParameter() + 0.25 * k * (curve.LastParameter() - curve.FirstParameter())));
  }
  return points;
}

// Whether two edges run on one curve between the same ends.
bool same_edge(const TopoDS_Edge& a, const TopoDS_Edge& b, double within) {
  const std::vector<gp_Pnt> pa = points_along(a);
  const std::vector<gp_Pnt> pb = points_along(b);
  const bool forward = pa.front().Distance(pb.front()) <= within && pa.back().Distance(pb.back()) <= within;
  const bool backward = pa.front().Distance(pb.back()) <= within && pa.back().Distance(pb.front()) <= within;
  return (forward || backward) && pa[2].Distance(pb[2]) <= within;
}

// The smallest radius of curvature of an edge, at nine points along it;
// infinite for a straight edge.
double least_radius(const TopoDS_Edge& edge) {
  const BRepAdaptor_Curve curve(edge);
  if (curve.GetType() == GeomAbs_Line) {
    return std::numeric_limits<double>::infinity();
  }
  double most = 0.0;
  for (int k = 0; k <= 8; ++k) {
    const double u = curve.FirstParameter() + k * (curve.LastParameter() - curve.FirstParameter()) / 8.0;
    BRepLProp_CLProps props(curve, u, 2, 1.0e-9);
    most = std::max(most, std::abs(props.Curvature()));
  }
  return most > 0.0 ? 1.0 / most : std::numeric_limits<double>::infinity();
}

// Whether the dressup over the chain's whole length fails for the corners
// past its selected edges (mitcad#3595): an unselected edge of the chain
// bends more tightly than the dressup reaches from it (a bevel 16 wide
// round corners rounded with 3), while no selected edge does. Geometry
// only, no kernel and no boolean, so that a dressup whose whole chain fails
// for other reasons (the .f3d import's candidate definitions among them)
// fails as quickly as before and never pays for the part between the
// planes (bundle-dev-505: a reported design's fillet ran out of its time).
bool tighter_past_selected(const Shape& body, const PartialChain& chain) {
  const std::optional<std::vector<Stretch>> stretches = stretches_of(body, chain);
  if (!stretches || stretches->empty()) {
    return false;
  }
  double reach = 0.0;
  for (const Stretch& stretch : *stretches) {
    for (const Section& s : stretch.sections) {
      reach = std::max(reach, s.reach);
    }
  }
  if (!(reach > 0.0)) {
    return false;
  }
  const bool tight = std::any_of(stretches->begin(), stretches->end(), [&](const Stretch& stretch) {
    return stretch.curvature > 0.0 && 1.0 / stretch.curvature < reach;
  });
  if (!tight) {
    return false;
  }
  for (std::size_t i = 0; i < chain.edges.size(); ++i) {
    if (chain.selected[i] != 0 && least_radius(body.edge(chain.edges[i])) <= reach) {
      return false;
    }
  }
  return true;
}

// The space on the inner side of every plane (`out` points away from it): the
// box `about`, which holds the body and more, cut down to it. Null, said on
// the trace, where that is not one solid.
TopoDS_Shape space_behind(const Bnd_Box& about, const std::vector<EndPlane>& planes) {
  double x0 = 0.0;
  double y0 = 0.0;
  double z0 = 0.0;
  double x1 = 0.0;
  double y1 = 0.0;
  double z1 = 0.0;
  about.Get(x0, y0, z0, x1, y1, z1);
  TopoDS_Shape space = BRepPrimAPI_MakeBox(gp_Pnt(x0, y0, z0), gp_Pnt(x1, y1, z1)).Solid();
  for (const EndPlane& plane : planes) {
    const TopoDS_Face face = BRepBuilderAPI_MakeFace(gp_Pln(plane.p, plane.out)).Face();
    const TopoDS_Shape half = BRepPrimAPI_MakeHalfSpace(face, plane.p.Translated(-gp_Vec(plane.out))).Solid();
    BRepAlgoAPI_Common common(space, half);
    common.SetRunParallel(false);
    build(common);
    if (!common.IsDone() || common.HasErrors()) {
      runout_trace("alone: the space between the planes is not made");
      return TopoDS_Shape();
    }
    space = common.Shape();
  }
  TopoDS_Shape solid;
  int solids = 0;
  for (TopExp_Explorer it(space, TopAbs_SOLID); it.More(); it.Next()) {
    solid = it.Current();
    ++solids;
  }
  if (solids != 1) {
    runout_trace("alone: the space between the planes is " + std::to_string(solids) + " solids");
    return TopoDS_Shape();
  }
  return solid;
}

// `result` with the pieces of `rest` joined to it, in any order: a piece that
// touches nothing joined yet waits for the pieces between, as where two planes
// cut a wedge across the body and leave pieces of it apart from the dressed
// part (mitcad#4156). Null where they do not join into one solid.
ShapePtr joined_with(ShapePtr result, std::vector<ShapePtr> rest) {
  while (!rest.empty()) {
    std::vector<ShapePtr> later;
    for (const ShapePtr& piece : rest) {
      if (ShapePtr joined = single(boolean(BooleanOp::Join, {result.get()}, *piece))) {
        result = joined;
      } else {
        later.push_back(piece);
      }
    }
    if (later.size() == rest.size()) {
      return failed("alone: the dressed part and the rest of the body do not join into one solid");
    }
    rest = std::move(later);
  }
  return result;
}

} // namespace

ShapePtr dressed_alone(const std::string& feature, const Shape& body, const std::vector<PartialChain>& chains,
                       const DressPiece& dress) {
  const std::string tool = face_name(feature, "runout_tool");
  std::vector<EndPlane> planes;
  std::vector<std::pair<int, int>> selected; // (body edge, set)
  for (const PartialChain& chain : chains) {
    // (The face end takes material away: convex chains only.)
    const std::optional<bool> is_convex = chain_convex(body, chain);
    if (!is_convex || !*is_convex) {
      return failed("alone: a chain that is not convex");
    }
    // (Or ending where a face beside it vanishes, mitcad#4087.)
    if (!chain.vanishing && !tighter_past_selected(body, chain)) {
      return failed("alone: no corner past the selected edges is tighter than the dressup reaches");
    }
    const std::size_t n = chain.edges.size();
    for (std::size_t i = 0; i < n; ++i) {
      if (chain.selected[i] == 0) {
        continue;
      }
      selected.emplace_back(chain.edges[i], chain.set);
      const TopoDS_Edge& edge = body.edge(chain.edges[i]);
      for (const bool next : {false, true}) {
        if (!chain.closed && (next ? i + 1 == n : i == 0)) {
          continue; // (an open chain's end: the kernel ends the dressup there)
        }
        const std::size_t j = next ? (i + 1) % n : (i + n - 1) % n;
        if (j == i || chain.selected[j] != 0) {
          continue;
        }
        TopoDS_Vertex vertex;
        if (!TopExp::CommonVertex(edge, body.edge(chain.edges[j]), vertex) || vertex.IsNull()) {
          return failed("alone: no vertex between a selected edge and the next");
        }
        const std::optional<gp_Dir> out = out_of(edge, vertex);
        if (!out) {
          return failed("alone: no direction of a selected edge at its vertex");
        }
        planes.push_back({BRep_Tool::Pnt(vertex), *out});
      }
    }
  }
  if (planes.empty() || selected.empty()) {
    return failed("alone: no vertex where a selected edge meets an unselected one");
  }
  Bnd_Box box;
  BRepBndLib::Add(body.occt(), box);
  if (box.IsVoid()) {
    return failed("alone: an empty body");
  }
  const double size = std::sqrt(box.SquareExtent());
  const double within = 1.0e-6 * (1.0 + size);
  // No plane cuts a selected edge: every edge lies on the selected side of
  // every plane.
  for (const EndPlane& plane : planes) {
    for (const std::pair<int, int>& own : selected) {
      for (const gp_Pnt& q : points_along(body.edge(own.first))) {
        if (gp_Vec(plane.p, q).Dot(gp_Vec(plane.out)) > within) {
          return failed("alone: a plane at a selected edge's end cuts a selected edge");
        }
      }
    }
  }
  // The space on the selected side of every plane: a box round the body,
  // cut down to it.
  box.Enlarge(size + 1.0);
  const TopoDS_Shape solid = space_behind(box, planes);
  if (solid.IsNull()) {
    return nullptr;
  }
  std::vector<Shape::NamedFace> tool_faces;
  for (TopExp_Explorer it(solid, TopAbs_FACE); it.More(); it.Next()) {
    tool_faces.push_back({it.Current(), {tool}});
  }
  const Shape cutter(solid, tool_faces);
  // The part of the body between the planes that holds every selected
  // edge, each found there by its curve.
  const BooleanResult inside = boolean(BooleanOp::Intersect, {&body}, cutter);
  ShapePtr part;
  std::vector<std::pair<int, std::string>> edges;
  std::vector<ShapePtr> rest;
  for (const BooleanPiece& piece : inside.pieces) {
    std::vector<std::pair<int, std::string>> found;
    for (const std::pair<int, int>& own : selected) {
      for (int e = 0; e < piece.shape->edge_count(); ++e) {
        if (!BRep_Tool::Degenerated(piece.shape->edge(e)) && !piece.shape->edge_name(e).empty() &&
            same_edge(body.edge(own.first), piece.shape->edge(e), within)) {
          found.emplace_back(own.second, piece.shape->edge_name(e));
          break;
        }
      }
    }
    if (!part && found.size() == selected.size()) {
      part = piece.shape;
      edges = found;
    } else {
      rest.push_back(piece.shape);
    }
  }
  if (!part) {
    return failed("alone: no part between the planes holds every selected edge");
  }
  ShapePtr result;
  try {
    OCC_CATCH_SIGNALS
    fail_allocation_if_asked("edges dressed alone");
    result = dress(*part, edges);
  } catch (const Cancelled&) {
    throw;
  } catch (const Standard_Failure& failure) {
    return failed(std::string("alone: the dressup of the part failed: ") + failure.what());
  } catch (const std::bad_alloc&) {
    throw;
  } catch (const std::exception& error) {
    return failed(std::string("alone: the dressup of the part failed: ") + error.what());
  }
  if (!result) {
    return failed("alone: the dressup of the part is not made");
  }
  // The body beyond the planes, and the parts between them without the
  // selected edges, joined to it again.
  const BooleanResult beyond = boolean(BooleanOp::Cut, {&body}, cutter);
  for (const BooleanPiece& piece : beyond.pieces) {
    rest.push_back(piece.shape);
  }
  result = joined_with(result, std::move(rest));
  if (!result) {
    return nullptr;
  }
  if (!is_valid(result->occt())) {
    return failed("alone: the body with the dressed part is not valid");
  }
  return result;
}

ShapePtr ended_flat(const std::string& feature, const Shape& body, const Shape& flat,
                    const std::vector<PartialChain>& chains) {
  const std::string tool = face_name(feature, "runout_tool");
  // The vertices where a selected edge meets the unselected one, each with
  // the name of its flat end (as ChainEnd::Flat names it).
  std::vector<std::pair<TopoDS_Vertex, std::string>> ends;
  for (const PartialChain& chain : chains) {
    if (!chain.vanishing) {
      return failed("flat end: a chain whose face does not vanish at its end");
    }
    for (std::size_t i = 0; i + 1 < chain.edges.size(); ++i) {
      if (chain.selected[i] == chain.selected[i + 1]) {
        continue;
      }
      const int unselected = chain.selected[i] == 0 ? chain.edges[i] : chain.edges[i + 1];
      TopoDS_Vertex vertex;
      if (!TopExp::CommonVertex(body.edge(chain.edges[i]), body.edge(chain.edges[i + 1]), vertex) ||
          vertex.IsNull()) {
        return failed("flat end: no vertex between a selected edge and the next");
      }
      ends.emplace_back(vertex, face_name(feature, "runout_end", vertex_or_edge(body, vertex, unselected)));
    }
  }
  if (ends.empty()) {
    return failed("flat end: no vertex where a selected edge meets an unselected one");
  }
  Bnd_Box box;
  BRepBndLib::Add(body.occt(), box);
  const double within = box.IsVoid() ? 1.0e-6 : 1.0e-6 * (1.0 + std::sqrt(box.SquareExtent()));
  // The planes' faces left (named the tool's, or a piece of it, #k) are
  // the flat ends: each at one of those vertices.
  const auto of_tool = [&](const std::string& name) {
    return name.compare(0, tool.size(), tool) == 0 && (name.size() == tool.size() || name[tool.size()] == '#');
  };
  std::vector<Shape::NamedFace> faces;
  int flat_ends = 0;
  for (int f = 0; f < flat.face_count(); ++f) {
    NameList names = flat.face_names(f);
    if (std::any_of(names.begin(), names.end(), of_tool)) {
      const std::string* end = nullptr;
      for (const auto& [vertex, name] : ends) {
        BRepExtrema_DistShapeShape distance(flat.face(f), vertex);
        if (distance.IsDone() && distance.NbSolution() > 0 &&
            distance.Value() <= within + 2.0 * BRep_Tool::Tolerance(vertex)) {
          end = &name;
          break;
        }
      }
      if (end == nullptr) {
        return failed("flat end: a face of the planes is left away from the vertices where the faces vanish");
      }
      for (std::string& name : names) {
        if (of_tool(name)) {
          name = *end + name.substr(tool.size());
        }
      }
      ++flat_ends;
    }
    faces.push_back({flat.face(f), names});
  }
  if (flat_ends == 0) {
    return failed("flat end: no face of its own at the vertices");
  }
  ShapePtr result = std::make_shared<Shape>(flat.occt(), faces);
  result->copy_notes(flat);
  int solids = 0;
  for (TopExp_Explorer it(result->occt(), TopAbs_SOLID); it.More(); it.Next()) {
    ++solids;
  }
  if (solids != 1 || !is_valid(result->occt())) {
    return failed("flat end: the result is not one valid solid");
  }
  // Each selected edge keeps its bevel.
  for (const PartialChain& chain : chains) {
    for (std::size_t i = 0; i < chain.edges.size(); ++i) {
      if (chain.selected[i] == 0) {
        continue;
      }
      bool kept = false;
      for (const char* role : {":chamfer(", ":fillet("}) {
        const std::string own = feature + role + body.edge_name(chain.edges[i]) + ")";
        for (int f = 0; f < result->face_count() && !kept; ++f) {
          for (const std::string& name : result->face_names(f)) {
            kept = kept ||
                   (name.compare(0, own.size(), own) == 0 && (name.size() == own.size() || name[own.size()] == '#'));
          }
        }
      }
      if (!kept) {
        return failed("flat end: a selected edge's bevel or rounding is lost");
      }
    }
  }
  runout_trace("flat end where the faces vanish: built");
  return result;
}

namespace {

// Whether a point of a straight edge's line lies on its segment (`within`
// of it, between its ends).
bool on_segment(const gp_Pnt& q, const gp_Pnt& a, const gp_Pnt& b, double within) {
  const gp_Vec ab(a, b);
  const double length = ab.Magnitude();
  if (!(length > within)) {
    return false;
  }
  const gp_Vec u = ab / length;
  const gp_Vec aq(a, q);
  const double along = aq.Dot(u);
  return along >= -within && along <= length + within && (aq - u * along).Magnitude() <= within;
}

// The solid on the kept side of every plane (`out` points away from it): a
// box round the body cut down to it; null where it is not one solid.
std::optional<TopoDS_Shape> space_before(const Shape& body, const std::vector<EndPlane>& planes) {
  Bnd_Box box;
  BRepBndLib::Add(body.occt(), box);
  if (box.IsVoid()) {
    return std::nullopt;
  }
  box.Enlarge(std::sqrt(box.SquareExtent()) + 1.0);
  double x0 = 0.0;
  double y0 = 0.0;
  double z0 = 0.0;
  double x1 = 0.0;
  double y1 = 0.0;
  double z1 = 0.0;
  box.Get(x0, y0, z0, x1, y1, z1);
  TopoDS_Shape space = BRepPrimAPI_MakeBox(gp_Pnt(x0, y0, z0), gp_Pnt(x1, y1, z1)).Solid();
  for (const EndPlane& plane : planes) {
    const TopoDS_Face face = BRepBuilderAPI_MakeFace(gp_Pln(plane.p, plane.out)).Face();
    const TopoDS_Shape half = BRepPrimAPI_MakeHalfSpace(face, plane.p.Translated(-gp_Vec(plane.out))).Solid();
    BRepAlgoAPI_Common common(space, half);
    common.SetRunParallel(false);
    build(common);
    if (!common.IsDone() || common.HasErrors()) {
      return std::nullopt;
    }
    space = common.Shape();
  }
  TopoDS_Shape solid;
  int solids = 0;
  for (TopExp_Explorer it(space, TopAbs_SOLID); it.More(); it.Next()) {
    solid = it.Current();
    ++solids;
  }
  if (solids != 1) {
    return std::nullopt;
  }
  return solid;
}

} // namespace

ShapePtr rounded_past_end_faces(const std::string& feature, const Shape& body, const std::vector<int>& owner,
                                const std::function<double(int)>& radius_of, const DressPart& dress) {
  const std::string tool = face_name(feature, "runout_tool");
  std::vector<int> selected;
  for (int e = 0; e < body.edge_count() && e < static_cast<int>(owner.size()); ++e) {
    if (owner[static_cast<std::size_t>(e)] >= 0) {
      selected.push_back(e);
    }
  }
  if (selected.empty()) {
    return failed("past end faces: no selected edge");
  }
  // (A short chain only, each of its edges at such an end: a rounding of
  // many edges that fails, as the .f3d import's candidate definitions of a
  // fin's and its legs' roundings do, never pays for this, bundle-dev-526.)
  if (selected.size() > 2) {
    return failed("past end faces: more than two selected edges");
  }
  Bnd_Box bounds;
  BRepBndLib::Add(body.occt(), bounds);
  if (bounds.IsVoid()) {
    return failed("past end faces: an empty body");
  }
  const double size = std::sqrt(bounds.SquareExtent());
  const double within = 1.0e-6 * (1.0 + size);
  using Ancestors = NCollection_IndexedDataMap<TopoDS_Shape, NCollection_List<TopoDS_Shape>, TopTools_ShapeMapHasher>;
  Ancestors faces_at;
  Ancestors edges_at;
  TopExp::MapShapesAndUniqueAncestors(body.occt(), TopAbs_VERTEX, TopAbs_FACE, faces_at);
  TopExp::MapShapesAndUniqueAncestors(body.occt(), TopAbs_VERTEX, TopAbs_EDGE, edges_at);
  // The ends where the rounding's section reaches the end face only past
  // where a face beside the edge has ended (geometry only).
  struct End {
    int edge = -1;
    TopoDS_Vertex vertex;
  };
  std::vector<End> ends;
  std::vector<EndPlane> planes;
  for (const int e : selected) {
    const TopoDS_Edge& edge = body.edge(e);
    if (BRepAdaptor_Curve(edge).GetType() != GeomAbs_Line) {
      return failed("past end faces: a selected edge that is not straight");
    }
    const auto faces = two_faces(body, e);
    if (!faces) {
      return failed("past end faces: a selected edge not between two faces");
    }
    const TopoDS_Face& a = body.face(faces->first);
    const TopoDS_Face& b = body.face(faces->second);
    if (BRepAdaptor_Surface(a, false).GetType() != GeomAbs_Plane ||
        BRepAdaptor_Surface(b, false).GetType() != GeomAbs_Plane) {
      return failed("past end faces: a face beside a selected edge that is not a plane");
    }
    const std::optional<bool> is_convex = convex(edge, a, b);
    if (!is_convex || !*is_convex) {
      return failed("past end faces: a selected edge that is not convex");
    }
    const double radius = radius_of(e);
    if (!(radius > 0.0)) {
      return failed("past end faces: a selected edge without a constant radius");
    }
    TopoDS_Vertex first;
    TopoDS_Vertex last;
    TopExp::Vertices(edge, first, last);
    const double length = BRep_Tool::Pnt(first).Distance(BRep_Tool::Pnt(last));
    for (const TopoDS_Vertex& vertex : {first, last}) {
      const int iv = faces_at.FindIndex(vertex);
      const int ie = edges_at.FindIndex(vertex);
      if (vertex.IsNull() || iv == 0 || ie == 0) {
        continue;
      }
      // (A vertex another selected edge goes on from is no end.)
      bool inner = false;
      for (const TopoDS_Shape& other : edges_at.FindFromIndex(ie)) {
        const int index = body.edge_index(other);
        inner = inner || (index >= 0 && index != e && owner[static_cast<std::size_t>(index)] >= 0);
      }
      if (inner) {
        continue;
      }
      // The one face at the vertex besides the edge's two: a plane.
      std::vector<int> others;
      for (const TopoDS_Shape& face : faces_at.FindFromIndex(iv)) {
        const int index = body.face_index(face);
        if (index >= 0 && index != faces->first && index != faces->second &&
            std::find(others.begin(), others.end(), index) == others.end()) {
          others.push_back(index);
        }
      }
      if (others.size() != 1) {
        continue;
      }
      const TopoDS_Face& end_face = body.face(others.front());
      const BRepAdaptor_Surface end_surface(end_face, false);
      if (end_surface.GetType() != GeomAbs_Plane) {
        continue;
      }
      RunOutSize rounding;
      rounding.fillet = true;
      rounding.radius = radius;
      const std::optional<Section> s =
          section_at(edge, a, b, true, rounding, -1, at_vertex(edge, vertex), vertex.IsSame(last));
      if (!s) {
        continue;
      }
      // Where the contact lines on the two faces meet the end face's plane,
      // along the edge past the vertex (negative: before it).
      const gp_Pln end_plane = end_surface.Plane();
      const gp_Vec n(end_plane.Axis().Direction());
      const double across = n.Dot(gp_Vec(s->t));
      if (std::abs(across) < 1.0e-9) {
        continue;
      }
      const auto meets = [&](const gp_Pnt& p) { return gp_Vec(p, end_plane.Location()).Dot(n) / across; };
      const double on_a = meets(s->c1);
      const double on_b = meets(s->c2);
      bool leaves = false;
      for (const auto& [contact, at, face] :
           {std::make_tuple(s->c1, on_a, &a), std::make_tuple(s->c2, on_b, &b)}) {
        if (at > within) {
          const gp_Pnt q = contact.Translated(gp_Vec(s->t) * at);
          leaves = leaves || BRepClass_FaceClassifier(*face, q, within).State() == TopAbs_OUT;
        }
      }
      // (The end face slants across the section: the other contact meets
      // it at the vertex or before, as the bevel on the cap.)
      if (!leaves || !(std::min(on_a, on_b) <= within)) {
        continue;
      }
      // The plane a tenth of the radius before the section first meets
      // the end face.
      const double back = std::min({0.0, on_a, on_b}) - 0.1 * radius;
      if (-back >= length - within) {
        return failed("past end faces: the edge is shorter than its rounding's end");
      }
      ends.push_back({e, vertex});
      planes.push_back({s->p.Translated(gp_Vec(s->t) * back), s->t});
    }
  }
  if (ends.empty()) {
    return failed("past end faces: no end where the rounding leaves a face beside its edge before the end face");
  }
  for (const int e : selected) {
    if (std::none_of(ends.begin(), ends.end(), [&](const End& end) { return end.edge == e; })) {
      return failed("past end faces: a selected edge without such an end");
    }
  }
  runout_trace("past end faces: " + std::to_string(ends.size()) + " ends");
  // Every other selected edge on the kept side of every plane.
  for (const EndPlane& plane : planes) {
    for (const int e : selected) {
      if (std::any_of(ends.begin(), ends.end(), [&](const End& end) { return end.edge == e; })) {
        continue;
      }
      for (const gp_Pnt& q : points_along(body.edge(e))) {
        if (gp_Vec(plane.p, q).Dot(gp_Vec(plane.out)) > within) {
          return failed("past end faces: a plane cuts another selected edge");
        }
      }
    }
  }
  const std::optional<TopoDS_Shape> space = space_before(body, planes);
  if (!space) {
    return failed("past end faces: the space before the planes is not one solid");
  }
  std::vector<Shape::NamedFace> tool_faces;
  for (TopExp_Explorer it(*space, TopAbs_FACE); it.More(); it.Next()) {
    tool_faces.push_back({it.Current(), {tool}});
  }
  const Shape cutter(*space, tool_faces);
  // The part before the planes that holds every selected edge (each cut
  // edge as its piece there), and the rest of the body.
  const BooleanResult inside = boolean(BooleanOp::Intersect, {&body}, cutter);
  ShapePtr part;
  std::vector<std::tuple<int, std::string, std::string>> edges;
  std::vector<ShapePtr> rest;
  for (const BooleanPiece& piece : inside.pieces) {
    std::vector<std::tuple<int, std::string, std::string>> found;
    for (const int e : selected) {
      const gp_Pnt a = BRep_Tool::Pnt(TopExp::FirstVertex(body.edge(e)));
      const gp_Pnt b = BRep_Tool::Pnt(TopExp::LastVertex(body.edge(e)));
      std::string best;
      double longest = 0.0;
      for (int k = 0; k < piece.shape->edge_count(); ++k) {
        const TopoDS_Edge& candidate = piece.shape->edge(k);
        if (BRep_Tool::Degenerated(candidate) || piece.shape->edge_name(k).empty() ||
            BRepAdaptor_Curve(candidate).GetType() != GeomAbs_Line) {
          continue;
        }
        const gp_Pnt p = BRep_Tool::Pnt(TopExp::FirstVertex(candidate));
        const gp_Pnt q = BRep_Tool::Pnt(TopExp::LastVertex(candidate));
        if (on_segment(p, a, b, within) && on_segment(q, a, b, within) && p.Distance(q) > longest) {
          longest = p.Distance(q);
          best = piece.shape->edge_name(k);
        }
      }
      if (!best.empty()) {
        found.emplace_back(owner[static_cast<std::size_t>(e)], best, body.edge_name(e));
      }
    }
    if (!part && found.size() == selected.size()) {
      part = piece.shape;
      edges = found;
    } else {
      rest.push_back(piece.shape);
    }
  }
  if (!part) {
    return failed("past end faces: no part before the planes holds every selected edge");
  }
  ShapePtr result;
  try {
    OCC_CATCH_SIGNALS
    result = dress(*part, edges);
  } catch (const Cancelled&) {
    throw;
  } catch (const Standard_Failure& failure) {
    return failed(std::string("past end faces: the rounding of the part failed: ") + failure.what());
  } catch (const std::bad_alloc&) {
    throw;
  } catch (const std::exception& error) {
    return failed(std::string("past end faces: the rounding of the part failed: ") + error.what());
  }
  if (!result) {
    return failed("past end faces: the rounding of the part is not made");
  }
  const BooleanResult beyond = boolean(BooleanOp::Cut, {&body}, cutter);
  for (const BooleanPiece& piece : beyond.pieces) {
    rest.push_back(piece.shape);
  }
  for (const ShapePtr& piece : rest) {
    result = single(boolean(BooleanOp::Join, {result.get()}, *piece));
    if (!result) {
      return failed("past end faces: the rounded part and the rest of the body do not join into one solid");
    }
  }
  // Each end's section, as the kernel built it in its plane, carried
  // straight on: the material inside it that joins the section taken away.
  const double length = size + 1.0;
  for (std::size_t k = 0; k < ends.size(); ++k) {
    const EndPlane& plane = planes[k];
    const gp_Pln cut(plane.p, plane.out);
    std::vector<int> caps;
    for (int f = 0; f < result->face_count(); ++f) {
      if (!face_matches(result->face_names(f), tool)) {
        continue;
      }
      const BRepAdaptor_Surface surface(result->face(f), false);
      if (surface.GetType() == GeomAbs_Plane &&
          surface.Plane().Axis().Direction().IsParallel(plane.out, 1.0e-9) &&
          cut.Distance(surface.Plane().Location()) <= within) {
        caps.push_back(f);
      }
    }
    if (caps.empty()) {
      return failed("past end faces: no flat end in the plane");
    }
    NCollection_IndexedDataMap<TopoDS_Shape, NCollection_List<TopoDS_Shape>, TopTools_ShapeMapHasher> faces_of;
    TopExp::MapShapesAndAncestors(result->occt(), TopAbs_EDGE, TopAbs_FACE, faces_of);
    Transition transition;
    transition.selected = ends[k].edge;
    transition.vertex = ends[k].vertex;
    transition.cap = tool;
    const ShapePtr prism = face_end_sweep(feature, body, *result, caps, transition, faces_of, length, tool);
    if (!prism) {
      return nullptr;
    }
    // (Only the material inside the prism that joins the flat end: the
    // rounding ends where it leaves the body.)
    const BooleanResult inside_prism = boolean(BooleanOp::Intersect, {prism.get()}, *result);
    bool joined = false;
    for (const BooleanPiece& piece : inside_prism.pieces) {
      bool touches = false;
      for (const int cap : caps) {
        BRepExtrema_DistShapeShape distance(piece.shape->occt(), result->face(cap));
        touches = touches || (distance.IsDone() && distance.Value() <= 1.0e3 * within);
      }
      if (!touches) {
        continue;
      }
      const BooleanResult made = boolean(BooleanOp::Cut, {result.get()}, *piece.shape);
      if (!made.touched.empty() && !made.touched.front()) {
        continue;
      }
      ShapePtr cut_away = single(made);
      if (!cut_away) {
        return failed("past end faces: cutting the section's sweep away gives " +
                      std::to_string(made.pieces.size()) + " pieces");
      }
      result = cut_away;
      joined = true;
      // (The caps are gone or moved: the next piece is measured against
      // the faces as they are now.)
      break;
    }
    if (!joined) {
      return failed("past end faces: the section's sweep takes nothing away");
    }
  }
  if (holds_role(*result, feature, "runout_tool")) {
    return failed("past end faces: the result still shows the tools' faces");
  }
  for (const int e : selected) {
    const std::string own = feature + ":fillet(" + body.edge_name(e) + ")";
    bool kept = false;
    for (int f = 0; f < result->face_count() && !kept; ++f) {
      for (const std::string& name : result->face_names(f)) {
        kept = kept || name.compare(0, own.size(), own) == 0;
      }
    }
    if (!kept) {
      return failed("past end faces: a selected edge's rounding is lost");
    }
  }
  int solids = 0;
  for (TopExp_Explorer it(result->occt(), TopAbs_SOLID); it.More(); it.Next()) {
    ++solids;
  }
  if (solids != 1 || !is_valid(result->occt())) {
    return failed("past end faces: the result is not one valid solid");
  }
  return result;
}

} // namespace mitcad::geometry::detail
