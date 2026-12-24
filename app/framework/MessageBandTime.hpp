// SPDX-License-Identifier: MIT
#pragma once

// Preferences › Display › Keep messages in the band (mitcad#6253): how long
// the message band shows a message in full (MessageLog::lifetime): 6 s and
// a warning 10 s (the default), 15 s and a warning 25 s, or until it is
// closed. An error (until closed or the next command) and a message with a
// button keep their own rule with every choice. Kept in the application's
// settings (`view/messageBandTime`: `6s`, `15s` or `until-closed`; no key
// is 6 s) and applied at once: saveMessageBandTime tells
// MessageBandTimeNotifier, which every window's MessageCenter follows, the
// AppKit frontend's too. Plain Qt Core.

#include <QObject>
#include <QString>

namespace mitcad {

enum class MessageBandTime {
  Standard,    // 6 s, a warning 10 s
  Long,        // 15 s, a warning 25 s
  UntilClosed, // no message fades
};

// The choice as it is saved and logged; an unknown text is Standard.
QString messageBandTimeId(MessageBandTime time);
MessageBandTime messageBandTimeFromId(const QString& id);

// The choice as Preferences lists it and the preview of a settings profile
// shows it: "15 s (warnings 25 s)", in the interface's language.
QString messageBandTimeText(MessageBandTime time);

QString messageBandTimeKey();
// The saved choice; Standard without one.
MessageBandTime savedMessageBandTime();
// Saves it at once and tells MessageBandTimeNotifier; false when it was
// already so.
bool saveMessageBandTime(MessageBandTime time);

// Tells every window's messages that the choice changed
// (saveMessageBandTime, from Preferences, Restore Defaults or an import of
// the settings).
class MessageBandTimeNotifier : public QObject {
  Q_OBJECT

public:
  static MessageBandTimeNotifier& instance();

signals:
  void messageBandTimeChanged(mitcad::MessageBandTime time);
};

} // namespace mitcad
