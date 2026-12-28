// SPDX-License-Identifier: MIT
// What the view no longer shows, freed in slices (view/LateRelease.hpp,
// mitcad#6402), counted: a dense sketch's 56 338 entities taken off the view
// free none as they are given, a slice of no time frees one step of them,
// and all are freed in the end; a few are freed at once. A change that comes
// before that, as each step of a drag, frees what the one before left: never
// more than one change's lists wait.
#include "UnitTests.hpp"
#include "view/LateRelease.hpp"

#include <cstddef>
#include <cstdio>
#include <memory>
#include <utility>
#include <vector>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "late_release.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

using Late = mitcad::LateRelease<std::shared_ptr<int>>;

// `count` of one object's handles: how many are left is its use count.
std::vector<std::shared_ptr<int>> handles(const std::shared_ptr<int>& object, std::size_t count) {
  return std::vector<std::shared_ptr<int>>(count, object);
}

void manyFreedInSlices() {
  constexpr std::size_t kEntities = 56338;
  const auto object = std::make_shared<int>(0);
  Late late;
  late.take(handles(object, kEntities));
  CHECK(late.size() == kEntities);
  CHECK(object.use_count() == static_cast<long>(kEntities) + 1);
  // The time is up after the first step.
  CHECK(late.release(0));
  CHECK(late.size() == kEntities - Late::kStep);
  CHECK(object.use_count() == static_cast<long>(kEntities - Late::kStep) + 1);
  // A few given meanwhile leave the others waiting.
  late.take(handles(object, Late::kFewest - 1));
  CHECK(late.size() == kEntities - Late::kStep);
  std::size_t slices = 0;
  while (late.release(0)) {
    ++slices;
  }
  CHECK(slices <= kEntities / Late::kStep);
  CHECK(late.size() == 0);
  CHECK(object.use_count() == 1);
  CHECK(!late.release(0));
}

void onlyOneChangeWaits() {
  constexpr std::size_t kShown = 14084;
  const auto object = std::make_shared<int>(0);
  Late late;
  // A drag's steps, faster than any slice: each gives its two lists.
  for (int step = 0; step < 100; ++step) {
    late.take(handles(object, kShown), handles(object, kShown + 1));
    CHECK(late.size() == 2 * kShown + 1);
    CHECK(object.use_count() == static_cast<long>(2 * kShown + 1) + 1);
  }
  // Two lists count together.
  late.take(handles(object, Late::kFewest / 2), handles(object, Late::kFewest / 2));
  CHECK(late.size() == Late::kFewest);
  CHECK(object.use_count() == static_cast<long>(Late::kFewest) + 1);
}

void fewFreedAtOnce() {
  const auto object = std::make_shared<int>(0);
  Late late;
  std::vector<std::shared_ptr<int>> few = handles(object, Late::kFewest - 1);
  late.take(std::move(few));
  CHECK(late.size() == 0);
  CHECK(object.use_count() == 1);
}

} // namespace

int lateReleaseTests() {
  failures = 0;
  manyFreedInSlices();
  onlyOneChangeWaits();
  fewFreedAtOnce();
  return failures;
}

MITCAD_UNIT_TEST(lateReleaseTests);
