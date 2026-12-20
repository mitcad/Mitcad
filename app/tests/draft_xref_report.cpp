// SPDX-License-Identifier: MIT
// External references loaded when a DXF file opens (mitcad#5192): the
// status line's warning counts the references not found and those in a
// loop, in words, and says nothing when every one was loaded; the log line
// gives the three counts. The model's side is tested in
// core/model-tests/api/src/drafting_xref_4755_tests.rs.
#include "UnitTests.hpp"
#include "drawings/DraftXrefReport.hpp"

#include <QJsonObject>

#include <cstdio>

namespace {

QJsonObject answerWith(int loaded, int missing, int loops) {
  return QJsonObject{{QStringLiteral("xrefs"), QJsonObject{{QStringLiteral("loaded"), loaded},
                                                           {QStringLiteral("missing"), missing},
                                                           {QStringLiteral("loops"), loops},
                                                           {QStringLiteral("overlays"), 0}}}};
}

} // namespace

int draftXrefReportTests() {
  using namespace mitcad::drawings;
  int failures = 0;
  const auto check = [&failures](bool condition, const char* message) {
    if (!condition) {
      std::fprintf(stderr, "draft_xref_report: %s\n", message);
      ++failures;
    }
  };

  // Every reference loaded, or a file without references: nothing said.
  check(draftXrefOpenMessage(answerWith(2, 0, 0)).isEmpty(), "every reference loaded: nothing is said");
  check(draftXrefOpenMessage(QJsonObject()).isEmpty(), "an answer without references: nothing is said");

  // One of two not found: its count, in words.
  const QString one = draftXrefOpenMessage(answerWith(1, 1, 0));
  check(one.startsWith(QStringLiteral("1 external reference")) && one.contains(QStringLiteral("not found")),
        "the reference not found is counted");
  check(!one.contains(QStringLiteral("loop")) && !one.contains(QStringLiteral("refers back")),
        "no loop is said when there is none");

  // Three not found and one in a loop: both counted.
  const QString both = draftXrefOpenMessage(answerWith(0, 3, 1));
  check(both.startsWith(QStringLiteral("3 external reference")), "three not found");
  check(both.contains(QStringLiteral("1 external reference")) && both.contains(QStringLiteral("refers back")),
        "the one in a loop is said apart");
  check(!both.contains(QLatin1Char('|')) && !both.contains(QStringLiteral(".dxf")),
        "the message names no reference and no file");

  // The log line, for the UI tests.
  check(draftXrefOpenLog(QStringLiteral("host.dxf"), answerWith(1, 1, 0)) ==
            QStringLiteral("Opened host.dxf: 1 external references loaded, 1 not found, 0 in a loop"),
        "the log line gives the counts");
  return failures;
}
MITCAD_UNIT_TEST(draftXrefReportTests);
