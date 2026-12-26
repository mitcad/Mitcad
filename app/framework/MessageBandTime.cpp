// SPDX-License-Identifier: MIT
#include "MessageBandTime.hpp"

#include <initializer_list>

#include <QCoreApplication>
#include <QSettings>

namespace mitcad {

QString messageBandTimeId(MessageBandTime time) {
  switch (time) {
  case MessageBandTime::Long:
    return QStringLiteral("15s");
  case MessageBandTime::UntilClosed:
    return QStringLiteral("until-closed");
  case MessageBandTime::Standard:
    break;
  }
  return QStringLiteral("6s");
}

MessageBandTime messageBandTimeFromId(const QString& id) {
  for (const MessageBandTime time : {MessageBandTime::Long, MessageBandTime::UntilClosed}) {
    if (id == messageBandTimeId(time)) {
      return time;
    }
  }
  return MessageBandTime::Standard;
}

QString messageBandTimeText(MessageBandTime time) {
  // In Preferences' context, where the texts have their translations.
  switch (time) {
  case MessageBandTime::Long:
    return QCoreApplication::translate("mitcad::ViewController", "15\u00a0s (warnings 25\u00a0s)");
  case MessageBandTime::UntilClosed:
    return QCoreApplication::translate("mitcad::ViewController", "Until closed");
  case MessageBandTime::Standard:
    break;
  }
  return QCoreApplication::translate("mitcad::ViewController", "6\u00a0s (warnings 10\u00a0s)");
}

QString messageBandTimeKey() { return QStringLiteral("view/messageBandTime"); }

MessageBandTime savedMessageBandTime() {
  return messageBandTimeFromId(QSettings().value(messageBandTimeKey()).toString());
}

bool saveMessageBandTime(MessageBandTime time) {
  if (savedMessageBandTime() == time) {
    return false;
  }
  {
    QSettings settings;
    settings.setValue(messageBandTimeKey(), messageBandTimeId(time));
  }
  emit MessageBandTimeNotifier::instance().messageBandTimeChanged(time);
  return true;
}

MessageBandTimeNotifier& MessageBandTimeNotifier::instance() {
  static MessageBandTimeNotifier notifier;
  return notifier;
}

} // namespace mitcad
