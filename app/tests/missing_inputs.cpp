// SPDX-License-Identifier: MIT
// The profiles and curves Replace Component marked are left out of what an
// edit panel opens (mitcad#7075, framework/MissingInputs.hpp).
#include "UnitTests.hpp"
#include "framework/MissingInputs.hpp"

#include <QByteArray>
#include <QJsonDocument>

#include <cstdio>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "missing_inputs.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

QJsonObject json(const char* text) { return QJsonDocument::fromJson(QByteArray(text)).object(); }

} // namespace

int missingInputsTests() {
  using mitcad::withoutMissingInputs;
  int leftOut = -1;
  // Nothing marked: as it is.
  const QJsonObject whole =
      json(R"({"type": "extrude", "profiles": [{"sketch": "F4", "region": "r{c1}"}], "extent": {"type": "all"}})");
  CHECK(withoutMissingInputs(whole, leftOut) == whole);
  CHECK(leftOut == 0);
  // A surface sweep's profiles and the curves beside them.
  const QJsonObject sweep =
      json(R"({"type": "sweep", "surface": true, "path": {"feature": "F9"},
               "profiles": [{"sketch": "F18446744073709551614", "region": "r{c1}"},
                            {"sketch": "F18446744073709551614", "region": "r{c2}"}],
               "curves": {"sketch": "F18446744073709551614", "curves": ["c3"]}})");
  CHECK(withoutMissingInputs(sweep, leftOut) ==
        json(R"({"type": "sweep", "surface": true, "path": {"feature": "F9"}, "profiles": []})"));
  CHECK(leftOut == 3);
  // One of two sketches of a profile of curves.
  const QJsonObject curves =
      json(R"({"profile_curves": [{"sketch": "F18446744073709551614", "curves": ["c1"]},
                                  {"sketch": "F5", "curves": ["c2"]}]})");
  CHECK(withoutMissingInputs(curves, leftOut) == json(R"({"profile_curves": [{"sketch": "F5", "curves": ["c2"]}]})"));
  CHECK(leftOut == 1);
  // All of them: no profile of curves is left.
  const QJsonObject alone =
      json(R"({"type": "sweep", "profile_curves": [{"sketch": "F18446744073709551614", "curves": ["c1"]}]})");
  CHECK(withoutMissingInputs(alone, leftOut) == json(R"({"type": "sweep"})"));
  CHECK(leftOut == 1);
  // A loft's sections: a region, curves alone and curves beside others.
  const QJsonObject loft =
      json(R"({"sections": [{"type": "profile", "sketch": "F18446744073709551614", "region": "r{c1}"},
                            {"type": "profile_curves",
                             "entries": [{"sketch": "F18446744073709551614", "curves": ["c1"]}]},
                            {"type": "profile_curves",
                             "entries": [{"sketch": "F18446744073709551614", "curves": ["c1"]},
                                         {"sketch": "F5", "curves": ["c2"]}]},
                            {"type": "feature_curve", "feature": "F18446744073709551614"},
                            {"type": "point", "point": "origin"}]})");
  CHECK(withoutMissingInputs(loft, leftOut) ==
        json(R"({"sections": [{"type": "profile_curves", "entries": [{"sketch": "F5", "curves": ["c2"]}]},
                              {"type": "point", "point": "origin"}]})"));
  CHECK(leftOut == 4);
  // The profile that bounds a pattern's copies (mitcad#7250); another stays.
  const QJsonObject bounded =
      json(R"({"type": "rectangular_pattern", "distance_type": "spacing",
               "boundary": {"type": "profile",
                            "profile": {"sketch": "F18446744073709551614", "region": "r{c1}"}}})");
  CHECK(withoutMissingInputs(bounded, leftOut) ==
        json(R"({"type": "rectangular_pattern", "distance_type": "spacing"})"));
  CHECK(leftOut == 1);
  const QJsonObject inside =
      json(R"({"boundary": {"type": "profile", "profile": {"sketch": "F4", "region": "r{c1}"}}})");
  CHECK(withoutMissingInputs(inside, leftOut) == inside);
  CHECK(leftOut == 0);
  // A sheet perforation's outline.
  const QJsonObject perforation =
      json(R"({"outline": {"profiles": [{"sketch": "F18446744073709551614", "region": "r{c1}"}], "edge": 2}})");
  CHECK(withoutMissingInputs(perforation, leftOut) == json(R"({"outline": {"profiles": [], "edge": 2}})"));
  CHECK(leftOut == 1);
  return failures;
}
MITCAD_UNIT_TEST(missingInputsTests);
