// SPDX-License-Identifier: MIT
#pragma once

// The preset of a new design (mitcad#3547): Quick New, the quick-access
// group's New Design, the Start page's New Design tile, the project
// indicator's New Design… and the Projects panel's New Design (its toolbar
// and context menus) ask which preset, Hybrid, Assembly, Component or Drawing Only, with
// Hybrid selected and "Remember my choice"; the answer remembered is the
// preference Preferences › General › Default design preset (the setting
// documents/newDesignPreset: ask, hybrid, assembly, part or drawing), which Ask every
// time puts back to the question. File › New Design… always asks. The
// presets' icons and names, which the design lists and the Browser's Root
// row show, are in DesignPresetIcons.hpp.
//
// Own presets (mitcad#4973): sets of the nine design policy settings saved
// under a name (the setting designPolicy/ownPresets, a JSON list of {name,
// policy}), offered wherever a preset is chosen besides the built-in ones;
// their name is their id. OwnDesignPresets.hpp hands them to the model. In a
// project with a design policy the project's policy comes first
// (projectPresetOffer).

#include <optional>

#include <QJsonArray>
#include <QJsonObject>
#include <QList>
#include <QString>
#include <QStringList>

class QWidget;

namespace mitcad {

// The preference's stored ids, the question first: "ask", "hybrid",
// "assembly", "part", "drawing" (Drawing Only, mitcad#5815), then the own presets' names.
QStringList newDesignPresetIds();
// Whether `id` is a preset's ("hybrid", "assembly", "part", "drawing" or an own
// preset's name; not "ask").
bool isDesignPresetId(const QString& id);
// Whether `id` is a built-in preset's ("hybrid", "assembly", "part", "drawing").
bool isBuiltInDesignPresetId(const QString& id);
// The preference's text as Preferences shows it: Ask every time, Hybrid,
// Assembly, Component, Drawing Only, or an own preset's name.
QString newDesignPresetLabel(const QString& id);

// An own preset (mitcad#4973): its name and its nine settings.
struct OwnDesignPreset {
  QString name;
  QJsonObject policy;
};
// The own presets as saved (designPolicy/ownPresets), in their order.
QList<OwnDesignPreset> ownDesignPresets();
// The list as JSON ([{name, policy}]), as the model reads it.
QJsonArray ownDesignPresetsJson(const QList<OwnDesignPreset>& presets);
// Writes the list into the settings as it is (checked before: OwnDesignPresets.hpp).
void writeOwnDesignPresets(const QList<OwnDesignPreset>& presets);
// Checks `presets` with the model (names, settings), then saves them and
// hands them to the model. False with the reason in words, nothing changed,
// when they are refused. Defined in OwnDesignPresets.cpp; declared here so
// that Design Policy needs no header of the bridge.
bool storeOwnDesignPresets(const QList<OwnDesignPreset>& presets, QString* error);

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

// What the question offers: the presets (ids) in order, the default button's
// preset, whether Remember my choice is there, and a line about a project's
// policy (empty: none).
struct NewDesignPresetOffer {
  QStringList presets;
  QString defaultPreset;
  bool remember = true;
  QString note;
};
// The question with every preset (the built-in ones, then the own ones),
// Hybrid the default, Remember my choice there.
NewDesignPresetOffer allDesignPresetsOffer();

// The question (a Question message box, a sheet on macOS): Hybrid (the
// default), Assembly, Component, Drawing Only and Cancel, the check box Remember my
// choice off. None when it is canceled (Cancel, Esc, the window closed).
std::optional<NewDesignPresetAnswer> askNewDesignPreset(QWidget* parent);
// The same with what `offer` offers: a button per preset (an own preset's
// button named newDesignPresetOwn, its property "preset" its name).
std::optional<NewDesignPresetAnswer> askNewDesignPreset(QWidget* parent, const NewDesignPresetOffer& offer);

// A project's design policy for new designs (mitcad#4973), from
// project_settings' `shared.design_policy`: none when absent.
struct ProjectDesignPolicy {
  bool present = false;
  QString defaultPreset; // an id or an own preset's name
  bool enforced = false;
  QStringList allowed; // enforced: the allowed presets
  QString summary;     // "Assembly, enforced: Assembly or Component"
  QJsonArray presets;  // the own presets it stores, [{name, policy}]
};
ProjectDesignPolicy projectDesignPolicyOf(const QJsonObject& shared);

// What New Design asks in a project with a design policy: none when it
// takes a preset without the question (enforced with one allowed preset:
// `*chosen` is it); else the offer: soft, every preset with the project's
// default as the default button; enforced, the allowed ones. Remember my
// choice is not offered: the project's policy decides in it.
std::optional<NewDesignPresetOffer> projectPresetOffer(const ProjectDesignPolicy& policy, QString* chosen);

} // namespace mitcad
