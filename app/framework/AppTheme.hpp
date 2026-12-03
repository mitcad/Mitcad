// SPDX-License-Identifier: MIT
#pragma once

#include <QString>

class QWidget;

namespace mitcad {

// MitCad's own theme (mitcad#1330, GitHub mitcad/Mitcad#151): Preferences ›
// Display › Theme, the colours of MitCad's panels, cards, Browser,
// timeline, Start page and dialogs whatever the desktop's colour scheme.
// System follows the platform's scheme as before; Light and Dark ask the
// platform for that scheme (QStyleHints::setColorScheme), and where the
// platform does not change its palette for it (Qt's generic platform theme
// on Linux, a style that keeps its own palette), MitCad sets a palette of
// the theme's neutral roles itself (themePalette, framework/Theme). The 3D
// view's background is a setting of its own (Follow System follows this
// palette).
enum class ThemeChoice { System, Light, Dark };

// The setting appearance/theme: "system", "light" or "dark"; absent (or
// anything else): System.
ThemeChoice themePreference();
void setThemePreference(ThemeChoice choice);
// "system", "light" or "dark", as the setting names them, and back
// (System for any other text).
QString themeChoiceName(ThemeChoice choice);
ThemeChoice themeChoiceFromName(const QString& name);

// At start, after the QApplication exists and Windows 10's path is set up
// (platform/WindowsTheme.hpp, whose reaction to a scheme change comes
// first), before the first window: the stored choice. System asks nothing
// of the platform and logs "Theme: system (light)" (or dark) at once.
// Light and Dark are asked of the platform as applyThemePreference does;
// where its palette is not as wanted at once (it answers with an event once
// the loop runs, or keeps its own), MitCad's own palette is set before the
// first window, so the first frame has the chosen theme (mitcad#2922,
// GitHub mitcad/Mitcad#944), logged "Theme: dark at start, MitCad's own
// palette until the platform's follows". Once the platform's scheme is the
// one wanted and its palette follows, the platform's palette is taken
// again ("Theme: dark (preference)"); after the same 250 ms otherwise MitCad's
// own stays ("Theme: dark (preference; MitCad's own palette, …)").
void startThemePreference();

// Applies a choice at once, without a restart (Preferences, when it
// changes): MitCad's own palette, if it set one, goes first; the choice is
// asked of the platform (System: its own scheme again,
// QStyleHints::unsetColorScheme); a palette that is not light or dark as
// wanted a moment later (250 ms, or as soon as the platform's scheme
// changes and its palette follows) is replaced by MitCad's own. Logs
// "Theme: dark (preference)", "Theme: dark (preference; MitCad's own
// palette, window #… over the platform's light one)" or
// "Theme: system (light)" once it is settled.
void applyThemePreference(ThemeChoice choice);

// For tests (MITCAD_TEST_COLOR_SCHEME once the window shows, mitcad#2404;
// not the test driver's color-scheme step, which stands for the desktop's
// switch and asks the platform only): the scheme asked of the platform as
// Light or Dark above, not stored. On Linux, where the platform may keep its palette
// (Qt's GTK theme under Xvfb, its generic theme), MitCad's own palette
// after the same wait; on Windows and macOS the platform's only. Logs
// which scheme is in effect once it is settled: "Colour scheme in effect:
// dark (the platform's palette)", "Colour scheme in effect: dark (MitCad's
// own palette, window #… over the platform's light one)" or, where no own
// palette is set, "Colour scheme in effect: light (the platform did not
// switch to dark)".
void applyTestColorScheme(bool dark);

// For the session log and the theme test (mitcad#2922): call before the
// window first shows. At the first paint of `window` or a widget in it
// (also as a page of a document frame, DocumentFrame) while the top-level
// window is exposed, logs the
// scheme of the window's palette then, which the first frame is drawn
// with: "Theme at the first frame: dark (window #1f2024, the Start page
// shown)" or "…, the document shown)". Where the shown top-level stays
// unexposed for two seconds (Windows' session 0, which Qt never exposes
// and nothing paints; mitcad#3145), the same line then.
void logThemeAtFirstFrame(QWidget* window);

} // namespace mitcad
