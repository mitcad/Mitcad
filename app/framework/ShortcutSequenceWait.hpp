// SPDX-License-Identifier: MIT
#pragma once

#include <functional>

#include <QKeyCombination>
#include <QKeySequence>
#include <QList>
#include <QObject>
#include <QPointer>
#include <QSet>
#include <QString>
#include <QTimer>

class QAction;
class QEvent;
class QKeyEvent;
class QWidget;

namespace mitcad {

// A configurable shortcut whose keys start a configurable one that is one
// key longer in the same context, allowed by shortcutWaitsForLonger: two
// keys and three (mitcad#2900: G, R for 2-Point Rectangle and G, R, R for
// 2-Point Rounded Rectangle), or one key and two (mitcad#6711: D for
// Dimension and D, F for Fillet). Qt's shortcut map would run the shorter
// command at once and never reach the longer one, so the keys whose first
// key starts such a pair are taken here, from the application's events:
//
// - A key whose first key starts such a pair, both commands available now
//   (their actions enabled), is offered to the window's shortcuts
//   (ShortcutOverride): it is taken (the offer accepted, its press and
//   release kept from the widget) and the sequence starts. Any other key is
//   left to Qt, so other shortcuts run as before, and a text field
//   (PreviewHold::editsText) keeps its keys. A taken key offered again
//   before its press (Qt does so for a press sent by a program, such as the
//   UI tests' driver) stays taken and counts once.
// - The keys so far that are a command's whole shortcut run it at once,
//   unless a longer shortcut of an available command starts with them:
//   then the window waits kPauseMs for the next key ("Shortcut sequence
//   waits for a third key: G, R", "… for a second key: D"). The pause runs
//   the shorter command ("Shortcut sequence after the pause: G, R"); the
//   next key runs the longer one ("Shortcut sequence: G, R, R"); another key
//   runs the shorter one and then counts as a key of its own ("ended by
//   another key"); Esc runs nothing.
// - A first key is taken only when the widget, its filters and its parents
//   leave it to the shortcuts (asked with its offer, as Qt asks: a drawing
//   keeps the model's keys and what is typed for its command line, a command
//   its own key).
// - A held key starts no one-key and two-key pair: it runs its command once.
//   A key that starts a sequence with such a key further on (G of G, D
//   beside D and D, F) is taken too, or its D would start D, F.
// - Keys that only start a longer shortcut wait for the next key as Qt
//   does; a key that continues none ends the sequence and does nothing, as
//   in Qt ("Shortcut sequence dropped: G, X").
// - A change of the keyboard focus (a text field, another window or
//   document, the application left) and cancel() give a started sequence
//   up: nothing runs ("Shortcut sequence cancelled: G, R (<why>)").
// - A key of a non-Latin layout (mitcad#5001, KeyPosition.hpp) that
//   matches no command's key counts as the Latin key at its place, with
//   the same modifiers: as the first key it starts such a pair or another
//   sequence, or runs a command whose whole key it is ("Shortcut by the
//   key's position: L"), unless the widget or a filter keeps that Latin
//   key from the shortcuts (asked with its offer; then nothing runs); in a
//   started sequence it continues it. Taken here, so that a platform's own
//   mapping does not run the command again.
class ShortcutSequenceWait : public QObject {
public:
  // The wait after a shortcut that starts a longer one: the moment Keyboard
  // Shortcuts' recording waits before it ends.
  static constexpr int kPauseMs = 1000;

  struct Hooks {
    // The actions of the configurable commands (their installed keys).
    std::function<QList<QAction*>()> actions;
    // Those of them whose keys count for a one-key and two-key pair now
    // (none given: all). With a drawing open the window leaves out the
    // commands that would leave it, so that the drawing's Dimension starts
    // on D at once beside D, F for Fillet (mitcad#6711). Asked only for a
    // key that starts such a pair among `actions`, of which these are some
    // (mitcad#7101).
    std::function<QList<QAction*>()> oneKeyActions;
    // Whether a key given to `widget` is a key of these commands' window
    // (the document shown, the widget in its window or one of its panels).
    std::function<bool(const QWidget* widget)> takesKeysOf;
    // Triggers a command's action as its key does
    // (CommandRegistry::triggerByKey, mitcad#7828); none: QAction::trigger.
    std::function<void(QAction*)> trigger;
  };

  ShortcutSequenceWait(Hooks hooks, QObject* parent);

  // Watches the application's keys and its keyboard focus.
  void install();

  // An event the application delivers (eventFilter): true when the key was
  // taken here. Public for the unit test.
  bool handle(QObject* watched, QEvent* event);
  // The pause after a waiting shortcut ended (the timer's end; public for
  // the unit test).
  void pauseElapsed();
  // Gives a started sequence up, nothing run (the context changed, the
  // keyboard moved).
  void cancel(const QString& why);

  // The keys so far of a started sequence (empty: none).
  QKeySequence pending() const;
  // A whole shortcut typed that waits for a longer one's next key.
  bool waiting() const { return m_pause.isActive(); }

protected:
  bool eventFilter(QObject* watched, QEvent* event) override;

private:
  struct Match {
    QAction* exact = nullptr; // an available command whose key it is
    bool longer = false;      // an available command's longer key starts with it
  };
  Match match(const QKeySequence& typed) const;
  // Whether `key` starts a two-key shortcut that a three-key one of an
  // available command continues.
  bool startsWaitingPair(QKeyCombination key) const;
  // Whether `key` is a one-key shortcut that a two-key one of an available
  // command continues (mitcad#6711), or starts a sequence with such a key
  // further on.
  bool startsOneKeyPair(QKeyCombination key) const;
  bool offered(QWidget* widget, QKeyEvent* key);
  // Whether the widget, its filters or its parents keep the Latin key
  // `placed` at the place of `key` from the shortcuts (its offer accepted).
  bool keptFromShortcuts(QWidget* widget, const QKeyEvent& key, QKeyCombination placed);
  // The offer accepted: its press and release are kept from the widget.
  bool take(QKeyEvent* key);
  void reset();
  void run(QAction* action, const QString& how, const QKeySequence& keys);
  // The action triggered, when it is there and on.
  void trigger(QAction* action) const;

  Hooks m_hooks;
  QList<QKeyCombination> m_keys;
  QPointer<QWidget> m_receiver;
  QTimer m_pause;
  int m_takenPress = 0;   // the key code whose press is kept (0: none)
  QSet<int> m_takenReleases; // key codes whose release is kept
  bool m_probing = false;    // keptFromShortcuts asks the widget
};

} // namespace mitcad
