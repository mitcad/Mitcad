// SPDX-License-Identifier: MIT
// Measure's History list's selected and hovered rows (mitcad#5668,
// docs/ui-conventions.md, Corners): a list set up as MeasureHistoryView
// sets up its rows (stylePanelListRows), on MitCad's light and dark palettes
// with the palette's highlight pure red and its highlighted text pure green,
// under Qt's portable style:
//   1. the selected row is the accent's band, inset from the viewport's
//      sides (panel::kRowInset) and rounded at panel::kRowRadius: its
//      corners show the list's Base, its middle the accent's blue, the
//      viewport's edge beside it the Base; nothing in the style's highlight
//      colours; the row's text keeps its colour; a plain list of the same
//      rows shows the style's square red band, which proves the check sees
//      it;
//   2. a hovered row that is not selected is a band of the same place and
//      radius in HoverFill;
//   3. the rows keep the style's height (the History sizes itself by it).
// The run's style and palette are put back.
#include "UnitTests.hpp"

#include <algorithm>
#include <cstdio>
#include <cstdlib>
#include <initializer_list>
#include <memory>
#include <utility>

#include <QAbstractItemView>
#include <QApplication>
#include <QColor>
#include <QImage>
#include <QListWidget>
#include <QListWidgetItem>
#include <QModelIndex>
#include <QPainter>
#include <QPalette>
#include <QRect>
#include <QString>
#include <QStringList>
#include <QStyle>
#include <QStyleFactory>
#include <QStyleOptionViewItem>
#include <QStyledItemDelegate>

#include "framework/IconSizeStyle.hpp"
#include "framework/Theme.hpp"
#include "framework/WindowStyle.hpp"

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line, const QString& detail) {
  if (!condition) {
    std::fprintf(stderr, "measure_history_band.cpp:%d: check failed: %s (%s)\n", line, expression,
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

QPalette redPalette(bool dark) {
  QPalette palette = mitcad::themePalette(dark);
  for (const QPalette::ColorGroup group : {QPalette::Active, QPalette::Inactive}) {
    palette.setColor(group, QPalette::Highlight, kSystemHighlight);
    palette.setColor(group, QPalette::HighlightedText, kSystemHighlightedText);
  }
  return palette;
}

// The History's rows as MeasureHistoryView builds them (one line a row,
// single selection, no keyboard focus), the second row selected.
void fill(QListWidget& list) {
  list.setSelectionMode(QAbstractItemView::SingleSelection);
  list.setWordWrap(false);
  list.setTextElideMode(Qt::ElideRight);
  list.setHorizontalScrollBarPolicy(Qt::ScrollBarAlwaysOff);
  list.setFocusPolicy(Qt::NoFocus);
  list.resize(260, 140);
  const QStringList rows{QStringLiteral("3.  6.843 mm   Face ↔ Face"), QStringLiteral("2.  40 mm   Edge ↔ Face"),
                         QStringLiteral("1.  90°   Edge ↔ Edge")};
  for (const QString& row : rows) {
    new QListWidgetItem(row, &list);
  }
  list.setCurrentRow(1);
}

// The viewport's picture: the whole list grabbed, then the viewport's part.
QImage viewportImage(QListWidget& list) {
  const QImage whole = list.grab().toImage();
  return whole.isNull() ? QImage() : whole.copy(list.viewport()->geometry());
}

QColor pixel(const QImage& image, int x, int y) {
  return image.pixelColor(std::clamp(x, 0, image.width() - 1), std::clamp(y, 0, image.height() - 1));
}

// Item 1 and 3: the selected row's band, and the row's height.
void selectedTests(bool dark) {
  const QPalette palette = redPalette(dark);
  QApplication::setPalette(palette);
  const QString name = QStringLiteral("%1 Measure History").arg(dark ? QStringLiteral("dark") : QStringLiteral("light"));
  QListWidget list;
  mitcad::stylePanelListRows(&list);
  fill(list);
  const QImage image = viewportImage(list);
  CHECK(!image.isNull(), name);
  if (image.isNull()) {
    return;
  }
  const QColor base = list.palette().color(QPalette::Base);
  CHECK(systemColoured(image) == 0,
        name + QStringLiteral(": %1 pixel(s) in the style's highlight colours").arg(systemColoured(image)));
  const QRect row = list.visualItemRect(list.item(1));
  const int width = list.viewport()->width();
  const int inset = mitcad::panel::kRowInset;
  const int mid = row.center().y();
  const QColor inside = pixel(image, width - inset - 4, mid);
  CHECK(distance(inside, base) > 8, name + QStringLiteral(": no band (%1 on %2)").arg(inside.name(), base.name()));
  CHECK(inside.blue() > inside.red(), name + QStringLiteral(": the band %1 is not the accent's").arg(inside.name()));
  // Inset: the viewport's edges beside the band are the Base.
  for (const int x : {0, width - 1}) {
    const QColor edge = pixel(image, x, mid);
    CHECK(distance(edge, base) <= 2, name + QStringLiteral(": the band reaches the edge at %1 (%2)").arg(x).arg(edge.name()));
  }
  // Rounded: the band's four corner pixels are outside its rounded shape,
  // while the band's straight edges a radius away from them are the band.
  const int top = row.top() + 1;
  const int bottom = row.bottom() - 1;
  const int left = inset;
  const int right = width - inset - 1;
  const int radius = mitcad::panel::kRowRadius;
  for (const auto& [x, y] : {std::pair{left, top}, std::pair{right, top}, std::pair{left, bottom}, std::pair{right, bottom}}) {
    const QColor corner = pixel(image, x, y);
    CHECK(distance(corner, base) <= 6,
          name + QStringLiteral(": the band's corner at %1,%2 is square (%3)").arg(x).arg(y).arg(corner.name()));
  }
  for (const int x : {left + radius + 1, right - radius - 1}) {
    const QColor straight = pixel(image, x, top);
    CHECK(distance(straight, inside) <= 6,
          name + QStringLiteral(": the band's top edge at %1 is %2, not the band's %3").arg(x).arg(straight.name(), inside.name()));
  }
  // The rows not selected show no band.
  const QColor other = pixel(image, width - inset - 4, list.visualItemRect(list.item(0)).center().y());
  CHECK(distance(other, base) <= 2, name + QStringLiteral(": a row not selected is %1").arg(other.name()));
  // The style's own row height.
  QStyleOptionViewItem option;
  option.initFrom(&list);
  option.widget = &list;
  const QModelIndex index = list.model()->index(1, 0);
  CHECK(list.itemDelegate()->sizeHint(option, index).height() == QStyledItemDelegate().sizeHint(option, index).height(),
        name + QStringLiteral(": the row's height is not the style's"));

  // A plain list of the same rows: the style's square band in the
  // highlight, at the corner the styled list leaves Base: what the check
  // finds.
  QListWidget plain;
  fill(plain);
  const QImage plainImage = viewportImage(plain);
  CHECK(!plainImage.isNull() && systemColoured(plainImage) > 0, name + QStringLiteral(": no highlight to find"));
  if (!plainImage.isNull()) {
    const QRect plainRow = plain.visualItemRect(plain.item(1));
    const QColor corner = pixel(plainImage, left, plainRow.top() + 1);
    CHECK(distance(corner, kSystemHighlight) <= 24,
          name + QStringLiteral(": the plain list's corner is %1, not the style's square band").arg(corner.name()));
  }
}

// Item 2: a hovered row, painted by the list's delegate as the view paints
// it, over the list's Base.
void hoverTests(bool dark) {
  const QPalette palette = redPalette(dark);
  QApplication::setPalette(palette);
  const QString name =
      QStringLiteral("%1 Measure History hover").arg(dark ? QStringLiteral("dark") : QStringLiteral("light"));
  QListWidget list;
  mitcad::stylePanelListRows(&list);
  fill(list);
  // Laid out first, as the selected rows' picture is: a list never shown
  // keeps its viewport's first width until something lays it out, which
  // the row's painting itself did (a band 258 px wide, sampled at 632).
  const QImage laidOut = viewportImage(list);
  CHECK(!laidOut.isNull(), name);
  const QColor base = list.palette().color(QPalette::Base);
  const int width = list.viewport()->width();
  const int height = std::max(list.visualItemRect(list.item(2)).height(), list.sizeHintForRow(2));
  QImage image(width, height, QImage::Format_ARGB32_Premultiplied);
  image.fill(base);
  QStyleOptionViewItem option;
  option.initFrom(&list);
  option.state = QStyle::State_Enabled | QStyle::State_Active | QStyle::State_MouseOver;
  option.rect = QRect(0, 0, width, height);
  option.widget = &list;
  QPainter painter(&image);
  list.itemDelegate()->paint(&painter, option, list.model()->index(2, 0));
  painter.end();
  const int inset = mitcad::panel::kRowInset;
  const QColor hover = mitcad::themeColor(mitcad::ColorRole::HoverFill, list.palette());
  const QColor inside = pixel(image, width - inset - 4, height / 2);
  QStringList across;
  for (int x = 0; x < width; x += std::max(1, width / 16)) {
    across << QStringLiteral("%1:%2").arg(x).arg(pixel(image, x, height / 2).name());
  }
  CHECK(distance(inside, hover) <= 2,
        name + QStringLiteral(": the hovered row is %1, not %2 (viewport %3x%4, row %5 px, base %6; across: %7)")
                   .arg(inside.name(), hover.name())
                   .arg(width)
                   .arg(list.viewport()->height())
                   .arg(height)
                   .arg(base.name(), across.join(QLatin1Char(' '))));
  for (const auto& [x, y] : {std::pair{inset, 1}, std::pair{width - inset - 1, 1}, std::pair{inset, height - 2},
                             std::pair{width - inset - 1, height - 2}}) {
    const QColor corner = pixel(image, x, y);
    CHECK(distance(corner, base) <= 6,
          name + QStringLiteral(": the hover band's corner at %1,%2 is square (%3)").arg(x).arg(y).arg(corner.name()));
  }
  CHECK(distance(pixel(image, 0, height / 2), base) <= 2, name + QStringLiteral(": the hover band reaches the edge"));
  CHECK(systemColoured(image) == 0, name + QStringLiteral(": the style's highlight colours"));
}

} // namespace

int measureHistoryBandTests() {
  const QString keptStyle = mitcad::applicationStyleKey();
  const QPalette keptPalette = QApplication::palette();
  const QString portable = fusionKey();
  CHECK(!portable.isEmpty(), QStringLiteral("Qt's portable style"));
  if (portable.isEmpty()) {
    return failures;
  }
  CHECK(mitcad::setApplicationStyle(portable), portable);
  for (const bool dark : {false, true}) {
    selectedTests(dark);
    hoverTests(dark);
  }
  QApplication::setStyle(keptStyle);
  QApplication::setPalette(keptPalette);
  return failures;
}

MITCAD_UNIT_TEST(measureHistoryBandTests);
