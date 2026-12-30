// SPDX-License-Identifier: MIT
#pragma once

// The preferences MitCad reads only when it starts (mitcad#3008, GitHub
// mitcad/Mitcad#998): General › Language, Display › Interface size, Text
// size, Icon size, Command panel icon size (mitcad#7665), Font and Layout.
// A change is saved for the next start;
// Preferences then asks once whether to restart now (Restart Now, Later),
// and the Settings window, which has no OK, shows a Restart Now button
// while such a change waits.
//
// What this run started with is remembered once, at the start (main.cpp,
// rememberStartupPreferences(savedStartupPreferences())), before
// Preferences can change the settings;
// a commit asks to restart only when a preference it changed is now other
// than this run's, so that a change put back to this run's value, or a
// change of another setting alone, asks nothing.

#include <vector>

#include <QString>

#include "framework/ChromeStyle.hpp"
#include "framework/InterfaceSize.hpp"
#include "framework/Language.hpp"
#include "framework/UiSizes.hpp"

namespace mitcad {

// In Preferences' order: the General page's Language, then the Display
// page's rows.
enum class StartupPreference { Language, InterfaceSize, TextSize, IconSize, PanelIconSize, Font, Layout };

struct StartupPreferences {
  // The Language preference's code; empty: Automatic.
  QString language;
  int interfaceSize = kDefaultInterfaceSize;
  int textSize = kDefaultUiSize;
  int iconSize = kDefaultUiSize;
  int panelIconSize = kPanelIconSizeUnset;
  // Empty: the system's font.
  QString fontFamily;
  // The Layout preference, "docked" or "floating" (chromeStyleName; the
  // platform's default when none is chosen); empty where the layout is not
  // chosen in Preferences (the native macOS frontend), then never compared.
  // The preference, not this run's window: --chrome overrides it for one
  // run only, and is no change waiting for a restart.
  QString layout;
};

// The preferences in which `a` and `b` differ, in Preferences' order. The
// layout only where both have one.
std::vector<StartupPreference> differingStartupPreferences(const StartupPreferences& a, const StartupPreferences& b);

// Whether a commit that turned the saved `before` into the saved `after`
// asks to restart: a preference it changed is now other than this run's
// (`inEffect`). None changed, or each changed one back at this run's value:
// false.
bool startupRestartWanted(const StartupPreferences& inEffect, const StartupPreferences& before,
                          const StartupPreferences& after);

// "language", "interface size", "text size", "icon size", "command panel
// icon size", "font", "layout": the log's words.
QString startupPreferenceId(StartupPreference preference);
// "interface size, text size, layout"; "none" for none.
QString startupPreferenceIds(const std::vector<StartupPreference>& preferences);

// This run's: remembered once at the start (main.cpp); a later call
// replaces it (tests). Until then the defaults.
void rememberStartupPreferences(const StartupPreferences& atStart);
StartupPreferences startupPreferencesInEffect();

// The preferences saved now. Inline: it reads through the modules that
// keep them, which the unit test of the comparisons does not link.
inline StartupPreferences savedStartupPreferences() {
  StartupPreferences saved;
  saved.language = languagePreference();
  saved.interfaceSize = savedInterfaceSize();
  saved.textSize = savedTextSize();
  saved.iconSize = savedIconSize();
  saved.panelIconSize = savedPanelIconSize();
  saved.fontFamily = savedFontFamily();
  if (layoutChoosable()) {
    saved.layout = chromeStyleName(layoutPreference().value_or(defaultChromeStyle()));
  }
  return saved;
}

} // namespace mitcad
