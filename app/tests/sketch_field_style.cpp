// SPDX-License-Identifier: MIT
// The sketch's value fields over the view (mitcad#2086, GitHub
// mitcad/Mitcad#485): selected text is the palette's pair, the accent
// (Action) behind and AccentText on it, readable (at least 4.5:1), for a
// valid and an invalid value; never HoverFill, the hovered row's role,
// which hid the selection on the field's near-white background. Read from
// the field's palette, as the style sheet sets it. Light by default; with
// Dark value fields on a dark view (mitcad#5162, GitHub mitcad/Mitcad#1695)
// the same roles' dark values on the dark surface, opaque, with readable
// text, selection, invalid fill, name labels and R/Ø switch.
#include "UnitTests.hpp"
#include "framework/Theme.hpp"
#include "sketch/SketchFieldStyle.hpp"

#include <cstdio>

#include <QColor>
#include <QFont>
#include <QFontMetrics>
#include <QLatin1Char>
#include <QLineEdit>
#include <QPalette>
#include <QString>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "sketch_field_style.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

using namespace mitcad;

void selectionTests(bool invalid, bool dark) {
  QLineEdit edit;
  edit.setStyleSheet(sketch::valueFieldStyle(invalid, dark));
  edit.setText(QStringLiteral("25 mm"));
  edit.selectAll();
  edit.ensurePolished();
  const QColor behind = edit.palette().color(QPalette::Active, QPalette::Highlight);
  const QColor selected = edit.palette().color(QPalette::Active, QPalette::HighlightedText);
  const QColor text = edit.palette().color(QPalette::Active, QPalette::Text);
  // The light or the dark values as asked, whatever the theme.
  CHECK(behind.rgb() == themeColor(ColorRole::Action, dark).rgb());
  CHECK(selected.rgb() == themeColor(ColorRole::AccentText, dark).rgb());
  CHECK(text.rgb() == themeColor(ColorRole::Text, dark).rgb());
  CHECK(behind.rgb() != themeColor(ColorRole::HoverFill, dark).rgb());
  CHECK(contrastRatio(selected, behind) >= 4.5);
  // The field's own background: the near-white or the dark surface, the
  // error's fill for an invalid value.
  const QColor base = invalid ? themeColor(ColorRole::ErrorFill, dark)
                      : dark  ? themeColor(ColorRole::Surface, true)
                              : QColor(Qt::white);
  // The text is readable on it, a valid and an invalid value alike.
  CHECK(contrastRatio(text, base) >= 4.5);
  // The selection stands out from it.
  CHECK(contrastRatio(behind, base) >= 3.0);
  // The frame: the hover's or the error's, visible on it.
  const QColor frame = themeColor(invalid ? ColorRole::ErrorBorder : ColorRole::Hover, dark);
  CHECK(contrastRatio(frame, base) >= 3.0);
}

// The style sheets' own texts: the light ones as before, the dark ones of
// the dark values only and opaque (docs/ui-conventions.md "Sketches").
void styleTextTests() {
  const auto has = [](const QString& style, ColorRole role, bool dark) {
    return style.contains(themeColor(role, dark).name());
  };
  // Light, the default: the near-white field as before.
  CHECK(sketch::valueFieldStyle(false) == sketch::valueFieldStyle(false, false));
  CHECK(sketch::valueFieldStyle(false).contains(QStringLiteral("rgba(255, 255, 255, 240)")));
  CHECK(sketch::sizeSwitchStyle() == sketch::sizeSwitchStyle(false));
  CHECK(sketch::fieldLabelStyle() == sketch::fieldLabelStyle(false));
  CHECK(has(sketch::fieldLabelStyle(false), ColorRole::Text, false));
  CHECK(has(sketch::fieldLabelStyle(false), ColorRole::Surface, false));
  CHECK(sketch::editorNameStyle(false).contains(QStringLiteral("palette(mid)")));
  // Dark: the dark surface, no translucent white.
  const QString field = sketch::valueFieldStyle(false, true);
  CHECK(!field.contains(QStringLiteral("rgba(")));
  CHECK(has(field, ColorRole::Surface, true));
  CHECK(has(sketch::valueFieldStyle(true, true), ColorRole::ErrorFill, true));
  CHECK(has(sketch::valueFieldStyle(true, true), ColorRole::ErrorBorder, true));
  // The R/Ø switch: the dark text, the accent pair when on.
  const QString sizeSwitch = sketch::sizeSwitchStyle(true);
  CHECK(has(sizeSwitch, ColorRole::Text, true));
  CHECK(has(sizeSwitch, ColorRole::Action, true));
  CHECK(has(sizeSwitch, ColorRole::AccentText, true));
  CHECK(contrastRatio(themeColor(ColorRole::Text, true), themeColor(ColorRole::Surface, true)) >= 4.5);
  // A tool field's name label: the dark text on the dark surface.
  const QString label = sketch::fieldLabelStyle(true);
  CHECK(has(label, ColorRole::Text, true));
  CHECK(has(label, ColorRole::Surface, true));
  // The value editor's parameter name: the secondary text, readable on the
  // dark field and on its invalid fill.
  CHECK(has(sketch::editorNameStyle(true), ColorRole::TextSecondary, true));
  CHECK(contrastRatio(themeColor(ColorRole::TextSecondary, true), themeColor(ColorRole::Surface, true)) >= 4.5);
  CHECK(contrastRatio(themeColor(ColorRole::TextSecondary, true), themeColor(ColorRole::ErrorFill, true)) >= 4.5);
}

// Value field width (mitcad#5161, GitHub mitcad/Mitcad#1694): the default
// count is what the 104 px field holds beside its frame and fx button, and
// keeps the 104 px; fewer characters start it narrower, by the digits'
// width, never below the room for 6.
void startWidthTests(const QFont& font) {
  const QFontMetrics metrics(font);
  const int chrome = sketch::kValueFieldFrame + sketch::kValueFieldIconButton;
  const auto digits = [&metrics](int count) { return metrics.horizontalAdvance(QString(count, QLatin1Char('0'))); };
  const int defaultCount = sketch::valueFieldDefaultCharacters(metrics);
  CHECK(defaultCount >= sketch::kMinValueFieldCharacters);
  // The default fills the room and one more digit would not fit (unless
  // even 6 do not fit, then 6).
  if (digits(sketch::kMinValueFieldCharacters) + chrome <= sketch::kValueFieldWidth) {
    CHECK(chrome + digits(defaultCount) <= sketch::kValueFieldWidth);
  }
  CHECK(chrome + digits(defaultCount + 1) > sketch::kValueFieldWidth);
  // No preference and the default or more: as wide as always.
  CHECK(sketch::valueFieldWidth(0, metrics) == sketch::kValueFieldWidth);
  CHECK(sketch::valueFieldWidth(defaultCount, metrics) == sketch::kValueFieldWidth);
  CHECK(sketch::valueFieldWidth(defaultCount + 10, metrics) == sketch::kValueFieldWidth);
  if (defaultCount > sketch::kMinValueFieldCharacters) {
    const int six = sketch::valueFieldWidth(sketch::kMinValueFieldCharacters, metrics);
    CHECK(six == chrome + digits(sketch::kMinValueFieldCharacters));
    CHECK(six < sketch::kValueFieldWidth);
    // Fewer than 6 count as 6.
    CHECK(sketch::valueFieldWidth(3, metrics) == six);
  }
  // Wider with each character, never wider than the default.
  for (int count = sketch::kMinValueFieldCharacters; count < defaultCount; ++count) {
    CHECK(sketch::valueFieldWidth(count, metrics) <= sketch::valueFieldWidth(count + 1, metrics));
    CHECK(sketch::valueFieldWidth(count, metrics) <= sketch::kValueFieldWidth);
  }
}

} // namespace

int sketchFieldStyleTests() {
  failures = 0;
  for (const bool dark : {false, true}) {
    selectionTests(false, dark);
    selectionTests(true, dark);
  }
  styleTextTests();
  startWidthTests(QFont());
  // A larger font holds fewer characters in the same width.
  QFont large;
  large.setPixelSize(20);
  startWidthTests(large);
  QFont small;
  small.setPixelSize(9);
  startWidthTests(small);
  CHECK(sketch::valueFieldDefaultCharacters(QFontMetrics(large)) <=
        sketch::valueFieldDefaultCharacters(QFontMetrics(small)));
  return failures;
}
MITCAD_UNIT_TEST(sketchFieldStyleTests);
