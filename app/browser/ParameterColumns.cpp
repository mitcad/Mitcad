// SPDX-License-Identifier: MIT
// Edit Parameters' column widths (mitcad#5572); see ParameterColumns.hpp.
#include "browser/ParameterColumns.hpp"

#include "browser/DecimalAlign.hpp"

#include <algorithm>
#include <cstddef>
#include <optional>

#include <QAbstractItemModel>
#include <QFont>
#include <QFontMetrics>
#include <QHeaderView>
#include <QIcon>
#include <QChar>
#include <QSize>
#include <QStyle>
#include <QStyleOptionHeader>
#include <QTreeWidget>
#include <QTreeWidgetItem>
#include <QTreeWidgetItemIterator>
#include <QVariant>

namespace mitcad {

using namespace parameter_columns;

namespace {

// The widths the columns want and the least they are narrowed to. The
// numeric limits' columns want their header and their widest value, up to
// kLimitMost (a long expression is elided, the whole one in its tooltip);
// Comment wants kParametersCommentWanted and is never narrower than its
// header. Name, Expression and Value want their longest text up to their
// most (mitcad#5632: a fixed 190 px cut every lookup formula while the
// short columns stood half empty), never less than their header, and
// narrow towards their least; Name never below its least, which the empty
// row's placeholder needs.
constexpr int kLimitMost = 110;
constexpr int kUnitMost = 90;
constexpr int kNameLeast = 110;
constexpr int kNameMost = 260;
constexpr int kExpressionLeast = 120;
constexpr int kExpressionMost = 360;
constexpr int kValueLeast = 100;
constexpr int kValueMost = 180;
// A slider wants room to be moved, and narrows to a short one.
constexpr int kSliderWanted = 100;
constexpr int kSliderLeast = 70;
constexpr int kDeleteWidth = 30;
// The header's least section width: below the narrowest column (the
// delete buttons' 30 px), as the style's own least (about 40 px) would
// widen the short columns past their fitted widths and push the row past
// the table's edge.
constexpr int kLeastSection = 20;

bool hasItemWidget(QTreeWidget* table, int column) {
  for (QTreeWidgetItemIterator it(table); *it != nullptr; ++it) {
    if (table->itemWidget(*it, column) != nullptr) {
      return true;
    }
  }
  return false;
}

std::vector<ColumnRoom> parameterColumnRooms(QTreeWidget* table, int sortColumn) {
  const QHeaderView* header = table->header();
  const auto label = [&](int column) { return headerLabelWidth(header, column, column == sortColumn); };
  // At least the header's room, both wanted and least.
  const auto keep = [](int wanted, int least, int head) {
    return ColumnRoom{std::max(wanted, head), std::max(least, head)};
  };
  // Its longest text up to `most`, narrowed towards `least` but not below
  // the text's own width or the header's room.
  const auto fitted = [](int widest, int least, int most, int head) {
    const int wanted = std::max(head, std::min(widest, most));
    return ColumnRoom{wanted, std::max(head, std::min(least, wanted))};
  };
  std::vector<ColumnRoom> rooms(static_cast<std::size_t>(Count));
  const auto at = [&rooms](int column) -> ColumnRoom& { return rooms[static_cast<std::size_t>(column)]; };
  at(Name) = fitted(std::max(widestCellText(table, Name), kNameLeast), kNameLeast, kNameMost, label(Name));
  const int unit = std::max({60, label(Unit), std::min(widestCellText(table, Unit), kUnitMost)});
  at(Unit) = ColumnRoom{unit, unit};
  // The numbers of Expression and Value on their decimal axis (mitcad#566).
  at(Expression) = fitted(widestAlignedText(table, Expression), kExpressionLeast, kExpressionMost, label(Expression));
  at(Value) = fitted(widestAlignedText(table, Value), kValueLeast, kValueMost, label(Value));
  at(Comment) = keep(kParametersCommentWanted, 0, label(Comment));
  at(Favorite) = keep(32, 32, label(Favorite));
  for (const int column : {Min, Max, Step}) {
    const int head = label(column);
    at(column) = ColumnRoom{std::max(head, std::min(widestCellText(table, column), kLimitMost)), head};
  }
  const QStyle* style = table->style();
  const int box = style->pixelMetric(QStyle::PM_IndicatorWidth, nullptr, table) +
                  2 * (style->pixelMetric(QStyle::PM_FocusFrameHMargin, nullptr, table) + 1);
  at(Strict) = keep(box, box, label(Strict));
  // A slider wants room to be moved; without sliders the header's room.
  at(Slider) = hasItemWidget(table, Slider) ? keep(kSliderWanted, kSliderLeast, label(Slider))
                                            : keep(0, 0, label(Slider));
  // The delete buttons, under the delete icon of the header (mitcad#5632).
  at(Delete) = keep(kDeleteWidth, kDeleteWidth, label(Delete));
  return rooms;
}

} // namespace

std::vector<int> fitColumnRooms(int room, const std::vector<ColumnRoom>& columns, int freeColumn) {
  std::vector<int> widths(columns.size(), 0);
  long long wanted = 0;
  long long slack = 0;
  for (const ColumnRoom& column : columns) {
    const int want = std::max(column.wanted, column.least);
    wanted += want;
    slack += want - column.least;
  }
  const long long missing = std::clamp<long long>(wanted - room, 0, slack);
  int used = 0;
  for (std::size_t i = 0; i < columns.size(); ++i) {
    const int want = std::max(columns[i].wanted, columns[i].least);
    const long long give = slack > 0 ? (want - columns[i].least) * missing / slack : 0;
    widths[i] = want - static_cast<int>(give);
    if (static_cast<int>(i) != freeColumn) {
      used += widths[i];
    }
  }
  // The free column takes the rest, also what the rounding left.
  if (freeColumn >= 0 && static_cast<std::size_t>(freeColumn) < columns.size()) {
    const std::size_t index = static_cast<std::size_t>(freeColumn);
    widths[index] = std::max(columns[index].least, room - used);
  }
  return widths;
}

int headerLabelWidth(const QHeaderView* header, int column, bool sorted) {
  if (header == nullptr || header->model() == nullptr) {
    return 0;
  }
  const QAbstractItemModel* model = header->model();
  QStyleOptionHeader option;
  option.initFrom(header);
  option.orientation = header->orientation();
  if (option.orientation == Qt::Horizontal) {
    option.state |= QStyle::State_Horizontal;
  }
  option.section = column;
  option.text = model->headerData(column, header->orientation(), Qt::DisplayRole).toString();
  option.icon = qvariant_cast<QIcon>(model->headerData(column, header->orientation(), Qt::DecorationRole));
  QFont bold = header->font();
  bold.setBold(true);
  option.fontMetrics = QFontMetrics(bold);
  option.sortIndicator = sorted ? QStyleOptionHeader::SortDown : QStyleOptionHeader::None;
  // Two pixels over the style's measure, as a label that just fits may
  // still be elided by a rounding of the text's width.
  return header->style()->sizeFromContents(QStyle::CT_HeaderSection, &option, QSize(), header).width() + 2;
}

namespace {

// A cell's text margin on each side, as the style keeps it.
int textMargin(const QTreeWidget* tree) {
  return tree->style()->pixelMetric(QStyle::PM_FocusFrameHMargin, nullptr, tree) + 1;
}

// What a cell of `column` holds before its text (mitcad#5632): the row's
// indentation in the tree's first column, its check box and its icon, each
// with the style's gap.
int cellLead(const QTreeWidget* tree, const QTreeWidgetItem* item, int column) {
  const QStyle* style = tree->style();
  const int gap = 2 * textMargin(tree);
  int lead = 0;
  const int treeColumn = tree->treePosition() >= 0 ? tree->treePosition() : tree->header()->logicalIndex(0);
  if (column == treeColumn) {
    int depth = tree->rootIsDecorated() ? 1 : 0;
    for (const QTreeWidgetItem* parent = item->parent(); parent != nullptr; parent = parent->parent()) {
      ++depth;
    }
    lead += depth * tree->indentation();
  }
  if (item->data(column, Qt::CheckStateRole).isValid()) {
    lead += style->pixelMetric(QStyle::PM_IndicatorWidth, nullptr, tree) + gap;
  }
  if (!item->icon(column).isNull()) {
    const QSize size = tree->iconSize();
    lead += (size.isValid() ? size.width() : style->pixelMetric(QStyle::PM_SmallIconSize, nullptr, tree)) + gap;
  }
  return lead;
}

QFont cellFont(const QTreeWidget* tree, const QTreeWidgetItem* item, int column) {
  const QVariant font = item->data(column, Qt::FontRole);
  return font.isValid() ? qvariant_cast<QFont>(font) : tree->font();
}

} // namespace

int widestCellText(QTreeWidget* tree, int column) {
  if (tree == nullptr) {
    return 0;
  }
  const int margin = 2 * textMargin(tree) + 2;
  int widest = 0;
  for (QTreeWidgetItemIterator it(tree); *it != nullptr; ++it) {
    const QString text = (*it)->text(column);
    if (text.isEmpty()) {
      continue;
    }
    const QFontMetrics metrics(cellFont(tree, *it, column));
    int textWidth = metrics.horizontalAdvance(text);
    // A linked parameter's name beside it (mitcad#5756).
    const QString source = (*it)->data(column, kParameterSourceRole).toString();
    if (!source.isEmpty()) {
      textWidth += parameterSourceGap(metrics) + metrics.horizontalAdvance(source);
    }
    widest = std::max(widest, cellLead(tree, *it, column) + textWidth + margin);
  }
  return widest;
}

int parameterSourceGap(const QFontMetrics& metrics) { return 2 * metrics.horizontalAdvance(QLatin1Char(' ')); }

int widestAlignedText(QTreeWidget* tree, int column) {
  if (tree == nullptr) {
    return 0;
  }
  const int margin = 2 * textMargin(tree) + 2;
  // The numbers' digits of one width, as DecimalAlignDelegate draws them.
  QFont digits = tree->font();
  digits.setFeature("tnum", 1);
  const QFontMetrics digitMetrics(digits);
  int widest = 0;
  std::vector<NumberWidths> numbers;
  for (QTreeWidgetItemIterator it(tree); *it != nullptr; ++it) {
    const QString text = (*it)->text(column);
    if (text.isEmpty()) {
      continue;
    }
    if (const std::optional<NumberParts> parts = splitNumber(text)) {
      numbers.push_back(NumberWidths{digitMetrics.horizontalAdvance(parts->integer),
                                     digitMetrics.horizontalAdvance(parts->fraction),
                                     digitMetrics.horizontalAdvance(parts->unit)});
      continue;
    }
    const QFontMetrics metrics(cellFont(tree, *it, column));
    widest = std::max(widest, cellLead(tree, *it, column) + metrics.horizontalAdvance(text) + margin);
  }
  if (!numbers.empty()) {
    const DecimalColumn block = layoutDecimalColumn(numbers, digitMetrics.horizontalAdvance(QLatin1Char(' ')));
    widest = std::max(widest, block.width + margin);
  }
  return widest;
}

void setUpParameterHeader(QTreeWidget* table) {
  QHeaderView* header = table->header();
  header->setTextElideMode(Qt::ElideRight);
  header->setStretchLastSection(false);
  header->setMinimumSectionSize(kLeastSection);
  // Comment takes the free width by fitParameterColumns, which keeps its
  // header's room (a stretched section shrinks to the style's least).
  header->setSectionResizeMode(Comment, QHeaderView::Fixed);
  // A user parameter's delete button (mitcad#2202): an icon's width.
  header->setSectionResizeMode(Delete, QHeaderView::Fixed);
}

void fitParameterColumns(QTreeWidget* table, int room, int sortColumn, bool keepWidths) {
  QHeaderView* header = table->header();
  if (header->count() < Count) {
    return;
  }
  const std::vector<ColumnRoom> rooms = parameterColumnRooms(table, sortColumn);
  if (keepWidths) {
    int used = 0;
    for (int column = 0; column < Count; ++column) {
      if (column != Comment) {
        used += header->sectionSize(column);
      }
    }
    header->resizeSection(Comment, std::max(rooms[static_cast<std::size_t>(Comment)].least, room - used));
    return;
  }
  const std::vector<int> widths = fitColumnRooms(room, rooms, Comment);
  for (int column = 0; column < Count; ++column) {
    const int width = widths[static_cast<std::size_t>(column)];
    if (header->sectionSize(column) != width) {
      header->resizeSection(column, width);
    }
  }
}

int wantedParameterColumnsWidth(QTreeWidget* table, int sortColumn) {
  int wanted = 0;
  for (const ColumnRoom& column : parameterColumnRooms(table, sortColumn)) {
    wanted += std::max(column.wanted, column.least);
  }
  return wanted;
}

} // namespace mitcad
