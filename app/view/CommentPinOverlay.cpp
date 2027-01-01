// SPDX-License-Identifier: MIT
// The comments' pins over the 3D view (mitcad#1119, app/COMMANDS.md
// "Comments"): drawn with QPainter where their points are on the view, as
// the camera moves; a click on one is taken.
#include "CommentPinOverlay.hpp"

#include <cmath>
#include <utility>

#include <QEvent>
#include <QHelpEvent>
#include <QMouseEvent>
#include <QPainter>
#include <QStringList>
#include <QtLogging>

#include "../OcctViewer.hpp"
#include "../agent/AgentContent.hpp"
#include "../framework/Diagnostics.hpp"
#include "../notebook/NotebookPins.hpp"
#include "ViewToolTip.hpp"

namespace mitcad {

CommentPinOverlay::CommentPinOverlay(OcctViewer* viewer) : QWidget(viewer), m_viewer(viewer) {
  setObjectName(QStringLiteral("commentPinOverlay"));
  setAttribute(Qt::WA_TransparentForMouseEvents);
  setAttribute(Qt::WA_NoSystemBackground);
  setAttribute(Qt::WA_TranslucentBackground);
  setFocusPolicy(Qt::NoFocus);
  hide();
  viewer->installEventFilter(this);
  // The camera moved (a frame was drawn): the pins follow their points.
  connect(viewer, &OcctViewer::viewChanged, this, [this] {
    if (isVisible()) {
      follow();
    }
  });
  // Their places where a navigation ended (follow logs none during one,
  // mitcad#2997).
  connect(viewer, &OcctViewer::navigationFinished, this, [this] {
    if (isVisible()) {
      logPlaces();
    }
  });
  // The halo takes the background's tone.
  connect(viewer, &OcctViewer::backgroundToneChanged, this, [this] {
    update();
    placeWords();
  });
}

void CommentPinOverlay::setPins(const std::vector<Pin>& pins) {
  m_pins.clear();
  for (const Pin& pin : pins) {
    if (pin.look != CommentPinLook::Hidden) {
      m_pins.push_back(pin);
    }
  }
  refresh();
}

void CommentPinOverlay::setPinsShown(bool shown) {
  if (shown == m_shown) {
    return;
  }
  m_shown = shown;
  refresh();
}

void CommentPinOverlay::setHighlighted(const QString& id) {
  if (id == m_highlighted) {
    return;
  }
  m_highlighted = id;
  update();
}

void CommentPinOverlay::refresh() {
  QStringList drawn;
  QStringList notebook;
  for (const Pin& pin : m_pins) {
    if (pin.kind == Kind::Todo) {
      drawn << QStringLiteral("%1 %2").arg(pin.id, commentPinLookName(pin.look));
    } else {
      notebook << QStringLiteral("%1 %2%3").arg(pin.id, pin.kind == Kind::Page ? QStringLiteral("page")
                                                                               : QStringLiteral("place"),
                                                pin.look == CommentPinLook::Orphaned ? QStringLiteral(" lost")
                                                                                     : QString());
    }
  }
  const QString others =
      QStringLiteral("Notebook pins drawn: %1")
          .arg(notebook.isEmpty() ? QStringLiteral("none")
               : m_shown          ? notebook.join(QStringLiteral(" | "))
                                  : QStringLiteral("hidden (%1)").arg(notebook.size()));
  if (others != m_loggedNotebook) {
    m_loggedNotebook = others;
    qDebug().noquote() << others;
  }
  QString logged = QStringLiteral("Comment pins drawn: %1")
                       .arg(drawn.isEmpty() ? QStringLiteral("none") : drawn.join(QStringLiteral(" | ")));
  if (!m_shown) {
    logged = QStringLiteral("Comment pins drawn: hidden (%1)").arg(drawn.size());
  }
  if (logged != m_loggedDrawn) {
    m_loggedDrawn = logged;
    qDebug().noquote() << logged;
  }
  if (m_pins.empty() || !m_shown) {
    m_pressed.clear();
    if (m_hovering) {
      m_hovering = false;
      m_viewer->restoreCursor();
    }
    hide();
    placeWords();
    m_loggedPlaces.clear();
    return;
  }
  show();
  lower(); // under the view's own buttons and cards
  if (geometry() != m_viewer->rect()) {
    setGeometry(m_viewer->rect());
  }
  m_drawnKey = placesKey();
  update();
  placeWords();
  logPlaces();
}

void CommentPinOverlay::placeWords() {
  std::size_t used = 0;
  if (m_shown) {
    for (const Pin& pin : m_pins) {
      if (pin.kind != Kind::Page || pin.words.isEmpty()) {
        continue;
      }
      if (used == m_words.size()) {
        m_words.push_back(new PinWords(m_viewer));
      }
      if (PinWords* words = m_words[used++]) {
        words->showAt(m_viewer->toWidgetF(pin.at), pin.words, pin.ofPage, m_viewer->backgroundDark());
      }
    }
  }
  // Those of pins that are gone.
  for (std::size_t i = used; i < m_words.size(); ++i) {
    if (m_words[i] != nullptr) {
      m_words[i]->hide();
    }
  }
}

QString CommentPinOverlay::placesKey() const {
  QStringList places;
  for (const Pin& pin : m_pins) {
    const QPointF at = m_viewer->toWidgetF(pin.at);
    places << QStringLiteral("%1,%2").arg(std::lround(at.x())).arg(std::lround(at.y()));
  }
  return places.join(QLatin1Char(' '));
}

void CommentPinOverlay::follow() {
  bool moved = false;
  if (geometry() != m_viewer->rect()) {
    setGeometry(m_viewer->rect());
    update();
    moved = true;
  }
  const QString key = placesKey();
  if (key != m_drawnKey) {
    m_drawnKey = key;
    update();
    placeWords();
    moved = true;
  }
  // Not at each frame of a navigation: where it ended (mitcad#2997).
  if (moved && !m_viewer->isNavigating()) {
    logPlaces();
  }
}

void CommentPinOverlay::logPlaces() {
  if (!uiPlacesLogged()) {
    return;
  }
  QStringList lines;
  for (const Pin& pin : m_pins) {
    const QPointF tip = m_viewer->toWidgetF(pin.at);
    const QPointF middle = pin.kind == Kind::Page    ? pagePinSheet(tip).center()
                           : pin.kind == Kind::Place ? placeLabelArea(tip, pin.words.value(0)).center()
                                                     : commentPinHead(tip);
    const QPoint head = mapTo(window(), middle.toPoint());
    lines << QStringLiteral("%1 pin %2 at %3,%4")
                 .arg(pin.kind == Kind::Todo ? QStringLiteral("Comment") : QStringLiteral("Notebook"), pin.id)
                 .arg(head.x())
                 .arg(head.y());
  }
  const QString logged = lines.join(QLatin1Char('\n'));
  if (logged != m_loggedPlaces) {
    m_loggedPlaces = logged;
    for (const QString& line : std::as_const(lines)) {
      qDebug().noquote() << line;
    }
  }
}

bool CommentPinOverlay::hits(const Pin& pin, const QPointF& at) const {
  const QPointF tip = m_viewer->toWidgetF(pin.at);
  switch (pin.kind) {
  case Kind::Page:
    return pagePinHit(tip, pin.words, at);
  case Kind::Place:
    return placeLabelArea(tip, pin.words.value(0)).contains(at);
  case Kind::Todo:
    break;
  }
  return commentPinHit(tip, at);
}

QString CommentPinOverlay::hitAt(const QPointF& at) const {
  for (auto pin = m_pins.rbegin(); pin != m_pins.rend(); ++pin) {
    if (hits(*pin, at)) {
      return pin->id;
    }
  }
  return QString();
}

bool CommentPinOverlay::mouse(QEvent* event) {
  if (active && !active() && m_pressed.isEmpty()) {
    if (m_hovering) {
      m_hovering = false;
      m_viewer->restoreCursor();
    }
    return false;
  }
  switch (event->type()) {
  case QEvent::MouseButtonPress: {
    auto* press = static_cast<QMouseEvent*>(event);
    if (press->button() != Qt::LeftButton) {
      return false;
    }
    const QString id = hitAt(press->position());
    if (id.isEmpty()) {
      return false;
    }
    m_pressed = id;
    return true;
  }
  case QEvent::MouseButtonDblClick: {
    auto* click = static_cast<QMouseEvent*>(event);
    return click->button() == Qt::LeftButton && !hitAt(click->position()).isEmpty();
  }
  case QEvent::MouseMove: {
    auto* move = static_cast<QMouseEvent*>(event);
    if (!m_pressed.isEmpty()) {
      return true;
    }
    const bool over = move->buttons() == Qt::NoButton && !hitAt(move->position()).isEmpty();
    if (over != m_hovering) {
      m_hovering = over;
      if (over) {
        m_viewer->setCursor(Qt::PointingHandCursor);
      } else {
        m_viewer->restoreCursor();
      }
    }
    return false;
  }
  case QEvent::MouseButtonRelease: {
    if (m_pressed.isEmpty()) {
      return false;
    }
    const QString pressed = m_pressed;
    m_pressed.clear();
    auto* release = static_cast<QMouseEvent*>(event);
    if (hitAt(release->position()) != pressed) {
      return true; // let go elsewhere: nothing
    }
    qDebug().noquote() << QStringLiteral("%1 pin clicked: %2")
                              .arg(pressed.startsWith(QLatin1Char('C')) ? QStringLiteral("Comment")
                                                                        : QStringLiteral("Notebook"),
                                   pressed);
    if (clicked) {
      clicked(pressed);
    }
    return true;
  }
  case QEvent::ToolTip: {
    auto* help = static_cast<QHelpEvent*>(event);
    const QString id = hitAt(QPointF(help->pos()));
    for (const Pin& pin : m_pins) {
      if (pin.id == id && !pin.tip.isEmpty() && hits(pin, QPointF(help->pos()))) {
        // Closed once the pointer leaves the pin, never in the way of a
        // click (mitcad#4105).
        showViewToolTip(help->globalPos(), pin.tip, m_viewer,
                        (pin.kind == Kind::Page ? pagePinSheet(m_viewer->toWidgetF(pin.at))
                         : pin.kind == Kind::Place
                             ? placeLabelArea(m_viewer->toWidgetF(pin.at), pin.words.value(0))
                             : commentPinArea(m_viewer->toWidgetF(pin.at)))
                            .toAlignedRect());
        // The comment's text: in no picture an agent gets (mitcad#6266).
        agent::markToolTipPrivateFromAgents(pin.tip);
        return true;
      }
    }
    return false;
  }
  default:
    return false;
  }
}

bool CommentPinOverlay::eventFilter(QObject* watched, QEvent* event) {
  if (watched == m_viewer) {
    if (event->type() == QEvent::Resize && isVisible()) {
      follow();
    }
    if (isVisible() && mouse(event)) {
      return true;
    }
  }
  return QWidget::eventFilter(watched, event);
}

void CommentPinOverlay::paintEvent(QPaintEvent* /*event*/) {
  QPainter painter(this);
  const bool dark = m_viewer->backgroundDark();
  for (const Pin& pin : m_pins) {
    const QPointF tip = m_viewer->toWidgetF(pin.at);
    if (pin.kind == Kind::Page) {
      paintPagePin(painter, tip, pin.look == CommentPinLook::Orphaned, dark);
    } else if (pin.kind == Kind::Place) {
      paintPlaceLabel(painter, tip, pin.words.value(0), pin.look == CommentPinLook::Orphaned, dark);
    } else {
      paintCommentPin(painter, tip, pin.number, pin.look, dark, pin.id == m_highlighted);
    }
  }
}

} // namespace mitcad
