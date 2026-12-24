// SPDX-License-Identifier: MIT
// What Preferences shows is readable in the light and the dark theme
// (mitcad#6407; docs/ui/window.md: text 4.5:1, indicators 3:1):
//   1. a group's heading in the page list, which cannot be chosen, at least
//      4.5:1 on the list;
//   2. the note of Extrude's page, not a disabled label, at least 4.5:1 on
//      the page;
//   3. each page's icon on its selected row, as the list draws it: its
//      lines and marks at least 3:1 on the selection's color, the shaft of
//      Extrude's arrow among them;
//   4. a platform's palette with white selected text on a light selection:
//      the ink of the selected row still has 3:1.
#include "UnitTests.hpp"
#include "framework/Icons.hpp"
#include "framework/PreferencesPageList.hpp"
#include "framework/Theme.hpp"
#include "view/PreferencePages.hpp"

#include <algorithm>
#include <cstdio>
#include <cstdlib>
#include <memory>

#include <QApplication>
#include <QColor>
#include <QComboBox>
#include <QFormLayout>
#include <QGroupBox>
#include <QHash>
#include <QIcon>
#include <QImage>
#include <QLabel>
#include <QListWidget>
#include <QPalette>
#include <QProxyStyle>
#include <QRect>
#include <QRegularExpression>
#include <QSize>
#include <QString>
#include <QStringList>
#include <QStyle>
#include <QStyleFactory>
#include <QStyleOptionViewItem>
#include <QWidget>

namespace {

int failures = 0;

void check(bool condition, const QString& what, int line) {
  if (!condition) {
    std::fprintf(stderr, "preference_contrast.cpp:%d: check failed: %s\n", line, qPrintable(what));
    ++failures;
  }
}

using namespace mitcad;

QString themeName(bool dark) { return dark ? QStringLiteral("dark theme") : QStringLiteral("light theme"); }

void checkContrast(const QColor& ink, const QColor& surface, double least, const QString& what, int line) {
  const double ratio = contrastRatio(ink, surface);
  check(ratio >= least,
        QStringLiteral("%1: %2 on %3 has %4:1, at least %5:1")
            .arg(what, ink.name(), surface.name())
            .arg(ratio, 0, 'f', 2)
            .arg(least, 0, 'f', 1),
        line);
}

int distance(const QColor& a, const QColor& b) {
  return std::max({std::abs(a.red() - b.red()), std::abs(a.green() - b.green()), std::abs(a.blue() - b.blue())});
}

// The key of Qt's portable style (QFusionStyle), which paints from the
// palette on every platform.
QString portableStyleKey() {
  const QStringList keys = QStyleFactory::keys();
  for (const QString& key : keys) {
    const std::unique_ptr<QStyle> style(QStyleFactory::create(key));
    if (style != nullptr && qstrcmp(style->metaObject()->className(), "QFusionStyle") == 0) {
      return key;
    }
  }
  return QString();
}

// The portable style with the selection across the whole row, icon
// included, as the application's page list shows it.
class WholeRowStyle : public QProxyStyle {
public:
  WholeRowStyle() : QProxyStyle(portableStyleKey()) {}

  int styleHint(StyleHint hint, const QStyleOption* option, const QWidget* widget,
                QStyleHintReturn* returned) const override {
    return hint == SH_ItemView_ShowDecorationSelected ? 1 : QProxyStyle::styleHint(hint, option, widget, returned);
  }
};

// The list's delegate, asked for what it gives the style to draw.
class RowProbe : public PreferencesPageListDelegate {
public:
  using PreferencesPageListDelegate::initStyleOption;
};

// Item 1. The color, not pixels, so that no font is needed.
void headingTest(WholeRowStyle* style, bool dark) {
  QListWidget list;
  list.setStyle(style);
  addPreferencesHeading(&list, QStringLiteral("Look"));
  addPreferencesPageRow(&list, QStringLiteral("Appearance"), QIcon(), 0);
  check(dynamic_cast<PreferencesPageListDelegate*>(list.itemDelegate()) != nullptr,
        QStringLiteral("the page list draws its rows with its own delegate"), __LINE__);
  RowProbe probe;
  QStyleOptionViewItem option;
  option.initFrom(&list);
  probe.initStyleOption(&option, list.model()->index(0, 0));
  const QColor surface = list.palette().color(QPalette::Active, QPalette::Base);
  for (const QPalette::ColorGroup group : {QPalette::Active, QPalette::Inactive, QPalette::Disabled}) {
    checkContrast(option.palette.color(group, QPalette::Text), surface, 4.5,
                  QStringLiteral("a group's heading, %1").arg(themeName(dark)), __LINE__);
  }
}

// Item 2.
void noteTest(bool dark) {
  auto* general = new QGroupBox(QStringLiteral("General"));
  auto* form = new QFormLayout(general);
  auto* extrudeStart = new QComboBox;
  extrudeStart->setObjectName(QStringLiteral("preferencesExtrudeStart"));
  form->addRow(QStringLiteral("E&xtrude starts with:"), extrudeStart);
  QHash<QString, QWidget*> forms;
  forms.insert(QStringLiteral("general"), general);
  const QHash<QString, QWidget*> bodies = composePreferencePages(forms, false);
  const QWidget* body = bodies.value(QStringLiteral("extrude"));
  const auto* note = body != nullptr ? body->findChild<QLabel*>(QStringLiteral("preferencesPageNote")) : nullptr;
  check(note != nullptr, QStringLiteral("Extrude's page has its note"), __LINE__);
  if (note != nullptr) {
    check(note->isEnabled(), QStringLiteral("the note is not a disabled label"), __LINE__);
    static const QRegularExpression color(QStringLiteral("color:\\s*(#[0-9a-fA-F]{6})"));
    const QRegularExpressionMatch match = color.match(note->styleSheet());
    check(match.hasMatch(), QStringLiteral("the note has a theme color"), __LINE__);
    checkContrast(QColor(match.captured(1)), body->palette().color(QPalette::Active, QPalette::Window), 4.5,
                  QStringLiteral("the note, %1").arg(themeName(dark)), __LINE__);
  }
  qDeleteAll(bodies);
}

// Item 3. Drawn at 48 px, where a line covers whole pixels, so that the
// colors are measured and not the smoothing of the edges; the row has no
// text, so that no font is needed.
void selectedIconTest(const PreferencePage& page, WholeRowStyle* style, bool dark) {
  constexpr int kIcon = 48;
  const QString what =
      QStringLiteral("the icon of %1 on its selected row, %2").arg(QLatin1String(page.id), themeName(dark));
  QListWidget list;
  list.setStyle(style);
  list.setIconSize(QSize(kIcon, kIcon));
  list.resize(240, 120);
  addPreferencesPageRow(&list, QString(), themeIcon(QLatin1String(page.icon)), 0);
  list.setCurrentRow(0);
  const QImage image = list.viewport()->grab().toImage();
  const QRect row = list.visualItemRect(list.item(0));
  check(!image.isNull() && row.isValid(), what + QStringLiteral(" is drawn"), __LINE__);
  if (image.isNull() || !row.isValid()) {
    return;
  }
  const qreal ratio = image.devicePixelRatio();
  const QRect area = QRect(qRound(row.x() * ratio), qRound(row.y() * ratio), qRound(row.width() * ratio),
                           qRound(row.height() * ratio))
                         .adjusted(2, 2, -2, -2)
                         .intersected(image.rect());
  const QColor fill = list.palette().color(QPalette::Active, QPalette::Highlight);
  // The selection's color beside the icon, which the icon is measured on.
  check(distance(image.pixelColor(area.right(), area.center().y()), fill) <= 8,
        what + QStringLiteral(": the row has the selection's color"), __LINE__);
  QRect drawn;
  int readable = 0;
  for (int y = area.top(); y <= area.bottom(); ++y) {
    for (int x = area.left(); x <= area.right(); ++x) {
      const QColor pixel = image.pixelColor(x, y);
      if (distance(pixel, fill) > 8) {
        drawn = drawn.united(QRect(x, y, 1, 1));
      }
      if (contrastRatio(pixel, fill) >= 3.0) {
        ++readable;
      }
    }
  }
  // Two hundredths of the icon's square: less than any icon's lines cover.
  const int square = qRound(kIcon * ratio) * qRound(kIcon * ratio);
  check(readable * 50 >= square, what + QStringLiteral(": %1 of %2 pixels have 3:1").arg(readable).arg(square), __LINE__);
  if (QLatin1String(page.id) == QLatin1String("extrude") && !drawn.isEmpty()) {
    // The shaft goes up the middle of the drawing, above the solid.
    const QColor shaft = image.pixelColor(drawn.center().x(), drawn.top() + drawn.height() * 3 / 10);
    checkContrast(shaft, fill, 3.0, what + QStringLiteral(": its arrow"), __LINE__);
  }
}

void themeTests(bool dark) {
  const QPalette before = QApplication::palette();
  QApplication::setPalette(themePalette(dark));
  WholeRowStyle style;
  headingTest(&style, dark);
  noteTest(dark);
  for (const PreferencePage& page : allPreferencePages()) {
    selectedIconTest(page, &style, dark);
  }
  // Item 4.
  const QColor light(0xdc, 0xdc, 0xdc);
  QPalette system = themePalette(dark);
  system.setColor(QPalette::Highlight, light);
  system.setColor(QPalette::HighlightedText, QColor(Qt::white));
  for (const QPalette::ColorGroup group : {QPalette::Active, QPalette::Inactive}) {
    checkContrast(preferencesSelectedInk(system, group), light, 3.0,
                  QStringLiteral("the ink on a light selection, %1").arg(themeName(dark)), __LINE__);
  }
  QApplication::setPalette(before);
}

} // namespace

int preferenceContrastTests() {
  failures = 0;
  themeTests(false);
  themeTests(true);
  return failures;
}
MITCAD_UNIT_TEST(preferenceContrastTests);
