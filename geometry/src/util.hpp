// SPDX-License-Identifier: MIT
#pragma once

// Helpers shared by the geometry sources; not part of the public headers.

#include <array>
#include <atomic>
#include <chrono>
#include <cstddef>
#include <exception>
#include <functional>
#include <memory>
#include <new>
#include <optional>
#include <stdexcept>
#include <string>
#include <type_traits>
#include <utility>
#include <vector>

#include <BRepCheck_Status.hxx>
#include <Message_ProgressIndicator.hxx>
#include <Message_ProgressRange.hxx>
#include <Standard_ErrorHandler.hxx>
#include <Standard_Failure.hxx>
#include <Standard_OutOfMemory.hxx>
#include <TopoDS_Compound.hxx>
#include <TopoDS_Shape.hxx>
#include <gp_Pnt.hxx>

#include "mitcad/geometry/cancel.hpp"
#include "mitcad/geometry/guard.hpp"
#include "mitcad/geometry/input_check.hpp"
#include "mitcad/geometry/shape.hpp"
// Errors a person reads, with their places (mitcad#1612).
#include "mitcad/geometry/user_error.hpp"

class BRepFilletAPI_MakeFillet;

namespace mitcad::geometry::detail {

void require_positive(const char* what, double value);
void require_finite(const char* what, double value);

// Whether the shape has a face without a surface: a mesh body's triangles
// (STL, OBJ, the meshes of imported models; import.hpp's BodyKind::Mesh).
bool has_mesh_faces(const TopoDS_Shape& shape);

// Throws "<operation>: a mesh body (faces without surfaces) cannot be
// used; ..." when the shape has such a face (mitcad#399). OCCT's booleans,
// distances, fillets and face operations read the surface of every face
// they get and fail on a null one, inside the boolean's face intersection
// with an access violation on Windows (mitcad#392). The model refuses mesh
// bodies by name before it calls the kernel; this keeps OCCT from getting
// one from any other caller.
void require_surfaces(const TopoDS_Shape& shape, const char* operation);

// Maximum separation of a same-parameter edge's 3D curve and its pcurve
// on the face, if OCCT could evaluate it.
std::optional<double> curve_on_surface_gap(const TopoDS_Edge& edge, const TopoDS_Face& face);

// For tests of OCCT's crash handlers (guard.hpp): crashes as an access
// violation inside OCCT would when the environment variable
// MITCAD_TEST_OCCT_CRASH names this operation ("fillet").
void crash_if_asked(const char* operation);

// For tests of allocations that fail (mitcad#80): throws std::bad_alloc
// when the environment variable MITCAD_TEST_OCCT_OUT_OF_MEMORY names this
// operation ("extrude") or step of one ("narrow face radius").
void fail_allocation_if_asked(const char* operation);

// For tests of allocations that fail inside OCCT (mitcad#132): when the
// environment variable MITCAD_TEST_OCCT_ALLOCATION_FAILS names this
// operation ("heal"), an allocation of OCCT's collections fails, and the
// failure is caught as OCCT's checker catches its own.
void fail_occt_allocation_if_asked(const char* operation);

// For tests of the errors an operation gives where the geometry kernel and
// its fallbacks all refuse it (mitcad#2140): true when the environment
// variable MITCAD_TEST_OCCT_REFUSES names this operation ("shell"). Read at
// each call.
bool refusal_asked(const char* operation);

// Throws std::bad_alloc when an allocation inside OCCT has failed under
// this thread's calls since failed_allocations_in_thread() (guard.hpp) was
// `before`.
void throw_if_allocation_failed(std::size_t before);

// Tells what stops this thread's operations (note_failed_allocation) as it
// ends that an allocation inside OCCT failed under this thread's calls since
// failed_allocations_in_thread() was `before`, whichever way they ended.
class FailedAllocationTold {
public:
  explicit FailedAllocationTold(std::size_t before) noexcept : m_before(before) {}
  ~FailedAllocationTold();
  // Counts a std::bad_alloc that ended the operation for this thread, as one of
  // OCCT's is, where nothing failed under it was counted yet: the operation
  // round this one then knows of it though a way round the failure catches the
  // error (W-1027). It is not told here: this operation's error says it.
  void count_uncounted() noexcept;
  FailedAllocationTold(const FailedAllocationTold&) = delete;
  FailedAllocationTold& operator=(const FailedAllocationTold&) = delete;

private:
  std::size_t m_before;
};

// An operation that catches OCCT's exceptions runs on this thread while it
// lives: on Windows OCCT's handlers turn a fault into an exception only
// then (guard.cpp; elsewhere OCC_CATCH_SIGNALS says so).
class OperationScope {
public:
  OperationScope();
  ~OperationScope();
  OperationScope(const OperationScope&) = delete;
  OperationScope& operator=(const OperationScope&) = delete;
};

// Calls `call(work)` as an operation's work (mitcad#1429). On Windows it is
// also the point the thread comes back to from a crash that OCCT's handler
// turned into an exception but that the stack cannot unwind to the
// operation: a crash in a destructor, whose exception would end the
// process (std::terminate; a destructor is noexcept, also where it is
// inlined). The thread then comes back here without unwinding the frames
// between, as OCCT's handler jumps back to OCC_CATCH_SIGNALS on Linux and
// macOS, and this throws the crash's exception (a Standard_Failure with
// OCCT's message) instead. On Linux and macOS (mitcad#4095) it sets an
// error handler of OCCT's (OCC_CATCH_SIGNALS) where the work starts, which
// OCCT's handler jumps to where the work has none of its own, and it is
// the point the thread comes back to when the exception OCCT's handler
// made of a crash still cannot reach the operation (it is thrown from a
// handler of OCCT's own nearer the crash and meets a noexcept frame, or
// the process aborts while the crash is turned into one): the C++
// runtime's terminate and SIGABRT come back here, the handlers of OCCT's
// in the frames left behind unlinked, and this throws a Standard_Failure
// with the signal's message (guard.cpp).
void call_recoverable(void (*call)(void*), void* work);

template <class Work>
void recoverable(Work& work) {
  call_recoverable([](void* data) { (*static_cast<Work*>(data))(); }, &work);
}

// OCCT reports errors as Standard_Failure; add context for the user. With
// OCCT's signal handlers installed (catch_occt_crashes), a crash inside the
// operation is one too: OCC_CATCH_SIGNALS gives the handlers somewhere to
// return to where OCCT has no handler of its own (on Linux; on Windows the
// handlers throw, and where that exception cannot unwind to here the
// thread comes back to call_recoverable; on Linux and macOS it does so too
// when the exception OCCT's handler made cannot reach here, mitcad#4095).
// An operation asked to stop does not start, and one that
// fails after the request was cancelled (cancel.hpp), unless an allocation
// failed in it (the import stops on that). An allocation that
// fails (OCCT's Standard_OutOfMemory, std::bad_alloc) is an error
// "<operation>: out of memory" (mitcad#80; the model's
// KernelError::OUT_OF_MEMORY), counted for the thread: the operation's
// memory is freed as it unwinds. So is one OCCT caught inside the operation (mitcad#132, its
// checker reports the shape invalid instead), also in the jobs of OCCT's
// thread pool the operation ran (guard.hpp's
// failed_allocations_in_thread). With the input check on, the shapes it
// reads are compared before and after (input_check.hpp).
template <class Operation>
auto run(const char* operation, Operation&& op) -> decltype(op()) {
  throw_if_cancelled();
  const CheckedOperation check(operation);
  const OperationScope scope;
  const std::size_t failed = failed_allocations_in_thread();
  FailedAllocationTold told(failed);
  using Result = decltype(op());
  try {
    OCC_CATCH_SIGNALS
    const auto start = [operation] {
      crash_if_asked(operation);
      fail_allocation_if_asked(operation);
      fail_occt_allocation_if_asked(operation);
    };
    if constexpr (std::is_void_v<Result>) {
      auto work = [&] {
        start();
        op();
      };
      recoverable(work);
      throw_if_allocation_failed(failed);
    } else if constexpr (std::is_reference_v<Result>) {
      std::add_pointer_t<std::remove_reference_t<Result>> result = nullptr;
      auto work = [&] {
        start();
        result = std::addressof(op());
      };
      recoverable(work);
      throw_if_allocation_failed(failed);
      return static_cast<Result>(*result);
    } else {
      std::optional<Result> result;
      auto work = [&] {
        start();
        result.emplace(op());
      };
      recoverable(work);
      throw_if_allocation_failed(failed);
      return std::move(*result);
    }
  } catch (const Cancelled&) {
    // Stopped after an allocation it caught inside failed: the import's
    // memory guard saw the count and asked it to stop (mitcad#132). The
    // operation ran out of memory.
    if (failed_allocations_in_thread() != failed) {
      throw std::runtime_error(std::string(operation) + ": out of memory");
    }
    throw;
  } catch (const Standard_OutOfMemory&) {
    throw std::runtime_error(std::string(operation) + ": out of memory");
  } catch (const std::bad_alloc&) {
    told.count_uncounted();
    throw std::runtime_error(std::string(operation) + ": out of memory");
  } catch (const Standard_Failure& failure) {
    if (failed_allocations_in_thread() != failed) {
      // (A failure OCCT made of the allocation it caught, also one that
      // stopped as asked after it.)
      throw std::runtime_error(std::string(operation) + ": out of memory");
    }
    throw_if_cancelled();
    throw std::runtime_error(std::string(operation) + ": " + failure.what());
  }
}

// While it lives, the process's count of failed allocations (guard.hpp's
// failed_allocations) stays as it was: a step runs whose own failures may be
// taken out of it (done_without_failed_allocation). A failure of other work
// meanwhile counts once no such step runs, and at once beside one whose thread
// was asked to stop as it began or since (cancel_source): that one's result is
// dropped, and its own failures may then count too (W-1035).
class ApartFromCount {
public:
  ApartFromCount() noexcept;
  ~ApartFromCount();
  ApartFromCount(const ApartFromCount&) = delete;
  ApartFromCount& operator=(const ApartFromCount&) = delete;

  // Takes the failed allocations since failed_allocations_in_thread() was
  // `before` out of this thread's count and the process's: no command is
  // refused for them.
  void forget(std::size_t before) noexcept;
};

// Runs `step`, an optional one whose caller goes on with what it had before
// it, such as the join of faces on one surface (W-1024: a design was refused
// because one of its joins asked for more memory than there is). False where
// an allocation failed in it, also one that OCCT caught inside: what the step
// made must be dropped then, as a part of it may be missing. Any other
// failure, and a cancel, is thrown on.
template <class Step>
bool done_without_failed_allocation(Step&& step) {
  ApartFromCount apart;
  const std::size_t before = failed_allocations_in_thread();
  const auto lost = [&apart, before] {
    if (failed_allocations_in_thread() == before) {
      return false;
    }
    apart.forget(before);
    return true;
  };
  try {
    // (A crash in the step comes back to here and not past `apart`.)
    OCC_CATCH_SIGNALS
    step();
  } catch (const Cancelled&) {
    throw;
  } catch (const std::bad_alloc&) {
    lost();
    return false;
  } catch (...) {
    if (lost()) {
      return false;
    }
    throw;
  }
  return !lost();
}

// Runs `whole`, a feature's operation whose own steps lie round the kernel's
// (each of those a run() of its own): the choice of a way, the checks of the
// result, its warnings (W-1024). Those catch Standard_Failure as "nothing
// found", so a failed allocation in one of them would pass for a clean
// result: the operation fails "<operation>: out of memory" where any failed
// under it that was not forgotten, whatever it gave or threw.
template <class Whole>
auto run_whole(const char* operation, Whole&& whole) -> decltype(whole()) {
  const std::size_t before = failed_allocations_in_thread();
  const auto out_of_memory = [operation] {
    return std::runtime_error(std::string(operation) + ": out of memory");
  };
  try {
    auto result = whole();
    if (failed_allocations_in_thread() != before) {
      throw out_of_memory();
    }
    return result;
  } catch (const std::bad_alloc&) {
    throw out_of_memory();
  } catch (...) {
    if (failed_allocations_in_thread() != before) {
      throw out_of_memory();
    }
    throw;
  }
}

// When an OCCT algorithm run in an Interrupt's range asked it for a user
// break (mitcad#5376: a rounding definition that gave way during an import
// built on for a second after its item was taken, and nothing said where):
// the last question answered no and the first answered yes, in seconds
// since the watch was made (negative where there was none), with where the
// algorithm's progress stood then (a fraction of its range). For the
// dressup tries' trace; asked from the algorithm's worker threads too.
class BreakWatch {
public:
  BreakWatch() : m_start(std::chrono::steady_clock::now()) {}
  BreakWatch(const BreakWatch&) = delete;
  BreakWatch& operator=(const BreakWatch&) = delete;

  // A question answered `broken`, the progress at `position`.
  void asked(bool broken, double position) noexcept;

  // Seconds since the watch was made.
  double elapsed() const noexcept;

  double last_unbroken() const noexcept { return m_last_unbroken.load(); }
  double last_unbroken_position() const noexcept { return m_last_position.load(); }
  double first_broken() const noexcept { return m_first_broken.load(); }
  double first_broken_position() const noexcept { return m_broken_position.load(); }

private:
  std::chrono::steady_clock::time_point m_start;
  std::atomic<double> m_last_unbroken{-1.0};
  std::atomic<double> m_last_position{0.0};
  std::atomic<double> m_first_broken{-1.0};
  std::atomic<double> m_broken_position{0.0};
};

// Where an OCCT algorithm spends its time, step by step, as lines for a
// trace (mitcad#5517: the kernel's offset of a body carrying a rounded
// thread's whole arcs ran past its definition's time, and nothing said in
// which of its steps). A step is the chain of progress scopes the
// algorithm reports its progress from, by their names ("-" for a scope
// without one). A report (shown) ends a piece of the algorithm's work: the
// time since the report before goes to the reporting step. A line is
// written when the reports come from another step than before (not when
// they return to an enclosing one) and when a piece took `slow_piece`
// seconds or more: the seconds since the watch was made, the algorithm's
// position (a share of its whole range), the step, its item (the scope's
// value of its maximum) and the seconds the piece took. At most
// `max_lines` such lines; finish() then writes the outcome with the steps
// that took longest and the last report. Reports come under the progress
// indicator's lock, one at a time; finish() after the algorithm returned.
class StepWatch {
public:
  explicit StepWatch(std::function<void(const std::string&)> line, double slow_piece = 0.25,
                     std::size_t max_lines = 80);
  StepWatch(const StepWatch&) = delete;
  StepWatch& operator=(const StepWatch&) = delete;

  // A report of `scope`'s progress, the algorithm at `position` (0 to 1).
  void shown(const Message_ProgressScope& scope, double position) noexcept;

  // The end of the run, `outcome` in words ("built", "not done …"): the
  // seconds since the watch was made, the steps that took longest and the
  // last report.
  void finish(const std::string& outcome) noexcept;

private:
  double elapsed() const noexcept;
  void write(const std::string& text) noexcept;

  std::function<void(const std::string&)> m_line;
  double m_slow_piece;
  std::size_t m_max_lines;
  std::size_t m_lines = 0;
  std::chrono::steady_clock::time_point m_start;
  // The reporting step's scopes (their addresses and maxima, outermost
  // first) and its words, of the last report.
  std::string m_key;
  std::string m_step;
  std::string m_last_item;
  double m_last_shown = 0.0;
  // Seconds by step, in the order the steps first reported.
  std::vector<std::pair<std::string, double>> m_totals;
};

// A progress range for one run of an OCCT algorithm, whose user break is
// this thread's cancel request (cancel.hpp); without a CancelScope an empty
// range, which stops nothing. It must live while the algorithm runs. With
// a `watch` (which must outlive it), the algorithm's questions are noted
// there; with `steps` (which must outlive it), its progress reports go
// there, also without a CancelScope (then nothing stops it).
class Interrupt {
public:
  explicit Interrupt(BreakWatch* watch = nullptr, StepWatch* steps = nullptr);
  Interrupt(const Interrupt&) = delete;
  Interrupt& operator=(const Interrupt&) = delete;

  // The range to run the algorithm in; one per Interrupt.
  Message_ProgressRange range();

private:
  occ::handle<Message_ProgressIndicator> m_indicator;
};

// Runs `step` with a range that stops it on a cancel request, then throws
// Cancelled if one came: an algorithm stopped early has not finished, and
// what it made goes. With a `watch`, its questions are noted there; with
// `steps`, its progress reports.
template <class Step>
void interruptible(Step&& step, BreakWatch* watch = nullptr, StepWatch* steps = nullptr) {
  Interrupt interrupt(watch, steps);
  step(interrupt.range());
  throw_if_cancelled();
}

// Builds an OCCT algorithm (Build(range) of the shape builders and the
// booleans) so that a cancel request stops it; with a `watch`, its
// questions for a user break are noted there.
template <class Algorithm>
void build(Algorithm& algorithm, BreakWatch* watch = nullptr) {
  interruptible([&](const Message_ProgressRange& range) { algorithm.Build(range); }, watch);
}

// What stops this thread's operations once a time has passed (mitcad#3614),
// beside the source that stopped them before (a cancel request still stops
// them, and their progress still reaches it). Once the time is up it keeps
// saying so.
class TimeLimit final : public CancelSource {
public:
  explicit TimeLimit(double seconds)
      : m_outer(cancel_source()),
        m_until(std::chrono::steady_clock::now() +
                std::chrono::duration_cast<std::chrono::steady_clock::duration>(
                    std::chrono::duration<double>(seconds))) {}

  bool cancel_requested() const noexcept override { return outer_cancelled() || expired(); }
  void progressed() const noexcept override {
    if (m_outer != nullptr) {
      m_outer->progressed();
    }
  }
  void failed_so_far(const std::string& failure) const noexcept override {
    if (m_outer != nullptr) {
      m_outer->failed_so_far(failure);
    }
  }
  void allocation_failed() const noexcept override {
    if (m_outer != nullptr) {
      m_outer->allocation_failed();
    }
  }
  bool outer_cancelled() const noexcept { return m_outer != nullptr && m_outer->cancel_requested(); }
  bool expired() const noexcept { return std::chrono::steady_clock::now() >= m_until; }

private:
  const CancelSource* m_outer;
  std::chrono::steady_clock::time_point m_until;
};

// While it lives, the failure this thread's operation stands at: it goes on
// with another way, and fails with `failure` should that fail too
// (note_failure, mitcad#7098). Only a failure in MitCad's own words is told
// (not a Standard_Failure's text, nor an empty one), and one told by an
// operation round this one stays: that is what the whole fails with.
class FailureSoFar {
public:
  explicit FailureSoFar(const std::exception_ptr& failure);
  explicit FailureSoFar(const std::string& failure);
  ~FailureSoFar();
  FailureSoFar(const FailureSoFar&) = delete;
  FailureSoFar& operator=(const FailureSoFar&) = delete;

private:
  void tell(const std::string& failure);

  bool m_told = false;
};

// Builds an OCCT algorithm as build() does, stopped once `seconds` have
// passed (mitcad#3614: a kernel step that would run for minutes on a way
// with another to go to): false when the time ran out (what it made
// goes), true when it finished. A cancel request still throws Cancelled.
template <class Algorithm>
bool build_within(Algorithm& algorithm, double seconds) {
  const TimeLimit limit(seconds);
  try {
    const CancelScope scope(limit);
    build(algorithm);
  } catch (const Cancelled&) {
    if (limit.outer_cancelled()) {
      throw;
    }
    return false;
  }
  return true;
}

// Sort key of a shape's position, used wherever several pieces need a
// deterministic geometric order: the centre of mass (of a solid, face or
// edge), then the lower corner of the bounding box, rounded to 1e-6 mm so
// that equal positions compare equal.
using ShapeKey = std::array<long long, 6>;
ShapeKey shape_key(const TopoDS_Shape& shape);

// A shape's centre of mass, its size (volume, area or length) and its
// shape_key, from one measure (mitcad#3167: a modelled thread's 16 000
// pieces each had their surface integral taken for their places and again
// for shape_key, after a copy of each was written to look it up). The same
// values shape_key and the shape's own properties give.
struct ShapePlace {
  gp_Pnt centre;
  double size = 0.0;
  ShapeKey key{};
};
ShapePlace shape_place(const TopoDS_Shape& shape);

// A point in the middle of an edge (by parameter), as a sort key.
ShapeKey edge_key(const TopoDS_Shape& edge);

// How far apart (mm, and mm^2 or mm^3 for a piece's size) two pieces'
// places must lie for piece_order to tell them apart by that component:
// far above the noise of the booleans (nanometres, differing between
// platforms and upstream rounding), far below the distance between two
// pieces of one face.
constexpr double kPieceTie = 1.0e-4;

// The order of the pieces that share a name: the "#k" FaceNamer::finish
// gives them, and the order Shape::find_faces lists the faces a reference
// matches (mitcad#895). The positions in `pieces`, ordered by shape_key's
// components (the centre of mass in X, Y and Z, then the lower corner of
// the bounding box), then by the piece's size (area, volume or length)
// and the upper corner of its box, each component telling two pieces
// apart only where they differ by more than kPieceTie: sorted by the
// component, the pieces fall into runs whose neighbours lie within
// kPieceTie of each other, and each run is ordered by the next component.
// So pieces lying symmetrically (their centres alike in X, differing in Y)
// are not ordered by the nanometres of rounding noise in X. Pieces alike
// in every component keep shape_key's order, then their order in
// `pieces`. Where the components that decide differ by more than
// kPieceTie, the order is shape_key's, as before mitcad#895, so the pieces
// of existing designs keep their numbers.
std::vector<std::size_t> piece_order(const std::vector<TopoDS_Shape>& pieces);

// What piece_order measures of a piece: its centre of mass, its size
// (volume, area or length; 0 for a vertex) and its bounding box.
struct PieceMeasure {
  gp_Pnt centre;
  double size = 0.0;
  double xmin = 0.0, ymin = 0.0, zmin = 0.0, xmax = 0.0, ymax = 0.0, zmax = 0.0;
};

// What measuring pieces took (mitcad#7386), for a trace: how many, how many
// of them were measured before (their measure kept by their bytes), and the
// seconds of writing the bytes, of the mass integrals and of the boxes, of
// all threads together.
struct PieceWork {
  std::size_t pieces = 0;
  std::size_t kept = 0;
  double bytes = 0.0;
  double integrals = 0.0;
  double boxes = 0.0;
};

// The measures of `pieces`, in their order, eight or more of them measured
// on several threads (mitcad#7386: the area integral of a face of a high
// degree reads its surface at up to 3721 points for each of its edges, and
// the pieces of a union of wrapped copies, one after the other, took longer
// than the union). Each is the same whatever thread measures it. Adds to
// `work` where it is given.
std::vector<PieceMeasure> piece_measures(const std::vector<TopoDS_Shape>& pieces, PieceWork* work = nullptr);
// piece_order of pieces measured already.
std::vector<std::size_t> piece_order(const std::vector<PieceMeasure>& measures);

// The order of the edges, or of the vertices, that share a name: the "#k"
// Shape gives them and the order find_edges and find_vertices list the
// ones a reference matches (mitcad#896). As piece_order, by the
// components edge_key and shape_key round (an edge's middle, then its
// centre of mass; a vertex's point, then the lower corner of its box),
// each telling two apart only where they differ by more than kPieceTie,
// then an edge's length and its box. So symmetric edges between the same
// two faces are not ordered by the nanometres of noise in their middles.
// Ones alike in every component keep the order of the rounded key, then
// their order in the list; where the deciding components differ by more
// than kPieceTie the order is the rounded key's, as before mitcad#896, so
// existing designs keep their references.
std::vector<std::size_t> edge_order(const std::vector<TopoDS_Shape>& edges);
std::vector<std::size_t> vertex_order(const std::vector<TopoDS_Shape>& vertices);

// Throws when OCCT's checker finds the shape invalid. The checker cannot be
// stopped: asked to stop, this throws Cancelled before it starts.
void require_valid(const TopoDS_Shape& shape, const char* operation);
// Whether OCCT's checker finds the shape valid (Cancelled as require_valid).
bool is_valid(const TopoDS_Shape& shape);

// is_valid and require_valid for the result of an operation whose inputs
// OCCT's checker found valid, where `kept` holds the inputs' faces (as the
// inputs hold them, with their orientations) that the result may share.
// A face the result shares, and every edge and vertex that only such faces
// use, is as it was checked; the checker sees the other faces and the faces
// that meet them at a vertex, so every edge and vertex any of those use in
// all its faces. That each shell is connected, holds no face twice and has
// one face on each side of each edge running along it in opposite
// directions is counted over the whole result. A solid of several shells
// (a body with a void) is also checked as a solid (how its shells lie in
// each other, BRepCheck_Solid), as the whole check does (mitcad#855).
// Where the result is not solids of shells, or anything of that does not
// hold, or most faces changed, the whole shape is checked as before.
// Mitcad's operations do not modify their inputs (input_check.hpp), and
// OCCT's face merge changes only what the faces it merges use, so the
// answer is the checker's on the whole shape (mitcad#121: on bodies of
// 5 000 faces the whole check took seconds after every join and cut near a
// few of them).
// (mitcad#5491) A face the result shares that the checker sees only because
// it meets a changed face at a vertex is checked as the checker checks it,
// all but whether its outlines cross themselves
// (BRepCheck_Wire::SelfIntersect): its outlines are the input's, edge for
// edge and with the same curves on it (FaceCurves), and the input's check
// found them not crossing. The checker's other checks are made face by face
// (each face, its wires, and each edge and vertex in each face and edge
// that uses it), so those faces and the changed ones are checked apart:
// the changed ones in full, the others without that one test, and each of
// their edges' curves on them as the geometric check does. A thread's face
// over all its turns (a crest of 14 turns on a tapped hole's wall) took a
// second there at every cut into the face it starts from: its two long
// helices run diagonally across its parameters and were intersected with
// each other again.
// What a check saw, for traces: the faces it gave the checker (0: the whole
// shape), why it checked the whole shape (null when it did not), how many
// solids of several shells it checked as solids, and how many of the faces
// it checked only as neighbours of changed ones (`near`, mitcad#5491).
struct WhereChanged {
  std::size_t faces = 0;
  const char* whole = nullptr;
  std::size_t solids = 0;
  std::size_t nearby = 0;
};
bool is_valid_where_changed(const TopoDS_Shape& result, const ShapeMap& kept, WhereChanged* report = nullptr);
void require_valid_where_changed(const TopoDS_Shape& result, const ShapeMap& kept, const char* operation,
                                 WhereChanged* report = nullptr);

// (mitcad#4925) The faces of a shape with the curves their edges have on
// them, as they are when this is made. OCCT's face merge writes such
// curves in place, also on faces it then leaves as they were: trying to
// join two faces of one cylinder that meet along its seam line, it swaps
// the two curves of a seam on the cylinder (ShapeUpgrade_UnifySameDomain,
// ReconstructMissedSeam), and the face it leaves no longer closes on its
// surface (a Join on a tube whose side a flange's footprint had split at
// the seam: the tube's side was not valid and could not be meshed, and the
// check where changed passed it as a face kept as it was). add_kept gives
// the faces a check where changed may skip: those whose edges' curves on
// them are still the same (the same curves, by identity, in the same
// order). A face whose curves changed is checked as a changed one. (Port
// patch 5052, mitcad#5052, makes the merge put back the curves of a group
// it gives up; the record still catches what other in-place writes leave:
// shape healing, edges given curves on rebuilt faces, sewing.)
class FaceCurves {
public:
  explicit FaceCurves(const TopoDS_Shape& shape);
  // Adds the faces whose edges' curves on them are as they were to `kept`;
  // returns how many faces it left out.
  int add_kept(ShapeMap& kept) const;

private:
  std::vector<std::pair<TopoDS_Shape, std::vector<const void*>>> m_faces;
};

// What OCCT's checker found first in a shape it refuses (mitcad#3157), for
// an operation that says in words why its result is invalid: the
// sub-shape and its status (`kind` "vertex", "edge", "wire", "face",
// "shell" or "solid"), the shape it was found in where that is another one
// (a wire's status in its face: `context`, `context_kind`), and for a face
// the checker calls unorientable the first problem of its edges or wires
// in it (`cause`). `text` is what the detail gives of it,
// " (face: BRepCheck_…)".
struct CheckFinding {
  TopoDS_Shape shape;
  BRepCheck_Status status = BRepCheck_NoError;
  const char* kind = "";
  TopoDS_Shape context;
  const char* context_kind = "";
  TopoDS_Shape cause_shape;
  BRepCheck_Status cause = BRepCheck_NoError;
  const char* cause_kind = "";
  std::string text;
  // The face the finding is about: the sub-shape or its context where that
  // is a face; null otherwise.
  TopoDS_Shape face() const;
};
// The words an operation adds to "<operation> produced an invalid shape"
// after ": " (empty where it cannot tell), what agents read besides the
// checker's finding, and the places to paint.
struct InvalidCause {
  std::string words;
  std::string detail;
  std::vector<ErrorPlace> places;
  // The operation widened the result's edges far beyond the operands'.
  bool widened = false;
};
using ExplainInvalid = std::function<InvalidCause(const CheckFinding&)>;
// The first finding of OCCT's checker on `shape`; none where it finds the
// shape valid (Cancelled and failed allocations as require_valid).
std::optional<CheckFinding> check_finding(const TopoDS_Shape& shape);
// (mitcad#6506) What OCCT's checker refuses in the faces of `result` not
// among `kept`, all of it, for an operation that made several changes at
// once and asks which of them a result that is not valid
// (is_valid_where_changed) is to be blamed on: each such face with a
// problem, and the wires, edges and vertices of it with one of their own or
// in a shape that uses them (none where the problem is the face's alone).
// Empty where the checker finds those faces valid: the problem then lies
// elsewhere.
struct RefusedFace {
  TopoDS_Shape face;
  std::vector<TopoDS_Shape> parts;
};
std::vector<RefusedFace> refused_where_changed(const TopoDS_Shape& result, const ShapeMap& kept);
// The text require_valid throws for `finding`: "<operation> produced an
// invalid shape", with ": " and `explain`'s words where it gives any, as
// placed_error() gives it (the checker's finding and the cause's detail in
// the detail). An `explain` that fails (an OCCT exception) adds nothing.
std::string invalid_error(const char* operation, const CheckFinding& finding, const ExplainInvalid& explain);
// require_valid_where_changed, whose refusal says why in `explain`'s words.
void require_valid_where_changed(const TopoDS_Shape& result, const ShapeMap& kept, const char* operation,
                                 WhereChanged* report, const ExplainInvalid& explain);
// How many checks so far (in the process) saw only the faces that changed,
// how many faces they gave the checker, and how many of those were checked
// only as neighbours of changed faces, without their outlines crossed
// (mitcad#5491) (for tests and traces).
struct ChecksWhereChanged {
  std::size_t checks = 0;
  std::size_t faces = 0;
  std::size_t nearby = 0;
};
ChecksWhereChanged checks_where_changed();

// Which vertices are meant, by a vertex's place and tolerance (all, when empty).
using VertexChoice = std::function<bool(const gp_Pnt&, double)>;
// The vertices of a shape whose tolerance is inflated: over `above` (mm) and ten
// times what the vertex's edges need (how far the vertex lies from their
// curves' and p-curves' ends, or the edges' own tolerances) (mitcad#235: a
// rounding left a corner's vertex a tolerance of 481 mm where its edge ends
// 0.12 mm from it, and OCCT's booleans then took the vertex for touching
// most of the body). With `tighten`, each such tolerance is set to what its
// edges need, in place: only on a shape of one's own (a working copy). A vertex
// that stands at several places of the shape counts once and keeps what any of
// them needs. With `only`, those it takes.
int inflated_vertices(const TopoDS_Shape& shape, bool tighten, double above = 1.0,
                      const VertexChoice& only = VertexChoice());
// Whether a vertex at `at` of this tolerance reaches to within `reach` of
// `edges`, into the band that a dressup of them changes.
bool vertex_reaches_band(const gp_Pnt& at, double tolerance, const TopoDS_Shape& edges, double reach);
// The width up to which a vertex hides nothing from a dressup's searches.
inline constexpr double kWideVertex = 1.0e-3;
// The largest tolerance of the vertices that reach into the band within `reach`
// of `edges`, by which a dressup of them measures there: a vertex 0.4 mm wide at
// a rib's top is no measure for the rib's foot beside the rim rounded with 1
// (mitcad#8056). Where no vertex of the shape is wider than kWideVertex, the
// largest of all, unmeasured.
double widest_vertex_near(const TopoDS_Shape& shape, const TopoDS_Shape& edges, double reach);

// The vertices of a shape whose tolerance is more than ten times what the
// vertex's edges need (as inflated_vertices says) and at least as wide as a
// face at the vertex (twice its area over its perimeter: a strip's width)
// (mitcad#4463: a bevel of 0.00002 whose ends the geometry kernel gave a
// tolerance of 0.0001, five times its width, on which a later shell's steps
// failed). With `tighten`, each such tolerance is set to what its edges
// need, in place: only on a shape of one's own (a working copy).
int vertices_wider_than_their_faces(const TopoDS_Shape& shape, bool tighten);

// The vertices of a shape whose tolerance is more than ten times what the
// vertex's edges need (as inflated_vertices says) and reaches across a gap
// of at least `gap` (mm) to an edge of `beside`, a shape about to be joined
// to it or cut out of it (mitcad#6087: a bevel's end vertices, which the
// geometry kernel gives a tolerance of 0.0001, 0.00009 beside the corner of
// the wall put back past the bevel: the boolean made one vertex of the two,
// and the wall's foot ran askew to the bevel's edge, 0.00009 too high).
// With `tighten`, each such tolerance is set to what its edges need, or to
// what reaches the edges of `beside` nearer than `gap`, in place: only on a
// shape of one's own (a working copy). A vertex that stands at several places
// of the shape (an extrusion's two ends share theirs) counts at each that
// reaches across, and keeps what any of its places needs.
int vertices_reaching_across(const TopoDS_Shape& shape, const TopoDS_Shape& beside, double gap, bool tighten);

// The pieces of the input's edges in a dressup's result (new edges on an
// input edge's 3D curve, which OCCT's build shares with it) whose curves on
// their faces lie off the 3D curve beyond their tolerance, but no farther
// than the input edge's own curves lie off it: the input's edge was already
// off its tolerance, which OCCT's checker, sampling the whole edge at other
// points, did not see (mitcad#343: a stored body's edge whose curve on a
// cylinder lies 1e-5 beyond its tolerance of 2.4e-4, cut back by a rounding
// at its end). Their tolerances are widened to their deviation, in place:
// only the result's own edges, not the input's (dressup.cpp). The number
// widened.
int widen_inherited_curve_tolerances(const TopoDS_Shape& result, const TopoDS_Shape& input);

// Whether every face and edge OCCT's checker rejects in an operation's
// result is one of its input's that the operation left as it was, rejected
// there too, an edge with only faces of the input beside it (a face's own
// faults do not depend on its neighbours, mitcad#5263): stored bodies of
// imported designs are at times invalid in places (a self-intersecting wire
// of a planar face, mitcad#107; slivers a revolve left along a cavity,
// mitcad#4512), and an operation elsewhere on them is then as good as its
// input. A problem of the shell or solid as a whole does not count as
// inherited, nor one of a face in `touched` (a dressup's faces at its
// edges, which it should have changed). The dressups (dressup.cpp, which
// defines it) and the booleans (boolean.cpp) take such results.
bool inherited_faults_only(const TopoDS_Shape& result, const TopoDS_Shape& input, const ShapeMap& touched);

// The volume of a shape by OCCT's BRepGProp, negative for a solid turned
// inside out. (brep_import.cpp's analysed_volume_of integrates with the
// analysis library instead, so that the import's reports agree with the
// queries.) One Gauss rule over a whole edge: for a sign, an order, a rough
// size, not for two volumes held together within a small share of them.
double volume_of(const TopoDS_Shape& shape);

// The volume of a shape and the area of a face or faces integrated knot span
// by knot span, the volume closed along the edges' own curves
// (analysis::closed_volume, analysis::surface_properties): for a result taken
// or refused by whether two of them agree. By volume_of's rule a body bounded
// by a spline whose spans are run through at another speed each can be off by
// several ten-thousandths, and a right result was refused for that
// (mitcad#7186; geometry.tight-measures reads the sources for such places).
double closed_volume_of(const TopoDS_Shape& shape);
double spanned_area_of(const TopoDS_Shape& shape);

// A compound of the shapes, also of one.
TopoDS_Compound compound_of(const std::vector<TopoDS_Shape>& shapes);
// A compound of the shapes, or the shape itself when there is one.
TopoDS_Shape compound_or_single(const std::vector<TopoDS_Shape>& shapes);

// Tells a fillet maker how two roundings wider than a strip between
// parallel faces meet (mitcad#5622): on the strip's middle line, or inside
// a ContactLineRidesScope (dressup.hpp) the later on the earlier one's
// contact line. Every BRepFilletAPI_MakeFillet of the geometry library is
// told so before its contours are added. Defined in dressup.cpp.
void ride_as_asked(BRepFilletAPI_MakeFillet& maker);

// The fillet feature's second builds (round_edges, dressup.cpp), for the
// other builders of roundings (mitcad#5411: the offset of faces making the
// roundings beside the moved faces again, round_layer): where the kernel
// left a contour twisted at its defaults, the walk finer (kFinerWalk);
// where a corner found no curve of an edge on a face round its vertex,
// OCCT's tolerances tightened (kTight). Set before the contours are added.
// Defined in dressup.cpp.
void walk_fillet_finer(BRepFilletAPI_MakeFillet& maker);
void tighten_fillet(BRepFilletAPI_MakeFillet& maker);
// Whether a corner failed for want of an edge's curve on a face round its
// vertex (the fillet feature's missing_corner_curve).
bool fillet_corner_lacks_curve(const BRepFilletAPI_MakeFillet& maker);

} // namespace mitcad::geometry::detail
