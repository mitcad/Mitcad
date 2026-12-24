// SPDX-License-Identifier: MIT
// An error the geometry kernel raises in a measurement of a shell's wall
// that is built already (mitcad#6268, after mitcad#6107: the reported
// part's correct 2 mm wall was refused because the distance from a rounding
// to its inside, asked for the notes alone, raised an error without a
// message, and the refusal said that the kernel's offset had raised it).
// The errors are raised on request (MITCAD_TEST_OCCT_REFUSES):
//
//  - "shell wall notes": the distance that failed there, on the reported
//    part's block (rounded_corner_block.hpp). The wall is the kernel's own,
//    as without the error (its volume, 50 faces, valid), its other notes
//    stay, and a note says that the wall could not be measured beside the
//    roundings, those faces its places.
//  - "shell wall check": the check that the wall leaves the removed faces
//    open, on a plain block. The wall is refused, naming that check and not
//    the offset.
//  - "shell offset and wall check": the kernel's offset fails and the
//    cavity's wall is built, then its first check raises. Refused, naming
//    that check; the offset's failure stands in the detail.

#include <cstddef>
#include <cstdio>
#include <cstdlib>
#include <exception>
#include <string>
#include <vector>

#include <BRepCheck_Analyzer.hxx>

#include "../src/shell_cavity.hpp"
#include "bundled_test.hpp"
#include "check.hpp"
#include "mitcad/geometry/faceops.hpp"
#include "mitcad/geometry/primitive.hpp"
#include "mitcad/geometry/query.hpp"
#include "mitcad/geometry/user_error.hpp"
#include "rounded_corner_block.hpp"

namespace test {
namespace {

using namespace mitcad::geometry;
namespace corner = rounded_corner_block;

// Asks for the error while it lives.
class Raised {
public:
  explicit Raised(const char* where) { set(where); }
  ~Raised() { set(""); }
  Raised(const Raised&) = delete;
  Raised& operator=(const Raised&) = delete;

private:
  static void set(const char* value) {
#ifdef _WIN32
    _putenv_s("MITCAD_TEST_OCCT_REFUSES", value);
#else
    if (value[0] == '\0') {
      unsetenv("MITCAD_TEST_OCCT_REFUSES");
    } else {
      setenv("MITCAD_TEST_OCCT_REFUSES", value, 1);
    }
#endif
  }
};

bool says(const std::string& text, const std::string& part) { return text.find(part) != std::string::npos; }

void test_notes_measuring_raises() {
  const ShapePtr body = corner::block();
  CHECK(body != nullptr);
  if (!body) {
    return;
  }
  ShapePtr wall;
  std::vector<std::string> trace;
  {
    const Raised raised("shell wall notes");
    const detail::ShellTraceCapture capture;
    wall = corner::shelled(*body, 2.0);
    trace = capture.lines();
  }
  CHECK(wall != nullptr);
  if (!wall) {
    return;
  }
  CHECK(BRepCheck_Analyzer(wall->occt()).IsValid());
  CHECK_NEAR(volume(*wall), corner::kShelled);
  CHECK(wall->face_count() == 50);
  // The kernel's own wall, not one built another way after it.
  bool measured_failed = false;
  for (const std::string& line : trace) {
    measured_failed = measured_failed || says(line, "not measured: the wall beside ");
    CHECK(!says(line, "the kernel's offset raised"));
    CHECK(!says(line, "the kernel's offset failed"));
  }
  CHECK(measured_failed);
  // What did not need the distance is said as before.
  CHECK(corner::noted(*wall, "closes up at this wall thickness, which is not less than its radius"));
  int notes = 0;
  for (std::size_t i = 0; i < wall->notes().size(); ++i) {
    const std::string& note = wall->notes()[i];
    std::fprintf(stderr, "note: %s\n", note.c_str());
    if (!says(note, "the wall could not be measured beside ")) {
      continue;
    }
    ++notes;
    CHECK(says(note, "it may not be as thick as given there"));
    // The faces are painted, not named.
    CHECK(!says(note, "F6"));
    const std::vector<Shape::NotePlace>& places = wall->note_places()[i];
    CHECK(!places.empty());
    const std::string counted =
        places.size() == 1 ? std::string("beside a face;") : "beside " + std::to_string(places.size()) + " faces;";
    CHECK(says(note, counted));
    for (const Shape::NotePlace& place : places) {
      CHECK(place.kind == Shape::NotePlace::Kind::Face);
      CHECK(!body->find_faces(place.name).empty());
    }
  }
  CHECK(notes == 1);
}

ShapePtr plain_block() {
  PrimitiveSpec spec;
  spec.feature = "F1";
  spec.kind = PrimitiveKind::Box;
  spec.a = 40.0;
  spec.b = 30.0;
  spec.c = 20.0;
  return primitive(spec);
}

// What the plain block's 1 mm shell with its top removed is refused with
// while the error is raised; empty when it is built.
std::string refusal(const char* where) {
  const ShapePtr body = plain_block();
  ShellSpec spec;
  spec.faces = {"F1:top"};
  spec.inside = 1.0;
  std::string said;
  const Raised raised(where);
  try {
    shell("F2", *body, spec);
  } catch (const std::exception& error) {
    said = error.what();
  }
  std::fprintf(stderr, "%s: %s\n", where, said.c_str());
  return said;
}

void test_deciding_check_raises() {
  // (Built without the error.)
  CHECK(refusal("").empty());

  const std::string opening = refusal("shell wall check");
  CHECK(error_message(opening) == detail::kOpeningsUnchecked);
  CHECK(!says(opening, "offset"));

  const std::string cavity = refusal("shell offset and wall check");
  CHECK(error_message(cavity) == detail::kKeptFacesUnchecked);
  CHECK(!says(error_message(cavity), "offset"));
  // The kernel's own failure, for agents.
  CHECK(says(cavity, "the geometry kernel's own wall failed before: shell failed;"));
}

} // namespace
} // namespace test

MITCAD_BUNDLED_TEST(shell_measuring_raises) {
  test::guarded("test_notes_measuring_raises", test::test_notes_measuring_raises);
  test::guarded("test_deciding_check_raises", test::test_deciding_check_raises);
  if (test::failures == 0) {
    std::puts("test_shell_measuring_raises: all checks passed");
  }
  return test::failures == 0 ? 0 : 1;
}
