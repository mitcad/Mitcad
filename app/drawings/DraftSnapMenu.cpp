// SPDX-License-Identifier: MIT
#include "drawings/DraftSnapMenu.hpp"

#include <cmath>
#include <utility>

#include <QAction>
#include <QContextMenuEvent>
#include <QCoreApplication>
#include <QEvent>
#include <QJsonValue>
#include <QMenu>
#include <QMouseEvent>
#include <QStringList>
#include <QWidget>

namespace mitcad::drawings {
namespace {

// An entry: the snap's name in the API or what is typed for the action, its
// label, and what the action does.
struct Entry {
  const char* key;
  const char* label;
  const char* tip;
};

// The object snaps, in the order the prompt's snap names have
// (core/drafting/src/command/snap.rs, SNAP_NAMES).
const Entry kKinds[] = {
    {"endpoint", QT_TRANSLATE_NOOP("DraftSnap", "Endpoint"), nullptr},
    {"midpoint", QT_TRANSLATE_NOOP("DraftSnap", "Midpoint"), nullptr},
    {"intersection", QT_TRANSLATE_NOOP("DraftSnap", "Intersection"), nullptr},
    {"apparent_intersection", QT_TRANSLATE_NOOP("DraftSnap", "Apparent Intersection"), nullptr},
    {"extension", QT_TRANSLATE_NOOP("DraftSnap", "Extension"), nullptr},
    {"center", QT_TRANSLATE_NOOP("DraftSnap", "Center"), nullptr},
    {"quadrant", QT_TRANSLATE_NOOP("DraftSnap", "Quadrant"), nullptr},
    {"tangent", QT_TRANSLATE_NOOP("DraftSnap", "Tangent"), nullptr},
    {"perpendicular", QT_TRANSLATE_NOOP("DraftSnap", "Perpendicular"), nullptr},
    {"parallel", QT_TRANSLATE_NOOP("DraftSnap", "Parallel"), nullptr},
    {"node", QT_TRANSLATE_NOOP("DraftSnap", "Node"), nullptr},
    {"insertion", QT_TRANSLATE_NOOP("DraftSnap", "Insertion"), nullptr},
    {"nearest", QT_TRANSLATE_NOOP("DraftSnap", "Nearest"), nullptr},
    {"origin", QT_TRANSLATE_NOOP("DraftSnap", "Origin"), nullptr},
};

// The actions for the next point only, as typed at the prompt.
const Entry kOneTime[] = {
    {"non", QT_TRANSLATE_NOOP("DraftSnap", "None"),
     QT_TRANSLATE_NOOP("DraftSnap", "Places the next point without an object snap")},
    {"tt", QT_TRANSLATE_NOOP("DraftSnap", "Temporary Track Point"),
     QT_TRANSLATE_NOOP("DraftSnap", "Tracks the next point from a point you pick first")},
    {"from", QT_TRANSLATE_NOOP("DraftSnap", "From"),
     QT_TRANSLATE_NOOP("DraftSnap", "Places the next point at an offset from a base point you pick first")},
    {"m2p", QT_TRANSLATE_NOOP("DraftSnap", "Mid Between 2 Points"),
     QT_TRANSLATE_NOOP("DraftSnap", "Places the next point halfway between two points you pick")},
};

// Shift, without a key that gives the click another meaning. Control is the
// Mac's own right-click key (Qt's Meta there), so Meta may be held.
bool opensMenu(Qt::KeyboardModifiers modifiers) {
  return modifiers.testFlag(Qt::ShiftModifier) && !modifiers.testFlag(Qt::ControlModifier) &&
         !modifiers.testFlag(Qt::AltModifier);
}

} // namespace

bool draftSnapRuns(const QString& kind, const QJsonArray& running, const QJsonObject& changes) {
  const QJsonValue changed = changes.value(kind);
  return changed.isBool() ? changed.toBool() : running.contains(QJsonValue(kind));
}

void fillDraftSnapMenu(QMenu& menu, const QJsonArray& running, const QJsonObject& changes, bool oneTime) {
  for (const Entry& entry : kKinds) {
    const QString kind = QString::fromLatin1(entry.key);
    QAction* action = menu.addAction(QCoreApplication::translate("DraftSnap", entry.label));
    action->setObjectName(QStringLiteral("draft_snap_") + kind);
    action->setData(kind);
    action->setCheckable(true);
    action->setChecked(draftSnapRuns(kind, running, changes));
  }
  menu.addSeparator();
  for (const Entry& entry : kOneTime) {
    const QString typed = QString::fromLatin1(entry.key);
    QAction* action = menu.addAction(QCoreApplication::translate("DraftSnap", entry.label));
    action->setObjectName(QStringLiteral("draft_snap_once_") + typed);
    action->setData(typed);
    action->setEnabled(oneTime);
    action->setToolTip(oneTime ? QCoreApplication::translate("DraftSnap", entry.tip)
                               : QCoreApplication::translate(
                                     "DraftSnap", "Only for a drafting command's step that asks for a point"));
  }
}

QString draftSnapMenuLog(const QMenu& menu) {
  QStringList parts;
  const QList<QAction*> actions = menu.actions();
  for (const Entry& entry : kKinds) {
    for (const QAction* action : actions) {
      if (action->isCheckable() && action->data().toString() == QLatin1String(entry.key)) {
        parts << QStringLiteral("%1 %2").arg(QString::fromLatin1(entry.label),
                                             action->isChecked() ? QStringLiteral("on") : QStringLiteral("off"));
      }
    }
  }
  return parts.join(QStringLiteral(", "));
}

DraftSnapMenuGesture::DraftSnapMenuGesture(QWidget* area, Takes takes, std::function<bool()> asks,
                                           std::function<void(const QPoint& global)> open)
    : QObject(area), area_(area), takes_(takes), asks_(std::move(asks)), open_(std::move(open)) {
  area->installEventFilter(this);
}

bool DraftSnapMenuGesture::eventFilter(QObject* watched, QEvent* event) {
  if (watched != area_) {
    return QObject::eventFilter(watched, event);
  }
  switch (event->type()) {
  case QEvent::MouseButtonPress:
  case QEvent::MouseButtonDblClick: {
    const auto* mouse = static_cast<QMouseEvent*>(event);
    if (mouse->button() != Qt::RightButton) {
      spoiled_ = true;
      break;
    }
    pressed_.reset();
    ownsMenuEvent_ = false;
    if (takes_ == Takes::MouseAndKey && mouse->buttons() == Qt::RightButton && opensMenu(mouse->modifiers()) &&
        asks_()) {
      pressed_ = mouse->position();
      spoiled_ = false;
      ownsMenuEvent_ = true;
      event->accept();
      return true;
    }
    break;
  }
  case QEvent::MouseButtonRelease: {
    const auto* mouse = static_cast<QMouseEvent*>(event);
    if (mouse->button() == Qt::RightButton && pressed_) {
      const QPointF moved = mouse->position() - *pressed_;
      pressed_.reset();
      event->accept();
      if (!spoiled_ && std::hypot(moved.x(), moved.y()) <= kClickPixels) {
        open_(mouse->globalPosition().toPoint());
      }
      return true;
    }
    break;
  }
  case QEvent::ContextMenu: {
    // With the press on Linux and macOS, after the release on Windows.
    const auto* menu = static_cast<QContextMenuEvent*>(event);
    if (menu->reason() == QContextMenuEvent::Mouse && ownsMenuEvent_) {
      ownsMenuEvent_ = false;
      event->accept();
      return true;
    }
    if (menu->reason() == QContextMenuEvent::Keyboard && asks_()) {
      event->accept();
      open_(menu->globalPos());
      return true;
    }
    break;
  }
  default:
    break;
  }
  return QObject::eventFilter(watched, event);
}

} // namespace mitcad::drawings
