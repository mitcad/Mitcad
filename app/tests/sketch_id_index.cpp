// SPDX-License-Identifier: MIT
// The index of a sketch's points and curves by id (sketch/IdIndex.hpp,
// mitcad#4966, GitHub mitcad/Mitcad#1285): SketchModel::point() and
// curve() went through the whole list for each lookup, and sketch mode
// looks up every entity, which for a drawing inserted from a DXF (tens of
// thousands of points and lines) took the square of their count on every
// paint. A generated list of 40 000 items: each found at its place, the
// first of an id used twice, nothing for an id the list lacks; items added
// at its end, a copy in other storage, a list filled again after a reset
// with other ids in the same storage, an id changed in place, and a short
// list without an index. And a guard against a lookup per item going
// through the list again.
#include "UnitTests.hpp"
#include "sketch/IdIndex.hpp"

#include <chrono>
#include <cstdio>
#include <vector>

#include <QString>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "sketch_id_index.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

using mitcad::sketch::findById;
using mitcad::sketch::IdIndex;

struct Item {
  QString id;
  int value = 0;
};

std::vector<Item> items(int count, const QString& prefix) {
  std::vector<Item> list;
  list.reserve(static_cast<std::size_t>(count));
  for (int i = 0; i < count; ++i) {
    list.push_back({prefix + QString::number(i), i});
  }
  return list;
}

void lookupTests() {
  std::vector<Item> list = items(40000, QStringLiteral("p"));
  IdIndex index;
  for (int i : {0, 1, 63, 64, 20000, 39999}) {
    const Item* found = findById(list, index, QStringLiteral("p%1").arg(i));
    CHECK(found != nullptr && found->value == i);
  }
  CHECK(findById(list, index, QStringLiteral("c5")) == nullptr);
  CHECK(findById(list, index, QString()) == nullptr);
  CHECK(findById(list, index, QStringLiteral("p40000")) == nullptr);

  // An item added at the end (a tool's preview adds its own).
  list.push_back({QStringLiteral("preview"), -1});
  const Item* added = findById(list, index, QStringLiteral("preview"));
  CHECK(added != nullptr && added->value == -1);
  CHECK(findById(list, index, QStringLiteral("p39999"))->value == 39999);

  // An id used twice: the first, as going through the list finds.
  list.push_back({QStringLiteral("p7"), -7});
  CHECK(findById(list, index, QStringLiteral("p7"))->value == 7);

  // A copy in other storage, with an index copied from the original.
  const std::vector<Item> copy = list;
  IdIndex copied = index;
  const Item* inCopy = findById(copy, copied, QStringLiteral("p123"));
  CHECK(inCopy != nullptr && inCopy->value == 123 && inCopy == &copy[123]);

  // Filled again in the same storage with other ids, as SketchModel::load
  // does: the index is reset with it.
  list.clear();
  for (int i = 0; i < 40002; ++i) {
    list.push_back({QStringLiteral("c%1").arg(i), i});
  }
  index = IdIndex();
  CHECK(findById(list, index, QStringLiteral("p5")) == nullptr);
  CHECK(findById(list, index, QStringLiteral("c40001"))->value == 40001);

  // An id changed in place: found by going through the list.
  list[10].id = QStringLiteral("renamed");
  list[11].id = QStringLiteral("c10");
  const Item* moved = findById(list, index, QStringLiteral("c10"));
  CHECK(moved != nullptr && moved->value == 11);

  // A short list, without an index.
  const std::vector<Item> few = items(5, QStringLiteral("p"));
  IdIndex none;
  CHECK(findById(few, none, QStringLiteral("p3"))->value == 3);
  CHECK(findById(few, none, QStringLiteral("p9")) == nullptr);
  CHECK(none.positions.isEmpty());
}

// One lookup per item of 40 000 and as many misses: going through the list
// each time was some 1.6 * 10^9 comparisons of ids; the limit leaves room
// for a debug build on a loaded machine.
void denseTests() {
  const std::vector<Item> list = items(40000, QStringLiteral("p"));
  IdIndex index;
  const auto start = std::chrono::steady_clock::now();
  int found = 0;
  for (const Item& item : list) {
    found += findById(list, index, item.id) == &item ? 1 : 0;
    found += findById(list, index, QStringLiteral("c") + item.id) == nullptr ? 0 : 1000000;
  }
  const auto took = std::chrono::steady_clock::now() - start;
  CHECK(found == 40000);
  CHECK(took < std::chrono::seconds(10));
}

} // namespace

int sketchIdIndexTests() {
  lookupTests();
  denseTests();
  return failures;
}

MITCAD_UNIT_TEST(sketchIdIndexTests);
