// SPDX-License-Identifier: MIT
#pragma once

// The steps that take a command, a panel or a hidden design's tab away
// (mitcad#8175): each one is done although another failed. An exception out of
// one, a ModelBusy above all (a job that began between two of them), left the
// rest undone before: a panel that no key and no button closed, or a tab
// chosen with the other design still in sight.

#include <exception>
#include <utility>

#include <QDebug>
#include <QString>

#include "../mcp/LogNames.hpp"

namespace mitcad {

// Runs `step`; false when an exception out of it ended it, logged with `what`
// ("Step failed, the next go on: <what>: <reason>").
template <typename Step>
bool endingStep(const QString& what, Step&& step) {
  try {
    std::forward<Step>(step)();
    return true;
  } catch (const std::exception& error) {
    qWarning().noquote() << QStringLiteral("Step failed, the next go on: %1: %2")
                                .arg(what, logname::text(QString::fromUtf8(error.what())));
    return false;
  }
}

} // namespace mitcad
