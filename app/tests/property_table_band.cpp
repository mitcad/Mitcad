// SPDX-License-Identifier: MIT
// The Property Sets window's selected row (mitcad#5606,
// browser/PropertyTable.hpp, docs/ui-conventions.md, States): the table as
// the window builds it (a level's row and a set's row spanned, a property's
// row of four cells, alternating rows), on MitCad's light and dark palettes
// with the palette's highlight pure red and its highlighted text pure green:
//   1. a selected level, set and property row under Qt's portable style:
//      no pixel in those colours, the band inset from the viewport's edges
//      and the accent's; a plain tree of the same rows shows the red, which
//      proves the check sees it;
//   2. the same under a style that fills a selected cell and colours its
//      text in colours of its own, not the palette's: none of them shows,
//      the band does, and the row's text reads on it at least 3:1; a plain
//      tree on that style shows its colours.
// The run's style and palette are put back.
#include "UnitTests.hpp"

#include <algorithm>
#include <cstdio>
#include <cstdlib>
#include <memory>

#include <QApplication>
#include <QColor>
#include <QFont>
#include <QImage>
#include <QPainter>
#include <QPalette>
#include <QProxyStyle>
#include <QRect>
#include <QString>
#include <QStringList>
#include <QStyle>
#include <QStyleFactory>
#include <QStyleOption>
#include <QTreeWidget>
#include <QTreeWidgetItem>

#include "browser/PropertyTable.hpp"
#include "framework/IconSizeStyle.hpp"
#include "framework/Theme.hpp"
#include "framework/WindowStyle.hpp"

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line, const QString& detail) {
  if (!condition) {
    std::fprintf(stderr, "property_table_band.cpp:%d: check failed: %s (%s)\n", line, expression,
                 qPrintable(detail));
    ++failures;
  }
}

#define CHECK(expr, detail) check((expr), #expr, __LINE__, (detail))

const QColor kSystemHighlight(255, 0, 0);
const QColor kSystemHighlightedText(0, 255, 0);

int distance(const QColor& a, const QColor& b) {
  return std::max({std::abs(a.red() - b.red()), std::abs(a.green() - b.green()), std::abs(a.blue() - b.blue())});
}

QString fusionKey() {
  const QStringList keys = QStyleFactory::keys();
  for (const QString& key : keys) {
    const std::unique_ptr<QStyle> style(QStyleFactory::create(key));
    if (style != nullptr && qstrcmp(style->metaObject()->className(), "QFusionStyle") == 0) {
      return key;
    }
  }
  return QString();
}

int systemColoured(const QImage& image) {
  int count = 0;
  for (int y = 0; y < image.height(); ++y) {
    for (int x = 0; x < image.width(); ++x) {
      const QColor pixel = image.pixelColor(x, y);
      if (distance(pixel, kSystemHighlight) <= 24 || distance(pixel, kSystemHighlightedText) <= 24) {
        ++count;
      }
    }
  }
  return count;
}

// A style that paints a selected cell's fill and text in colours of its
// own (pure red and green), whatever the palette says.
class OwnSelectionStyle : public QProxyStyle {
public:
  using QProxyStyle::QProxyStyle;

  void drawControl(ControlElement element, const QStyleOption* option, QPainter* painter,
                   const QWidget* widget) const override {
    const auto* cell = qstyleoption_cast<const QStyleOptionViewItem*>(option);
    if (element == CE_ItemViewItem && cell != nullptr && cell->state.testFlag(State_Selected)) {
      painter->save();
      painter->fillRect(cell->rect, kSystemHighlight);
      painter->setPen(kSystemHighlightedText);
      painter->drawText(cell->rect, static_cast<int>(Qt::AlignLeft) | static_cast<int>(Qt::AlignVCenter), cell->text);
      painter->restore();
      return;
    }
    QProxyStyle::drawControl(element, option, painter, widget);
  }
};

enum class Row { Level, Set, Property };

QString rowName(Row row) {
  switch (row) {
  case Row::Level:
    return QStringLiteral("level row");
  case Row::Set:
    return QStringLiteral("set row");
  case Row::Property:
    return QStringLiteral("property row");
  }
  return QString();
}

// The rows as PropertySetsDialog::refresh builds them, the chosen one
// selected and current. No branch arrows: the view draws them with its own
// palette, not the row's option, so the style may give a selected row's
// the highlighted text's colour.
QTreeWidgetItem* fill(QTreeWidget& table, Row chosen) {
  table.setColumnCount(4);
  table.setHeaderLabels({QStringLiteral("Property"), QStringLiteral("Value"), QStringLiteral("Type"),
                         QStringLiteral("Source")});
  table.setSelectionMode(QAbstractItemView::SingleSelection);
  table.setAlternatingRowColors(true);
  table.setUniformRowHeights(true);
  table.setRootIsDecorated(false);
  table.resize(420, 160);
  auto* level = new QTreeWidgetItem(&table, {QStringLiteral("Root")});
  level->setFirstColumnSpanned(true);
  QFont bold = level->font(0);
  bold.setBold(true);
  level->setFont(0, bold);
  auto* set = new QTreeWidgetItem(level, {QStringLiteral("Computed")});
  set->setFirstColumnSpanned(true);
  auto* property = new QTreeWidgetItem(
      set, {QStringLiteral("Area"), QStringLiteral("20600 mm²"), QStringLiteral("Area"), QStringLiteral("Entered")});
  level->setExpanded(true);
  set->setExpanded(true);
  QTreeWidgetItem* item = chosen == Row::Level ? level : chosen == Row::Set ? set : property;
  table.setCurrentItem(item);
  item->setSelected(true);
  return item;
}

// The viewport's picture: the whole table grabbed (its pending resize lays
// out the viewport), then the viewport's part of it.
QImage viewportImage(QTreeWidget& table) {
  const QImage whole = table.grab().toImage();
  return whole.isNull() ? QImage() : whole.copy(table.viewport()->geometry());
}

// The band across the chosen row: the viewport's edge is the row's base
// (or alternate base), inside the band is the accent's blue.
void checkBand(const QImage& image, const QTreeWidget& table, const QTreeWidgetItem* item, const QPalette& palette,
               const QString& name) {
  const QRect rect = table.visualItemRect(item);
  const int mid = rect.center().y();
  const QColor edge = image.pixelColor(0, mid);
  const QColor inside = image.pixelColor(image.width() - 6, mid);
  CHECK(distance(edge, palette.color(QPalette::Base)) <= 2 || distance(edge, palette.color(QPalette::AlternateBase)) <= 2,
        name + QStringLiteral(": the band reaches the edge (%1)").arg(edge.name()));
  CHECK(distance(inside, edge) > 8, name + QStringLiteral(": no band (%1 on %2)").arg(inside.name(), edge.name()));
  CHECK(inside.blue() > inside.red(), name + QStringLiteral(": the band %1 is not the accent's").arg(inside.name()));
}

QPalette redPalette(bool dark) {
  QPalette palette = mitcad::themePalette(dark);
  for (const QPalette::ColorGroup group : {QPalette::Active, QPalette::Inactive}) {
    palette.setColor(group, QPalette::Highlight, kSystemHighlight);
    palette.setColor(group, QPalette::HighlightedText, kSystemHighlightedText);
  }
  return palette;
}

// Item 1: the portable style.
void portableTests(bool dark) {
  const QPalette palette = redPalette(dark);
  QApplication::setPalette(palette);
  const QString theme = dark ? QStringLiteral("dark") : QStringLiteral("light");
  for (const Row row : {Row::Level, Row::Set, Row::Property}) {
    const QString name = QStringLiteral("%1 Property Sets table, %2").arg(theme, rowName(row));
    mitcad::PropertyTable table([](QTreeWidgetItem*, int) {});
    const QTreeWidgetItem* item = fill(table, row);
    const QImage image = viewportImage(table);
    CHECK(!image.isNull(), name);
    if (image.isNull()) {
      continue;
    }
    CHECK(systemColoured(image) == 0,
          name + QStringLiteral(": %1 pixel(s) in the style's highlight colours").arg(systemColoured(image)));
    checkBand(image, table, item, palette, name);
  }
  // A plain tree of the same rows: the style's square band in the
  // highlight, what the check finds.
  QTreeWidget plain;
  fill(plain, Row::Property);
  const QImage image = viewportImage(plain);
  CHECK(!image.isNull() && systemColoured(image) > 0, theme + QStringLiteral(" plain tree: no highlight to find"));
}

// Item 2: a style with its own selection colours.
void ownSelectionTests(bool dark, const QString& portable) {
  const QPalette palette = redPalette(dark);
  QApplication::setPalette(palette);
  const QString theme = dark ? QStringLiteral("dark") : QStringLiteral("light");
  OwnSelectionStyle style(QStyleFactory::create(portable));
  for (const Row row : {Row::Set, Row::Property}) {
    const QString name =
        QStringLiteral("%1 Property Sets table on a style with its own selection, %2").arg(theme, rowName(row));
    mitcad::PropertyTable table([](QTreeWidgetItem*, int) {});
    table.setStyle(&style);
    const QTreeWidgetItem* item = fill(table, row);
    const QImage image = viewportImage(table);
    CHECK(!image.isNull(), name);
    if (image.isNull()) {
      continue;
    }
    CHECK(systemColoured(image) == 0,
          name + QStringLiteral(": %1 pixel(s) in the style's own selection colours").arg(systemColoured(image)));
    const QRect rect = table.visualItemRect(item);
    const QColor inside = image.pixelColor(image.width() - 6, rect.center().y());
    CHECK(inside.blue() > inside.red(), name + QStringLiteral(": the band %1 is not the accent's").arg(inside.name()));
    double best = 1.0;
    for (int y = std::max(0, rect.top()); y <= rect.bottom() && y < image.height(); ++y) {
      for (int x = 0; x < image.width(); ++x) {
        best = std::max(best, mitcad::contrastRatio(image.pixelColor(x, y), inside));
      }
    }
    CHECK(best >= 3.0,
          name + QStringLiteral(": the text reads %1:1 on the band %2").arg(best, 0, 'f', 2).arg(inside.name()));
  }
  // A plain tree on the same style: its own fill, what the check finds.
  QTreeWidget plain;
  plain.setStyle(&style);
  fill(plain, Row::Property);
  CHECK(systemColoured(viewportImage(plain)) > 0,
        theme + QStringLiteral(" plain tree on a style with its own selection: no colours of it to find"));
}

} // namespace

int propertyTableBandTests() {
  const QString keptStyle = mitcad::applicationStyleKey();
  const QPalette keptPalette = QApplication::palette();
  const QString portable = fusionKey();
  CHECK(!portable.isEmpty(), QStringLiteral("Qt's portable style"));
  if (portable.isEmpty()) {
    return failures;
  }
  CHECK(mitcad::setApplicationStyle(portable), portable);
  for (const bool dark : {false, true}) {
    portableTests(dark);
    ownSelectionTests(dark, portable);
  }
  QApplication::setStyle(keptStyle);
  QApplication::setPalette(keptPalette);
  return failures;
}

MITCAD_UNIT_TEST(propertyTableBandTests);
