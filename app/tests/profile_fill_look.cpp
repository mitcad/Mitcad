// SPDX-License-Identifier: MIT
// Preferences › Sketch › Profile fill (mitcad#4496, GitHub
// mitcad/Mitcad#1507): by default the ProfileFill role's colour at 40 %
// (the 0.6 transparency of before), a region outside the active component
// at 0.85 and the hover over a region at the hover's 0.5 or fainter; kept
// in the settings (sketch/profileFillColor, no key while it follows the
// role; sketch/profileFillOpacity) and read back, unknown values the
// defaults and an opacity out of range clamped to 0..60 %; the pale and
// the hover fills never more opaque than the chosen fill.
#include "UnitTests.hpp"
#include "view/ProfileFillLook.hpp"

#include <cmath>
#include <cstdio>

#include <QSettings>
#include <QTemporaryDir>

#include "framework/Theme.hpp"

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "profile_fill_look.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

// Within a float's precision: the hover's transparency is a float.
bool near(double a, double b) { return std::abs(a - b) < 1e-6; }

} // namespace

int profileFillLookTests() {
  using mitcad::ProfileFillLook;
  QTemporaryDir directory;
  CHECK(directory.isValid());
  QSettings settings(directory.filePath(QStringLiteral("settings.ini")), QSettings::IniFormat);

  // The defaults look as before: the role's colour, 0.6 see-through, a
  // region outside the active component 0.85, the hover over a region no
  // more opaque than the fill.
  const ProfileFillLook defaults;
  CHECK(!defaults.color.has_value());
  CHECK(defaults.opacity == 40);
  CHECK(defaults.fill() == mitcad::viewColor(mitcad::ColorRole::ProfileFill, false));
  CHECK(defaults.fill() == mitcad::defaultProfileFillColor());
  CHECK(near(defaults.transparency(), 0.6));
  CHECK(near(defaults.paleTransparency(0.85), 0.85));
  CHECK(near(defaults.hoverTransparency(0.5f), 0.6));
  CHECK(defaults.describe() == QStringLiteral("color %1 (role), opacity 40 %").arg(defaults.fill().name()));
  CHECK(ProfileFillLook::load(settings) == defaults);

  // The reporter's look: a dark colour at 10 %: the fill faint, the pale
  // one fainter, the hover's fill no stronger than the fill.
  ProfileFillLook faint;
  faint.color = QColor(0x20, 0x20, 0x20, 0x40);
  faint.opacity = 10;
  CHECK(faint != defaults);
  faint.save(settings);
  settings.sync();
  CHECK(settings.value(QStringLiteral("sketch/profileFillColor")).toString() == QStringLiteral("#202020"));
  CHECK(settings.value(QStringLiteral("sketch/profileFillOpacity")).toInt() == 10);
  const ProfileFillLook read = ProfileFillLook::load(settings);
  CHECK(read == faint);
  CHECK(read.fill() == QColor(QStringLiteral("#202020")));
  CHECK(read.fill().alpha() == 255);
  CHECK(near(read.transparency(), 0.9));
  CHECK(read.paleTransparency(0.85) > read.transparency());
  CHECK(near(read.paleTransparency(0.85), 1.0 - 0.1 * 0.15 / 0.4));
  CHECK(near(read.hoverTransparency(0.5f), 0.9));
  CHECK(read.describe() == QStringLiteral("color #202020, opacity 10 %"));

  // 0 %: the outlines only, also outside the active component and under
  // the pointer.
  ProfileFillLook outlines = read;
  outlines.opacity = 0;
  CHECK(near(outlines.transparency(), 1.0));
  CHECK(near(outlines.paleTransparency(0.85), 1.0));
  CHECK(near(outlines.hoverTransparency(0.5f), 1.0));

  // 60 %, the most: the hover's own 0.5 is fainter than the fill, the pale
  // region still paler than the fill.
  ProfileFillLook strong;
  strong.opacity = 60;
  CHECK(near(strong.transparency(), 0.4));
  CHECK(near(strong.hoverTransparency(0.5f), 0.5));
  CHECK(strong.paleTransparency(0.85) > strong.transparency());

  // Out of range and unknown values: clamped, or the defaults; a colour
  // that is not one is none of its own.
  settings.setValue(QStringLiteral("sketch/profileFillOpacity"), 95);
  CHECK(ProfileFillLook::load(settings).opacity == 60);
  settings.setValue(QStringLiteral("sketch/profileFillOpacity"), -5);
  CHECK(ProfileFillLook::load(settings).opacity == 0);
  settings.setValue(QStringLiteral("sketch/profileFillOpacity"), QStringLiteral("faint"));
  CHECK(ProfileFillLook::load(settings).opacity == 40);
  settings.setValue(QStringLiteral("sketch/profileFillColor"), QStringLiteral("not a color"));
  CHECK(!ProfileFillLook::load(settings).color.has_value());

  // Restore Defaults (the default look saved) removes the colour's key:
  // the fill follows the role again.
  faint.save(settings);
  CHECK(settings.contains(QStringLiteral("sketch/profileFillColor")));
  ProfileFillLook().save(settings);
  settings.sync();
  CHECK(!settings.contains(QStringLiteral("sketch/profileFillColor")));
  CHECK(settings.value(QStringLiteral("sketch/profileFillOpacity")).toInt() == 40);
  CHECK(ProfileFillLook::load(settings) == defaults);
  return failures;
}
MITCAD_UNIT_TEST(profileFillLookTests);
