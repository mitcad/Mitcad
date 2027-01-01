// SPDX-License-Identifier: MIT
// Allocations that fail inside OCCT (mitcad#132): with the port's patch
// OCCT's allocator throws Standard_OutOfMemory instead of returning null
// (the collections wrote to the null block: the checker crashed in
// CSLib_Class2d under a memory limit) and counts the failure, per process
// and per thread (with the jobs of its thread pool), so an operation
// reports one that OCCT caught inside as out of memory.

#include <cstddef>
#include <cstdio>
#include <cstdlib>
#include <functional>
#include <future>
#include <new>
#include <stdexcept>
#include <string>
#include <thread>
#include <vector>

#include <BRepAdaptor_Curve.hxx>
#include <NCollection_Array1.hxx>
#include <NCollection_LocalArray.hxx>
#include <OSD_Parallel.hxx>
#include <Standard_Failure.hxx>
#include <Standard_OutOfMemory.hxx>
#include <TopExp.hxx>
#include <TopoDS_Vertex.hxx>
#include <gp_Circ.hxx>
#include <gp_Dir.hxx>
#include <gp_Lin.hxx>
#include <gp_Pnt.hxx>

// OSD_Parallel.hxx brings in windows.h, whose empty near and far macros
// would break check.hpp's near().
#undef near
#undef far

#include "../src/util.hpp"
#include "check.hpp"
#include "mitcad/geometry/cancel.hpp"
#include "mitcad/geometry/dressup.hpp"
#include "mitcad/geometry/faceops.hpp"
#include "mitcad/geometry/guard.hpp"
#include "mitcad/geometry/primitive.hpp"
#include "mitcad/geometry/query.hpp"
#include "mitcad/geometry/symmetry_check.hpp"

namespace test {
namespace {

using namespace mitcad::geometry;

void set_env(const char* name, const char* value) {
#ifdef _WIN32
  _putenv_s(name, value);
#else
  setenv(name, value, 1);
#endif
}

// A megabyte: 2^30 of them are more than any address space.
struct Megabyte {
  double values[1 << 17];
};

void test_collection_allocation_throws() {
  const std::size_t before = failed_allocations();
  bool thrown = false;
  try {
    NCollection_Array1<Megabyte> huge;
    huge.Resize(1, 1 << 30, false);
    // Not reached: without the patch the block was null here.
    huge.ChangeFirst().values[0] = 1.0;
  } catch (const Standard_OutOfMemory&) {
    thrown = true;
  }
  CHECK(thrown);
  CHECK(failed_allocations() == before + 1);
  // OCCT's other failures still carry their messages.
  const Standard_Failure failure("still there");
  CHECK(std::string(failure.what()) == "still there");
}

// A collection whose resize fails is left valid, and its destructor frees
// nothing twice (the port's patch 0032; before it the process ended here
// with "double free").
void test_collections_intact_after_failure() {
  bool thrown = false;
  {
    NCollection_Array1<Megabyte> array(1, 2);
    array.ChangeFirst().values[0] = 1.0;
    try {
      array.Resize(1, 1 << 30, false);
    } catch (const Standard_OutOfMemory&) {
      thrown = true;
    }
    CHECK(array.IsEmpty());
  }
  CHECK(thrown);
  thrown = false;
  {
    NCollection_LocalArray<double, 4> local(1000);
    local[999] = 1.0;
    try {
      local.Allocate(std::size_t(1) << 60);
    } catch (const Standard_OutOfMemory&) {
      thrown = true;
    }
    CHECK(local.Size() == 0);
  }
  CHECK(thrown);
}

// Fails one allocation in OCCT's collections and catches the failure, as
// the checker catches its own.
void fail_one_allocation() {
  try {
    NCollection_Array1<Megabyte> huge;
    huge.Resize(1, 1 << 30, false);
    huge.ChangeFirst().values[0] = 1.0;
  } catch (const Standard_OutOfMemory&) {
  }
}

// Failures in the jobs of OCCT's thread pool count for the thread that ran
// the loop; those of another thread do not, but count for the process.
void test_failures_are_counted_per_thread() {
  constexpr int kJobs = 64;
  const std::size_t process = failed_allocations();
  const std::size_t here = failed_allocations_in_thread();
  OSD_Parallel::For(0, kJobs, [](int) { fail_one_allocation(); }, false);
  CHECK(failed_allocations_in_thread() == here + kJobs);
  CHECK(failed_allocations() == process + kJobs);
  std::thread other([] { fail_one_allocation(); });
  other.join();
  CHECK(failed_allocations_in_thread() == here + kJobs);
  CHECK(failed_allocations() == process + kJobs + 1);
}

// One OCCT caught inside the operation, which only the count tells.
void test_caught_failure_is_out_of_memory() {
  PrimitiveSpec box;
  box.feature = "F1";
  box.a = 10;
  box.b = 10;
  box.c = 10;
  set_env("MITCAD_TEST_OCCT_ALLOCATION_FAILS", "primitive");
  std::string error;
  try {
    primitive(box);
  } catch (const std::exception& e) {
    error = e.what();
  }
  set_env("MITCAD_TEST_OCCT_ALLOCATION_FAILS", "");
  CHECK(error == "primitive: out of memory");
  CHECK(primitive(box) != nullptr);
}

// An edge of the cap of `body`, a box with one upright edge rounded, that runs
// on into that rounding's arc: part of a tangent chain. Empty where none is.
std::string edge_beside_arc(const Shape& body) {
  for (int a = 0; a < body.edge_count(); ++a) {
    const BRepAdaptor_Curve arc(body.edge(a));
    if (arc.GetType() != GeomAbs_Circle) {
      continue;
    }
    const gp_Dir axis = arc.Circle().Axis().Direction();
    for (int e = 0; e < body.edge_count(); ++e) {
      const BRepAdaptor_Curve line(body.edge(e));
      TopoDS_Vertex common;
      if (line.GetType() == GeomAbs_Line && line.Line().Direction().IsNormal(axis, 1.0e-6) &&
          TopExp::CommonVertex(body.edge(a), body.edge(e), common)) {
        return body.edge_name(e);
      }
    }
  }
  return {};
}

// A fillet and a chamfer whose allocation fails outside the kernel's own
// tries: in each check round them, which take a failure of the kernel's for
// "nothing found", they fail as out of memory; in the join of faces after
// them, whose body stands without the join, they are built (W-1024). A
// std::bad_alloc of our own code inside a check's try, which no count tells,
// fails them the same way (W-1027).
void test_failure_round_a_dressup() {
  constexpr const char* kFails = "MITCAD_TEST_OCCT_ALLOCATION_FAILS";
  constexpr const char* kThrows = "MITCAD_TEST_OCCT_OUT_OF_MEMORY";
  PrimitiveSpec spec;
  spec.feature = "F1";
  spec.a = 10;
  spec.b = 10;
  spec.c = 10;
  const ShapePtr box = primitive(spec);
  const std::string edge = box->edge_name(0);
  ChamferSet bevel;
  bevel.edges = {edge};
  bevel.spec.distance = 1.0;
  const auto dressed = [&](bool rounding) {
    return rounding ? fillet("F2", *box, {edge}, 1.0) : chamfer("F2", *box, {bevel});
  };
  // The places, and whether a fillet and a chamfer have them.
  struct Place {
    const char* name;
    bool fillet;
    bool chamfer;
    bool thrown = false; // std::bad_alloc, not one of OCCT's caught inside
  };
  constexpr Place kChecks[] = {
      {"fillet check", true, false},        // refuse_unclean_result
      {"left sharp check", true, false},    // refuse_edges_left_sharp
      {"crossing bevel check", false, true}, // refuse_crossing_bevel
      {"ridge check", true, true},          // short_of_ridge
      {"remnants check", true, true},       // without_remnants
      {"dressup side", true, true},         // dressup_side: which side to check
      {"dressup check", true, true},        // dressup_check
      {"fillet check selection", true, false, true},    // refuse_unclean_result
      {"left sharp selection", true, false, true},      // refuse_edges_left_sharp
      {"narrow face radius", true, false, true},        // narrow_face_words, through both its catches
      {"crossing bevel selection", false, true, true},  // refuse_crossing_bevel
  };
  for (const bool rounding : {true, false}) {
    const double whole = volume(*dressed(rounding));
    const std::size_t here = failed_allocations_in_thread();
    set_env(kFails, "face join");
    const ShapePtr unjoined = dressed(rounding);
    set_env(kFails, "");
    CHECK(unjoined != nullptr && near(volume(*unjoined), whole));
    CHECK(failed_allocations_in_thread() == here);
    const std::string wanted = rounding ? "fillet: out of memory" : "chamfer: out of memory";
    for (const Place& place : kChecks) {
      if (!(rounding ? place.fillet : place.chamfer)) {
        continue;
      }
      const char* variable = place.thrown ? kThrows : kFails;
      std::string error;
      set_env(variable, place.name);
      try {
        dressed(rounding);
      } catch (const std::exception& e) {
        error = e.what();
      }
      set_env(variable, "");
      if (error != wanted) {
        std::fprintf(stderr, "%s of a %s: \"%s\"\n", place.name, rounding ? "fillet" : "chamfer", error.c_str());
      }
      CHECK(error == wanted);
    }
  }
  // Part of a tangent chain whose next corner, rounded with 1, is tighter
  // than the size of 2: the selected edge is dressed alone first
  // (dressed_alone), whose failure the other ways would follow (W-1028).
  const ShapePtr cornered = fillet("F2", *box, {edge}, 1.0);
  FilletSet round_part;
  round_part.edges = {edge_beside_arc(*cornered)};
  round_part.radius = 2.0;
  round_part.tangent_chain = false;
  ChamferSet bevel_part;
  bevel_part.edges = round_part.edges;
  bevel_part.spec.distance = 2.0;
  bevel_part.tangent_chain = false;
  CHECK(!round_part.edges.front().empty());
  for (const bool rounding : {true, false}) {
    std::string error;
    set_env(kThrows, "edges dressed alone");
    try {
      if (rounding) {
        fillet("F3", *cornered, {round_part});
      } else {
        chamfer("F3", *cornered, {bevel_part});
      }
    } catch (const std::exception& e) {
      error = e.what();
    }
    set_env(kThrows, "");
    const std::string wanted = rounding ? "fillet: out of memory" : "chamfer: out of memory";
    if (error != wanted) {
      std::fprintf(stderr, "edges dressed alone of a %s: \"%s\"\n", rounding ? "fillet" : "chamfer", error.c_str());
    }
    CHECK(error == wanted);
  }
}

// A failure that is caught in work outside the operations (a symmetry test, a
// measurement) is told to what stops the thread's operations once its scope
// ends, also one in a job of OCCT's thread pool. One of another thread is not,
// nor one of a step that stands without it and took it out of the count
// (mitcad#8181, W-1030).
void test_scope_tells_caught_failures() {
  class Told final : public CancelSource {
  public:
    bool cancel_requested() const noexcept override { return false; }
    void allocation_failed() const noexcept override { m_told = true; }
    bool told() const noexcept { return m_told; }

  private:
    mutable bool m_told = false;
  };
  const auto told_of = [](const std::function<void()>& work) {
    const Told source;
    {
      const CancelScope scope(source);
      work();
    }
    return source.told();
  };
  CHECK(told_of(fail_one_allocation));
  CHECK(told_of([] { OSD_Parallel::For(0, 8, [](int) { fail_one_allocation(); }, false); }));
  CHECK(!told_of([] {
    std::thread other(fail_one_allocation);
    other.join();
  }));
  CHECK(!told_of([] { mitcad::geometry::detail::done_without_failed_allocation(fail_one_allocation); }));
}

// The process's count, by which the memory guards refuse a command, never
// shows a failure of a step that stands without it, and shows one of other
// work beside such a step once the step is done (W-1032).
void test_process_count_without_the_joins() {
  using mitcad::geometry::detail::done_without_failed_allocation;
  const std::size_t before = failed_allocations();
  std::size_t inside = before + 1;
  CHECK(!done_without_failed_allocation([&] {
    fail_one_allocation();
    CHECK(!done_without_failed_allocation(fail_one_allocation));
    inside = failed_allocations();
  }));
  CHECK(inside == before);
  CHECK(failed_allocations() == before);
  CHECK(done_without_failed_allocation([&] {
    std::thread other(fail_one_allocation);
    other.join();
    inside = failed_allocations();
  }));
  CHECK(inside == before);
  CHECK(failed_allocations() == before + 1);
  // One of the operation's own that no call of OCCT's counted.
  CHECK(!done_without_failed_allocation([] {
    mitcad::geometry::run_operation("apart", [] { throw std::bad_alloc(); });
  }));
  CHECK(failed_allocations() == before + 1);
  // Many at once, each with a failure of its own.
  std::vector<std::thread> threads;
  for (int i = 0; i < 8; ++i) {
    threads.emplace_back([] {
      for (int k = 0; k < 50; ++k) {
        done_without_failed_allocation(fail_one_allocation);
      }
    });
  }
  for (std::thread& thread : threads) {
    thread.join();
  }
  CHECK(failed_allocations() == before + 1);
  fail_one_allocation();
  CHECK(failed_allocations() == before + 2);
}

// A step whose thread was asked to stop, as a kernel call given up by a cancel
// goes on in its join, holds the process's count no longer: a failure of the
// next command's shows while the step still runs, and the count never falls
// again. One that nobody stops holds it until it is done (W-1035).
void test_process_count_past_a_step_given_up() {
  using mitcad::geometry::detail::done_without_failed_allocation;
  for (const bool given_up : {true, false}) {
    const std::size_t before = failed_allocations();
    CancelFlag source;
    std::promise<void> entered;
    std::promise<void> leave;
    bool done = true;
    std::thread call([&] {
      const CancelScope scope(source);
      done = done_without_failed_allocation([&] {
        fail_one_allocation();
        entered.set_value();
        leave.get_future().wait();
      });
    });
    entered.get_future().wait();
    CHECK(failed_allocations() == before);
    if (given_up) {
      source.cancel();
    }
    const std::size_t started = failed_allocations();
    std::thread other(fail_one_allocation);
    other.join();
    CHECK(failed_allocations() == started + (given_up ? 1 : 0));
    CHECK(failed_allocations_so_far() == before + 2);
    // A step of the next command's own, beside it.
    std::size_t inside = 0;
    CHECK(!done_without_failed_allocation([&] {
      fail_one_allocation();
      inside = failed_allocations();
    }));
    CHECK(inside == started + (given_up ? 1 : 0));
    CHECK(failed_allocations() == inside);
    leave.set_value();
    call.join();
    CHECK(!done);
    CHECK(failed_allocations() == before + (given_up ? 2 : 1));
  }
}

// An allocation that fails where a shell looks for a seam to move, before the
// kernel's own operation, and in the classes of a body's faces: both take a
// failure of the kernel's for "nothing found" and fail as out of memory
// (W-1030).
void test_failure_taken_for_nothing_found() {
  constexpr const char* kFails = "MITCAD_TEST_OCCT_ALLOCATION_FAILS";
  PrimitiveSpec spec;
  spec.feature = "F1";
  spec.a = 10;
  spec.b = 10;
  spec.c = 10;
  const ShapePtr box = primitive(spec);
  ShellSpec wall;
  wall.inside = 1.0;
  const auto shelled = [&] { shell("F2", *box, wall); };
  const auto classed = [&] { symmetry_check(*box, gp_Pnt(0, 0, 0), gp_Dir(1, 0, 0), 0.01); };
  set_env(kFails, "seam move");
  const bool shell_failed = throws_with(shelled, "shell: out of memory");
  set_env(kFails, "symmetry check");
  const bool check_failed = throws_with(classed, "symmetry check: out of memory");
  set_env(kFails, "");
  CHECK(shell_failed);
  CHECK(check_failed);
  shelled();
  classed();
}

// An operation whose std::bad_alloc became its error, and a caller that goes
// another way after that error: the operation round both still fails as out of
// memory (W-1027), and a step that stands without it leaves no count behind.
void test_failure_gone_round() {
  constexpr const char* kThrows = "MITCAD_TEST_OCCT_OUT_OF_MEMORY";
  const auto inner = [] { run_operation("inner", [] {}); };
  const std::size_t here = failed_allocations_in_thread();
  set_env(kThrows, "inner");
  std::string error;
  try {
    run_operation("outer", [&] {
      try {
        inner();
      } catch (const std::runtime_error&) {
      }
    });
  } catch (const std::exception& e) {
    error = e.what();
  }
  const std::size_t counted = failed_allocations_in_thread();
  const bool done = mitcad::geometry::detail::done_without_failed_allocation(inner);
  set_env(kThrows, "");
  CHECK(error == "outer: out of memory");
  CHECK(counted == here + 1);
  CHECK(!done);
  CHECK(failed_allocations_in_thread() == counted);
}

} // namespace

void allocation_tests() {
  guarded("collection allocation throws", test_collection_allocation_throws);
  guarded("collections intact after a failure", test_collections_intact_after_failure);
  guarded("failures are counted per thread", test_failures_are_counted_per_thread);
  guarded("caught failure is out of memory", test_caught_failure_is_out_of_memory);
  guarded("a scope tells caught failures", test_scope_tells_caught_failures);
  guarded("process count without the joins", test_process_count_without_the_joins);
  guarded("process count past a step given up", test_process_count_past_a_step_given_up);
  guarded("failure round a fillet or chamfer", test_failure_round_a_dressup);
  guarded("failure taken for nothing found", test_failure_taken_for_nothing_found);
  guarded("failure an operation goes round", test_failure_gone_round);
}

} // namespace test
