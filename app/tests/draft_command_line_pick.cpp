// SPDX-License-Identifier: MIT
// The 2D drafting command line's entity pick (mitcad#4742): a modify
// command's object picked in the drawing area goes to the core as
// {"input": "pick", "handle", "at"}, and a step asking for one entity is
// shown with its ask. The backend is a stand-in that records the inputs
// (the core's handling is tested in core/drafting/src/command).
#include "UnitTests.hpp"
#include "drawings/DraftCommandLine.hpp"

#include <QJsonArray>
#include <QJsonObject>

#include <cstdio>

int draftCommandLinePickTests() {
  using namespace mitcad;
  int failures = 0;
  const auto check = [&failures](bool condition, const char* message) {
    if (!condition) {
      std::fprintf(stderr, "draft_command_line_pick: %s\n", message);
      ++failures;
    }
  };

  QList<QJsonObject> sent;
  const QJsonObject prompt{{QStringLiteral("ask"), QStringLiteral("entity")},
                           {QStringLiteral("prompt"), QStringLiteral("Object to trim")}};
  const QJsonObject answer{{QStringLiteral("command"), QStringLiteral("trim")}, {QStringLiteral("prompt"), prompt}};
  DraftCommandLine line;
  line.setBackend([&](const QJsonObject& input) {
    sent.append(input);
    return answer;
  });

  line.givePick(QStringLiteral("2A"), QPointF(15.0, 2.5));
  check(sent.size() == 1, "a pick sends one input");
  const QJsonObject pick = sent.value(0);
  check(pick.value(QStringLiteral("input")).toString() == QStringLiteral("pick"), "its input is pick");
  check(pick.value(QStringLiteral("handle")).toString() == QStringLiteral("2A"), "it names the entity");
  const QJsonArray at = pick.value(QStringLiteral("at")).toArray();
  check(at.size() == 2 && at[0].toDouble() == 15.0 && at[1].toDouble() == 2.5, "it says where the entity was picked");
  check(line.runningCommand() == QStringLiteral("trim") && line.ask() == QStringLiteral("entity") &&
            line.promptText() == QStringLiteral("Object to trim"),
        "the next step asks for one entity");
  return failures;
}
MITCAD_UNIT_TEST(draftCommandLinePickTests);
