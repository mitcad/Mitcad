// SPDX-License-Identifier: MIT
// test_app's run in parts (mitcad#5182): the `--part K/N` and `--test`
// options, each entry point's part by its name (the same on every
// platform), every registered entry point in exactly one part and the parts
// of the registered ones near the same size, and the process's CPU time.
#include <cstddef>
#include <cstdio>
#include <initializer_list>
#include <vector>

#include <QString>
#include <QStringList>

#include "UnitTestRun.hpp"
#include "UnitTests.hpp"

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "unit_test_parts.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

using mitcad::tests::processCpuMilliseconds;
using mitcad::tests::unitTestOnly;
using mitcad::tests::unitTestPartIndex;
using mitcad::tests::unitTestPartOf;

QStringList args(std::initializer_list<const char*> words) {
  QStringList list{QStringLiteral("test_app")};
  for (const char* word : words) {
    list.append(QString::fromUtf8(word));
  }
  return list;
}

void optionTests() {
  QString error;
  // Without the option: the whole run, one part.
  const auto whole = unitTestPartOf(args({}), &error);
  CHECK(whole.has_value() && whole->index == 1 && whole->count == 1);
  const auto third = unitTestPartOf(args({"--part", "3/8"}), &error);
  CHECK(third.has_value() && third->index == 3 && third->count == 8);
  const auto last = unitTestPartOf(args({"--part", "8/8"}), &error);
  CHECK(last.has_value() && last->index == 8 && last->count == 8);
  // Malformed or out of range: refused with the reason.
  for (const char* wrong : {"0/8", "9/8", "x/8", "3", "3/0", "-1/8", "1/2/3", ""}) {
    error.clear();
    CHECK(!unitTestPartOf(args({"--part", wrong}), &error).has_value());
    CHECK(error.contains(QStringLiteral("--part")));
  }
  error.clear();
  CHECK(!unitTestPartOf(args({"--part"}), &error).has_value());
  CHECK(!error.isEmpty());
  // One entry point by its name.
  CHECK(unitTestOnly(args({})).isEmpty());
  CHECK(unitTestOnly(args({"--test", "debugLogTests"})) == QStringLiteral("debugLogTests"));
  CHECK(unitTestOnly(args({"--part", "2/8", "--test", "x"})) == QStringLiteral("x"));
}

void partTests() {
  // FNV-1a of "a" is 0xe40c292c: part 0x2c % 8 + 1 = 5 of 8, on every
  // platform.
  CHECK(unitTestPartIndex("a", 8) == 5);
  CHECK(unitTestPartIndex("a", 1) == 1);
  CHECK(unitTestPartIndex("a", 0) == 1);
  CHECK(unitTestPartIndex(nullptr, 8) == 1);
  // Of a name of several bytes 0x82bce85b: part 0x5b % 8 + 1 = 4.
  CHECK(unitTestPartIndex("debugLogTests", 8) == 4);
  // Every registered entry point is in exactly one part, inside the range;
  // with hundreds of them no part is empty and none holds more than twice
  // its share.
  const std::vector<mitcad::tests::UnitTest>& registered = mitcad::tests::registeredUnitTests();
  constexpr int kParts = 8;
  std::vector<int> sizes(kParts + 1, 0);
  for (const mitcad::tests::UnitTest& test : registered) {
    const int part = unitTestPartIndex(test.name, kParts);
    CHECK(part >= 1 && part <= kParts);
    if (part >= 1 && part <= kParts) {
      ++sizes[static_cast<std::size_t>(part)];
    }
  }
  if (registered.size() >= 100) {
    const double share = static_cast<double>(registered.size()) / kParts;
    for (int part = 1; part <= kParts; ++part) {
      const int size = sizes[static_cast<std::size_t>(part)];
      CHECK(size > 0);
      CHECK(static_cast<double>(size) <= 2.0 * share);
    }
  }
}

void cpuTimeTests() {
  const double before = processCpuMilliseconds();
  volatile double sum = 0.0;
  for (int i = 0; i < 2000000; ++i) {
    sum = sum + static_cast<double>(i) * 0.5;
  }
  const double after = processCpuMilliseconds();
  CHECK(before >= 0.0);
  CHECK(after >= before);
}

int unitTestPartTests() {
  failures = 0;
  optionTests();
  partTests();
  cpuTimeTests();
  return failures;
}

} // namespace

MITCAD_UNIT_TEST(unitTestPartTests);
