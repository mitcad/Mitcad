// SPDX-License-Identifier: MIT
#include "CompactView.hpp"

#include <QSettings>

namespace mitcad {

QString compactViewKey() { return QStringLiteral("view/compactView"); }

bool savedCompactView() { return QSettings().value(compactViewKey(), false).toBool(); }

bool saveCompactView(bool on) {
  if (savedCompactView() == on) {
    return false;
  }
  {
    QSettings settings;
    settings.setValue(compactViewKey(), on);
  }
  emit CompactViewNotifier::instance().compactViewChanged(on);
  return true;
}

CompactViewNotifier& CompactViewNotifier::instance() {
  static CompactViewNotifier notifier;
  return notifier;
}

} // namespace mitcad
