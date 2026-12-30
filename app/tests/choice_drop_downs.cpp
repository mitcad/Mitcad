// SPDX-License-Identifier: MIT
// The drop-down list that stands in for a choice's icon buttons (mitcad#7660,
// GitHub mitcad/Mitcad#2063; choiceListEntries and choiceListIndex): it offers
// what the icon row does, so that no option is lost or shown as chosen that
// is not. Options that follow other inputs (Joint's Animate) list the
// offered ones and show the first where the chosen one is left out; fixed
// ones (Piping's Joint) keep the chosen one listed though it is no longer
// offered and say why another cannot be chosen; with none chosen (Edit
// Frame's Corners while they differ) nothing is shown.
#include "UnitTests.hpp"
#include "framework/Command.hpp"

#include <cstdio>

#include <QString>
#include <QStringList>
#include <QVector>

namespace {

using namespace mitcad;

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "choice_drop_downs.cpp:%d: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

QString text(const char* value) { return QString::fromLatin1(value); }

QStringList names(const QVector<ChoiceListEntry>& entries) {
  QStringList all;
  for (const ChoiceListEntry& entry : entries) {
    all << entry.name;
  }
  return all;
}

InputDef letters() {
  return choiceInput(text("letter"), text("Letter"),
                     {{text("a"), text("A: the first letter")}, {text("b"), text("B")}, {text("c"), text("C")}},
                     QString())
      .withChoiceIcons({{text("a"), text("x")}, {text("b"), text("y")}, {text("c"), text("z")}})
      .withChoiceListNames({{text("a"), text("A")}});
}

} // namespace

int choiceDropDownTests() {
  failures = 0;
  CommandState state;

  InputDef following = letters();
  following.choicesFor = [](const CommandState&) {
    return QVector<QPair<QString, QString>>{{text("c"), text("C")}, {text("b"), text("B")}};
  };
  state.setChoice(text("letter"), text("a"));
  QVector<ChoiceListEntry> entries = choiceListEntries(following, state);
  CHECK(names(entries) == QStringList({text("B"), text("C")})); // the icon buttons' order
  CHECK(choiceListIndex(following, entries, state) == 0);
  state.setChoice(text("letter"), text("c"));
  CHECK(choiceListIndex(following, entries, state) == 1);

  InputDef fixed = letters();
  fixed.choiceOffered = [](const CommandState&, const QString& value) { return value == text("b"); };
  fixed.choiceRefused = [](const CommandState&, const QString& value) {
    return value == text("b") ? text("Not now.") : QString();
  };
  state.setChoice(text("letter"), text("a"));
  entries = choiceListEntries(fixed, state);
  CHECK(names(entries) == QStringList({text("A"), text("B")}));
  CHECK(entries.size() == 2 && entries.at(0).label == text("A: the first letter") && entries.at(0).refused.isEmpty() &&
        entries.at(1).refused == text("Not now."));
  CHECK(choiceListIndex(fixed, entries, state) == 0);
  state.setChoice(text("letter"), QString());
  CHECK(choiceListIndex(fixed, choiceListEntries(fixed, state), state) == -1);
  return failures;
}
MITCAD_UNIT_TEST(choiceDropDownTests);
