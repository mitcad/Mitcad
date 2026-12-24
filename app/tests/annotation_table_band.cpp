// SPDX-License-Identifier: MIT
// The Annotations window's selected row (mitcad#5620,
// framework/BandTable.hpp, docs/ui-conventions.md, States): its table as
// the window builds it (eight columns, whole rows selected, the Color
// cell's swatch, the Shown column's check box), on MitCad's light and dark
// palettes with the palette's highlight pure red and its highlighted text
// pure green:
//   1. a selected row under Qt's portable style: no pixel in those
//      colours, the band inset from the viewport's edge and the accent's,
//      no band on a row that is not selected; a plain table of the same
//      rows shows the red, which proves the check sees it;
//   2. the Auto swatch on that selected row (mitcad#5603) reads as a split
//      swatch: both inks drawn as they are (not tinted as a selected
//      icon), and its frame at least 3:1 on the band;
//   3. the same under a style that fills a selected cell and colours its
//      text in colours of its own, not the palette's: none of them shows,
//      the band does, and the row's text reads on it at least 3:1;
//   4. the same table focused, on a style that frames the current cell
//      square in pure red (mitcad#5691, after mitcad#5611's item 9 of
//      control_contrast and part_grid_look), its current cell the Shown
//      column's check box: with nothing selected, no red pixel and no band
//      or fill across the row; with the row selected, no red pixel and the
//      row is the band. A plain table of the same rows shows the red frame,
//      which proves the check sees it;
//   5. Space on that table (mitcad#5853): the window's action runs once in
//      every column, with one row and with several selected, and ticks no
//      box itself; not again while the key is held, not with Ctrl; with
//      nothing selected it selects the current row only; a cell being
//      edited takes its Space as text. A plain table's Space unticks the
//      current Shown box, which proves the check sees it.
// The run's style and palette are put back.
#include "UnitTests.hpp"

#include <algorithm>
#include <cstdio>
#include <cstdlib>
#include <initializer_list>
#include <memory>

#include <QAbstractItemView>
#include <QApplication>
#include <QColor>
#include <QHeaderView>
#include <QImage>
#include <QItemSelectionModel>
#include <QJsonObject>
#include <QKeyEvent>
#include <QLineEdit>
#include <QPainter>
#include <QPalette>
#include <QProxyStyle>
#include <QRect>
#include <QString>
#include <QStringList>
#include <QStyle>
#include <QStyleFactory>
#include <QStyleOption>
#include <QTableWidget>
#include <QTableWidgetItem>

#include "framework/BandTable.hpp"
#include "framework/IconSizeStyle.hpp"
#include "framework/Theme.hpp"
#include "framework/WindowStyle.hpp"
#include "view/AnnotationColourCell.hpp"

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line, const QString& detail) {
  if (!condition) {
    std::fprintf(stderr, "annotation_table_band.cpp:%d: check failed: %s (%s)\n", line, expression,
                 qPrintable(detail));
    ++failures;
  }
}

#define CHECK(expr, detail) check((expr), #expr, __LINE__, (detail))

const QColor kSystemHighlight(255, 0, 0);
const QColor kSystemHighlightedText(0, 255, 0);

enum Column { kName, kKind, kValue, kTolerance, kText, kColour, kGroup, kShown, kColumns };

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

// The pixels of `rect` (clipped to the image) within 4 of `colour`.
int countNear(const QImage& image, const QRect& rect, const QColor& colour) {
  const QRect area = rect.intersected(image.rect());
  int count = 0;
  for (int y = area.top(); y <= area.bottom(); ++y) {
    for (int x = area.left(); x <= area.right(); ++x) {
      if (distance(image.pixelColor(x, y), colour) <= 4) {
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

QTableWidgetItem* cell(const QString& text) {
  auto* item = new QTableWidgetItem(text);
  item->setFlags(Qt::ItemIsEnabled | Qt::ItemIsSelectable);
  return item;
}

// The rows as AnnotationsWindow::fill builds them (three dimensions, the
// second one's colour Auto), the second row selected and current; its
// Color cell is returned.
QTableWidgetItem* fill(QTableWidget& table) {
  table.setHorizontalHeaderLabels({QStringLiteral("Name"), QStringLiteral("Kind"), QStringLiteral("Value"),
                                   QStringLiteral("Tolerance"), QStringLiteral("Text"), QStringLiteral("Color"),
                                   QStringLiteral("Group"), QStringLiteral("Shown")});
  table.setSelectionBehavior(QAbstractItemView::SelectRows);
  table.setSelectionMode(QAbstractItemView::ExtendedSelection);
  table.setEditTriggers(QAbstractItemView::NoEditTriggers);
  table.verticalHeader()->hide();
  table.horizontalHeader()->setStretchLastSection(false);
  table.horizontalHeader()->setSectionResizeMode(QHeaderView::ResizeToContents);
  table.horizontalHeader()->setSectionResizeMode(kText, QHeaderView::Stretch);
  table.resize(720, 160);
  const QStringList names{QStringLiteral("Length1"), QStringLiteral("Offset1"), QStringLiteral("Angle1")};
  const QStringList colours{QStringLiteral("#d03030"), QString(), QStringLiteral("#3070d0")};
  QTableWidgetItem* chosen = nullptr;
  for (int row = 0; row < 3; ++row) {
    table.insertRow(row);
    table.setItem(row, kName, cell(names.at(row)));
    table.setItem(row, kKind, cell(QStringLiteral("Distance")));
    table.setItem(row, kValue, cell(QStringLiteral("25 mm")));
    table.setItem(row, kTolerance, cell(QString()));
    table.setItem(row, kText, cell(QString()));
    QTableWidgetItem* colourItem = cell(QString());
    const QJsonObject annotation{{QStringLiteral("name"), names.at(row)},
                                 {QStringLiteral("kind"), QStringLiteral("distance")},
                                 {QStringLiteral("color"), colours.at(row)}};
    mitcad::setAnnotationColourCell(*colourItem, annotation, table.palette());
    table.setItem(row, kColour, colourItem);
    table.setItem(row, kGroup, cell(QString()));
    auto* shownItem = new QTableWidgetItem;
    shownItem->setFlags(Qt::ItemIsEnabled | Qt::ItemIsSelectable | Qt::ItemIsUserCheckable);
    shownItem->setCheckState(Qt::Checked);
    table.setItem(row, kShown, shownItem);
    if (row == 1) {
      chosen = colourItem;
    }
  }
  table.setCurrentCell(1, kName);
  table.selectRow(1);
  return chosen;
}

// The viewport's picture: the whole table grabbed (its pending resize lays
// out the viewport), then the viewport's part of it.
QImage viewportImage(QTableWidget& table) {
  const QImage whole = table.grab().toImage();
  return whole.isNull() ? QImage() : whole.copy(table.viewport()->geometry());
}

// A point inside the band of `row`, near the columns' right end (the
// Shown column has its check box at its left).
QColor bandInside(const QImage& image, const QTableWidget& table, int row) {
  const int right = std::min(image.width(), table.horizontalHeader()->length()) - 6;
  const int mid = table.rowViewportPosition(row) + table.rowHeight(row) / 2;
  return image.pixelColor(std::max(0, right), std::clamp(mid, 0, image.height() - 1));
}

QPalette redPalette(bool dark) {
  QPalette palette = mitcad::themePalette(dark);
  for (const QPalette::ColorGroup group : {QPalette::Active, QPalette::Inactive}) {
    palette.setColor(group, QPalette::Highlight, kSystemHighlight);
    palette.setColor(group, QPalette::HighlightedText, kSystemHighlightedText);
  }
  return palette;
}

// Items 1 and 2: the portable style.
void portableTests(bool dark) {
  const QPalette palette = redPalette(dark);
  QApplication::setPalette(palette);
  const QString name = QStringLiteral("%1 Annotations table").arg(dark ? QStringLiteral("dark") : QStringLiteral("light"));
  mitcad::BandTableWidget table(0, kColumns);
  const QTableWidgetItem* colourItem = fill(table);
  const QImage image = viewportImage(table);
  CHECK(!image.isNull(), name);
  if (image.isNull() || colourItem == nullptr) {
    return;
  }
  CHECK(systemColoured(image) == 0,
        name + QStringLiteral(": %1 pixel(s) in the style's highlight colours").arg(systemColoured(image)));
  // The band across the selected row: the viewport's edge is the cells'
  // base, inside is the accent's blue; the row above has none.
  const int mid = table.rowViewportPosition(1) + table.rowHeight(1) / 2;
  const QColor edge = image.pixelColor(0, std::clamp(mid, 0, image.height() - 1));
  const QColor inside = bandInside(image, table, 1);
  const QColor above = bandInside(image, table, 0);
  CHECK(distance(edge, palette.color(QPalette::Base)) <= 2,
        name + QStringLiteral(": the band reaches the edge (%1)").arg(edge.name()));
  CHECK(distance(inside, edge) > 8, name + QStringLiteral(": no band (%1 on %2)").arg(inside.name(), edge.name()));
  CHECK(inside.blue() > inside.red(), name + QStringLiteral(": the band %1 is not the accent's").arg(inside.name()));
  CHECK(distance(above, palette.color(QPalette::Base)) <= 2,
        name + QStringLiteral(": a row not selected is %1").arg(above.name()));
  // The Auto swatch on the band: both inks as they are, the frame reading.
  const mitcad::AnnotationAutoSwatchColours swatch =
      mitcad::annotationAutoSwatchColours(palette.color(QPalette::Base));
  const QRect colourRect = table.visualItemRect(colourItem);
  CHECK(countNear(image, colourRect, swatch.dark) >= 12,
        name + QStringLiteral(": the Auto swatch's dark ink %1 is missing").arg(swatch.dark.name()));
  CHECK(countNear(image, colourRect, swatch.light) >= 12,
        name + QStringLiteral(": the Auto swatch's light ink %1 is missing").arg(swatch.light.name()));
  CHECK(countNear(image, colourRect, swatch.frame) >= 12,
        name + QStringLiteral(": the Auto swatch's frame %1 is missing").arg(swatch.frame.name()));
  CHECK(mitcad::contrastRatio(swatch.frame, inside) >= 3.0,
        name + QStringLiteral(": the Auto swatch's frame %1 reads %2:1 on the band %3")
                   .arg(swatch.frame.name())
                   .arg(mitcad::contrastRatio(swatch.frame, inside), 0, 'f', 2)
                   .arg(inside.name()));
  // A plain table of the same rows: the style's square band in the
  // highlight, what the check finds.
  QTableWidget plain(0, kColumns);
  fill(plain);
  const QImage plainImage = viewportImage(plain);
  CHECK(!plainImage.isNull() && systemColoured(plainImage) > 0, name + QStringLiteral(": no highlight to find"));
}

// Item 3: a style with its own selection colours.
void ownSelectionTests(bool dark, const QString& portable) {
  const QPalette palette = redPalette(dark);
  QApplication::setPalette(palette);
  const QString name = QStringLiteral("%1 Annotations table on a style with its own selection")
                           .arg(dark ? QStringLiteral("dark") : QStringLiteral("light"));
  OwnSelectionStyle style(QStyleFactory::create(portable));
  mitcad::BandTableWidget table(0, kColumns);
  table.setStyle(&style);
  fill(table);
  const QImage image = viewportImage(table);
  CHECK(!image.isNull(), name);
  if (image.isNull()) {
    return;
  }
  CHECK(systemColoured(image) == 0,
        name + QStringLiteral(": %1 pixel(s) in the style's own selection colours").arg(systemColoured(image)));
  const QColor inside = bandInside(image, table, 1);
  CHECK(inside.blue() > inside.red(), name + QStringLiteral(": the band %1 is not the accent's").arg(inside.name()));
  // The row's text: its darkest or lightest pixel against the band.
  const int top = std::max(0, table.rowViewportPosition(1));
  const int bottom = std::min(image.height() - 1, table.rowViewportPosition(1) + table.rowHeight(1) - 1);
  const int right = std::min(image.width(), table.columnViewportPosition(kValue) + table.columnWidth(kValue));
  double best = 1.0;
  for (int y = top; y <= bottom; ++y) {
    for (int x = 0; x < right; ++x) {
      best = std::max(best, mitcad::contrastRatio(image.pixelColor(x, y), inside));
    }
  }
  CHECK(best >= 3.0, name + QStringLiteral(": the text reads %1:1 on the band %2").arg(best, 0, 'f', 2).arg(inside.name()));
}

// Item 4: a style that frames the current cell square in the highlight's
// pure red, as a platform style marks a table's current cell (mitcad#5691).
class FocusFrameStyle : public QProxyStyle {
public:
  using QProxyStyle::QProxyStyle;

  void drawPrimitive(PrimitiveElement element, const QStyleOption* option, QPainter* painter,
                     const QWidget* widget) const override {
    if (element == PE_FrameFocusRect) {
      painter->save();
      painter->setPen(kSystemHighlight);
      painter->setBrush(Qt::NoBrush);
      painter->drawRect(option->rect.adjusted(0, 0, -1, -1));
      painter->restore();
      return;
    }
    QProxyStyle::drawPrimitive(element, option, painter, widget);
  }
};

// The table filled as the window fills it, focused, its current cell the
// second row's Shown box, that row selected or nothing selected; the
// viewport's picture, null when the table took no focus.
QImage currentCellImage(QTableWidget& table, QStyle* style, bool selected, const QString& name) {
  table.setStyle(style);
  fill(table);
  table.show();
  table.activateWindow();
  QApplication::processEvents();
  table.setFocus(Qt::OtherFocusReason);
  QApplication::processEvents();
  if (selected) {
    table.setCurrentCell(1, kShown);
    table.selectRow(1);
  } else {
    table.clearSelection();
    table.setCurrentCell(1, kShown, QItemSelectionModel::NoUpdate);
  }
  CHECK(table.hasFocus(), name + QStringLiteral(": no focus, so no current-cell mark to check"));
  if (!table.hasFocus()) {
    return QImage();
  }
  return viewportImage(table);
}

void currentCellTests(bool dark, const QString& portable) {
  const QPalette palette = redPalette(dark);
  QApplication::setPalette(palette);
  const QString theme = dark ? QStringLiteral("dark") : QStringLiteral("light");
  FocusFrameStyle style(QStyleFactory::create(portable));
  for (const bool selected : {false, true}) {
    const QString name = QStringLiteral("%1 Annotations table with the Shown box current, %2")
                             .arg(theme, selected ? QStringLiteral("its row selected") : QStringLiteral("nothing selected"));
    mitcad::BandTableWidget table(0, kColumns);
    const QImage image = currentCellImage(table, &style, selected, name);
    CHECK(!image.isNull(), name);
    if (image.isNull()) {
      continue;
    }
    CHECK(systemColoured(image) == 0,
          name + QStringLiteral(": %1 pixel(s) in the style's highlight or focus frame colours")
                     .arg(systemColoured(image)));
    const QColor base = palette.color(QPalette::Base);
    const int mid = table.rowViewportPosition(1) + table.rowHeight(1) / 2;
    const QColor edge = image.pixelColor(0, std::clamp(mid, 0, image.height() - 1));
    const QColor inside = bandInside(image, table, 1);
    CHECK(distance(edge, base) <= 2, name + QStringLiteral(": the row reaches the edge (%1)").arg(edge.name()));
    if (selected) {
      CHECK(distance(inside, base) > 8, name + QStringLiteral(": no band (%1 on %2)").arg(inside.name(), base.name()));
      CHECK(inside.blue() > inside.red(), name + QStringLiteral(": the band %1 is not the accent's").arg(inside.name()));
    } else {
      CHECK(distance(inside, base) <= 2, name + QStringLiteral(": %1 across the current row").arg(inside.name()));
    }
    // A plain table of the same rows: the style's square frame of the
    // current cell, what the check finds.
    QTableWidget plain(0, kColumns);
    const QImage plainImage = currentCellImage(plain, &style, selected, name + QStringLiteral(", plain table"));
    CHECK(!plainImage.isNull() && systemColoured(plainImage) > 0, name + QStringLiteral(": no focus frame to find"));
  }
}

// Item 5: Space.
void pressSpace(QWidget& target, Qt::KeyboardModifiers modifiers = Qt::NoModifier, bool held = false) {
  QKeyEvent press(QEvent::KeyPress, Qt::Key_Space, modifiers, QStringLiteral(" "), held);
  QApplication::sendEvent(&target, &press);
}

// The Shown boxes ticked: all three as `fill` leaves them.
int shownTicked(const QTableWidget& table) {
  int ticked = 0;
  for (int row = 0; row < table.rowCount(); ++row) {
    ticked += table.item(row, kShown)->checkState() == Qt::Checked ? 1 : 0;
  }
  return ticked;
}

void spaceTests() {
  const auto selectedRows = [](const QTableWidget& table) {
    return static_cast<int>(table.selectionModel()->selectedRows(kName).size());
  };
  int calls = 0;
  mitcad::BandTableWidget table(0, kColumns);
  table.setSpaceAction([&calls] { ++calls; });
  fill(table);
  for (int column = 0; column < kColumns; ++column) {
    for (const int rows : {1, 2}) {
      const QString name = QStringLiteral("Space in column %1, %2 row(s) selected").arg(column).arg(rows);
      table.setCurrentCell(1, column);
      if (rows == 2) {
        table.selectionModel()->select(table.model()->index(2, kName),
                                       QItemSelectionModel::Select | QItemSelectionModel::Rows);
      }
      calls = 0;
      pressSpace(table);
      CHECK(calls == 1, name + QStringLiteral(": %1 call(s)").arg(calls));
      CHECK(selectedRows(table) == rows, name + QStringLiteral(": %1 row(s) after").arg(selectedRows(table)));
      CHECK(shownTicked(table) == 3, name + QStringLiteral(": %1 box(es) ticked").arg(shownTicked(table)));
    }
  }
  table.setCurrentCell(1, kName);
  calls = 0;
  pressSpace(table, Qt::NoModifier, true);
  CHECK(calls == 0, QStringLiteral("Space held"));
  pressSpace(table, Qt::ControlModifier);
  CHECK(calls == 0, QStringLiteral("Ctrl+Space"));
  // Nothing selected, the current cell the Shown box: its row selected,
  // nothing changed yet.
  table.clearSelection();
  table.setCurrentCell(1, kShown, QItemSelectionModel::NoUpdate);
  pressSpace(table);
  CHECK(calls == 0 && shownTicked(table) == 3, QStringLiteral("Space with nothing selected changes nothing"));
  CHECK(selectedRows(table) == 1 && table.selectionModel()->isRowSelected(1),
        QStringLiteral("Space with nothing selected selects the current row"));
  // A cell being edited.
  table.show();
  QTableWidgetItem* edited = table.item(1, kText);
  edited->setFlags(edited->flags() | Qt::ItemIsEditable);
  table.setCurrentItem(edited);
  table.editItem(edited);
  auto* editor = table.viewport()->findChild<QLineEdit*>();
  CHECK(editor != nullptr, QStringLiteral("no editor in the cell"));
  if (editor != nullptr) {
    pressSpace(*editor);
    CHECK(editor->text() == QStringLiteral(" "), QStringLiteral("the editor reads \"%1\"").arg(editor->text()));
    CHECK(calls == 0, QStringLiteral("Space in a cell being edited"));
  }
  QTableWidget plain(0, kColumns);
  fill(plain);
  plain.setCurrentCell(1, kShown);
  pressSpace(plain);
  CHECK(shownTicked(plain) == 2, QStringLiteral("a plain table's Space changes no box to find"));
}

} // namespace

int annotationTableBandTests() {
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
    currentCellTests(dark, portable);
  }
  spaceTests();
  QApplication::setStyle(keptStyle);
  QApplication::setPalette(keptPalette);
  return failures;
}

MITCAD_UNIT_TEST(annotationTableBandTests);
