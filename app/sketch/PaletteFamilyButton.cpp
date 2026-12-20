// SPDX-License-Identifier: MIT
#include "PaletteFamilyButton.hpp"

#include <QAction>
#include <QCursor>
#include <QDebug>
#include <QFocusEvent>
#include <QIcon>
#include <QKeyEvent>
#include <QKeySequence>
#include <QMenu>
#include <QMouseEvent>
#include <QPainter>
#include <QPainterPath>
#include <QPointer>
#include <QStyleOptionToolButton>
#include <QStylePainter>

#include <algorithm>

#include "../framework/Theme.hpp"

namespace mitcad::sketch {

namespace {

// How long the pointer rests on the corner before the menu opens.
constexpr int kRestMs = 350;

QString yesNo(bool value) { return value ? QStringLiteral("yes") : QStringLiteral("no"); }

// A button's menu corner: its lower right part.
QRect menuCorner(const QWidget* button) {
  const int side = std::max(10, std::min(button->width(), button->height()) * 2 / 5);
  return QRect(button->width() - side, button->height() - side, side, side);
}

// The menu's affordance in `corner`: a small triangle in the corner's lower
// right, in the accent color while `hot`.
void paintCornerTriangle(QPainter& painter, const QWidget* button, const QRect& corner, bool hot) {
  const qreal side = std::max(5.0, corner.width() * 0.5);
  const QPointF end(corner.right() - 1.5, corner.bottom() - 1.5);
  QPainterPath triangle;
  triangle.moveTo(end.x(), end.y() - side);
  triangle.lineTo(end);
  triangle.lineTo(end.x() - side, end.y());
  triangle.closeSubpath();
  const QPalette& palette = button->palette();
  const QColor color = hot && button->isEnabled()
                           ? accentColor(palette)
                           : palette.color(button->isEnabled() ? QPalette::Active : QPalette::Disabled,
                                           QPalette::ButtonText);
  painter.setRenderHint(QPainter::Antialiasing);
  painter.fillPath(triangle, color);
}

// For UI tests (mitcad#5548): the keyboard came to a palette button (Tab,
// Shift+Tab), not back to it as a menu closed.
void logKeyboardFocus(const QWidget* button, const QFocusEvent* event) {
  if (event->reason() != Qt::PopupFocusReason) {
    qDebug().noquote() << QStringLiteral("Palette %1 has the keyboard").arg(button->objectName());
  }
}

} // namespace

PaletteFamilyButton::PaletteFamilyButton(QWidget* parent) : QToolButton(parent) {
  // A held press opens the menu as well; the style draws no arrow of its
  // own (paintEvent): the corner's triangle is the affordance.
  setPopupMode(QToolButton::DelayedPopup);
  setMouseTracking(true);
  setAttribute(Qt::WA_Hover);
  // Tab reaches it, a click does not take the focus from the view.
  setFocusPolicy(Qt::TabFocus);
  m_rest.setSingleShot(true);
  m_rest.setInterval(kRestMs);
  connect(&m_rest, &QTimer::timeout, this, [this] {
    const bool under = underMouse();
    const bool inCorner = cornerRect().contains(mapFromGlobal(QCursor::pos()));
    if (m_restArmed && isEnabled() && under && inCorner) {
      openMenu(QStringLiteral("hover"));
      return;
    }
    // For UI tests (mitcad#3403): why a rest on the corner did not open the
    // menu.
    qDebug().noquote() << QStringLiteral("Palette %1 rest without its menu: armed %2, enabled %3, under the pointer "
                                         "%4, pointer in the corner %5")
                              .arg(objectName(), yesNo(m_restArmed), yesNo(isEnabled()), yesNo(under), yesNo(inCorner));
  });
}

void PaletteFamilyButton::setVariant(QAction* action) {
  QAction* earlier = defaultAction();
  if (action == nullptr || earlier == action) {
    return;
  }
  // setDefaultAction adds the action and keeps the earlier one: taken off
  // first, so that the button has the variant's action alone.
  if (earlier != nullptr) {
    removeAction(earlier);
  }
  setDefaultAction(action);
  update();
}

QRect PaletteFamilyButton::cornerRect() const { return menuCorner(this); }

void PaletteFamilyButton::paintEvent(QPaintEvent* /*event*/) {
  QStylePainter painter(this);
  QStyleOptionToolButton option;
  initStyleOption(&option);
  // The style's menu arrow would take room from the icon or sit where the
  // style puts it: the corner's triangle below instead.
  option.features &= ~QStyleOptionToolButton::HasMenu;
  painter.drawComplexControl(QStyle::CC_ToolButton, option);
  if (menu() == nullptr) {
    return;
  }
  paintCornerTriangle(painter, this, cornerRect(), m_cornerHot);
}

void PaletteFamilyButton::mousePressEvent(QMouseEvent* event) {
  if (event->button() == Qt::LeftButton && menu() != nullptr && cornerRect().contains(event->position().toPoint())) {
    m_rest.stop();
    openMenu(QStringLiteral("click"));
    event->accept();
    return;
  }
  QToolButton::mousePressEvent(event);
}

void PaletteFamilyButton::mouseMoveEvent(QMouseEvent* event) {
  const bool inCorner = cornerRect().contains(event->position().toPoint());
  setCornerHot(inCorner);
  if (!inCorner) {
    m_rest.stop();
    m_restArmed = true;
  } else if (m_restArmed && event->buttons() == Qt::NoButton && !m_rest.isActive()) {
    m_rest.start();
  }
  QToolButton::mouseMoveEvent(event);
}

void PaletteFamilyButton::leaveEvent(QEvent* event) {
  m_rest.stop();
  m_restArmed = true;
  setCornerHot(false);
  QToolButton::leaveEvent(event);
}

void PaletteFamilyButton::focusInEvent(QFocusEvent* event) {
  logKeyboardFocus(this, event);
  QToolButton::focusInEvent(event);
}

void PaletteFamilyButton::keyPressEvent(QKeyEvent* event) {
  const int key = event->key();
  if (menu() != nullptr && (key == Qt::Key_Down || key == Qt::Key_F4 || key == Qt::Key_Menu)) {
    openMenu(QStringLiteral("key"));
    event->accept();
    return;
  }
  if (key == Qt::Key_Return || key == Qt::Key_Enter) {
    click();
    event->accept();
    return;
  }
  QToolButton::keyPressEvent(event);
}

void PaletteFamilyButton::openMenu(const QString& how) {
  if (menu() == nullptr || !isEnabled()) {
    return;
  }
  // Once per rest: the pointer still on the corner after the menu closed
  // opens it again only after leaving the corner.
  m_restArmed = false;
  m_openedBy = how;
  const QPointer<PaletteFamilyButton> alive(this);
  showMenu(); // returns once the menu has closed
  if (alive.isNull()) {
    return;
  }
  m_openedBy = QStringLiteral("press");
  setCornerHot(underMouse() && cornerRect().contains(mapFromGlobal(QCursor::pos())));
}

void PaletteFamilyButton::setCornerHot(bool hot) {
  if (hot != m_cornerHot) {
    m_cornerHot = hot;
    // For UI tests (mitcad#3403): the pointer came onto the corner or left it.
    qDebug().noquote() << QStringLiteral("Palette %1 corner hot: %2").arg(objectName(), yesNo(hot));
    update(cornerRect());
  }
}

PaletteMoreButton::PaletteMoreButton(QWidget* parent) : QToolButton(parent) {
  // The glyph "…" (U+2026) as its text, for screen readers; drawn as its
  // three dots at the Icon size (paintEvent), so that it is as large as
  // the icons beside it at every Text size and never wider than the button.
  setToolButtonStyle(Qt::ToolButtonIconOnly);
  setText(QString(QChar(0x2026)));
  setPopupMode(QToolButton::InstantPopup);
  setAttribute(Qt::WA_Hover);
  // Tab reaches it, a click does not take the focus from the view.
  setFocusPolicy(Qt::TabFocus);
}

QSize PaletteMoreButton::sizeHint() const {
  // As large as an icon's button at this Icon size.
  QStyleOptionToolButton option;
  initStyleOption(&option);
  option.toolButtonStyle = Qt::ToolButtonIconOnly;
  option.text.clear();
  option.features &= ~QStyleOptionToolButton::HasMenu;
  option.features &= ~QStyleOptionToolButton::MenuButtonPopup;
  return style()->sizeFromContents(QStyle::CT_ToolButton, &option, iconSize(), this);
}

QSize PaletteMoreButton::minimumSizeHint() const { return sizeHint(); }

void PaletteMoreButton::paintEvent(QPaintEvent* /*event*/) {
  QStylePainter painter(this);
  QStyleOptionToolButton option;
  initStyleOption(&option);
  // The button's look without a text or an icon of the style's, and the
  // corner's triangle as a family button's, not the style's arrow.
  option.toolButtonStyle = Qt::ToolButtonIconOnly;
  option.text.clear();
  option.icon = QIcon();
  option.features &= ~QStyleOptionToolButton::HasMenu;
  option.features &= ~QStyleOptionToolButton::MenuButtonPopup;
  painter.drawComplexControl(QStyle::CC_ToolButton, option);
  // The three dots of "…", centered in the icon's square.
  const qreal side = std::min({static_cast<qreal>(iconSize().width()), static_cast<qreal>(width()) - 4.0,
                               static_cast<qreal>(height()) - 4.0});
  const qreal dot = std::max(2.0, side * 0.13);
  const qreal step = side * 0.28;
  const QPointF middle = QRectF(rect()).center();
  painter.setRenderHint(QPainter::Antialiasing);
  painter.setPen(Qt::NoPen);
  painter.setBrush(palette().color(isEnabled() ? QPalette::Active : QPalette::Disabled, QPalette::ButtonText));
  for (int i = -1; i <= 1; ++i) {
    painter.drawEllipse(QPointF(middle.x() + i * step, middle.y()), dot / 2, dot / 2);
  }
  if (menu() != nullptr) {
    paintCornerTriangle(painter, this, menuCorner(this), underMouse());
  }
}

void PaletteMoreButton::mousePressEvent(QMouseEvent* event) {
  if (event->button() == Qt::LeftButton && menu() != nullptr) {
    openMenu(QStringLiteral("click"));
    event->accept();
    return;
  }
  QToolButton::mousePressEvent(event);
}

void PaletteMoreButton::focusInEvent(QFocusEvent* event) {
  logKeyboardFocus(this, event);
  QToolButton::focusInEvent(event);
}

void PaletteMoreButton::keyPressEvent(QKeyEvent* event) {
  const int key = event->key();
  // Down with or without a modifier (Alt+Down too), as a family button's.
  if (menu() != nullptr && (key == Qt::Key_Down || key == Qt::Key_F4 || key == Qt::Key_Menu ||
                            key == Qt::Key_Space || key == Qt::Key_Return || key == Qt::Key_Enter)) {
    // The key in the log's "opened (key Alt+Down)" (mitcad#5548).
    openMenu(QStringLiteral("key ") +
             QKeySequence(event->keyCombination()).toString(QKeySequence::PortableText));
    event->accept();
    return;
  }
  QToolButton::keyPressEvent(event);
}

void PaletteMoreButton::openMenu(const QString& how) {
  if (menu() == nullptr || !isEnabled()) {
    return;
  }
  m_openedBy = how;
  const QPointer<PaletteMoreButton> alive(this);
  showMenu(); // returns once the menu has closed
  if (alive.isNull()) {
    return;
  }
  m_openedBy = QStringLiteral("click");
  update();
}

} // namespace mitcad::sketch
