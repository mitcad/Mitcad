// SPDX-License-Identifier: MIT
// A value field typed into while the model computes (mitcad#6850,
// framework/ValueFieldText.hpp): the two orders of events that left
// "25 mm8 mm" and "13 mm mm" in Extrude's Distance on a loaded machine. On
// Qt's offscreen platform.
#include "UnitTests.hpp"
#include "framework/ValueFieldText.hpp"

#include <cstdio>
#include <functional>
#include <vector>

#include <QLineEdit>
#include <QString>

int valueFieldTextTests() {
  using namespace mitcad;
  int failures = 0;
  const auto check = [&failures](bool ok, const char* expression, int line) {
    if (!ok) {
      std::fprintf(stderr, "value_field_text.cpp:%d: check failed: %s\n", line, expression);
      ++failures;
    }
  };
#define CHECK(expr) check((expr), #expr, __LINE__)

  const QString distance = QStringLiteral("distance");

  // The field given the keyboard with "25" selected; the kept "25 mm" comes
  // to it later. What is typed then replaces it.
  {
    QLineEdit edit(QStringLiteral("25"));
    edit.selectAll();
    showFieldText(edit, QStringLiteral("25 mm"));
    CHECK(edit.text() == QStringLiteral("25 mm"));
    CHECK(edit.selectedText() == QStringLiteral("25 mm"));
    edit.insert(QStringLiteral("8 mm"));
    CHECK(edit.text() == QStringLiteral("8 mm"));
  }
  // A part of the text selected, or none, is not made a whole selection;
  // a field without the keyboard shows its text from the start.
  {
    QLineEdit edit(QStringLiteral("25 mm"));
    edit.setSelection(0, 2);
    showFieldText(edit, QStringLiteral("30 mm"));
    CHECK(!edit.hasSelectedText());
    CHECK(edit.cursorPosition() == 0);
    showFieldText(edit, QStringLiteral("shaft_bore_clearance"));
    CHECK(!edit.hasSelectedText());
    CHECK(edit.cursorPosition() == 0);
  }
  // The same text again leaves the caret and the selection alone.
  {
    QLineEdit edit(QStringLiteral("25 mm"));
    edit.setSelection(0, 2);
    showFieldText(edit, QStringLiteral("25 mm"));
    CHECK(edit.selectedText() == QStringLiteral("25"));
  }

  // Commits that wait for the model, run in their order at its idle point.
  ValueCommits commits;
  std::vector<std::function<void()>> waiting;
  QString text;
  const auto type = [&](const QString& now) {
    commits.typed(distance);
    text = now;
  };
  const auto commitLater = [&] {
    waiting.push_back(commits.ofTyped(distance, [&text] { text += QStringLiteral(" mm"); }));
  };
  const auto idle = [&waiting] {
    for (const std::function<void()>& call : waiting) {
      call();
    }
    waiting.clear();
  };

  // Nothing typed since: the bare number gets its unit, also when another
  // input is typed into meanwhile.
  type(QStringLiteral("15"));
  commitLater();
  commits.typed(QStringLiteral("taper"));
  CHECK(text == QStringLiteral("15"));
  idle();
  CHECK(text == QStringLiteral("15 mm"));

  // Typed on after Enter, the job ended but its waiting calls not run yet:
  // the half-typed "13" stays as typed.
  type(QStringLiteral("14"));
  commitLater();
  type(QStringLiteral("1"));
  type(QStringLiteral("13"));
  idle();
  CHECK(text == QStringLiteral("13"));

  // The later text's own commit still gives the unit, once.
  commitLater();
  type(QStringLiteral("16"));
  commitLater();
  idle();
  CHECK(text == QStringLiteral("16 mm"));

#undef CHECK
  return failures;
}

MITCAD_UNIT_TEST(valueFieldTextTests);
