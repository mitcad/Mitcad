// SPDX-License-Identifier: MIT
#pragma once

// Preferences › Display › Text size, Icon size and Font (mitcad#1556,
// GitHub mitcad/Mitcad#207), on top of Interface size (InterfaceSize.hpp,
// Qt's scale factor for everything):
//   - Text size, 80 to 200 % in steps of 5 % (100 % by default), scales the
//     application font; the code's own fonts are derived from the widgets'
//     fonts, so they follow it.
//   - Icon size, likewise, scales the code's fixed icon sizes through
//     uiIconSize(); the icons are drawn from their SVG sources at that size.
//     The icons Qt's style sizes (menus, combo boxes, line edits' actions)
//     follow it through IconSizeStyle (IconSizeStyle.hpp, mitcad#1561).
//   - Command panel icon size (mitcad#7665), likewise, in the place of Icon
//     size for a command's panel alone (panelIconSize() and
//     framework/PanelIcons.hpp); none chosen (the default): Icon size there
//     too.
//   - Font: the system's (empty, the default) or an installed family,
//     the application font's family at Text size's point size.
// Kept in the application's settings (appearance/textSize,
// appearance/iconSize, appearance/commandPanelIconSize,
// appearance/fontFamily) and applied when MitCad
// starts (applyTextAndIconSize, after the application object exists and
// before the first window); a change takes effect at the next start.
//
// What this run applied is kept in inline variables, so that a widget
// anywhere (also in test_app, which links only some of the app's sources)
// reads it without linking UiSizes.cpp.

#include <algorithm>

#include <QSize>
#include <QString>
#include <QVariant>

class QSettings;

namespace mitcad {

inline constexpr int kUiSizeMinimum = 80;
inline constexpr int kUiSizeMaximum = 200;
inline constexpr int kUiSizeStep = 5;
inline constexpr int kDefaultUiSize = 100;
// Command panel icon size (mitcad#7665) while none is chosen: the panel's
// icons are at Icon size.
inline constexpr int kPanelIconSizeUnset = 0;

// The corner radii (mitcad#1990, docs/ui-conventions.md "Corners"): one for
// every card and bar (the top bar's pills, the toolbar panel's card and its
// workspace block, the side cards, the bottom bars, the Docked panels, the
// Start page's backdrop), never more than half its height, and one for the
// buttons, chips, tabs, fields and selected rows inside them.
inline constexpr int kCardRadius = 10;
inline constexpr int kControlRadius = 6;

// The gap between Finish Sketch and Cancel Sketch (mitcad#4622,
// docs/ui-conventions.md "Spacing"): in the sketch palettes' footer and
// between their two toolbar buttons (CommandDef::spacedApart), so that a
// click meant for one does not land on the other. Logical pixels, at
// least this at every Text size and Icon size (uiRoomSize).
inline constexpr int kKeptApartGap = 12;

namespace ui_sizes_detail {
// This run's Text size and Icon size in percent (applyTextAndIconSize).
inline int textPercent = kDefaultUiSize;
inline int iconPercent = kDefaultUiSize;
// This run's Command panel icon size in percent (mitcad#7665), or
// kPanelIconSizeUnset.
inline int panelIconPercent = kPanelIconSizeUnset;
// `pixels` at `percent`, rounded to whole pixels (at least 1).
inline int atPercent(int pixels, int percent) {
  return percent == kDefaultUiSize ? pixels : std::max(1, (pixels * percent + 50) / 100);
}
// The system's own text size in percent (applySystemTextSize, mitcad#2956):
// Windows' Accessibility › Text size, which makes the font Qt reads from
// the system larger before Text size; 100 elsewhere.
inline int systemPercent = kDefaultUiSize;
// The application font's point size before Text size scaled it (0: none
// known, e.g. a pixel-sized font).
inline double platformPointSize = 0.0;
// True when the user's Font family is the application font's.
inline bool fontChosen = false;
} // namespace ui_sizes_detail

// A fixed icon size of the code, in logical pixels, at this run's Icon
// size (at least 1).
inline int uiIconSize(int pixels) { return ui_sizes_detail::atPercent(pixels, ui_sizes_detail::iconPercent); }
inline QSize uiIconSize(int width, int height) { return QSize(uiIconSize(width), uiIconSize(height)); }
inline QSize uiIconSize(const QSize& size) { return uiIconSize(size.width(), size.height()); }

// A fixed size of the code that holds text or icons (a row's, a button's,
// a header's height): it grows with the larger of the text's size (Text
// size times the system's own text size, mitcad#2956) and Icon size and
// never becomes smaller than at 100 %, so that nothing is clipped at 80 %.
inline int uiRoomSize(int pixels) {
  const int text = (ui_sizes_detail::textPercent * ui_sizes_detail::systemPercent + 50) / 100;
  const int percent = std::max(text, ui_sizes_detail::iconPercent);
  return percent <= kDefaultUiSize ? pixels : (pixels * percent + 50) / 100;
}

// Command panel icon size (mitcad#7665): the percent a command's panel draws
// its icons at, the one chosen for it, else Icon size.
inline bool panelIconSizeChosen() { return ui_sizes_detail::panelIconPercent != kPanelIconSizeUnset; }
inline int panelIconPercent() {
  return panelIconSizeChosen() ? ui_sizes_detail::panelIconPercent : ui_sizes_detail::iconPercent;
}
// uiIconSize for an icon of a command's panel.
inline int panelIconSize(int pixels) { return ui_sizes_detail::atPercent(pixels, panelIconPercent()); }
inline QSize panelIconSize(int width, int height) { return QSize(panelIconSize(width), panelIconSize(height)); }
// uiRoomSize for a button of a command's panel that holds one of its icons:
// with the larger of the text's size and the panel's icons.
inline int panelRoomSize(int pixels) {
  const int text = (ui_sizes_detail::textPercent * ui_sizes_detail::systemPercent + 50) / 100;
  const int percent = std::max(text, panelIconPercent());
  return percent <= kDefaultUiSize ? pixels : (pixels * percent + 50) / 100;
}

// A fixed size of the code that holds a line of text (a selection button's
// height, a small text button's side): uiRoomSize(pixels), and never less
// than the line's height in the widget's own font plus `padding` (its border
// and room above and below the text). The sizes do not tell every way the
// font is made larger (a large desktop font, mitcad#2956, GitHub
// mitcad/Mitcad#960: Windows' text size cut the selection buttons'
// text), and a room of the code's pixels would cut the text. The padding is
// chosen so that the default font's line (16 px) gives the room's pixels.
inline int uiTextRoomSize(int pixels, int lineHeight, int padding) {
  return std::max(uiRoomSize(pixels), lineHeight + padding);
}

// This run's Text size as a factor, for a lower limit the code puts under a
// font size of its own (8 pt at 100 % is 6.4 pt at 80 %).
inline double uiTextScale() { return ui_sizes_detail::textPercent / 100.0; }

// The Command panel (mitcad#1825, GitHub mitcad/Mitcad#336) in the Docked
// layout and its card in the Floating one (mitcad#1846): 300 px at the
// default sizes, as a room it grows with the larger of Text size and Icon
// size, so that the Sketch Palette and a command's panel fit it at every
// size; the Docked panel is dragged wider, never narrower than this.
inline constexpr int kCommandPanelWidth = 300;
inline int commandPanelMinimumWidth() { return uiRoomSize(kCommandPanelWidth); }
// The width it opens at: the one dragged to and remembered (0: none), at
// least the minimum at this run's sizes.
inline int commandPanelWidth(int remembered) { return std::max(remembered, commandPanelMinimumWidth()); }

// A kept value as a size: 80 to 200 in steps of 5, else 100.
int uiSizeFromValue(const QVariant& value);
// A kept Command panel icon size: likewise, else kPanelIconSizeUnset.
int panelIconSizeFromValue(const QVariant& value);

// The sizes and the family kept in `settings`; without one, the
// application's (QSettings).
int savedTextSize(const QSettings& settings);
int savedTextSize();
int savedIconSize(const QSettings& settings);
int savedIconSize();
// kPanelIconSizeUnset: none chosen.
int savedPanelIconSize(const QSettings& settings);
int savedPanelIconSize();
// Empty: the system's font.
QString savedFontFamily(const QSettings& settings);
QString savedFontFamily();

// Save a choice for the next start; false when it was already so (or a size
// is not 80 to 200 in steps of 5). An empty family is the system's font.
bool saveTextSize(QSettings& settings, int percent);
bool saveTextSize(int percent);
bool saveIconSize(QSettings& settings, int percent);
bool saveIconSize(int percent);
// kPanelIconSizeUnset takes the choice back.
bool savePanelIconSize(QSettings& settings, int percent);
bool savePanelIconSize(int percent);
bool saveFontFamily(QSettings& settings, const QString& family);
bool saveFontFamily(const QString& family);

// What applyTextAndIconSize set, for the start-up's log line.
struct TextAndIconSize {
  int textPercent = kDefaultUiSize;
  int iconPercent = kDefaultUiSize;
  int panelIconPercent = kPanelIconSizeUnset;
  // The family asked for (empty: the system's) and whether it is
  // installed; one that is not leaves the system's font.
  QString family;
  bool familyInstalled = false;
};

// After the application object exists, before the first window: the
// application font at Text size (and the chosen family), uiIconSize at
// Icon size and panelIconSize at Command panel icon size. At 100 % with the
// system's font the application font is not touched.
TextAndIconSize applyTextAndIconSize(int textPercent, int iconPercent, const QString& family,
                                     int panelPercent = kPanelIconSizeUnset);
TextAndIconSize applyTextAndIconSize();

// The system's own text size (mitcad#2956, GitHub mitcad/Mitcad#960), before
// applyTextAndIconSize: on Windows its Accessibility › Text size
// (HKEY_CURRENT_USER\Software\Microsoft\Accessibility, TextScaleFactor,
// 100 to 225 %), which makes the font Qt reads from the system larger, so
// that the code's rooms (uiRoomSize, the Command panel's width) grow with
// it as with Text size; 100 % elsewhere. For the UI tests
// MITCAD_TEST_SYSTEM_TEXT_SIZE (50 to 400) stands for it on every platform
// and makes the application font that much larger too, as the system does.
struct SystemTextSize {
  int percent = kDefaultUiSize;
  QString source; // "Windows' Text size", "MITCAD_TEST_SYSTEM_TEXT_SIZE"; empty: none
};
SystemTextSize applySystemTextSize();

// "Text size 80%, Icon size 150%, Font DejaVu Sans" (or "Font the
// system's", "Font X (not installed; the system's)"), and ", Command panel
// icon size 150%" after it while one is chosen.
QString textAndIconSizeDescription(const TextAndIconSize& sizes);

// "DejaVu Sans, 7.2 pt (Text size 80% of 9 pt)": the application font's
// family as drawn and its point size.
QString applicationFontDescription();

} // namespace mitcad
