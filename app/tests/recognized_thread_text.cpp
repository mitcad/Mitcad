// SPDX-License-Identifier: MIT
// Recognize Threads' rows (mitcad#5978, browser/RecognizedThreadText.hpp):
// a thread's lengths in the design's length unit, to about a hundredth of
// a millimetre without trailing zeros and with a no-break space before the
// unit (mitcad#6211), in a design in millimetres and one in inches;
// the designation keeps its own form (M6x1) in both; a size to choose, no
// size and a left-hand thread.
#include "UnitTests.hpp"
#include "browser/RecognizedThreadText.hpp"

#include <cstdio>

#include <QJsonArray>
#include <QJsonObject>
#include <QString>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "recognized_thread_text.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(condition) check((condition), #condition, __LINE__)

void compare(const QString& got, const char* wanted, int line) {
  if (got != QString::fromUtf8(wanted)) {
    std::fprintf(stderr, "recognized_thread_text.cpp:%d: got '%s', wanted '%s'\n", line, got.toUtf8().constData(),
                 wanted);
    ++failures;
  }
}

#define COMPARE(got, wanted) compare((got), (wanted), __LINE__)

// An M6x1 hole's thread as the `recognize_threads` query gives it.
QJsonObject m6Hole() {
  return QJsonObject{{QStringLiteral("internal"), true},
                     {QStringLiteral("right_handed"), true},
                     {QStringLiteral("status"), QStringLiteral("matched")},
                     {QStringLiteral("designation"), QStringLiteral("M6x1")},
                     {QStringLiteral("length"), 9.0812},
                     {QStringLiteral("pitch"), 1.0},
                     {QStringLiteral("major_diameter"), 6.02},
                     {QStringLiteral("problems"), QJsonArray()}};
}

void lengths() {
  COMPARE(mitcad::recognizedLengthText(9.0812, QStringLiteral("mm"), 1.0), "9.08\u00A0mm");
  COMPARE(mitcad::recognizedLengthText(30.0, QStringLiteral("mm"), 1.0), "30\u00A0mm");
  COMPARE(mitcad::recognizedLengthText(1.25, QStringLiteral("mm"), 1.0), "1.25\u00A0mm");
  COMPARE(mitcad::recognizedLengthText(9.0812, QStringLiteral("in"), 25.4), "0.3575\u00A0in");
  COMPARE(mitcad::recognizedLengthText(25.4, QStringLiteral("in"), 25.4), "1\u00A0in");
  COMPARE(mitcad::recognizedLengthText(1.0, QStringLiteral("in"), 25.4), "0.0394\u00A0in");
  COMPARE(mitcad::recognizedLengthText(9.0812, QStringLiteral("cm"), 10.0), "0.908\u00A0cm");
}

void rows() {
  // Matched: the designation as it is, the length in the design's unit.
  COMPARE(mitcad::recognizedThreadText(m6Hole(), QStringLiteral("mm"), 1.0),
          "M6x1 internal thread, 9.08\u00A0mm long");
  COMPARE(mitcad::recognizedThreadText(m6Hole(), QStringLiteral("in"), 25.4),
          "M6x1 internal thread, 0.3575\u00A0in long");
  // A size to choose: its pitch and length.
  QJsonObject ambiguous = m6Hole();
  ambiguous.insert(QStringLiteral("status"), QStringLiteral("ambiguous"));
  ambiguous.insert(QStringLiteral("internal"), false);
  ambiguous.insert(QStringLiteral("pitch"), 1.27);
  ambiguous.insert(QStringLiteral("length"), 25.4);
  COMPARE(mitcad::recognizedThreadText(ambiguous, QStringLiteral("in"), 25.4),
          "External thread of pitch 0.05\u00A0in, 1\u00A0in long: choose its size");
  // No size: its diameter and pitch; left-hand.
  QJsonObject unmatched = m6Hole();
  unmatched.insert(QStringLiteral("status"), QStringLiteral("unmatched"));
  unmatched.insert(QStringLiteral("right_handed"), false);
  COMPARE(mitcad::recognizedThreadText(unmatched, QStringLiteral("mm"), 1.0),
          "Internal thread of Ø6.02\u00A0mm and pitch 1\u00A0mm: no size of the thread table fits, left-hand");
  const QString inches = mitcad::recognizedThreadText(unmatched, QStringLiteral("in"), 25.4);
  CHECK(inches.contains(QStringLiteral("Ø0.237\u00A0in")));
  CHECK(!inches.contains(QStringLiteral("mm")));
}

} // namespace

int recognizedThreadTextTests() {
  lengths();
  rows();
  return failures;
}
MITCAD_UNIT_TEST(recognizedThreadTextTests);
