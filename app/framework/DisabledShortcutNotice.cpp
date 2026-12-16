// SPDX-License-Identifier: MIT
#include "DisabledShortcutNotice.hpp"

#include <utility>

#include <QApplication>
#include <QEvent>
#include <QKeyEvent>
#include <QWidget>
#include <QtLogging>

#include "KeyPosition.hpp"
#include "PreviewHold.hpp"

namespace mitcad {
namespace {

// Keys that make no shortcut alone.
bool isModifierKey(int key) {
  return key == Qt::Key_Shift || key == Qt::Key_Control || key == Qt::Key_Alt || key == Qt::Key_Meta ||
         key == Qt::Key_AltGr || key == Qt::Key_CapsLock || key == Qt::Key_NumLock || key == Qt::Key_Super_L ||
         key == Qt::Key_Super_R || key == Qt::Key_Hyper_L || key == Qt::Key_Hyper_R;
}

QKeySequence sequenceOf(const QList<QKeyCombination>& keys) {
  const QKeyCombination none = QKeyCombination::fromCombined(0);
  return QKeySequence(keys.value(0, none), keys.value(1, none), keys.value(2, none), keys.value(3, none));
}

QString text(const QKeySequence& keys) { return keys.toString(QKeySequence::PortableText); }

} // namespace

DisabledShortcutNotice::DisabledShortcutNotice(Hooks hooks, QObject* parent)
    : QObject(parent), m_hooks(std::move(hooks)) {}

void DisabledShortcutNotice::install() {
  auto* application = qobject_cast<QApplication*>(QCoreApplication::instance());
  if (application == nullptr) return;
  application->installEventFilter(this);
  connect(application, &QApplication::focusChanged, this, [this](QWidget*, QWidget*) {
    cancel(QStringLiteral("the keyboard moved"));
  });
}

bool DisabledShortcutNotice::eventFilter(QObject* watched, QEvent* event) {
  handle(watched, event);
  return false;
}

bool DisabledShortcutNotice::handle(QObject* watched, QEvent* event) {
  switch (event->type()) {
  case QEvent::Shortcut:
    // A shortcut of Qt ran: the keys so far were not a disabled key's.
    cancel(QStringLiteral("a shortcut ran"));
    return false;
  case QEvent::KeyRelease:
    m_lastPress = nullptr;
    return false;
  case QEvent::KeyPress: {
    auto* widget = qobject_cast<QWidget*>(watched);
    auto* key = static_cast<QKeyEvent*>(event);
    if (widget == nullptr) return false;
    // The same press given to the parent widgets in turn: once.
    if (event == m_lastPress && key->key() == m_lastKey && key->timestamp() == m_lastTime) return false;
    m_lastPress = event;
    m_lastKey = key->key();
    m_lastTime = key->timestamp();
    return pressed(widget, key);
  }
  default:
    return false;
  }
}

bool DisabledShortcutNotice::pressed(QWidget* widget, QKeyEvent* key) {
  const int code = key->key();
  if (key->isAutoRepeat() || code == 0 || code == Qt::Key_unknown || isModifierKey(code)) return false;
  // Only the document's window, with no dialog or popup over it.
  const bool here = m_hooks.takesKeysOf && m_hooks.takesKeysOf(widget) &&
                    QApplication::activeModalWidget() == nullptr && QApplication::activePopupWidget() == nullptr;
  if (!here) {
    cancel(QStringLiteral("a key in another window"));
    return false;
  }
  // A text field types the key; no shortcut was meant.
  if (PreviewHold::editsText(widget)) {
    cancel(QStringLiteral("a text field took the keyboard"));
    return false;
  }
  const QKeyCombination combination(key->modifiers() & ~Qt::KeypadModifier, static_cast<Qt::Key>(code));
  QList<QKeyCombination> keys = m_keys;
  keys.append(combination);
  return typed(keys, combinationAtPosition(*key));
}

bool DisabledShortcutNotice::typed(QList<QKeyCombination> keys, QKeyCombination placed) {
  const auto lookUp = [this](const QKeySequence& sequence, bool* longer) {
    return m_hooks.conflicts ? m_hooks.conflicts(sequence, longer) : QList<ShortcutConflict>();
  };
  QKeySequence sequence = sequenceOf(keys);
  bool longer = false;
  QList<ShortcutConflict> conflicts = lookUp(sequence, &longer);
  if (conflicts.isEmpty() && !longer && placed.toCombined() != 0) {
    // A key of a non-Latin layout that is no disabled key's: the Latin key
    // at its place, with the same modifiers (mitcad#5001, KeyPosition).
    QList<QKeyCombination> atPlace = keys;
    atPlace.last() = placed;
    bool placedLonger = false;
    const QList<ShortcutConflict> placedConflicts = lookUp(sequenceOf(atPlace), &placedLonger);
    if (!placedConflicts.isEmpty() || placedLonger) {
      keys = atPlace;
      sequence = sequenceOf(keys);
      conflicts = placedConflicts;
      longer = placedLonger;
    }
  }
  if (!conflicts.isEmpty()) {
    m_keys.clear();
    qDebug().noquote() << QStringLiteral("Disabled shortcut pressed: %1").arg(text(sequence));
    if (m_hooks.notify) m_hooks.notify(sequence, conflicts);
    return true;
  }
  if (longer && keys.size() < 4) {
    m_keys = keys;
    qDebug().noquote() << QStringLiteral("Disabled shortcut so far: %1").arg(text(sequence));
    return false;
  }
  if (keys.size() > 1) {
    // Not the rest of a disabled key: the last key on its own.
    m_keys.clear();
    qDebug().noquote() << QStringLiteral("Disabled shortcut dropped: %1").arg(text(sequence));
    return typed({keys.last()}, placed);
  }
  m_keys.clear();
  return false;
}

void DisabledShortcutNotice::cancel(const QString& why) {
  if (m_keys.isEmpty()) return;
  const QKeySequence started = pending();
  m_keys.clear();
  qDebug().noquote() << QStringLiteral("Disabled shortcut cancelled: %1 (%2)").arg(text(started), why);
}

QKeySequence DisabledShortcutNotice::pending() const { return sequenceOf(m_keys); }

} // namespace mitcad
