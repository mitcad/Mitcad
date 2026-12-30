// SPDX-License-Identifier: MIT
// An operation that failed one way and goes on with another tells the failure
// it stands at (detail::FailureSoFar, mitcad#7098), so that given up at the
// kernel's time limit it says why, not the time alone; it takes the failure
// back when it ends:
//
//  - detail::first_of, the ways of Offset Face and Move Face: the first
//    way's failure while the second runs, where that is the one said should
//    both fail; the outermost stays where one such pair runs in another; the
//    kernel's own text is not told;
//  - Delete Face, whose neighbours do not close the gap, while it looks for
//    a channel to fill;
//  - Thicken, whose wall closes a face, while it looks for that face.

#include <cstdio>
#include <exception>
#include <functional>
#include <stdexcept>
#include <string>
#include <vector>

#include <Standard_Failure.hxx>
#include <gp_Dir.hxx>
#include <gp_Pnt.hxx>
#include <gp_Vec.hxx>

#include "../src/replace.hpp"
#include "bundled_test.hpp"
#include "check.hpp"
#include "mitcad/geometry/cancel.hpp"
#include "mitcad/geometry/faceops.hpp"
#include "mitcad/geometry/primitive.hpp"
#include "mitcad/geometry/surface_sweeps.hpp"
#include "mitcad/geometry/surfaces.hpp"
#include "mitcad/geometry/user_error.hpp"

namespace test {
namespace {

using namespace mitcad::geometry;

// Keeps what it is told and never asks to stop.
class Told final : public CancelSource {
public:
  bool cancel_requested() const noexcept override { return false; }
  void failed_so_far(const std::string& failure) const noexcept override { all.push_back(failure); }

  // The failure told and not taken back; empty for none.
  std::string now() const { return all.empty() ? std::string() : all.back(); }

  mutable std::vector<std::string> all;
};

// What `operation` fails with while `told` listens; empty when it does not.
std::string failure_of(const Told& told, const std::function<void()>& operation) {
  const CancelScope scope(told);
  try {
    operation();
  } catch (const std::exception& error) {
    return error.what();
  }
  return {};
}

// A way of an operation. (A std::function, so that no compiler sees that
// these ways never return and warns of the code after their calls.)
using Way = std::function<ShapePtr()>;

void test_first_of() {
  Told told;
  std::string during;
  const Way second = [&]() -> ShapePtr {
    during = told.now();
    throw std::runtime_error("second");
  };
  const Way first = []() -> ShapePtr { throw std::runtime_error("first"); };
  CHECK(failure_of(told, [&] { detail::first_of(first, second, 0); }) == "first");
  CHECK(during == "first");
  CHECK(told.now().empty());
  // The second way's failure is the one said: the first is not told.
  CHECK(failure_of(told, [&] { detail::first_of(first, second, 1); }) == "second");
  CHECK(during.empty());
  // One pair in another: the outer failure stays, also after the inner pair.
  std::string after;
  const Way innermost = []() -> ShapePtr { throw std::runtime_error("inner"); };
  const Way inner = [&]() -> ShapePtr {
    try {
      detail::first_of(innermost, second, 0);
    } catch (const std::runtime_error&) {
    }
    after = told.now();
    throw std::runtime_error("third");
  };
  CHECK(failure_of(told, [&] { detail::first_of(first, inner, 0); }) == "first");
  CHECK(during == "first");
  CHECK(after == "first");
  CHECK(told.now().empty());
  // The kernel's own text.
  const Way kernel = []() -> ShapePtr { throw Standard_Failure("Courbes non jointives"); };
  failure_of(told, [&] { detail::first_of(kernel, second, 0); });
  CHECK(during.empty());
}

void test_delete_face() {
  PrimitiveSpec spec;
  spec.feature = "F2";
  spec.kind = PrimitiveKind::Box;
  spec.a = 60.0;
  spec.b = 40.0;
  spec.c = 20.0;
  const ShapePtr block = primitive(spec);
  Told told;
  // Two opposite sides leave a gap nothing closes.
  const std::string said = failure_of(told, [&] { delete_faces("F5", *block, {"F2:side0", "F2:side2"}); });
  CHECK(said.find("cannot be deleted") != std::string::npos);
  CHECK(!told.all.empty() && told.all.front() == said);
  CHECK(told.now().empty());
}

PathCurve line(const std::string& name, const gp_Pnt& a, const gp_Pnt& b) {
  PathCurve piece;
  piece.name = name;
  piece.curve.kind = ModelCurveKind::Line;
  piece.curve.start = a;
  piece.curve.end = b;
  return piece;
}

// A U 2 mm wide thickened 3 mm toward its inside, which closes its bottom
// (test_surface_modelling.cpp); toward its outside it is built.
void test_thicken() {
  const Path u = {line("c1", gp_Pnt(0, 10, 0), gp_Pnt(0, 0, 0)), line("c2", gp_Pnt(0, 0, 0), gp_Pnt(2, 0, 0)),
                  line("c3", gp_Pnt(2, 0, 0), gp_Pnt(2, 10, 0))};
  const ShapePtr sheet = extrude_sheet("F2", {u}, gp_Vec(), gp_Dir(0, 0, 1), 10.0, 0.0);
  int refused = 0;
  for (const double wall : {3.0, -3.0}) {
    Told told;
    const std::string said = failure_of(told, [&] { thicken("F4", *sheet, wall, false); });
    CHECK(told.now().empty());
    if (said.empty()) {
      CHECK(told.all.empty());
      continue;
    }
    ++refused;
    std::fprintf(stderr, "thicken: %s\ntold: %s\n", said.c_str(),
                 told.all.empty() ? "nothing" : told.all.front().c_str());
    CHECK(said.find("the thickness closes a face") != std::string::npos);
    CHECK(!told.all.empty() && error_message(told.all.front()).compare(0, 7, "thicken") == 0);
  }
  CHECK(refused == 1);
}

} // namespace
} // namespace test

MITCAD_BUNDLED_TEST(failure_so_far) {
  test::guarded("test_first_of", test::test_first_of);
  test::guarded("test_delete_face", test::test_delete_face);
  test::guarded("test_thicken", test::test_thicken);
  return test::failures == 0 ? 0 : 1;
}
