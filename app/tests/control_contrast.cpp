// SPDX-License-Identifier: MIT
// The contrast of the shared controls under Qt's portable style
// (mitcad#2727, framework/IconSizeStyle.hpp, docs/ui-conventions.md, Colors
// rule 5), with QFusionStyle as the application's style inside
// IconSizeStyle, on MitCad's light and dark palettes and on palettes like
// the macOS system's (a #1e1e1e window with #171717 fields and white
// highlighted text; a #ececec window with white fields):
//   1. a text field's, a spin box's, a text edit's and a plain text edit's
//      frame, drawn whole, at least 3:1 against the field's fill and the
//      window;
//   2. an unchecked radio button's ring and check box's frame at least 3:1
//      against their fill and the window;
//   3. the text on the accent (accentTextColor) at least 4.5:1 on it, where
//      the palette's highlighted text is white;
//   5. no underlined letters on macOS (SH_UnderlineShortcut), the base
//      style's hint elsewhere;
//   6. the primary button (the default one, or the one marked primary)
//      filled with the accent, its text at least 4.5:1 on it; a button
//      marked as not primary keeps the style's look while it is the default;
//   7. a table's selected row (a spanned group row and a row of cells)
//      drawn through paintTableRowBand: no pixel in the palette's highlight
//      or highlighted text colours (pure red and green here), the band
//      inset from the viewport's edges; the same tree without it shows the
//      red, which proves the check sees it.
//   8. the same table's cells painted through TableCellDelegate on a style
//      that fills a selected cell and colours its text in its own colours,
//      not the palette's (mitcad#2955; pure red and green here): none of
//      them shows, the band does and the row's text reads on it at least
//      3:1; the table's plain delegate shows the red.
//   9. the same table (Edit Parameters', mitcad#5611) with its cells
//      painted through TableCellDelegate, on a style that frames the
//      current cell square in pure red, with the palette's highlight pure
//      red: a current spanned group row with nothing selected ("Published")
//      and a current row of cells show no red pixel and no frame or fill
//      across the row; selected, the row is the band with a rounded corner.
//      The table's plain delegate shows the red frame.
// The run's style, palette and Icon size are put back.
#include "UnitTests.hpp"

#include <algorithm>
#include <cstdio>
#include <cstdlib>
#include <initializer_list>
#include <memory>
#include <vector>

#include <QApplication>
#include <QColor>
#include <QImage>
#include <QItemSelectionModel>
#include <QLineEdit>
#include <QPainter>
#include <QPalette>
#include <QPlainTextEdit>
#include <QPoint>
#include <QProxyStyle>
#include <QPushButton>
#include <QSpinBox>
#include <QString>
#include <QStringList>
#include <QStyle>
#include <QStyleFactory>
#include <QStyleOption>
#include <QStyledItemDelegate>
#include <QTextEdit>
#include <QTreeWidget>
#include <QWidget>

#include "framework/IconSizeStyle.hpp"
#include "framework/Theme.hpp"
#include "framework/UiSizes.hpp"
#include "framework/WindowStyle.hpp"

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line, const QString& detail) {
  if (!condition) {
    std::fprintf(stderr, "control_contrast.cpp:%d: check failed: %s (%s)\n", line, expression, qPrintable(detail));
    ++failures;
  }
}

#define CHECK(expr, detail) check((expr), #expr, __LINE__, (detail))

const QColor kSystemHighlight(255, 0, 0);
const QColor kSystemHighlightedText(0, 255, 0);

int distance(const QColor& a, const QColor& b) {
  return std::max({std::abs(a.red() - b.red()), std::abs(a.green() - b.green()), std::abs(a.blue() - b.blue())});
}

QString ratioText(const QColor& a, const QColor& b) {
  return QStringLiteral("%1 on %2, %3:1").arg(a.name(), b.name()).arg(mitcad::contrastRatio(a, b), 0, 'f', 2);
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

struct NamedPalette {
  QString name;
  QPalette palette;
};

// A palette like the macOS system's: its window, fields, buttons and text,
// and its white highlighted text.
QPalette systemLike(bool dark) {
  QPalette palette = mitcad::themePalette(dark);
  const QColor window = dark ? QColor(0x1e, 0x1e, 0x1e) : QColor(0xec, 0xec, 0xec);
  const QColor base = dark ? QColor(0x17, 0x17, 0x17) : QColor(0xff, 0xff, 0xff);
  const QColor button = dark ? QColor(0x32, 0x32, 0x32) : QColor(0xff, 0xff, 0xff);
  const QColor text = dark ? QColor(0xff, 0xff, 0xff) : QColor(0x00, 0x00, 0x00);
  for (const QPalette::ColorGroup group : {QPalette::Active, QPalette::Inactive}) {
    palette.setColor(group, QPalette::Window, window);
    palette.setColor(group, QPalette::Base, base);
    palette.setColor(group, QPalette::Button, button);
    palette.setColor(group, QPalette::Text, text);
    palette.setColor(group, QPalette::WindowText, text);
    palette.setColor(group, QPalette::ButtonText, text);
    palette.setColor(group, QPalette::HighlightedText, QColor(Qt::white));
  }
  return palette;
}

std::vector<NamedPalette> palettes() {
  return {{QStringLiteral("MitCad's dark palette"), mitcad::themePalette(true)},
          {QStringLiteral("MitCad's light palette"), mitcad::themePalette(false)},
          {QStringLiteral("a dark system palette"), systemLike(true)},
          {QStringLiteral("a light system palette"), systemLike(false)}};
}

// Item 1: the frame's pixel at the middle of the left and the top edge
// against the field's fill in its middle and against the window.
void checkFieldFrame(QWidget* field, const QPoint& inside, const QString& what) {
  const QImage image = field->grab().toImage();
  const bool drawn = !image.isNull() && image.width() > 8 && image.height() > 8;
  CHECK(drawn, what);
  if (!drawn) {
    return;
  }
  const QColor fill = image.pixelColor(inside);
  const QColor window = field->palette().color(QPalette::Window);
  for (const QPoint& point : {QPoint(0, image.height() / 2), QPoint(image.width() / 3, 0)}) {
    const QColor edge = image.pixelColor(point);
    CHECK(mitcad::contrastRatio(edge, fill) >= 3.0,
          QStringLiteral("%1 at (%2, %3) on the fill: %4").arg(what).arg(point.x()).arg(point.y()).arg(ratioText(edge, fill)));
    CHECK(mitcad::contrastRatio(edge, window) >= 3.0, QStringLiteral("%1 at (%2, %3) on the window: %4")
                                                         .arg(what)
                                                         .arg(point.x())
                                                         .arg(point.y())
                                                         .arg(ratioText(edge, window)));
  }
}

void fieldTests(const NamedPalette& named) {
  {
    QLineEdit edit;
    edit.resize(160, edit.sizeHint().height());
    checkFieldFrame(&edit, QPoint(80, edit.height() / 2), named.name + QStringLiteral(": text field"));
  }
  {
    QSpinBox spin;
    spin.resize(140, spin.sizeHint().height());
    checkFieldFrame(&spin, QPoint(70, spin.height() / 2), named.name + QStringLiteral(": spin box"));
  }
  {
    QTextEdit text;
    text.resize(160, 80);
    checkFieldFrame(&text, QPoint(80, 40), named.name + QStringLiteral(": text edit"));
  }
  {
    QPlainTextEdit text;
    text.resize(160, 80);
    checkFieldFrame(&text, QPoint(80, 40), named.name + QStringLiteral(": plain text edit"));
  }
}

// Item 2: an indicator drawn by the application's style into a 16 px box
// on the window: its ring at the left edge's middle (the strongest of the
// pixels around it, as an antialiased ring's edge pixel may be only partly
// covered) against its middle and the window.
void checkIndicator(QStyle::PrimitiveElement element, const QPalette& palette, const QString& what) {
  QImage image(16, 16, QImage::Format_ARGB32_Premultiplied);
  const QColor window = palette.color(QPalette::Window);
  image.fill(window);
  QPainter painter(&image);
  QStyleOptionButton option;
  option.rect = image.rect();
  option.palette = palette;
  option.state = QStyle::State_Enabled | QStyle::State_Off;
  QApplication::style()->drawPrimitive(element, &option, &painter, nullptr);
  painter.end();
  const QColor fill = image.pixelColor(8, 8);
  QColor ring = image.pixelColor(0, 8);
  for (int y = 7; y <= 9; ++y) {
    for (int x = 0; x <= 2; ++x) {
      const QColor pixel = image.pixelColor(x, y);
      if (mitcad::contrastRatio(pixel, fill) > mitcad::contrastRatio(ring, fill)) {
        ring = pixel;
      }
    }
  }
  CHECK(mitcad::contrastRatio(ring, fill) >= 3.0, QStringLiteral("%1 on its fill: %2").arg(what, ratioText(ring, fill)));
  CHECK(mitcad::contrastRatio(ring, window) >= 3.0,
        QStringLiteral("%1 on the window: %2").arg(what, ratioText(ring, window)));
}

// Item 6: the button's fill left of its label.
QColor buttonFill(QPushButton* button) {
  button->resize(120, std::max(30, button->sizeHint().height()));
  const QImage image = button->grab().toImage();
  return image.isNull() ? QColor() : image.pixelColor(10, image.height() / 2);
}

void primaryButtonTests(const NamedPalette& named) {
  const QColor accent = mitcad::accentColor(named.palette);
  const QColor accentText = mitcad::accentTextColor(named.palette);
  // Item 3 too: the text on the accent.
  CHECK(mitcad::contrastRatio(accentText, accent) >= 4.5,
        named.name + QStringLiteral(": the text on the accent: ") + ratioText(accentText, accent));
  {
    QPushButton ok(QStringLiteral("OK"));
    ok.setDefault(true);
    const QColor fill = buttonFill(&ok);
    CHECK(distance(fill, accent) <= 8,
          named.name + QStringLiteral(": the default button's fill %1, not the accent %2").arg(fill.name(), accent.name()));
    CHECK(mitcad::contrastRatio(accentText, fill) >= 4.5,
          named.name + QStringLiteral(": the primary button's text: ") + ratioText(accentText, fill));
  }
  {
    QPushButton insert(QStringLiteral("Insert"));
    mitcad::markPrimaryButton(&insert, true);
    const QColor fill = buttonFill(&insert);
    CHECK(distance(fill, accent) <= 8,
          named.name + QStringLiteral(": the marked button's fill %1, not the accent %2").arg(fill.name(), accent.name()));
  }
  {
    QPushButton cancel(QStringLiteral("Cancel"));
    cancel.setDefault(true);
    mitcad::markPrimaryButton(&cancel, false);
    const QColor fill = buttonFill(&cancel);
    CHECK(distance(fill, accent) > 24,
          named.name + QStringLiteral(": a button marked as not primary is filled with the accent %1").arg(fill.name()));
  }
  {
    QPushButton disabled(QStringLiteral("OK"));
    disabled.setDefault(true);
    disabled.setEnabled(false);
    const QColor fill = buttonFill(&disabled);
    CHECK(distance(fill, accent) > 24,
          named.name + QStringLiteral(": a disabled default button is filled with the accent %1").arg(fill.name()));
  }
}

// Item 7: a table whose rows draw the selection as the band.
class BandTable : public QTreeWidget {
public:
  bool banded = true;

protected:
  void drawRow(QPainter* painter, const QStyleOptionViewItem& option, const QModelIndex& index) const override {
    if (!banded) {
      QTreeWidget::drawRow(painter, option, index);
      return;
    }
    QTreeWidget::drawRow(painter, mitcad::paintTableRowBand(painter, this, option, index), index);
  }
};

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

void tableRowTests(bool dark) {
  QPalette palette = mitcad::themePalette(dark);
  for (const QPalette::ColorGroup group : {QPalette::Active, QPalette::Inactive}) {
    palette.setColor(group, QPalette::Highlight, kSystemHighlight);
    palette.setColor(group, QPalette::HighlightedText, kSystemHighlightedText);
  }
  QApplication::setPalette(palette);
  const QString theme = dark ? QStringLiteral("dark") : QStringLiteral("light");
  for (const bool banded : {true, false}) {
    for (const bool groupRow : {true, false}) {
      BandTable table;
      table.banded = banded;
      table.setColumnCount(3);
      table.setHeaderHidden(true);
      // No branch arrows: the view draws them with its own palette, not the
      // row's option, so the style may give a selected row's the
      // highlighted text's colour.
      table.setRootIsDecorated(false);
      table.resize(320, 140);
      auto* group = new QTreeWidgetItem(&table, {QStringLiteral("Dimensions")});
      group->setFirstColumnSpanned(true);
      auto* row = new QTreeWidgetItem(group, {QStringLiteral("Width"), QStringLiteral("40 mm"), QStringLiteral("40")});
      group->setExpanded(true);
      QTreeWidgetItem* chosen = groupRow ? group : row;
      table.setCurrentItem(chosen);
      chosen->setSelected(true);
      // The whole table (its pending resize lays out the viewport), then
      // the viewport's part of it.
      const QImage whole = table.grab().toImage();
      const QImage image = whole.isNull() ? QImage() : whole.copy(table.viewport()->geometry());
      const QString name = QStringLiteral("%1 %2 table, %3").arg(theme, banded ? QStringLiteral("banded") : QStringLiteral("plain"),
                                                                 groupRow ? QStringLiteral("group row") : QStringLiteral("cell row"));
      CHECK(!image.isNull(), name);
      if (image.isNull()) {
        continue;
      }
      if (!banded) {
        // The style's square band in the highlight: what the check finds.
        CHECK(systemColoured(image) > 0, name + QStringLiteral(": no highlight to find"));
        continue;
      }
      CHECK(systemColoured(image) == 0,
            name + QStringLiteral(": %1 pixel(s) in the style's highlight colours").arg(systemColoured(image)));
      const QRect rect = table.visualItemRect(chosen);
      const int mid = rect.center().y();
      const QColor base = image.pixelColor(0, mid);
      const QColor inside = image.pixelColor(image.width() - 6, mid);
      CHECK(distance(base, palette.color(QPalette::Base)) <= 2,
            name + QStringLiteral(": the band reaches the edge (%1)").arg(base.name()));
      CHECK(distance(inside, base) > 8, name + QStringLiteral(": no band (%1 on %2)").arg(inside.name(), base.name()));
      CHECK(inside.blue() > inside.red(), name + QStringLiteral(": the band %1 is not the accent's").arg(inside.name()));
    }
  }
}

// Item 8: a style that paints a selected cell's fill and text in colours of
// its own (pure red and green), whatever the palette says.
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

void ownSelectionTests(bool dark, const QString& portable) {
  QPalette palette = mitcad::themePalette(dark);
  for (const QPalette::ColorGroup group : {QPalette::Active, QPalette::Inactive}) {
    palette.setColor(group, QPalette::Highlight, kSystemHighlight);
    palette.setColor(group, QPalette::HighlightedText, kSystemHighlightedText);
  }
  QApplication::setPalette(palette);
  const QString theme = dark ? QStringLiteral("dark") : QStringLiteral("light");
  OwnSelectionStyle style(QStyleFactory::create(portable));
  for (const bool cells : {true, false}) {
    for (const bool groupRow : {true, false}) {
      BandTable table;
      table.setStyle(&style);
      if (cells) {
        table.setItemDelegate(new mitcad::TableCellDelegate<QStyledItemDelegate>(&table));
      }
      table.setColumnCount(3);
      table.setHeaderHidden(true);
      table.setRootIsDecorated(false);
      table.resize(320, 140);
      auto* group = new QTreeWidgetItem(&table, {QStringLiteral("Dimensions")});
      group->setFirstColumnSpanned(true);
      auto* row = new QTreeWidgetItem(group, {QStringLiteral("Width"), QStringLiteral("mm"), QStringLiteral("Wide")});
      group->setExpanded(true);
      QTreeWidgetItem* chosen = groupRow ? group : row;
      table.setCurrentItem(chosen);
      chosen->setSelected(true);
      const QImage whole = table.grab().toImage();
      const QImage image = whole.isNull() ? QImage() : whole.copy(table.viewport()->geometry());
      const QString name =
          QStringLiteral("%1 table on a style with its own selection, %2, %3")
              .arg(theme, cells ? QStringLiteral("cell delegate") : QStringLiteral("plain delegate"),
                   groupRow ? QStringLiteral("group row") : QStringLiteral("cell row"));
      CHECK(!image.isNull(), name);
      if (image.isNull()) {
        continue;
      }
      if (!cells) {
        // The style's own fill: what the check finds.
        CHECK(systemColoured(image) > 0, name + QStringLiteral(": no own selection to find"));
        continue;
      }
      CHECK(systemColoured(image) == 0,
            name + QStringLiteral(": %1 pixel(s) in the style's own selection colours").arg(systemColoured(image)));
      // The band is there, and the row's text reads on it.
      const QRect rect = table.visualItemRect(chosen);
      const QColor inside = image.pixelColor(image.width() - 6, rect.center().y());
      CHECK(inside.blue() > inside.red(), name + QStringLiteral(": the band %1 is not the accent's").arg(inside.name()));
      double best = 1.0;
      for (int y = rect.top(); y <= rect.bottom() && y < image.height(); ++y) {
        for (int x = 0; x < image.width(); ++x) {
          best = std::max(best, mitcad::contrastRatio(image.pixelColor(x, y), inside));
        }
      }
      CHECK(best >= 3.0, name + QStringLiteral(": the text reads %1:1 on the band %2").arg(best, 0, 'f', 2).arg(inside.name()));
    }
  }
}

// Item 9: a style that frames the current cell square in the highlight's
// pure red, as a platform style frames a table's current row (mitcad#5611).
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

void currentRowTests(bool dark, const QString& portable) {
  QPalette palette = mitcad::themePalette(dark);
  for (const QPalette::ColorGroup group : {QPalette::Active, QPalette::Inactive}) {
    palette.setColor(group, QPalette::Highlight, kSystemHighlight);
    palette.setColor(group, QPalette::HighlightedText, kSystemHighlightedText);
  }
  QApplication::setPalette(palette);
  const QString theme = dark ? QStringLiteral("dark") : QStringLiteral("light");
  FocusFrameStyle style(QStyleFactory::create(portable));
  for (const bool cells : {true, false}) {
    for (const bool groupRow : {true, false}) {
      for (const bool selected : {false, true}) {
        BandTable table;
        table.setStyle(&style);
        if (cells) {
          table.setItemDelegate(new mitcad::TableCellDelegate<QStyledItemDelegate>(&table));
        }
        table.setColumnCount(3);
        table.setHeaderHidden(true);
        table.setRootIsDecorated(false);
        table.resize(320, 140);
        auto* group = new QTreeWidgetItem(&table, {QStringLiteral("Published")});
        group->setFirstColumnSpanned(true);
        auto* row = new QTreeWidgetItem(group, {QStringLiteral("Width"), QStringLiteral("mm"), QStringLiteral("3")});
        group->setExpanded(true);
        QTreeWidgetItem* chosen = groupRow ? group : row;
        table.show();
        table.activateWindow();
        QApplication::processEvents();
        table.setFocus(Qt::OtherFocusReason);
        QApplication::processEvents();
        if (selected) {
          table.setCurrentItem(chosen);
        } else {
          table.setCurrentItem(chosen, 0, QItemSelectionModel::NoUpdate);
          table.clearSelection();
        }
        const QString name =
            QStringLiteral("%1 table with a current row, %2, %3, %4")
                .arg(theme, cells ? QStringLiteral("cell delegate") : QStringLiteral("plain delegate"),
                     groupRow ? QStringLiteral("group row") : QStringLiteral("cell row"),
                     selected ? QStringLiteral("selected") : QStringLiteral("nothing selected"));
        CHECK(table.hasFocus(), name + QStringLiteral(": no focus, so no current-row mark to check"));
        const QImage whole = table.grab().toImage();
        const QImage image = whole.isNull() ? QImage() : whole.copy(table.viewport()->geometry());
        CHECK(!image.isNull(), name);
        if (image.isNull()) {
          continue;
        }
        if (!cells) {
          // The style's square frame of the current cell: what the check
          // finds.
          CHECK(systemColoured(image) > 0, name + QStringLiteral(": no focus frame to find"));
          continue;
        }
        CHECK(systemColoured(image) == 0,
              name + QStringLiteral(": %1 pixel(s) in the style's highlight or focus frame colours")
                         .arg(systemColoured(image)));
        const QRect rect = table.visualItemRect(chosen);
        const int mid = rect.center().y();
        const QColor base = palette.color(QPalette::Base);
        const QColor edge = image.pixelColor(0, mid);
        const QColor inside = image.pixelColor(image.width() - 6, mid);
        CHECK(distance(edge, base) <= 2, name + QStringLiteral(": the row reaches the edge (%1)").arg(edge.name()));
        if (!selected) {
          // No square band or frame across the current row.
          CHECK(distance(inside, base) <= 2, name + QStringLiteral(": %1 across the current row").arg(inside.name()));
          const QColor top = image.pixelColor(image.width() / 2, rect.top());
          CHECK(distance(top, base) <= 2, name + QStringLiteral(": a frame %1 along the current row").arg(top.name()));
          continue;
        }
        CHECK(distance(inside, base) > 8, name + QStringLiteral(": no band (%1 on %2)").arg(inside.name(), base.name()));
        CHECK(inside.blue() > inside.red(), name + QStringLiteral(": the band %1 is not the accent's").arg(inside.name()));
        const QColor corner = image.pixelColor(mitcad::panel::kRowInset, rect.top() + 1);
        CHECK(distance(corner, base) < distance(corner, inside),
              name + QStringLiteral(": the corner %1 is square (the band %2)").arg(corner.name(), inside.name()));
      }
    }
  }
}

} // namespace

int controlContrastTests() {
  namespace detail = mitcad::ui_sizes_detail;
  const int icon = detail::iconPercent;
  const QString keptStyle = mitcad::applicationStyleKey();
  const QPalette keptPalette = QApplication::palette();
  const QString portable = fusionKey();
  CHECK(!portable.isEmpty(), QStringLiteral("Qt's portable style"));
  if (portable.isEmpty()) {
    return failures;
  }
  detail::iconPercent = 100;

  // The role (docs/ui-conventions.md, the role table).
  CHECK(mitcad::themeColor(mitcad::ColorRole::FieldBorder, false) == QColor(0x6b, 0x71, 0x7a), QStringLiteral("light"));
  CHECK(mitcad::themeColor(mitcad::ColorRole::FieldBorder, true) == QColor(0x80, 0x85, 0x8f), QStringLiteral("dark"));

  // The predicates.
  {
    QTextEdit text;
    QPlainTextEdit plain;
    QWidget other;
    CHECK(mitcad::fieldFrameElement(QStyle::PE_FrameLineEdit, nullptr), QStringLiteral("text field"));
    CHECK(mitcad::fieldFrameElement(QStyle::PE_Frame, &text), QStringLiteral("text edit"));
    CHECK(mitcad::fieldFrameElement(QStyle::PE_Frame, &plain), QStringLiteral("plain text edit"));
    CHECK(!mitcad::fieldFrameElement(QStyle::PE_Frame, &other), QStringLiteral("another frame"));
    CHECK(!mitcad::fieldFrameElement(QStyle::PE_Frame, nullptr), QStringLiteral("a frame of no widget"));
    QStyleOptionButton option;
    option.state = QStyle::State_Enabled;
    option.features = QStyleOptionButton::DefaultButton;
    QPushButton button;
    CHECK(mitcad::primaryButton(&option, &button), QStringLiteral("default"));
    mitcad::markPrimaryButton(&button, false);
    CHECK(!mitcad::primaryButton(&option, &button), QStringLiteral("marked not primary"));
    option.features = QStyleOptionButton::None;
    mitcad::markPrimaryButton(&button, true);
    CHECK(mitcad::primaryButton(&option, &button), QStringLiteral("marked primary"));
    option.features = QStyleOptionButton::Flat;
    CHECK(!mitcad::primaryButton(&option, &button), QStringLiteral("flat"));
  }

  CHECK(mitcad::setApplicationStyle(portable), portable);

  // Item 5: underlined letters.
#ifdef Q_OS_MACOS
  CHECK(QApplication::style()->styleHint(QStyle::SH_UnderlineShortcut) == 0, QStringLiteral("macOS"));
#else
  {
    const std::unique_ptr<QStyle> base(QStyleFactory::create(portable));
    CHECK(base != nullptr && QApplication::style()->styleHint(QStyle::SH_UnderlineShortcut) ==
                                 base->styleHint(QStyle::SH_UnderlineShortcut),
          QStringLiteral("the base style's"));
  }
#endif

  for (const NamedPalette& named : palettes()) {
    QApplication::setPalette(named.palette);
    fieldTests(named);
    checkIndicator(QStyle::PE_IndicatorRadioButton, named.palette, named.name + QStringLiteral(": radio button"));
    checkIndicator(QStyle::PE_IndicatorCheckBox, named.palette, named.name + QStringLiteral(": check box"));
    primaryButtonTests(named);
  }
  tableRowTests(false);
  tableRowTests(true);
  ownSelectionTests(false, portable);
  ownSelectionTests(true, portable);
  currentRowTests(false, portable);
  currentRowTests(true, portable);

  QApplication::setStyle(keptStyle);
  QApplication::setPalette(keptPalette);
  detail::iconPercent = icon;
  return failures;
}
MITCAD_UNIT_TEST(controlContrastTests);
