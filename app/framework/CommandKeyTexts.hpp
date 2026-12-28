// SPDX-License-Identifier: MIT
#pragma once

#include <QString>

#include <functional>

class QObject;

namespace mitcad {

class CommandRegistry;

// Texts that name a command with its key (mitcad#7257): the key is the one
// the command has now in Keyboard Shortcuts, and there are no parentheses
// when it has none.

// Runs `update` now, and again each time the keys of the command `id` have
// changed, while `receiver` lives: for a label or a tooltip that stays shown.
void followCommandKeys(const CommandRegistry& registry, const QString& id, QObject* receiver,
                       const std::function<void()>& update);

// After Finish Sketch: Extrude, with its key, a profile, or go on sketching.
QString sketchFinishedHint(const CommandRegistry& registry);
// After a drawing came in as a sketch, `name` its file's name:
// "Inserted plate.dxf. Extrude (E) a profile of it."
QString insertedSketchHint(const CommandRegistry& registry, const QString& name);
// The same with a sketch for each layer, `sketches` of them (1: "into a
// sketch of its layer").
QString insertedLayersHint(const CommandRegistry& registry, const QString& name, int sketches);
// "Inserted logo.svg: its filled regions are selected. Extrude (E) them."
QString insertedRegionsHint(const CommandRegistry& registry, const QString& name);
// "Inserted wing.dat: its profile is selected. Extrude (E) it."
QString insertedProfileHint(const CommandRegistry& registry, const QString& name);

// The Sketch Palette's box: Construction with its key.
QString constructionLabel(const CommandRegistry& registry);
// What Construction turned to with nothing selected: "New geometry is
// construction geometry (X)."; `construction` false: normal geometry.
QString constructionModeHint(const CommandRegistry& registry, bool construction);
// The same while Project runs: "Project: the next picks are …".
QString projectConstructionHint(const CommandRegistry& registry, bool construction);
// Keep Selection's tooltip, in the Sketch Palette and in Preferences.
QString keepSelectionTooltip(const CommandRegistry& registry);

} // namespace mitcad
