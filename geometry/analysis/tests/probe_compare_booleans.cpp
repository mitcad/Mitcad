// SPDX-License-Identifier: MIT
// Where the boolean differences of two nearly coincident bodies spend their
// time (mitcad#5280): the comparison of an import's final body with the
// stored one (geometry/analysis/src/compare.cpp, `differences`) builds
// a - b and b - a from one intersection of the two, with the same options
// as here (non-destructive, fuzzy 1e-4 by default), and on one design
// neither finished within its time. The bodies come as the kernel's B-rep
// data (`.bin`, BinTools; the import writes the final bodies so with
// MITCAD_IMPORT_DUMP and MITCAD_IMPORT_TRACE).
//
// Prints, one item per line:
//   shape <a|b> solids <n> faces <n> volume <mm3> area <mm2> tolerance vertex <mm> edge <mm> face <mm>
//   tolerant <a|b> <vertex|edge> <i> tolerance <mm> [<type> length <mm>] at <x> <y> <z>
//                                        the --most vertices and edges of
//                                        the largest tolerances over
//                                        0.001 mm
//   intersection stage <name> <s>        each stage of the intersection
//                                        (init, VV, VE, VF, EE, EF, FF) and
//                                        "rest" (the intersection's own
//                                        work after them: split edges,
//                                        section blocks, p-curves)
//   intersection <s> <done|stopped|failed>
//   cut <a-b|b-a> build <s> <done|stopped|failed|not run>
//   cut <a-b|b-a> result solids <n> volume <mm3>
// with --pairs the intersection of every pair of faces whose boxes
// meet, timed one by one as the face/face stage runs it:
//   pair <i> <j> <s> s: a <type> <area> mm2 at <x> <y> <z> | b <type> <area> mm2 at <x> <y> <z>; curves <n> tangent <0|1> done <0|1>
// (each pair of --report seconds or more as it finishes, then the --most
// slowest, the index that of the face in the shape's face map, from 1),
// and
//   pairs <n> in <s> s
// and with --edges the intersection of every edge of each shape with every
// face of the other whose boxes meet, timed one by one as the edge/face
// stage runs it (without its quick check of an edge lying on the face):
//   edge <a|b> <i> face <j> <s> s: edge <type> tolerance <mm> length <mm> at <x> <y> <z> | face <type> <area> mm2 at <x> <y> <z>; parts <n> distance <mm|none> done <0|1>; apart <mm> to <mm> (<n> of <m> points)
// (the edge's index in its shape's edge map, the face's in the other's
// face map; "apart" the nearest and farthest of points along the edge
// from the face's surface, -1 where none projects; each pair of --report
// seconds or more, then the --most slowest), and
//   edge pairs <n> in <s> s [stopped]
// (stopped after --seconds).
//
// test_probe_compare_booleans <a.bin> <b.bin> [--fuzzy MM] [--seconds S]
//                             [--no-cuts] [--pairs] [--edges] [--most N]
//                             [--report S]
//
// --no-cuts leaves the shape, tolerant, intersection and cut lines out: the
// pairs alone, for a run beside the one with the cuts (mitcad#5994).
// --seconds (default 60) stops the cuts, as the comparison's deadline
// does, and the edge pairs.
// Exits 2 when a body cannot be read, else 0: the caller reads the lines.

#include <algorithm>
#include <chrono>
#include <cmath>
#include <cstdio>
#include <cstdlib>
#include <string>
#include <utility>
#include <vector>

#include <BOPAlgo_BOP.hxx>
#include <BOPAlgo_Operation.hxx>
#include <BOPAlgo_PaveFiller.hxx>
#include <BRepAdaptor_Curve.hxx>
#include <BRepAdaptor_Surface.hxx>
#include <BRepBndLib.hxx>
#include <BRepGProp.hxx>
#include <BRep_Tool.hxx>
#include <BinTools.hxx>
#include <Bnd_Box.hxx>
#include <GProp_GProps.hxx>
#include <GeomAbs_CurveType.hxx>
#include <GeomAbs_SurfaceType.hxx>
#include <GeomAPI_ProjectPointOnSurf.hxx>
#include <Geom_Surface.hxx>
#include <IntTools_Context.hxx>
#include <IntTools_EdgeFace.hxx>
#include <IntTools_FaceFace.hxx>
#include <Message_ProgressIndicator.hxx>
#include <Message_ProgressRange.hxx>
#include <Message_ProgressScope.hxx>
#include <NCollection_IndexedMap.hxx>
#include <NCollection_List.hxx>
#include <Standard_Failure.hxx>
#include <TopExp.hxx>
#include <TopExp_Explorer.hxx>
#include <TopTools_ShapeMapHasher.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Edge.hxx>
#include <TopoDS_Face.hxx>
#include <TopoDS_Shape.hxx>
#include <TopoDS_Vertex.hxx>
#include <gp_Pnt.hxx>

namespace {

using Clock = std::chrono::steady_clock;

double since(Clock::time_point start) { return std::chrono::duration<double>(Clock::now() - start).count(); }

// A progress indicator that shows nothing and stops the algorithm at the
// deadline.
class Timer final : public Message_ProgressIndicator {
public:
  explicit Timer(Clock::time_point deadline) : m_deadline(deadline) {}

protected:
  bool UserBreak() override { return Clock::now() >= m_deadline; }
  void Show(const Message_ProgressScope&, const bool) override {}

private:
  Clock::time_point m_deadline;
};

// The intersection of the arguments with each of its stages timed.
class TimedFiller final : public BOPAlgo_PaveFiller {
public:
  std::vector<std::pair<std::string, double>> stages;

protected:
  void Init(const Message_ProgressRange& range) override {
    const Stage stage(*this, "init");
    BOPAlgo_PaveFiller::Init(range);
  }
  void PerformVV(const Message_ProgressRange& range) override {
    const Stage stage(*this, "VV");
    BOPAlgo_PaveFiller::PerformVV(range);
  }
  void PerformVE(const Message_ProgressRange& range) override {
    const Stage stage(*this, "VE");
    BOPAlgo_PaveFiller::PerformVE(range);
  }
  void PerformVF(const Message_ProgressRange& range) override {
    const Stage stage(*this, "VF");
    BOPAlgo_PaveFiller::PerformVF(range);
  }
  void PerformEE(const Message_ProgressRange& range) override {
    const Stage stage(*this, "EE");
    BOPAlgo_PaveFiller::PerformEE(range);
  }
  void PerformEF(const Message_ProgressRange& range) override {
    const Stage stage(*this, "EF");
    BOPAlgo_PaveFiller::PerformEF(range);
  }
  void PerformFF(const Message_ProgressRange& range) override {
    const Stage stage(*this, "FF");
    BOPAlgo_PaveFiller::PerformFF(range);
  }

private:
  // Records its stage's time when it ends, also by an exception.
  class Stage {
  public:
    Stage(TimedFiller& owner, const char* name) : m_owner(owner), m_name(name), m_start(Clock::now()) {}
    Stage(const Stage&) = delete;
    Stage& operator=(const Stage&) = delete;
    ~Stage() { m_owner.stages.emplace_back(m_name, since(m_start)); }

  private:
    TimedFiller& m_owner;
    const char* m_name;
    Clock::time_point m_start;
  };
};

const char* type_name(GeomAbs_SurfaceType type) {
  switch (type) {
  case GeomAbs_Plane:
    return "plane";
  case GeomAbs_Cylinder:
    return "cylinder";
  case GeomAbs_Cone:
    return "cone";
  case GeomAbs_Sphere:
    return "sphere";
  case GeomAbs_Torus:
    return "torus";
  case GeomAbs_BezierSurface:
    return "bezier";
  case GeomAbs_BSplineSurface:
    return "bspline";
  case GeomAbs_SurfaceOfRevolution:
    return "revolution";
  case GeomAbs_SurfaceOfExtrusion:
    return "extrusion";
  case GeomAbs_OffsetSurface:
    return "offset";
  default:
    return "other";
  }
}

bool read_shape(const char* path, TopoDS_Shape& shape) {
  try {
    return BinTools::Read(shape, path) && !shape.IsNull();
  } catch (const Standard_Failure&) {
    return false;
  }
}

double volume_of(const TopoDS_Shape& shape) {
  double total = 0.0;
  for (TopExp_Explorer it(shape, TopAbs_SOLID); it.More(); it.Next()) {
    GProp_GProps props;
    BRepGProp::VolumeProperties(it.Current(), props);
    total += std::abs(props.Mass());
  }
  return total;
}

double area_of(const TopoDS_Shape& shape) {
  GProp_GProps props;
  BRepGProp::SurfaceProperties(shape, props);
  return props.Mass();
}

int count(const TopoDS_Shape& shape, TopAbs_ShapeEnum kind) {
  NCollection_IndexedMap<TopoDS_Shape, TopTools_ShapeMapHasher> items;
  TopExp::MapShapes(shape, kind, items);
  return items.Extent();
}

void describe(const char* which, const TopoDS_Shape& shape) {
  double vertex = 0.0;
  double edge = 0.0;
  double face = 0.0;
  for (TopExp_Explorer it(shape, TopAbs_VERTEX); it.More(); it.Next()) {
    vertex = std::max(vertex, BRep_Tool::Tolerance(TopoDS::Vertex(it.Current())));
  }
  for (TopExp_Explorer it(shape, TopAbs_EDGE); it.More(); it.Next()) {
    edge = std::max(edge, BRep_Tool::Tolerance(TopoDS::Edge(it.Current())));
  }
  for (TopExp_Explorer it(shape, TopAbs_FACE); it.More(); it.Next()) {
    face = std::max(face, BRep_Tool::Tolerance(TopoDS::Face(it.Current())));
  }
  std::printf("shape %s solids %d faces %d volume %.6f area %.6f tolerance vertex %.3g edge %.3g face %.3g\n", which,
              count(shape, TopAbs_SOLID), count(shape, TopAbs_FACE), volume_of(shape), area_of(shape), vertex, edge,
              face);
}

const char* state(bool stopped, bool failed) { return stopped ? "stopped" : (failed ? "failed" : "done"); }

// a - b and b - a as the comparison runs them: one intersection, each of
// its stages timed, and both cuts built from it.
void timed_cuts(const TopoDS_Shape& a, const TopoDS_Shape& b, double fuzzy, double seconds) {
  const Clock::time_point deadline =
      Clock::now() + std::chrono::duration_cast<Clock::duration>(std::chrono::duration<double>(seconds));
  TimedFiller filler;
  NCollection_List<TopoDS_Shape> arguments;
  arguments.Append(a);
  arguments.Append(b);
  filler.SetArguments(arguments);
  filler.SetNonDestructive(true);
  if (fuzzy > 0.0) {
    filler.SetFuzzyValue(fuzzy);
  }
  const Handle(Message_ProgressIndicator) timer = new Timer(deadline);
  const Clock::time_point start = Clock::now();
  bool failed = false;
  try {
    filler.Perform(timer->Start());
  } catch (const Standard_Failure&) {
    failed = true;
  }
  const double intersection = since(start);
  failed = failed || filler.HasErrors();
  const bool stopped = Clock::now() >= deadline;
  double staged = 0.0;
  for (const auto& [stage, spent] : filler.stages) {
    std::printf("intersection stage %s %.3f\n", stage.c_str(), spent);
    staged += spent;
  }
  std::printf("intersection stage rest %.3f\n", std::max(0.0, intersection - staged));
  std::printf("intersection %.3f %s\n", intersection, state(stopped, failed));
  const std::pair<const char*, BOPAlgo_Operation> cuts[] = {{"a-b", BOPAlgo_CUT}, {"b-a", BOPAlgo_CUT21}};
  for (const auto& [name, operation] : cuts) {
    if (failed || stopped) {
      std::printf("cut %s build 0 not run\n", name);
      continue;
    }
    BOPAlgo_BOP bop;
    bop.AddArgument(a);
    bop.AddTool(b);
    bop.SetOperation(operation);
    const Clock::time_point began = Clock::now();
    bool build_failed = false;
    try {
      const Handle(Message_ProgressIndicator) build_timer = new Timer(deadline);
      bop.PerformWithFiller(filler, build_timer->Start());
    } catch (const Standard_Failure&) {
      build_failed = true;
    }
    const double build = since(began);
    build_failed = build_failed || bop.HasErrors();
    const bool build_stopped = Clock::now() >= deadline;
    std::printf("cut %s build %.3f %s\n", name, build, state(build_stopped, build_failed));
    if (!build_failed && !build_stopped) {
      std::printf("cut %s result solids %d volume %.6f\n", name, count(bop.Shape(), TopAbs_SOLID),
                  volume_of(bop.Shape()));
    }
  }
  std::fflush(stdout);
}

const char* curve_name(GeomAbs_CurveType type) {
  switch (type) {
  case GeomAbs_Line:
    return "line";
  case GeomAbs_Circle:
    return "circle";
  case GeomAbs_Ellipse:
    return "ellipse";
  case GeomAbs_Hyperbola:
    return "hyperbola";
  case GeomAbs_Parabola:
    return "parabola";
  case GeomAbs_BezierCurve:
    return "bezier";
  case GeomAbs_BSplineCurve:
    return "bspline";
  case GeomAbs_OffsetCurve:
    return "offset";
  default:
    return "other";
  }
}

struct Edge {
  TopoDS_Edge edge;
  Bnd_Box box;
  GeomAbs_CurveType type = GeomAbs_OtherCurve;
  double tolerance = 0.0;
  double length = 0.0;
  double first = 0.0;
  double last = 0.0;
  gp_Pnt middle;
};

// The shape's edges but the degenerated ones, each with its index in the
// shape's edge map (from 1).
std::vector<std::pair<int, Edge>> edges_of(const TopoDS_Shape& shape, double fuzzy) {
  NCollection_IndexedMap<TopoDS_Shape, TopTools_ShapeMapHasher> map;
  TopExp::MapShapes(shape, TopAbs_EDGE, map);
  std::vector<std::pair<int, Edge>> out;
  for (int i = 1; i <= map.Extent(); ++i) {
    Edge item;
    item.edge = TopoDS::Edge(map(i));
    if (BRep_Tool::Degenerated(item.edge)) {
      continue;
    }
    try {
      BRepBndLib::Add(item.edge, item.box);
      item.box.Enlarge(fuzzy);
      const BRepAdaptor_Curve curve(item.edge);
      item.type = curve.GetType();
      item.first = curve.FirstParameter();
      item.last = curve.LastParameter();
      item.middle = curve.Value(0.5 * (item.first + item.last));
      GProp_GProps props;
      BRepGProp::LinearProperties(item.edge, props);
      item.length = props.Mass();
    } catch (const Standard_Failure&) {
      continue;
    }
    item.tolerance = BRep_Tool::Tolerance(item.edge);
    out.emplace_back(i, item);
  }
  return out;
}

// The vertices and edges of the largest tolerances over 0.001 mm, at most
// `most` of each.
void tolerant(const char* which, const TopoDS_Shape& shape, std::size_t most) {
  NCollection_IndexedMap<TopoDS_Shape, TopTools_ShapeMapHasher> vertices;
  TopExp::MapShapes(shape, TopAbs_VERTEX, vertices);
  std::vector<std::pair<double, int>> order;
  for (int i = 1; i <= vertices.Extent(); ++i) {
    const double tolerance = BRep_Tool::Tolerance(TopoDS::Vertex(vertices(i)));
    if (tolerance > 1.0e-3) {
      order.emplace_back(tolerance, i);
    }
  }
  std::sort(order.begin(), order.end(), [](const auto& p, const auto& q) { return p.first > q.first; });
  for (std::size_t k = 0; k < std::min(most, order.size()); ++k) {
    const gp_Pnt at = BRep_Tool::Pnt(TopoDS::Vertex(vertices(order[k].second)));
    std::printf("tolerant %s vertex %d tolerance %.4f at %.4f %.4f %.4f\n", which, order[k].second,
                order[k].first, at.X(), at.Y(), at.Z());
  }
  std::vector<std::pair<int, Edge>> edges = edges_of(shape, 0.0);
  std::sort(edges.begin(), edges.end(),
            [](const auto& p, const auto& q) { return p.second.tolerance > q.second.tolerance; });
  for (std::size_t k = 0; k < std::min(most, edges.size()); ++k) {
    const Edge& e = edges[k].second;
    if (e.tolerance <= 1.0e-3) {
      break;
    }
    std::printf("tolerant %s edge %d tolerance %.4f %s length %.4f at %.4f %.4f %.4f\n", which, edges[k].first,
                e.tolerance, curve_name(e.type), e.length, e.middle.X(), e.middle.Y(), e.middle.Z());
  }
  std::fflush(stdout);
}

struct Face {
  TopoDS_Face face;
  Bnd_Box box;
  GeomAbs_SurfaceType type = GeomAbs_OtherSurface;
  double area = 0.0;
  gp_Pnt centre;
};

std::vector<Face> faces_of(const TopoDS_Shape& shape, double fuzzy) {
  NCollection_IndexedMap<TopoDS_Shape, TopTools_ShapeMapHasher> map;
  TopExp::MapShapes(shape, TopAbs_FACE, map);
  std::vector<Face> out;
  for (int i = 1; i <= map.Extent(); ++i) {
    Face item;
    item.face = TopoDS::Face(map(i));
    BRepBndLib::Add(item.face, item.box);
    item.box.Enlarge(fuzzy);
    item.type = BRepAdaptor_Surface(item.face, false).GetType();
    GProp_GProps props;
    BRepGProp::SurfaceProperties(item.face, props);
    item.area = props.Mass();
    item.centre = props.CentreOfMass();
    out.push_back(item);
  }
  return out;
}

struct Pair {
  std::size_t i = 0;
  std::size_t j = 0;
  double seconds = 0.0;
  int curves = 0;
  bool tangent = false;
  bool done = false;
};

void print_pair(const Pair& pair, const std::vector<Face>& a, const std::vector<Face>& b) {
  const Face& p = a[pair.i];
  const Face& q = b[pair.j];
  std::printf("pair %zu %zu %.3f s: a %s %.4f mm2 at %.4f %.4f %.4f | b %s %.4f mm2 at %.4f %.4f %.4f; curves %d "
              "tangent %d done %d\n",
              pair.i + 1, pair.j + 1, pair.seconds, type_name(p.type), p.area, p.centre.X(), p.centre.Y(),
              p.centre.Z(), type_name(q.type), q.area, q.centre.X(), q.centre.Y(), q.centre.Z(), pair.curves,
              pair.tangent ? 1 : 0, pair.done ? 1 : 0);
  std::fflush(stdout);
}

// Every pair of faces whose boxes meet intersected as the face/face stage
// does it (its approximation and p-curves, the fuzzy value), one at a time.
void timed_pairs(const TopoDS_Shape& a, const TopoDS_Shape& b, double fuzzy, std::size_t most, double report) {
  const std::vector<Face> fa = faces_of(a, fuzzy);
  const std::vector<Face> fb = faces_of(b, fuzzy);
  std::vector<Pair> pairs;
  const Clock::time_point start = Clock::now();
  for (std::size_t i = 0; i < fa.size(); ++i) {
    for (std::size_t j = 0; j < fb.size(); ++j) {
      if (fa[i].box.IsOut(fb[j].box)) {
        continue;
      }
      Pair pair;
      pair.i = i;
      pair.j = j;
      const Clock::time_point began = Clock::now();
      try {
        IntTools_FaceFace intersection;
        intersection.SetParameters(true, true, true, 1.0e-7);
        intersection.SetFuzzyValue(fuzzy);
        intersection.Perform(fa[i].face, fb[j].face);
        pair.done = intersection.IsDone();
        if (pair.done) {
          pair.curves = intersection.Lines().Length();
          pair.tangent = intersection.TangentFaces();
        }
      } catch (const Standard_Failure&) {
        pair.done = false;
      }
      pair.seconds = since(began);
      if (pair.seconds >= report) {
        print_pair(pair, fa, fb);
      }
      pairs.push_back(pair);
    }
  }
  const double total = since(start);
  std::sort(pairs.begin(), pairs.end(), [](const Pair& p, const Pair& q) { return p.seconds > q.seconds; });
  std::printf("slowest pairs\n");
  for (std::size_t k = 0; k < std::min(most, pairs.size()); ++k) {
    print_pair(pairs[k], fa, fb);
  }
  std::printf("pairs %zu in %.3f s\n", pairs.size(), total);
}

struct EdgePair {
  const char* side = "a";
  int edge = 0;
  std::size_t face = 0;
  const Edge* item = nullptr;
  const Face* on = nullptr;
  double seconds = 0.0;
  int parts = 0;
  double distance = -1.0;
  bool done = false;
};

// How far the edge lies from the face's surface: the nearest and farthest
// of kApartPoints points along it, each projected on the surface (not
// bounded by the face), with the number that project; -1 for both where
// none does. Whether a slow pair is an edge running along the face at
// about the bodies' deviation (mitcad#5280).
struct Apart {
  double nearest = -1.0;
  double farthest = -1.0;
  int projected = 0;
};

constexpr int kApartPoints = 11;

Apart apart(const Edge& e, const Face& f) {
  Apart out;
  try {
    const BRepAdaptor_Curve curve(e.edge);
    const Handle(Geom_Surface) surface = BRep_Tool::Surface(f.face);
    if (surface.IsNull()) {
      return out;
    }
    for (int k = 0; k < kApartPoints; ++k) {
      const double t = e.first + (e.last - e.first) * static_cast<double>(k) / (kApartPoints - 1);
      GeomAPI_ProjectPointOnSurf projection(curve.Value(t), surface);
      if (projection.NbPoints() == 0) {
        continue;
      }
      const double d = projection.LowerDistance();
      out.nearest = out.projected == 0 ? d : std::min(out.nearest, d);
      out.farthest = std::max(out.farthest, d);
      ++out.projected;
    }
  } catch (const Standard_Failure&) {
    out.projected = 0;
  }
  if (out.projected == 0) {
    out.nearest = -1.0;
    out.farthest = -1.0;
  }
  return out;
}

void print_edge_pair(const EdgePair& pair) {
  const Edge& e = *pair.item;
  const Face& f = *pair.on;
  // (IntTools_EdgeFace's minimal distance stays at the largest double where
  // it measured none.)
  char distance[32] = "none";
  if (pair.distance >= 0.0 && pair.distance < 1.0e100) {
    std::snprintf(distance, sizeof(distance), "%.5f", pair.distance);
  }
  const Apart gap = apart(e, f);
  std::printf("edge %s %d face %zu %.3f s: edge %s tolerance %.4f length %.4f at %.4f %.4f %.4f | face %s %.4f mm2 at "
              "%.4f %.4f %.4f; parts %d distance %s done %d; apart %.5f to %.5f (%d of %d points)\n",
              pair.side, pair.edge, pair.face + 1, pair.seconds, curve_name(e.type), e.tolerance, e.length,
              e.middle.X(), e.middle.Y(), e.middle.Z(), type_name(f.type), f.area, f.centre.X(), f.centre.Y(),
              f.centre.Z(), pair.parts, distance, pair.done ? 1 : 0, gap.nearest, gap.farthest, gap.projected,
              kApartPoints);
  std::fflush(stdout);
}

// Every edge of each shape against every face of the other whose boxes
// meet, intersected as the edge/face stage does it (the fuzzy value, the
// edge's whole range), one at a time, until `seconds` have passed.
void timed_edge_pairs(const TopoDS_Shape& a, const TopoDS_Shape& b, double fuzzy, double seconds, std::size_t most,
                      double report) {
  const std::vector<std::pair<int, Edge>> edges_a = edges_of(a, fuzzy);
  const std::vector<std::pair<int, Edge>> edges_b = edges_of(b, fuzzy);
  const std::vector<Face> faces_a = faces_of(a, fuzzy);
  const std::vector<Face> faces_b = faces_of(b, fuzzy);
  const Handle(IntTools_Context) context = new IntTools_Context;
  std::vector<EdgePair> pairs;
  const Clock::time_point start = Clock::now();
  const Clock::time_point deadline =
      start + std::chrono::duration_cast<Clock::duration>(std::chrono::duration<double>(seconds));
  bool stopped = false;
  const auto run = [&](const char* side, const std::vector<std::pair<int, Edge>>& edges,
                       const std::vector<Face>& faces) {
    for (const auto& [index, e] : edges) {
      for (std::size_t j = 0; j < faces.size() && !stopped; ++j) {
        if (e.box.IsOut(faces[j].box)) {
          continue;
        }
        if (Clock::now() >= deadline) {
          stopped = true;
          break;
        }
        EdgePair pair;
        pair.side = side;
        pair.edge = index;
        pair.face = j;
        pair.item = &e;
        pair.on = &faces[j];
        const Clock::time_point began = Clock::now();
        try {
          IntTools_EdgeFace intersection;
          intersection.SetEdge(e.edge);
          intersection.SetFace(faces[j].face);
          intersection.SetRange(e.first, e.last);
          intersection.SetFuzzyValue(fuzzy);
          intersection.SetContext(context);
          intersection.UseQuickCoincidenceCheck(false);
          intersection.Perform();
          pair.done = intersection.IsDone();
          if (pair.done) {
            pair.parts = intersection.CommonParts().Length();
            pair.distance = intersection.MinimalDistance();
          }
        } catch (const Standard_Failure&) {
          pair.done = false;
        }
        pair.seconds = since(began);
        if (pair.seconds >= report) {
          print_edge_pair(pair);
        }
        pairs.push_back(pair);
      }
    }
  };
  run("a", edges_a, faces_b);
  run("b", edges_b, faces_a);
  const double total = since(start);
  std::sort(pairs.begin(), pairs.end(), [](const EdgePair& p, const EdgePair& q) { return p.seconds > q.seconds; });
  std::printf("slowest edge pairs\n");
  for (std::size_t k = 0; k < std::min(most, pairs.size()); ++k) {
    print_edge_pair(pairs[k]);
  }
  std::printf("edge pairs %zu in %.3f s%s\n", pairs.size(), total, stopped ? " stopped" : "");
  std::fflush(stdout);
}

} // namespace

int main(int argc, char** argv) {
  if (argc < 3) {
    std::fprintf(stderr,
                 "usage: %s <a.bin> <b.bin> [--fuzzy MM] [--seconds S] [--no-cuts] [--pairs] [--edges] [--most N] "
                 "[--report S]\n",
                 argv[0]);
    return 2;
  }
  double fuzzy = 1.0e-4;
  double seconds = 60.0;
  bool cuts = true;
  bool pairs = false;
  bool edges = false;
  std::size_t most = 25;
  double report = 0.25;
  for (int k = 3; k < argc; ++k) {
    const std::string arg = argv[k];
    if (arg == "--fuzzy" && k + 1 < argc) {
      fuzzy = std::atof(argv[++k]);
    } else if (arg == "--seconds" && k + 1 < argc) {
      seconds = std::atof(argv[++k]);
    } else if (arg == "--no-cuts") {
      cuts = false;
    } else if (arg == "--pairs") {
      pairs = true;
    } else if (arg == "--edges") {
      edges = true;
    } else if (arg == "--most" && k + 1 < argc) {
      most = static_cast<std::size_t>(std::max(0, std::atoi(argv[++k])));
    } else if (arg == "--report" && k + 1 < argc) {
      report = std::atof(argv[++k]);
    }
  }
  TopoDS_Shape a;
  TopoDS_Shape b;
  if (!read_shape(argv[1], a) || !read_shape(argv[2], b)) {
    std::fprintf(stderr, "cannot read the bodies\n");
    return 2;
  }
  if (cuts) {
    describe("a", a);
    describe("b", b);
    tolerant("a", a, most);
    tolerant("b", b, most);
    std::fflush(stdout);
    timed_cuts(a, b, fuzzy, seconds);
  }
  if (pairs) {
    timed_pairs(a, b, fuzzy, most, report);
  }
  if (edges) {
    timed_edge_pairs(a, b, fuzzy, seconds, most, report);
  }
  return 0;
}
