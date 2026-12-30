// SPDX-License-Identifier: MIT
// Where the import trace's cuts of two nearly coincident final bodies spend
// their time (mitcad#5505). The trace's cuts (core/import-replay's
// TraceCuts) run the kernel's exact cut, geometry::boolean, of the
// replay's body less the file's and of the file's less the replay's, within
// 4 s on the import's clock; on a design whose two bodies lie 0.0001 mm
// apart the first never finished. The bodies come as the kernel's B-rep data
// (`.bin`; the import writes them with MITCAD_IMPORT_DUMP_FINAL and
// MITCAD_IMPORT_TRACE).
//
// Prints, one item per line:
//   shape <a|b> solids <n> faces <n> volume <mm3>
//   kernel <a-b|b-a> <s> s <done|stopped|failed>[: <why>] pieces <n>
//   kernel <a-b|b-a> piece <volume mm3> at <x> <y> <z>
//   kernel <a-b|b-a> valid <n> of <n> pieces volume <mm3>     (a cut that was done)
// for the kernel's own cut (with MITCAD_BOOLEAN_TRACE set, its phases go to
// stderr: each operation it ran, exact or with a fuzzy value, with its
// steps' times), then for each --fuzzy value (0: exact) OCCT's cut alone
// with the options the kernel's cut gives it (non-destructive, on all
// cores, the solids not checked for being inside out):
//   occt <a-b|b-a> fuzzy <mm> stage <name> <s>      init, VV, VE, VF, EE,
//                                                    EF, FF and rest
//   occt <a-b|b-a> fuzzy <mm> intersection <s> <done|stopped|failed> build <s> <done|stopped|failed|not run>
//   occt <a-b|b-a> fuzzy <mm> pieces <n> volume <mm3>
//   occt <a-b|b-a> fuzzy <mm> inside-out <n>
//   occt <a-b|b-a> fuzzy <mm> piece <volume mm3> at <x> <y> <z>
// (pieces of 1e-6 mm3 or less are counted, not listed; a piece's volume is
// signed: a solid turned inside out has a negative one, mitcad#5583).
//
// With --repeat <n>, only this instead (mitcad#6607: the cut ended now and
// then with a crash in the edges' intersection with the faces, which runs on
// all cores, until port patch 6808): both cuts' intersections up to the end
// of that step, n times,
//   first <a-b|b-a> <done|failed> pairs <n> crossings <n> apart <n> distance <mm>
//   repeat <k> of <n> <s> s        each tenth
//   repeated <n>
// what the first round found (EdgeFaceStep), and so every other one.
//
// test_probe_trace_cut <a.bin> <b.bin> [--seconds S] [--fuzzy MM]...
//                      [--no-kernel] [--expect-positive] [--repeat N]
//
// --seconds (default 30) stops each cut. Exits 2 when a body cannot be
// read; with --expect-positive 1 when a cut of OCCT's stopped, failed or
// gave a solid turned inside out; with --repeat 1 when a round failed, did
// not reach the step's end or found something else than the first; else 0:
// the caller reads the lines. A crash writes the frames of its thread first
// (crash_frames.hpp).

#include <algorithm>
#include <atomic>
#include <chrono>
#include <cmath>
#include <cstdio>
#include <cstdlib>
#include <exception>
#include <fstream>
#include <iterator>
#include <string>
#include <utility>
#include <vector>

#include <BOPAlgo_Alerts.hxx>
#include <BOPAlgo_BOP.hxx>
#include <BOPAlgo_Operation.hxx>
#include <BOPAlgo_PaveFiller.hxx>
#include <BOPDS_DS.hxx>
#include <BRepCheck_Analyzer.hxx>
#include <BRepGProp.hxx>
#include <GProp_GProps.hxx>
#include <Message_ProgressIndicator.hxx>
#include <Message_ProgressRange.hxx>
#include <Message_ProgressScope.hxx>
#include <NCollection_IndexedMap.hxx>
#include <NCollection_List.hxx>
#include <Standard_Failure.hxx>
#include <TopExp.hxx>
#include <TopExp_Explorer.hxx>
#include <TopTools_ShapeMapHasher.hxx>
#include <TopoDS_Shape.hxx>
#include <gp_Pnt.hxx>

#include "mitcad/geometry/boolean.hpp"
#include "mitcad/geometry/cancel.hpp"
#include "mitcad/geometry/import.hpp"
#include "mitcad/geometry/shape.hpp"

#include "crash_frames.hpp"

namespace {

namespace geometry = mitcad::geometry;
using Clock = std::chrono::steady_clock;

double since(Clock::time_point start) { return std::chrono::duration<double>(Clock::now() - start).count(); }

Clock::time_point after(double seconds) {
  return Clock::now() + std::chrono::duration_cast<Clock::duration>(std::chrono::duration<double>(seconds));
}

// Stops the kernel's operations at the deadline, as the trace's time does.
class Deadline final : public geometry::CancelSource {
public:
  explicit Deadline(Clock::time_point at) : m_at(at) {}
  bool cancel_requested() const noexcept override { return Clock::now() >= m_at; }

private:
  Clock::time_point m_at;
};

// A progress indicator that shows nothing and stops OCCT's algorithm at the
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

// A progress indicator that shows nothing and stops the algorithm once told.
// (UserBreak is asked from the algorithm's worker threads.)
class Stopper final : public Message_ProgressIndicator {
public:
  void stop() { m_stopped.store(true); }

protected:
  bool UserBreak() override { return m_stopped.load(); }
  void Show(const Message_ProgressScope&, const bool) override {}

private:
  std::atomic<bool> m_stopped{false};
};

// What the step of the edges with the faces found. Two bodies that lie on each
// other may have no crossing at all, so the distances measured count too.
struct EdgeFaceStep {
  bool done = false;      // the step's end was reached, and no pair failed
  int pairs = 0;          // the pieces of edges intersected with a face
  int crossings = 0;      // where they meet
  int apart = 0;          // the pieces farther from the face than their tolerances
  double distance = 0.0;  // mm, the sum of these pieces' smallest distances

  bool same(const EdgeFaceStep& other) const {
    return pairs == other.pairs && crossings == other.crossings && apart == other.apart &&
           std::abs(distance - other.distance) <= 1e-9 * std::max(1.0, std::abs(other.distance));
  }
};

// The intersection of the arguments up to the edges' with the faces: it
// stops before the pairs of faces, which take most of the time.
class EdgeFaceFiller final : public BOPAlgo_PaveFiller {
public:
  explicit EdgeFaceFiller(Stopper& stopper) : m_stopper(stopper) {}

  const EdgeFaceStep& found() const { return m_found; }

protected:
  void PerformEF(const Message_ProgressRange& range) override {
    BOPAlgo_PaveFiller::PerformEF(range);
    // (A pair whose thread failed is left out with this warning alone.)
    m_found.done = !HasErrors() && !HasWarning(STANDARD_TYPE(BOPAlgo_AlertIntersectionOfPairOfShapesFailed));
    m_found.crossings = myDS->InterfEF().Length();
    for (decltype(myFPBDone)::Iterator face(myFPBDone); face.More(); face.Next()) {
      m_found.pairs += face.Value().Extent();
    }
    for (decltype(myDistances)::Iterator pair(myDistances); pair.More(); pair.Next()) {
      for (const EdgeRangeDistance& piece : pair.Value()) {
        ++m_found.apart;
        m_found.distance += piece.Distance;
      }
    }
    m_stopper.stop();
  }
  void PerformFF(const Message_ProgressRange&) override {}

private:
  Stopper& m_stopper;
  EdgeFaceStep m_found;
};

bool read_shape(const char* path, TopoDS_Shape& shape) {
  std::ifstream in(path, std::ios::binary);
  if (!in) {
    return false;
  }
  const std::string data((std::istreambuf_iterator<char>(in)), std::istreambuf_iterator<char>());
  try {
    shape = geometry::read_brep_data(data.data(), data.size());
  } catch (const std::exception&) {
    return false;
  }
  return !shape.IsNull();
}

int count(const TopoDS_Shape& shape, TopAbs_ShapeEnum kind) {
  NCollection_IndexedMap<TopoDS_Shape, TopTools_ShapeMapHasher> items;
  TopExp::MapShapes(shape, kind, items);
  return items.Extent();
}

// Each solid's signed volume (negative for a solid turned inside out) and
// centre.
std::vector<std::pair<double, gp_Pnt>> solids_of(const TopoDS_Shape& shape) {
  std::vector<std::pair<double, gp_Pnt>> out;
  for (TopExp_Explorer it(shape, TopAbs_SOLID); it.More(); it.Next()) {
    GProp_GProps props;
    BRepGProp::VolumeProperties(it.Current(), props);
    out.emplace_back(props.Mass(), props.CentreOfMass());
  }
  return out;
}

// The solids turned inside out: a volume below -1e-9 mm3.
int inside_out(const std::vector<std::pair<double, gp_Pnt>>& pieces) {
  int count = 0;
  for (const auto& piece : pieces) {
    if (piece.first < -1e-9) {
      ++count;
    }
  }
  return count;
}

double volume_of(const TopoDS_Shape& shape) {
  double total = 0.0;
  for (const auto& solid : solids_of(shape)) {
    total += solid.first;
  }
  return total;
}

void print_pieces(const std::string& prefix, const std::vector<std::pair<double, gp_Pnt>>& pieces) {
  for (const auto& [volume, centre] : pieces) {
    if (std::abs(volume) > 1e-6) {
      std::printf("%s piece %.6f at %.4f %.4f %.4f\n", prefix.c_str(), volume, centre.X(), centre.Y(), centre.Z());
    }
  }
}

// `object` less `tool` by the kernel's own cut, within `seconds`.
void kernel_cut(const char* name, const geometry::Shape& object, const geometry::Shape& tool, double seconds) {
  const Deadline deadline(after(seconds));
  const geometry::CancelScope scope(deadline);
  const Clock::time_point start = Clock::now();
  geometry::BooleanResult result;
  std::string ending = "done";
  std::vector<std::pair<double, gp_Pnt>> pieces;
  std::size_t count_pieces = 0;
  std::size_t valid_pieces = 0;
  bool done = false;
  try {
    result = geometry::boolean(geometry::BooleanOp::Cut, {&object}, tool);
    for (const geometry::BooleanPiece& piece : result.pieces) {
      const auto solids = solids_of(piece.shape->occt());
      pieces.insert(pieces.end(), solids.begin(), solids.end());
    }
    count_pieces = result.pieces.size();
    done = true;
    if (result.pieces.empty() && !result.touched.empty() && !result.touched.front()) {
      ending = "done: the target unchanged";
    }
  } catch (const geometry::Cancelled&) {
    ending = "stopped";
  } catch (const std::exception& error) {
    ending = std::string("failed: ") + error.what();
  }
  std::printf("kernel %s %.3f s %s pieces %zu\n", name, since(start), ending.c_str(), count_pieces);
  print_pieces(std::string("kernel ") + name, pieces);
  if (done) {
    double volume = 0.0;
    for (const auto& piece : pieces) {
      volume += std::abs(piece.first);
    }
    for (const geometry::BooleanPiece& piece : result.pieces) {
      valid_pieces += BRepCheck_Analyzer(piece.shape->occt()).IsValid() ? 1 : 0;
    }
    std::printf("kernel %s valid %zu of %zu pieces volume %.6f\n", name, valid_pieces, count_pieces, volume);
  }
  std::fflush(stdout);
}

const char* state(bool stopped, bool failed) { return stopped ? "stopped" : (failed ? "failed" : "done"); }

// `object` less `tool` by OCCT's cut alone with the kernel's options and
// `fuzzy` (0: exact), each stage timed. True when the cut finished and gave
// no solid turned inside out.
bool occt_cut(const char* name, const TopoDS_Shape& object, const TopoDS_Shape& tool, double fuzzy, double seconds) {
  char prefix[96];
  std::snprintf(prefix, sizeof prefix, "occt %s fuzzy %g", name, fuzzy);
  const Clock::time_point deadline = after(seconds);
  TimedFiller filler;
  NCollection_List<TopoDS_Shape> arguments;
  arguments.Append(object);
  arguments.Append(tool);
  filler.SetArguments(arguments);
  filler.SetNonDestructive(true);
  filler.SetRunParallel(true);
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
    std::printf("%s stage %s %.3f\n", prefix, stage.c_str(), spent);
    staged += spent;
  }
  std::printf("%s stage rest %.3f\n", prefix, std::max(0.0, intersection - staged));
  if (failed || stopped) {
    std::printf("%s intersection %.3f %s build 0 not run\n", prefix, intersection, state(stopped, failed));
    std::fflush(stdout);
    return false;
  }
  BOPAlgo_BOP bop;
  bop.AddArgument(object);
  bop.AddTool(tool);
  bop.SetOperation(BOPAlgo_CUT);
  bop.SetNonDestructive(true);
  bop.SetRunParallel(true);
  bop.SetCheckInverted(false);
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
  std::printf("%s intersection %.3f done build %.3f %s\n", prefix, intersection, build,
              state(build_stopped, build_failed));
  if (build_failed || build_stopped) {
    std::fflush(stdout);
    return false;
  }
  const auto pieces = solids_of(bop.Shape());
  const int turned = inside_out(pieces);
  std::printf("%s pieces %zu volume %.6f\n", prefix, pieces.size(), volume_of(bop.Shape()));
  std::printf("%s inside-out %d\n", prefix, turned);
  print_pieces(prefix, pieces);
  std::fflush(stdout);
  return turned == 0;
}

// The edges of each body with the faces of the other, by the steps the
// kernel's cut of `object` less `tool` runs on all cores.
EdgeFaceStep edge_face_step(const TopoDS_Shape& object, const TopoDS_Shape& tool) {
  const occ::handle<Stopper> stopper = new Stopper();
  EdgeFaceFiller filler(*stopper);
  NCollection_List<TopoDS_Shape> arguments;
  arguments.Append(object);
  arguments.Append(tool);
  filler.SetArguments(arguments);
  filler.SetNonDestructive(true);
  filler.SetRunParallel(true);
  try {
    filler.Perform(stopper->Start());
  } catch (const Standard_Failure& failure) {
    std::printf("failed: %s\n", failure.what());
    return EdgeFaceStep();
  }
  return filler.found();
}

void print_step(const char* start, const char* name, const EdgeFaceStep& found) {
  std::printf("%s %s %s pairs %d crossings %d apart %d distance %.12g\n", start, name, found.done ? "done" : "failed",
              found.pairs, found.crossings, found.apart, found.distance);
}

// Both cuts' intersections `rounds` times (--repeat). True when every round
// reached the end of the step with what the first one found.
bool repeat_cuts(const TopoDS_Shape& a, const TopoDS_Shape& b, int rounds) {
  const Clock::time_point start = Clock::now();
  EdgeFaceStep first_ab;
  EdgeFaceStep first_ba;
  for (int k = 1; k <= rounds; ++k) {
    const EdgeFaceStep ab = edge_face_step(a, b);
    const EdgeFaceStep ba = edge_face_step(b, a);
    if (k == 1) {
      first_ab = ab;
      first_ba = ba;
      print_step("first", "a-b", ab);
      print_step("first", "b-a", ba);
    }
    if (!ab.done || !ba.done || !ab.same(first_ab) || !ba.same(first_ba)) {
      std::printf("repeat %d of %d differs or failed\n", k, rounds);
      print_step("this", "a-b", ab);
      print_step("this", "b-a", ba);
      return false;
    }
    if (k % 10 == 0) {
      std::printf("repeat %d of %d %.3f s\n", k, rounds, since(start));
      std::fflush(stdout);
    }
  }
  std::printf("repeated %d\n", rounds);
  return true;
}

} // namespace

int main(int argc, char** argv) {
  mitcad_test::write_frames_at_a_crash();
  if (argc < 3) {
    std::fprintf(stderr, "usage: %s <a.bin> <b.bin> [--seconds S] [--fuzzy MM]... [--no-kernel] [--expect-positive] "
                 "[--repeat N]\n",
                 argv[0]);
    return 2;
  }
  double seconds = 30.0;
  std::vector<double> fuzzy;
  bool kernel = true;
  bool expect_positive = false;
  int rounds = 0;
  for (int k = 3; k < argc; ++k) {
    const std::string arg = argv[k];
    if (arg == "--seconds" && k + 1 < argc) {
      seconds = std::atof(argv[++k]);
    } else if (arg == "--fuzzy" && k + 1 < argc) {
      fuzzy.push_back(std::atof(argv[++k]));
    } else if (arg == "--no-kernel") {
      kernel = false;
    } else if (arg == "--expect-positive") {
      expect_positive = true;
    } else if (arg == "--repeat" && k + 1 < argc) {
      rounds = std::atoi(argv[++k]);
    }
  }
  TopoDS_Shape a;
  TopoDS_Shape b;
  if (!read_shape(argv[1], a) || !read_shape(argv[2], b)) {
    std::fprintf(stderr, "cannot read the bodies\n");
    return 2;
  }
  std::printf("shape a solids %d faces %d volume %.6f\n", count(a, TopAbs_SOLID), count(a, TopAbs_FACE),
              volume_of(a));
  std::printf("shape b solids %d faces %d volume %.6f\n", count(b, TopAbs_SOLID), count(b, TopAbs_FACE),
              volume_of(b));
  std::fflush(stdout);
  if (rounds > 0) {
    return repeat_cuts(a, b, rounds) ? 0 : 1;
  }
  if (kernel) {
    // (Named as the import names the file's bodies: the kernel's cut names
    // its result's faces.)
    const geometry::ShapePtr named_a = geometry::import_body(a, "A", 1);
    const geometry::ShapePtr named_b = geometry::import_body(b, "B", 1);
    kernel_cut("a-b", *named_a, *named_b, seconds);
    kernel_cut("b-a", *named_b, *named_a, seconds);
  }
  bool all_right = true;
  for (const double value : fuzzy) {
    all_right = occt_cut("a-b", a, b, value, seconds) && all_right;
    all_right = occt_cut("b-a", b, a, value, seconds) && all_right;
  }
  return expect_positive && !all_right ? 1 : 0;
}
