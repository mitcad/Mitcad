// SPDX-License-Identifier: MIT
// The Floating command panel's selection chip (mitcad#5965, follow-up of
// mitcad#5895): its warning colour, like its error and accent colours, is
// the one of the panel's palette, also where that palette is not the
// application's (a dark panel in a light application, or the other way).
#include "UnitTests.hpp"
#include "framework/SelectChipStyle.hpp"
#include "framework/Theme.hpp"

#include <cstdio>
#include <QGuiApplication>
#include <QPalette>
#include <QString>

namespace {

// The chip's rule of a property in one colour, as the style sheet gives it.
QString rule(const char* property, const QColor& color) {
  return QStringLiteral("QPushButton[%1=\"true\"]:!checked { border: 1px solid %2; color: %2; }")
      .arg(QString::fromLatin1(property), color.name());
}

int selectChipStyleTests() {
  using namespace mitcad;
  int failures = 0;
  const auto check = [&failures](bool ok, const char* message) {
    if (!ok) {
      std::fprintf(stderr, "select chip style: %s\n", message);
      ++failures;
    }
  };
  // A panel whose palette is the other theme's than the application's.
  const QPalette application = QGuiApplication::palette();
  const QPalette panel = themePalette(!isDarkPalette(application));
  check(warningColor(panel) != warningColor(application), "the two palettes' warning colours differ");
  check(errorColor(panel) != errorColor(application), "the two palettes' error colours differ");

  const QString sheet = selectChipStyleSheet(panel, 6);
  check(sheet.contains(rule("warned", warningColor(panel))), "the warning in the panel's warning colour");
  check(!sheet.contains(warningColor(application).name()), "not in the application's warning colour");
  check(sheet.contains(rule("missing", errorColor(panel))), "an error in the panel's error colour");
  check(sheet.contains(QStringLiteral("QPushButton:checked { border: 1px solid %1; background: %1; color: %2; }")
                           .arg(accentColor(panel).name(), accentTextColor(panel).name())),
        "taking the picks in the panel's accent");
  check(sheet.contains(QStringLiteral("border-radius: 6px;")), "the control radius");

  // Each theme's own colours, whichever the application has.
  for (const bool dark : {false, true}) {
    const QPalette palette = themePalette(dark);
    const QString own = selectChipStyleSheet(palette, 6);
    check(own.contains(rule("warned", warningColor(palette))), "each palette's own warning colour");
    check(own.contains(rule("missing", errorColor(palette))), "each palette's own error colour");
  }
  return failures;
}

} // namespace

MITCAD_UNIT_TEST(selectChipStyleTests);
