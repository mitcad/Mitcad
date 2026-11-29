// SPDX-License-Identifier: MIT
// One valley of a three-lobed body rounded up to the point where it runs
// into the third dome (mitcad#2699, GitHub mitcad/Mitcad#803).
//
// The body (three_lobes.hpp): three domed rods of radius 11, their axes
// 9.352797 from the z axis 120 degrees apart, joined. The valley between
// lobes 0 and 1 is a straight edge from the flat end to the domes' rims and
// an arc between the two domes, tangent to it, down to the point on the z
// axis where the three domes meet. Rounded with 3, Tangent Chain off and
// both edges picked (or Tangent Chain on and the straight edge picked, the
// chain stopping at that point, where the other valleys come in at an
// angle), the rounding ends against the third dome: its section crosses
// the other two valleys before that point, and the third dome cuts it off.
// The geometry kernel built the rounding on past the point, an open shell
// that took material away; the error then said the fillet was wider than
// the face beside its edge and could not meet the face beyond it. Now the
// chain's end against the dome is built as an end against a plane is
// (end_on_ball): the third dome's ball taken off near the end, the valley
// rounded, the ball put back.
//
// Checked: one valid closed solid without a note; exactly the body the
// same rounding on the two lobes alone (where the valley runs on over the
// domes and down the other side) gives with the third lobe joined after,
// by volume within 1e-6; more material than the body; the third lobe
// wholly kept; the rounding's faces named after the feature; the other two
// valleys still sharp.

#include <cstdio>
#include <exception>
#include <string>
#include <vector>

#include <BRepAlgoAPI_Cut.hxx>

#include "bundled_test.hpp"
#include "check.hpp"
#include "three_lobes.hpp"

namespace test {
namespace {

using namespace mitcad::geometry;
using namespace test::three_lobes;

// The valley between lobes 0 and 1 rounded with 3 on the three lobes,
// against the reference: the same rounding on lobes 0 and 1 alone, lobe 2
// joined after. `chain`: Tangent Chain on and the straight edge alone
// picked; else both edges picked, Tangent Chain off.
void round_valley(const char* label, bool chain) {
  const Lobes made = lobes();
  CHECK(made.body != nullptr && made.two != nullptr);
  if (!made.body || !made.two) {
    return;
  }
  CHECK(closed_solid(made.body->occt()));
  const std::string line = valley_line(*made.body, 60.0);
  const std::string arc = valley_arc(*made.body, 60.0);
  CHECK(!line.empty());
  CHECK(!arc.empty());
  if (line.empty() || arc.empty()) {
    std::fprintf(stderr, "%s: the valley's edges were not found\n", label);
    return;
  }
  FilletSet set;
  set.edges = chain ? std::vector<std::string>{line} : std::vector<std::string>{line, arc};
  set.radius = 3.0;
  set.tangent_chain = chain;
  ShapePtr result;
  try {
    result = fillet("F5", *made.body, {set});
  } catch (const std::exception& error) {
    std::fprintf(stderr, "%s: the fillet failed: %s\n", label, error.what());
    CHECK(false);
    return;
  }
  CHECK(result != nullptr);
  if (!result) {
    return;
  }
  const TopoDS_Shape& shape = result->occt();
  CHECK(closed_solid(shape));
  for (const std::string& note : result->notes()) {
    std::fprintf(stderr, "%s: note: %s\n", label, note.c_str());
  }
  CHECK(result->notes().empty());
  const double body = volume_of(made.body->occt());
  const double rounded = volume_of(shape);
  std::printf("%s: body %.6f, rounded %.6f\n", label, body, rounded);
  CHECK(rounded > body + 1.0);
  CHECK(holds_face_starting(*result, "F5:fillet("));

  // The reference: on the two lobes the valley runs on over the domes and
  // down the other side to the flat end, one chain, rounded whole.
  const std::string whole = valley_line(*made.two, 60.0);
  CHECK(!whole.empty());
  if (!whole.empty()) {
    FilletSet along;
    along.edges = {whole};
    along.radius = 3.0;
    try {
      const ShapePtr two = fillet("F5", *made.two, {along});
      const ShapePtr reference = two ? joined(*two, *made.lobe[2]) : nullptr;
      CHECK(reference != nullptr);
      if (reference) {
        const double expected = volume_of(reference->occt());
        std::printf("%s: the two lobes rounded, the third joined after: %.6f\n", label, expected);
        CHECK_NEAR_TOL(rounded, expected, 1e-6);
      }
    } catch (const std::exception& error) {
      std::fprintf(stderr, "%s: the reference failed: %s\n", label, error.what());
      CHECK(false);
    }
  }

  // (The third lobe wholly kept.)
  BRepAlgoAPI_Cut taken(made.lobe[2]->occt(), shape);
  CHECK(taken.IsDone());
  if (taken.IsDone()) {
    const double gone = volume_of(taken.Shape());
    if (gone > 1e-6) {
      std::fprintf(stderr, "%s: %.9f of the third lobe taken\n", label, gone);
    }
    CHECK(gone <= 1e-6);
  }
  // (The other valleys still sharp.)
  CHECK(!valley_line(*result, 180.0).empty());
  CHECK(!valley_line(*result, 300.0).empty());
}

void test_valley_rounded_into_the_third_dome() { round_valley("both edges, Tangent Chain off", false); }

void test_valley_chain_rounded_into_the_third_dome() { round_valley("the straight edge, Tangent Chain on", true); }

} // namespace
} // namespace test

MITCAD_BUNDLED_TEST(fillet_valley_into_dome) {
  test::guarded("test_valley_rounded_into_the_third_dome", test::test_valley_rounded_into_the_third_dome);
  test::guarded("test_valley_chain_rounded_into_the_third_dome",
                test::test_valley_chain_rounded_into_the_third_dome);
  if (test::failures == 0) {
    std::puts("test_fillet_valley_into_dome: all checks passed");
  }
  return test::failures == 0 ? 0 : 1;
}
