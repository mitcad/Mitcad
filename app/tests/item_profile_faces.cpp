// SPDX-License-Identifier: MIT
// The faces of picked profiles (framework/ItemProfileFaces.hpp, mitcad#6402):
// a whole dense sketch's profiles asked again and again, as a command's
// arrow and its highlights do at every typed character, are built once (they
// were built in every pass: the 64 kept were cleared several times in each),
// a face the view shows is taken and none built, and a region or a surface
// that changed is built again.
#include "UnitTests.hpp"
#include "framework/ItemProfileFaces.hpp"

#include <cstdio>
#include <string>

#include <BRepBuilderAPI_MakeFace.hxx>
#include <QString>
#include <TopoDS_Shape.hxx>
#include <gp_Pln.hxx>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "item_profile_faces.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

using mitcad::ItemProfileFaces;

TopoDS_Shape newFace() { return BRepBuilderAPI_MakeFace(gp_Pln(), 0.0, 1.0, 0.0, 1.0).Shape(); }

// The faces with the counts of what they asked for.
struct Counted {
  ItemProfileFaces faces;
  int asked = 0; // the view, for the one it shows
  int built = 0;

  TopoDS_Shape face(int region, const std::string& stamp, const QString& surface, int profiles,
                    const TopoDS_Shape& shown = TopoDS_Shape()) {
    return faces.face(
        QStringLiteral("F1|r%1").arg(region), stamp, surface, profiles,
        [&]() {
          ++asked;
          return shown;
        },
        [&]() {
          ++built;
          return newFace();
        });
  }
};

void wholeSketchBuiltOnce() {
  constexpr int kProfiles = 271;
  Counted counted;
  TopoDS_Shape first;
  for (int pass = 0; pass < 6; ++pass) {
    for (int region = 0; region < kProfiles; ++region) {
      const TopoDS_Shape face = counted.face(region, "h" + std::to_string(region), QString(), kProfiles);
      CHECK(!face.IsNull());
      if (region == 0) {
        if (pass == 0) {
          first = face;
        }
        CHECK(face.IsSame(first)); // the same object: its mesh and its highlight stay
      }
    }
  }
  CHECK(counted.built == kProfiles);
  CHECK(counted.asked == kProfiles);
}

void shownFaceTaken() {
  Counted counted;
  const TopoDS_Shape shown = newFace();
  CHECK(counted.face(0, "h", QString(), 1, shown).IsSame(shown));
  CHECK(counted.face(0, "h", QString(), 1).IsSame(shown)); // kept, the view no longer asked
  CHECK(counted.built == 0);
  CHECK(counted.asked == 1);
}

void changedBuiltAgain() {
  Counted counted;
  const TopoDS_Shape before = counted.face(0, "h", QString(), 1);
  CHECK(!counted.face(0, "changed", QString(), 1).IsSame(before));
  counted.face(0, "changed", QStringLiteral("cylinder"), 1);
  CHECK(counted.built == 3);
  counted.face(0, std::string(), QString(), 1); // no stamp: never kept, nor asked of the view
  counted.face(0, std::string(), QString(), 1);
  CHECK(counted.built == 5);
  CHECK(counted.asked == 3);
  counted.face(0, "h", QString(), 1);
  counted.faces.clear();
  counted.face(0, "h", QString(), 1);
  CHECK(counted.built == 7);
}

void bounded() {
  // Regions that are gone do not pile up: with one profile in the design
  // the least are kept, and one more clears them.
  Counted counted;
  for (int region = 0; region <= ItemProfileFaces::kLeastKept; ++region) {
    counted.face(region, "h", QString(), 1);
  }
  const int built = counted.built;
  counted.face(0, "h", QString(), 1);
  CHECK(counted.built == built + 1);
}

int itemProfileFacesTests() {
  wholeSketchBuiltOnce();
  shownFaceTaken();
  changedBuiltAgain();
  bounded();
  return failures;
}

} // namespace

MITCAD_UNIT_TEST(itemProfileFacesTests);
