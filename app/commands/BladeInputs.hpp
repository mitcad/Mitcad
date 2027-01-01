// SPDX-License-Identifier: MIT
#pragma once

// The rows of a blade in a command panel, shared by Propeller (mitcad#7254)
// and Fan (mitcad#8138): its profile and trailing edge, the least thickness,
// the twist, the stations with the selected one's settings and profile, and
// the tip. The rows' ids are the definition's fields, the same in both
// features, so a panel has one blade. It has a row `diameter` too, the
// circle the blades sweep.
//
// The stations are a list, from the hub outward, a row each: the section,
// where it is and its size. What a station has besides (how it is placed,
// its sweep and lean, a profile of its own, its name) shows for the one
// chosen as Selected Station, which the view draws highlighted; its buttons
// put a station in after it. The blade's airfoil is the shared profile rows
// (AirfoilInputs.hpp) without a prefix, a station's own the same rows under
// "own_": one set, filled with the profile of the selected station, and each
// other station keeps its profile as the definition takes it in its row's
// state.
//
// What the panel and the view show of the blade is the preview report's
// `propeller` (the `propeller_blade` query's answer), which takeBlade keeps.

#include <functional>
#include <optional>
#include <vector>

#include <QHash>
#include <QJsonObject>
#include <QString>
#include <QVector>

#include <gp_Trsf.hxx>

#include "../framework/Command.hpp"

namespace mitcad::cmd {

struct BladePanel {
  // The label of a station's profile that is the blade's ("Same as
  // Propeller"), translated in the context Choice.
  QString sameProfile;
  // The tip's shape a new blade has.
  QString tip;
  // Whether the feature has such a blade in a state (a blower's wheel has
  // none); always when unset.
  std::function<bool(const CommandState&)> shown;
  // Whether the blade's profile shows only while a station takes it (a fan's
  // plates need none); a propeller always has one.
  bool profileWhenTaken = false;
  // Whether the tip has a shape of its own (none under a ring that joins the
  // tips); always when unset.
  std::function<bool(const CommandState&)> tipShown{};
};

// The rows, from Blade profile to Tip.
QVector<InputDef> bladeRows(const BladePanel& panel, const CommandContext& context);

// A station of a new blade: `radius` a length or a share ("50 %"), the last
// two empty where the section or the twist has none.
struct BladeStart {
  QString section;
  QString radius;
  QString chord;
  QString thickness;
  QString angle;
};
// For a command's init and a change of its size: these stations, the
// `selected` one (from 0) chosen.
void startStations(CommandState& state, const std::vector<BladeStart>& starts, int selected);

// The rows into a definition's fields; false with `result`'s error and row
// set when a row still needs something. And back from a feature.
bool addBlades(QJsonObject& def, const CommandState& state, Built& result);
void loadBlades(const QJsonObject& feature, CommandState& state, const CommandContext& context);
// Whether the rows can show a feature's profiles.
bool bladesShowable(const QJsonObject& feature);

// Whether the stations have blade angles instead of one pitch.
bool bladeByAngles(const CommandState& state);
// Whether an airfoil station has the blade's profile, not one of its own.
bool bladeProfileTaken(const CommandState& state);

// For a command that fills the rows in (Fan's Type and Size): the keys of the
// value rows the blade has now, by the slots of their parameters
// ("stations[s1].chord", "tip.length"), but for the profile's; and what the
// panel calls such a slot ("Station 1: Chord").
QHash<QString, QString> bladeSlots(const CommandState& state);
QString bladeSlotName(const CommandState& state, const QString& slot);
// loadBlades after the panel is there: every value is evaluated again.
void replaceBlades(const QJsonObject& feature, CommandState& state, const CommandContext& context);

// The blade a preview found (empty: none), kept for the note, the view and
// the angles a change to Blade Angles starts with; a station selected in
// place of one that was removed. True when the state changed.
bool takeBlade(const QJsonObject& blade, CommandState& state);
// A number of it ("spacing_deg"); NaN without one.
double bladeReport(const CommandState& state, const char* key);

// The circle the tips sweep, the hub's two ends, and last the highlighted
// station; the way the blade pulls (with `pulls`) or in its place a wind
// turbine's wind, the way it turns and its leading edge. `seen`: where the view shows the component.
std::vector<ViewZone> bladeZones(const CommandState& state, const std::optional<gp_Trsf>& seen);
std::vector<PreviewMarker> bladeMarkers(const CommandState& state, const std::optional<gp_Trsf>& seen, bool pulls);

} // namespace mitcad::cmd
