// SPDX-License-Identifier: MIT
#include "AccountIndicator.hpp"

#include <algorithm>
#include <cstddef>

#include <QAction>
#include <QMenu>
#include <QPainter>
#include <QPainterPath>
#include <QStringList>
#include <QtLogging>

#include "../framework/Icons.hpp"
#include "../framework/TestSync.hpp"
#include "../framework/UiSizes.hpp"
#include "CloudConsent.hpp"

namespace mitcad {
namespace {

// The compact button's parts, as the project indicator's.
int compactIconRoom() { return uiIconSize(18) + 10; }
constexpr int kCompactCaret = 12;

QString iconName(const AccountIndicator::State& state) {
  return !state.on ? QStringLiteral("cloud-offline") : state.signedIn ? QStringLiteral("cloud-synced")
                                                                      : QStringLiteral("cloud");
}

} // namespace

AccountIndicator::AccountIndicator(std::function<void(const QString& id)> trigger, QWidget* parent)
    : QToolButton(parent), m_trigger(std::move(trigger)) {
  setObjectName(QStringLiteral("accountIndicator"));
  setAutoRaise(true);
  setToolButtonStyle(Qt::ToolButtonTextBesideIcon);
  setPopupMode(QToolButton::InstantPopup);
  setFocusPolicy(Qt::NoFocus);
  setAttribute(Qt::WA_Hover);
  m_menu = new QMenu(this);
  setMenu(m_menu);
  connect(m_menu, &QMenu::aboutToShow, this, &AccountIndicator::fillMenu);
  refresh();
  // Hidden explicitly, so that a parent shown does not show it either
  // (mitcad#2988, setVisible).
  if (!cloudAvailable()) {
    QToolButton::setVisible(false);
  }
}

QString AccountIndicator::shownText(const State& state) {
  if (!state.on) {
    return tr("MitCad Cloud off");
  }
  return state.signedIn && !state.account.isEmpty() ? state.account : tr("Not signed in");
}

QString AccountIndicator::loggedText(const State& state) {
  if (!state.on) {
    return QStringLiteral("off");
  }
  return state.signedIn ? QStringLiteral("on, signed in as %1").arg(state.account)
                        : QStringLiteral("on, not signed in");
}

std::vector<std::pair<QString, QString>> AccountIndicator::entries(const State& state) {
  std::vector<std::pair<QString, QString>> shown;
  const std::pair<const char*, QString> commands[] = {
      {"cloud.turn_on", tr("&Turn on MitCad Cloud…")},
      {"cloud.sign_in", tr("Sign &In to MitCad Cloud…")},
      {"cloud.sign_out", tr("Sign &Out of MitCad Cloud")}};
  for (const auto& [id, text] : commands) {
    if (cloudCommandOffered(QString::fromLatin1(id), state.on, state.signedIn)) {
      shown.emplace_back(QString::fromLatin1(id), text);
    }
  }
  shown.emplace_back(QStringLiteral("tools.preferences.mitcad_cloud"), tr("MitCad Cloud &Preferences…"));
  return shown;
}

void AccountIndicator::setState(const State& state) {
  if (!(state == m_state && m_told)) {
    m_state = state;
    m_told = true;
    refresh();
    qInfo().noquote() << QStringLiteral("Account indicator: %1").arg(loggedText(m_state));
  }
  // The menu's entries as it would show them, each time the cloud's
  // commands are updated (the UI tests, as File › MitCad Cloud's were).
  QStringList names;
  for (const auto& entry : entries(m_state)) {
    names << QString(entry.second).remove(QLatin1Char('&'));
  }
  qInfo().noquote() << QStringLiteral("Account menu: %1").arg(names.join(QStringLiteral(" | ")));
}

QSize AccountIndicator::sizeHint() const {
  if (m_compact) {
    return QSize(compactIconRoom() + kCompactCaret, std::max(minimumHeight(), compactIconRoom()));
  }
  return QToolButton::sizeHint();
}

void AccountIndicator::setCompact(bool compact) {
  if (compact == m_compact) {
    return;
  }
  m_compact = compact;
  refresh();
  updateGeometry();
}

void AccountIndicator::setVisible(bool visible) { QToolButton::setVisible(visible && cloudAvailable()); }

void AccountIndicator::refresh() {
  setIcon(themeIcon(iconName(m_state)));
  setText(shownText(m_state));
  QStringList tip;
  if (!m_state.on) {
    tip << tr("MitCad Cloud is off: Turn on MitCad Cloud connects it");
  } else if (m_state.signedIn) {
    tip << tr("Signed in to MitCad Cloud as %1").arg(m_state.account);
  } else {
    tip << tr("MitCad Cloud is on; no account is signed in");
  }
  tip << tr("Click for the account's menu");
  setToolTip(tip.join(QLatin1Char('\n')));
  setAccessibleName(tr("MitCad Cloud account: %1").arg(text()));
  updateGeometry();
  update();
  logPlace();
}

void AccountIndicator::paintEvent(QPaintEvent* event) {
  if (!m_compact) {
    QToolButton::paintEvent(event);
    return;
  }
  // Flat: a rounded highlight only under the mouse or pressed, the icon and
  // a caret, as the project indicator's compact button.
  QPainter painter(this);
  painter.setRenderHint(QPainter::Antialiasing);
  const QPalette pal = palette();
  if (isDown() || underMouse()) {
    QColor fill = pal.color(QPalette::WindowText);
    fill.setAlpha(isDown() ? 36 : 20);
    painter.setPen(Qt::NoPen);
    painter.setBrush(fill);
    painter.drawRoundedRect(QRectF(rect()).adjusted(1, 1, -1, -1), 8, 8);
  }
  const int side = uiIconSize(18);
  const QPixmap pixmap = icon().pixmap(QSize(side, side), devicePixelRatioF(),
                                       isEnabled() ? QIcon::Normal : QIcon::Disabled);
  const QSizeF size = pixmap.deviceIndependentSize();
  painter.drawPixmap(QPointF((compactIconRoom() - size.width()) / 2, (height() - size.height()) / 2), pixmap);
  QColor ink = pal.color(QPalette::WindowText);
  ink.setAlpha(190);
  painter.setPen(QPen(ink, 1.5, Qt::SolidLine, Qt::RoundCap, Qt::RoundJoin));
  painter.setBrush(Qt::NoBrush);
  const QPointF center(compactIconRoom() + kCompactCaret / 2.0 - 2, height() / 2.0);
  QPainterPath caret;
  caret.moveTo(center + QPointF(-3, -1.5));
  caret.lineTo(center + QPointF(0, 1.5));
  caret.lineTo(center + QPointF(3, -1.5));
  painter.drawPath(caret);
}

void AccountIndicator::moveEvent(QMoveEvent* event) {
  QToolButton::moveEvent(event);
  logPlace();
}

void AccountIndicator::resizeEvent(QResizeEvent* event) {
  QToolButton::resizeEvent(event);
  logPlace();
}

void AccountIndicator::logPlace() {
  if (m_placePending) {
    return;
  }
  m_placePending = true;
  // Where to click once the layout has placed it (UI tests).
  TestSync::singleShot(50, this, [this] {
    m_placePending = false;
    if (!isVisible() || window() == nullptr) {
      return;
    }
    const QPoint center = mapTo(window(), rect().center());
    const QString place = QStringLiteral("%1,%2").arg(center.x()).arg(center.y());
    if (place != m_loggedPlace) {
      m_loggedPlace = place;
      qDebug().noquote() << QStringLiteral("Account indicator at %1").arg(place);
    }
  });
}

void AccountIndicator::fillMenu() {
  m_menu->clear();
  if (m_compact) {
    // The text the compact button does not show, at the menu's top.
    QAction* header = m_menu->addAction(text());
    header->setEnabled(false);
    header->setMenuRole(QAction::NoRole);
    m_menu->addSeparator();
  }
  QStringList names;
  const auto shown = entries(m_state);
  for (std::size_t i = 0; i < shown.size(); ++i) {
    const QString id = shown[i].first;
    if (i + 1 == shown.size() && i > 0) {
      m_menu->addSeparator(); // Preferences after the account's commands
    }
    QAction* action = m_menu->addAction(shown[i].second);
    action->setMenuRole(QAction::NoRole); // no Settings role guessed on macOS
    connect(action, &QAction::triggered, this, [this, id] {
      qInfo().noquote() << QStringLiteral("Account indicator menu chose %1").arg(id);
      if (m_trigger) {
        m_trigger(id);
      }
    });
    names << QString(shown[i].second).remove(QLatin1Char('&'));
  }
  qInfo().noquote() << QStringLiteral("Account indicator menu: %1").arg(names.join(QStringLiteral(" | ")));
}

} // namespace mitcad
