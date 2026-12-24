// SPDX-License-Identifier: MIT
// An owner's parts of an object (mitcad#5877, view/PickOwnParts.hpp): the
// same parts in the same order as going through all of them, and hundreds of
// owners asked for in one pick look at each part a few times, not once for
// each owner. The work is counted here, not timed.
#include "UnitTests.hpp"
#include "view/PickOwnParts.hpp"

#include <array>
#include <cstddef>
#include <cstdio>
#include <vector>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "pick_own_parts.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

} // namespace

int pickOwnPartsTests() {
  failures = 0;
  // An object of 1200 parts, three for each of 400 owners, spread over it;
  // every seventh is nobody's (not picked now).
  constexpr int kParts = 1200;
  std::array<int, 400> owners{};
  const int object = 0;
  int calls = 0;
  const auto ownerOf = [&](int part) -> const int* {
    ++calls;
    return part % 7 == 0 ? nullptr : &owners[static_cast<std::size_t>(part) % owners.size()];
  };
  mitcad::PickOwnParts<int, int> parts;
  bool same = true;
  for (std::size_t o = 0; o < owners.size(); ++o) {
    std::vector<int> all;
    for (int part = static_cast<int>(o); part < kParts; part += static_cast<int>(owners.size())) {
      if (part % 7 != 0) {
        all.push_back(part);
      }
    }
    std::vector<int> found;
    parts.each(&object, &owners[o], kParts, ownerOf, [&found](int part) {
      found.push_back(part);
      return true;
    });
    same = same && found == all;
  }
  CHECK(same);
  // The first two askings went through the parts and the third sorted them.
  CHECK(calls == 3 * kParts);
  CHECK(parts.looked() == static_cast<std::size_t>(3 * kParts));

  // It stops where it is told to, going through the parts and sorted.
  const auto first = [&](mitcad::PickOwnParts<int, int>& of) {
    std::vector<int> found;
    of.each(&object, &owners[1], kParts, ownerOf, [&found](int part) {
      found.push_back(part);
      return false;
    });
    return found;
  };
  CHECK(first(parts) == std::vector<int>{1});
  parts.clear();
  CHECK(parts.looked() == 0);
  CHECK(first(parts) == std::vector<int>{1});
  CHECK(parts.looked() == 2);

  // Another object has its own askings; an owner without parts and no owner
  // at all have none, though there are parts that are nobody's.
  const int other = 0;
  const int stranger = 0;
  int visited = 0;
  const auto count = [&visited](int) {
    ++visited;
    return true;
  };
  for (int i = 0; i < 4; ++i) {
    parts.each(&other, &stranger, kParts, ownerOf, count);
    parts.each(&other, nullptr, kParts, ownerOf, count);
  }
  CHECK(visited == 0);
  CHECK(parts.looked() == static_cast<std::size_t>(2 + 3 * kParts));
  return failures;
}
MITCAD_UNIT_TEST(pickOwnPartsTests);
