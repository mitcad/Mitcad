// SPDX-License-Identifier: MIT
#include "KeptInUnit.hpp"

#include <limits>
#include <utility>

#include "../framework/PanelDefaults.hpp"

namespace mitcad::simulate {

KeptText keptIn(std::function<QuantityUnit(const CommandState&)> unit) {
  KeptText kept;
  kept.keep = [unit](const QString& text, const CommandState& state) { return keptText(text, unit(state)); };
  kept.start = [unit](const QString& text, const CommandState& state) { return textFromKept(text, unit(state)); };
  return kept;
}

KeptText keptIn(std::function<Units()> units, QuantityUnit Units::* quantity) {
  return keptIn([units = std::move(units), quantity](const CommandState&) { return units().*quantity; });
}

void followStart(CommandState& state, const QString& command, const QString& input, const QString& builtIn,
                 const QuantityUnit& before, const QuantityUnit& now) {
  const QString made = panelDefaultsUsed() ? madeDefault(command, input) : QString();
  const QString text = state.text(input);
  const QString starts = startInOtherUnit(text, made, builtIn, before, now);
  if (starts != text) {
    state.setText(input, starts);
    // Its value is read again from the new text.
    state.setValue(input, std::numeric_limits<double>::quiet_NaN());
  }
}

void followRange(CommandState& state, const QString& command, const QuantityUnit& before, const QuantityUnit& now) {
  for (const QString& input : {QStringLiteral("range_min"), QStringLiteral("range_max")}) {
    const QString text = state.text(input);
    const double value = state.value(input);
    followStart(state, command, input, QString(), before, now);
    // A row hidden now is not read again when Range shows it.
    if (state.text(input) != text && state.choice(QStringLiteral("range")) != QStringLiteral("fixed")) {
      state.setValue(input, toShown(toModel(value, before), now));
      state.setExpression(input, state.text(input));
    }
  }
}

} // namespace mitcad::simulate
