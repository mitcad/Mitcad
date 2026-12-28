// SPDX-License-Identifier: MIT
// The headings of the pickers' lists ("This design", "My library") can be
// read in the light and the dark theme (mitcad#7265; colors.md, rule 5: text
// at least 4.5:1). They cannot be chosen, and the disabled text's colour that
// came with that has about 4.0:1:
//   1. a drop-down's heading, as a command panel makes it (makeChoiceHeading)
//      and as a dialog does (addComboHeading): bold, neither enabled nor
//      selectable, its value kept, its colour TextSecondary, and the row as
//      the list draws it at 4.5:1 or more against the list;
//   2. a list made under the one theme has the other's colours after a
//      switch, the heading's and the ground's, and is drawn at 4.5:1 again;
//   3. the searchable picker's heading (LibraryPicker), as its list draws it.
// Where the platform has no font (Qt's offscreen one on Windows may find
// none), an ordinary row is drawn without ink too, and only the colours the
// items give are checked.
#include "UnitTests.hpp"
#include "browser/LibraryPicker.hpp"
#include "framework/ChoiceHeading.hpp"
#include "framework/Command.hpp"
#include "framework/Theme.hpp"
#include "print/ComboHeading.hpp"

#include <algorithm>
#include <cstdio>

#include <QAbstractItemView>
#include <QApplication>
#include <QBrush>
#include <QColor>
#include <QComboBox>
#include <QCoreApplication>
#include <QEvent>
#include <QFont>
#include <QHash>
#include <QImage>
#include <QLayout>
#include <QListWidget>
#include <QListWidgetItem>
#include <QModelIndex>
#include <QPalette>
#include <QPixmap>
#include <QPoint>
#include <QRect>
#include <QString>
#include <QVariant>
#include <QVector>
#include <QWidget>

namespace {

int failures = 0;

void check(bool condition, const QString& what, int line) {
  if (!condition) {
    std::fprintf(stderr, "picker_heading_contrast.cpp:%d: check failed: %s\n", line, qPrintable(what));
    ++failures;
  }
}

using namespace mitcad;

constexpr double kTextContrast = 4.5;

QString themeName(bool dark) { return dark ? QStringLiteral("dark theme") : QStringLiteral("light theme"); }

// The strongest contrast of a pixel of `rect` (in `view`'s viewport) against
// the row's own ground, its most common colour, as the view draws it: the
// middle of the letters' strokes. 1 for a row without ink.
double drawnContrast(QAbstractItemView* view, const QRect& rect) {
  const QImage image = view->viewport()->grab().toImage();
  const double ratio = image.devicePixelRatio();
  const QRect pixels = QRect(qRound(rect.x() * ratio), qRound(rect.y() * ratio), qRound(rect.width() * ratio),
                             qRound(rect.height() * ratio))
                           .intersected(image.rect());
  QHash<QRgb, int> counts;
  for (int y = pixels.top(); y <= pixels.bottom(); ++y) {
    for (int x = pixels.left(); x <= pixels.right(); ++x) {
      ++counts[image.pixel(x, y)];
    }
  }
  QRgb ground = 0;
  int most = 0;
  for (auto it = counts.cbegin(); it != counts.cend(); ++it) {
    if (it.value() > most) {
      most = it.value();
      ground = it.key();
    }
  }
  double strongest = 1.0;
  for (auto it = counts.cbegin(); it != counts.cend(); ++it) {
    strongest = std::max(strongest, contrastRatio(QColor(it.key()), QColor(ground)));
  }
  return strongest;
}

// The heading `heading` of `view` as drawn, with the ordinary row `plain`.
void checkDrawn(QAbstractItemView* view, const QModelIndex& heading, const QModelIndex& plain, const QString& what,
                int line) {
  const QRect headingRect = view->visualRect(heading);
  const QRect plainRect = view->visualRect(plain);
  check(!headingRect.isEmpty() && view->viewport()->rect().contains(headingRect.center()),
        what + QStringLiteral(": the heading is in sight"), line);
  check(!plainRect.isEmpty() && view->viewport()->rect().contains(plainRect.center()),
        what + QStringLiteral(": the row under it is in sight"), line);
  if (drawnContrast(view, plainRect) < kTextContrast) {
    std::printf("%s: no font to draw the rows with, only their colours checked\n", qPrintable(what));
    return;
  }
  const double drawn = drawnContrast(view, headingRect);
  check(drawn >= kTextContrast,
        QStringLiteral("%1: the heading is drawn at %2:1 against the list").arg(what).arg(drawn, 0, 'f', 2), line);
}

// Large enough that the letters' strokes are wider than a pixel, whose
// middle then has the text's own colour.
QFont largeFont() {
  QFont font = QApplication::font();
  font.setPointSizeF(24.0);
  return font;
}

QString headingValue() { return choiceHeadingPrefix() + QStringLiteral("My library"); }

// A list of a row, a heading made as a panel or a dialog makes it, and a row.
void fill(QComboBox& combo, bool panel) {
  combo.setFont(largeFont());
  combo.view()->setFont(largeFont());
  combo.addItem(QStringLiteral("Default"), QStringLiteral("default"));
  if (panel) {
    combo.addItem(QStringLiteral("My library"), headingValue());
    makeChoiceHeading(&combo, combo.count() - 1);
  } else {
    addComboHeading(&combo, QStringLiteral("My library"));
  }
  combo.addItem(QStringLiteral("Mill 6 mm"), QStringLiteral("mill"));
}

void checkColour(const QComboBox& combo, bool dark, const QString& what, int line) {
  const QBrush ink = combo.itemData(1, Qt::ForegroundRole).value<QBrush>();
  check(ink.style() == Qt::SolidPattern && ink.color() == themeColor(ColorRole::TextSecondary, dark),
        QStringLiteral("%1: the heading is in the secondary text's colour, not %2").arg(what, ink.color().name()),
        line);
  for (const QPalette::ColorRole ground : {QPalette::Base, QPalette::Window}) {
    const double ratio = contrastRatio(ink.color(), combo.view()->palette().color(QPalette::Active, ground));
    check(ratio >= kTextContrast,
          QStringLiteral("%1: the heading's colour has %2:1 on the list").arg(what).arg(ratio, 0, 'f', 2), line);
  }
}

void dropDownTests(bool dark, bool panel) {
  const QString what =
      QStringLiteral("%1's drop-down, %2").arg(panel ? QStringLiteral("a panel") : QStringLiteral("a dialog"),
                                               themeName(dark));
  QApplication::setPalette(themePalette(dark));
  QComboBox combo;
  fill(combo, panel);
  const QModelIndex heading = combo.model()->index(1, 0);
  check(combo.count() == 3 && combo.currentIndex() == 0, what + QStringLiteral(": three rows, the first chosen"),
        __LINE__);
  check(combo.itemText(1) == QStringLiteral("My library") && combo.itemData(1).toString() == headingValue(),
        what + QStringLiteral(": the heading keeps its text and value"), __LINE__);
  check(!heading.flags().testFlag(Qt::ItemIsEnabled) && !heading.flags().testFlag(Qt::ItemIsSelectable),
        what + QStringLiteral(": the heading cannot be chosen"), __LINE__);
  check(heading.data(Qt::FontRole).value<QFont>().bold(), what + QStringLiteral(": the heading is bold"), __LINE__);
  check(combo.model()->index(2, 0).flags().testFlag(Qt::ItemIsSelectable),
        what + QStringLiteral(": the row under it can be chosen"), __LINE__);
  checkColour(combo, dark, what, __LINE__);

  // The list as opening it lays it out.
  QWidget* container = combo.view()->parentWidget();
  check(container != nullptr, what + QStringLiteral(": the list has its window"), __LINE__);
  if (container == nullptr) {
    return;
  }
  container->resize(420, 320);
  if (container->layout() != nullptr) {
    container->layout()->activate();
  }
  checkDrawn(combo.view(), heading, combo.model()->index(2, 0), what, __LINE__);

  // The other theme, the list as it was made. Qt posts the change to a window
  // that was never shown: it is delivered here, as the event loop does before
  // the list is painted again.
  QApplication::setPalette(themePalette(!dark));
  QCoreApplication::sendPostedEvents(nullptr, QEvent::ApplicationPaletteChange);
  const QString switched = what + QStringLiteral(" and then the other");
  check(combo.view()->palette().color(QPalette::Active, QPalette::Base) ==
            themePalette(!dark).color(QPalette::Active, QPalette::Base),
        switched + QStringLiteral(": the list has the other theme's ground"), __LINE__);
  checkColour(combo, !dark, switched, __LINE__);
  checkDrawn(combo.view(), heading, combo.model()->index(2, 0), switched, __LINE__);
}

void searchablePickerTests(bool dark) {
  const QString what = QStringLiteral("the searchable picker, %1").arg(themeName(dark));
  QApplication::setPalette(themePalette(dark));
  QWidget host;
  host.resize(240, 120);
  const QVector<PickerEntry> entries = {
      {QStringLiteral("a"), QStringLiteral("PLA Basic"), QStringLiteral("This design"), QImage(), QString()},
      {QStringLiteral("b"), QStringLiteral("PETG"), QStringLiteral("My library"), QImage(), QString()},
      {QStringLiteral("c"), QStringLiteral("ABS"), QStringLiteral("My library"), QImage(), QString()}};
  // "PLA Basic" is the current, highlighted row; the rows measured are the
  // second section's.
  LibraryPicker* picker = LibraryPicker::open(&host, QStringLiteral("Material Picker"),
                                              QStringLiteral("Material picker"), entries, QStringLiteral("a"),
                                              QPoint(40, 40), [](const QString&) {});
  auto* list = picker != nullptr ? picker->findChild<QListWidget*>(QStringLiteral("libraryPickerList")) : nullptr;
  check(list != nullptr && list->count() == 5, what + QStringLiteral(": two headings and three entries"), __LINE__);
  if (list != nullptr && list->count() == 5) {
    // The heading's font is its own (bold), the entries' the list's.
    list->setFont(largeFont());
    QFont bold = largeFont();
    bold.setBold(true);
    list->item(2)->setFont(bold);
    check(!list->item(2)->flags().testFlag(Qt::ItemIsSelectable), what + QStringLiteral(": a heading cannot be chosen"),
          __LINE__);
    checkDrawn(list, list->indexFromItem(list->item(2)), list->indexFromItem(list->item(3)), what, __LINE__);
  }
  delete picker;
}

} // namespace

int pickerHeadingContrastTests() {
  const QPalette before = QApplication::palette();
  for (const bool dark : {false, true}) {
    dropDownTests(dark, true);
    dropDownTests(dark, false);
    searchablePickerTests(dark);
  }
  QApplication::setPalette(before);
  return failures;
}
MITCAD_UNIT_TEST(pickerHeadingContrastTests);
