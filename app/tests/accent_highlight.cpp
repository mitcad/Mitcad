// SPDX-License-Identifier: MIT
// The accent whatever the platform's highlight is (mitcad#5565,
// docs/ui-conventions.md, States and Colors rule 11). A palette as a
// platform gives it, with an orange Highlight (the GTK theme's in its light
// scheme) and a green HighlightedText:
//   - polished by the application's style (IconSizeStyle), as Qt polishes
//     the platform's palette, it has the accent's Highlight,
//     HighlightedText and Accent (themePalette's of its scheme);
//   - set as a palette of a widget class, as Qt's GTK theme gives the
//     menus, the text fields and the item views theirs, the same;
//   - the application's palette taken from the platform again
//     (QApplication::setPalette(QPalette()), as AppTheme does), the same;
//   - a menu's highlighted row, painted with that palette, is the accent's
//     band inset 2 px with rounded corners, no pixel of the orange or the
//     green, not the style's square band.
// On macOS the palette keeps the system's highlight (Colors rule 10); the
// menu's band is checked there too. In the light and the dark theme; the
// run's style and palette are put back afterwards.
#include "UnitTests.hpp"

#include <algorithm>
#include <cstdio>
#include <cstdlib>
#include <memory>

#include <QAction>
#include <QApplication>
#include <QColor>
#include <QImage>
#include <QMenu>
#include <QPainter>
#include <QPalette>
#include <QRect>
#include <QStringList>
#include <QStyle>
#include <QStyleFactory>
#include <QStyleOptionMenuItem>

#include "framework/IconSizeStyle.hpp"
#include "framework/Theme.hpp"
#include "framework/WindowStyle.hpp"

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line, const QString& detail) {
  if (!condition) {
    std::fprintf(stderr, "accent_highlight.cpp:%d: check failed: %s (%s)\n", line, expression, qPrintable(detail));
    ++failures;
  }
}

#define CHECK(expr, detail) check((expr), #expr, __LINE__, (detail))

const QColor kSystemHighlight(0xe9, 0x54, 0x20);
const QColor kSystemHighlightedText(0, 255, 0);

// A menu whose rows' style options a test can make.
class ProbeMenu : public QMenu {
public:
  using QMenu::initStyleOption;
};

int distance(const QColor& a, const QColor& b) {
  return std::max({std::abs(a.red() - b.red()), std::abs(a.green() - b.green()), std::abs(a.blue() - b.blue())});
}

// The key of Qt's portable style (the one Linux and the shared macOS UI
// run), else the first style Qt offers.
QString portableStyleKey() {
  const QStringList keys = QStyleFactory::keys();
  for (const QString& key : keys) {
    const std::unique_ptr<QStyle> style(QStyleFactory::create(key));
    if (style != nullptr && qstrcmp(style->metaObject()->className(), "QFusionStyle") == 0) {
      return key;
    }
  }
  return keys.isEmpty() ? QString() : keys.constFirst();
}

// The theme's palette with the platform's colours in the accent's roles.
QPalette systemPalette(bool dark) {
  QPalette palette = mitcad::themePalette(dark);
  for (const QPalette::ColorGroup group : {QPalette::Active, QPalette::Inactive, QPalette::Disabled}) {
    palette.setColor(group, QPalette::Highlight, kSystemHighlight);
    palette.setColor(group, QPalette::Accent, kSystemHighlight);
    palette.setColor(group, QPalette::HighlightedText, kSystemHighlightedText);
  }
  return palette;
}

// Whether the palette has the accent, as this platform wants it: the
// accent, or on macOS the system's highlight kept.
void checkAccent(const QString& name, const QPalette& palette) {
#ifdef Q_OS_MACOS
  CHECK(palette.color(QPalette::Highlight) == kSystemHighlight,
        QStringLiteral("%1: macOS keeps the system's highlight, not %2")
            .arg(name, palette.color(QPalette::Highlight).name()));
#else
  const QString problem = mitcad::accentHighlightProblem(palette);
  CHECK(problem.isEmpty(), QStringLiteral("%1: %2").arg(name, problem));
#endif
}

// The band's colour over `background`: the accent at its alpha
// (paintRowBand).
QColor bandOver(const QColor& background) {
  QImage image(1, 1, QImage::Format_ARGB32_Premultiplied);
  image.fill(background);
  QPainter painter(&image);
  QColor fill = mitcad::actionColor();
  fill.setAlphaF(0.30f);
  painter.fillRect(QRect(0, 0, 1, 1), fill);
  painter.end();
  return image.pixelColor(0, 0);
}

// A menu's second row highlighted, painted through the application's style
// with the platform's palette.
void checkMenuRow(const QString& theme, const QPalette& system) {
  ProbeMenu menu;
  menu.addAction(QStringLiteral("Sketch"));
  QAction* row = menu.addAction(QStringLiteral("Extrude"));
  menu.addSeparator();
  menu.addAction(QStringLiteral("Revolve"));
  menu.adjustSize();
  QStyleOptionMenuItem option;
  menu.initStyleOption(&option, row);
  option.rect = menu.actionGeometry(row);
  option.palette = system;
  option.state |= QStyle::State_Selected | QStyle::State_Enabled | QStyle::State_Active;
  const QString name = QStringLiteral("%1 menu row %2").arg(theme, mitcad::styleKey(menu.style()));
  CHECK(option.rect.width() > 40 && option.rect.height() > 8,
        QStringLiteral("%1: the row is %2x%3").arg(name).arg(option.rect.width()).arg(option.rect.height()));
  if (option.rect.width() <= 40 || option.rect.height() <= 8) {
    return;
  }
  const QColor background = system.color(QPalette::Window);
  QImage image(std::max(menu.width(), option.rect.right() + 1), std::max(menu.height(), option.rect.bottom() + 1),
               QImage::Format_ARGB32_Premultiplied);
  image.fill(background);
  {
    QPainter painter(&image);
    menu.style()->drawControl(QStyle::CE_MenuItem, &option, &painter, &menu);
  }
  int systemPixels = 0;
  for (int y = option.rect.top(); y <= option.rect.bottom(); ++y) {
    for (int x = option.rect.left(); x <= option.rect.right(); ++x) {
      const QColor pixel = image.pixelColor(x, y);
      if (distance(pixel, kSystemHighlight) <= 24 || distance(pixel, kSystemHighlightedText) <= 24) {
        ++systemPixels;
      }
    }
  }
  CHECK(systemPixels == 0,
        QStringLiteral("%1: %2 pixel(s) in the system's highlight colours").arg(name).arg(systemPixels));
  const int mid = option.rect.center().y();
  // Inset at the sides: the menu's background at both edges.
  const QColor leftEdge = image.pixelColor(option.rect.left(), mid);
  const QColor rightEdge = image.pixelColor(option.rect.right(), mid);
  CHECK(distance(leftEdge, background) <= 2 && distance(rightEdge, background) <= 2,
        QStringLiteral("%1: the edges %2 and %3, not the menu's %4")
            .arg(name, leftEdge.name(), rightEdge.name(), background.name()));
  // The band right of the text: the accent over the menu.
  const QColor band = bandOver(background);
  const QColor inside = image.pixelColor(option.rect.right() - 6, mid);
  CHECK(distance(inside, band) <= 8,
        QStringLiteral("%1: %2 inside the band, not the accent's %3").arg(name, inside.name(), band.name()));
  CHECK(distance(background, band) > 8, QStringLiteral("%1: the band %2 is the menu's colour").arg(name, band.name()));
  // Rounded: the band's top corner nearer the menu's colour than the band.
  const QColor corner = image.pixelColor(option.rect.left() + mitcad::panel::kRowInset, option.rect.top() + 1);
  CHECK(distance(corner, background) < distance(corner, band),
        QStringLiteral("%1: the corner %2 is square (the band %3)").arg(name, corner.name(), band.name()));
}

void themeTests(bool dark) {
  const QString theme = dark ? QStringLiteral("dark") : QStringLiteral("light");
  const QPalette system = systemPalette(dark);
  CHECK(!mitcad::accentHighlightProblem(system).isEmpty(),
        QStringLiteral("%1: the platform's palette already has the accent").arg(theme));

  // The style's polish, which Qt applies to the platform's palette.
  QPalette polished = system;
  QApplication::style()->polish(polished);
  checkAccent(QStringLiteral("%1 palette polished by the style").arg(theme), polished);
  CHECK(mitcad::isDarkPalette(polished) == dark, theme);

  // A palette of a widget class, as the GTK theme gives the menus theirs
  // (a class name no widget has, so that no other test sees it).
  QApplication::setPalette(system, "MitcadAccentProbe");
  checkAccent(QStringLiteral("%1 palette of a widget class").arg(theme), QApplication::palette("MitcadAccentProbe"));

  // The menu's highlighted row, with the theme's application palette (the
  // band's accent is the application's theme's).
  QApplication::setPalette(mitcad::themePalette(dark));
  checkMenuRow(theme, system);
}

} // namespace

int accentHighlightTests() {
  failures = 0;
  const QString keptStyle = mitcad::applicationStyleKey();
  const QPalette keptPalette = QApplication::palette();
  CHECK(mitcad::setApplicationStyle(portableStyleKey()), portableStyleKey());
  CHECK(mitcad::applicationStyleWrapped(), portableStyleKey());
  themeTests(false);
  themeTests(true);
  // The application's palette from the platform again, as AppTheme takes
  // it: Qt's base palette, polished by the style.
  QApplication::setPalette(QPalette());
#ifndef Q_OS_MACOS
  const QString problem = mitcad::accentHighlightProblem(QApplication::palette());
  CHECK(problem.isEmpty(), QStringLiteral("the platform's application palette: %1").arg(problem));
#endif
  QApplication::setPalette(keptPalette);
  QApplication::setStyle(keptStyle);
  return failures;
}
MITCAD_UNIT_TEST(accentHighlightTests);
