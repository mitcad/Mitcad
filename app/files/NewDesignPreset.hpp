// SPDX-License-Identifier: MIT
#pragma once

// The preset of a new design (mitcad#3547): Quick New, the quick-access
// group's New Design, the Start page's New Design tile, the project
// indicator's New Design… and the Projects panel's New Design (its toolbar
// and context menus) ask which preset, Hybrid, Assembly or Component, with
// Hybrid selected and "Remember my choice"; the answer remembered is the
// preference Preferences › General › Default design preset (the setting
// documents/newDesignPreset: ask, hybrid, assembly or part), which Ask every
// time puts back to the question. File › New Design… always asks. The
// presets' icons and names, which the design lists and the Browser's Root
// row show, are in DesignPresetIcons.hpp.

#include <optional>

#include <QString>
#include <QStringList>

class QWidget;

namespace mitcad {

// The preference's stored ids, the question first: "ask", "hybrid",
// "assembly", "part".
QStringList newDesignPresetIds();
// Whether `id` is a preset's ("hybrid", "assembly", "part"; not "ask").
bool isDesignPresetId(const QString& id);
// The preference's text as Preferences shows it: Ask every time, Hybrid,
// Assembly, Component.
QString newDesignPresetLabel(const QString& id);

// The preset new designs take without the question, or none when they ask:
// the environment's MITCAD_DESIGN_PRESET when it names a preset (the UI
// tests' start: "ask" there asks), else the preference.
std::optional<QString> rememberedDesignPreset();

// The answer to the question: the preset's id, and whether Remember my
// choice was checked.
struct NewDesignPresetAnswer {
  QString preset;
  bool remember = false;
};

// The question (a Question message box, a sheet on macOS): Hybrid (the
// default), Assembly, Component and Cancel, the check box Remember my
// choice off. None when it is canceled (Cancel, Esc, the window closed).
std::optional<NewDesignPresetAnswer> askNewDesignPreset(QWidget* parent);

} // namespace mitcad
