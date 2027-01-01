// SPDX-License-Identifier: MIT
#pragma once

#include <QColor>
#include <QFont>
#include <QGuiApplication>
#include <QList>
#include <QPalette>
#include <QPointer>
#include <QString>
#include <QStyleOptionViewItem>
#include <QStyledItemDelegate>
#include <QWidget>

#include "TreeItemDelegate.hpp"
#include "UiSizes.hpp"

class QAbstractButton;
class QAbstractItemView;
class QDockWidget;
class QEnterEvent;
class QEvent;
class QMainWindow;
class QModelIndex;
class QPainter;
class QPaintEvent;
class QStyle;
class QToolBar;
class QTreeView;

namespace mitcad {

// Scrollable side trees need one complete row, rather than the scroll
// area's several-row default. Stacked docks must still fit a short screen.
QSize dockedTreeMinimumSize(const QTreeView* tree, const QSize& fallback);

// The look of the Docked chrome's window (mitcad#251), the same on Windows,
// Linux and macOS and in the light and the dark theme: the panels (Projects,
// Browser, Command, Timeline) and the toolbar are raised surfaces, slightly
// lighter than the window, with rounded corners and a gap between them
// instead of separator lines; the panels have small grey upper-case titles
// whose float and close buttons show while the mouse is over them; one
// accent colour, the icons' action blue (actionColor), marks the selection,
// the focus and the timeline's marker; tree rows are about 28 px high, a
// selected one a rounded band. On Windows 11 the title bar takes the menu
// bar's colour, with Mica and rounded corners (platform/WindowsFrame.hpp),
// and the font is Segoe UI Variable. The Floating chrome does not use it.

// The geometry of the panels.
namespace panel {
constexpr int kGap = 6;          // between the panels, and to the window's edges
constexpr int kRadius = kCardRadius;       // a panel's corners, every card's (mitcad#1990)
constexpr int kTitleHeight = 32; // a panel's title row
constexpr int kStripWidth = 26;  // a panel's title as a strip at its left (the timeline)
constexpr int kRowHeight = 28;   // a tree's rows
constexpr int kRowRadius = kControlRadius; // a selected row's band
constexpr int kRowInset = 2;     // the band's room to the tree's sides
} // namespace panel

// The colours of the window, from the application palette's theme (light or
// dark, isDarkPalette); the platform's palette decides, so they follow the
// theme when it changes while Mitcad runs.
struct WindowColors {
  QColor window;        // behind the panels: the gaps, the menu bar, Windows 11's title bar
  QColor surface;       // the panels and the toolbar
  QColor raised;        // a hovered button on a surface
  QColor text;          // text on the surfaces
  QColor secondaryText; // quieter text: unselected tabs, the panels' buttons
  QColor titleText;     // the panels' and sections' titles
  QColor line;          // hairlines on a surface (the ribbon's groups)
  QColor accent;        // actionColor: the selection, the focus, the timeline's marker
  QColor accentText;    // text on the accent colour
  bool dark = false;
};
WindowColors windowColors(const QPalette& palette = QGuiApplication::palette());

// The font of the panels' and sections' titles: the widget's, smaller,
// semibold and spaced out, preserving the title's spelling.
QFont panelTitleFont(const QFont& font);

// The band of a selected or highlighted row (docs/ui-conventions.md,
// States): `band` filled with the accent (actionColor, translucent, fainter
// in an inactive window) and rounded at the control radius. The caller
// insets it (panel::kRowInset at the sides, 1 px above and below). The
// panels' trees (paintPanelRowBand) and the pop-up lists (a drop-down's
// list, a completer's, Command Search's: IconSizeStyle, mitcad#2084) paint
// their rows with it.
void paintRowBand(QPainter* painter, const QRectF& band, bool active = true);

// A selected row of a tree in a panel: a rounded band of the accent colour
// behind the whole row (paint it before the row, for the first column), and
// the option to paint the row with, without the style's own selection,
// focus frame and hover.
void paintPanelRowBand(QPainter* painter, const QStyleOptionViewItem& option, const QModelIndex& index);
QStyleOptionViewItem panelRowOption(const QStyleOptionViewItem& option);

// A selected row of a table drawn by a QTreeView (mitcad#2727, Edit
// Parameters): for the view's drawRow, the band behind `index`'s row across
// the viewport when any of its cells is selected, and the option to draw
// the row with (QTreeView::drawRow): the style's highlight and accent
// transparent and the highlighted text the text colour, so that every
// column's delegate paints its text as on an unselected row and nothing
// paints a square band; without the focus state either, so that no style
// frames or fills the current row square (mitcad#5611). The table's own
// palette is left as it is (its editors keep the selection colours of their
// text).
QStyleOptionViewItem paintTableRowBand(QPainter* painter, const QTreeView* tree, const QStyleOptionViewItem& option,
                                       const QModelIndex& index);

// A cell of such a table (mitcad#2955): the option to paint it with,
// `option` without the selected state, so that the cell's text is drawn in
// its usual colour on the band whatever the style does with a selected cell
// (a style may fill it and colour its text in colours of its own, not the
// palette's, which the band's transparent highlight does not reach). Nor
// the focus state (mitcad#5611): the view gives it to the current cell
// itself, whatever the row's option says, and a style marks it with a
// square frame or fill of its own, across the whole row of a spanned group
// row (Edit Parameters' "Published" while nothing is selected). A current
// row shows as the band once it is selected, as in the panels' trees.
QStyleOptionViewItem tableCellOption(const QStyleOptionViewItem& option);

// A column delegate of such a table: `Delegate` painting every cell with
// tableCellOption. Every column of the table uses one, its default delegate
// too.
template <class Delegate> class TableCellDelegate : public Delegate {
public:
  using Delegate::Delegate;

  void paint(QPainter* painter, const QStyleOptionViewItem& option, const QModelIndex& index) const override {
    Delegate::paint(painter, tableCellOption(option), index);
  }
};

// A tree in a panel: no frame, the panel's surface behind its rows (its base
// transparent), no selection marks of the style's beside the rows' bands
// (its Highlight and Accent transparent; no style sheet, so that the rest of
// its palette follows the theme), the bands repainted whole when the
// selection changes. Its delegate paints the bands (PanelRowDelegate, or one
// that calls the functions above).
void stylePanelTree(QTreeView* tree);

// A plain tree's rows in a panel: the band and at least kRowHeight; an
// editor in a row (a rename) with a background of its own.
class PanelRowDelegate : public TreeItemDelegate {
  Q_OBJECT

public:
  using TreeItemDelegate::TreeItemDelegate;

  void paint(QPainter* painter, const QStyleOptionViewItem& option, const QModelIndex& index) const override;
  QSize sizeHint(const QStyleOptionViewItem& option, const QModelIndex& index) const override;
};

// A plain list's rows in a card or popup (mitcad#2086's suggestion list,
// mitcad#5668's Measure History): the selected row the panels' accent band
// (paintPanelRowBand), a hovered row that is not selected a band of the same
// place and radius in HoverFill, both inset across the whole row; the
// style's own marks of them (its fill, focus frame and hover tint) left out.
// The style's own row height stays.
class PanelListRowDelegate : public QStyledItemDelegate {
public:
  using QStyledItemDelegate::QStyledItemDelegate;

  void paint(QPainter* painter, const QStyleOptionViewItem& option, const QModelIndex& index) const override;
};

// A plain list's rows so (mitcad#5668, Measure's History): its delegate a
// PanelListRowDelegate, its hovered rows tracked, the style's Highlight and
// Accent transparent so that nothing of the style's selection shows beside
// the band (only these roles are the list's own: the rest of its palette,
// its frame and its Base follow the theme), the bands repainted whole when
// the selection changes.
void stylePanelListRows(QAbstractItemView* list);

// A section's title in a panel (the Command panel's Autoselect): small grey
// text instead of a group box's frame, preserving its spelling.
class SectionTitle : public QWidget {
  Q_OBJECT

public:
  explicit SectionTitle(const QString& text, QWidget* parent = nullptr);

  QString text() const { return m_text; }
  // Another title (the selection card's row, mitcad#5947: "Add to study"
  // in the Simulate workspace, "Create" elsewhere).
  void setText(const QString& text);
  QSize sizeHint() const override;
  QSize minimumSizeHint() const override;

protected:
  void changeEvent(QEvent* event) override;
  void paintEvent(QPaintEvent* event) override;

private:
  QString m_text;
};

// A panel's close button (the small cross of the panels' title rows), for
// a small window's header of its own that looks like a panel's title row
// (Recent Commands, mitcad#4104). Shown always; no keyboard focus.
QAbstractButton* newPanelCloseButton(QWidget* parent = nullptr);

// A panel's title row: the dock's title in small grey text and its float
// and close buttons, which show while the mouse is over the row. A dock
// with a vertical title bar (the docked Timeline) gets a strip at its left
// with the buttons and no text. Clicks on the row go to the dock (QDockWidget
// moves, floats and docks it).
class PanelTitleBar : public QWidget {
  Q_OBJECT

public:
  explicit PanelTitleBar(QDockWidget* dock);

  // A button of the panel's own before the float and close buttons, always
  // shown (the browser's magnifier, mitcad#350); the title bar takes it over.
  void addButton(QAbstractButton* button);

  QSize sizeHint() const override;
  QSize minimumSizeHint() const override;

protected:
  void changeEvent(QEvent* event) override;
  void enterEvent(QEnterEvent* event) override;
  void leaveEvent(QEvent* event) override;
  void paintEvent(QPaintEvent* event) override;

private:
  bool vertical() const;
  void updateOrientation();
  void updateButtons();

  QDockWidget* m_dock;
  QAbstractButton* m_float = nullptr;
  QAbstractButton* m_close = nullptr;
  bool m_hovered = false;
  int m_extraWidth = 0; // the buttons added by addButton
};

// The row under a window's title bar that says whose design the window is
// (the Parameters window, mitcad#6769): the design's tag dot and name,
// painted as a floated panel's title row paints them (PanelTitleBar), on
// the row's palette. Hidden without a name. It carries its design as the
// docks do, in the properties of framework/DesignTags.hpp.
class DesignCueRow : public QWidget {
  Q_OBJECT

public:
  explicit DesignCueRow(QWidget* parent = nullptr);

  // The design's name, tag (-1 for none) and Tab Color override (invalid
  // for none); false when the row shows them already.
  bool setDesignCue(const QString& design, int tag, const QColor& override);
  // A control at the row's right end, which it takes over (mitcad#8100:
  // Keep visible); the name is elided before it.
  void setTrailing(QWidget* control);

  QSize sizeHint() const override;
  QSize minimumSizeHint() const override;

protected:
  void changeEvent(QEvent* event) override;
  void paintEvent(QPaintEvent* event) override;

private:
  int rightRoom() const; // what the name leaves free at the right
  QWidget* m_trailing = nullptr;
};

// Applies the look to a Docked main window and keeps it in step with the
// theme. Call it once, when the window's menus, toolbar and docks exist
// (MainWindow::createPanels); it is the window's child.
class WindowStyle : public QObject {
  Q_OBJECT

public:
  static void install(QMainWindow* window);

protected:
  bool eventFilter(QObject* watched, QEvent* event) override;

private:
  explicit WindowStyle(QMainWindow* window);

  void styleDock(QDockWidget* dock);
  void styleToolBar(QToolBar* bar);
  // Sets the palettes and style sheets of the current theme.
  void apply();
  // The Windows 11 frame (platform/WindowsFrame.hpp), once the window has its
  // native handle.
  void applyFrame();
  // The top-level window that shows the window when it is not one itself
  // (a document frame, mitcad#1172): watched, and in the window's colour.
  void watchHost();
  void styleHost();
  // The window's own style: the panels' gaps over the application's style,
  // made again when that changes (Qt's own style in Windows 10's dark
  // app mode, mitcad#1282).
  void followApplicationStyle();

  QPointer<QMainWindow> m_window;
  QStyle* m_gaps = nullptr; // the window's style, this object's child
  QString m_gapsBase;       // the application style's name under it
  QPointer<QWidget> m_host;
  QPointer<QToolBar> m_toolBar;
  bool m_toolBarSurface = true; // styleToolBar: false for the top bar (mitcad#2082)
  QList<QPointer<QDockWidget>> m_docks;
  QString m_font;          // the family set, or empty
  QString m_applied;       // the colours applied, as logged
  bool m_shown = false;
};

} // namespace mitcad
