// SPDX-License-Identifier: MIT
#include "DecimalAlignDelegate.hpp"

#include <algorithm>
#include <utility>
#include <vector>

#include <QAbstractItemModel>
#include <QAbstractItemView>
#include <QApplication>
#include <QColor>
#include <QFontMetrics>
#include <QModelIndex>
#include <QPainter>
#include <QPalette>
#include <QRect>
#include <QStyle>
#include <QStyleOptionViewItem>

namespace mitcad {
namespace {

// Digits of one width, so that the digits of different rows line up too
// (where the font has them; the separators are placed by the layout anyway).
QFont tabularFont(QFont font) {
  font.setFeature("tnum", 1);
  return font;
}

NumberWidths measureParts(const QFontMetrics& metrics, const NumberParts& parts) {
  NumberWidths widths;
  widths.integer = metrics.horizontalAdvance(parts.integer);
  widths.fraction = metrics.horizontalAdvance(parts.fraction);
  widths.unit = metrics.horizontalAdvance(parts.unit);
  return widths;
}

} // namespace

DecimalAlignDelegate::DecimalAlignDelegate(QAbstractItemView* view, std::vector<int> columns)
    : QStyledItemDelegate(view), m_view(view), m_columns(std::move(columns)) {}

void DecimalAlignDelegate::invalidate() {
  m_valid = false;
}

void DecimalAlignDelegate::setColumns(std::vector<int> columns) {
  m_columns = std::move(columns);
  m_valid = false;
}

void DecimalAlignDelegate::setCellStyle(std::function<void(QStyleOptionViewItem*, const QModelIndex&)> style) {
  m_cellStyle = std::move(style);
}

void DecimalAlignDelegate::initStyleOption(QStyleOptionViewItem* option, const QModelIndex& index) const {
  QStyledItemDelegate::initStyleOption(option, index);
  // This also runs through the standard delegate's formula/narrow fallback.
  if (m_cellStyle) {
    m_cellStyle(option, index);
  }
}

int DecimalAlignDelegate::margin() const {
  // The text's margin in the cell, as the standard delegate keeps it.
  const QAbstractItemView* view = m_view.data();
  const QStyle* style = view != nullptr ? view->style() : QApplication::style();
  return style->pixelMetric(QStyle::PM_FocusFrameHMargin, nullptr, view) + 1;
}

void DecimalAlignDelegate::collect(const QAbstractItemModel* model, const QModelIndex& parent, int column,
                                   std::vector<QString>* texts) const {
  const int rows = model->rowCount(parent);
  for (int row = 0; row < rows; ++row) {
    const QModelIndex cell = model->index(row, column, parent);
    if (cell.isValid()) {
      texts->push_back(cell.data(Qt::DisplayRole).toString());
    }
    const QModelIndex first = model->index(row, 0, parent);
    if (first.isValid() && model->hasChildren(first)) {
      collect(model, first, column, texts);
    }
  }
}

void DecimalAlignDelegate::measure(const QFont& font) const {
  const QFont digits = tabularFont(font);
  const QString key = digits.key();
  if (m_valid && key == m_fontKey) {
    return;
  }
  const QFontMetrics metrics(digits);
  const int gap = metrics.horizontalAdvance(QLatin1Char(' '));
  m_layouts.clear();
  const QAbstractItemModel* model = m_view ? m_view->model() : nullptr;
  for (const int column : m_columns) {
    std::vector<QString> texts;
    if (model != nullptr) {
      collect(model, QModelIndex(), column, &texts);
    }
    std::vector<NumberWidths> numbers;
    for (const QString& text : texts) {
      if (const std::optional<NumberParts> parts = splitNumber(text)) {
        numbers.push_back(measureParts(metrics, *parts));
      }
    }
    m_layouts[column] = layoutDecimalColumn(numbers, gap);
  }
  m_fontKey = key;
  m_valid = true;
}

std::optional<DecimalAlignDelegate::Placement> DecimalAlignDelegate::placement(const QString& text, int column,
                                                                               const QFont& font, int cellWidth,
                                                                               Qt::Alignment alignment) const {
  if (std::find(m_columns.cbegin(), m_columns.cend(), column) == m_columns.cend()) {
    return std::nullopt;
  }
  const std::optional<NumberParts> parts = splitNumber(text);
  if (!parts) {
    return std::nullopt;
  }
  measure(font);
  const DecimalColumn layout = m_layouts[column];
  const int inset = margin();
  if (layout.width + 2 * inset > cellWidth) {
    return std::nullopt;
  }
  // The block at the cell's left edge, or at its right one in a cell
  // aligned right.
  const bool right = alignment.testFlag(Qt::AlignRight); // also Qt::AlignTrailing
  const int left = right ? cellWidth - inset - layout.width : inset;
  const QFontMetrics metrics(tabularFont(font));
  Placement place;
  place.integerX = left + integerStart(layout, measureParts(metrics, *parts));
  place.axisX = left + layout.axis;
  place.unitX = parts->unit.isEmpty() ? -1 : left + layout.unitStart;
  return place;
}

int DecimalAlignDelegate::blockWidth(int column, const QFont& font) const {
  if (std::find(m_columns.cbegin(), m_columns.cend(), column) == m_columns.cend()) {
    return 0;
  }
  measure(font);
  const int width = m_layouts[column].width;
  return width > 0 ? width + 2 * margin() : 0;
}

void DecimalAlignDelegate::paint(QPainter* painter, const QStyleOptionViewItem& option,
                                 const QModelIndex& index) const {
  QStyleOptionViewItem opt = option;
  initStyleOption(&opt, index);
  const std::optional<NumberParts> parts = splitNumber(opt.text);
  const std::optional<Placement> place =
      parts ? placement(opt.text, index.column(), opt.font, opt.rect.width(), opt.displayAlignment) : std::nullopt;
  if (!place) {
    QStyledItemDelegate::paint(painter, option, index);
    return;
  }
  // The background, the selection and the focus frame as standard, without
  // the text.
  const QWidget* widget = opt.widget;
  QStyle* style = widget != nullptr ? widget->style() : QApplication::style();
  opt.text.clear();
  opt.features.setFlag(QStyleOptionViewItem::HasDisplay, false);
  style->drawControl(QStyle::CE_ItemViewItem, &opt, painter, widget);

  const QFont font = tabularFont(opt.font);
  const QFontMetrics metrics(font);
  const NumberWidths widths = measureParts(metrics, *parts);
  QPalette::ColorGroup group = QPalette::Inactive;
  if (!(opt.state & QStyle::State_Enabled)) {
    group = QPalette::Disabled;
  } else if (opt.state & QStyle::State_Active) {
    group = QPalette::Active;
  }
  const QColor color =
      opt.palette.color(group, (opt.state & QStyle::State_Selected) ? QPalette::HighlightedText : QPalette::Text);
  painter->save();
  painter->setClipRect(opt.rect);
  painter->setFont(font);
  painter->setPen(color);
  const int flags = static_cast<int>(Qt::AlignVCenter) | static_cast<int>(Qt::AlignLeft) |
                    static_cast<int>(Qt::TextSingleLine);
  const auto draw = [&](int x, int width, const QString& text) {
    if (!text.isEmpty()) {
      painter->drawText(QRect(opt.rect.left() + x, opt.rect.top(), width, opt.rect.height()), flags, text);
    }
  };
  draw(place->integerX, widths.integer, parts->integer);
  draw(place->axisX, widths.fraction, parts->fraction);
  if (place->unitX >= 0) {
    draw(place->unitX, widths.unit, parts->unit);
  }
  painter->restore();
}

} // namespace mitcad
