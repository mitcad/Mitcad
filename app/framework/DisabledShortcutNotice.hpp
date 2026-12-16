// SPDX-License-Identifier: MIT
#pragma once

#include <functional>

#include <QKeyCombination>
#include <QKeySequence>
#include <QList>
#include <QObject>
#include <QString>

#include "ShortcutBindings.hpp"

class QEvent;
class QKeyEvent;
class QWidget;

namespace mitcad {

// A disabled shortcut pressed says why (mitcad#3804, GitHub
// mitcad/Mitcad#1282): saved keys that conflict are disabled
// (conflictingShortcutIds), so their key does nothing, and the window tells
// it in the message band with Open Keyboard Shortcuts, which opens that
// window on the key's conflicts.
//
// It watches the keys the application delivers and takes none of them:
//
// - A key press that reaches a widget of the document's window was taken
//   by no shortcut (Qt's shortcut map and ShortcutSequenceWait keep the
//   presses they run). When the keys so far are a disabled command's key
//   where its key would work now (Hooks::conflicts), `notify` is called
//   with them and their conflicts ("Disabled shortcut pressed: A").
// - Keys that only start a disabled key (G of G, L) wait for the next key
//   ("Disabled shortcut so far: G"); a key that continues none starts
//   again on its own. A shortcut that runs, a change of the keyboard focus
//   or the context, and cancel() give the keys so far up.
// - A text field (PreviewHold::editsText) keeps its keys, and a key in
//   another window, a dialog or a popup is not the window's: nothing is
//   said.
// - A held key (auto-repeat) says nothing again.
// - A key of a non-Latin layout (mitcad#5001) that is no disabled key's
//   counts as the Latin key at its place (KeyPosition.hpp), as in
//   ShortcutSequenceWait: the notice names the Latin key.
class DisabledShortcutNotice : public QObject {
public:
  struct Hooks {
    // The conflicts that disable a command's key `typed` where it would
    // work now; `longer`: a disabled key starts with `typed`
    // (CommandRegistry::disabledShortcutConflicts).
    std::function<QList<ShortcutConflict>(const QKeySequence& typed, bool* longer)> conflicts;
    // Whether a key given to `widget` is a key of the commands' window.
    std::function<bool(const QWidget* widget)> takesKeysOf;
    // A disabled key pressed: what to tell.
    std::function<void(const QKeySequence& typed, const QList<ShortcutConflict>& conflicts)> notify;
  };

  DisabledShortcutNotice(Hooks hooks, QObject* parent);

  // Watches the application's keys and its keyboard focus. Installed
  // before ShortcutSequenceWait, so that the presses that one keeps never
  // come here (the filter installed last sees an event first).
  void install();

  // An event the application delivers (eventFilter): true when it told of
  // a disabled key. Never takes the event. Public for the unit test.
  bool handle(QObject* watched, QEvent* event);
  // Gives the keys so far up.
  void cancel(const QString& why);
  // The keys so far that start a disabled key (empty: none).
  QKeySequence pending() const;

protected:
  bool eventFilter(QObject* watched, QEvent* event) override;

private:
  bool pressed(QWidget* widget, QKeyEvent* key);
  // The keys `keys` typed: told, waiting for more, or neither. `placed`:
  // the Latin key at the last key's place when it is a key of a non-Latin
  // layout (KeyPosition.hpp), tried when the keys as typed are no disabled
  // key's (empty: none).
  bool typed(QList<QKeyCombination> keys, QKeyCombination placed);

  Hooks m_hooks;
  QList<QKeyCombination> m_keys;
  // The press seen last, which Qt gives each parent widget again while no
  // widget accepts it: its event, key and time.
  const QEvent* m_lastPress = nullptr;
  int m_lastKey = 0;
  quint64 m_lastTime = 0;
};

} // namespace mitcad
