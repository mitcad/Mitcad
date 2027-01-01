// SPDX-License-Identifier: MIT
#pragma once

// Draft's Type (mitcad#4618, app/COMMANDS.md "Draft: Parting Line"):
// Fixed Plane (the faces tilt about where they meet a plane, the inputs as
// before) or Parting Line (the faces are drafted from edges of the body,
// curved ones too): which inputs each shows, the type a saved draft opens
// in, and the parting line's options in the definition.

#include <QJsonArray>
#include <QJsonObject>
#include <QString>
#include <QStringList>

#include "../framework/Command.hpp"
#include "../framework/Selection.hpp"

namespace mitcad::cmd {

// The two faces an edge's name "E{<a>|<b>}" gives, split at its '|' outside
// brackets (a face's own name may hold edge names); none when the name does
// not tell them (an imported draft's names, say). Linear Dimension's too.
QStringList facesOfEdge(const QString& edge);

// The Type input's id and its choices' ids.
extern const QString kDraftType;
extern const QString kFixedPlane;
extern const QString kPartingLine;

// The Type input: Fixed Plane (the default) or Parting Line.
InputDef draftTypeInput();

// The panel's type: from a parting line, or about a fixed plane.
bool draftFromPartingLine(const CommandState& state);
bool draftAboutPlane(const CommandState& state);

// The type a saved draft opens in: Parting Line for a draft from a parting
// line, else Fixed Plane (a draft about fixed edges too: Fixed Plane shows
// them, mitcad#4619).
QString draftTypeOf(const QJsonObject& feature);

// The key a saved Parting Line draft's Pull Direction loads from: `pull`
// (the panel writes it there), or `plane` where the draft has no `pull` (an
// imported draft gives its pull direction as the plane).
QString partingPullKey(const QJsonObject& feature);

// The Faces a Parting Line draft on both sides keeps (Fixed Plane's Faces,
// hidden in the type): the faces loaded with a draft opened for edit (an
// imported one names its faces, which may lie on either side of the
// parting line) or picked before the type changed, where all are of `body`
// and each edge of the parting line is an edge of one of them; otherwise
// none, and the model drafts the faces on both sides. One Side has Faces of
// its own (partingFacesInput, mitcad#5808).
QJsonArray partingFaces(const Selection& faces, const Selection& edges, const QString& body);

// Writes a Parting Line draft's options into `def`: its faces (One Side:
// the faces picked in its Faces, partingFacesInput; Two Sides and
// Symmetric: those partingFaces keeps), its sides (writeDraftSides),
// `flip`, `other_side` (One Side without faces only) and `tangent_chain`
// (false only), each only where it is set.
void writePartingOptions(const CommandState& state, const QString& body, QJsonObject& def);

// True while Draft Sides is One Side (the input "draft_type").
bool draftOnOneSide(const CommandState& state);

// Writes Draft Sides into `def`, in either type (mitcad#4819): Two Sides
// as `angle2` (the Angle 2 field's expression), Symmetric as `symmetric`,
// One Side as neither.
void writeDraftSides(const CommandState& state, QJsonObject& def);

// Pull Direction's tooltip in a state (mitcad#4819): in Fixed Plane it may
// be left out for the plane's normal; in Parting Line it is needed.
QString pullDirectionTooltip(const CommandState& state);

// Parting Line's own Faces (mitcad#5808, app/COMMANDS.md "Draft: Faces of
// a Parting Line draft"): optional, after Parting Line, shown with One Side.
// Empty, the model drafts the faces on the side Other Side gives; with
// faces, those are drafted (the model's `faces`), which settles an edge
// whose two faces both fall away from it on the same side.
extern const QString kPartingFaces;

// The input: faces of the parting line's body, any number, none needed.
InputDef partingFacesInput();

// True while the input shows: Parting Line with One Side.
bool partingFacesShown(const CommandState& state);

// True while Other Side has a say: not while Faces names the faces to draft
// (the input keeps its check, which counts again once Faces is cleared).
bool otherSideEnabled(const CommandState& state);

// What is wrong with the faces picked for a Parting Line draft, in words
// for the panel (under Faces); empty when nothing is, or Faces is empty or
// hidden. A face of another body, both faces beside one edge of the line,
// a picked edge with none of the faces beside it, and (Tangent Chain off)
// a face beside none of the picked edges; edges whose names do not tell
// their faces (an imported draft's) are left to the model, which checks
// them and a face no longer on the body.
QString partingFacesProblem(const CommandState& state, const QString& body);

// Loads a saved draft's faces into Faces: for a draft from a parting line
// its faces (`faces`, the items the caller made of them), otherwise none.
void loadPartingFaces(const QJsonObject& feature, const Selection& faces, CommandState& state);

// Move Parting Line (mitcad#5972, app/COMMANDS.md "Draft: Move Parting
// Line"): a check box after Draft Sides, off by default, shown in Fixed
// Plane while Fixed Edges is empty (fixed edges are the faces' own hinges;
// a parting line has no single far end). On, the model's
// `move_parting_line`: each side's faces turn about their far end.
extern const QString kMovePartingLine;

// The input.
InputDef movePartingLineInput();

// True while the input shows: Fixed Plane with no fixed edges picked.
bool movePartingLineShown(const CommandState& state);

// Writes `move_parting_line` into `def` where the input shows and is on.
void writeMovePartingLine(const CommandState& state, QJsonObject& def);

// Loads a saved draft's `move_parting_line` into the input.
void loadMovePartingLine(const QJsonObject& feature, CommandState& state);

} // namespace mitcad::cmd
