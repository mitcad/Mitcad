// SPDX-License-Identifier: MIT
#include "MessageBandHints.hpp"

#include <QSettings>

namespace mitcad {

QString messageBandHintsKey() { return QStringLiteral("view/messageBandHints"); }

bool savedMessageBandHints() { return QSettings().value(messageBandHintsKey(), true).toBool(); }

bool saveMessageBandHints(bool shown) {
  if (savedMessageBandHints() == shown) {
    return false;
  }
  {
    QSettings settings;
    settings.setValue(messageBandHintsKey(), shown);
  }
  emit MessageBandHintsNotifier::instance().messageBandHintsChanged(shown);
  return true;
}

MessageBandHintsNotifier& MessageBandHintsNotifier::instance() {
  static MessageBandHintsNotifier notifier;
  return notifier;
}

} // namespace mitcad
