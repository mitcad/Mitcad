// SPDX-License-Identifier: MIT
// The preferences read only at a start (mitcad#3008, GitHub
// mitcad/Mitcad#998, framework/StartupPreferences.hpp): which differ, in
// Preferences' order; when a commit asks to restart (a changed one now other
// than this run's), when not (nothing changed, a change put back to this
// run's value, a change of another one while an earlier one waits); the
// layout compared only where both have one; this run's remembered values.
#include "UnitTests.hpp"
#include "framework/StartupPreferences.hpp"

#include <cstdio>
#include <vector>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "startup_preferences.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

using mitcad::StartupPreference;
using mitcad::StartupPreferences;

StartupPreferences running() {
  StartupPreferences run;
  run.language = QString();
  run.interfaceSize = 100;
  run.textSize = 100;
  run.iconSize = 100;
  run.fontFamily = QString();
  run.layout = QStringLiteral("floating");
  return run;
}

void differingTests() {
  const StartupPreferences run = running();
  CHECK(mitcad::differingStartupPreferences(run, run).empty());
  CHECK(mitcad::startupPreferenceIds(mitcad::differingStartupPreferences(run, run)) == QStringLiteral("none"));

  // Every one, in Preferences' order.
  StartupPreferences all = run;
  all.layout = QStringLiteral("docked");
  all.fontFamily = QStringLiteral("DejaVu Sans");
  all.iconSize = 120;
  all.textSize = 90;
  all.interfaceSize = 150;
  all.language = QStringLiteral("fi");
  const std::vector<StartupPreference> differing = mitcad::differingStartupPreferences(run, all);
  const std::vector<StartupPreference> order = {StartupPreference::Language, StartupPreference::InterfaceSize,
                                                StartupPreference::TextSize,  StartupPreference::IconSize,
                                                StartupPreference::Font,      StartupPreference::Layout};
  CHECK(differing == order);
  CHECK(mitcad::startupPreferenceIds(differing) ==
        QStringLiteral("language, interface size, text size, icon size, font, layout"));

  // The layout only where both have one (the native macOS frontend has
  // none to choose).
  StartupPreferences noLayout = run;
  noLayout.layout = QString();
  CHECK(mitcad::differingStartupPreferences(run, noLayout).empty());
  CHECK(mitcad::differingStartupPreferences(noLayout, run).empty());
}

void restartTests() {
  const StartupPreferences run = running();

  // Nothing changed: no question.
  CHECK(!mitcad::startupRestartWanted(run, run, run));

  // Interface size alone, 100 -> 150 %: asked.
  StartupPreferences larger = run;
  larger.interfaceSize = 150;
  CHECK(mitcad::startupRestartWanted(run, run, larger));

  // Put back to this run's 100 % (after Later): no question.
  CHECK(!mitcad::startupRestartWanted(run, larger, run));

  // Another value while 150 % waits: 175 %, asked again.
  StartupPreferences largest = run;
  largest.interfaceSize = 175;
  CHECK(mitcad::startupRestartWanted(run, larger, largest));

  // Interface size, Text size and Layout in one commit: one question.
  StartupPreferences several = larger;
  several.textSize = 105;
  several.layout = QStringLiteral("docked");
  CHECK(mitcad::startupRestartWanted(run, run, several));
  CHECK(mitcad::differingStartupPreferences(run, several).size() == 3);

  // 150 % waits from an earlier Later; the Text size changed and put back
  // in the same session, or another setting alone: no question about the
  // waiting one.
  CHECK(!mitcad::startupRestartWanted(run, larger, larger));

  // 150 % waits; the Text size changed now: asked (both then wait).
  StartupPreferences larger105 = larger;
  larger105.textSize = 105;
  CHECK(mitcad::startupRestartWanted(run, larger, larger105));

  // 150 % waits; the layout put back to this run's (Floating) while the
  // size still waits: the change asks nothing.
  StartupPreferences largerDocked = larger;
  largerDocked.layout = QStringLiteral("docked");
  CHECK(!mitcad::startupRestartWanted(run, largerDocked, larger));

  // The language and the font: asked; Automatic again: not.
  StartupPreferences finnish = run;
  finnish.language = QStringLiteral("fi");
  CHECK(mitcad::startupRestartWanted(run, run, finnish));
  CHECK(!mitcad::startupRestartWanted(run, finnish, run));
  StartupPreferences font = run;
  font.fontFamily = QStringLiteral("DejaVu Sans");
  CHECK(mitcad::startupRestartWanted(run, run, font));

  // A run started at 150 % by the setting: 150 % chosen again is no change
  // for it, 100 % is.
  CHECK(!mitcad::startupRestartWanted(larger, run, larger));
  CHECK(mitcad::startupRestartWanted(larger, larger, run));
}

void rememberedTests() {
  const StartupPreferences kept = mitcad::startupPreferencesInEffect();
  StartupPreferences run = running();
  run.interfaceSize = 125;
  run.language = QStringLiteral("de");
  mitcad::rememberStartupPreferences(run);
  const StartupPreferences back = mitcad::startupPreferencesInEffect();
  CHECK(back.interfaceSize == 125);
  CHECK(back.language == QStringLiteral("de"));
  CHECK(mitcad::differingStartupPreferences(back, run).empty());
  mitcad::rememberStartupPreferences(kept);
}

} // namespace

int startupPreferencesTests() {
  differingTests();
  restartTests();
  rememberedTests();
  return failures;
}
MITCAD_UNIT_TEST(startupPreferencesTests);
