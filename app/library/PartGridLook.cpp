// SPDX-License-Identifier: MIT
#include "PartGridLook.hpp"

#include <algorithm>

#include <QBoxLayout>
#include <QFontMetrics>
#include <QHBoxLayout>
#include <QLabel>
#include <QLayout>
#include <QLineEdit>
#include <QPainter>
#include <QRectF>
#include <QVBoxLayout>
#include <QWidget>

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

} // namespace mitcad
