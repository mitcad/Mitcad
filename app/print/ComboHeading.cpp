// SPDX-License-Identifier: MIT
#include "ComboHeading.hpp"

#include <QComboBox>

#include "../framework/ChoiceHeading.hpp"
#include "../framework/Command.hpp"

namespace mitcad {

void addComboHeading(QComboBox* combo, const QString& title) {
  combo->addItem(title, choiceHeadingPrefix() + title);
  // As a panel's headings (CommandPanel, mitcad#655).
  makeChoiceHeading(combo, combo->count() - 1);
}

} // namespace mitcad
