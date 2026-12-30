// SPDX-License-Identifier: MIT
#include "ShortcutSequenceWait.hpp"

#include <utility>

#include <QAction>
#include <QApplication>
#include <QEvent>
#include <QKeyEvent>
#include <QWidget>
#include <QtLogging>

#include "KeyPosition.hpp"
#include "PreviewHold.hpp"

namespace mitcad {
namespace {

// Keys that make no shortcut alone: Qt's shortcut map passes over them.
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

// An action's keys count as Qt's window shortcuts count them: enabled,
// shown, not a widget's own.
bool available(const QAction* action) {
  return action != nullptr && action->isEnabled() && action->isVisible() &&
         action->shortcutContext() != Qt::WidgetShortcut &&
         action->shortcutContext() != Qt::WidgetWithChildrenShortcut;
}

// The keys of those of `actions` that are available.
QList<QKeySequence> availableKeys(const QList<QAction*>& actions) {
  QList<QKeySequence> keys;
  for (const QAction* action : actions) {
    if (available(action)) keys.append(action->shortcuts());
  }
  return keys;
}

// Whether `key` alone is one of `sequences` and starts one of two keys.
bool isPairKey(const QList<QKeySequence>& sequences, QKeyCombination key) {
  if (!sequences.contains(QKeySequence(key))) return false;
  for (const QKeySequence& sequence : sequences) {
    if (sequence.count() == 2 && sequence[0] == key) return true;
  }
  return false;
}

} // namespace

ShortcutSequenceWait::ShortcutSequenceWait(Hooks hooks, QObject* parent) : QObject(parent), m_hooks(std::move(hooks)) {
  m_pause.setSingleShot(true);
  m_pause.setInterval(kPauseMs);
  connect(&m_pause, &QTimer::timeout, this, [this] { pauseElapsed(); });
}

void ShortcutSequenceWait::install() {
  auto* application = qobject_cast<QApplication*>(QCoreApplication::instance());
  if (application == nullptr) return;
  application->installEventFilter(this);
  // A text field, another window or document, or the application left: a
  // started sequence is given up.
  connect(application, &QApplication::focusChanged, this, [this](QWidget*, QWidget* now) {
    if (m_keys.isEmpty()) return;
    if (now == nullptr) cancel(QStringLiteral("the window lost the keyboard"));
    else if (PreviewHold::editsText(now)) cancel(QStringLiteral("a text field took the keyboard"));
    else cancel(QStringLiteral("the keyboard moved"));
  });
}

bool ShortcutSequenceWait::eventFilter(QObject* watched, QEvent* event) { return handle(watched, event); }

bool ShortcutSequenceWait::handle(QObject* watched, QEvent* event) {
  // Its own question to the widget (keptFromShortcuts) passes by.
  if (m_probing) return false;
  switch (event->type()) {
  case QEvent::ShortcutOverride: {
    auto* widget = qobject_cast<QWidget*>(watched);
    return widget != nullptr && offered(widget, static_cast<QKeyEvent*>(event));
  }
  case QEvent::KeyPress: {
    auto* key = static_cast<QKeyEvent*>(event);
    if (m_takenPress == 0 || key->key() != m_takenPress) return false;
    m_takenPress = 0;
    key->accept();
    return true;
  }
  case QEvent::KeyRelease: {
    auto* key = static_cast<QKeyEvent*>(event);
    if (key->isAutoRepeat() || !m_takenReleases.remove(key->key())) return false;
    key->accept();
    return true;
  }
  default:
    return false;
  }
}

ShortcutSequenceWait::Match ShortcutSequenceWait::match(const QKeySequence& typed) const {
  Match found;
  if (!m_hooks.actions) return found;
  const QList<QAction*> actions = m_hooks.actions();
  for (QAction* action : actions) {
    if (!available(action)) continue;
    const QList<QKeySequence> keys = action->shortcuts();
    for (const QKeySequence& key : keys) {
      if (key == typed) {
        if (found.exact == nullptr) found.exact = action;
      } else if (typed.matches(key) == QKeySequence::PartialMatch) {
        found.longer = true;
      }
    }
  }
  return found;
}

bool ShortcutSequenceWait::startsWaitingPair(QKeyCombination key) const {
  if (!m_hooks.actions) return false;
  QList<QKeySequence> twoKeys;
  QList<QKeySequence> threeKeys;
  const QList<QAction*> actions = m_hooks.actions();
  for (const QAction* action : actions) {
    if (!available(action)) continue;
    const QList<QKeySequence> keys = action->shortcuts();
    for (const QKeySequence& sequence : keys) {
      if (sequence.isEmpty() || sequence[0] != key) continue;
      if (sequence.count() == 2) twoKeys.append(sequence);
      else if (sequence.count() == 3) threeKeys.append(sequence);
    }
  }
  for (const QKeySequence& longer : std::as_const(threeKeys)) {
    if (twoKeys.contains(QKeySequence(longer[0], longer[1]))) return true;
  }
  return false;
}

bool ShortcutSequenceWait::startsOneKeyPair(QKeyCombination key) const {
  if (!m_hooks.actions) return false;
  // Asked at every key, and again at each parent of the widget that leaves
  // it (Enter in a drawing's command line): most keys start no such pair,
  // which all the commands' keys tell without asking which of them count now
  // (mitcad#7101).
  const QList<QKeySequence> all = availableKeys(m_hooks.actions());
  bool possible = false;
  for (const QKeySequence& sequence : all) {
    if (sequence.isEmpty() || sequence[0] != key) continue;
    for (int i = 0; i < sequence.count() && !possible; ++i) {
      possible = isPairKey(all, sequence[static_cast<uint>(i)]);
    }
    if (possible) break;
  }
  if (!possible) return false;
  const QList<QKeySequence> sequences = m_hooks.oneKeyActions ? availableKeys(m_hooks.oneKeyActions()) : all;
  if (isPairKey(sequences, key)) return true;
  // A command's whole key that starts no pair runs at once, by Qt.
  if (sequences.contains(QKeySequence(key))) return false;
  for (const QKeySequence& sequence : sequences) {
    if (sequence.isEmpty() || sequence[0] != key) continue;
    for (int i = 1; i < sequence.count(); ++i) {
      if (isPairKey(sequences, sequence[static_cast<uint>(i)])) return true;
    }
  }
  return false;
}

bool ShortcutSequenceWait::keptFromShortcuts(QWidget* widget, const QKeyEvent& key, QKeyCombination placed) {
  // The offer of the Latin key, as the application delivers it: to the
  // widget, its filters and its parents while none takes it.
  QKeyEvent probe(QEvent::ShortcutOverride, placed.key(), placed.keyboardModifiers(), key.nativeScanCode(),
                  key.nativeVirtualKey(), key.nativeModifiers(), key.text(), key.isAutoRepeat(),
                  static_cast<quint16>(key.count()));
  probe.setTimestamp(key.timestamp());
  probe.ignore();
  m_probing = true;
  QCoreApplication::sendEvent(widget, &probe);
  m_probing = false;
  return probe.isAccepted();
}

bool ShortcutSequenceWait::take(QKeyEvent* key) {
  m_takenPress = key->key();
  m_takenReleases.insert(key->key());
  key->accept();
  return true;
}

void ShortcutSequenceWait::reset() {
  m_pause.stop();
  m_keys.clear();
  m_receiver.clear();
}

QKeySequence ShortcutSequenceWait::pending() const { return sequenceOf(m_keys); }

void ShortcutSequenceWait::run(QAction* action, const QString& how, const QKeySequence& keys) {
  qDebug().noquote() << how.arg(text(keys));
  trigger(action);
}

void ShortcutSequenceWait::trigger(QAction* action) const {
  if (action == nullptr || !action->isEnabled()) return;
  if (m_hooks.trigger) m_hooks.trigger(action);
  else action->trigger();
}

bool ShortcutSequenceWait::offered(QWidget* widget, QKeyEvent* key) {
  const int code = key->key();
  // The same key offered again before its press: Qt offers a press that is
  // not the platform's own (one sent by a program, as the UI tests' driver
  // sends them) to the shortcuts once more before it delivers it. It stays
  // taken and adds nothing to the keys so far.
  if (m_takenPress != 0 && code == m_takenPress && !key->isAutoRepeat()) {
    key->accept();
    return true;
  }
  m_takenPress = 0;
  if (code == 0 || code == Qt::Key_unknown || isModifierKey(code)) return false;
  // Only the document's window, with no dialog or popup over it.
  const bool here = m_hooks.takesKeysOf && m_hooks.takesKeysOf(widget) &&
                    QApplication::activeModalWidget() == nullptr && QApplication::activePopupWidget() == nullptr;
  if (!here) {
    if (!m_keys.isEmpty()) cancel(QStringLiteral("a key in another window"));
    return false;
  }
  // A text field keeps its keys; a key it leaves goes on to its parent.
  if (PreviewHold::editsText(widget)) {
    if (!m_keys.isEmpty()) cancel(QStringLiteral("a text field took the keyboard"));
    return false;
  }
  const QKeyCombination combination(key->modifiers() & ~Qt::KeypadModifier, static_cast<Qt::Key>(code));
  // A key of a non-Latin layout that matches no command's key: the Latin
  // key at its place, with the same modifiers (mitcad#5001, KeyPosition).
  const QKeyCombination placed = combinationAtPosition(*key);
  if (m_keys.isEmpty()) {
    const auto start = [this, widget, key](QKeyCombination first) {
      m_keys = {first};
      m_receiver = widget;
      const Match begun = match(pending());
      if (begun.exact != nullptr && begun.longer) {
        // A whole one-key shortcut that starts a longer one (mitcad#6711).
        m_pause.start();
        qDebug().noquote() << QStringLiteral("Shortcut sequence waits for a second key: %1").arg(text(pending()));
      } else {
        qDebug().noquote() << QStringLiteral("Shortcut sequence so far: %1").arg(text(pending()));
      }
      return take(key);
    };
    // A key still held after its command ran starts nothing again.
    const auto startOneKey = [this, key, &start](QKeyCombination first) {
      return key->isAutoRepeat() ? take(key) : start(first);
    };
    // Left to a widget or a filter that keeps the key from the shortcuts, as
    // Qt would leave it (a sheet's typed text while a drafting command runs,
    // mitcad#7747).
    if (startsWaitingPair(combination)) return !keptFromShortcuts(widget, *key, combination) && start(combination);
    if (startsOneKeyPair(combination)) {
      return !keptFromShortcuts(widget, *key, combination) && startOneKey(combination);
    }
    if (placed.toCombined() == 0) return false;
    const Match typed = match(QKeySequence(combination));
    if (typed.exact != nullptr || typed.longer) return false;
    const bool pair = startsWaitingPair(placed);
    const bool oneKeyPair = !pair && startsOneKeyPair(placed);
    const Match found = pair || oneKeyPair ? Match() : match(QKeySequence(placed));
    if (!pair && !oneKeyPair && found.exact == nullptr && !found.longer) return false;
    // A widget or a filter that keeps the Latin key from the shortcuts (a
    // drawing keeps the model's keys, a command its own key) keeps this
    // one too: no shortcut runs, the press is the widget's.
    if (keptFromShortcuts(widget, *key, placed)) {
      qDebug().noquote() << QStringLiteral("Shortcut by the key's position kept by the widget: %1")
                                .arg(text(QKeySequence(placed)));
      key->accept();
      return true;
    }
    if (pair) return start(placed);
    if (oneKeyPair) return startOneKey(placed);
    // As Qt's shortcut map does with the key of a Latin layout: a whole
    // shortcut runs at once, the start of longer ones waits for the next
    // key. Taken here, so that the platform's own mapping (if any) does not
    // run it a second time.
    if (found.exact != nullptr) {
      // A held key repeats only a command that repeats (QAction::autoRepeat).
      if (key->isAutoRepeat() && !found.exact->autoRepeat()) return take(key);
      qDebug().noquote() << QStringLiteral("Shortcut by the key's position: %1").arg(text(QKeySequence(placed)));
      const QPointer<QAction> action(found.exact);
      QMetaObject::invokeMethod(
          this, [this, action] { trigger(action); }, Qt::QueuedConnection);
      return take(key);
    }
    if (found.longer) return start(placed);
    return false;
  }
  // A held key adds nothing to a started sequence.
  if (key->isAutoRepeat()) return take(key);
  if (code == Qt::Key_Escape && combination.keyboardModifiers() == Qt::NoModifier) {
    cancel(QStringLiteral("Esc"));
    return take(key);
  }
  QList<QKeyCombination> keys = m_keys;
  keys.append(combination);
  QKeySequence typed = sequenceOf(keys);
  Match found = match(typed);
  if (found.exact == nullptr && !found.longer && placed.toCombined() != 0) {
    // The key of a non-Latin layout continues no shortcut: the Latin key at
    // its place (mitcad#5001).
    QList<QKeyCombination> atPlace = m_keys;
    atPlace.append(placed);
    const Match byPlace = match(sequenceOf(atPlace));
    if (byPlace.exact != nullptr || byPlace.longer) {
      keys = atPlace;
      typed = sequenceOf(keys);
      found = byPlace;
    }
  }
  if (found.exact != nullptr && !found.longer) {
    // A whole shortcut: it runs after this key's own events.
    reset();
    qDebug().noquote() << QStringLiteral("Shortcut sequence: %1").arg(text(typed));
    const QPointer<QAction> action(found.exact);
    QMetaObject::invokeMethod(
        this, [this, action] { trigger(action); }, Qt::QueuedConnection);
    return take(key);
  }
  if (found.longer && keys.size() < 4) {
    m_keys = keys;
    if (found.exact != nullptr) {
      m_pause.start();
      qDebug().noquote() << QStringLiteral("Shortcut sequence waits for a third key: %1").arg(text(typed));
    } else {
      m_pause.stop();
      qDebug().noquote() << QStringLiteral("Shortcut sequence so far: %1").arg(text(typed));
    }
    return take(key);
  }
  if (m_pause.isActive()) {
    // A waiting shortcut ended by another key: it runs, and the key is a
    // key of its own.
    const QKeySequence waited = pending();
    QAction* action = match(waited).exact;
    reset();
    const QPointer<QWidget> receiver(widget);
    run(action, QStringLiteral("Shortcut sequence ended by another key: %1"), waited);
    return receiver && offered(receiver, key);
  }
  // As Qt's shortcut map: a key that continues no shortcut ends the
  // sequence and does nothing.
  reset();
  qDebug().noquote() << QStringLiteral("Shortcut sequence dropped: %1").arg(text(typed));
  return take(key);
}

void ShortcutSequenceWait::pauseElapsed() {
  m_pause.stop();
  if (m_keys.isEmpty()) return;
  const QKeySequence waited = pending();
  const bool here = m_receiver && m_hooks.takesKeysOf && m_hooks.takesKeysOf(m_receiver);
  QAction* action = here ? match(waited).exact : nullptr;
  if (action == nullptr) {
    cancel(QStringLiteral("its command is not available"));
    return;
  }
  reset();
  run(action, QStringLiteral("Shortcut sequence after the pause: %1"), waited);
}

void ShortcutSequenceWait::cancel(const QString& why) {
  if (m_keys.isEmpty()) return;
  const QKeySequence started = pending();
  reset();
  qDebug().noquote() << QStringLiteral("Shortcut sequence cancelled: %1 (%2)").arg(text(started), why);
}

} // namespace mitcad
