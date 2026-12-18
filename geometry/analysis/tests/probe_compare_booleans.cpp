// SPDX-License-Identifier: MIT
// Where the boolean differences of two nearly coincident bodies spend their
// time (mitcad#5280): the comparison of an import's final body with the
// stored one (geometry/analysis/src/compare.cpp, `difference`) runs a - b
// and b - a with the same options as here (non-destructive, fuzzy 1e-4 by
// default), and on one design neither finished within its time. The bodies
// come as the kernel's B-rep data (`.bin`, BinTools; the import writes the
// final bodies so with MITCAD_IMPORT_DUMP and MITCAD_IMPORT_TRACE).
//
// Prints, one item per line:
//   shape <a|b> solids <n> faces <n> volume <mm3> area <mm2> tolerance vertex <mm> edge <mm> face <mm>
//   cut <a-b|b-a> stage <name> <s>       each stage of the intersection
//                                        (init, VV, VE, VF, EE, EF, FF) and
//                                        "rest" (the intersection's own
//                                        work after them: split edges,
//                                        section blocks, p-curves)
//   cut <a-b|b-a> intersection <s> <done|stopped|failed> build <s> <done|stopped|failed|not run>
//   cut <a-b|b-a> result solids <n> volume <mm3>
// and with --pairs the intersection of every pair of faces whose boxes
// meet, timed one by one as the face/face stage runs it:
//   pair <i> <j> <s> s: a <type> <area> mm2 at <x> <y> <z> | b <type> <area> mm2 at <x> <y> <z>; curves <n> tangent <0|1> done <0|1>
// (each pair of --report seconds or more as it finishes, then the --most
// slowest, the index that of the face in the shape's face map, from 1),
// and
//   pairs <n> in <s> s
//
// test_probe_compare_booleans <a.bin> <b.bin> [--fuzzy MM] [--seconds S]
//                             [--pairs] [--most N] [--report S]
//
// --seconds (default 60) stops each cut, as the comparison's deadline does.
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
#include <BRepAdaptor_Surface.hxx>
#include <BRepBndLib.hxx>
#include <BRepGProp.hxx>
#include <BRep_Tool.hxx>
#include <BinTools.hxx>
#include <Bnd_Box.hxx>
#include <GProp_GProps.hxx>
#include <GeomAbs_SurfaceType.hxx>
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

// `object` - `tool` as the comparison runs it, each stage timed.
void timed_cut(const char* name, const TopoDS_Shape& object, const TopoDS_Shape& tool, double fuzzy,
               double seconds) {
  const Clock::time_point deadline =
      Clock::now() + std::chrono::duration_cast<Clock::duration>(std::chrono::duration<double>(seconds));
  TimedFiller filler;
  NCollection_List<TopoDS_Shape> arguments;
  arguments.Append(object);
  arguments.Append(tool);
  filler.SetArguments(arguments);
  filler.SetNonDestructive(true);
  if (fuzzy > 0.0) {
    filler.SetFuzzyValue(fuzzy);
  }
  const Handle(Message_ProgressIndicator) timer = new Timer(deadline);
  Clock::time_point start = Clock::now();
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
    std::printf("cut %s stage %s %.3f\n", name, stage.c_str(), spent);
    staged += spent;
  }
  std::printf("cut %s stage rest %.3f\n", name, std::max(0.0, intersection - staged));
  if (failed || stopped) {
    std::printf("cut %s intersection %.3f %s build 0 not run\n", name, intersection, state(stopped, failed));
    std::fflush(stdout);
    return;
  }
  BOPAlgo_BOP bop;
  bop.AddArgument(object);
  bop.AddTool(tool);
  bop.SetOperation(BOPAlgo_CUT);
  bop.SetNonDestructive(true);
  start = Clock::now();
  bool build_failed = false;
  try {
    const Handle(Message_ProgressIndicator) build_timer = new Timer(deadline);
    bop.PerformWithFiller(filler, build_timer->Start());
  } catch (const Standard_Failure&) {
    build_failed = true;
  }
  const double build = since(start);
  build_failed = build_failed || bop.HasErrors();
  const bool build_stopped = Clock::now() >= deadline;
  std::printf("cut %s intersection %.3f done build %.3f %s\n", name, intersection, build,
              state(build_stopped, build_failed));
  if (!build_failed && !build_stopped) {
    std::printf("cut %s result solids %d volume %.6f\n", name, count(bop.Shape(), TopAbs_SOLID),
                volume_of(bop.Shape()));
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

} // namespace

int main(int argc, char** argv) {
  if (argc < 3) {
    std::fprintf(stderr, "usage: %s <a.bin> <b.bin> [--fuzzy MM] [--seconds S] [--pairs] [--most N] [--report S]\n",
                 argv[0]);
    return 2;
  }
  double fuzzy = 1.0e-4;
  double seconds = 60.0;
  bool pairs = false;
  std::size_t most = 25;
  double report = 0.25;
  for (int k = 3; k < argc; ++k) {
    const std::string arg = argv[k];
    if (arg == "--fuzzy" && k + 1 < argc) {
      fuzzy = std::atof(argv[++k]);
    } else if (arg == "--seconds" && k + 1 < argc) {
      seconds = std::atof(argv[++k]);
    } else if (arg == "--pairs") {
      pairs = true;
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
  describe("a", a);
  describe("b", b);
  std::fflush(stdout);
  timed_cut("a-b", a, b, fuzzy, seconds);
  timed_cut("b-a", b, a, fuzzy, seconds);
  if (pairs) {
    timed_pairs(a, b, fuzzy, most, report);
  }
  return 0;
}
