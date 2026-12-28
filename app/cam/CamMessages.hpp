// SPDX-License-Identifier: MIT
#pragma once

// The model's CNC sentences with a length or a feed in them, in the
// design's length unit (mitcad#6456): the notes of the speeds and feeds
// calculator, what Add Tool and Edit Tool say of a tool and its holder, the
// problems Simulate finds, the drills, spots and made tools for a setup's
// holes (mitcad#6478), and why an operation or a lathe setup cannot be
// computed, with an operation's notes (mitcad#6495; the newer operations' and
// a template's tools compared, mitcad#6644; the heights an operation starts
// at, drills to and lifts to, and a tool in words, mitcad#6648; a tap's start,
// a wide shank and a tight thread mill, mitcad#6890), and the pieces a
// program cuts free (mitcad#7308). The model writes them in mm.

#include <functional>
#include <vector>

#include <QJsonObject>
#include <QString>
#include <QStringList>

#include "../framework/ModelMessages.hpp"
#include "CamPlayback.hpp"

namespace mitcad::cam {

// A template of the model (ModelMessages.hpp) and which of its values are
// lengths or feeds in mm: "24" is the second and the fourth. The same for its
// cutting speeds in m/min, which an inch design has in ft/min (mitcad#6458);
// its diameters, lengths in mm written without a unit ("Ø6"); its parts,
// values that have lengths of their own (mitcad#6478): another sentence, or
// "Ø6 holes"; and its areas in mm², in the unit's square (mitcad#6644).
struct CamLengthMessage {
  const char* source;
  const char* lengths;
  const char* speeds = "";
  const char* diameters = "";
  const char* parts = "";
  const char* areas = "";
};
extern const CamLengthMessage kCamLengthMessages[];
extern const int kCamLengthMessageCount;

// `english`, a sentence of the model, in the interface language
// (modelMessage) with its lengths and feeds in `unit`: "Pocket 1: the tool
// cuts into the part, 0.0197 in deep.", each number and its unit joined with a
// nonbreaking space (mitcad#6662), also in a millimetre design, also after a
// name and a colon ("Tapping 1: Tool 3 would cut into …", mitcad#6648). A
// sentence that is not in the list above stays as modelMessage gives it; one
// whose translation does not write mm after a length keeps its lengths in mm
// and labelled so.
QString camMessage(const QString& english, const QString& unit);

// The same with `translated` in place of modelMessage, which leaves every
// text in English while the interface is: for the tests of a catalogue that
// is not the interface's.
using MessageTranslation = std::function<QString(const QString& english)>;
QString camMessage(const QString& english, const QString& unit, const MessageTranslation& translated);

// The problems Simulate found as a person reads them, their lengths in
// `unit`; `problems` as the model words them (problemsOf), their places
// unchanged. Written from the model's words each time, so a change of the
// design's unit rounds nothing twice (mitcad#6636).
std::vector<PlayerProblem> problemsInUnit(std::vector<PlayerProblem> problems, const QString& unit);

// The pieces a setup's program cuts free (mitcad#7308), `messages` as the
// model words them, as one text with their lengths in `unit`: a sentence for
// each of the first five, then how many more Simulate's Problems list has.
QString loosePiecesText(const QStringList& messages, const QString& unit);

// Why a rack changer's own moves, or some of them, were not checked
// (mitcad#6620, mitcad#6865), in words: `tool_changes_not_checked` of an
// answer of `cam_playback` or `cam_post`, a line for each reason, as one
// text. Empty when every one of them was checked, or none is the program's.
QString toolChangesNotChecked(const QJsonObject& answer);

} // namespace mitcad::cam
