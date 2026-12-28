// SPDX-License-Identifier: MIT
// The Simulate panels' fields whose unit the design gives (N or lbf, °C or
// °F), kept in the model's unit by Make Default and Repeat (mitcad#7325,
// app/command-notes/simulate-start-values.md): the same quantity in a metric
// and in an inch design. The texts themselves are SimulationUnits.hpp's.
#pragma once

#include <functional>

#include <QString>

#include "../framework/Command.hpp"
#include "SimulationUnits.hpp"

namespace mitcad::simulate {

// For InputDef::withKept: a field shown in the unit `unit` gives now, which
// may follow the panel's other inputs.
KeptText keptIn(std::function<QuantityUnit(const CommandState&)> unit);
// A field of one quantity of the design's units, `units` giving them now.
KeptText keptIn(std::function<Units()> units, QuantityUnit Units::* quantity);

// The field `input` of the panel of `command` after another input changed its
// unit from `before` to `now`: still at its made default or at `builtIn` (in
// the model's unit), it starts in the new unit (startInOtherUnit).
void followStart(CommandState& state, const QString& command, const QString& input, const QString& builtIn,
                 const QuantityUnit& before, const QuantityUnit& now);

// The legend's fixed range (Lowest and Highest, "range_min" and "range_max")
// of a Results panel after the shown quantity changed from one with the unit
// `before` to one with `now`.
void followRange(CommandState& state, const QString& command, const QuantityUnit& before, const QuantityUnit& now);

} // namespace mitcad::simulate
