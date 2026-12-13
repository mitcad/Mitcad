// SPDX-License-Identifier: MIT
// Measure's Thread row (mitcad#4533, commands/ThreadOfFace.hpp): the
// threads query's entry on the picked face, a Hole's tapped wall as it is
// and a mount's tapped wall split in two by a tube's cavity (its pieces
// `#0` and `#1`); not another body's, another hole's (`hole1`, `hole10`)
// or a face whose name only begins like it.
#include "UnitTests.hpp"
#include "commands/ThreadOfFace.hpp"

#include <cstdio>

#include <QJsonArray>
#include <QJsonObject>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "thread_of_face.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

} // namespace

int threadOfFaceTests() {
  using mitcad::isFaceOrPiece;
  using mitcad::threadOfFace;
  CHECK(isFaceOrPiece(QStringLiteral("F12:hole0.wall"), QStringLiteral("F12:hole0.wall")));
  CHECK(isFaceOrPiece(QStringLiteral("F12:hole0.wall#1"), QStringLiteral("F12:hole0.wall")));
  CHECK(isFaceOrPiece(QStringLiteral("F12:hole0.wall#1#0"), QStringLiteral("F12:hole0.wall")));
  CHECK(!isFaceOrPiece(QStringLiteral("F12:hole0.wall#"), QStringLiteral("F12:hole0.wall")));
  CHECK(!isFaceOrPiece(QStringLiteral("F12:hole0.wall1"), QStringLiteral("F12:hole0.wall")));
  CHECK(!isFaceOrPiece(QStringLiteral("F12:hole1.wall"), QStringLiteral("F12:hole0.wall")));
  CHECK(!isFaceOrPiece(QStringLiteral("F12:hole0.wall"), QString()));

  const QJsonArray threads{
      QJsonObject{{QStringLiteral("body"), QStringLiteral("F3.b0")},
                  {QStringLiteral("face"), QStringLiteral("F5:hole0.wall")},
                  {QStringLiteral("designation"), QStringLiteral("M6")}},
      QJsonObject{{QStringLiteral("body"), QStringLiteral("F1.b0")},
                  {QStringLiteral("face"), QStringLiteral("F12:hole1.wall")},
                  {QStringLiteral("designation"), QStringLiteral("M10")}},
  };
  // A Hole command's tapped hole, its wall as it is.
  CHECK(threadOfFace(threads, QStringLiteral("F3.b0"), QStringLiteral("F5:hole0.wall"))
            .value(QStringLiteral("designation")) == QStringLiteral("M6"));
  // A mount's tapped hole in a profile, its wall in two pieces.
  CHECK(threadOfFace(threads, QStringLiteral("F1.b0"), QStringLiteral("F12:hole1.wall#0"))
            .value(QStringLiteral("designation")) == QStringLiteral("M10"));
  CHECK(threadOfFace(threads, QStringLiteral("F1.b0"), QStringLiteral("F12:hole1.wall#1"))
            .value(QStringLiteral("designation")) == QStringLiteral("M10"));
  // Not another body's face of that name, nor another hole's.
  CHECK(threadOfFace(threads, QStringLiteral("F1.b0"), QStringLiteral("F5:hole0.wall")).isEmpty());
  CHECK(threadOfFace(threads, QStringLiteral("F1.b0"), QStringLiteral("F12:hole10.wall")).isEmpty());
  return failures;
}
MITCAD_UNIT_TEST(threadOfFaceTests);
