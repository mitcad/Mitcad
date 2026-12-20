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

//
// The Groups list beside the grid (GroupListTree, mitcad#5611): its
// selected row is the same band as a selected tile's, a row's
// (paintTableRowBand from its drawRow, docs/ui-conventions.md, Selected
// row), not the style's square band in the palette's Highlight across the
// list's whole width, and its current row has no square focus frame.

#include <QColor>
#include <QPalette>
#include <QRect>
#include <QSize>
#include <QString>
#include <QStringList>
#include <QTreeWidget>

class QBoxLayout;
class QFont;
class QFontMetrics;
class QLabel;
class QLineEdit;
class QModelIndex;
class QPainter;
class QStyleOptionViewItem;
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

// The Groups list (mitcad#5611): a tree whose selected row is the accent's
// inset rounded band across the list (paintTableRowBand), with its own
// Highlight and Accent transparent so that neither the rows nor the branch
// arrows' column show the style's selection, and a cell delegate
// (TableCellDelegate) that paints every row as unselected and without the
// style's focus frame. A delegate set later keeps that only when it is a
// TableCellDelegate too.
class GroupListTree : public QTreeWidget {
public:
  explicit GroupListTree(QWidget* parent = nullptr);

protected:
  void drawRow(QPainter* painter, const QStyleOptionViewItem& option, const QModelIndex& index) const override;
};

// A tile's name and picture (mitcad#5613):
//
// The name in up to two lines (tileNameLines), wrapped at word boundaries,
// so that the words after a library's shared leading word show at the
// default size; only what is left after the second line is elided. The
// tile is as high as two name lines and the sizes' line (tileBox).
//
// A design without a picture shows the component icon, muted and centred
// (paintNoPicture), so that it reads as "no picture"; a picture still being
// read is the plain faint square (paintLoadingPicture).

// The tiles' size at first, before the Tiles slider moves (in points).
constexpr int kDefaultTileSize = 96;

// A tile of pictures `size` points wide, for text of `metrics`: the picture
// at the top, two lines of the name and the sizes' line.
QSize tileBox(int size, const QFontMetrics& metrics);

// The width a tile's name and sizes are written in: the picture's width and
// a little more, and at least about 17 characters of `metrics`' font, so
// that a larger text size keeps the names' words whole.
int tileTextWidth(int size, const QFontMetrics& metrics);

// The name's lines in `width` with `font`: one line when it fits, else the
// words that fit on the first line and the rest on the second, elided at its
// end when it does not fit either. A word longer than a whole line is broken
// where it has to be. Empty for an empty name.
QStringList tileNameLines(const QString& name, const QFont& font, int width);

// The icon a tile without a picture shows (mitcad#5651): "library" for a
// whole library to get (a library entry without a component), else
// "component" (a design of the library, or a component of a library not
// fetched yet, which has no picture until it is fetched).
QString noPictureIcon(bool libraryEntry, bool hasComponent);

// A tile's picture area `image` of a design without a picture: the icon
// `iconName` (noPictureIcon; empty: the component icon) in the palette's
// colours (the application palette's theme), muted, centred, half the
// area's size.
void paintNoPicture(QPainter* painter, const QRect& image, const QString& iconName = QString());

// A tile's picture area `image` while its picture is read: a faint rounded
// square, without an icon.
void paintLoadingPicture(QPainter* painter, const QRect& image);

} // namespace mitcad
