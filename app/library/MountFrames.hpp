// SPDX-License-Identifier: MIT
#pragma once

// The mount frames of library parts (mitcad#525; docs/libraries.md, "Mount
// frames"; the model's side in reference/linked-designs.md, "Mount frames"): what Insert
// from Library and Place Part read of a manifest's `mounts` block and of
// the model's `mount_preview` answers. Plain Qt Core, for the unit tests.

#include <QJsonArray>
#include <QJsonObject>
#include <QJsonValue>
#include <QString>
#include <QStringList>
#include <QVector>

namespace mitcad {

// A frame as the manifest lists it: its name, kind (face, hole, shaft,
// grid, foot) and joint (rigid, planar, revolute, cylindrical, slider).
struct MountFrameInfo {
  QString name;
  QString kind = QStringLiteral("face");
  QString joint = QStringLiteral("rigid");
  QJsonObject raw;
};

// The frames of a `mounts` block (the manifest's, or the answers'
// `frames`), each name once; an entry without a name is left out.
QVector<MountFrameInfo> mountFramesOf(const QJsonValue& mounts);

// How a placed part may move, for people: "fixed", "free on the face",
// "turns", "turns and slides", "slides".
QString mountJointText(const QString& joint);

// What a frame mounts on, for people: "on a face", "into a hole", "onto a
// shaft", "a grid", "on a grid".
QString mountKindText(const QString& kind);

// A frame's name in words, as the app shows it (mitcad#6920): `_` and `-` as
// spaces and each word with a capital ("end_a": "End A", "seat": "Seat"); a
// name written so already ("BottomEdge") stays. Commands, files and logs
// keep the name as it is.
QString mountFrameWords(const QString& name);

// The name of a joint origin as the app's texts show it: one named after its
// mount frame ("mount:end_a", as Build's components name theirs) by the
// frame in words ("End A"), any other as it is.
QString mountOriginWords(const QString& name);

// "Foot (on a grid, fixed)": the frame in words, for people.
QString mountFrameLabel(const MountFrameInfo& frame);

// "foot (on a grid, fixed)": with the name as it is, for the log.
QString mountFrameLog(const MountFrameInfo& frame);

// The options a person set by hand hold a part's size (mitcad#6920;
// `mount_preview`'s `sizes`: {"<frame>": {"by", "options"}}): one of those
// that set the size of `frame`, or the row itself (kRowByName) where only
// the rows set it.
inline const char* const kRowByName = "(row)";
bool mountSizeByHand(const QJsonObject& sizes, const QString& frame, const QStringList& byHand);

// Whether the size at `frame` follows the hole: a hole can choose it, and
// no person has.
bool mountSizeFollows(const QJsonObject& sizes, const QString& frame, const QStringList& byHand);

// The frames of `sizes` whose size a person holds (mitcad#7310): a
// placement by any of the component's ends leaves these as they are.
QStringList mountSizesKept(const QJsonObject& sizes, const QStringList& byHand);

// Whether a frame of the kind goes on an axis (a hole's wall or rim, a
// shaft) rather than on a plane (a face, a grid).
bool mountTakesAxes(const QString& kind);

// Cells as the answers give them ([[1, 0], [2, 0]]): "(1, 0) and (2, 0)".
QString mountCellsText(const QJsonArray& cells);

// Whether Place Component places a component with this `mounts` block by a
// mount frame: when it lists one. A Build part without one (a slot profile,
// its frames in `build.frames`; mitcad#3997) goes in at the origin, as any
// other (mitcad#6923).
bool insertPlacesByFrames(const QJsonValue& mounts);

// The systems of a `mounts` block (mitcad#3997; docs/libraries.md, "Mount
// frames"): each grid's `system`, each foot's `systems` and the
// `system_options` of a frame whose system follows a parameter (every
// system a configured part can be), each once (case does not count), in
// the block's order.
QStringList mountSystemsOf(const QJsonValue& mounts);

// The systems the component picker lists a part under (mitcad#3997): its
// Build systems ("B8 30, I5 20", Part::systemText) and its mount frames'
// systems, each once (case does not count), joined with ", ".
QString pickerSystems(const QString& buildSystems, const QStringList& mountSystems);

// Whether the picker's System choice `chosen` shows a part listed under
// `systems` (pickerSystems): any choice when the part names no system (a
// part made for no system fits any), else when one of them is the choice,
// case aside; every part when the choice is empty (All systems).
bool systemChoiceShows(const QString& systems, const QString& chosen);

// A part of a library design of several parts (mitcad#2909, mitcad#2947;
// docs/libraries.md, "Parts"), as library_show gives a component's
// `parts`: its id (insert_component's `library.part`), its name and the
// mount frames that are its own (`frames`, the names).
struct DesignPartInfo {
  QString id;
  QString name;
  QStringList frames;
};

// The parts of a component (library_show's `parts`), each id once; an
// entry without an id is left out, one without a name is named by its id.
QVector<DesignPartInfo> designPartsOf(const QJsonValue& parts);

// The frames of a `mounts` block that are the part's own, in the block's
// order: those Place Part offers when the part is inserted alone.
QJsonArray partMounts(const QJsonArray& mounts, const DesignPartInfo& part);

} // namespace mitcad
