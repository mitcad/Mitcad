// SPDX-License-Identifier: MIT
#pragma once

#include <QObject>
#include <QString>
#include <Qt>

class QEvent;

namespace mitcad {

// The characters typed with AltGr belong to the text field with the
// keyboard, never to a shortcut (mitcad#5457, app/COMMANDS.md "AltGr's
// characters in text fields").
//
// Windows reports AltGr as Ctrl and Alt together, so AltGr+E, the euro sign
// on many European layouts, is Quick Snapshot's Ctrl+Alt+E. Qt offers a key
// to the focused widget before its shortcuts (QEvent::ShortcutOverride),
// but its text fields keep only keys without modifiers or with Shift: the
// shortcut ran and nothing was typed. TextFieldKeys keeps the offer for a
// text field when the key types a character there.

// How the platform reports the key that types a layout's further characters.
enum class TypingPlatform {
  Windows, // AltGr: Ctrl and Alt together
  MacOS,   // Option: Qt's Alt; Qt's Ctrl is Command
  Other,   // AltGr: a modifier of its own (Qt::GroupSwitchModifier)
};

TypingPlatform currentTypingPlatform();

// Whether a key with these modifiers and this text (QKeyEvent::text) types
// a character by AltGr, or by Option on macOS. Ctrl+Alt with a key that has
// no such character gives no printable text and is a shortcut, as are
// Command+Option on macOS and Ctrl+Alt on Linux, whatever their text.
bool typesWithAltGr(Qt::KeyboardModifiers modifiers, const QString& text, TypingPlatform platform);

// Watches the application's keys once installed: such a key offered to an
// editable text field (PreviewHold::editsText) is taken as the field's, and
// its press then types the character. Everywhere else the key stays a
// shortcut's. Logged without the character: "Text field keeps a character
// typed with AltGr: <the field's object name, or its class>".
class TextFieldKeys : public QObject {
public:
  explicit TextFieldKeys(TypingPlatform platform, QObject* parent = nullptr);

  // An event the application delivers; true when the offer was taken.
  // Public for the unit test.
  bool handle(QObject* watched, QEvent* event) const;

protected:
  bool eventFilter(QObject* watched, QEvent* event) override;

private:
  TypingPlatform m_platform;
};

// Installs it on the application, for every window and dialog.
void installTextFieldKeys();

} // namespace mitcad
