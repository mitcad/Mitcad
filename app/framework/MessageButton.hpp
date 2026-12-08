// SPDX-License-Identifier: MIT
#pragma once

#include <functional>

#include <QString>

namespace mitcad {

// A second button of a message, before its own (mitcad#3617,
// MessageCenter::postAction, MainWindow::showActionStatus): its label, what
// it does and its tooltip; none when the label is empty.
struct MessageButton {
  QString label;
  std::function<void()> run;
  QString tooltip;
};

} // namespace mitcad
