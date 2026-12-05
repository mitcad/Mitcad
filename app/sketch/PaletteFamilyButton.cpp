// SPDX-License-Identifier: MIT
#include "PaletteFamilyButton.hpp"

#include <QAction>
#include <QCursor>
#include <QDebug>
#include <QKeyEvent>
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

QRect PaletteFamilyButton::cornerRect() const {
  const int side = std::max(10, std::min(width(), height()) * 2 / 5);
  return QRect(width() - side, height() - side, side, side);
}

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
  const QRect corner = cornerRect();
  const qreal side = std::max(5.0, corner.width() * 0.5);
  const QPointF end(corner.right() - 1.5, corner.bottom() - 1.5);
  QPainterPath triangle;
  triangle.moveTo(end.x(), end.y() - side);
  triangle.lineTo(end);
  triangle.lineTo(end.x() - side, end.y());
  triangle.closeSubpath();
  const QColor color = m_cornerHot && isEnabled() ? accentColor(palette())
                                            : palette().color(isEnabled() ? QPalette::Active : QPalette::Disabled,
                                                              QPalette::ButtonText);
  painter.setRenderHint(QPainter::Antialiasing);
  painter.fillPath(triangle, color);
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

} // namespace mitcad::sketch
