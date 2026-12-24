// SPDX-License-Identifier: MIT
// The sections of a milling operation's panel (designs: operation panel
// order, 2026-12-13): every input of camOperationCommand in one of a fixed
// list of sections, in the order a machinist sets an operation up: what
// to cut, with what, how fast, how deep, how, then the rarer settings
// folded. Only the order of the rows, their headings, which start folded,
// their lines while folded and a remembered fold change: no input, value
// or default does.
#pragma once

#include "framework/Command.hpp"

#include <functional>

#include <QString>
#include <QVector>

namespace mitcad::cam {

enum class OpSection {
  Header, // setup and name, no heading
  Geometry,
  Tool,
  FeedsAndSpeeds,
  Depths,
  VCarve, // a V-Carve's values and Clearance Tools (`vcarve_…`, mitcad#5844)
  Passes,
  Drilling,
  Tabs,
  Entry,
  Heights,
  Linking,
  SpindleAndCoolant,
  More,
};

// The section of an input by its id; `known` false for an id the table
// does not have (it goes to More).
OpSection operationSectionOf(const QString& id, bool* known = nullptr);

// The heading of a section in sentence case; empty for the header.
QString operationSectionHeading(OpSection section);

// Whether a section starts folded (Tabs: unless Holding Tabs is on;
// Heights: not on Drill).
bool operationSectionFolded(OpSection section, bool drill, const CommandState& state);

// The key a section's fold is remembered under; empty: not remembered
// (Tabs: a through cut must show its tabs).
QString operationSectionRemembered(OpSection section, bool drill);

// Puts the inputs in section order (stable: their order inside a section
// is kept; an input beside the one before stays with it), the heading on
// each section's first input with its fold, its line while folded
// (`summary`) and its remembered key; the headings the inputs had are
// replaced. Ids the table does not have go to More (and are logged).
void arrangeOperationSections(
    QVector<InputDef>& inputs, bool drill,
    const std::function<QString(OpSection, const CommandState&, const CommandContext&)>& summary);

} // namespace mitcad::cam
