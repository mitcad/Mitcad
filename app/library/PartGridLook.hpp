// SPDX-License-Identifier: MIT
#pragma once

// The part grid's look (PartPicker.hpp's PartGrid, the component picker and
// Insert from Library; mitcad#2727), plain Qt Widgets so that the unit test
// part_grid_look paints and lays it out:
//
// A selected tile: the accent's inset translucent band behind the whole
// tile, as a selected row's (paintRowBand, docs/ui-conventions.md, States),
// with the tile's name and sizes in the palette's text colours, as on a
// tile that is not selected. The style's own selection was the palette's
// Highlight under HighlightedText: white on the macOS palette's light grey
// of an inactive list, about 1.5:1. A tile's "used n times" badge is the
// accent under accentTextColor.
//
// The search rows: the search label and field on one row and the filters
// (Insert from Library's license and "Show items without a license") on a row
// of their own under it, so that the field keeps room for its text at the
// grid's smallest width; the grid's minimum width is at least what its
// rows need (keepMinimumWidth), so that nothing in them is cut.

#include <QColor>
#include <QPalette>
#include <QRect>

class QBoxLayout;
class QLabel;
class QLineEdit;
class QPainter;
class QWidget;

namespace mitcad {

// The selected tile's band in `tile` (inset as a row's band).
void paintTileSelection(QPainter* painter, const QRect& tile, bool active = true);

// A tile's name and its sizes' line, selected or not.
QColor tileNameColour(const QPalette& palette);
QColor tileSizesColour(const QPalette& palette);

// A tile's count badge and its text.
QColor tileBadgeFill(const QPalette& palette);
QColor tileBadgeText(const QPalette& palette);

// The search rows: `label` and `search` on the first row, `filters` (a
// widget whose filters addSearchFilter adds, left-aligned) under it.
// `search` gets its minimum width (searchFieldMinimumWidth).
QBoxLayout* makeSearchRows(QLabel* label, QLineEdit* search, QWidget* filters);

// A filter added to the filters' row made by makeSearchRows, after the
// ones before it.
void addSearchFilter(QWidget* filters, QWidget* filter);

// The search field's smallest width: room for about 18 characters and its
// clear button.
int searchFieldMinimumWidth(const QLineEdit* search);

// `widget`'s minimum width: `wanted`, or more where its layout needs more.
void keepMinimumWidth(QWidget* widget, int wanted);

} // namespace mitcad
