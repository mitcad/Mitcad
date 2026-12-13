// SPDX-License-Identifier: MIT
#pragma once

// Preferences › Display › Show hints in the message band (mitcad#4535,
// GitHub mitcad/Mitcad#1486): on by default, a hint (NoticeLevel::Hint, such
// as a sketch drag's) shows in full in the Floating message band as every
// message does. Off, the band leaves hints out: they are still recorded in
// the session's history (View › Message History lists them) but neither
// shown nor given the band's row (MessageLog::setHintsShown). Warnings,
// errors, information, successes, progress, messages with a button and a
// sketch's notices show as before; the Docked status bar's line is not
// affected. Kept in the application's settings (`view/messageBandHints`, a
// bool; no key is on) and applied at once: saveMessageBandHints tells
// MessageBandHintsNotifier, which every window's MessageCenter follows.
// Plain Qt Core.

#include <QObject>
#include <QString>

namespace mitcad {

QString messageBandHintsKey();
// The saved choice; on without one.
bool savedMessageBandHints();
// Saves it at once and tells MessageBandHintsNotifier; false when it was
// already so.
bool saveMessageBandHints(bool shown);

// Tells every window's messages that the choice changed
// (saveMessageBandHints, from Preferences, Restore Defaults or an import of
// the settings).
class MessageBandHintsNotifier : public QObject {
  Q_OBJECT

public:
  static MessageBandHintsNotifier& instance();

signals:
  void messageBandHintsChanged(bool shown);
};

} // namespace mitcad
