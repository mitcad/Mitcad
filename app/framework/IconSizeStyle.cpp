// SPDX-License-Identifier: MIT
#include "framework/IconSizeStyle.hpp"

#include <algorithm>
#include <initializer_list>

#include <QAbstractItemView>
#include <QApplication>
#include <QColor>
#include <QPainter>
#include <QPalette>
#include <QPen>
#include <QPlainTextEdit>
#include <QPointF>
#include <QPolygonF>
#include <QPushButton>
#include <QRect>
#include <QRectF>
#include <QStyle>
#include <QStyleFactory>
#include <QStyleOption>
#include <QStyleOptionMenuItem>
#include <QStyleOptionViewItem>
#include <QTextEdit>
#include <QVariant>
#include <QWidget>

#include "framework/PanelIcons.hpp"
#include "framework/Theme.hpp"
#include "framework/UiSizes.hpp"
#include "framework/WindowStyle.hpp"

namespace mitcad {

IconSizeStyle::IconSizeStyle(QStyle* base) : QProxyStyle(base) {}

int IconSizeStyle::pixelMetric(PixelMetric metric, const QStyleOption* option, const QWidget* widget) const {
  if (m_depth > 0 || !iconSizeMetric(metric)) {
    return QProxyStyle::pixelMetric(metric, option, widget);
  }
  // A command's panel at its own size (mitcad#7665).
  const int percent = iconPercentIn(widget);
  if (percent == kDefaultUiSize) {
    return QProxyStyle::pixelMetric(metric, option, widget);
  }
  ++m_depth;
  const int pixels = QProxyStyle::pixelMetric(metric, option, widget);
  --m_depth;
  return pixels > 0 ? ui_sizes_detail::atPercent(pixels, percent) : pixels;
}

namespace {

// A menu's row (mitcad#5565): a menu's, a context menu's or a submenu's,
// and a combo box's menu-like list (QComboMenuDelegate: the list of a combo
// box that is not editable where the style shows it as a menu, Qt's own
// style's), which draws its rows as menu items with the combo box as the
// widget. Its separators are no rows.
bool menuRow(QStyle::ControlElement element, const QStyleOptionMenuItem& item) {
  return element == QStyle::CE_MenuItem && item.menuItemType != QStyleOptionMenuItem::Separator;
}

// The band of a highlighted pop-up row in `row`, inset as a panel's
// (docs/ui-conventions.md, States). A view's row reaches across its
// viewport, over every column.
QRectF popupRowBand(const QRect& row, const QWidget* widget) {
  int left = row.left();
  int right = row.right() + 1;
  if (const auto* view = qobject_cast<const QAbstractItemView*>(widget)) {
    left = 0;
    right = std::max(right, view->viewport()->width());
  }
  return QRectF(left + panel::kRowInset, row.top() + 1, std::max(0, right - left - 2 * panel::kRowInset),
                row.height() - 2);
}

// `color` at `alpha` (0..1) of its own opacity.
QColor faded(QColor color, double alpha) {
  color.setAlphaF(static_cast<float>(color.alphaF() * alpha));
  return color;
}

// The fill of a check box's or a radio button's indicator: the field's,
// tinted with the text while it is pressed.
QColor indicatorFill(const QStyleOption& option) {
  const QColor base = option.palette.color(QPalette::Base);
  if (!option.state.testFlag(QStyle::State_Sunken)) {
    return base;
  }
  const QColor text = option.palette.color(QPalette::Text);
  return QColor((base.red() * 85 + text.red() * 15) / 100, (base.green() * 85 + text.green() * 15) / 100,
                (base.blue() * 85 + text.blue() * 15) / 100);
}

// The ring of a check box or a radio button: FieldBorder, the accent while
// the keyboard moved the focus to it, half as strong when disabled.
QColor indicatorRing(const QStyleOption& option) {
  const bool keyboardFocus =
      option.state.testFlag(QStyle::State_HasFocus) && option.state.testFlag(QStyle::State_KeyboardFocusChange);
  const QColor ring =
      keyboardFocus ? accentColor(option.palette) : themeColor(ColorRole::FieldBorder, option.palette);
  return option.state.testFlag(QStyle::State_Enabled) ? ring : faded(ring, 0.5);
}

// The check mark, the dash and the dot: the text colour (the disabled one).
QColor indicatorMark(const QStyleOption& option) {
  return option.palette.color(option.state.testFlag(QStyle::State_Enabled) ? QPalette::Normal : QPalette::Disabled,
                              QPalette::Text);
}

void drawRadioIndicator(QPainter* painter, const QStyleOption& option) {
  const QRectF box(option.rect);
  const double side = std::min(box.width(), box.height());
  if (side < 4.0) {
    return;
  }
  const QPointF centre = box.center();
  // A 1.5 px ring whose outer edge is a quarter pixel outside the box: a
  // 1 px antialiased circle covers no pixel whole (its outermost read
  // about 85 % of the ring's colour, 2.9:1 on a light field), this one
  // covers the outermost pixels at its sides whole (mitcad#2727).
  constexpr double kRing = 1.5;
  const double radius = side / 2.0 + 0.25 - kRing / 2.0;
  painter->save();
  painter->setRenderHint(QPainter::Antialiasing);
  painter->setPen(QPen(indicatorRing(option), kRing));
  painter->setBrush(indicatorFill(option));
  painter->drawEllipse(centre, radius, radius);
  if (option.state.testFlag(QStyle::State_On)) {
    const double dot = std::max(1.5, side * 0.2);
    painter->setPen(Qt::NoPen);
    painter->setBrush(indicatorMark(option));
    painter->drawEllipse(centre, dot, dot);
  }
  painter->restore();
}

void drawCheckIndicator(QPainter* painter, const QStyleOption& option) {
  const QRectF box = QRectF(option.rect).adjusted(0.5, 0.5, -0.5, -0.5);
  if (box.width() < 4.0 || box.height() < 4.0) {
    return;
  }
  painter->save();
  painter->setRenderHint(QPainter::Antialiasing);
  painter->setPen(QPen(indicatorRing(option), 1.0));
  painter->setBrush(indicatorFill(option));
  painter->drawRoundedRect(box, 2.0, 2.0);
  const double w = box.width();
  const double h = box.height();
  QPen mark(indicatorMark(option), std::max(1.5, std::min(w, h) / 7.0), Qt::SolidLine, Qt::RoundCap, Qt::RoundJoin);
  painter->setPen(mark);
  painter->setBrush(Qt::NoBrush);
  if (option.state.testFlag(QStyle::State_NoChange)) {
    painter->drawLine(QPointF(box.left() + w * 0.25, box.center().y()), QPointF(box.right() - w * 0.25, box.center().y()));
  } else if (option.state.testFlag(QStyle::State_On)) {
    const QPointF points[] = {QPointF(box.left() + w * 0.22, box.top() + h * 0.52),
                              QPointF(box.left() + w * 0.42, box.top() + h * 0.72),
                              QPointF(box.left() + w * 0.78, box.top() + h * 0.30)};
    painter->drawPolyline(points, 3);
  }
  painter->restore();
}

// The primary button's panel: the accent of the control radius.
void drawPrimaryPanel(QPainter* painter, const QStyleOption& option) {
  QColor fill = accentColor(option.palette);
  if (option.state.testFlag(QStyle::State_Sunken) || option.state.testFlag(QStyle::State_On)) {
    fill = fill.darker(118);
  } else if (option.state.testFlag(QStyle::State_MouseOver)) {
    fill = fill.lighter(108);
  }
  const QRectF box = QRectF(option.rect).adjusted(0.5, 0.5, -0.5, -0.5);
  const double radius = std::min<double>(kControlRadius, box.height() / 2.0);
  painter->save();
  painter->setRenderHint(QPainter::Antialiasing);
  painter->setPen(Qt::NoPen);
  painter->setBrush(fill);
  painter->drawRoundedRect(box, radius, radius);
  if (option.state.testFlag(QStyle::State_HasFocus) && option.state.testFlag(QStyle::State_KeyboardFocusChange)) {
    // The focus inside the fill, in the label's colour.
    painter->setPen(QPen(faded(accentTextColor(option.palette), 0.7), 1.0));
    painter->setBrush(Qt::NoBrush);
    painter->drawRoundedRect(box.adjusted(2.0, 2.0, -2.0, -2.0), std::max(0.0, radius - 2.0),
                             std::max(0.0, radius - 2.0));
  }
  painter->restore();
}

} // namespace

void IconSizeStyle::drawControl(ControlElement element, const QStyleOption* option, QPainter* painter,
                                const QWidget* widget) const {
  // The primary button's label on its accent (mitcad#2727).
  if (element == CE_PushButtonLabel && primaryButton(option, widget) && popupBorderStyle(baseStyle())) {
    if (const auto* button = qstyleoption_cast<const QStyleOptionButton*>(option)) {
      QStyleOptionButton label = *button;
      const QColor text = accentTextColor(button->palette);
      for (const QPalette::ColorGroup group : {QPalette::Active, QPalette::Inactive}) {
        label.palette.setColor(group, QPalette::ButtonText, text);
      }
      QProxyStyle::drawControl(element, &label, painter, widget);
      return;
    }
  }
  if (option != nullptr && option->state.testFlag(State_Selected)) {
    const auto* menuItem =
        element == CE_MenuItem ? qstyleoption_cast<const QStyleOptionMenuItem*>(option) : nullptr;
    if (menuItem != nullptr && menuRow(element, *menuItem)) {
      // A disabled row a menu highlights (a style's
      // SH_Menu_AllowActiveAndDisabled) shows no band, as the styles draw
      // none for it.
      if (menuItem->state.testFlag(State_Enabled)) {
        paintRowBand(painter, popupRowBand(menuItem->rect, nullptr));
      }
      QStyleOptionMenuItem plain = *menuItem;
      plain.state &= ~(State_Selected | State_MouseOver);
      QProxyStyle::drawControl(element, &plain, painter, widget);
      return;
    }
    if (element == CE_ItemViewItem && popupList(widget)) {
      if (const auto* item = qstyleoption_cast<const QStyleOptionViewItem*>(option)) {
        // Once a row, with its first cell (a tree's other columns come after
        // it and paint over the band only their text).
        if (item->viewItemPosition != QStyleOptionViewItem::Middle &&
            item->viewItemPosition != QStyleOptionViewItem::End) {
          paintRowBand(painter, popupRowBand(item->rect, widget));
        }
        // Without the style's own marks of it: its fill, its focus frame, and
        // the hover tint some styles (Windows 11) add to the row under the
        // mouse, which a drop-down highlights.
        QStyleOptionViewItem plain = *item;
        plain.state &= ~(State_Selected | State_HasFocus | State_MouseOver);
        QProxyStyle::drawControl(element, &plain, painter, widget);
        return;
      }
    }
  }
  QProxyStyle::drawControl(element, option, painter, widget);
}

void IconSizeStyle::drawPrimitive(PrimitiveElement element, const QStyleOption* option, QPainter* painter,
                                  const QWidget* widget) const {
  // The corner between a scroll area's two bars on a card (mitcad#5571):
  // the card's material, as under the bars.
  if (element == PE_PanelScrollAreaCorner && cardScrollBarBack(widget) != CardScrollBarBack::None) {
    return;
  }
  // A tree's row background (its branch, the room after its last column),
  // which a style fills with the highlight colour on a selected row.
  if (element == PE_PanelItemViewRow && option != nullptr && option->state.testFlag(State_Selected) &&
      popupList(widget)) {
    if (const auto* item = qstyleoption_cast<const QStyleOptionViewItem*>(option)) {
      QStyleOptionViewItem plain = *item;
      plain.state &= ~(State_Selected | State_HasFocus);
      QProxyStyle::drawPrimitive(element, &plain, painter, widget);
      return;
    }
  }
  // Fields, indicators and the primary button over the portable style
  // (mitcad#2727).
  if (option != nullptr && painter != nullptr && popupBorderStyle(baseStyle())) {
    switch (element) {
    case PE_IndicatorRadioButton:
      drawRadioIndicator(painter, *option);
      return;
    case PE_IndicatorCheckBox:
      drawCheckIndicator(painter, *option);
      return;
    case PE_PanelButtonCommand:
      if (primaryButton(option, widget)) {
        drawPrimaryPanel(painter, *option);
        return;
      }
      break;
    default:
      if (fieldFrameElement(element, widget) && !option->state.testFlag(State_HasFocus)) {
        QProxyStyle::drawPrimitive(element, option, painter, widget);
        drawFieldFrame(painter, option->rect, option->palette);
        return;
      }
      break;
    }
  }
  QProxyStyle::drawPrimitive(element, option, painter, widget);
  // The popups' border over what the style drew: the portable style's own
  // frame is the window's colour darkened. (A combo box's container goes
  // through here twice, its frame being a menu panel there: the same band
  // twice.) A highlighted row's band is inset inside the list, so it leaves
  // the border whole.
  if (option != nullptr && painter != nullptr && popupFrameElement(element, widget) &&
      popupBorderStyle(baseStyle())) {
    drawPopupBorder(painter, option->rect, option->palette);
  }
}

void IconSizeStyle::drawComplexControl(ComplexControl control, const QStyleOptionComplex* option, QPainter* painter,
                                       const QWidget* widget) const {
  // A scroll bar on a card's material (mitcad#5571): no track of its own.
  if (control == CC_ScrollBar && painter != nullptr && qstyleoption_cast<const QStyleOptionSlider*>(option) != nullptr &&
      QProxyStyle::styleHint(SH_ScrollBar_Transient, option, widget) == 0) {
    const CardScrollBarBack back = cardScrollBarBack(widget);
    if (back != CardScrollBarBack::None) {
      drawCardScrollBar(option, painter, widget, back == CardScrollBarBack::Box);
      return;
    }
  }
  QProxyStyle::drawComplexControl(control, option, painter, widget);
  if (control != CC_SpinBox || painter == nullptr || !popupBorderStyle(baseStyle())) {
    return;
  }
  // A spin box's frame (mitcad#2727), the style's focus ring left as it is.
  if (const auto* spin = qstyleoption_cast<const QStyleOptionSpinBox*>(option)) {
    if (spin->frame && !spin->state.testFlag(State_HasFocus)) {
      drawFieldFrame(painter, spin->rect, spin->palette);
    }
  }
}

int IconSizeStyle::styleHint(StyleHint hint, const QStyleOption* option, const QWidget* widget,
                             QStyleHintReturn* returnData) const {
#ifdef Q_OS_MACOS
  // The system has no mnemonics, and Qt takes no Alt shortcuts there.
  if (hint == SH_UnderlineShortcut) {
    return 0;
  }
#endif
  // An open submenu stays open while the pointer is off every menu
  // (mitcad#2998, GitHub #997): the submenu's leaving the menus does not
  // start the menu's timer that closes it (the styles of Windows and Linux
  // start it; the timer ran out after the menu delay and closed File
  // under the ☰ menu). Another entry, a command, a key or a click outside
  // still closes it. The menus read it as they are made.
  if (hint == SH_Menu_SubMenuDontStartSloppyOnLeave) {
    return 1;
  }
  // A dialog's standard buttons (OK, Cancel, Apply, Close, Yes, No and the
  // rest of a button box's or a message box's) are text only on every
  // platform (mitcad#5569, docs/ui-conventions.md, Buttons): Qt's GTK
  // platform theme otherwise gives them its red cross and green check, a
  // status colour as decoration. A button box reads the hint as it makes
  // its buttons, from its own style then.
  if (hint == SH_DialogButtonBox_ButtonsHaveIcons) {
    return 0;
  }
  return QProxyStyle::styleHint(hint, option, widget, returnData);
}

namespace {

// A scroll bar's arrow on a card (mitcad#5571): a small triangle centred in
// `rect`, pointing in `direction` (Qt::UpArrow and so on).
void drawCardArrow(QPainter* painter, const QRectF& rect, Qt::ArrowType direction, const QColor& color) {
  const qreal half = std::max(2.0, std::min(rect.width(), rect.height()) * 0.22);
  const QPointF c = rect.center();
  QPolygonF arrow;
  switch (direction) {
  case Qt::UpArrow:
    arrow << QPointF(c.x() - half, c.y() + half / 2) << QPointF(c.x() + half, c.y() + half / 2)
          << QPointF(c.x(), c.y() - half / 2);
    break;
  case Qt::DownArrow:
    arrow << QPointF(c.x() - half, c.y() - half / 2) << QPointF(c.x() + half, c.y() - half / 2)
          << QPointF(c.x(), c.y() + half / 2);
    break;
  case Qt::LeftArrow:
    arrow << QPointF(c.x() + half / 2, c.y() - half) << QPointF(c.x() + half / 2, c.y() + half)
          << QPointF(c.x() - half / 2, c.y());
    break;
  default:
    arrow << QPointF(c.x() - half / 2, c.y() - half) << QPointF(c.x() - half / 2, c.y() + half)
          << QPointF(c.x() + half / 2, c.y());
    break;
  }
  painter->setPen(Qt::NoPen);
  painter->setBrush(color);
  painter->drawPolygon(arrow);
}

} // namespace

void IconSizeStyle::drawCardScrollBar(const QStyleOptionComplex* option, QPainter* painter, const QWidget* widget,
                                      bool box) const {
  const auto* bar = qstyleoption_cast<const QStyleOptionSlider*>(option);
  if (bar == nullptr || painter == nullptr) {
    return;
  }
  painter->save();
  painter->setRenderHint(QPainter::Antialiasing);
  // A bare card: the bar's own box of the card's material, as a row's.
  if (box && bar->rect.width() > 1 && bar->rect.height() > 1) {
    const qreal hairline = 1.0 / std::max<qreal>(1.0, painter->device()->devicePixelRatioF());
    const QRectF outline =
        QRectF(bar->rect).adjusted(hairline / 2, hairline / 2, -hairline / 2, -hairline / 2);
    const qreal radius = std::min<qreal>(kControlRadius, std::min(outline.width(), outline.height()) / 2);
    painter->setPen(QPen(cardBorderColor(bar->palette), hairline));
    painter->setBrush(cardFillColor(bar->palette));
    painter->drawRoundedRect(outline, radius, radius);
  }
  if (!popupBorderStyle(baseStyle())) {
    // Another style: its own arrows and handle, without the track.
    painter->restore();
    QStyleOptionSlider plain = *bar;
    plain.subControls &= ~(SC_ScrollBarGroove | SC_ScrollBarAddPage | SC_ScrollBarSubPage);
    QProxyStyle::drawComplexControl(CC_ScrollBar, &plain, painter, widget);
    return;
  }
  const bool enabled = bar->state.testFlag(State_Enabled);
  const bool horizontal = bar->orientation == Qt::Horizontal;
  const bool sunken = bar->state.testFlag(State_Sunken);
  const QColor text = bar->palette.color(QPalette::WindowText);
  // The arrows, where the style puts them (a click there still steps).
  const bool reversed = horizontal && bar->direction == Qt::RightToLeft;
  const struct {
    SubControl part;
    Qt::ArrowType direction;
  } arrows[] = {
      {SC_ScrollBarSubLine, horizontal ? (reversed ? Qt::RightArrow : Qt::LeftArrow) : Qt::UpArrow},
      {SC_ScrollBarAddLine, horizontal ? (reversed ? Qt::LeftArrow : Qt::RightArrow) : Qt::DownArrow},
  };
  for (const auto& arrow : arrows) {
    if (!bar->subControls.testFlag(arrow.part)) {
      continue;
    }
    const QRect rect = subControlRect(CC_ScrollBar, bar, arrow.part, widget);
    if (rect.width() < 2 || rect.height() < 2) {
      continue;
    }
    const QRectF cell = QRectF(rect).adjusted(1, 1, -1, -1);
    if (enabled && bar->activeSubControls.testFlag(arrow.part)) {
      const qreal radius = std::min<qreal>(kControlRadius, std::min(cell.width(), cell.height()) / 2);
      painter->setPen(Qt::NoPen);
      painter->setBrush(faded(text, sunken ? 0.16 : 0.08));
      painter->drawRoundedRect(cell, radius, radius);
    }
    drawCardArrow(painter, cell, arrow.direction, faded(text, enabled ? 0.65 : 0.3));
  }
  // The handle: a rounded bar inset across the scroll bar.
  if (bar->subControls.testFlag(SC_ScrollBarSlider) && bar->maximum > bar->minimum) {
    const QRect rect = subControlRect(CC_ScrollBar, bar, SC_ScrollBarSlider, widget);
    const int across = horizontal ? rect.height() : rect.width();
    const int inset = std::clamp(across / 4, 1, 4);
    const QRectF handle = horizontal ? QRectF(rect).adjusted(1, inset, -1, -inset)
                                     : QRectF(rect).adjusted(inset, 1, -inset, -1);
    if (handle.width() > 0 && handle.height() > 0) {
      const bool active = bar->activeSubControls.testFlag(SC_ScrollBarSlider);
      double alpha = 0.32;
      if (!enabled) {
        alpha = 0.16;
      } else if (active && sunken) {
        alpha = 0.6;
      } else if (active && bar->state.testFlag(State_MouseOver)) {
        alpha = 0.46;
      }
      const qreal radius = std::min(handle.width(), handle.height()) / 2;
      painter->setPen(Qt::NoPen);
      painter->setBrush(faded(text, alpha));
      painter->drawRoundedRect(handle, radius, radius);
    }
  }
  painter->restore();
}

void IconSizeStyle::polish(QPalette& palette) {
  QProxyStyle::polish(palette);
#ifndef Q_OS_MACOS
  // The accent, not the platform's highlight (mitcad#5565): Qt polishes the
  // platform's palette and its palettes of widget classes with the
  // application's style. macOS keeps the system's accent (Colors rule 10).
  setAccentHighlight(palette);
#endif
}

bool primaryButton(const QStyleOption* option, const QWidget* widget) {
  const auto* button = qstyleoption_cast<const QStyleOptionButton*>(option);
  if (button == nullptr || !button->state.testFlag(QStyle::State_Enabled) ||
      button->features.testFlag(QStyleOptionButton::Flat)) {
    return false;
  }
  if (qobject_cast<const QPushButton*>(widget) != nullptr) {
    const QVariant marked = widget->property(kPrimaryButtonProperty);
    if (marked.isValid()) {
      return marked.toBool();
    }
  }
  return button->features.testFlag(QStyleOptionButton::DefaultButton);
}

bool fieldFrameElement(QStyle::PrimitiveElement element, const QWidget* widget) {
  switch (element) {
  case QStyle::PE_FrameLineEdit: // a text field's frame
    return true;
  case QStyle::PE_Frame: // a text edit's (a frame's StyledPanel)
    return qobject_cast<const QTextEdit*>(widget) != nullptr || qobject_cast<const QPlainTextEdit*>(widget) != nullptr;
  default:
    return false;
  }
}

void drawFieldFrame(QPainter* painter, const QRect& rect, const QPalette& palette) {
  if (painter == nullptr || rect.width() < 3 || rect.height() < 3) {
    return;
  }
  painter->save();
  painter->setRenderHint(QPainter::Antialiasing);
  painter->setPen(QPen(themeColor(ColorRole::FieldBorder, palette), 1.0));
  painter->setBrush(Qt::NoBrush);
  // The pen's middle half a pixel inside: the edge pixels whole.
  painter->drawRoundedRect(QRectF(rect).adjusted(0.5, 0.5, -0.5, -0.5), 2.0, 2.0);
  painter->restore();
}

bool popupList(const QWidget* widget) {
  if (qobject_cast<const QAbstractItemView*>(widget) == nullptr) {
    return false;
  }
  const QWidget* window = widget->window();
  return window != nullptr && window->windowType() == Qt::Popup;
}

CardScrollBarBack cardScrollBarBack(const QWidget* widget) {
  // Up to the window: a popup (a drop-down's list) paints its own panel.
  for (const QWidget* each = widget; each != nullptr; each = each->isWindow() ? nullptr : each->parentWidget()) {
    const QVariant material = each->property(kCardMaterialProperty);
    if (material.isValid()) {
      return material.toBool() ? CardScrollBarBack::Material : CardScrollBarBack::Box;
    }
  }
  return CardScrollBarBack::None;
}

bool popupBorderStyle(const QStyle* style) {
  for (int depth = 0; style != nullptr && depth < 8; ++depth) {
    if (style->inherits("QFusionStyle")) {
      return true;
    }
    const auto* proxy = qobject_cast<const QProxyStyle*>(style);
    style = proxy != nullptr ? proxy->baseStyle() : nullptr;
  }
  return false;
}

bool popupFrameElement(QStyle::PrimitiveElement element, const QWidget* widget) {
  switch (element) {
  case QStyle::PE_PanelMenu: // a menu's panel; the portable style's combo box popup container
  case QStyle::PE_FrameMenu: // a menu's frame, where the style gives it a width
    return true;
  case QStyle::PE_Frame: // a popup window's frame: a completer's list, the combo box's container
    return widget != nullptr && widget->windowType() == Qt::Popup;
  default:
    return false;
  }
}

void drawPopupBorder(QPainter* painter, const QRect& rect, const QPalette& palette) {
  if (painter == nullptr || rect.width() < 1 || rect.height() < 1) {
    return;
  }
  // Filled bands, not a pen: whole pixels at any device pixel ratio.
  const QColor color = themeColor(ColorRole::PopupBorder, palette);
  painter->fillRect(QRect(rect.left(), rect.top(), rect.width(), 1), color);
  painter->fillRect(QRect(rect.left(), rect.bottom(), rect.width(), 1), color);
  painter->fillRect(QRect(rect.left(), rect.top(), 1, rect.height()), color);
  painter->fillRect(QRect(rect.right(), rect.top(), 1, rect.height()), color);
}

bool iconSizeMetric(QStyle::PixelMetric metric) {
  switch (metric) {
  case QStyle::PM_SmallIconSize:       // menus, combo boxes, item views, line edits
  case QStyle::PM_LargeIconSize:       // icon views
  case QStyle::PM_IconViewIconSize:
  case QStyle::PM_ListViewIconSize:
  case QStyle::PM_ToolBarIconSize:     // tool bars and their buttons
  case QStyle::PM_ButtonIconSize:      // push and tool buttons
  case QStyle::PM_TabBarIconSize:
  case QStyle::PM_MessageBoxIconSize:
  case QStyle::PM_LineEditIconSize:    // a line edit's actions and clear button
    return true;
  default:
    return false;
  }
}

QString styleKey(const QStyle* style) {
  // A proxy's base is made on demand (Qt's default) when it has none.
  for (int depth = 0; style != nullptr && depth < 8; ++depth) {
    if (!style->name().isEmpty()) {
      return style->name();
    }
    const auto* proxy = qobject_cast<const QProxyStyle*>(style);
    style = proxy != nullptr ? proxy->baseStyle() : nullptr;
  }
  return QString();
}

QString applicationStyleKey() { return styleKey(QApplication::style()); }

bool applicationStyleWrapped() { return dynamic_cast<const IconSizeStyle*>(QApplication::style()) != nullptr; }

bool setApplicationStyle(const QString& key) {
  QStyle* base = QStyleFactory::create(key);
  if (base == nullptr) {
    return false;
  }
  QApplication::setStyle(new IconSizeStyle(base));
#ifndef Q_OS_MACOS
  // The platform's palettes of widget classes in the accent (mitcad#5565),
  // also where Qt kept the ones it made under the style before: such a
  // palette is polished by the new style as it is set again.
  for (const char* widgetClass : {"QMenu", "QMenuBar", "QLineEdit", "QTextEdit", "QTextControl", "QAbstractItemView",
                                  "QAbstractButton", "QCheckBox", "QRadioButton", "QToolButton", "QTabBar",
                                  "QHeaderView", "QComboBox", "QLabel", "QGroupBox", "QMessageBoxLabel"}) {
    QPalette palette = QApplication::palette(widgetClass);
    if (!palette.isCopyOf(QApplication::palette()) && !accentHighlightProblem(palette).isEmpty()) {
      setAccentHighlight(palette);
      QApplication::setPalette(palette, widgetClass);
    }
  }
#endif
  return true;
}

QString applyIconSizeToApplicationStyle() {
  const QString key = applicationStyleKey();
  const int percent = ui_sizes_detail::iconPercent;
  if (applicationStyleWrapped()) {
    return QStringLiteral("%1 with the style's icons at %2%").arg(key).arg(percent);
  }
  if (key.isEmpty() || !setApplicationStyle(key)) {
    return QStringLiteral("%1, not wrapped (Qt has no style of that name)")
        .arg(key.isEmpty() ? QStringLiteral("unknown") : key);
  }
  return QStringLiteral("%1 with the style's icons at %2%").arg(applicationStyleKey()).arg(percent);
}

} // namespace mitcad
