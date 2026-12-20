// SPDX-License-Identifier: MIT
#include "PartGridLook.hpp"

#include <algorithm>

#include <QBoxLayout>
#include <QFont>
#include <QFontMetrics>
#include <QHBoxLayout>
#include <QIcon>
#include <QItemSelectionModel>
#include <QLabel>
#include <QLayout>
#include <QLineEdit>
#include <QModelIndex>
#include <QPainter>
#include <QRectF>
#include <QStyleOptionViewItem>
#include <QStyledItemDelegate>
#include <QTextLayout>
#include <QTextOption>
#include <QVBoxLayout>
#include <QWidget>

#include "../framework/Icons.hpp"
#include "../framework/PanelTree.hpp"
#include "../framework/Theme.hpp"
#include "../framework/WindowStyle.hpp"

namespace mitcad {

void paintTileSelection(QPainter* painter, const QRect& tile, bool active) {
  if (painter == nullptr || tile.width() <= 2 * panel::kRowInset || tile.height() <= 2) {
    return;
  }
  paintRowBand(painter,
               QRectF(tile.left() + panel::kRowInset, tile.top() + 1, tile.width() - 2 * panel::kRowInset,
                      tile.height() - 2),
               active);
}

QColor tileNameColour(const QPalette& palette) { return palette.color(QPalette::Text); }

QColor tileSizesColour(const QPalette& palette) { return palette.color(QPalette::PlaceholderText); }

QColor tileBadgeFill(const QPalette& palette) { return accentColor(palette); }

QColor tileBadgeText(const QPalette& palette) { return accentTextColor(palette); }

QBoxLayout* makeSearchRows(QLabel* label, QLineEdit* search, QWidget* filters) {
  auto* rows = new QVBoxLayout;
  rows->setContentsMargins(0, 0, 0, 0);
  auto* top = new QHBoxLayout;
  if (label != nullptr) {
    top->addWidget(label);
  }
  if (search != nullptr) {
    search->setMinimumWidth(searchFieldMinimumWidth(search));
    top->addWidget(search, 1);
  }
  rows->addLayout(top);
  if (filters != nullptr) {
    auto* row = new QHBoxLayout(filters);
    row->setContentsMargins(0, 0, 0, 0);
    row->addStretch(1); // the filters before it, on the left
    rows->addWidget(filters);
  }
  return rows;
}

void addSearchFilter(QWidget* filters, QWidget* filter) {
  auto* row = filters != nullptr ? qobject_cast<QBoxLayout*>(filters->layout()) : nullptr;
  if (row == nullptr || filter == nullptr) {
    return;
  }
  row->insertWidget(std::max(0, row->count() - 1), filter);
}

int searchFieldMinimumWidth(const QLineEdit* search) {
  if (search == nullptr) {
    return 0;
  }
  const QFontMetrics metrics = search->fontMetrics();
  // The characters, the clear button's room (about the field's height) and
  // the frame's and the text's margins.
  return metrics.horizontalAdvance(QStringLiteral("x")) * 18 + search->sizeHint().height() + 12;
}

void keepMinimumWidth(QWidget* widget, int wanted) {
  if (widget == nullptr) {
    return;
  }
  if (QLayout* layout = widget->layout()) {
    layout->activate();
  }
  widget->setMinimumWidth(std::max(wanted, widget->minimumSizeHint().width()));
}

GroupListTree::GroupListTree(QWidget* parent) : QTreeWidget(parent) {
  panel::setCompactIndentation(this, panel::Indent::Tree); // groups and subgroups
  setItemDelegate(new TableCellDelegate<QStyledItemDelegate>(this));
  // Only these roles are the list's own (a palette made afresh resolves
  // none), so that the rest follows the theme (as stylePanelTree's): the
  // view paints the branch arrows' column in front of a row with its own
  // palette, where a style fills a selected row with Highlight.
  QPalette own;
  own.setColor(QPalette::Highlight, Qt::transparent);
  own.setColor(QPalette::Accent, Qt::transparent);
  setPalette(own);
  // The band reaches over the branch arrows' column, which the view does
  // not repaint with a row whose selection changes.
  if (QItemSelectionModel* selection = selectionModel()) {
    QWidget* area = viewport();
    connect(selection, &QItemSelectionModel::selectionChanged, area, [area] { area->update(); });
  }
}

void GroupListTree::drawRow(QPainter* painter, const QStyleOptionViewItem& option, const QModelIndex& index) const {
  QTreeWidget::drawRow(painter, paintTableRowBand(painter, this, option, index), index);
}

QSize tileBox(int size, const QFontMetrics& metrics) {
  return QSize(tileTextWidth(size, metrics) + 6, size + 3 * metrics.height() + 18);
}

int tileTextWidth(int size, const QFontMetrics& metrics) {
  // The string's advance, not one rounded character's times 17.
  return std::max(size + 18, metrics.horizontalAdvance(QString(17, QLatin1Char('x'))));
}

QStringList tileNameLines(const QString& name, const QFont& font, int width) {
  const QString text = name.simplified();
  if (text.isEmpty()) {
    return {};
  }
  const QFontMetrics metrics(font);
  if (width <= 0 || metrics.horizontalAdvance(text) <= width) {
    return {text};
  }
  // The first line's words as the text layout breaks them (at a word
  // boundary, inside a word only when the word alone is wider).
  QTextLayout layout(text, font);
  QTextOption option;
  option.setWrapMode(QTextOption::WrapAtWordBoundaryOrAnywhere);
  layout.setTextOption(option);
  layout.beginLayout();
  QTextLine first = layout.createLine();
  if (!first.isValid()) {
    layout.endLayout();
    return {metrics.elidedText(text, Qt::ElideRight, width)};
  }
  first.setLineWidth(width);
  layout.endLayout();
  const int length = std::max(1, first.textLength());
  const QString top = text.left(length).trimmed();
  const QString rest = text.mid(length).trimmed();
  if (rest.isEmpty()) {
    return {metrics.elidedText(top, Qt::ElideRight, width)};
  }
  // The layout's fractional widths and the metrics' whole pixels may differ
  // by a pixel: the first line kept in the width either way.
  return {metrics.elidedText(top, Qt::ElideRight, width), metrics.elidedText(rest, Qt::ElideRight, width)};
}

QString noPictureIcon(bool libraryEntry, bool hasComponent) {
  // A whole library to get is no component (mitcad#5651).
  return libraryEntry && !hasComponent ? QStringLiteral("library") : QStringLiteral("component");
}

void paintNoPicture(QPainter* painter, const QRect& image, const QString& iconName) {
  if (painter == nullptr || image.width() <= 8 || image.height() <= 8) {
    return;
  }
  const int side = std::max(16, std::min(image.width(), image.height()) / 2);
  const QRect icon(image.left() + (image.width() - side) / 2, image.top() + (image.height() - side) / 2, side, side);
  painter->save();
  // Muted: the icon's own colours of the theme, less strong than a
  // picture's, the outline still at least 3:1 on the tile.
  painter->setOpacity(painter->opacity() * 0.7);
  themeIcon(iconName.isEmpty() ? QStringLiteral("component") : iconName).paint(painter, icon, Qt::AlignCenter);
  painter->restore();
}

void paintLoadingPicture(QPainter* painter, const QRect& image) {
  if (painter == nullptr || image.width() <= 8 || image.height() <= 8) {
    return;
  }
  painter->save();
  painter->setRenderHint(QPainter::Antialiasing);
  painter->setPen(Qt::NoPen);
  painter->setBrush(QColor(128, 128, 128, 40));
  painter->drawRoundedRect(QRectF(image).adjusted(4.0, 4.0, -4.0, -4.0), 6.0, 6.0);
  painter->restore();
}

} // namespace mitcad
