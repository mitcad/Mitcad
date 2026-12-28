// SPDX-License-Identifier: MIT
#pragma once

// The Browser's row painting for another tree (mitcad#2427: the timeline's
// History list): the same delegate the Browser's rows have in the layout
// the window has (Floating: the sidebar's rounded selection band;
// Docked: the panels' row band), reading the same item data roles. Made in
// BrowserPanel.cpp, beside the delegates, so that there is one painting of
// a row.

#include <QColor>
#include <QIcon>
#include <QModelIndex>
#include <QRect>
#include <QStyleOptionViewItem>
#include <QtGlobal>

#include "BrowserPreferences.hpp"
#include "../framework/NoticeLevel.hpp"
#include "../framework/Theme.hpp"

class QAbstractItemView;
class QPainter;
class QStyledItemDelegate;

namespace mitcad::browserRows {

// The item data roles of the name column (BrowserPanel.cpp's own, checked
// equal there): a row's light bulb (bool: shown), its fx badge (the count
// of its properties that follow expressions), its name's colour role
// (int: a ColorRole), the owner's mark (bool, mitcad#1704), its
// component's colour bar (QColor, mitcad#1876) and the text its rename
// starts with and gives back, where that is not the row's text (QString,
// mitcad#2692, mitcad#7050).
constexpr int kEyeRole = Qt::UserRole + 1;
constexpr int kBindingsRole = Qt::UserRole + 4;
constexpr int kEyeTipRole = Qt::UserRole + 8;
constexpr int kTextRole = Qt::UserRole + 12;
constexpr int kOwnerMarkRole = Qt::UserRole + 15;
constexpr int kComponentColorRole = Qt::UserRole + 16;
constexpr int kEditNameRole = Qt::UserRole + 18;

// The Browser's delegate for the window's layout, owned by `view`, set as
// its item delegate.
QStyledItemDelegate* installDelegate(QAbstractItemView* view);
// The light bulb before the icon (Classic) or in the column at the row's
// right edge (Right), as Preferences › Display › Browser Show eye puts the
// Browser's (mitcad#2223).
void setEyeRight(QStyledItemDelegate* delegate, bool right);
// The rows' height with a spacing (mitcad#4121, Preferences › Display ›
// History list row spacing), as BrowserPanel::setRowSpacing gives the
// Browser's rows theirs (spacedBrowserRowHeight): this delegate's own, the
// Browser's delegate keeps its spacing. The view lays its rows out again
// itself (doItemsLayout).
void setSpacing(QStyledItemDelegate* delegate, BrowserRowSpacing spacing);

// Where the delegate draws a row's parts, in the view's viewport: its
// light bulb and its fx badge (empty without one). `option` is the view's
// item option with the row's rect.
struct RowParts {
  QRect eye;
  QRect fx;
  QRect name;
};
RowParts rowParts(const QStyledItemDelegate* delegate, const QStyleOptionViewItem& option,
                  const QModelIndex& index);

// A row's icon with a level's badge in its corner, as the Browser marks a
// failed or warned feature's row.
QIcon levelIcon(const QIcon& icon, NoticeLevel level);

// The component colour bar at a row's left (mitcad#1876), as the Browser
// paints it: in the fold arrow's place left of the row's `cell` (its
// visual rect in the viewport), `indentation` wide.
void paintComponentBar(QPainter* painter, const QRect& cell, int indentation, const QColor& color);

// The active component's header tint (mitcad#2618, Preferences > Display >
// Highlight the active component in the Browser): the component's colour
// (its bar's) at one intensity, translucent over the row's surface, so that
// it follows the theme: a pale tint on a light surface, a deep one on a dark
// surface. 25%: the most that keeps the rows' name colours (Text and the
// hidden rows' TextHidden) at least 4.5:1 on it in either theme with every
// component colour, also under the Rows background's hover tint (the unit
// test browser_active_highlight checks it). A hidden header on the tint
// keeps TextHidden in the Docked layout too, where other hidden names take
// the further TextHiddenDocked, which would not keep 4.5:1 on the tint
// (mitcad#4676, BrowserDelegate::shownNameRole).
inline constexpr double kActiveComponentTintAlpha = 0.25;
inline QColor activeComponentTint(QColor component) {
  if (component.isValid()) {
    component.setAlphaF(static_cast<float>(kActiveComponentTintAlpha));
  }
  return component;
}
// The tint as it shows over an opaque `surface`: what the row's text is
// read on.
inline QColor activeComponentTintOn(const QColor& component, const QColor& surface,
                                    double alpha = kActiveComponentTintAlpha) {
  const double a = alpha;
  const auto mix = [a](int top, int under) { return qRound(a * top + (1.0 - a) * under); };
  return QColor(mix(component.red(), surface.red()), mix(component.green(), surface.green()),
                mix(component.blue(), surface.blue()));
}
// The tint's opacity for `component` in a light or a dark theme
// (mitcad#3134): kActiveComponentTintAlpha for every Default color; less for
// a color so dark on a light theme or so light on a dark one (an accessible
// or a custom component palette's) that the names (Text, TextHidden) would
// read under 4.5:1 on its 25% over the theme's Surface, also under the Rows
// background's hover tint (the text at 8%): the largest hundredth below
// that keeps them, 0 when none does.
inline double activeComponentTintAlpha(const QColor& component, bool dark) {
  const QColor surface = themeColor(ColorRole::Surface, dark);
  const QColor text = themeColor(ColorRole::Text, dark);
  const QColor hidden = themeColor(ColorRole::TextHidden, dark);
  for (int percent = qRound(kActiveComponentTintAlpha * 100.0); percent > 0; --percent) {
    const double alpha = percent / 100.0;
    const QColor shown = activeComponentTintOn(component, surface, alpha);
    const QColor hovered = activeComponentTintOn(text, shown, 0.08);
    if (contrastRatio(text, shown) >= 4.5 && contrastRatio(hidden, shown) >= 4.5 &&
        contrastRatio(text, hovered) >= 4.5 && contrastRatio(hidden, hovered) >= 4.5) {
      return alpha;
    }
  }
  return 0.0;
}
// The tint of `component` at the opacity activeComponentTintAlpha gives it
// in the theme of `dark`.
inline QColor activeComponentTint(QColor component, bool dark) {
  if (component.isValid()) {
    component.setAlphaF(static_cast<float>(activeComponentTintAlpha(component, dark)));
  }
  return component;
}

} // namespace mitcad::browserRows
