// SPDX-License-Identifier: MIT
#include "DeliveryWait.hpp"

#include <utility>

#include <QApplication>
#include <QObject>
#include <QString>
#include <QTimer>

#include "BusyTurns.hpp"

namespace mitcad {

namespace {
constexpr int kAskAgainMs = 200;
}

bool deliveryWaits(QObject* context, const std::function<bool()>& busy, std::function<void()> again) {
  if (BusyTurns::active()) {
    BusyTurns::afterScope(context, QStringLiteral("delivery"), std::move(again));
    return true;
  }
  if (QApplication::activeModalWidget() != nullptr || (busy && busy())) {
    QTimer::singleShot(kAskAgainMs, context, std::move(again));
    return true;
  }
  return false;
}

} // namespace mitcad
