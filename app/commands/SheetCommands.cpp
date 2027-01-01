// SPDX-License-Identifier: MIT
// The SHEET PARTS tab (mitcad#210, renamed in mitcad#2602; the model's side in
// reference/sheet-metal.md, "Sheet rules and base Face" to "Sheet Unfold, Refold and Flat
// Pattern"): Sheet Rules, Face, Flange, Contour Flange, Hem, Convert to Sheet Metal, Bend, Fold,
// Corner Round, Corner Chamfer, Unfold, Refold, Sheet Cut and Flat Pattern. Picks on a sheet body
// are faces and edges; the model's `sheet_reference` and `sheet_seam`
// queries turn them into the semantic references (panels, bends,
// boundaries, corners) the definitions keep, and `load` turns those back
// into the faces and edges that carry their names.
#include <algorithm>
#include <array>
#include <cmath>
#include <cstddef>
#include <functional>
#include <initializer_list>
#include <limits>
#include <memory>
#include <optional>
#include <utility>
#include <vector>
#include "framework/ModelMessages.hpp"
#include "framework/UserText.hpp"

#include <QApplication>
#include <QCoreApplication>
#include <QDebug>
#include <QDir>
#include <QFile>
#include <QFileInfo>
#include <QHash>
#include <QJsonArray>
#include <QJsonDocument>
#include <QRegularExpression>
#include <QStringList>

#include <BRepBuilderAPI_MakeVertex.hxx>
#include <BRepExtrema_DistShapeShape.hxx>
#include <Standard_Failure.hxx>
#include <TopoDS_Vertex.hxx>
#include <gp_Dir.hxx>
#include <gp_Pnt.hxx>
#include <gp_Trsf.hxx>
#include <gp_Vec.hxx>

#include "../browser/DocumentHost.hpp"
#include "../framework/CommandRegistry.hpp"
#include "../framework/Dialogs.hpp"
#include "../framework/ModelShapes.hpp"
#include "../framework/TextProfiles.hpp"
#include "CommandFactories.hpp"
#include "CommandSupport.hpp"
#include "Commands.hpp"
#include "JogFigure.hpp"
#include "SheetLimitInputs.hpp"
#include "SheetProcess.hpp"
#include "SheetRulesChoices.hpp"
#include "SheetWallPicks.hpp"
#include "../mcp/LogNames.hpp"

// The labels of this file's fixed choices for the catalogues: the panel
// looks them up in the context Choice (mitcad#2737).
[[maybe_unused]] static const char* const kSheetCommandsChoiceNames[] = {
    QT_TRANSLATE_NOOP("Choice", "Legacy Tear Slot"),
    QT_TRANSLATE_NOOP("Choice", "New Rules"),
    QT_TRANSLATE_NOOP("Choice", "Press Brake"),
    QT_TRANSLATE_NOOP("Choice", "Die Formed"),
    QT_TRANSLATE_NOOP("Choice", "Count"),
    QT_TRANSLATE_NOOP("Choice", "Chord Tolerance"),
    // Contour Flange's Width (mitcad#3127).
    QT_TRANSLATE_NOOP("Choice", "Edge"),
    QT_TRANSLATE_NOOP("Choice", "Between"),
    QT_TRANSLATE_NOOP("Choice", "Flipped"),
    // Bump Bending's Mode (mitcad#5823).
    QT_TRANSLATE_NOOP("Choice", "Automatic"),
    QT_TRANSLATE_NOOP("Choice", "Manual"),
};

namespace mitcad::cmd {
namespace {


QString key(const char* text) { return QString::fromLatin1(text); }

const Choices kSides = {{QStringLiteral("front"), QStringLiteral("Front")},
                        {QStringLiteral("back"), QStringLiteral("Back")}};
// Tear (mitcad#4052) is the model's `slit`: no material removed, its width
// and depth hidden; `tear` is a saved design's Legacy Tear Slot.
const Choices kBendReliefs = {{QStringLiteral("rectangular"), QStringLiteral("Rectangular")},
                              {QStringLiteral("round"), QStringLiteral("Round")},
                              {QStringLiteral("slit"), QStringLiteral("Tear")}};

// Whether a bend relief choice has a size: not Tear, and not a saved
// Legacy Tear Slot's depth (hidden since the slot was retired).
bool reliefWidthShown(const QString& type) { return type != QStringLiteral("slit"); }
bool reliefDepthShown(const QString& type) {
  return type != QStringLiteral("slit") && type != QStringLiteral("tear");
}
const Choices kCornerReliefs = {{QStringLiteral("rectangular"), QStringLiteral("Rectangular")},
                                {QStringLiteral("round"), QStringLiteral("Round")},
                                {QStringLiteral("tear"), QStringLiteral("Tear")}};

InputDef bendReliefInput(const QString& id, const QString& label) {
  return choiceInput(id, label, kBendReliefs, QStringLiteral("round"))
      .withChoices([id](const CommandState& state) {
        Choices choices = kBendReliefs;
        for (auto& choice : choices) {
          choice.second = QCoreApplication::translate("Choice", choice.second.toUtf8().constData());
        }
        // Keep the saved value until the user chooses a supported relief.
        if (state.choice(id) == QStringLiteral("tear")) {
          choices.append({QStringLiteral("tear"), QCoreApplication::translate("Choice", "Legacy Tear Slot")});
        }
        return choices;
      });
}

const Choices kLengthModes = {{QStringLiteral("tangent"), QStringLiteral("Tangent Length")},
                              {QStringLiteral("inner"), QStringLiteral("Inner Length")},
                              {QStringLiteral("outer"), QStringLiteral("Outer Length")},
                              {QStringLiteral("outer_tangent"), QStringLiteral("Outer Tangent Length")}};
const Choices kPositions = {{QStringLiteral("bend_line"), QStringLiteral("Bend Line")},
                            {QStringLiteral("inside"), QStringLiteral("Inside")},
                            {QStringLiteral("outside"), QStringLiteral("Outside")},
                            {QStringLiteral("edge"), QStringLiteral("At Edge")},
                            {QStringLiteral("bend_end"), QStringLiteral("Bend End")}};
// A flange's positions leave out Bend End (the model refuses it) and add
// the bend's outer surface touching the side plane through the edge
// (`side_tangent`, mitcad#242: the imports' hems).
const Choices kFlangePositions = {{QStringLiteral("bend_line"), QStringLiteral("Bend Line")},
                                  {QStringLiteral("inside"), QStringLiteral("Inside")},
                                  {QStringLiteral("outside"), QStringLiteral("Outside")},
                                  {QStringLiteral("edge"), QStringLiteral("At Edge")},
                                  {QStringLiteral("side_tangent"), QStringLiteral("Tangent to Side")}};
// A flange's hem form (mitcad#1383; the model's `hem`, mitcad#1378): None is
// a plain flange. Flat, Open and Rolled (mitcad#2112) follow, so that the
// earlier forms keep their places in the list.
const Choices kHemForms = {{QStringLiteral("none"), QStringLiteral("None")},
                           {QStringLiteral("teardrop"), QStringLiteral("Teardrop")},
                           {QStringLiteral("rope"), QStringLiteral("Rope")},
                           {QStringLiteral("double"), QStringLiteral("Double")},
                           {QStringLiteral("flat"), QStringLiteral("Flat")},
                           {QStringLiteral("open"), QStringLiteral("Open")},
                           {QStringLiteral("rolled"), QStringLiteral("Rolled")}};
// The Hem command's forms (mitcad#2112), Flat first.
const Choices kHemCommandForms = {{QStringLiteral("flat"), QStringLiteral("Flat")},
                                  {QStringLiteral("open"), QStringLiteral("Open")},
                                  {QStringLiteral("teardrop"), QStringLiteral("Teardrop")},
                                  {QStringLiteral("rolled"), QStringLiteral("Rolled")},
                                  {QStringLiteral("rope"), QStringLiteral("Rope")},
                                  {QStringLiteral("double"), QStringLiteral("Double")}};
// Where a hem's edge ends up (mitcad#2112): its bend starting at the edge,
// or its bend's outer surface touching the side plane through the edge.
const Choices kHemPositions = {{QStringLiteral("edge"), QStringLiteral("At Edge")},
                               {QStringLiteral("side_tangent"), QStringLiteral("Tangent to Side")}};
// The corner joint of a flange whose wall closes against another wall of
// the sheet (the model's `corner`, mitcad#1410); None is a free end. The
// list takes further joints (flush, overlap) as they come.
const Choices kFlangeCorners = {{QStringLiteral("none"), QStringLiteral("None")},
                                {QStringLiteral("open"), QStringLiteral("Open")},
                                {QStringLiteral("half_open"), QStringLiteral("Half Open")}};
// How much of the edge a flange covers: all of it, all but the offsets
// from its ends, or a width each way from its middle (the model's `width`,
// which may pass the edge's ends, mitcad#242).
const Choices kFlangeWidths = {{QStringLiteral("whole"), QStringLiteral("Whole Edge")},
                               {QStringLiteral("offsets"), QStringLiteral("Offsets from the Ends")},
                               {QStringLiteral("middle"), QStringLiteral("From the Middle")}};
// How the walls of a flange on several edges meet at their corners (the
// model's `miter`, mitcad#1872): on the bisecting plane, or one wall
// running past the other.
const Choices kFlangeMiters = {{QStringLiteral("bisect"), QStringLiteral("Bisect")},
                               {QStringLiteral("earlier_runs_past"), QStringLiteral("Earlier Edge Runs Past")},
                               {QStringLiteral("later_runs_past"), QStringLiteral("Later Edge Runs Past")}};
// A double bend's shape (the model's `shape`, mitcad#3125).
const Choices kDoubleBendShapes = {{QStringLiteral("angle"), QStringLiteral("Angle")},
                                   {QStringLiteral("fix_edges"), QStringLiteral("Fix Edges")},
                                   {QStringLiteral("degrees_45"), QStringLiteral("45 Degrees")},
                                   {QStringLiteral("full_radius"), QStringLiteral("Full Radius")},
                                   {QStringLiteral("degrees_90"), QStringLiteral("90 Degrees")}};
// How a Corner Chamfer is sized (mitcad#3125): two distances, or a distance
// and the bevel's angle (the model's `distances.angle`).
const Choices kChamferTypes = {{QStringLiteral("distances"), QStringLiteral("Two Distances")},
                               {QStringLiteral("angle"), QStringLiteral("Distance and Angle")}};
// Flange's own widths (mitcad#3125): the Hem panel's, and Between two
// picks along the edge (the model's `width` of type `between`).
const Choices kFlangeOwnWidths = {{QStringLiteral("whole"), QStringLiteral("Whole Edge")},
                                  {QStringLiteral("offsets"), QStringLiteral("Offsets from the Ends")},
                                  {QStringLiteral("middle"), QStringLiteral("From the Middle")},
                                  {QStringLiteral("between"), QStringLiteral("Between")}};
// How a flange's length is given (mitcad#3125): a distance, or To a picked
// vertex, edge or plane (the model's `length.to`).
const Choices kLengthExtents = {{QStringLiteral("distance"), QStringLiteral("Distance")},
                                {QStringLiteral("to"), QStringLiteral("To")}};
// The shape of the corners of a flange on several edges (the model's
// `corner_shape`, mitcad#3125).
const Choices kCornerShapes = {{QStringLiteral("miter"), QStringLiteral("Miter")},
                               {QStringLiteral("trim_to_bend"), QStringLiteral("Trim to Bend")},
                               {QStringLiteral("weld_gap"), QStringLiteral("Weld Gap")},
                               {QStringLiteral("diagonal"), QStringLiteral("Diagonal")},
                               {QStringLiteral("trim_walls_to_bend"), QStringLiteral("Trim Walls to Bend")}};
// The labels of mitcad#3125's choices above, for the catalogues
// (docs/translations.md, "Fixed choices").
[[maybe_unused]] constexpr const char* kSheetOptionLabels[] = {
    QT_TRANSLATE_NOOP("Choice", "Fix Edges"),   QT_TRANSLATE_NOOP("Choice", "45 Degrees"),
    QT_TRANSLATE_NOOP("Choice", "Full Radius"), QT_TRANSLATE_NOOP("Choice", "90 Degrees"),
    QT_TRANSLATE_NOOP("Choice", "Between"),     QT_TRANSLATE_NOOP("Choice", "Trim to Bend"),
    QT_TRANSLATE_NOOP("Choice", "Weld Gap"),    QT_TRANSLATE_NOOP("Choice", "Diagonal"),
    QT_TRANSLATE_NOOP("Choice", "Trim Walls to Bend")};
// How a double bend between edges of different lengths along the bend
// extends the shorter face (the model's `extend`, mitcad#3266); None keeps
// such edges refused.
const Choices kDoubleBendExtends = {{QStringLiteral("none"), QStringLiteral("None")},
                                    {QStringLiteral("aligned"), QStringLiteral("Aligned")},
                                    {QStringLiteral("perpendicular"), QStringLiteral("Perpendicular")}};
[[maybe_unused]] constexpr const char* kDoubleBendExtendLabels[] = {
    QT_TRANSLATE_NOOP("Choice", "None"), QT_TRANSLATE_NOOP("Choice", "Aligned"),
    QT_TRANSLATE_NOOP("Choice", "Perpendicular")};
// What a flange's length, angle or width may be taken from (mitcad#3125):
// a vertex or point, an edge, a face or a plane.
constexpr SelectFilter kFlangePickKinds = SelectKind::Vertex | SelectKind::Point | SelectKind::SketchPoint |
                                          SelectKind::Edge | SelectKind::Axis | SelectKind::Face | SelectKind::Plane;

// --- Picks and semantic references

bool isSheetFace(const SelectionItem& item, const QString& role) {
  return item.kind == SelectKind::Face && item.name.contains(QLatin1Char(':') + role + QLatin1Char('('));
}

bool isPanelFace(const SelectionItem& item) {
  return isSheetFace(item, QStringLiteral("sheet_front")) || isSheetFace(item, QStringLiteral("sheet_back"));
}

bool isBendFace(const SelectionItem& item) {
  return isSheetFace(item, QStringLiteral("sheet_bend_front")) ||
         isSheetFace(item, QStringLiteral("sheet_bend_back"));
}

// A front or back face of a lofted flange (mitcad#5356): each region of
// the transition is a face of its own, all of them its one panel's surface.
bool isLoftedSurface(const SelectionItem& item) {
  return isSheetFace(item, QStringLiteral("lofted_front")) || isSheetFace(item, QStringLiteral("lofted_back"));
}

QString uncopiedFace(QString name);

// Whether `body` is a sheet-metal body at the marker.
bool isSheetBody(const QString& body, const CommandContext& context) {
  try {
    for (const QJsonValue& value : context.queryArray(QStringLiteral("sheet_bodies"))) {
      if (str(value.toObject(), "body") == body) {
        return true;
      }
    }
  } catch (const std::exception&) {
  }
  return false;
}

// A front or back face of a contour roll (mitcad#5356): the faces its
// revolve names after the curves of the roll's section, which the model
// answers as the roll's panel.
bool isRolledSurface(const SelectionItem& item, const CommandContext& context) {
  if (item.kind != SelectKind::Face || !item.name.contains(QStringLiteral(":side(c"))) {
    return false;
  }
  try {
    const QJsonObject answer = context.queryObject({{QStringLiteral("query"), QStringLiteral("sheet_reference")},
                                                    {QStringLiteral("body"), item.owner},
                                                    {QStringLiteral("face"), item.name}});
    const QJsonObject domain = answer.value(QStringLiteral("domain")).toObject();
    return domain.value(QStringLiteral("kind")).toString() == QStringLiteral("panel") &&
           !answer.contains(QStringLiteral("boundary"));
  } catch (const std::exception&) {
    return false;
  }
}

// The model's answer for a pick on a face of a contour roll, with the
// point picked (mitcad#5722): the roll's panel and, where the point lies on
// an arc of its section, where its path turns or on its turn about an axis,
// that arc as `bend`. Of a roll whose section is arcs alone (mitcad#6290)
// every front and back face is an arc of the section, `other_bend` the arc
// the roll runs along there, and the walls along the roll (`wall`) pick
// that one. Empty for other picks.
QJsonObject rolledPick(const SelectionItem& item, const CommandContext& context) {
  if (item.kind != SelectKind::Face || !item.name.contains(QStringLiteral(":side(c"))) {
    return {};
  }
  QJsonObject query{{QStringLiteral("query"), QStringLiteral("sheet_reference")},
                    {QStringLiteral("body"), item.owner},
                    {QStringLiteral("face"), item.name}};
  if (item.at) {
    query.insert(QStringLiteral("at"), QJsonArray{(*item.at)[0], (*item.at)[1], (*item.at)[2]});
  }
  try {
    return context.queryObject(query);
  } catch (const std::exception&) {
    return {};
  }
}

// Whether a face is one a swept flange made (mitcad#6670), which answers as
// a contour roll's do.
bool isSweptFlangeFace(const SelectionItem& item, const CommandContext& context) {
  if (item.kind != SelectKind::Face || !item.name.contains(QStringLiteral(":side(c"))) {
    return false;
  }
  try {
    const QString feature = uncopiedFace(item.name).section(QLatin1Char(':'), 0, 0);
    return str(context.queryObject({{QStringLiteral("query"), QStringLiteral("feature")}, {QStringLiteral("uid"), feature}})
                   .value(QStringLiteral("def"))
                   .toObject(),
               "type") == QStringLiteral("sheet_swept_flange");
  } catch (const std::exception&) {
    return false;
  }
}

// The arc of a contour roll a pick on one of its faces takes (rolledPick);
// empty for other picks.
QJsonObject rolledArc(const SelectionItem& item, const CommandContext& context) {
  return rolledPick(item, context).value(QStringLiteral("bend")).toObject();
}

// A face of a bend, or a contour roll's face picked on one of its arcs
// (mitcad#5722): what Unfold opens and Refold closes.
bool isBendOrRolledArc(const SelectionItem& item, const CommandContext& context) {
  return isBendFace(item) || !rolledArc(item, context).isEmpty();
}

// A face that stands for a panel's surface: a flat face of a sheet, or a
// front or back face of a lofted flange or a contour roll (mitcad#5356).
bool isPanelSurface(const SelectionItem& item, const CommandContext& context) {
  return isPanelFace(item) || isLoftedSurface(item) || isRolledSurface(item, context);
}

// An edge through the thickness at a corner of a lofted flange's or a
// contour roll's blank (mitcad#5792): the model places it by where it runs
// (reference/sheet-metal.md, `sheet_reference`), and Corner Round and Corner
// Chamfer trim it on the body.
bool isDevelopedCorner(const SelectionItem& item, const CommandContext& context) {
  if (item.kind != SelectKind::Edge) {
    return false;
  }
  const bool lofted = item.name.contains(QStringLiteral(":lofted_"));
  const bool revolved = item.name.contains(QStringLiteral(":side(c")) ||
                        item.name.contains(QStringLiteral(":start(")) || item.name.contains(QStringLiteral(":end("));
  if (!lofted && !revolved) {
    return false;
  }
  try {
    const QJsonObject answer = context.queryObject({{QStringLiteral("query"), QStringLiteral("sheet_reference")},
                                                    {QStringLiteral("body"), item.owner},
                                                    {QStringLiteral("edge"), item.name}});
    return answer.value(QStringLiteral("corner")).isObject();
  } catch (const std::exception&) {
    return false;
  }
}

// The edge between two walls of a panel: a corner.
// An edge through the thickness between two walls of a flat face, or
// between a wall of a flat face and the side of a bend (a corner where the
// bend starts, mitcad#1765).
bool isCorner(const SelectionItem& item) {
  if (item.kind != SelectKind::Edge) {
    return false;
  }
  const qsizetype walls = item.name.count(QStringLiteral(":sheet_side"));
  return walls == 2 || (walls == 1 && item.name.count(QStringLiteral(":sheet_bend_side")) == 1);
}

// The model's answer for a pick (reference/sheet-metal.md, `sheet_reference`), or an
// error in `built`. `stored`: the boundary an edit loaded for the wall
// (loadedBoundary), which chooses its piece when no point was picked.
QJsonObject sheetPick(const SelectionItem& item, const CommandContext& context, Built& built,
                      const QString& input, const QJsonObject& stored = QJsonObject()) {
  QJsonObject query{{QStringLiteral("query"), QStringLiteral("sheet_reference")},
                    {QStringLiteral("body"), item.owner}};
  query.insert(item.kind == SelectKind::Edge ? QStringLiteral("edge") : QStringLiteral("face"), item.name);
  if (item.at) {
    query.insert(QStringLiteral("at"), QJsonArray{(*item.at)[0], (*item.at)[1], (*item.at)[2]});
  } else if (!stored.isEmpty()) {
    query.insert(QStringLiteral("boundary"), stored);
  }
  try {
    return context.queryObject(query);
  } catch (const std::exception& error) {
    built = Built::failure(mitcad::modelMessage(mitcad::userText(QString::fromUtf8(error.what()))), input);
    return {};
  }
}

// Why the `index`-th of `count` picks of a flange's edges takes no flange
// (mitcad#4051): empty when the model's answer (sheetPick) is a straight
// boundary of a flat face, else what the pick is, in words. A straight edge
// is never told to be straight.
QString flangeEdgeRefusal(const QJsonObject& pick, qsizetype index, qsizetype count) {
  QString reason;
  if (pick.value(QStringLiteral("boundary")).isObject()) {
    if (pick.value(QStringLiteral("straight")).toBool()) {
      return {};
    }
    reason = QObject::tr("The edge is curved; a flange goes on straight edges.");
  } else if (pick.contains(QStringLiteral("corner"))) {
    reason = QObject::tr("The edge runs through the sheet's thickness at a corner; pick an edge along the side of "
                         "a flat face, or the side face.");
  } else if (pick.value(QStringLiteral("domain")).toObject().value(QStringLiteral("kind")).toString() ==
             QStringLiteral("bend")) {
    reason = QObject::tr("The edge lies on a bend; pick an edge along the side of a flat face of the sheet.");
  } else {
    reason = QObject::tr("The edge is not along the outer side of a flat face of the sheet; pick such an edge, or "
                         "the side face.");
  }
  return count > 1 ? QObject::tr("Edge %1: %2").arg(index + 1).arg(reason) : reason;
}

// Adds the pick's boundary to a flange's: the first is `boundary`, the next
// go to `further`. A pick that the body has as one edge along several
// pieces of a side (mitcad#7820) adds them all where `all` says so, else
// the piece at the point picked.
void addPicked(const QJsonObject& pick, bool all, QJsonValue& boundary, QJsonArray& further) {
  QJsonArray along;
  if (all) {
    along = wallBoundaries(pick);
  } else {
    along.append(pick.value(QStringLiteral("boundary")));
  }
  for (const QJsonValue piece : along) {
    if (!boundary.isObject()) {
      boundary = piece;
    } else {
      further.append(piece);
    }
  }
}

// The panel of the model's answer for a pick (sheetPick), or an error in
// `built`.
QJsonObject panelOfPick(const QJsonObject& pick, Built& built, const QString& input) {
  const QJsonObject domain = pick.value(QStringLiteral("domain")).toObject();
  if (built.error.isEmpty() && domain.value(QStringLiteral("kind")).toString() != QStringLiteral("panel")) {
    built = Built::failure(QObject::tr("Select a flat face of the sheet."), input);
  }
  return domain.value(QStringLiteral("id")).toObject();
}

// The panel of a picked panel face, or an error.
QJsonObject pickedPanel(const SelectionItem& item, const CommandContext& context, Built& built,
                        const QString& input) {
  return panelOfPick(sheetPick(item, context, built, input), built, input);
}

// The bend of the model's answer for a pick (sheetPick), or an error in
// `built`.
QJsonObject bendOfPick(const QJsonObject& pick, Built& built, const QString& input) {
  const QJsonObject domain = pick.value(QStringLiteral("domain")).toObject();
  // A lofted flange's fold or a contour roll's arc, as its Flat Pattern
  // numbers its bends (mitcad#5792).
  const QJsonObject fold = pick.value(QStringLiteral("fold")).toObject();
  if (built.error.isEmpty() && !fold.isEmpty()) {
    return fold;
  }
  if (built.error.isEmpty() && domain.value(QStringLiteral("kind")).toString() != QStringLiteral("bend")) {
    built = Built::failure(QObject::tr("Select faces of bends."), input);
  }
  return domain.value(QStringLiteral("id")).toObject();
}

QJsonObject pickedBend(const SelectionItem& item, const CommandContext& context, Built& built,
                       const QString& input) {
  return bendOfPick(sheetPick(item, context, built, input), built, input);
}

// A bend Unfold opens or Refold rolls back: a contour roll's arc as the
// model names it beside the roll's panel (`bend`, mitcad#5722: its Flat
// Pattern's bends and a roll's turn about its axis), else as pickedBend.
QJsonObject pickedOpenedBend(const SelectionItem& item, const CommandContext& context, Built& built,
                             const QString& input) {
  const QJsonObject pick = sheetPick(item, context, built, input);
  if (built.error.isEmpty() && pick.value(QStringLiteral("bend")).isObject()) {
    return pick.value(QStringLiteral("bend")).toObject();
  }
  return bendOfPick(pick, built, input);
}

QString slotText(const QJsonObject& id) {
  return QString::number(id.value(QStringLiteral("slot")).toInt());
}

// The name a wall's curve has in face names: F2:sheet_curve(c2[c1,c3]).
QString curveKey(const QJsonObject& curve) {
  if (str(curve, "type") == QStringLiteral("generated")) {
    return QStringLiteral("%1:sheet_curve(%2)").arg(str(curve, "feature")).arg(curve.value(QStringLiteral("slot")).toInt());
  }
  return QStringLiteral("%1:sheet_curve(%2)").arg(str(curve, "sketch"), str(curve, "segment"));
}

QString wallName(const QJsonObject& panel, const QJsonObject& curve) {
  return QStringLiteral("%1:sheet_side%2(%3)").arg(str(panel, "feature"), slotText(panel), curveKey(curve));
}

SelectionItem face(const QString& body, const QString& name) {
  return SelectionItem{SelectKind::Face, body, name, QStringLiteral("plane")};
}

// --- A stored panel loaded as a face its body has (mitcad#5874, mitcad#5908)
//
// A sheet feature keeps the panel it was given, not the face picked, and
// its edit loads the panel back as a face. A flat panel is its front,
// `<F>:sheet_front(<slot>)`; a contour roll's and a lofted flange's bodies
// are made by their features and name their faces otherwise: a roll's
// front by the curves of its section (`<F>:side(c1)` the first, which the
// model's `sheet_reference` answers as the panel,
// core/model/src/sheet/pick.rs `rolled_face`), a lofted flange's by the
// regions of its transition (`<F>:lofted_front(<i>)`). A new body that a
// mirror or pattern copied names each face in the copy's wrapper
// (`F6:inst1(F3:sheet_front(0))`, docs: Mirrors and patterns of sheet
// metal bodies). Any face of the panel gives the same panel, so OK
// unchanged builds the same definition.

// A face name without the wrappers of copies and the numbers of pieces,
// as the model's picks read it (core/model/src/sheet/pick.rs,
// `without_instances`; core/model-base/src/transform.rs, `is_copy_role`):
// `F6:inst1(F3:sheet_front(0)#2)` is `F3:sheet_front(0)`.
QString uncopiedFace(QString name) {
  static const QRegularExpression piece(QStringLiteral("#[0-9]+"));
  static const QRegularExpression copy(
      QStringLiteral("^F[0-9]+:(?:inst[0-9]+|copyn?[0-9]+(?:\\.n?[0-9]+){1,2})\\((.*)\\)$"));
  name.remove(piece);
  for (QRegularExpressionMatch match = copy.match(name); match.hasMatch(); match = copy.match(name)) {
    name = match.captured(1);
  }
  return name;
}

// The names a panel's surface has on a body, the one its feature's body
// names first: a contour roll's `<F>:side(c1)` or a lofted flange's
// `<F>:lofted_front(` (any region), then the flat front (a roll or a lofted
// flange laid flat by an Unfold has one). Each with whether it is a prefix.
struct PanelName {
  QString name;
  bool prefix = false;
};

struct PanelNames {
  std::vector<PanelName> names;
  QString geometry; // of the first name's face
};

PanelNames panelNames(const QJsonObject& panel, const CommandContext& context) {
  const QString feature = str(panel, "feature");
  const QString front = QStringLiteral("%1:sheet_front(%2)").arg(feature, slotText(panel));
  PanelNames result;
  result.geometry = QStringLiteral("plane");
  if (panel.value(QStringLiteral("slot")).toInt() == 0) {
    try {
      // Asked of the feature's definition: a sheet laid flat later keeps it.
      const QString type =
          str(context.queryObject({{QStringLiteral("query"), QStringLiteral("feature")}, {QStringLiteral("uid"), feature}})
                  .value(QStringLiteral("def"))
                  .toObject(),
              "type");
      // A swept flange's (mitcad#6670) are named by its section as a roll's.
      if (type == QStringLiteral("sheet_contour_roll") || type == QStringLiteral("sheet_swept_flange")) {
        result.names.push_back({QStringLiteral("%1:side(c1)").arg(feature), false});
        result.geometry = QStringLiteral("other");
      } else if (type == QStringLiteral("sheet_lofted_flange")) {
        result.names.push_back({QStringLiteral("%1:lofted_front(").arg(feature), true});
        result.geometry = QStringLiteral("other");
      }
    } catch (const std::exception&) {
    }
  }
  result.names.push_back({front, false});
  return result;
}

// The name of a face of `shape` that stands for `wanted` (itself, a piece
// of it or a copy's of it), the copy's wrapper kept; empty when it has
// none. A name the body has as it is is taken whole.
QString faceOnBody(const geometry::Shape& shape, const QString& wanted, bool prefix) {
  if (!prefix && !shape.matching_faces(wanted.toStdString()).empty()) {
    return wanted;
  }
  static const QRegularExpression piece(QStringLiteral("#[0-9]+"));
  for (int i = 0; i < shape.face_count(); ++i) {
    for (const std::string& stored : shape.face_names(i)) {
      const QString name = QString::fromStdString(stored);
      const QString inner = uncopiedFace(name);
      if (prefix ? inner.startsWith(wanted) : inner == wanted) {
        // All its pieces, where the name without their numbers finds them.
        const QString whole = QString(name).remove(piece);
        return shape.matching_faces(whole.toStdString()).empty() ? name : whole;
      }
    }
  }
  return QString();
}

QString nearestFace(const geometry::Shape& shape, const QString& prefix, const std::array<double, 3>& at);

// The face `name` of `body` (without copies' wrappers and piece numbers)
// that the model's `sheet_reference` answered with a point `at` of it, as
// a pick at that point: the piece of the face the point lies on. An
// invalid item where the answer has no point or the body no such face.
SelectionItem answeredPick(const QString& body, const geometry::Shape& shape, const QJsonObject& answer) {
  const QString name = str(answer, "face");
  const QJsonArray point = answer.value(QStringLiteral("at")).toArray();
  if (name.isEmpty() || point.size() != 3) {
    return SelectionItem{};
  }
  const std::array<double, 3> at{point.at(0).toDouble(), point.at(1).toDouble(), point.at(2).toDouble()};
  const QString there = nearestFace(shape, name, at);
  if (there.isEmpty()) {
    return SelectionItem{};
  }
  SelectionItem item{SelectKind::Face, body, there, QStringLiteral("other")};
  item.at = at;
  return item;
}

// The key of a stored panel, as an edit loads it, for the point of a
// contour roll's blank its Unfold holds fixed (mitcad#6200): the
// definition's own `stationary_at`.
const QString kStationaryAt = QStringLiteral("stationary_at");

// The face an edit loads for a stored panel of `body`. `asFound` false
// (`load`, on the body as it is after the feature): the name the panel's
// feature gives it, in a copy's wrapper where the body has one. True
// (once the timeline is rolled back, on the body as the feature finds
// it): the first of the panel's names the body has, so a roll laid flat
// by an Unfold loads its flat front; none found: as `load` names it. A
// contour roll's panel with the point of its blank an Unfold holds fixed
// (kStationaryAt) is the face of the roll there, with that point.
SelectionItem panelSurface(const QString& body, const QJsonObject& panel, const CommandContext& context,
                           bool asFound = false) {
  const PanelNames names = panelNames(panel, context);
  const PanelName& first = names.names.front();
  const QString plain = first.prefix ? first.name + QStringLiteral("0)") : first.name;
  const auto shape = context.bodyShape(body);
  if (!shape) {
    return SelectionItem{SelectKind::Face, body, plain, names.geometry};
  }
  const QJsonArray blankAt = panel.value(kStationaryAt).toArray();
  if (blankAt.size() == 2) {
    try {
      const SelectionItem held =
          answeredPick(body, *shape,
                       context.queryObject({{QStringLiteral("query"), QStringLiteral("sheet_reference")},
                                            {QStringLiteral("body"), body},
                                            {QStringLiteral("blank_at"), blankAt}}));
      if (held.isValid()) {
        return held;
      }
    } catch (const std::exception&) {
      // Not a roll as it lies now: by its panel's name.
    }
  }
  const std::size_t tried = asFound ? names.names.size() : 1;
  for (std::size_t i = 0; i < tried; ++i) {
    const PanelName& wanted = names.names[i];
    const QString found = faceOnBody(*shape, wanted.name, wanted.prefix);
    if (!found.isEmpty()) {
      // The flat front is the last name.
      const bool flat = i + 1 == names.names.size();
      return SelectionItem{SelectKind::Face, body, found, flat ? QStringLiteral("plane") : names.geometry};
    }
  }
  return SelectionItem{SelectKind::Face, body, plain, names.geometry};
}

// --- A stored bend loaded as a face its body has (mitcad#5915)
//
// A sheet feature keeps a bend as `{feature, slot}`. An ordinary sheet's
// bend is the face `<F>:sheet_bend_front(<slot>)`, in a copy's wrapper on a
// new body that a mirror or pattern copied (faceOnBody finds it). A
// contour roll's arc and a lofted flange's fold (a Sheet Cut's Across
// Bends, mitcad#5792) are kept as their Flat Pattern numbers its bends,
// and no face has that name: the model's `sheet_reference` for the name
// says where the bend lies on the body (reference/sheet-metal.md), a
// roll's arc as the front face of the piece of the roll's section it turns
// (`face`, `<F>:side(c<k>)`), a lofted flange's fold as a point of its
// front on the fold (`at`): the front face there is loaded with that
// point, which the model answers with the same fold, so OK unchanged
// builds the same definition. An arc of a roll's path and a roll's turn
// about its axis (mitcad#6200), which Unfold and Refold keep and which are
// no arcs of its section, are answered as `bend` with both a face and a
// point of it on the arc; of a section of arcs alone (mitcad#6290) that
// face is the wall along the roll.

// The face of `shape` whose name, without copies' wrappers, starts with
// `prefix` nearest to `at` (a lofted flange's front face on its fold), as
// faceOnBody names it; empty when it has none.
QString nearestFace(const geometry::Shape& shape, const QString& prefix, const std::array<double, 3>& at) {
  QString best;
  double nearest = std::numeric_limits<double>::infinity();
  try {
    const TopoDS_Vertex point = BRepBuilderAPI_MakeVertex(gp_Pnt(at[0], at[1], at[2])).Vertex();
    for (int i = 0; i < shape.face_count(); ++i) {
      QString name;
      for (const std::string& stored : shape.face_names(i)) {
        const QString candidate = QString::fromStdString(stored);
        if (uncopiedFace(candidate).startsWith(prefix)) {
          name = candidate;
          break;
        }
      }
      if (name.isEmpty()) {
        continue;
      }
      BRepExtrema_DistShapeShape distance(point, shape.face(i));
      if (distance.IsDone() && distance.NbSolution() > 0 && distance.Value() < nearest) {
        nearest = distance.Value();
        best = name;
      }
    }
  } catch (const Standard_Failure&) {
    return QString();
  }
  return best.isEmpty() ? best : faceOnBody(shape, best, false);
}

// The face an edit loads for a stored bend of `body`, on the body as it is
// when asked (`load`: after the feature; `rolledBack`: as the feature
// finds it): the bend's face where the body has it, else where the model
// says a roll's arc or a lofted flange's fold lies; none found: the bend's
// face name as before.
SelectionItem bendSurface(const QString& body, const QJsonObject& bend, const CommandContext& context) {
  const QString name = QStringLiteral("%1:sheet_bend_front(%2)").arg(str(bend, "feature"), slotText(bend));
  const SelectionItem plain{SelectKind::Face, body, name, QStringLiteral("cylinder")};
  const auto shape = context.bodyShape(body);
  if (!shape) {
    return plain;
  }
  const QString found = faceOnBody(*shape, name, false);
  if (!found.isEmpty()) {
    return SelectionItem{SelectKind::Face, body, found, QStringLiteral("cylinder")};
  }
  QJsonObject answer;
  try {
    answer = context.queryObject({{QStringLiteral("query"), QStringLiteral("sheet_reference")},
                                  {QStringLiteral("body"), body},
                                  {QStringLiteral("face"), name}});
  } catch (const std::exception&) {
    return plain;
  }
  if (!answer.value(QStringLiteral("fold")).isObject() && !answer.value(QStringLiteral("bend")).isObject()) {
    return plain;
  }
  const SelectionItem onArc = answeredPick(body, *shape, answer);
  if (onArc.isValid()) {
    return onArc;
  }
  const QString onFace = str(answer, "face");
  if (!onFace.isEmpty()) {
    const QString there = faceOnBody(*shape, onFace, false);
    if (!there.isEmpty()) {
      return SelectionItem{SelectKind::Face, body, there, QStringLiteral("other")};
    }
  }
  const QJsonArray point = answer.value(QStringLiteral("at")).toArray();
  if (point.size() == 3) {
    const std::array<double, 3> at{point.at(0).toDouble(), point.at(1).toDouble(), point.at(2).toDouble()};
    const QString there = nearestFace(*shape, QStringLiteral("%1:lofted_front(").arg(str(bend, "feature")), at);
    if (!there.isEmpty()) {
      SelectionItem item{SelectKind::Face, body, there, QStringLiteral("other")};
      item.at = at;
      return item;
    }
  }
  return plain;
}

// Panels (loadPanels) and bends (loadBends) an edit loaded, by input, for
// `rolledBack` (panelsRolledBack).
const QString kLoadedPanels = QStringLiteral("loaded_panels");

void keepLoaded(CommandState& state, const QString& input, const QString& body, const QString& kind,
                const QJsonArray& stored, const Selection& faces) {
  QJsonArray names;
  for (const SelectionItem& item : faces) {
    names.append(item.name);
  }
  QJsonObject loaded = state.object(kLoadedPanels);
  loaded.insert(input, QJsonObject{{QStringLiteral("body"), body}, {kind, stored}, {QStringLiteral("names"), names}});
  state.setObject(kLoadedPanels, loaded);
}

// Loads the panels `panels` of `body` into the input `input` as faces
// (panelSurface) and keeps them, to be found again on the body as the
// feature finds it once the edit has rolled the timeline back
// (panelsRolledBack).
void loadPanels(CommandState& state, const QString& input, const QString& body, const QJsonArray& panels,
                const CommandContext& context) {
  Selection faces;
  for (const QJsonValue& panel : panels) {
    faces.append(panelSurface(body, panel.toObject(), context));
  }
  state.setItems(input, faces);
  keepLoaded(state, input, body, QStringLiteral("panels"), panels, faces);
}

// Loads the bends `bends` of `body` into the input `input` as faces
// (bendSurface) and keeps them as loadPanels keeps panels (mitcad#5915).
void loadBends(CommandState& state, const QString& input, const QString& body, const QJsonArray& bends,
               const CommandContext& context) {
  Selection faces;
  for (const QJsonValue& bend : bends) {
    faces.append(bendSurface(body, bend.toObject(), context));
  }
  state.setItems(input, faces);
  keepLoaded(state, input, body, QStringLiteral("bends"), bends, faces);
}

void loadPanel(CommandState& state, const QString& input, const QString& body, const QJsonObject& panel,
               const CommandContext& context) {
  loadPanels(state, input, body, QJsonArray{panel}, context);
}

// A command's `rolledBack` for the panels loadPanels and the bends
// loadBends loaded: each input that still holds them takes the faces the
// body has as the feature finds it (a roll an Unfold laid flat after the
// feature is rolled again there), logged when one changes.
std::function<void(CommandState&, const CommandContext&)> panelsRolledBack(const QString& command) {
  return [command](CommandState& state, const CommandContext& context) {
    const QJsonObject loaded = state.object(kLoadedPanels);
    for (auto it = loaded.constBegin(); it != loaded.constEnd(); ++it) {
      const QJsonObject entry = it.value().toObject();
      const QString body = str(entry, "body");
      const Selection now = std::as_const(state).items(it.key());
      QJsonArray held;
      bool same = true;
      for (const SelectionItem& item : now) {
        same = same && item.kind == SelectKind::Face && item.owner == body;
        held.append(item.name);
      }
      if (!same || held != entry.value(QStringLiteral("names")).toArray()) {
        continue;
      }
      Selection faces;
      QStringList logged;
      const bool bends = entry.contains(QStringLiteral("bends"));
      for (const QJsonValue& stored : entry.value(bends ? QStringLiteral("bends") : QStringLiteral("panels")).toArray()) {
        faces.append(bends ? bendSurface(body, stored.toObject(), context)
                           : panelSurface(body, stored.toObject(), context, true));
        logged << faces.last().logDescription();
      }
      // A lofted flange's fold, a roll's arc and its fixed face are loaded
      // with their points, which are no part of an item's identity.
      bool samePoints = faces.size() == now.size();
      for (qsizetype i = 0; samePoints && i < faces.size(); ++i) {
        samePoints = faces.at(i).at == now.at(i).at;
      }
      if (faces != now || !samePoints) {
        state.setItems(it.key(), faces);
        qDebug().noquote() << QStringLiteral("%1 %2 where the feature finds it: %3")
                                  .arg(command, it.key(), logged.join(QStringLiteral("; ")));
      }
    }
  };
}

SelectionItem wallFace(const QString& body, const QJsonObject& boundary) {
  return face(body, wallName(boundary.value(QStringLiteral("panel")).toObject(),
                             boundary.value(QStringLiteral("curve")).toObject()));
}

// The boundaries an edit loaded for the walls of an input (mitcad#3726). A
// wall's face names its curve only, so the piece a stored boundary names
// (one of the stretches beside a partial flange, with its point on the
// panel) would be lost when the edit asks for the wall again with no point
// picked: the build gives the model the stored boundary with the wall.
QString loadedBoundariesId(const QString& input) {
  return QStringLiteral("loaded_boundaries_") + input;
}

void keepLoadedBoundaries(CommandState& state, const QString& input, const QJsonArray& boundaries) {
  state.setObject(loadedBoundariesId(input), {{QStringLiteral("boundaries"), boundaries}});
}

// The wall along `boundary` as the body where the model is now names it
// (mitcad#7820): a wall an Extrude cut has that feature's own name there
// until a sheet feature builds the sheet again, which the model answers as
// `face`; else the sheet's name.
SelectionItem wallOnBody(const QString& body, const QJsonObject& boundary, const CommandContext& context) {
  const SelectionItem wall = wallFace(body, boundary);
  try {
    const QString name = str(context.queryObject({{QStringLiteral("query"), QStringLiteral("sheet_reference")},
                                                  {QStringLiteral("body"), body},
                                                  {QStringLiteral("face"), wall.name},
                                                  {QStringLiteral("boundary"), boundary}}),
                             "face");
    return name.isEmpty() ? wall : face(body, name);
  } catch (const std::exception&) {
    return wall; // gone there: the build says so
  }
}

// Takes the walls an edit loaded into `input` by the names the body has for
// them where the model is now (wallOnBody), and says whether one changed.
// Nothing once the picks are others.
bool findLoadedWalls(CommandState& state, const QString& input, const CommandContext& context,
                     const QString& command) {
  QJsonObject kept = state.object(loadedBoundariesId(input));
  const QJsonArray loaded = kept.value(QStringLiteral("boundaries")).toArray();
  const Selection now = std::as_const(state).items(input);
  if (loaded.isEmpty() || now.size() != loaded.size()) {
    return false;
  }
  Selection found;
  QJsonArray faces;
  QStringList logged;
  for (qsizetype i = 0; i < loaded.size(); ++i) {
    const QJsonObject boundary = loaded.at(i).toObject();
    if (now.at(i) != wallFace(now.at(i).owner, boundary)) {
      return false;
    }
    found.append(wallOnBody(now.at(i).owner, boundary, context));
    faces.append(found.last().name);
    logged << found.last().logDescription();
  }
  if (found == now) {
    return false;
  }
  state.setItems(input, found);
  kept.insert(QStringLiteral("faces"), faces);
  state.setObject(loadedBoundariesId(input), kept);
  qDebug().noquote() << QStringLiteral("%1 %2 where the feature finds it: %3")
                            .arg(command, input, logged.join(QStringLiteral("; ")));
  return true;
}

// A command's `rolledBack` for the walls it loaded into `inputs`.
std::function<void(CommandState&, const CommandContext&)> wallsRolledBack(const QString& command,
                                                                          const QStringList& inputs) {
  return [command, inputs](CommandState& state, const CommandContext& context) {
    for (const QString& input : inputs) {
      findLoadedWalls(state, input, context, command);
    }
  };
}

// A feature's `boundary` and its further `boundaries`, in order.
QJsonArray featureBoundaries(const QJsonObject& feature) {
  QJsonArray all{feature.value(QStringLiteral("boundary"))};
  for (const QJsonValue further : feature.value(QStringLiteral("boundaries")).toArray()) {
    all.append(further);
  }
  return all;
}

// The stored boundary an edit loaded for the `index`-th pick of an input,
// while it is the wall the edit loaded and no point was picked on it;
// empty otherwise (a fresh pick decides).
QJsonObject loadedBoundary(const CommandState& state, const QString& input, const SelectionItem& item,
                           qsizetype index) {
  if (item.at || item.kind != SelectKind::Face) {
    return {};
  }
  const QJsonObject kept = state.object(loadedBoundariesId(input));
  const QJsonArray loaded = kept.value(QStringLiteral("boundaries")).toArray();
  // By the names findLoadedWalls found them by, else the sheet's.
  const QJsonArray faces = kept.value(QStringLiteral("faces")).toArray();
  const auto isItem = [&item, &loaded, &faces](qsizetype i) {
    return i < faces.size() ? face(item.owner, faces.at(i).toString()) == item
                            : wallFace(item.owner, loaded.at(i).toObject()) == item;
  };
  if (index >= 0 && index < loaded.size() && isItem(index)) {
    return loaded.at(index).toObject();
  }
  for (qsizetype i = 0; i < loaded.size(); ++i) {
    if (isItem(i)) {
      return loaded.at(i).toObject();
    }
  }
  return {};
}

// The edge between the walls of a corner's two curves.
SelectionItem cornerEdge(const QString& body, const QJsonObject& corner) {
  const QJsonObject panel = corner.value(QStringLiteral("panel")).toObject();
  QString a = wallName(panel, corner.value(QStringLiteral("incoming")).toObject());
  QString b = wallName(panel, corner.value(QStringLiteral("outgoing")).toObject());
  if (b < a) {
    std::swap(a, b);
  }
  return SelectionItem{SelectKind::Edge, body, QStringLiteral("E{%1|%2}").arg(a, b), QStringLiteral("line")};
}

// The edges the stored corners of a Corner Round or Corner Chamfer lie on
// in the body where the model is now (the model's `sheet_corner_edges`,
// mitcad#1766): a corner beside a bend is the edge between its wall and
// the bend's side, which no name made from the corner's two curves gives.
// A corner the body has no edge for (one its own round took away, before
// the edit rolls the timeline back) keeps the edge between the walls of
// its two curves.
Selection cornerEdges(const QString& body, const QJsonArray& corners, const CommandContext& context) {
  QJsonArray found;
  try {
    found = context
                .queryObject({{QStringLiteral("query"), QStringLiteral("sheet_corner_edges")},
                              {QStringLiteral("body"), body},
                              {QStringLiteral("corners"), corners}})
                .value(QStringLiteral("edges"))
                .toArray();
  } catch (const std::exception& error) {
    qDebug().noquote() << QStringLiteral("Corner edges not found: %1")
                              .arg(logname::text(QString::fromUtf8(error.what())));
  }
  Selection edges;
  for (qsizetype i = 0; i < corners.size(); ++i) {
    const QString name = i < found.size() ? found.at(i).toString() : QString();
    edges.append(name.isEmpty() ? cornerEdge(body, corners.at(i).toObject())
                                : SelectionItem{SelectKind::Edge, body, name, QStringLiteral("line")});
  }
  return edges;
}

// --- Values

// The signed angle: Flip turns the bend the other way.
QJsonValue angleOf(const CommandState& state) {
  const QString angle = state.expression(QStringLiteral("angle"));
  return state.checked(QStringLiteral("flip")) ? QJsonValue(QStringLiteral("-(%1)").arg(angle)) : QJsonValue(angle);
}

// Whether a flange's panel makes a hem form (Hem not None).
bool isHem(const CommandState& state) {
  const QString form = state.choice(QStringLiteral("hem"));
  return !form.isEmpty() && form != QStringLiteral("none");
}

// Whether a flange's panel makes a rolled hem (mitcad#2112): one bend of the
// Angle and no wall, so the Angle shows and the Length does not.
bool isRolledHem(const CommandState& state) { return state.choice(QStringLiteral("hem")) == QStringLiteral("rolled"); }

// Whether a flange's panel makes a corner joint (Corner not None).
bool isCornerJoint(const CommandState& state) {
  const QString corner = state.choice(QStringLiteral("corner"));
  return !corner.isEmpty() && corner != QStringLiteral("none");
}

// Whether a flange's wall is drawn by a profile sketch (mitcad#1648): the
// hidden input `profile` names the sketch.
bool hasProfile(const CommandState& state) { return !state.text(QStringLiteral("profile")).isEmpty(); }

// Whether the Flange panel has several edges (mitcad#1872): one flange
// with a wall on each and mitered corners, without hem, corner joint,
// width or profile.
bool severalEdges(const CommandState& state) { return state.items(QStringLiteral("edge")).size() > 1; }

// The Flange panel's Corners (mitcad#1877): one row per corner whose Miter
// is its own (the model's `corner_miters`), the corner picked in the view
// (an edge or a vertex where two of the flange's edges meet) or, as an
// edit loads it, given by its two edges (the hidden `edges`, "0,1").
const QString kCornerMiters = QStringLiteral("corner_miters");

// The two edges a Corners row names: by its pick, the corner of the
// flange's edges `edges` (their boundaries) nearest the pick (the model's
// `sheet_flange_corners`), else a corner whose two walls the picked edge
// lies between; else the edges it was loaded with. False when the row
// names none; `built` fails when its pick is no corner of the flange.
bool cornerEdges(const CommandState& row, const QString& rowKey, const QString& body, const QJsonArray& edges,
                 const CommandContext& context, QJsonArray& corners, Built& built, int& first, int& second) {
  const Selection& picked = row.items(QStringLiteral("corner"));
  if (picked.isEmpty()) {
    const QStringList pair = row.text(QStringLiteral("edges")).split(QLatin1Char(','));
    bool ok = pair.size() == 2;
    if (ok) {
      bool read = false;
      first = pair.at(0).toInt(&read);
      ok = read;
      second = pair.at(1).toInt(&read);
      ok = ok && read;
    }
    return ok;
  }
  if (corners.isEmpty()) {
    try {
      corners = context
                    .queryObject({{QStringLiteral("query"), QStringLiteral("sheet_flange_corners")},
                                  {QStringLiteral("body"), body},
                                  {QStringLiteral("edges"), edges}})
                    .value(QStringLiteral("corners"))
                    .toArray();
    } catch (const std::exception& error) {
      built = Built::failure(mitcad::modelMessage(mitcad::userText(QString::fromUtf8(error.what()))), rowKey);
      return false;
    }
  }
  const SelectionItem& item = picked.first();
  double nearest = std::numeric_limits<double>::infinity();
  for (const QJsonValue& value : corners) {
    const QJsonObject corner = value.toObject();
    const QJsonArray pair = corner.value(QStringLiteral("edges")).toArray();
    if (pair.size() != 2) {
      continue;
    }
    const int a = pair.at(0).toInt();
    const int b = pair.at(1).toInt();
    double distance = 0.0;
    if (item.at) {
      const QJsonArray at = corner.value(QStringLiteral("at")).toArray();
      for (int i = 0; i < 3; ++i) {
        const double d = at.at(i).toDouble() - (*item.at)[static_cast<std::size_t>(i)];
        distance += d * d;
      }
    } else {
      // No point: the edge between the two walls of the corner.
      const auto wall = [&edges](int k) {
        const QJsonObject edge = edges.at(k).toObject();
        return wallName(edge.value(QStringLiteral("panel")).toObject(), edge.value(QStringLiteral("curve")).toObject());
      };
      if (!item.name.contains(wall(a)) || !item.name.contains(wall(b))) {
        continue;
      }
    }
    if (distance < nearest) {
      nearest = distance;
      first = a;
      second = b;
    }
  }
  if (!std::isfinite(nearest)) {
    built = Built::failure(QObject::tr("Pick a corner where two of the flange's edges meet."), rowKey);
    return false;
  }
  return true;
}

// The Corners rows as the model's `corner_miters` (mitcad#1877); a row
// that names no corner is left out.
QJsonArray cornerMiters(const CommandState& state, const QString& body, const QJsonArray& edges,
                        const CommandContext& context, Built& built) {
  QJsonArray out;
  QJsonArray corners;
  for (int i = 0; i < state.rows(kCornerMiters); ++i) {
    const CommandState row = state.row(kCornerMiters, i);
    int first = -1;
    int second = -1;
    const QString key = CommandState::rowKey(kCornerMiters, i, QStringLiteral("corner"));
    if (!cornerEdges(row, key, body, edges, context, corners, built, first, second)) {
      if (!built.error.isEmpty()) {
        return {};
      }
      continue;
    }
    QJsonArray pair;
    pair.append(first);
    pair.append(second);
    QJsonObject corner;
    corner.insert(QStringLiteral("edges"), pair);
    corner.insert(QStringLiteral("miter"), row.choice(QStringLiteral("miter")));
    out.append(corner);
  }
  return out;
}

// The Corners list of a flange on several edges (mitcad#1877; Contour
// Flange's too, mitcad#3380): one row per corner whose Miter is its own,
// the corner picked in the view (an edge or a vertex where two of the
// flange's edges meet) or, as an edit loads it, named by its two edges
// until a corner is picked.
InputDef cornerMitersInput(std::function<bool(const CommandState&)> visible) {
  InputDef cornerPick =
      selectionInput(QStringLiteral("corner"), QObject::tr("Corner"), SelectKind::Edge | SelectKind::Vertex, 0, 1)
          .withTooltip(QObject::tr("An edge or a vertex of the sheet where two of the flange's edges meet"));
  cornerPick.emptyShows = [](const CommandState& row) -> std::pair<QString, QColor> {
    const QStringList pair = row.text(QStringLiteral("edges")).split(QLatin1Char(','));
    if (pair.size() != 2) {
      return {};
    }
    return {QObject::tr("Edges %1 and %2").arg(pair.at(0).toInt() + 1).arg(pair.at(1).toInt() + 1), QColor()};
  };
  return listInput(kCornerMiters, QObject::tr("Corners"),
                   {cornerPick,
                    textInput(QStringLiteral("edges"), QObject::tr("Edges")).withVisible([](const CommandState&) {
                      return false;
                    }),
                    choiceInput(QStringLiteral("miter"), QObject::tr("Miter"), kFlangeMiters, QStringLiteral("bisect"))
                        .withTooltip(QObject::tr("How the two walls meet at this corner, in place of the flange's Miter"))},
                   QObject::tr("Add Corner"), QObject::tr("Corner %1"), 0)
      .withTooltip(QObject::tr("Corners whose walls meet otherwise than the flange's Miter says"))
      .withVisible(std::move(visible));
}

// An edit's Corners rows (mitcad#1877): each by its two edges until a
// corner is picked in its row.
void loadCornerMiters(const QJsonObject& feature, CommandState& state) {
  const QJsonArray ownMiters = feature.value(QStringLiteral("corner_miters")).toArray();
  state.setRows(kCornerMiters, static_cast<int>(ownMiters.size()));
  for (int i = 0; i < static_cast<int>(ownMiters.size()); ++i) {
    const QJsonObject own = ownMiters.at(i).toObject();
    const QJsonArray pair = own.value(QStringLiteral("edges")).toArray();
    state.setText(CommandState::rowKey(kCornerMiters, i, QStringLiteral("edges")),
                  QStringLiteral("%1,%2").arg(pair.at(0).toInt()).arg(pair.at(1).toInt()));
    state.setChoice(CommandState::rowKey(kCornerMiters, i, QStringLiteral("miter")),
                    own.value(QStringLiteral("miter")).toString(QStringLiteral("bisect")));
  }
}

// The Flange panel's Profile row (mitcad#1648): what draws the wall, with
// Edit Profile (and Remove Profile once there is one).
InputNote flangeProfileNote(const CommandState& state) {
  InputNote note;
  if (hasProfile(state)) {
    note.text = QObject::tr("The wall is the outline of its profile sketch.");
    note.actions = {QObject::tr("Edit Profile"), QObject::tr("Remove Profile")};
  } else {
    note.text = QObject::tr("The wall is a rectangle of the length and width.");
    note.actions = {QObject::tr("Edit Profile")};
  }
  return note;
}

// A hem's angle: only its side counts (the bends follow from its sizes),
// so 180 degrees to the side of the Angle field (hidden for a hem; a
// loaded hem's own angle) and Flip.
QJsonValue hemAngleOf(const CommandState& state) {
  const double angle = state.value(QStringLiteral("angle"));
  bool back = std::isfinite(angle) ? angle < 0.0
                                   : state.expression(QStringLiteral("angle")).trimmed().startsWith(QLatin1Char('-'));
  if (state.checked(QStringLiteral("flip"))) {
    back = !back;
  }
  return QJsonValue(back ? QStringLiteral("-180 deg") : QStringLiteral("180 deg"));
}

InputDef angleInput() {
  return valueInput(QStringLiteral("angle"), QObject::tr("Angle"), ValueKind::Angle, QStringLiteral("90 deg"))
      .withTooltip(QObject::tr("The bend's rotation from flat; positive towards the sheet's back"));
}

// The radius and relief overrides of the rules (Flange, Bend, Fold).
QVector<InputDef> overrideInputs(bool relief) {
  const auto custom = [](const CommandState& s) { return s.checked(QStringLiteral("custom_radius")); };
  QVector<InputDef> inputs{
      checkInput(QStringLiteral("custom_radius"), QObject::tr("Own Bend Radius"), false)
          .withTooltip(QObject::tr("Off: the rules' bend radius")),
      valueInput(QStringLiteral("radius"), QObject::tr("Bend Radius"), ValueKind::Length, QStringLiteral("1 mm")).withStepMinimum(0.0, true)
          .withTooltip(QObject::tr("The bend's inside radius, in place of the rules'"))
          .withVisible(custom),
  };
  if (relief) {
    const auto own = [](const CommandState& s) { return s.checked(QStringLiteral("custom_relief")); };
    inputs << checkInput(QStringLiteral("custom_relief"), QObject::tr("Own Bend Relief"), false)
                  .withTooltip(QObject::tr("Off: the rules' bend relief"))
           << bendReliefInput(QStringLiteral("relief_type"), QObject::tr("Relief Shape"))
                  .withVisible(own)
           << valueInput(QStringLiteral("relief_width"), QObject::tr("Relief Width"), ValueKind::Length,
                         QStringLiteral("1 mm"))
                  .withTooltip(QObject::tr("How wide the bend relief cuts into the face, in place of the rules'"))
                  .withVisible([own](const CommandState& state) {
                    return own(state) && reliefWidthShown(state.choice(QStringLiteral("relief_type")));
                  })
           << valueInput(QStringLiteral("relief_depth"), QObject::tr("Relief Depth"), ValueKind::Length,
                         QStringLiteral("2 mm"))
                  // Where it is measured from (mitcad#3717).
                  .withTooltip(QObject::tr("From where the bend starts on the face to the relief's tip, a Round relief's "
                                             "half circle included"))
                  .withVisible([own](const CommandState& state) {
                    return own(state) && reliefDepthShown(state.choice(QStringLiteral("relief_type")));
                  });
  }
  return inputs;
}

void addOverrides(QJsonObject& def, const CommandState& state) {
  if (state.checked(QStringLiteral("custom_radius"))) {
    def.insert(QStringLiteral("radius"), state.expression(QStringLiteral("radius")));
  }
  if (state.checked(QStringLiteral("custom_relief"))) {
    def.insert(QStringLiteral("relief"), QJsonObject{{QStringLiteral("type"), state.choice(QStringLiteral("relief_type"))},
                                                     {QStringLiteral("width"), state.expression(QStringLiteral("relief_width"))},
                                                     {QStringLiteral("depth"), state.expression(QStringLiteral("relief_depth"))}});
  }
  // A fold's own allowance (mitcad#1939), which the panel does not show,
  // is kept as it was loaded.
  const QJsonObject own = state.object(QStringLiteral("own_allowance"));
  if (!own.isEmpty()) {
    def.insert(QStringLiteral("allowance"), own);
  }
}

void loadOverrides(const QJsonObject& def, CommandState& state, const CommandContext& context) {
  if (def.contains(QStringLiteral("radius"))) {
    state.setChecked(QStringLiteral("custom_radius"), true);
    loadValue(state, QStringLiteral("radius"), def.value(QStringLiteral("radius")), def, context);
  }
  const QJsonObject relief = def.value(QStringLiteral("relief")).toObject();
  if (!relief.isEmpty()) {
    state.setChecked(QStringLiteral("custom_relief"), true);
    state.setChoice(QStringLiteral("relief_type"), str(relief, "type"));
    loadValue(state, QStringLiteral("relief_width"), relief.value(QStringLiteral("width")), def, context);
    loadValue(state, QStringLiteral("relief_depth"), relief.value(QStringLiteral("depth")), def, context);
  }
  state.setObject(QStringLiteral("own_allowance"), def.value(QStringLiteral("allowance")).toObject());
}

// What an imported flange has and neither Flange nor Hem shows
// (mitcad#6442): `run` (one bend and wall along the straight run of its
// edge) and `relieve_ends` (the bend reliefs at its concave ends). An edit
// keeps them as they were loaded; `run` only while the flange allows it:
// the model refuses it with several edges, a corner gap, a profile or At
// Edge.
const QString kLoadedRun = QStringLiteral("loaded_run");
const QString kLoadedRelieveEnds = QStringLiteral("loaded_relieve_ends");

// `alongRun`: the one edge picked runs along several pieces of the panel's
// side that go on in a line, which the body has as one (mitcad#7820).
void addLoadedEnds(QJsonObject& def, const CommandState& state, bool alongRun) {
  const bool runAllowed = !def.contains(QStringLiteral("boundaries")) && !def.contains(QStringLiteral("corner_gap")) &&
                          !def.contains(QStringLiteral("profile")) &&
                          def.value(QStringLiteral("position")).toString() != QStringLiteral("edge");
  if (runAllowed && (alongRun || state.checked(kLoadedRun))) {
    def.insert(QStringLiteral("run"), true);
  }
  if (state.checked(kLoadedRelieveEnds)) {
    def.insert(QStringLiteral("relieve_ends"), true);
  }
}

void keepLoadedEnds(const QJsonObject& def, CommandState& state) {
  state.setChecked(kLoadedRun, def.value(QStringLiteral("run")).toBool());
  state.setChecked(kLoadedRelieveEnds, def.value(QStringLiteral("relieve_ends")).toBool());
}

// A joint origin a flange's size reads as a point, its origin, not as its
// plane: Convert to Features puts it in the place of a part's mount frame
// and sets `<pick>_point` beside the pick (mitcad#6945). The panel does not
// show it; an edit keeps it while `input` still holds that joint origin.
// `holder` is the object with the pick (`length`, `width` or `extent`).
QString loadedPointKey(const QString& input) { return QStringLiteral("loaded_point_") + input; }

void keepLoadedPoint(const QJsonObject& holder, const char* pick, const QString& input, CommandState& state) {
  const bool point = holder.value(key(pick) + QStringLiteral("_point")).toBool();
  state.setText(loadedPointKey(input), point ? holder.value(key(pick)).toString() : QString());
}

void addLoadedPoint(QJsonObject& holder, const char* pick, const QString& input, const CommandState& state) {
  const QString loaded = state.text(loadedPointKey(input));
  if (!loaded.isEmpty() && holder.value(key(pick)).toString() == loaded) {
    holder.insert(key(pick) + QStringLiteral("_point"), true);
  }
}

void loadAngle(const QJsonObject& def, CommandState& state, const CommandContext& context) {
  loadValue(state, QStringLiteral("angle"), def.value(QStringLiteral("angle")), def, context);
  state.setChecked(QStringLiteral("flip"), false);
}

// A rolled hem's angle and radius (mitcad#2112) into the inputs `angle`,
// `custom_radius` and `radius`: its angle shown as typed, Flip on where the
// flange folds to the back (its angle negative), its own radius, if any,
// in place of the flange's.
void loadRolledHem(const QJsonObject& def, const QJsonObject& hem, CommandState& state,
                   const CommandContext& context) {
  const QString side = state.expression(QStringLiteral("angle")).trimmed();
  const double angle = state.value(QStringLiteral("angle"));
  const bool back = std::isfinite(angle) ? angle < 0.0 : side.startsWith(QLatin1Char('-'));
  loadValue(state, QStringLiteral("angle"), hem.value(QStringLiteral("angle")), def, context);
  state.setChecked(QStringLiteral("flip"), back);
  if (hem.contains(QStringLiteral("radius"))) {
    state.setChecked(QStringLiteral("custom_radius"), true);
    loadValue(state, QStringLiteral("radius"), hem.value(QStringLiteral("radius")), def, context);
  }
}

// The process profiles and allowance methods of sheet rules (mitcad#1939;
// reference/sheet-metal.md "Sheet process profiles").
// "material" is rules without a process of their own: the part's material
// decides (mitcad#3471), as for a Panelize's sheet parts.
const Choices kProcesses = {{QStringLiteral("material"), QStringLiteral("From Material")},
                            {QStringLiteral("metal"), QStringLiteral("Metal")},
                            {QStringLiteral("board"), QStringLiteral("Board")},
                            {QStringLiteral("laser_sheet"), QStringLiteral("Laser Sheet")}};
[[maybe_unused]] constexpr const char* kProcessLabels[] = {QT_TRANSLATE_NOOP("Choice", "From Material")};
const Choices kAllowances = {{QStringLiteral("k_factor"), QStringLiteral("K-Factor")},
                             {QStringLiteral("bend_allowance"), QStringLiteral("Bend Allowance")},
                             {QStringLiteral("bend_deduction"), QStringLiteral("Bend Deduction")},
                             {QStringLiteral("crease_table"), QStringLiteral("Crease Table")},
                             {QStringLiteral("kerf_bend"), QStringLiteral("Kerf Bend")},
                             {QStringLiteral("bend_table"), QStringLiteral("Bend Table")},
                             {QStringLiteral("equation"), QStringLiteral("Equation")}};
const Choices kFlutes = {{QStringLiteral("none"), QStringLiteral("None")}, {QStringLiteral("F"), QStringLiteral("F")},
                         {QStringLiteral("E"), QStringLiteral("E")},       {QStringLiteral("B"), QStringLiteral("B")},
                         {QStringLiteral("C"), QStringLiteral("C")},       {QStringLiteral("A"), QStringLiteral("A")},
                         {QStringLiteral("EB"), QStringLiteral("EB")},     {QStringLiteral("BC"), QStringLiteral("BC")}};
// A crease row's flute: any flute, or one.
const Choices kRowFlutes = {{QStringLiteral("any"), QStringLiteral("Any")}, {QStringLiteral("F"), QStringLiteral("F")},
                            {QStringLiteral("E"), QStringLiteral("E")},     {QStringLiteral("B"), QStringLiteral("B")},
                            {QStringLiteral("C"), QStringLiteral("C")},     {QStringLiteral("A"), QStringLiteral("A")},
                            {QStringLiteral("EB"), QStringLiteral("EB")},   {QStringLiteral("BC"), QStringLiteral("BC")}};

// Bend tables and unfold equations (mitcad#3122; reference/sheet-metal.md "Bend tables
// and unfold equations"). The fixed choices' labels, for the catalogues
// (docs/translations.md, "Fixed choices").
[[maybe_unused]] static const char* const kBendTableChoiceNames[] = {
    QT_TRANSLATE_NOOP("Choice", "Bend Table"),      QT_TRANSLATE_NOOP("Choice", "Equation"),
    QT_TRANSLATE_NOOP("Choice", "Steel"),           QT_TRANSLATE_NOOP("Choice", "Stainless Steel"),
    QT_TRANSLATE_NOOP("Choice", "Aluminum"),        QT_TRANSLATE_NOOP("Choice", "Rows of These Rules"),
    QT_TRANSLATE_NOOP("Choice", "CSV File…")};
// The tables MitCad ships (the model's `sheet_bend_table` query lists the
// same), the rules' own rows (loaded with the rules or read from a file),
// and a CSV file to read.
const Choices kBendTables = {{QStringLiteral("steel"), QStringLiteral("Steel")},
                             {QStringLiteral("stainless_steel"), QStringLiteral("Stainless Steel")},
                             {QStringLiteral("aluminium"), QStringLiteral("Aluminum")}};
const QString kBendTableOwn = QStringLiteral("own");
const QString kBendTableFile = QStringLiteral("file");
// The rules' own table, as the input state keeps it: the loaded allowance
// (`rows`, `values`, `preset`), or a CSV file's text (`csv`) and its name
// (`file`).
const QString kBendTableRows = QStringLiteral("bend_table_rows");
// A kerf bend's own slit width as the rules have it: no input, a text of
// the state; empty: the rules' kerf.
const QString kSlitWidth = QStringLiteral("slit_width");

// The labels in the interface language: the panel shows this list as it
// is (mitcad#3938); a file under its name.
Choices bendTableChoices(const CommandState& state) {
  Choices choices = kBendTables;
  for (auto& choice : choices) {
    choice.second = QCoreApplication::translate("Choice", choice.second.toUtf8().constData());
  }
  const QJsonObject own = state.object(kBendTableRows);
  if (!own.isEmpty()) {
    const QString file = own.value(QStringLiteral("file")).toString();
    if (file.isEmpty()) {
      choices.append({kBendTableOwn, QCoreApplication::translate("Choice", "Rows of These Rules")});
    } else {
      choices.append({kBendTableOwn, QObject::tr("From %1").arg(file)});
    }
  }
  choices.append({kBendTableFile, QCoreApplication::translate("Choice", "CSV File…")});
  return choices;
}

// CSV File… chosen: the file's text becomes the rules' own table (the
// model reads and checks it when the rules are made); cancelled, the choice
// goes back to the own rows or the first shipped table.
void chooseBendTableFile(CommandState& state, const CommandContext&) {
  if (state.choice(QStringLiteral("bend_table")) != kBendTableFile) {
    return;
  }
  const QString path =
      dialogOpenFileName(QApplication::activeWindow(), QObject::tr("Bend Table"), QString(),
                         QObject::tr("CSV files (*.csv *.txt);;All files (*)"));
  QFile file(path);
  if (!path.isEmpty() && file.open(QIODevice::ReadOnly | QIODevice::Text)) {
    const QString text = QString::fromUtf8(file.readAll());
    state.setObject(kBendTableRows, QJsonObject{{QStringLiteral("csv"), text},
                                                {QStringLiteral("file"), QFileInfo(path).fileName()}});
    qInfo().noquote() << QStringLiteral("Sheet rules: bend table read from %1")
                             .arg(logname::file(QFileInfo(path).fileName()));
  } else if (!path.isEmpty()) {
    sheetWarning(QApplication::activeWindow(), QObject::tr("Bend Table"),
                 QObject::tr("%1 could not be read.").arg(QDir::toNativeSeparators(path)));
  }
  state.setChoice(QStringLiteral("bend_table"),
                  state.object(kBendTableRows).isEmpty() ? kBendTables.first().first : kBendTableOwn);
}

// The bend_table allowance of the inputs: a shipped table by its id (its
// rows as loaded when the rules were made from it, so that an edit keeps
// them), or the rules' own rows or file.
QJsonObject bendTableOf(const CommandState& state) {
  const QString table = state.choice(QStringLiteral("bend_table"));
  const QJsonObject own = state.object(kBendTableRows);
  QJsonObject allowance{{QStringLiteral("type"), QStringLiteral("bend_table")}};
  if (table == kBendTableOwn && !own.isEmpty()) {
    for (const QString& field : {QStringLiteral("values"), QStringLiteral("rows"), QStringLiteral("csv")}) {
      if (own.contains(field)) {
        allowance.insert(field, own.value(field));
      }
    }
    return allowance;
  }
  allowance.insert(QStringLiteral("preset"), table);
  if (own.value(QStringLiteral("preset")).toString() == table && own.contains(QStringLiteral("rows"))) {
    allowance.insert(QStringLiteral("rows"), own.value(QStringLiteral("rows")));
  }
  return allowance;
}

// The bend table's note: what it holds, and Export CSV….
InputNote bendTableNote(const CommandState&) {
  InputNote note;
  note.text = QObject::tr("Values between rows are interpolated; a fold outside the table is refused.");
  note.actions = {QObject::tr("Export CSV…")};
  return note;
}

// Export CSV…: the table as the model writes it (`sheet_bend_table`), saved
// where the user says; what goes wrong is said in a message.
void exportBendTable(int, const CommandState& state, const CommandContext& context) {
  const QString title = QObject::tr("Export Bend Table");
  QString csv;
  try {
    const QJsonObject answer = context.queryObject({{QStringLiteral("query"), QStringLiteral("sheet_bend_table")},
                                                    {QStringLiteral("allowance"), bendTableOf(state)}});
    csv = answer.value(QStringLiteral("csv")).toString();
  } catch (const std::exception& e) {
    const QString why = modelMessage(QString::fromUtf8(e.what()));
    qInfo().noquote() << QStringLiteral("Sheet rules: the bend table cannot be exported: %1").arg(logname::text(why));
    sheetWarning(QApplication::activeWindow(), title, QObject::tr("Could not export the bend table: %1").arg(why));
    return;
  }
  const QString path =
      dialogSaveFileName(QApplication::activeWindow(), title, QStringLiteral("bend-table.csv"),
                         QObject::tr("CSV files (*.csv)"));
  if (path.isEmpty()) {
    return;
  }
  QFile file(path);
  if (!file.open(QIODevice::WriteOnly | QIODevice::Truncate) || file.write(csv.toUtf8()) < 0) {
    qInfo().noquote() << QStringLiteral("Sheet rules: the bend table could not be written to %1").arg(path);
    sheetWarning(QApplication::activeWindow(), title,
                 QObject::tr("The bend table could not be written to %1.").arg(QDir::toNativeSeparators(path)));
    return;
  }
  qInfo().noquote() << QStringLiteral("Sheet rules: bend table exported to %1")
                           .arg(logname::file(QFileInfo(path).fileName()));
}

// The rule fields of Sheet Rules and of a Face with rules of its own.
QVector<InputDef> ruleInputs(std::function<bool(const CommandState&)> shown, bool reliefs) {
  const auto visible = [shown](const char* allowance) {
    return [shown, allowance](const CommandState& s) {
      return (!shown || shown(s)) && s.choice(QStringLiteral("allowance_type")) == QLatin1String(allowance);
    };
  };
  const auto any = [shown](const CommandState& s) { return !shown || shown(s); };
  QVector<InputDef> inputs{
      choiceInput(QStringLiteral("process"), QObject::tr("Process"), kProcesses, QStringLiteral("material"))
          .withTooltip(QObject::tr("From the part's material, else metal; metal folds, board creases, laser sheet joins"))
          .withVisible(any),
      valueInput(QStringLiteral("thickness"), QObject::tr("Thickness"), ValueKind::Length, QStringLiteral("1 mm"))
          .withTooltip(QObject::tr("The sheet's thickness, for every face and flange of these rules"))
          .withVisible(shown),
      valueInput(QStringLiteral("bend_radius"), QObject::tr("Bend Radius"), ValueKind::Length, QStringLiteral("1 mm")).withStepMinimum(0.0, true)
          .withTooltip(QObject::tr("The default inside radius of bends"))
          .withVisible(shown),
      choiceInput(QStringLiteral("allowance_type"), QObject::tr("Allowance"), kAllowances, QStringLiteral("k_factor"))
          .withTooltip(QObject::tr("How a fold's flat length is worked out"))
          .withVisible(any),
      valueInput(QStringLiteral("k_factor"), QObject::tr("K-Factor"), ValueKind::Unitless, QStringLiteral("0.44"))
          .withTooltip(QObject::tr("Where the neutral surface lies in the thickness, from 0 inside to 1 outside"))
          .withVisible(visible("k_factor")),
      valueInput(QStringLiteral("bend_allowance"), QObject::tr("Allowance per 90°"), ValueKind::Length,
                 QStringLiteral("2 mm"))
          .withTooltip(QObject::tr("The measured flat length of a 90° fold; other angles in proportion"))
          .withVisible(visible("bend_allowance")),
      valueInput(QStringLiteral("bend_deduction"), QObject::tr("Deduction per 90°"), ValueKind::Length,
                 QStringLiteral("1 mm"))
          .withTooltip(QObject::tr("The measured bend deduction of a 90° fold; may be close to 0 for a sharp crease"))
          .withVisible(visible("bend_deduction")),
      choiceInput(QStringLiteral("flute"), QObject::tr("Flute"), kFlutes, QStringLiteral("none"))
          .withTooltip(QObject::tr("The board's flute, which the crease table's rows match"))
          .withVisible(visible("crease_table")),
      // The crease table's rows (mitcad#1939): the row a fold takes is the
      // one of the nearest thickness whose flute, direction and side match.
      listInput(QStringLiteral("crease_rows"), QObject::tr("Crease Table"),
                {valueInput(QStringLiteral("thickness"), QObject::tr("Thickness"), ValueKind::Length,
                            QStringLiteral("4 mm"))
                     .withStepMinimum(0.0, true)
                     .withTooltip(QObject::tr("The board's thickness; a fold takes the matching row of the "
                                              "nearest thickness")),
                 choiceInput(QStringLiteral("flute"), QObject::tr("Flute"), kRowFlutes, QStringLiteral("any"))
                     .withTooltip(QObject::tr("The flute this row is for; Any: every flute")),
                 choiceInput(QStringLiteral("direction"), QObject::tr("Direction"),
                             {{QStringLiteral("any"), QStringLiteral("Any")},
                              {QStringLiteral("along"), QStringLiteral("Along the Flutes")},
                              {QStringLiteral("across"), QStringLiteral("Across the Flutes")}},
                             QStringLiteral("any"))
                     .withTooltip(QObject::tr("For creases along the flutes, across them, or either")),
                 choiceInput(QStringLiteral("side"), QObject::tr("Front"),
                             {{QStringLiteral("any"), QStringLiteral("Either Side")},
                              {QStringLiteral("inner"), QStringLiteral("Inside the Fold")},
                              {QStringLiteral("outer"), QStringLiteral("Outside the Fold")}},
                             QStringLiteral("any"))
                     .withTooltip(QObject::tr("For folds with the sheet's front inside the fold, outside it, or "
                                              "either")),
                 choiceInput(QStringLiteral("kind"), QObject::tr("Measured"),
                             {{QStringLiteral("deduction"), QStringLiteral("Deduction")},
                              {QStringLiteral("allowance"), QStringLiteral("Allowance")}},
                             QStringLiteral("deduction"))
                     .withTooltip(QObject::tr("Whether the value is a measured deduction or a flat length")),
                 valueInput(QStringLiteral("value"), QObject::tr("Value per 90°"), ValueKind::Length,
                            QStringLiteral("4 mm"))
                     .withTooltip(QObject::tr("The measured deduction or flat length of a 90° crease"))},
                QObject::tr("Add Row"), QObject::tr("Row %1"))
          .withVisible(visible("crease_table")),
      // A bend table (mitcad#3122): a shipped table, the rules' own rows or
      // a CSV file's; and an unfold equation, checked by the model as it is
      // entered.
      choiceInput(QStringLiteral("bend_table"), QObject::tr("Table"), {}, QStringLiteral("steel"))
          .withChoices(bendTableChoices)
          .withTooltip(QObject::tr("Bend allowances by thickness, radius and angle: shipped, own rows or a CSV file"))
          .withOnChange(chooseBendTableFile)
          .withVisible(visible("bend_table")),
      noteInput(QStringLiteral("bend_table_note"), bendTableNote, exportBendTable).withVisible(visible("bend_table")),
      textInput(QStringLiteral("unfold_equation"), QObject::tr("Equation"),
                QStringLiteral("angle * (radius + 0.44 * thickness)"))
          .withTooltip(QObject::tr("The flat length of a fold in terms of thickness, radius and angle"))
          .withVisible(visible("equation")),
      valueInput(QStringLiteral("slit_length"), QObject::tr("Slit Length"), ValueKind::Length, QStringLiteral("20 mm"))
          .withStepMinimum(0.0, true)
          .withTooltip(QObject::tr("How long each slit of the kerf bend's lattice is, along the bend line"))
          .withVisible(visible("kerf_bend")),
      valueInput(QStringLiteral("slit_gap"), QObject::tr("Slit Gap"), ValueKind::Length, QStringLiteral("3 mm"))
          .withStepMinimum(0.0, true)
          .withTooltip(QObject::tr("The material left between two slits of a row"))
          .withVisible(visible("kerf_bend")),
      valueInput(QStringLiteral("slit_pitch"), QObject::tr("Row Pitch"), ValueKind::Length, QStringLiteral("1.5 mm"))
          .withStepMinimum(0.0, true)
          .withTooltip(QObject::tr("How far apart the rows of slits are across the bend"))
          .withVisible(visible("kerf_bend")),
      valueInput(QStringLiteral("kerf"), QObject::tr("Kerf"), ValueKind::Length, QStringLiteral("0 mm"))
          .withStepMinimum(0.0)
          .withTooltip(QObject::tr("The width the cutting beam takes away: kerf compensation and a kerf bend's slit width"))
          .withVisible(any),
      choiceInput(QStringLiteral("reference_side"), QObject::tr("Sketch Side"), kSides, QStringLiteral("front"))
          .withTooltip(QObject::tr("Front: the material lies above the sketch; Back: below it"))
          .withVisible(shown),
  };
  if (reliefs) {
    inputs << bendReliefInput(QStringLiteral("bend_relief"), QObject::tr("Bend Relief"))
                  .withTooltip(QObject::tr("Used where a flange, bend or fold ends inside the sheet"))
                  .withHeading(QObject::tr("Reliefs"))
           << valueInput(QStringLiteral("bend_relief_width"), QObject::tr("Bend Relief Width"), ValueKind::Length,
                         QStringLiteral("1 mm"))
                  .withTooltip(QObject::tr("How wide a bend relief cuts into the face"))
                  .withVisible([](const CommandState& state) {
                    return reliefWidthShown(state.choice(QStringLiteral("bend_relief")));
                  })
           << valueInput(QStringLiteral("bend_relief_depth"), QObject::tr("Bend Relief Depth"), ValueKind::Length,
                         QStringLiteral("2 mm"))
                  .withTooltip(QObject::tr("From where the bend starts on the face to the relief's tip, a Round relief's "
                                             "half circle included"))
                  .withVisible([](const CommandState& state) {
                    return reliefDepthShown(state.choice(QStringLiteral("bend_relief")));
                  })
           << choiceInput(QStringLiteral("corner_relief"), QObject::tr("Corner Relief"), kCornerReliefs,
                          QStringLiteral("round"))
                  .withTooltip(QObject::tr("Used where two bends meet: at Flange corners and by Corner Relief"))
           << valueInput(QStringLiteral("corner_relief_width"), QObject::tr("Corner Relief Width"),
                         ValueKind::Length, QStringLiteral("1 mm"))
                  .withTooltip(QObject::tr("The width of the relief cut where two bends meet"))
           << valueInput(QStringLiteral("corner_relief_depth"), QObject::tr("Corner Relief Depth"),
                         ValueKind::Length, QStringLiteral("2 mm"))
                  .withVisible([](const CommandState&) { return false; });
    // What the shop can cut and bend (mitcad#7292).
    inputs += sheetLimitInputs();
  }
  return inputs;
}

// The allowance of the rule inputs (mitcad#1939).
QJsonObject allowanceOf(const CommandState& state) {
  const QString type = state.choice(QStringLiteral("allowance_type"));
  const auto expr = [&state](const char* id) { return QJsonValue(state.expression(QString::fromLatin1(id))); };
  if (type == QStringLiteral("bend_allowance")) {
    return {{QStringLiteral("type"), type}, {QStringLiteral("allowance"), expr("bend_allowance")}};
  }
  if (type == QStringLiteral("bend_deduction")) {
    return {{QStringLiteral("type"), type}, {QStringLiteral("deduction"), expr("bend_deduction")}};
  }
  if (type == QStringLiteral("crease_table")) {
    QJsonArray rows;
    const QString list = QStringLiteral("crease_rows");
    for (int i = 0; i < state.rows(list); ++i) {
      const auto key = [&list, i](const char* id) { return CommandState::rowKey(list, i, QString::fromLatin1(id)); };
      QJsonObject row{{QStringLiteral("thickness"), state.expression(key("thickness"))}};
      for (const char* id : {"flute", "direction", "side"}) {
        const QString choice = state.choice(key(id));
        if (!choice.isEmpty() && choice != QStringLiteral("any")) {
          row.insert(QString::fromLatin1(id), choice);
        }
      }
      row.insert(state.choice(key("kind")) == QStringLiteral("allowance") ? QStringLiteral("allowance")
                                                                         : QStringLiteral("deduction"),
                 state.expression(key("value")));
      rows.append(row);
    }
    return {{QStringLiteral("type"), type}, {QStringLiteral("rows"), rows}};
  }
  if (type == QStringLiteral("kerf_bend")) {
    QJsonObject lattice{{QStringLiteral("type"), type},
                        {QStringLiteral("slit_length"), expr("slit_length")},
                        {QStringLiteral("gap"), expr("slit_gap")},
                        {QStringLiteral("pitch"), expr("slit_pitch")}};
    if (!state.text(kSlitWidth).isEmpty()) {
      lattice.insert(QStringLiteral("slit_width"), state.text(kSlitWidth));
    }
    return lattice;
  }
  if (type == QStringLiteral("bend_table")) {
    return bendTableOf(state);
  }
  if (type == QStringLiteral("equation")) {
    return {{QStringLiteral("type"), type},
            {QStringLiteral("expression"), state.text(QStringLiteral("unfold_equation")).trimmed()}};
  }
  return {{QStringLiteral("type"), QStringLiteral("k_factor")}, {QStringLiteral("k"), expr("k_factor")}};
}

// A sheet_rules definition from the rule inputs; reliefs at their defaults
// when the panel has none.
QJsonObject rulesOf(const CommandState& state, bool reliefs) {
  const auto relief = [&state, reliefs](const QString& prefix) {
    if (!reliefs) {
      return QJsonObject{{QStringLiteral("type"), QStringLiteral("round")},
                         {QStringLiteral("width"), QStringLiteral("1 mm")},
                         {QStringLiteral("depth"), QStringLiteral("2 mm")}};
    }
    return QJsonObject{{QStringLiteral("type"), state.choice(prefix)},
                       {QStringLiteral("width"), state.expression(prefix + QStringLiteral("_width"))},
                       {QStringLiteral("depth"), state.expression(prefix + QStringLiteral("_depth"))}};
  };
  QJsonObject rules{{QStringLiteral("type"), QStringLiteral("sheet_rules")},
                    {QStringLiteral("thickness"), state.expression(QStringLiteral("thickness"))},
                    {QStringLiteral("bend_radius"), state.expression(QStringLiteral("bend_radius"))},
                    {QStringLiteral("allowance"), allowanceOf(state)},
                    {QStringLiteral("reference_side"), state.choice(QStringLiteral("reference_side"))},
                    {QStringLiteral("bend_relief"), relief(QStringLiteral("bend_relief"))},
                    {QStringLiteral("corner_relief"), relief(QStringLiteral("corner_relief"))}};
  // From Material, no kerf and no flute are left out, so that rules are
  // written as before; Metal chosen is written, so that it holds whatever
  // the material (mitcad#3471).
  const QString process = state.choice(QStringLiteral("process"));
  if (!process.isEmpty() && process != QStringLiteral("material")) {
    rules.insert(QStringLiteral("process"), process);
  }
  if (nonZero(state, QStringLiteral("kerf"))) {
    rules.insert(QStringLiteral("kerf"), state.expression(QStringLiteral("kerf")));
  }
  const QString flute = state.choice(QStringLiteral("flute"));
  if (state.choice(QStringLiteral("allowance_type")) == QStringLiteral("crease_table") && !flute.isEmpty() &&
      flute != QStringLiteral("none")) {
    rules.insert(QStringLiteral("flute"), flute);
  }
  if (reliefs) {
    writeSheetLimits(state, rules);
  }
  return rules;
}

// The rule inputs of a rules definition (mitcad#1939: the profile, the
// allowance method and its values, the kerf and the flute).
void loadRules(const QJsonObject& rules, CommandState& state, const CommandContext& context) {
  loadValue(state, QStringLiteral("thickness"), rules.value(QStringLiteral("thickness")), rules, context);
  loadValue(state, QStringLiteral("bend_radius"), rules.value(QStringLiteral("bend_radius")), rules, context);
  state.setChoice(QStringLiteral("process"), rules.value(QStringLiteral("process")).toString(QStringLiteral("material")));
  const QJsonObject allowance = rules.value(QStringLiteral("allowance")).toObject();
  const QString type = str(allowance, "type");
  state.setChoice(QStringLiteral("allowance_type"), type.isEmpty() ? QStringLiteral("k_factor") : type);
  const auto value = [&](const char* input, const char* field) {
    loadValue(state, QString::fromLatin1(input), allowance.value(QLatin1String(field)), rules, context);
  };
  if (type == QStringLiteral("bend_allowance")) {
    value("bend_allowance", "allowance");
  } else if (type == QStringLiteral("bend_deduction")) {
    value("bend_deduction", "deduction");
  } else if (type == QStringLiteral("crease_table")) {
    const QString list = QStringLiteral("crease_rows");
    const QJsonArray rows = allowance.value(QStringLiteral("rows")).toArray();
    state.setRows(list, static_cast<int>(rows.size()));
    for (int i = 0; i < rows.size(); ++i) {
      const QJsonObject row = rows[i].toObject();
      const auto key = [&list, i](const char* id) { return CommandState::rowKey(list, i, QString::fromLatin1(id)); };
      loadValue(state, key("thickness"), row.value(QStringLiteral("thickness")), rules, context);
      for (const char* id : {"flute", "direction", "side"}) {
        state.setChoice(key(id), row.value(QLatin1String(id)).toString(QStringLiteral("any")));
      }
      const bool measured = row.contains(QStringLiteral("allowance"));
      state.setChoice(key("kind"), measured ? QStringLiteral("allowance") : QStringLiteral("deduction"));
      loadValue(state, key("value"), row.value(measured ? QStringLiteral("allowance") : QStringLiteral("deduction")),
                rules, context);
    }
  } else if (type == QStringLiteral("kerf_bend")) {
    value("slit_length", "slit_length");
    value("slit_gap", "gap");
    value("slit_pitch", "pitch");
    // The panel has no field for the lattice's own slit width: kept as the
    // rules have it (mitcad#6984).
    state.setText(kSlitWidth, QString());
    value("slit_width", "slit_width");
  } else if (type == QStringLiteral("bend_table")) {
    // A shipped table chosen by its name while its rows are the shipped
    // ones; else the rules' own rows (mitcad#3122).
    state.setObject(kBendTableRows, allowance);
    const QString preset = str(allowance, "preset");
    state.setChoice(QStringLiteral("bend_table"), preset.isEmpty() ? kBendTableOwn : preset);
  } else if (type == QStringLiteral("equation")) {
    state.setText(QStringLiteral("unfold_equation"), str(allowance, "expression"));
  } else {
    value("k_factor", "k");
  }
  if (rules.contains(QStringLiteral("kerf"))) {
    loadValue(state, QStringLiteral("kerf"), rules.value(QStringLiteral("kerf")), rules, context);
  }
  state.setChoice(QStringLiteral("flute"), rules.value(QStringLiteral("flute")).toString(QStringLiteral("none")));
  state.setChoice(QStringLiteral("reference_side"), str(rules, "reference_side"));
}

// The rules features at the marker, newest last: (uid, name).
Choices rulesFeatures(const CommandContext& context) {
  Choices found;
  try {
    const QJsonObject timeline = context.queryObject({{QStringLiteral("query"), QStringLiteral("timeline")}});
    const int marker = timeline.value(QStringLiteral("marker")).toInt();
    const QJsonArray features = timeline.value(QStringLiteral("features")).toArray();
    for (int i = 0; i < features.size() && i < marker; ++i) {
      const QJsonObject feature = features[i].toObject();
      if (str(feature, "type") == QStringLiteral("sheet_rules") && !feature.value(QStringLiteral("suppressed")).toBool()) {
        found.append({str(feature, "uid"), str(feature, "name")});
      }
    }
  } catch (const std::exception&) {
  }
  return found;
}

// The features of a type at the marker, newest last: (uid, name).
Choices featuresOfType(const CommandContext& context, const QString& type) {
  Choices found;
  try {
    const QJsonObject timeline = context.queryObject({{QStringLiteral("query"), QStringLiteral("timeline")}});
    const int marker = timeline.value(QStringLiteral("marker")).toInt();
    const QJsonArray features = timeline.value(QStringLiteral("features")).toArray();
    for (int i = 0; i < features.size() && i < marker; ++i) {
      const QJsonObject feature = features[i].toObject();
      if (str(feature, "type") == type && str(feature, "status") == QStringLiteral("ok")) {
        found.append({str(feature, "uid"), str(feature, "name")});
      }
    }
  } catch (const std::exception&) {
  }
  return found;
}

bool hasSheets(const CommandContext& context) {
  try {
    return !context.queryArray(QStringLiteral("sheet_bodies")).isEmpty();
  } catch (const std::exception&) {
    return false;
  }
}

// A hidden check that `load` sets: the panel edits a feature.
InputDef editingInput() {
  return checkInput(QStringLiteral("editing"), QString(), false).withVisible([](const CommandState&) { return false; });
}

QString text(const CommandState& state, const char* id) { return state.text(key(id)); }

// The Rules choice of the commands that make a sheet (Face, Convert to Sheet
// Metal, Lofted Flange, Contour Roll, Contour Flange, Bump Bending): New
// Rules, the design's rules, then the libraries' under their places
// (mitcad#6984), those for the sheet's material first. An edit offers the
// design's rules only. `made`: the input whose pick names the body the
// sheet is made of, for its material.
InputDef rulesInput(const CommandContext& context, const QString& made = QString()) {
  return choiceInput(QStringLiteral("rules"), QObject::tr("Rules"),
                     {{QStringLiteral("new"), QStringLiteral("New Rules")}}, QStringLiteral("new"))
      .withTooltip(QObject::tr("New Rules: made with the sheet; or rules of the design, or of a library, copied to it"))
      .withChoices([&context, made](const CommandState& state) {
        Choices choices = rulesFeatures(context);
        if (!state.checked(QStringLiteral("editing"))) {
          choices.prepend({QStringLiteral("new"), QCoreApplication::translate("Choice", "New Rules")});
          const Selection picked = made.isEmpty() ? Selection{} : state.items(made);
          choices += libraryRulesChoices(context, picked.isEmpty() ? QString() : picked.first().owner);
        }
        return choices;
      });
}

// A new sheet's panel starts with the design's newest rules, if it has some;
// the libraries are read again.
void startRules(CommandState& state, const CommandContext& model) {
  readSheetRulesLibrary(model);
  const Choices rules = rulesFeatures(model);
  if (!rules.isEmpty()) {
    state.setChoice(QStringLiteral("rules"), rules.last().first);
  }
}

// The Rules choice as the definition's `rules`: the fields of New Rules, the
// library rules to copy, or the design's feature.
QJsonValue rulesValue(const CommandState& state, const CommandContext& context) {
  const QString rules = state.choice(QStringLiteral("rules"));
  if (rules == QStringLiteral("new")) {
    QJsonObject own = rulesOf(state, false);
    own.remove(QStringLiteral("type"));
    return own;
  }
  if (isLibraryRules(rules)) {
    return libraryRulesValue(rules, context);
  }
  return rules;
}

// --- The libraries in the Sheet Rules panel (mitcad#6984)

// Start From: Own Values, or the library rules the fields were filled from.
const QString kStartFrom = QStringLiteral("library_rules");
const QString kOwnValues = QStringLiteral("own");
// Objects of the state, no inputs: the fields as Start From filled them; an
// edited feature's origin with its values and the newer version, as the
// `sheet_rules_library` query's `design` lists them; the version declined.
const QString kStartValues = QStringLiteral("library_rules_values");
const QString kRulesLink = QStringLiteral("library_rules_link");
const QString kRulesDeclined = QStringLiteral("library_rules_declined");
[[maybe_unused]] constexpr const char* kStartFromLabels[] = {QT_TRANSLATE_NOOP("Choice", "Own Values")};

const QStringList& ruleValueInputs() {
  static const QStringList inputs = sheetLimitValueInputs() + QStringList{
      QStringLiteral("thickness"),          QStringLiteral("bend_radius"),       QStringLiteral("k_factor"),
      QStringLiteral("bend_allowance"),     QStringLiteral("bend_deduction"),    QStringLiteral("slit_length"),
      QStringLiteral("slit_gap"),           QStringLiteral("slit_pitch"),        QStringLiteral("kerf"),
      QStringLiteral("bend_relief_width"),  QStringLiteral("bend_relief_depth"), QStringLiteral("corner_relief_width"),
      QStringLiteral("corner_relief_depth")};
  return inputs;
}

// The rules' fields as the panel holds them, to tell whether the user
// changed one.
QJsonObject ruleFields(const CommandState& state) {
  QJsonObject fields;
  const auto take = [&fields](const QString& id, const QString& value) { fields.insert(id, value); };
  for (const QString& id : ruleValueInputs()) {
    take(id, state.text(id).trimmed());
  }
  for (const char* id : {"process", "allowance_type", "flute", "bend_table", "reference_side", "bend_relief",
                         "corner_relief"}) {
    take(key(id), state.choice(key(id)));
  }
  for (const QString& id : sheetLimitChoiceInputs()) {
    take(id, state.choice(id));
  }
  take(QStringLiteral("unfold_equation"), state.text(QStringLiteral("unfold_equation")).trimmed());
  fields.insert(kBendTableRows, state.object(kBendTableRows));
  const QString list = QStringLiteral("crease_rows");
  for (int i = 0; i < state.rows(list); ++i) {
    for (const char* id : {"thickness", "value"}) {
      const QString cell = CommandState::rowKey(list, i, key(id));
      take(cell, state.text(cell).trimmed());
    }
    for (const char* id : {"flute", "direction", "side", "kind"}) {
      const QString cell = CommandState::rowKey(list, i, key(id));
      take(cell, state.choice(cell));
    }
  }
  return fields;
}

// The Sheet Rules panel's fields from a rules definition.
void loadAllRules(const QJsonObject& rules, CommandState& state, const CommandContext& context) {
  loadRules(rules, state, context);
  loadSheetLimits(rules, state, context);
  for (const QString& prefix : {QStringLiteral("bend_relief"), QStringLiteral("corner_relief")}) {
    const QJsonObject relief = rules.value(prefix).toObject();
    state.setChoice(prefix, str(relief, "type"));
    loadValue(state, prefix + QStringLiteral("_width"), relief.value(QStringLiteral("width")), rules, context);
    loadValue(state, prefix + QStringLiteral("_depth"), relief.value(QStringLiteral("depth")), rules, context);
  }
}

// Fills the fields with a library's rules; the panel evaluates them again.
void fillFromLibrary(const QJsonObject& rules, CommandState& state, const CommandContext& context) {
  state.setText(QStringLiteral("kerf"), QStringLiteral("0 mm"));
  loadAllRules(rulesAsTexts(rules), state, context);
  const double unknown = std::numeric_limits<double>::quiet_NaN();
  for (const QString& id : ruleValueInputs()) {
    state.setValue(id, unknown);
  }
  const QString list = QStringLiteral("crease_rows");
  for (int i = 0; i < state.rows(list); ++i) {
    for (const char* id : {"thickness", "value"}) {
      state.setValue(CommandState::rowKey(list, i, key(id)), unknown);
    }
  }
  state.setObject(kStartValues, ruleFields(state));
}

// Whether the fields are still the library's that Start From names.
bool asInLibrary(const CommandState& state) {
  return isLibraryRules(state.choice(kStartFrom)) && ruleFields(state) == state.object(kStartValues);
}

// Whether the edited feature's fields have other values than it was opened
// with, `rules` in millimetres: OK then detaches it from its library. A
// value not evaluated (yet) is compared with nothing.
bool changesValues(const CommandState& state, const QJsonObject& rules) {
  const auto differs = [&state](const QString& id, const QJsonValue& was) {
    const double now = state.value(id);
    const double before = was.toDouble();
    return std::isfinite(now) && !(std::abs(now - before) <= 1e-9 * std::max({1.0, std::abs(now), std::abs(before)}));
  };
  const auto chosen = [&state](const char* id, const QJsonValue& was, const QString& none) {
    return state.choice(key(id)) != was.toString(none);
  };
  if (differs(QStringLiteral("thickness"), rules.value(QStringLiteral("thickness"))) ||
      differs(QStringLiteral("bend_radius"), rules.value(QStringLiteral("bend_radius"))) ||
      differs(QStringLiteral("kerf"), rules.value(QStringLiteral("kerf"))) ||
      chosen("process", rules.value(QStringLiteral("process")), QStringLiteral("material")) ||
      chosen("reference_side", rules.value(QStringLiteral("reference_side")), QString()) ||
      sheetLimitsDiffer(state, rules)) {
    return true;
  }
  for (const QString& prefix : {QStringLiteral("bend_relief"), QStringLiteral("corner_relief")}) {
    const QJsonObject relief = rules.value(prefix).toObject();
    if (state.choice(prefix) != str(relief, "type") ||
        differs(prefix + QStringLiteral("_width"), relief.value(QStringLiteral("width"))) ||
        differs(prefix + QStringLiteral("_depth"), relief.value(QStringLiteral("depth")))) {
      return true;
    }
  }
  const QJsonObject allowance = rules.value(QStringLiteral("allowance")).toObject();
  const QString type = str(allowance, "type");
  if (state.choice(QStringLiteral("allowance_type")) != type) {
    return true;
  }
  const auto value = [&](const char* input, const char* field) {
    return differs(key(input), allowance.value(QLatin1String(field)));
  };
  if (type == QStringLiteral("bend_allowance")) {
    return value("bend_allowance", "allowance");
  }
  if (type == QStringLiteral("bend_deduction")) {
    return value("bend_deduction", "deduction");
  }
  if (type == QStringLiteral("kerf_bend")) {
    return value("slit_length", "slit_length") || value("slit_gap", "gap") || value("slit_pitch", "pitch");
  }
  if (type == QStringLiteral("equation")) {
    return text(state, "unfold_equation").trimmed() != str(allowance, "expression").trimmed();
  }
  if (type == QStringLiteral("bend_table")) {
    const QJsonObject table = bendTableOf(state);
    return table.contains(QStringLiteral("csv")) || str(table, "preset") != str(allowance, "preset") ||
           (table.contains(QStringLiteral("rows")) &&
            table.value(QStringLiteral("rows")) != allowance.value(QStringLiteral("rows")));
  }
  if (type == QStringLiteral("crease_table")) {
    const QString list = QStringLiteral("crease_rows");
    const QJsonArray rows = allowance.value(QStringLiteral("rows")).toArray();
    if (state.rows(list) != rows.size() ||
        chosen("flute", rules.value(QStringLiteral("flute")), QStringLiteral("none"))) {
      return true;
    }
    for (int i = 0; i < rows.size(); ++i) {
      const QJsonObject row = rows[i].toObject();
      const auto cell = [&list, i](const char* id) { return CommandState::rowKey(list, i, key(id)); };
      const QString kind = row.contains(QStringLiteral("allowance")) ? QStringLiteral("allowance")
                                                                     : QStringLiteral("deduction");
      if (state.choice(cell("kind")) != kind || differs(cell("thickness"), row.value(QStringLiteral("thickness"))) ||
          differs(cell("value"), row.value(kind))) {
        return true;
      }
      for (const char* id : {"flute", "direction", "side"}) {
        if (state.choice(cell(id)) != row.value(QLatin1String(id)).toString(QStringLiteral("any"))) {
          return true;
        }
      }
    }
    return false;
  }
  return value("k_factor", "k");
}

// The newer version the library has of the edited feature's rules, unless
// the panel took or declined it; empty without one.
QJsonObject offeredRules(const CommandState& state) {
  if (isLibraryRules(state.choice(kStartFrom)) || !state.object(kRulesDeclined).isEmpty()) {
    return {};
  }
  return state.object(kRulesLink).value(QStringLiteral("update")).toObject();
}

// Where the rules come from, whether OK detaches them, and a newer version
// with its two answers.
InputNote rulesLibraryNote(const CommandState& state) {
  InputNote note;
  const QString from = state.choice(kStartFrom);
  if (const LibraryRules* rules = libraryRulesOf(from)) {
    note.text = QObject::tr("From %1 of %2, version %3.")
                    .arg(rules->shownName, sheetRulesPlaceName(rules->library))
                    .arg(rules->version);
    if (!asInLibrary(state)) {
      note.text += QLatin1Char(' ') + QObject::tr("Changed here: the design's own rules, with no link to the library.");
    }
    return note;
  }
  const QJsonObject link = state.object(kRulesLink);
  const QJsonObject origin = link.value(QStringLiteral("origin")).toObject();
  if (origin.isEmpty()) {
    return note;
  }
  note.text = QObject::tr("From %1 of %2, version %3.")
                  .arg(str(origin, "name"), sheetRulesPlaceName(str(origin, "library")))
                  .arg(origin.value(QStringLiteral("version")).toInt());
  const QJsonObject rules = link.value(QStringLiteral("rules")).toObject();
  if (!rules.isEmpty() && changesValues(state, rules)) {
    note.text += QLatin1Char(' ') + QObject::tr("These values detach the rules from the library; Undo takes it back.");
  }
  const QJsonObject update = offeredRules(state);
  if (!update.isEmpty()) {
    note.notice = QObject::tr("The library has version %1. Use the changes or keep this design's settings?")
                      .arg(update.value(QStringLiteral("version")).toInt());
    note.actions = {QObject::tr("Use the Changes"), QObject::tr("Keep This Design's Settings")};
  }
  return note;
}

// The note's two answers: the newer version's values in the fields, or the
// version remembered as declined; either is made by OK.
void answerRulesUpdate(int action, CommandState& state, const CommandContext& context) {
  const QJsonObject update = offeredRules(state);
  if (update.isEmpty()) {
    return;
  }
  if (action == 0) {
    readSheetRulesLibrary(context);
    fillFromLibrary(update.value(QStringLiteral("rules")).toObject(), state, context);
    state.setChoice(kStartFrom,
                    QStringLiteral("library:%1:%2").arg(str(update, "library"), str(update, "id")));
  } else {
    state.setObject(kRulesDeclined, {{QStringLiteral("version"), update.value(QStringLiteral("version"))}});
  }
  qDebug().noquote() << QStringLiteral("Sheet rules changed in the library: %1")
                            .arg(action == 0 ? QStringLiteral("use") : QStringLiteral("keep"));
}

// The edited feature's entry of the `sheet_rules_library` query; its origin
// alone when the libraries cannot be read.
QJsonObject rulesLink(const QJsonObject& rules, const CommandContext& context) {
  const QJsonObject origin = rules.value(QStringLiteral("origin")).toObject();
  if (origin.isEmpty()) {
    return {};
  }
  QJsonObject request{{QStringLiteral("query"), QStringLiteral("sheet_rules_library")}};
  const QString project = sheetRulesProject(context);
  if (!project.isEmpty()) {
    request.insert(QStringLiteral("project"), project);
  }
  try {
    const QJsonObject answer = context.queryObject(request);
    for (const QJsonValue& value : answer.value(QStringLiteral("design")).toArray()) {
      const QJsonObject entry = value.toObject();
      if (str(entry, "feature") == str(rules, "uid")) {
        return entry;
      }
    }
  } catch (const std::exception&) {
  }
  return {{QStringLiteral("origin"), origin}};
}

} // namespace

// ---------------------------------------------------------------------------
// Sheet Rules

CommandDef sheetRulesCommand(const CommandContext& context) {
  CommandDef def;
  def.id = QStringLiteral("sheet.rules");
  def.name = QObject::tr("Sheet Rules");
  def.icon = QStringLiteral("sheet-rules");
  def.tooltip = QObject::tr("Process, thickness, bend radius, allowance and reliefs that sheet faces use");
  def.keywords = {QStringLiteral("sheet metal"), QStringLiteral("thickness"), QStringLiteral("k-factor"),
                  QStringLiteral("bend allowance")};
  def.featureType = QStringLiteral("sheet_rules");
  // A library's rules as the starting point of new ones (mitcad#6984): left
  // as they are, the design's rules are a copy linked to the library's; an
  // edit shows where its rules came from and offers a newer version.
  def.inputs = {
      choiceInput(kStartFrom, QObject::tr("Start From"), {{kOwnValues, QStringLiteral("Own Values")}}, kOwnValues)
          .withTooltip(QObject::tr("Fills the fields from library rules; unchanged, they stay linked to the library"))
          .withChoices([&context](const CommandState&) {
            Choices choices{{kOwnValues, QCoreApplication::translate("Choice", "Own Values")}};
            choices += libraryRulesChoices(context);
            return choices;
          })
          .withOnChange([](CommandState& state, const CommandContext& model) {
            if (const LibraryRules* rules = libraryRulesOf(state.choice(kStartFrom))) {
              fillFromLibrary(rules->rules, state, model);
            }
          })
          .withVisible([](const CommandState& state) { return !state.checked(QStringLiteral("editing")); }),
      noteInput(QStringLiteral("library_note"), rulesLibraryNote, {})
          .withNoteEdit(answerRulesUpdate)
          .withVisible([](const CommandState& state) {
            return isLibraryRules(state.choice(kStartFrom)) || !state.object(kRulesLink).isEmpty();
          }),
      editingInput(),
  };
  def.inputs += ruleInputs({}, true);
  // A standard box's rules are Standard Box's to edit (mitcad#1939).
  def.canEdit = [](const QJsonObject& rules) { return !rules.contains(QStringLiteral("standard_box")); };
  def.init = [](CommandState&, const CommandContext& model) { readSheetRulesLibrary(model); };
  def.build = [](const CommandState& state, const CommandContext& model) {
    if (asInLibrary(state)) {
      QJsonObject copy = libraryRulesValue(state.choice(kStartFrom), model);
      copy.insert(QStringLiteral("type"), QStringLiteral("sheet_rules"));
      return Built::of(copy);
    }
    QJsonObject rules = rulesOf(state, true);
    const QJsonObject declined = state.object(kRulesDeclined);
    if (!declined.isEmpty() && !isLibraryRules(state.choice(kStartFrom))) {
      // The model keeps the origin while the values are the same.
      QJsonObject origin = state.object(kRulesLink).value(QStringLiteral("origin")).toObject();
      origin.insert(QStringLiteral("declined"), declined.value(QStringLiteral("version")));
      rules.insert(QStringLiteral("origin"), origin);
    }
    return Built::of(rules);
  };
  // A copy of a library's rules is named after them (mitcad#7174): the name
  // field follows Start From, and the fields that make them the design's own.
  def.nameQuery = [&context](const CommandState& state, bool) {
    QJsonObject rules = asInLibrary(state) ? libraryRulesValue(state.choice(kStartFrom), context) : QJsonObject();
    rules.insert(QStringLiteral("type"), QStringLiteral("sheet_rules"));
    return QJsonObject{{QStringLiteral("def"), rules}};
  };
  // A hover text loads the rules without reading the libraries.
  def.hoverLoad = loadAllRules;
  def.load = [](const QJsonObject& rules, CommandState& state, const CommandContext& model) {
    loadAllRules(rules, state, model);
    state.setChecked(QStringLiteral("editing"), true);
    state.setObject(kRulesLink, rulesLink(rules, model));
  };
  def.describe = [](const CommandState& state, const CommandContext&) {
    const QString allowance = state.choice(QStringLiteral("allowance_type"));
    if (allowance.isEmpty() || allowance == QStringLiteral("k_factor")) {
      return QStringLiteral("Sheet rules: thickness %1, bend radius %2, K %3")
          .arg(text(state, "thickness"), text(state, "bend_radius"), text(state, "k_factor"));
    }
    return QStringLiteral("Sheet rules: thickness %1, bend radius %2, %3, %4")
        .arg(text(state, "thickness"), text(state, "bend_radius"), state.choice(QStringLiteral("process")), allowance);
  };
  return def;
}

// ---------------------------------------------------------------------------
// Face

CommandDef sheetFaceCommand(const CommandContext& context) {
  CommandDef def;
  def.id = QStringLiteral("sheet.face");
  def.name = QObject::tr("Face");
  def.icon = QStringLiteral("sheet-face");
  def.tooltip = QObject::tr("A sheet-metal body of the thickness of its rules from closed sketch profiles");
  def.keywords = {QStringLiteral("sheet metal"), QStringLiteral("base"), QStringLiteral("plate")};
  def.featureType = QStringLiteral("sheet_face");
  // mitcad#3128: New Body makes sheets of their own; Join adds the face to
  // the sheet picked as the target, with that sheet's rules (in a panel's
  // plane, or by Bend Edges at one of its edges).
  const auto joins = [](const CommandState& s) { return s.choice(QStringLiteral("operation")) == QStringLiteral("join"); };
  const auto own = [joins](const CommandState& s) {
    return !joins(s) && s.choice(QStringLiteral("rules")) == QStringLiteral("new");
  };
  def.inputs = {
      selectionInput(QStringLiteral("profiles"), QObject::tr("Profiles"), SelectKind::Profile, 1, 0)
          .withTooltip(QObject::tr("Closed sketch profiles the sheet's outline is made of"))
          // A joined face takes every letter of a text together (mitcad#7368);
          // each profile of a new sheet is a panel of its own.
          .withWholeTexts(joins),
      choiceInput(QStringLiteral("operation"), QObject::tr("Operation"),
                  {{QStringLiteral("new_body"), QStringLiteral("New Body")}, {QStringLiteral("join"), QStringLiteral("Join")}},
                  QStringLiteral("new_body"))
          .withTooltip(QObject::tr("New Body: a sheet of its own; Join: added to the sheet picked as the target"))
          .withOnChange([joins](CommandState& state, const CommandContext& model) {
            Selection& profiles = state.items(QStringLiteral("profiles"));
            profiles = joins(state) ? withWholeTexts({}, profiles, model) : withLettersOfTexts(profiles, model);
          }),
      // The target is picked apart from the profiles, so that a click on
      // the sheet's face picks the sheet and never adds that face's outline
      // as a profile.
      selectionInput(QStringLiteral("target"), QObject::tr("Target Sheet"), SelectKind::Body | SelectKind::Face, 0, 1)
          .withoutMeshes()
          .withTooltip(QObject::tr("The sheet-metal body the face joins: the body or one of its faces"))
          .withVisible(joins),
      rulesInput(context).withVisible([joins](const CommandState& s) { return !joins(s); }),
      choiceInput(QStringLiteral("thickness_side"), QObject::tr("Thickness Side"),
                  {{QStringLiteral("default"), QStringLiteral("Default")},
                   {QStringLiteral("flipped"), QStringLiteral("Flipped")},
                   {QStringLiteral("symmetric"), QStringLiteral("Symmetric")}},
                  QStringLiteral("default"))
          .withTooltip(QObject::tr("Where the material lies: on the rules' side of the sketch plane, the other "
                                   "side, or both")),
      checkInput(QStringLiteral("bend_edges"), QObject::tr("Bend Edges"), false)
          .withTooltip(QObject::tr("Joins a face drawn on an edge of the target sheet to that edge by a bend of "
                                   "the rules' radius"))
          .withVisible(joins),
      editingInput(),
  };
  def.inputs += ruleInputs(own, false);
  def.enabled = [&context] { return hasProfiles(context); };
  // The newest unused profile, and the newest rules when the design has
  // some (the first Face makes rules of its own).
  def.init = [](CommandState& state, const CommandContext& model) {
    newestRegion(state, model);
    startRules(state, model);
  };
  def.build = [](const CommandState& state, const CommandContext& model) {
    Built result;
    const Selection& profiles = state.items(QStringLiteral("profiles"));
    if (oneSketch(profiles, result, QStringLiteral("profiles"), model).isEmpty()) {
      return result;
    }
    // Only the sketch's regions are the face's profiles.
    // Another component's regions by their links (mitcad#3553).
    result.def = {{QStringLiteral("type"), QStringLiteral("sheet_face")},
                  {QStringLiteral("profiles"), profileRefsOf(profiles, state, model)}};
    if (state.choice(QStringLiteral("operation")) == QStringLiteral("join")) {
      // Joined to the target sheet, with that sheet's rules (reference/sheet-metal.md,
      // "Sheet rules and base Face").
      const Selection& targets = state.items(QStringLiteral("target"));
      if (targets.isEmpty()) {
        return Built::failure(QObject::tr("Select the sheet the face joins."), QStringLiteral("target"));
      }
      const QString body = targets.first().owner;
      QJsonObject sheet;
      try {
        sheet = model.queryObject({{QStringLiteral("query"), QStringLiteral("sheet_state")}, {QStringLiteral("body"), body}});
      } catch (const std::exception&) {
      }
      const QString status = str(sheet, "status");
      if (status == QStringLiteral("invalid") || status == QStringLiteral("blocked")) {
        return Built::failure(QObject::tr("This body is no longer sheet metal that a face can join: select a sheet "
                                          "whose sheet metal is intact."),
                              QStringLiteral("target"));
      }
      if (status != QStringLiteral("valid") || str(sheet, "rules").isEmpty()) {
        return Built::failure(QObject::tr("A face joins a sheet-metal body: select a sheet as the target."),
                              QStringLiteral("target"));
      }
      result.def.insert(QStringLiteral("rules"), str(sheet, "rules"));
      result.def.insert(QStringLiteral("body"), body);
      if (state.checked(QStringLiteral("bend_edges"))) {
        result.def.insert(QStringLiteral("bend_edges"), true);
      }
    } else {
      result.def.insert(QStringLiteral("rules"), rulesValue(state, model));
    }
    const QString side = state.choice(QStringLiteral("thickness_side"));
    if (!side.isEmpty() && side != QStringLiteral("default")) {
      result.def.insert(QStringLiteral("thickness_side"), side);
    }
    return result;
  };
  def.load = [](const QJsonObject& feature, CommandState& state, const CommandContext&) {
    loadProfiles(state, QStringLiteral("profiles"), feature.value(QStringLiteral("profiles")).toArray());
    state.setChoice(QStringLiteral("rules"), str(feature, "rules"));
    // A joined face opens with its operation and target (mitcad#3128).
    const QString body = str(feature, "body");
    state.setChoice(QStringLiteral("operation"), body.isEmpty() ? QStringLiteral("new_body") : QStringLiteral("join"));
    state.setItems(QStringLiteral("target"), body.isEmpty() ? Selection{} : bodiesOf(QJsonArray{body}));
    state.setChecked(QStringLiteral("bend_edges"), feature.value(QStringLiteral("bend_edges")).toBool());
    state.setChoice(QStringLiteral("thickness_side"),
                    feature.value(QStringLiteral("thickness_side")).toString(QStringLiteral("default")));
    state.setChecked(QStringLiteral("editing"), true);
  };
  def.describe = [](const CommandState& state, const CommandContext& model) {
    if (state.choice(QStringLiteral("operation")) == QStringLiteral("join")) {
      return QStringLiteral("Added sheet face of %1 profile(s), joined to a sheet%2")
          .arg(state.items(QStringLiteral("profiles")).size())
          .arg(state.checked(QStringLiteral("bend_edges")) ? QStringLiteral(" with Bend Edges") : QString());
    }
    const QString rules = state.choice(QStringLiteral("rules"));
    return QStringLiteral("Added sheet face of %1 profile(s), %2")
        .arg(state.items(QStringLiteral("profiles")).size())
        .arg(rules == QStringLiteral("new") ? QStringLiteral("new rules, thickness %1").arg(text(state, "thickness"))
             : isLibraryRules(rules)        ? QStringLiteral("library rules %1").arg(libraryRulesName(rules))
                                            : QStringLiteral("rules %1").arg(model.featureName(rules)));
  };
  return def;
}

// ---------------------------------------------------------------------------
// Flange

namespace {

// The Flange panel's sizes drawn in the view where each is measured
// (mitcad#3717; a Jog's offset and angle too, mitcad#7240): the preview's `flange_sizes` (core/model-api/src/
// reference/sheet-metal.md, "A flange's sizes in the view") names, by input, where its
// dimension starts and the way it runs, or the Angle's axis and the
// direction it turns from. Drawn as Hole's distances are: a dimension
// line with its value in a box.
const QStringList& flangeSizeInputs() {
  static const QStringList inputs{QStringLiteral("angle"),       QStringLiteral("length"),
                                  QStringLiteral("start"),       QStringLiteral("end"),
                                  QStringLiteral("relief_width"), QStringLiteral("relief_depth")};
  return inputs;
}

std::optional<gp_Pnt> sizePoint(const QJsonObject& size, const QString& key) {
  const QJsonArray xyz = size.value(key).toArray();
  if (xyz.size() != 3) {
    return std::nullopt;
  }
  return gp_Pnt(xyz.at(0).toDouble(), xyz.at(1).toDouble(), xyz.at(2).toDouble());
}

std::optional<gp_Dir> sizeDirection(const QJsonObject& size, const QString& key) {
  const std::optional<gp_Pnt> way = sizePoint(size, key);
  if (!way) {
    return std::nullopt;
  }
  const gp_Vec vector(way->X(), way->Y(), way->Z());
  if (vector.Magnitude() < 1e-9) {
    return std::nullopt;
  }
  return gp_Dir(vector);
}

std::function<std::optional<Manipulator>(const CommandState&, const CommandContext&, const QJsonObject&)>
flangeSizeHandle(const QString& input) {
  return [input](const CommandState& state, const CommandContext&,
                 const QJsonObject& preview) -> std::optional<Manipulator> {
    const QJsonObject size =
        preview.value(QStringLiteral("flange_sizes")).toObject().value(input).toObject();
    const std::optional<gp_Pnt> origin = sizePoint(size, QStringLiteral("origin"));
    if (!origin) {
      return std::nullopt;
    }
    if (input == QStringLiteral("angle")) {
      const std::optional<gp_Dir> axis = sizeDirection(size, QStringLiteral("axis"));
      const std::optional<gp_Dir> reference = sizeDirection(size, QStringLiteral("reference"));
      if (!axis || !reference || std::abs(axis->Dot(*reference)) > 1e-6) {
        return std::nullopt;
      }
      // The model turns by the angle as built; Flip builds the panel's
      // angle the other way round, which the ring's reversed axis turns.
      Manipulator turn = ring(*origin, state.checked(QStringLiteral("flip")) ? axis->Reversed() : *axis);
      turn.reference = *reference;
      turn.valueBox = true;
      return turn;
    }
    const std::optional<gp_Dir> direction = sizeDirection(size, QStringLiteral("direction"));
    if (!direction) {
      return std::nullopt;
    }
    Manipulator dimension = arrow(*origin, *direction);
    dimension.minimum = 0.0;
    dimension.valueBox = true;
    // A relief's width reads beyond the relief, clear of its depth's line,
    // which starts in its middle.
    dimension.boxAtTip = input == QStringLiteral("relief_width");
    return dimension;
  };
}

} // namespace

CommandDef sheetFlangeCommand(const CommandContext& context) {
  CommandDef def;
  def.id = QStringLiteral("sheet.flange");
  def.name = QObject::tr("Flange");
  def.icon = QStringLiteral("sheet-flange");
  def.tooltip = QObject::tr("A wall bent up along a straight edge of the sheet");
  def.keywords = {QStringLiteral("sheet metal"), QStringLiteral("wall"), QStringLiteral("bend"), QStringLiteral("hem")};
  def.featureType = QStringLiteral("sheet_flange");
  // A profile sketch draws the wall (mitcad#1648): its length, width, hem
  // and corner are the sketch's, and their inputs are hidden.
  // Several edges (mitcad#1872): plain walls, so the profile, hem,
  // corner joint and width are hidden and Corner Gap and Miter shown.
  // A rolled hem (mitcad#2112) has the Angle of its bend and no Length.
  const auto rectangular = [](const CommandState& s) {
    return severalEdges(s) || (!hasProfile(s) && !isRolledHem(s));
  };
  const auto plain = [](const CommandState& s) {
    return severalEdges(s) || hasProfile(s) || !isHem(s) || isRolledHem(s);
  };
  const auto measured = [](const CommandState& s) {
    return severalEdges(s) || (!hasProfile(s) && !isHem(s) && !isCornerJoint(s));
  };
  const auto noCorner = [](const CommandState& s) {
    return !severalEdges(s) && !hasProfile(s) && !isCornerJoint(s);
  };
  const auto cornerShown = [](const CommandState& s) { return !severalEdges(s) && !hasProfile(s) && !isHem(s); };
  const auto hemShown = [](const CommandState& s) {
    return !severalEdges(s) && !hasProfile(s) && isHem(s) && !isRolledHem(s);
  };
  const auto doubleHem = [](const CommandState& s) {
    return !severalEdges(s) && !hasProfile(s) && s.choice(QStringLiteral("hem")) == QStringLiteral("double");
  };
  const auto widthShown = [](const CommandState& s) { return !severalEdges(s) && !hasProfile(s); };
  // Sizes from picked geometry (mitcad#3125): a plain flange's.
  const auto lengthTo = [measured](const CommandState& s) {
    return measured(s) && s.choice(QStringLiteral("length_extent")) == QStringLiteral("to");
  };
  const auto lengthTyped = [rectangular, lengthTo](const CommandState& s) { return rectangular(s) && !lengthTo(s); };
  const auto between = [](const CommandState& s) {
    return !severalEdges(s) && !hasProfile(s) && s.choice(QStringLiteral("width_type")) == QStringLiteral("between");
  };
  const auto overhangRoot = [](const CommandState& s) {
    const QString type = s.choice(QStringLiteral("width_type"));
    return !severalEdges(s) && !hasProfile(s) &&
           (type == QStringLiteral("middle") || type == QStringLiteral("between"));
  };
  const auto offsets = [](const CommandState& s) {
    return !severalEdges(s) && !hasProfile(s) && s.choice(QStringLiteral("width_type")) == QStringLiteral("offsets");
  };
  const auto middle = [](const CommandState& s) {
    return !severalEdges(s) && !hasProfile(s) && s.choice(QStringLiteral("width_type")) == QStringLiteral("middle");
  };
  const auto ownRoot = [overhangRoot](const CommandState& s) {
    return overhangRoot(s) && s.checked(QStringLiteral("custom_root"));
  };
  const auto single = [](const CommandState& s) { return !severalEdges(s); };
  const auto ownGap = [](const CommandState& s) {
    return severalEdges(s) && s.checked(QStringLiteral("custom_gap"));
  };
  // Measured, Position, Corner, Hem and Width start a new flange with the
  // choices of the last OK (mitcad#1868, app/COMMANDS.md "Remembered
  // values"): a user's way of dimensioning flanges is set once.
  def.inputs = {
      selectionInput(QStringLiteral("edge"), QObject::tr("Edge"), SelectKind::Edge | SelectKind::Face, 1, 0)
          .withTooltip(QObject::tr("Straight edges or side faces of the sheet; touching edges meet mitered, others get separate walls"))
          .withAccepts(takesSheetWalls(context)),
      angleInput().withVisible(plain),
      selectionInput(QStringLiteral("angle_from"), QObject::tr("Angle From"), kPlaneKinds, 0, 1)
          .withTooltip(QObject::tr("A face or plane along the edge the angle is measured from; empty: the sheet's face"))
          .withVisible(measured),
      flipInput(QStringLiteral("flip"), QObject::tr("Flip")),
      choiceInput(QStringLiteral("length_extent"), QObject::tr("Extent"), kLengthExtents, QStringLiteral("distance"))
          .withTooltip(QObject::tr("A typed length, or To a vertex, edge or plane the wall's end reaches"))
          .withVisible(measured),
      selectionInput(QStringLiteral("length_to"), QObject::tr("Length To"), kFlangePickKinds, 1, 1)
          .withTooltip(QObject::tr("The vertex, edge or plane the wall's outer surface ends on, or its inner "
                                   "surface for Inner Length"))
          .withVisible(lengthTo),
      valueInput(QStringLiteral("length"), QObject::tr("Length"), ValueKind::Length, QStringLiteral("10 mm"))
          .withStepMinimum(0.0)
          .withTooltip(QObject::tr("0 with no hem: the bend alone, without a wall, as a rolled hem"))
          .withVisible(lengthTyped)
          // The keyboard goes to Length when the picks are done: Angle's
          // 90 deg is rarely changed (mitcad#2098).
          .withKeyboardFirst(),
      choiceInput(QStringLiteral("length_mode"), QObject::tr("Measured"), kLengthModes, QStringLiteral("tangent"))
          .withRemembered()
          .withTooltip(QObject::tr("Where the length is measured from: tangent line, virtual sharp or outer surface"))
          .withVisible(measured),
      choiceInput(QStringLiteral("position"), QObject::tr("Position"), kFlangePositions, QStringLiteral("bend_line"))
          .withRemembered()
          .withTooltip(QObject::tr("Where the edge ends up: bend line, a virtual sharp, bend start or outer surface")),
      choiceInput(QStringLiteral("corner"), QObject::tr("Corner"), kFlangeCorners, QStringLiteral("none"))
          .withRemembered()
          .withTooltip(QObject::tr("Closing joint on another wall; Half Open laps half the thickness with a 0.00001 mm seam"))
          .withVisible(cornerShown),
      choiceInput(QStringLiteral("hem"), QObject::tr("Hem"), kHemForms, QStringLiteral("none"))
          .withRemembered()
          .withTooltip(QObject::tr("A hem whose bends follow from its gap and length; Flip turns it to the other side"))
          .withVisible(noCorner),
      valueInput(QStringLiteral("hem_gap"), QObject::tr("Gap"), ValueKind::Length, QStringLiteral("1 mm"))
          .withStepMinimum(0.0)
          .withTooltip(QObject::tr("The gap between the hem and the face"))
          .withVisible(hemShown),
      valueInput(QStringLiteral("hem_setback"), QObject::tr("Setback"), ValueKind::Length, QStringLiteral("1 mm"))
          .withStepMinimum(0.0)
          .withTooltip(QObject::tr("How far the folded-back wall ends short of the hem's first wall"))
          .withVisible(doubleHem),
      choiceInput(QStringLiteral("width_type"), QObject::tr("Width"), kFlangeOwnWidths, QStringLiteral("whole"))
          .withRemembered()
          .withTooltip(QObject::tr("How much of the edge the flange covers; from the middle it may pass the "
                                   "edge's ends"))
          .withVisible(widthShown),
      valueInput(QStringLiteral("start"), QObject::tr("Start Offset"), ValueKind::Length, QStringLiteral("0 mm")).withStepMinimum(0.0)
          .withTooltip(QObject::tr("How far the wall starts in from the edge's start"))
          .withVisible(offsets),
      valueInput(QStringLiteral("end"), QObject::tr("End Offset"), ValueKind::Length, QStringLiteral("0 mm")).withStepMinimum(0.0)
          .withTooltip(QObject::tr("How far the wall ends short of the edge's other end"))
          .withVisible(offsets),
      valueInput(QStringLiteral("before"), QObject::tr("Before the Middle"), ValueKind::Length, QStringLiteral("10 mm"))
          .withTooltip(QObject::tr("From the edge's middle towards the end the Start Offset is measured from"))
          .withVisible(middle),
      valueInput(QStringLiteral("after"), QObject::tr("After the Middle"), ValueKind::Length, QStringLiteral("10 mm"))
          .withTooltip(QObject::tr("From the edge's middle towards the other end"))
          .withVisible(middle),
      // Between two picks along the edge (mitcad#3125).
      selectionInput(QStringLiteral("width_from"), QObject::tr("From"), kFlangePickKinds, 1, 1)
          .withTooltip(QObject::tr("A vertex, an edge across the edge or a plane where the wall starts"))
          .withVisible(between),
      selectionInput(QStringLiteral("width_to"), QObject::tr("To"), kFlangePickKinds, 1, 1)
          .withTooltip(QObject::tr("A vertex, an edge across the edge or a plane where the wall ends"))
          .withVisible(between),
      checkInput(QStringLiteral("custom_root"), QObject::tr("Own Overhang Root"), false)
          .withTooltip(QObject::tr("Off: past the edge's ends the wall is cut back at its root by the relief depth"))
          .withVisible(overhangRoot),
      valueInput(QStringLiteral("root"), QObject::tr("Overhang Root"), ValueKind::Length, QStringLiteral("0 mm"))
          .withStepMinimum(0.0)
          .withTooltip(QObject::tr("How far the wall past the edge's ends is cut back; 0: from the bend's end"))
          .withVisible(ownRoot),
      // The profile sketch (mitcad#1648): its uid, set by Edit Profile.
      textInput(QStringLiteral("profile"), QObject::tr("Profile")).withVisible([](const CommandState&) {
        return false;
      }),
      noteInput(QStringLiteral("profile_note"), flangeProfileNote, nullptr, QObject::tr("Profile")).withVisible(single),
      // The corners of a flange on several edges (mitcad#1872).
      choiceInput(QStringLiteral("miter"), QObject::tr("Miter"), kFlangeMiters, QStringLiteral("bisect"))
          .withTooltip(QObject::tr("Where two walls meet: cut on the corner's bisecting plane, or one wall runs past"))
          .withVisible(severalEdges),
      // The corners' shape (mitcad#3125).
      choiceInput(QStringLiteral("corner_shape"), QObject::tr("Corner Shape"), kCornerShapes, QStringLiteral("miter"))
          .withTooltip(QObject::tr("Trim to Bend opens the corner square; Weld Gap ends walls short; Diagonal "
                                   "slants each bend's end"))
          .withVisible(severalEdges),
      checkInput(QStringLiteral("custom_gap"), QObject::tr("Own Corner Gap"), false)
          .withTooltip(QObject::tr("Off: the gap between the walls at a corner is the sheet's thickness"))
          .withVisible(severalEdges),
      valueInput(QStringLiteral("corner_gap"), QObject::tr("Corner Gap"), ValueKind::Length, QStringLiteral("1 mm"))
          .withStepMinimum(0.0)
          .withTooltip(QObject::tr("The gap between two walls where they meet; 0 where they only touch along a line"))
          .withVisible(ownGap),
      // A corner's own Miter (mitcad#1877): the corner picked in the
      // view, or the two edges an edit loaded.
      cornerMitersInput(severalEdges),
  };
  def.inputs += overrideInputs(true);
  // Its sizes as dimensions in the view, each where it is measured, with
  // the panel's values (mitcad#3717).
  for (InputDef& input : def.inputs) {
    if (flangeSizeInputs().contains(input.id)) {
      input.withPreviewManipulator(flangeSizeHandle(input.id));
    }
  }
  def.enabled = [&context] { return hasSheets(context); };
  def.build = [&context](const CommandState& state, const CommandContext&) {
    Built result;
    // Each edge's boundary; several edges make one flange with mitered
    // corners (mitcad#1872), all on one sheet.
    const Selection& edges = state.items(QStringLiteral("edge"));
    const SelectionItem item = edges.first();
    QJsonValue boundary;
    QJsonArray further;
    // One edge is one flange along the run its pieces make (addLoadedEnds).
    const bool several = edges.size() > 1;
    bool alongRun = false;
    for (qsizetype i = 0; i < edges.size(); ++i) {
      const QJsonObject pick = sheetPick(edges.at(i), context, result, QStringLiteral("edge"),
                                         loadedBoundary(state, QStringLiteral("edge"), edges.at(i), i));
      if (!result.error.isEmpty()) {
        return result;
      }
      const QString refusal = flangeEdgeRefusal(pick, i, edges.size());
      if (!refusal.isEmpty()) {
        return Built::failure(refusal, QStringLiteral("edge"));
      }
      if (edges.at(i).owner != item.owner) {
        return Built::failure(QObject::tr("Select edges of one sheet for one flange."), QStringLiteral("edge"));
      }
      alongRun = !several && wallBoundaries(pick).size() > 1;
      addPicked(pick, several, boundary, further);
    }
    // A profile sketch draws the wall (mitcad#1648): no hem, corner joint
    // or width then.
    const bool profiled = !several && hasProfile(state);
    const bool hem = !several && !profiled && isHem(state);
    // A hem's length is measured from the plane touching its first bend's
    // outer surface, and its angle gives only its side (reference/sheet-metal.md, "Hem
    // forms of a flange").
    // A corner joint's length is the closed section's inside dimension
    // (reference/sheet-metal.md, "Corner joints of a closing flange").
    const bool corner = !several && !profiled && !hem && isCornerJoint(state);
    const QString mode = hem      ? QStringLiteral("outer_tangent")
                         : corner ? QStringLiteral("inner")
                                  : state.choice(QStringLiteral("length_mode"));
    result.def = {{QStringLiteral("type"), QStringLiteral("sheet_flange")},
                  {QStringLiteral("body"), item.owner},
                  {QStringLiteral("boundary"), boundary},
                  {QStringLiteral("angle"), hem ? hemAngleOf(state) : angleOf(state)},
                  {QStringLiteral("length"), QJsonObject{{QStringLiteral("mode"), mode},
                                                         {QStringLiteral("value"), state.expression(QStringLiteral("length"))}}},
                  {QStringLiteral("position"), state.choice(QStringLiteral("position"))}};
    // Sizes from picked geometry (mitcad#3125): the length To a vertex,
    // edge or plane, the angle from a face or plane.
    if (!hem && !corner && !profiled) {
      if (state.choice(QStringLiteral("length_extent")) == QStringLiteral("to")) {
        const Selection& to = state.items(QStringLiteral("length_to"));
        if (to.isEmpty()) {
          return Built::failure(QObject::tr("Pick the vertex, edge or plane the flange's length runs to."),
                                QStringLiteral("length_to"));
        }
        QJsonObject length = result.def.value(QStringLiteral("length")).toObject();
        length.insert(QStringLiteral("to"), to.first().reference());
        addLoadedPoint(length, "to", QStringLiteral("length_to"), state);
        result.def.insert(QStringLiteral("length"), length);
      }
      const Selection& from = state.items(QStringLiteral("angle_from"));
      if (!from.isEmpty()) {
        result.def.insert(QStringLiteral("angle_from"), from.first().reference());
      }
    }
    if (hem) {
      const QString form = state.choice(QStringLiteral("hem"));
      QJsonObject hemDef{{QStringLiteral("form"), form}};
      if (form == QStringLiteral("rolled")) {
        // A rolled hem (mitcad#2112): the Angle is its bend's, the
        // flange's only its side; its radius the flange's; no wall.
        hemDef.insert(QStringLiteral("angle"), state.expression(QStringLiteral("angle")));
        result.def.insert(QStringLiteral("length"),
                          QJsonObject{{QStringLiteral("mode"), mode}, {QStringLiteral("value"), QStringLiteral("0 mm")}});
      } else {
        hemDef.insert(QStringLiteral("gap"), state.expression(QStringLiteral("hem_gap")));
      }
      if (form == QStringLiteral("double")) {
        hemDef.insert(QStringLiteral("setback"), state.expression(QStringLiteral("hem_setback")));
      }
      result.def.insert(QStringLiteral("hem"), hemDef);
    }
    if (corner) {
      result.def.insert(QStringLiteral("corner"), state.choice(QStringLiteral("corner")));
    }
    if (profiled) {
      result.def.insert(QStringLiteral("profile"), state.text(QStringLiteral("profile")));
    }
    if (several) {
      result.def.insert(QStringLiteral("boundaries"), further);
      if (state.choice(QStringLiteral("miter")) != QStringLiteral("bisect")) {
        result.def.insert(QStringLiteral("miter"), state.choice(QStringLiteral("miter")));
      }
      if (state.checked(QStringLiteral("custom_gap"))) {
        result.def.insert(QStringLiteral("corner_gap"), state.expression(QStringLiteral("corner_gap")));
      }
      if (state.choice(QStringLiteral("corner_shape")) != QStringLiteral("miter")) {
        result.def.insert(QStringLiteral("corner_shape"), state.choice(QStringLiteral("corner_shape")));
      }
      // The corners with their own Miter (mitcad#1877).
      QJsonArray all;
      all.append(boundary);
      for (const QJsonValue next : further) {
        all.append(next);
      }
      const QJsonArray corners = cornerMiters(state, item.owner, all, context, result);
      if (!result.error.isEmpty()) {
        return result;
      }
      if (!corners.isEmpty()) {
        result.def.insert(QStringLiteral("corner_miters"), corners);
      }
    }
    const QString widthType =
        profiled || several ? QStringLiteral("whole") : state.choice(QStringLiteral("width_type"));
    if (widthType == QStringLiteral("offsets")) {
      result.def.insert(QStringLiteral("offsets"),
                        QJsonObject{{QStringLiteral("start"), state.expression(QStringLiteral("start"))},
                                    {QStringLiteral("end"), state.expression(QStringLiteral("end"))}});
    } else if (widthType == QStringLiteral("middle")) {
      QJsonObject width{{QStringLiteral("type"), QStringLiteral("middle")},
                        {QStringLiteral("before"), state.expression(QStringLiteral("before"))},
                        {QStringLiteral("after"), state.expression(QStringLiteral("after"))}};
      if (state.checked(QStringLiteral("custom_root"))) {
        width.insert(QStringLiteral("root"), state.expression(QStringLiteral("root")));
      }
      result.def.insert(QStringLiteral("width"), width);
    } else if (widthType == QStringLiteral("between")) {
      // Between two picks along the edge (mitcad#3125).
      const Selection& from = state.items(QStringLiteral("width_from"));
      const Selection& to = state.items(QStringLiteral("width_to"));
      if (from.isEmpty() || to.isEmpty()) {
        return Built::failure(QObject::tr("Pick where the flange's width starts and where it ends along the edge."),
                              from.isEmpty() ? QStringLiteral("width_from") : QStringLiteral("width_to"));
      }
      QJsonObject width{{QStringLiteral("type"), QStringLiteral("between")},
                        {QStringLiteral("from"), from.first().reference()},
                        {QStringLiteral("to"), to.first().reference()}};
      addLoadedPoint(width, "from", QStringLiteral("width_from"), state);
      addLoadedPoint(width, "to", QStringLiteral("width_to"), state);
      if (state.checked(QStringLiteral("custom_root"))) {
        width.insert(QStringLiteral("root"), state.expression(QStringLiteral("root")));
      }
      result.def.insert(QStringLiteral("width"), width);
    }
    addOverrides(result.def, state);
    addLoadedEnds(result.def, state, alongRun);
    // An imported flange's wall keeps the edge's width (mitcad#6439), which
    // the panel does not show: kept as it was loaded.
    if (state.checked(QStringLiteral("loaded_keep_width"))) {
      result.def.insert(QStringLiteral("keep_width"), true);
    }
    return result;
  };
  // The walls loaded by the names the body has for them there (mitcad#7820).
  def.rolledBack = wallsRolledBack(def.name, {QStringLiteral("edge")});
  def.load = [](const QJsonObject& feature, CommandState& state, const CommandContext& model) {
    state.setChecked(QStringLiteral("loaded_keep_width"), feature.value(QStringLiteral("keep_width")).toBool());
    Selection edges{wallFace(str(feature, "body"), feature.value(QStringLiteral("boundary")).toObject())};
    for (const QJsonValue further : feature.value(QStringLiteral("boundaries")).toArray()) {
      edges.append(wallFace(str(feature, "body"), further.toObject()));
    }
    state.setItems(QStringLiteral("edge"), edges);
    keepLoadedBoundaries(state, QStringLiteral("edge"), featureBoundaries(feature));
    state.setChoice(QStringLiteral("miter"), feature.value(QStringLiteral("miter")).toString(QStringLiteral("bisect")));
    // The corners with their own Miter (mitcad#1877).
    loadCornerMiters(feature, state);
    if (feature.contains(QStringLiteral("corner_gap"))) {
      state.setChecked(QStringLiteral("custom_gap"), true);
      loadValue(state, QStringLiteral("corner_gap"), feature.value(QStringLiteral("corner_gap")), feature, model);
    }
    loadAngle(feature, state, model);
    const QJsonObject length = feature.value(QStringLiteral("length")).toObject();
    state.setChoice(QStringLiteral("length_mode"), str(length, "mode"));
    loadValue(state, QStringLiteral("length"), length.value(QStringLiteral("value")), feature, model);
    // Sizes from picked geometry (mitcad#3125).
    state.setChoice(QStringLiteral("length_extent"),
                    length.contains(QStringLiteral("to")) ? QStringLiteral("to") : QStringLiteral("distance"));
    if (length.contains(QStringLiteral("to"))) {
      state.setItems(QStringLiteral("length_to"), {itemOf(length.value(QStringLiteral("to")), model)});
    }
    keepLoadedPoint(length, "to", QStringLiteral("length_to"), state);
    if (feature.contains(QStringLiteral("angle_from"))) {
      state.setItems(QStringLiteral("angle_from"), {itemOf(feature.value(QStringLiteral("angle_from")), model)});
    }
    state.setChoice(QStringLiteral("corner_shape"),
                    feature.value(QStringLiteral("corner_shape")).toString(QStringLiteral("miter")));
    state.setChoice(QStringLiteral("position"), feature.value(QStringLiteral("position")).toString(QStringLiteral("bend_line")));
    const QJsonObject hem = feature.value(QStringLiteral("hem")).toObject();
    if (!hem.isEmpty()) {
      state.setChoice(QStringLiteral("hem"), str(hem, "form"));
      if (hem.contains(QStringLiteral("gap"))) {
        loadValue(state, QStringLiteral("hem_gap"), hem.value(QStringLiteral("gap")), feature, model);
      }
      loadValue(state, QStringLiteral("hem_setback"), hem.value(QStringLiteral("setback")), feature, model);
    }
    state.setChoice(QStringLiteral("corner"), feature.value(QStringLiteral("corner")).toString(QStringLiteral("none")));
    const QJsonObject offsets = feature.value(QStringLiteral("offsets")).toObject();
    const QJsonObject width = feature.value(QStringLiteral("width")).toObject();
    if (!offsets.isEmpty()) {
      state.setChoice(QStringLiteral("width_type"), QStringLiteral("offsets"));
      loadValue(state, QStringLiteral("start"), offsets.value(QStringLiteral("start")), feature, model);
      loadValue(state, QStringLiteral("end"), offsets.value(QStringLiteral("end")), feature, model);
    } else if (str(width, "type") == QStringLiteral("between")) {
      // Between two picks along the edge (mitcad#3125).
      state.setChoice(QStringLiteral("width_type"), QStringLiteral("between"));
      state.setItems(QStringLiteral("width_from"), {itemOf(width.value(QStringLiteral("from")), model)});
      state.setItems(QStringLiteral("width_to"), {itemOf(width.value(QStringLiteral("to")), model)});
      keepLoadedPoint(width, "from", QStringLiteral("width_from"), state);
      keepLoadedPoint(width, "to", QStringLiteral("width_to"), state);
      if (width.contains(QStringLiteral("root"))) {
        state.setChecked(QStringLiteral("custom_root"), true);
        loadValue(state, QStringLiteral("root"), width.value(QStringLiteral("root")), feature, model);
      }
    } else if (!width.isEmpty()) {
      state.setChoice(QStringLiteral("width_type"), QStringLiteral("middle"));
      loadValue(state, QStringLiteral("before"), width.value(QStringLiteral("before")), feature, model);
      loadValue(state, QStringLiteral("after"), width.value(QStringLiteral("after")), feature, model);
      if (width.contains(QStringLiteral("root"))) {
        state.setChecked(QStringLiteral("custom_root"), true);
        loadValue(state, QStringLiteral("root"), width.value(QStringLiteral("root")), feature, model);
      }
    }
    state.setText(QStringLiteral("profile"), feature.value(QStringLiteral("profile")).toString());
    loadOverrides(feature, state, model);
    keepLoadedEnds(feature, state);
    if (str(hem, "form") == QStringLiteral("rolled")) {
      loadRolledHem(feature, hem, state, model);
    }
  };
  // Edit Profile (mitcad#1648): the profile sketch made on the wall from
  // the flange as the panel defines it (or the one it has, moved back onto
  // the wall), opened without leaving the command; Remove Profile makes
  // the wall a rectangle again (the sketch stays in the timeline).
  for (InputDef& input : def.inputs) {
    if (input.id != QStringLiteral("profile_note")) {
      continue;
    }
    input.onNoteAction = [build = def.build](int action, const CommandState& state, const CommandContext& model) {
      auto* host = const_cast<DocumentHost*>(dynamic_cast<const DocumentHost*>(&model));
      if (host == nullptr) {
        return;
      }
      if (action == 1) {
        if (!host->chooseInCommand(QStringLiteral("sheet.flange"), QStringLiteral("profile"), QString())) {
          qInfo().noquote() << QStringLiteral("Flange: the profile was not removed");
        }
        return;
      }
      const Built built = build(state, model);
      if (!built.error.isEmpty() || built.def.isEmpty()) {
        host->showStatus(built.error.isEmpty() ? QObject::tr("Select the edge of the flange first.") : built.error,
                         NoticeLevel::Hint);
        qInfo().noquote() << QStringLiteral("Flange: Edit Profile needs the flange: %1")
                                 .arg(logname::text(built.error));
        return;
      }
      const QJsonObject command{{QStringLiteral("cmd"), QStringLiteral("sheet_flange_profile")},
                                {QStringLiteral("def"), built.def}};
      if (!host->editSketchInCommand(QStringLiteral("sheet.flange"), QStringLiteral("profile"), command)) {
        qInfo().noquote() << QStringLiteral("Flange: the profile sketch was not opened");
      }
    };
  }
  def.describe = [](const CommandState& state, const CommandContext&) {
    const QString flipped = state.checked(QStringLiteral("flip")) ? QStringLiteral(" flipped") : QString();
    if (severalEdges(state)) {
      const QString gap = state.checked(QStringLiteral("custom_gap")) ? text(state, "corner_gap")
                                                                       : QStringLiteral("the thickness");
      // The corners with their own Miter (mitcad#1877).
      const int own = state.rows(kCornerMiters);
      const QString corners = own > 0 ? QStringLiteral(", %1 corner miters").arg(own) : QString();
      return QStringLiteral("Added flange on %1 edges, length %2 (%3), angle %4, %5 miter, corner gap %6%7%8")
          .arg(QString::number(state.items(QStringLiteral("edge")).size()), text(state, "length"),
               state.choice(QStringLiteral("length_mode")), text(state, "angle"), state.choice(QStringLiteral("miter")),
               gap, corners, flipped);
    }
    if (hasProfile(state)) {
      return QStringLiteral("Added flange with the profile %1, angle %2%3")
          .arg(state.text(QStringLiteral("profile")), text(state, "angle"), flipped);
    }
    if (isRolledHem(state)) {
      return QStringLiteral("Added flange, rolled hem, angle %1%2").arg(text(state, "angle"), flipped);
    }
    if (isHem(state)) {
      const QString form = state.choice(QStringLiteral("hem"));
      const QString setback = form == QStringLiteral("double")
                                  ? QStringLiteral(", setback %1").arg(text(state, "hem_setback"))
                                  : QString();
      return QStringLiteral("Added flange, %1 hem, length %2, gap %3%4%5")
          .arg(form, text(state, "length"), text(state, "hem_gap"), setback, flipped);
    }
    if (isCornerJoint(state)) {
      return QStringLiteral("Added flange, %1 corner, inside length %2, angle %3%4")
          .arg(state.choice(QStringLiteral("corner")), text(state, "length"), text(state, "angle"), flipped);
    }
    return QStringLiteral("Added flange, length %1 (%2), angle %3%4")
        .arg(text(state, "length"), state.choice(QStringLiteral("length_mode")), text(state, "angle"), flipped);
  };
  return def;
}

// ---------------------------------------------------------------------------
// Hem (mitcad#2112): an edge folded back on itself in one step, of a form
// (Flat, Open, Teardrop, Rolled, Rope, Double) and the sizes that form
// uses. It makes a `sheet_flange` with `hem` (reference/sheet-metal.md, "Hem forms of a
// flange"), which Flange edits too; a flange with a hem opens here.

namespace {

QString hemForm(const CommandState& state) { return state.choice(QStringLiteral("form")); }

bool hemFormIn(const CommandState& state, std::initializer_list<const char*> forms) {
  const QString form = hemForm(state);
  for (const char* one : forms) {
    if (form == QLatin1String(one)) {
      return true;
    }
  }
  return false;
}

// Whether the flange's own radius makes the hem's bends: a flat or open
// hem's radius is half its gap, a rolled hem's is in its `hem`.
bool hemTakesFlangeRadius(const QString& form) {
  return form == QStringLiteral("teardrop") || form == QStringLiteral("rope") || form == QStringLiteral("double");
}

// A hem folded flat back over the face: only these go on several edges, and
// miter their legs where two meet at a corner (mitcad#7348).
bool isFoldedHem(const QString& form) { return form == QStringLiteral("flat") || form == QStringLiteral("open"); }

// Whether the Hem panel holds all of a definition: a flange with a hem, at
// the edge or tangent to the side, with no profile, corner joint or miter of
// its own; on several edges or with a corner gap a flat or an open one
// (Flange edits the others).
bool hemPanelHolds(const QJsonObject& def) {
  const bool corners = !def.value(QStringLiteral("boundaries")).toArray().isEmpty() ||
                       def.contains(QStringLiteral("corner_gap"));
  const QString form = def.value(QStringLiteral("hem")).toObject().value(QStringLiteral("form")).toString();
  const QString position = def.value(QStringLiteral("position")).toString(QStringLiteral("bend_line"));
  return !def.value(QStringLiteral("hem")).toObject().isEmpty() && !def.contains(QStringLiteral("profile")) &&
         !def.contains(QStringLiteral("corner")) && (!corners || isFoldedHem(form)) &&
         !def.contains(QStringLiteral("miter")) && !def.contains(QStringLiteral("corner_shape")) &&
         def.value(QStringLiteral("corner_miters")).toArray().isEmpty() &&
         (position == QStringLiteral("edge") || position == QStringLiteral("side_tangent"));
}

// The plane of the side face along the hem's edge, where the length handle
// starts (the hidden object `edge_frame`: origin and outward normal), read
// while the sheet still has that face (on the pick, or as an edit loads).
QJsonObject hemEdgeFrame(const SelectionItem& item, const CommandContext& context) {
  SelectionItem wall = item;
  if (item.kind != SelectKind::Face) {
    QJsonObject query{{QStringLiteral("query"), QStringLiteral("sheet_reference")},
                      {QStringLiteral("body"), item.owner},
                      {QStringLiteral("edge"), item.name}};
    if (item.at) {
      query.insert(QStringLiteral("at"), QJsonArray{(*item.at)[0], (*item.at)[1], (*item.at)[2]});
    }
    try {
      const QJsonObject boundary = context.queryObject(query).value(QStringLiteral("boundary")).toObject();
      if (boundary.isEmpty()) {
        return {};
      }
      wall = wallOnBody(item.owner, boundary, context);
    } catch (const std::exception&) {
      return {};
    }
  }
  const std::optional<PlaneFrame> frame = frameOf(wall, context);
  if (!frame) {
    return {};
  }
  const gp_Pnt& o = frame->origin;
  const gp_Dir& n = frame->normal;
  return {{QStringLiteral("origin"), QJsonArray{o.X(), o.Y(), o.Z()}},
          {QStringLiteral("normal"), QJsonArray{n.X(), n.Y(), n.Z()}}};
}

// The hem's length handle: an arrow from the side plane through the edge
// back over the panel, its tip at the hem's end (Tangent to Side, where
// the length is measured from that plane); none for a rolled hem.
std::optional<Manipulator> hemLengthHandle(const CommandState& state, const CommandContext&) {
  if (hemFormIn(state, {"rolled"}) || state.choice(QStringLiteral("position")) != QStringLiteral("side_tangent")) {
    return std::nullopt;
  }
  const QJsonObject frame = state.object(QStringLiteral("edge_frame"));
  const QJsonArray origin = frame.value(QStringLiteral("origin")).toArray();
  const QJsonArray normal = frame.value(QStringLiteral("normal")).toArray();
  if (origin.size() != 3 || normal.size() != 3) {
    return std::nullopt;
  }
  const gp_Vec inward(-normal.at(0).toDouble(), -normal.at(1).toDouble(), -normal.at(2).toDouble());
  if (inward.Magnitude() < 1e-9) {
    return std::nullopt;
  }
  Manipulator handle =
      arrow(gp_Pnt(origin.at(0).toDouble(), origin.at(1).toDouble(), origin.at(2).toDouble()), gp_Dir(inward));
  handle.minimum = 0.0;
  handle.valueBox = true;
  handle.boxAtTip = true;
  return handle;
}

// Shown for the hem forms listed.
std::function<bool(const CommandState&)> hemShownFor(std::initializer_list<const char*> forms) {
  QStringList list;
  for (const char* form : forms) {
    list << QString::fromLatin1(form);
  }
  return [list](const CommandState& s) { return list.contains(hemForm(s)); };
}

} // namespace

CommandDef sheetHemCommand(const CommandContext& context) {
  CommandDef def;
  def.id = QStringLiteral("sheet.hem");
  def.name = QObject::tr("Hem");
  def.icon = QStringLiteral("sheet-hem");
  def.tooltip = QObject::tr("Folds a sheet edge back on itself: flat, open, teardrop, rolled, rope or double");
  def.keywords = {QStringLiteral("sheet metal"), QStringLiteral("fold back"), QStringLiteral("hem"),
                  QStringLiteral("flange")};
  def.featureType = QStringLiteral("sheet_flange");
  def.keyInputs = {QStringLiteral("form")};
  const auto gapShown = [](const CommandState& s) {
    return hemFormIn(s, {"open", "teardrop", "rope", "double"}) ||
           (hemFormIn(s, {"flat"}) && s.checked(QStringLiteral("own_gap")));
  };
  const auto ownRadius = [](const CommandState& s) {
    return hemFormIn(s, {"rolled", "teardrop", "rope", "double"}) && s.checked(QStringLiteral("custom_radius"));
  };
  // Several edges are covered whole (mitcad#7348).
  const auto offsets = [](const CommandState& s) {
    return !severalEdges(s) && s.choice(QStringLiteral("width_type")) == QStringLiteral("offsets");
  };
  const auto middle = [](const CommandState& s) {
    return !severalEdges(s) && s.choice(QStringLiteral("width_type")) == QStringLiteral("middle");
  };
  const auto ownRoot = [middle](const CommandState& s) { return middle(s) && s.checked(QStringLiteral("custom_root")); };
  // The gap at a corner with another hem, of this command or there already.
  const auto cornerShown = [](const CommandState& s) {
    return isFoldedHem(hemForm(s)) &&
           (severalEdges(s) || s.choice(QStringLiteral("width_type")) == QStringLiteral("whole"));
  };
  const auto ownCornerGap = [cornerShown](const CommandState& s) {
    return cornerShown(s) && s.checked(QStringLiteral("custom_gap"));
  };
  // The rules' radius and relief overrides: the radius for the forms whose
  // bends take it, after the sizes.
  QVector<InputDef> overrides = overrideInputs(true);
  InputDef customRadius = overrides.takeFirst();
  InputDef radius = overrides.takeFirst();
  customRadius.withVisible(hemShownFor({"rolled", "teardrop", "rope", "double"}));
  radius.withVisible(ownRadius);
  def.inputs = {
      selectionInput(QStringLiteral("edge"), QObject::tr("Edge"), SelectKind::Edge | SelectKind::Face, 1, 0)
          .withTooltip(QObject::tr("Straight edges or side faces of the sheet; hems on edges that meet are mitered"))
          .withAccepts(takesSheetWalls(context))
          .withOnPick([](const SelectionItem& item, CommandState& state, const CommandContext& model) {
            state.setObject(QStringLiteral("edge_frame"), hemEdgeFrame(item, model));
          }),
      choiceInput(QStringLiteral("form"), QObject::tr("Form"), kHemCommandForms, QStringLiteral("flat"))
          .withTooltip(QObject::tr("How the edge folds back: flat on the face, open with a gap, teardrop, rolled, "
                                   "rope or double")),
      valueInput(QStringLiteral("length"), QObject::tr("Length"), ValueKind::Length, QStringLiteral("10 mm"))
          .withStepMinimum(0.0)
          .withTooltip(QObject::tr("From the plane touching the bend's outer surface to the hem's end"))
          .withVisible([](const CommandState& s) { return !hemFormIn(s, {"rolled"}); })
          .withManipulator(hemLengthHandle),
      checkInput(QStringLiteral("own_gap"), QObject::tr("Own Gap"), false)
          .withTooltip(QObject::tr("Off: a tenth of the sheet's thickness, the smallest gap a flat hem keeps"))
          .withVisible(hemShownFor({"flat"})),
      valueInput(QStringLiteral("gap"), QObject::tr("Gap"), ValueKind::Length, QStringLiteral("1 mm"))
          .withStepMinimum(0.0)
          .withTooltip(QObject::tr("The gap between the hem and the face"))
          .withVisible(gapShown),
      customRadius,
      radius,
      valueInput(QStringLiteral("hem_angle"), QObject::tr("Angle"), ValueKind::Angle, QStringLiteral("270 deg"))
          .withTooltip(QObject::tr("How far the rolled bend turns: more than 180 degrees, less than a full turn"))
          .withVisible(hemShownFor({"rolled"})),
      valueInput(QStringLiteral("setback"), QObject::tr("Setback"), ValueKind::Length, QStringLiteral("1 mm"))
          .withStepMinimum(0.0)
          .withTooltip(QObject::tr("How far the folded-back wall ends short of the hem's first wall"))
          .withVisible(hemShownFor({"double"})),
      flipInput(QStringLiteral("flip"), QObject::tr("Flip")),
      choiceInput(QStringLiteral("position"), QObject::tr("Position"), kHemPositions, QStringLiteral("side_tangent"))
          .withTooltip(QObject::tr("Where the edge ends up: the bend starting at it, or its outer surface "
                                   "on the side plane")),
      choiceInput(QStringLiteral("width_type"), QObject::tr("Width"), kFlangeWidths, QStringLiteral("whole"))
          .withTooltip(QObject::tr("How much of the edge the hem covers"))
          .withVisible([](const CommandState& s) { return !severalEdges(s); }),
      valueInput(QStringLiteral("start"), QObject::tr("Start Offset"), ValueKind::Length, QStringLiteral("0 mm"))
          .withStepMinimum(0.0)
          .withTooltip(QObject::tr("How far the hem starts in from the edge's start"))
          .withVisible(offsets),
      valueInput(QStringLiteral("end"), QObject::tr("End Offset"), ValueKind::Length, QStringLiteral("0 mm"))
          .withStepMinimum(0.0)
          .withTooltip(QObject::tr("How far the hem ends short of the edge's other end"))
          .withVisible(offsets),
      valueInput(QStringLiteral("before"), QObject::tr("Before the Middle"), ValueKind::Length, QStringLiteral("10 mm"))
          .withTooltip(QObject::tr("From the edge's middle towards the end the Start Offset is measured from"))
          .withVisible(middle),
      valueInput(QStringLiteral("after"), QObject::tr("After the Middle"), ValueKind::Length, QStringLiteral("10 mm"))
          .withTooltip(QObject::tr("From the edge's middle towards the other end"))
          .withVisible(middle),
      checkInput(QStringLiteral("custom_root"), QObject::tr("Own Overhang Root"), false)
          .withTooltip(QObject::tr("Off: past the edge's ends the wall is cut back at its root by the relief depth"))
          .withVisible(middle),
      valueInput(QStringLiteral("root"), QObject::tr("Overhang Root"), ValueKind::Length, QStringLiteral("0 mm"))
          .withStepMinimum(0.0)
          .withTooltip(QObject::tr("How far the wall past the edge's ends is cut back; 0: from the bend's end"))
          .withVisible(ownRoot),
      checkInput(QStringLiteral("custom_gap"), QObject::tr("Own Corner Gap"), false)
          .withTooltip(QObject::tr("Off: the gap between two hems at a corner is the sheet's thickness"))
          .withVisible(cornerShown),
      valueInput(QStringLiteral("corner_gap"), QObject::tr("Corner Gap"), ValueKind::Length, QStringLiteral("1 mm"))
          .withStepMinimum(0.0)
          .withTooltip(QObject::tr("The gap between two hems that meet at a corner"))
          .withVisible(ownCornerGap),
      // The side the hem folds to as loaded (only its sign counts; Flip
      // turns it), as Flange's hidden Angle with a hem.
      valueInput(QStringLiteral("angle"), QObject::tr("Angle"), ValueKind::Angle, QStringLiteral("180 deg"))
          .withVisible([](const CommandState&) { return false; }),
  };
  def.inputs += overrides;
  def.enabled = [&context] { return hasSheets(context) && processAllows(context, QStringLiteral("sheet.hem")); };
  def.disabledReason = [&context] { return processReason(context, QStringLiteral("sheet.hem")); };
  def.canEdit = hemPanelHolds;
  def.build = [&context](const CommandState& state, const CommandContext&) {
    Built result;
    const Selection& edges = state.items(QStringLiteral("edge"));
    const SelectionItem item = edges.first();
    QJsonValue boundary;
    QJsonArray further;
    // One edge is one flange along the run its pieces make (addLoadedEnds).
    const bool several = edges.size() > 1;
    bool alongRun = false;
    for (qsizetype i = 0; i < edges.size(); ++i) {
      const QJsonObject pick = sheetPick(edges.at(i), context, result, QStringLiteral("edge"),
                                         loadedBoundary(state, QStringLiteral("edge"), edges.at(i), i));
      if (!result.error.isEmpty()) {
        return result;
      }
      const QJsonValue picked = pick.value(QStringLiteral("boundary"));
      if (!picked.isObject() || !pick.value(QStringLiteral("straight")).toBool()) {
        return Built::failure(QObject::tr("A hem goes only on a straight edge of the sheet."), QStringLiteral("edge"));
      }
      if (edges.at(i).owner != item.owner) {
        return Built::failure(QObject::tr("Select edges of one sheet for one hem."), QStringLiteral("edge"));
      }
      alongRun = !several && wallBoundaries(pick).size() > 1;
      addPicked(pick, several, boundary, further);
    }
    const QString form = hemForm(state);
    if (!further.isEmpty() && !isFoldedHem(form)) {
      return Built::failure(QObject::tr("On several edges a hem is Flat or Open; make a hem of this form for each edge."),
                            QStringLiteral("form"));
    }
    const bool rolled = form == QStringLiteral("rolled");
    QJsonObject hem{{QStringLiteral("form"), form}};
    if (rolled) {
      hem.insert(QStringLiteral("angle"), state.expression(QStringLiteral("hem_angle")));
      if (state.checked(QStringLiteral("custom_radius"))) {
        hem.insert(QStringLiteral("radius"), state.expression(QStringLiteral("radius")));
      }
    } else if (form != QStringLiteral("flat") || state.checked(QStringLiteral("own_gap"))) {
      hem.insert(QStringLiteral("gap"), state.expression(QStringLiteral("gap")));
    }
    if (form == QStringLiteral("double")) {
      hem.insert(QStringLiteral("setback"), state.expression(QStringLiteral("setback")));
    }
    // The length from the plane touching the first bend's outer surface,
    // the angle only the side (reference/sheet-metal.md, "Hem forms of a flange"); a
    // rolled hem has no wall.
    const QJsonValue length =
        rolled ? QJsonValue(QStringLiteral("0 mm")) : QJsonValue(state.expression(QStringLiteral("length")));
    result.def = {{QStringLiteral("type"), QStringLiteral("sheet_flange")},
                  {QStringLiteral("body"), item.owner},
                  {QStringLiteral("boundary"), boundary},
                  {QStringLiteral("angle"), hemAngleOf(state)},
                  {QStringLiteral("length"), QJsonObject{{QStringLiteral("mode"), QStringLiteral("outer_tangent")},
                                                         {QStringLiteral("value"), length}}},
                  {QStringLiteral("position"), state.choice(QStringLiteral("position"))},
                  {QStringLiteral("hem"), hem}};
    if (!further.isEmpty()) {
      result.def.insert(QStringLiteral("boundaries"), further);
    }
    const QString widthType =
        further.isEmpty() ? state.choice(QStringLiteral("width_type")) : QStringLiteral("whole");
    if (isFoldedHem(form) && widthType == QStringLiteral("whole") && state.checked(QStringLiteral("custom_gap"))) {
      result.def.insert(QStringLiteral("corner_gap"), state.expression(QStringLiteral("corner_gap")));
    }
    if (widthType == QStringLiteral("offsets")) {
      result.def.insert(QStringLiteral("offsets"),
                        QJsonObject{{QStringLiteral("start"), state.expression(QStringLiteral("start"))},
                                    {QStringLiteral("end"), state.expression(QStringLiteral("end"))}});
    } else if (widthType == QStringLiteral("middle")) {
      QJsonObject width{{QStringLiteral("type"), QStringLiteral("middle")},
                        {QStringLiteral("before"), state.expression(QStringLiteral("before"))},
                        {QStringLiteral("after"), state.expression(QStringLiteral("after"))}};
      if (state.checked(QStringLiteral("custom_root"))) {
        width.insert(QStringLiteral("root"), state.expression(QStringLiteral("root")));
      }
      result.def.insert(QStringLiteral("width"), width);
    }
    addOverrides(result.def, state);
    addLoadedEnds(result.def, state, alongRun);
    // A flat, open or rolled hem sets its bends' radius itself.
    if (!hemTakesFlangeRadius(form)) {
      result.def.remove(QStringLiteral("radius"));
    }
    return result;
  };
  // The walls loaded by the names the body has for them there (mitcad#7820),
  // and the length handle's plane on the first.
  def.rolledBack = [name = def.name](CommandState& state, const CommandContext& model) {
    if (findLoadedWalls(state, QStringLiteral("edge"), model, name)) {
      const SelectionItem wall = std::as_const(state).items(QStringLiteral("edge")).first();
      state.setObject(QStringLiteral("edge_frame"), hemEdgeFrame(wall, model));
    }
  };
  def.load = [](const QJsonObject& feature, CommandState& state, const CommandContext& model) {
    const QJsonArray boundaries = featureBoundaries(feature);
    Selection edges;
    for (const QJsonValue boundary : boundaries) {
      edges.append(wallFace(str(feature, "body"), boundary.toObject()));
    }
    state.setItems(QStringLiteral("edge"), edges);
    keepLoadedBoundaries(state, QStringLiteral("edge"), boundaries);
    state.setObject(QStringLiteral("edge_frame"), hemEdgeFrame(edges.first(), model));
    if (feature.contains(QStringLiteral("corner_gap"))) {
      state.setChecked(QStringLiteral("custom_gap"), true);
      loadValue(state, QStringLiteral("corner_gap"), feature.value(QStringLiteral("corner_gap")), feature, model);
    }
    loadAngle(feature, state, model);
    const QJsonObject hem = feature.value(QStringLiteral("hem")).toObject();
    const QString form = str(hem, "form");
    state.setChoice(QStringLiteral("form"), form);
    if (form != QStringLiteral("rolled")) {
      const QJsonObject length = feature.value(QStringLiteral("length")).toObject();
      loadValue(state, QStringLiteral("length"), length.value(QStringLiteral("value")), feature, model);
    }
    if (hem.contains(QStringLiteral("gap"))) {
      state.setChecked(QStringLiteral("own_gap"), true);
      loadValue(state, QStringLiteral("gap"), hem.value(QStringLiteral("gap")), feature, model);
    }
    if (hem.contains(QStringLiteral("setback"))) {
      loadValue(state, QStringLiteral("setback"), hem.value(QStringLiteral("setback")), feature, model);
    }
    if (hem.contains(QStringLiteral("angle"))) {
      loadValue(state, QStringLiteral("hem_angle"), hem.value(QStringLiteral("angle")), feature, model);
    }
    state.setChoice(QStringLiteral("position"),
                    feature.value(QStringLiteral("position")).toString(QStringLiteral("side_tangent")));
    const QJsonObject offsets = feature.value(QStringLiteral("offsets")).toObject();
    const QJsonObject width = feature.value(QStringLiteral("width")).toObject();
    if (!offsets.isEmpty()) {
      state.setChoice(QStringLiteral("width_type"), QStringLiteral("offsets"));
      loadValue(state, QStringLiteral("start"), offsets.value(QStringLiteral("start")), feature, model);
      loadValue(state, QStringLiteral("end"), offsets.value(QStringLiteral("end")), feature, model);
    } else if (!width.isEmpty()) {
      state.setChoice(QStringLiteral("width_type"), QStringLiteral("middle"));
      loadValue(state, QStringLiteral("before"), width.value(QStringLiteral("before")), feature, model);
      loadValue(state, QStringLiteral("after"), width.value(QStringLiteral("after")), feature, model);
      if (width.contains(QStringLiteral("root"))) {
        state.setChecked(QStringLiteral("custom_root"), true);
        loadValue(state, QStringLiteral("root"), width.value(QStringLiteral("root")), feature, model);
      }
    }
    loadOverrides(feature, state, model);
    keepLoadedEnds(feature, state);
    // A rolled hem's own radius in place of the flange's.
    if (hem.contains(QStringLiteral("radius"))) {
      state.setChecked(QStringLiteral("custom_radius"), true);
      loadValue(state, QStringLiteral("radius"), hem.value(QStringLiteral("radius")), feature, model);
    }
  };
  def.describe = [](const CommandState& state, const CommandContext&) {
    const QString flipped = state.checked(QStringLiteral("flip")) ? QStringLiteral(" flipped") : QString();
    const QString form = hemForm(state);
    if (form == QStringLiteral("rolled")) {
      return QStringLiteral("Added rolled hem, angle %1%2").arg(text(state, "hem_angle"), flipped);
    }
    const QString gap = form == QStringLiteral("flat") && !state.checked(QStringLiteral("own_gap"))
                            ? QStringLiteral("a tenth of the thickness")
                            : text(state, "gap");
    const QString setback =
        form == QStringLiteral("double") ? QStringLiteral(", setback %1").arg(text(state, "setback")) : QString();
    const QString edges = severalEdges(state)
                              ? QStringLiteral(" on %1 edges").arg(state.items(QStringLiteral("edge")).size())
                              : QString();
    return QStringLiteral("Added %1 hem, length %2, gap %3%4%5%6")
        .arg(form, text(state, "length"), gap, setback, edges, flipped);
  };
  return def;
}

// ---------------------------------------------------------------------------
// Convert to Sheet Metal (mitcad#1949; the model's `sheet_convert`,
// mitcad#461): a solid's faces become a sheet, bent at the picked edges and
// ripped at its other corners.

namespace {

// How the faces meet at a rip (the model's `miter`): on the plane between
// them, or the earlier or the later face (in the order the bends reach
// them) running past the other.
const Choices kConvertMiters = {{QStringLiteral("bisect"), QStringLiteral("Bisect")},
                                {QStringLiteral("earlier_runs_past"), QStringLiteral("Earlier Face Runs Past")},
                                {QStringLiteral("later_runs_past"), QStringLiteral("Later Face Runs Past")}};

// How a curved face is laid flat (the model's `development`, mitcad#2442):
// exactly, or approximately by triangulation (a transition's faces).
const Choices kConvertDevelopments = {{QStringLiteral("exact"), QStringLiteral("Exact")},
                                      {QStringLiteral("triangulated"), QStringLiteral("Approximate")}};
// Their labels for the catalogues: the panel translates them in the
// context Choice (choiceLabel, framework/CommandPanel.cpp).
[[maybe_unused]] constexpr const char* kConvertDevelopmentLabels[] = {QT_TRANSLATE_NOOP("Choice", "Exact"),
                                                                       QT_TRANSLATE_NOOP("Choice", "Approximate")};

// The diameter a countersunk hole through the sheet is developed at (the
// model's `countersinks`, mitcad#4088).
const Choices kConvertCountersinks = {{QStringLiteral("smallest"), QStringLiteral("Smallest Diameter")},
                                      {QStringLiteral("largest"), QStringLiteral("Largest Diameter")}};
[[maybe_unused]] constexpr const char* kConvertCountersinkLabels[] = {
    QT_TRANSLATE_NOOP("Choice", "Smallest Diameter"), QT_TRANSLATE_NOOP("Choice", "Largest Diameter")};

// The picked edges' names, all on `body`; false (with `built` failed on
// `input`) for an edge of another body.
bool edgeNames(const Selection& picked, const QString& body, const QString& input, QJsonArray& names,
               Built& built) {
  for (const SelectionItem& item : picked) {
    if (item.owner != body) {
      built = Built::failure(QObject::tr("Select edges of the body the face is on."), input);
      return false;
    }
    names.append(item.name);
  }
  return true;
}

Selection edgeItems(const QString& body, const QJsonArray& names) {
  Selection items;
  for (const QJsonValue& name : names) {
    items.append(SelectionItem{SelectKind::Edge, body, name.toString(), QStringLiteral("line")});
  }
  return items;
}

} // namespace

CommandDef sheetConvertCommand(const CommandContext& context) {
  CommandDef def;
  def.id = QStringLiteral("sheet.convert");
  def.name = QObject::tr("Convert to Sheet Metal");
  def.icon = QStringLiteral("sheet-convert");
  def.tooltip = QObject::tr("Makes a solid a sheet, bent at the picked edges, ripped elsewhere");

  def.keywords = {QStringLiteral("sheet metal"), QStringLiteral("convert"), QStringLiteral("rip"),
                  QStringLiteral("tray")};
  def.featureType = QStringLiteral("sheet_convert");
  const auto own = [](const CommandState& s) { return s.choice(QStringLiteral("rules")) == QStringLiteral("new"); };
  const auto ownGap = [](const CommandState& s) { return s.checked(QStringLiteral("custom_gap")); };
  // Faces laid flat approximately, by triangulation (mitcad#2442).
  const auto approximate = [](const CommandState& s) {
    return s.choice(QStringLiteral("development")) == QStringLiteral("triangulated");
  };
  const auto exact = [approximate](const CommandState& s) { return !approximate(s); };
  def.inputs = {
      selectionInput(QStringLiteral("face"), QObject::tr("Face"), SelectKind::Face, 1, 1)
          .withoutMeshes()
          .withTooltip(QObject::tr("The face that stays where it is: flat, a cylinder or a cone; the material lies behind it")),
      choiceInput(QStringLiteral("development"), QObject::tr("Development"), kConvertDevelopments,
                  QStringLiteral("exact"))
          .withTooltip(QObject::tr("Exact: without stretching. Approximate: other curved faces, by triangulation")),
      selectionInput(QStringLiteral("faces"), QObject::tr("Further Faces"), SelectKind::Face, 0, 0)
          .withoutMeshes()
          .withTooltip(QObject::tr("Faces laid flat with the Face, each joined to the next along an edge"))
          .withVisible(approximate)
          .withActiveAfterPreselection(), // after a face selected before (mitcad#3168)
      valueInput(QStringLiteral("triangles"), QObject::tr("Triangles"), ValueKind::Unitless, QStringLiteral("64"))
          .withStepMinimum(2)
          .withTooltip(QObject::tr("How many triangles the faces are laid flat in: more, closer to the faces"))
          .withVisible(approximate),
      selectionInput(QStringLiteral("bends"), QObject::tr("Bend Edges"), SelectKind::Edge, 0, 0)
          .withoutMeshes()
          .withTooltip(QObject::tr("Sharp edges between flat faces where the sheet bends; none: a plate, or the "
                                   "body's own round bends"))
          .withVisible(exact)
          .withActiveAfterPreselection(), // after a face selected before (mitcad#3168)
      selectionInput(QStringLiteral("rips"), QObject::tr("Rip Edges"), SelectKind::Edge, 0, 0)
          .withoutMeshes()
          .withTooltip(QObject::tr("Edges between converted faces to cut open; every other such edge is a rip "
                                   "anyway"))
          .withVisible(exact),
      choiceInput(QStringLiteral("miter"), QObject::tr("Miter"), kConvertMiters, QStringLiteral("bisect"))
          .withTooltip(QObject::tr("Where two faces meet at a rip: cut on the plane between them, or one runs past"))
          .withVisible(exact),
      checkInput(QStringLiteral("custom_gap"), QObject::tr("Own Corner Gap"), false)
          .withTooltip(QObject::tr("Off: the gap between the faces at a rip is the sheet's thickness")),
      valueInput(QStringLiteral("corner_gap"), QObject::tr("Corner Gap"), ValueKind::Length, QStringLiteral("1 mm"))
          .withStepMinimum(0.0)
          .withTooltip(QObject::tr("The gap between two faces at a rip, or at the seam of a closed curved face"))
          .withVisible(ownGap),
      choiceInput(QStringLiteral("countersinks"), QObject::tr("Countersinks"), kConvertCountersinks,
                  QStringLiteral("smallest"))
          .withTooltip(QObject::tr("The diameter a countersunk hole through the sheet is cut at"))
          .withVisible(exact),
      // The library rules of the converted body's material come first.
      rulesInput(context, QStringLiteral("face")),
      editingInput(),
  };
  def.inputs += ruleInputs(own, false);
  def.inputs += overrideInputs(false);
  def.enabled = [&context] { return hasBodies(context); };
  def.init = startRules;
  def.build = [](const CommandState& state, const CommandContext& model) {
    Built result;
    const Selection& faces = state.items(QStringLiteral("face"));
    if (faces.isEmpty()) {
      return Built::failure(QObject::tr("Select the face that stays where it is."), QStringLiteral("face"));
    }
    const SelectionItem fixed = faces.first();
    const bool triangulated = state.choice(QStringLiteral("development")) == QStringLiteral("triangulated");
    QJsonArray bends;
    QJsonArray rips;
    QJsonArray further;
    if (triangulated) {
      for (const SelectionItem& item : state.items(QStringLiteral("faces"))) {
        if (item.owner != fixed.owner) {
          return Built::failure(QObject::tr("Select faces of the body the face is on."), QStringLiteral("faces"));
        }
        further.append(item.name);
      }
    } else if (!edgeNames(state.items(QStringLiteral("bends")), fixed.owner, QStringLiteral("bends"), bends, result) ||
               !edgeNames(state.items(QStringLiteral("rips")), fixed.owner, QStringLiteral("rips"), rips, result)) {
      return result;
    }
    result.def = {{QStringLiteral("type"), QStringLiteral("sheet_convert")},
                  {QStringLiteral("rules"), rulesValue(state, model)},
                  {QStringLiteral("body"), fixed.owner},
                  {QStringLiteral("face"), fixed.name}};
    if (!bends.isEmpty()) {
      result.def.insert(QStringLiteral("bends"), bends);
    }
    if (!rips.isEmpty()) {
      result.def.insert(QStringLiteral("rips"), rips);
    }
    if (!triangulated && state.choice(QStringLiteral("miter")) != QStringLiteral("bisect")) {
      result.def.insert(QStringLiteral("miter"), state.choice(QStringLiteral("miter")));
    }
    if (triangulated) {
      result.def.insert(QStringLiteral("development"), QStringLiteral("triangulated"));
      result.def.insert(QStringLiteral("triangles"), state.expression(QStringLiteral("triangles")));
      if (!further.isEmpty()) {
        result.def.insert(QStringLiteral("faces"), further);
      }
    }
    if (state.checked(QStringLiteral("custom_gap"))) {
      result.def.insert(QStringLiteral("corner_gap"), state.expression(QStringLiteral("corner_gap")));
    }
    if (!triangulated && state.choice(QStringLiteral("countersinks")) == QStringLiteral("largest")) {
      result.def.insert(QStringLiteral("countersinks"), QStringLiteral("largest"));
    }
    addOverrides(result.def, state);
    return result;
  };
  def.load = [](const QJsonObject& feature, CommandState& state, const CommandContext& model) {
    const QString body = str(feature, "body");
    state.setChoice(QStringLiteral("countersinks"),
                    feature.value(QStringLiteral("countersinks")).toString(QStringLiteral("smallest")));
    state.setItems(QStringLiteral("face"), {face(body, str(feature, "face"))});
    state.setItems(QStringLiteral("bends"), edgeItems(body, feature.value(QStringLiteral("bends")).toArray()));
    state.setItems(QStringLiteral("rips"), edgeItems(body, feature.value(QStringLiteral("rips")).toArray()));
    state.setChoice(QStringLiteral("development"),
                    feature.value(QStringLiteral("development")).toString(QStringLiteral("exact")));
    Selection further;
    for (const QJsonValue& name : feature.value(QStringLiteral("faces")).toArray()) {
      further.append(face(body, name.toString()));
    }
    state.setItems(QStringLiteral("faces"), further);
    loadCount(state, QStringLiteral("triangles"), feature.value(QStringLiteral("triangles")), feature, model);
    state.setChoice(QStringLiteral("rules"), str(feature, "rules"));
    state.setChecked(QStringLiteral("editing"), true);
    state.setChoice(QStringLiteral("miter"), feature.value(QStringLiteral("miter")).toString(QStringLiteral("bisect")));
    if (feature.contains(QStringLiteral("corner_gap"))) {
      state.setChecked(QStringLiteral("custom_gap"), true);
      loadValue(state, QStringLiteral("corner_gap"), feature.value(QStringLiteral("corner_gap")), feature, model);
    }
    loadOverrides(feature, state, model);
  };
  def.describe = [](const CommandState& state, const CommandContext&) {
    if (state.choice(QStringLiteral("development")) == QStringLiteral("triangulated")) {
      return QStringLiteral("Converted to sheet metal by triangulation: %1 face(s), %2 triangles")
          .arg(state.items(QStringLiteral("faces")).size() + 1)
          .arg(state.expression(QStringLiteral("triangles")));
    }
    return QStringLiteral("Converted to sheet metal: %1 bend edge(s), %2 rip edge(s) picked")
        .arg(state.items(QStringLiteral("bends")).size())
        .arg(state.items(QStringLiteral("rips")).size());
  };
  return def;
}

// ---------------------------------------------------------------------------
// Bend

CommandDef sheetBendCommand(const CommandContext& context) {
  CommandDef def;
  def.id = QStringLiteral("sheet.bend");
  def.name = QObject::tr("Bend");
  def.icon = QStringLiteral("sheet-bend");
  def.tooltip = QObject::tr("Bends between two flat faces: at their common seam, or joining two placed sheets");
  def.keywords = {QStringLiteral("sheet metal"), QStringLiteral("join")};
  def.featureType = QStringLiteral("sheet_bend");
  const auto sheetPart = [isWall = takesSheetWalls(context)](const SelectionItem& item) {
    return isPanelFace(item) || isWall(item);
  };
  const auto isDouble = [](const CommandState& s) { return s.choice(QStringLiteral("mode")) == QStringLiteral("double"); };
  def.inputs = {
      selectionInput(QStringLiteral("stationary"), QObject::tr("Fixed"), SelectKind::Face | SelectKind::Edge, 1, 1)
          .withTooltip(QObject::tr("The flat face that stays, or its edge at the bend"))
          .withAccepts(sheetPart),
      selectionInput(QStringLiteral("moving"), QObject::tr("Moving"), SelectKind::Face | SelectKind::Edge, 1, 1)
          .withTooltip(QObject::tr("The flat face that turns, or its edge at the bend"))
          .withAccepts(sheetPart),
      // mitcad#288: a double bend joins two parallel faces of two sheets
      // by a jog (port mode `double`, reference/sheet-metal.md "Folded sheet features").
      choiceInput(QStringLiteral("mode"), QObject::tr("Bend Type"),
                  {{QStringLiteral("bend"), QStringLiteral("Bend")},
                   {QStringLiteral("double"), QStringLiteral("Double Bend")}},
                  QStringLiteral("bend"))
          .withTooltip(QObject::tr("One bend, or two opposite bends joining parallel faces of two sheets")),
      choiceInput(QStringLiteral("fixed"), QObject::tr("Whole Face"),
                  {{QStringLiteral("stationary"), QStringLiteral("Fixed")},
                   {QStringLiteral("moving"), QStringLiteral("Moving")}},
                  QStringLiteral("stationary"))
          .withTooltip(QObject::tr("The edge the double bend starts from: its face keeps all its material, the "
                                   "other face is cut back"))
          .withVisible(isDouble),
      // The double bend's shape (mitcad#3125): the typed angle, or one the
      // shape gives.
      choiceInput(QStringLiteral("double_shape"), QObject::tr("Shape"), kDoubleBendShapes, QStringLiteral("angle"))
          .withTooltip(QObject::tr("Fix Edges keeps both faces whole; Full Radius joins them by two bends alone"))
          .withVisible(isDouble),
      // Edges of different lengths along the bend (mitcad#3266): the
      // shorter face extended to the longer edge.
      choiceInput(QStringLiteral("extend"), QObject::tr("Extend"), kDoubleBendExtends, QStringLiteral("none"))
          .withTooltip(QObject::tr("Extends the shorter face when the two edges have different lengths"))
          .withVisible(isDouble),
      angleInput().withVisible([isDouble](const CommandState& s) {
        return !isDouble(s) || s.choice(QStringLiteral("double_shape")) == QStringLiteral("angle");
      }),
      // A double bend turns towards the other face: its sign is not entered.
      flipInput(QStringLiteral("flip"), QObject::tr("Flip"))
          .withVisible([isDouble](const CommandState& s) { return !isDouble(s); }),
  };
  def.inputs += overrideInputs(true);
  def.enabled = [&context] { return hasSheets(context); };
  def.build = [&context](const CommandState& state, const CommandContext&) {
    Built result;
    const SelectionItem fixed = state.items(QStringLiteral("stationary")).first();
    const SelectionItem moving = state.items(QStringLiteral("moving")).first();
    const bool twin = state.choice(QStringLiteral("mode")) == QStringLiteral("double");
    QJsonValue stationaryRef;
    QJsonValue movingRef;
    if (twin && fixed.owner == moving.owner) {
      return Built::failure(QObject::tr("A double bend joins two sheets: select an edge of each."),
                            QStringLiteral("moving"));
    }
    if (isPanelFace(fixed) && isPanelFace(moving)) {
      // Two panels of one sheet: the seam they share.
      if (fixed.owner != moving.owner) {
        return Built::failure(QObject::tr("Faces of two sheets: select their edges at the bend."), QStringLiteral("moving"));
      }
      const QJsonObject a = pickedPanel(fixed, context, result, QStringLiteral("stationary"));
      const QJsonObject b = pickedPanel(moving, context, result, QStringLiteral("moving"));
      if (!result.error.isEmpty()) {
        return result;
      }
      try {
        const QJsonObject seam = context.queryObject({{QStringLiteral("query"), QStringLiteral("sheet_seam")},
                                                      {QStringLiteral("body"), fixed.owner},
                                                      {QStringLiteral("stationary"), a},
                                                      {QStringLiteral("moving"), b}});
        stationaryRef = seam.value(QStringLiteral("stationary"));
        movingRef = seam.value(QStringLiteral("moving"));
      } catch (const std::exception& error) {
        return Built::failure(mitcad::modelMessage(mitcad::userText(QString::fromUtf8(error.what()))), QStringLiteral("moving"));
      }
    } else {
      // A wall the edit loaded is the boundary stored, not another piece of
      // the side it lies on (mitcad#7820).
      const auto boundaryOf = [&](const SelectionItem& item, const QString& input) {
        return sheetPick(item, context, result, input, loadedBoundary(state, input, item, 0))
            .value(QStringLiteral("boundary"));
      };
      stationaryRef = boundaryOf(fixed, QStringLiteral("stationary"));
      movingRef = boundaryOf(moving, QStringLiteral("moving"));
      if (!result.error.isEmpty()) {
        return result;
      }
      if (!stationaryRef.isObject() || !movingRef.isObject()) {
        return Built::failure(QObject::tr("Select two flat faces of a sheet, or an edge of each at the bend."),
                              QStringLiteral("moving"));
      }
    }
    result.def = {{QStringLiteral("type"), QStringLiteral("sheet_bend")},
                  {QStringLiteral("body"), fixed.owner},
                  {QStringLiteral("stationary"), stationaryRef},
                  {QStringLiteral("moving"), movingRef},
                  {QStringLiteral("angle"), twin ? QJsonValue(state.expression(QStringLiteral("angle"))) : angleOf(state)}};
    if (moving.owner != fixed.owner) {
      result.def.insert(QStringLiteral("moving_body"), moving.owner);
    }
    if (twin) {
      result.def.insert(QStringLiteral("port_mode"), QStringLiteral("double"));
      result.def.insert(QStringLiteral("fixed"), state.choice(QStringLiteral("fixed")));
      if (state.choice(QStringLiteral("double_shape")) != QStringLiteral("angle")) {
        result.def.insert(QStringLiteral("shape"), state.choice(QStringLiteral("double_shape")));
      }
      if (state.choice(QStringLiteral("extend")) != QStringLiteral("none")) {
        result.def.insert(QStringLiteral("extend"), state.choice(QStringLiteral("extend")));
      }
    }
    addOverrides(result.def, state);
    return result;
  };
  // A virtual sharp's panels, or the walls, found where the feature finds
  // them (mitcad#5908, mitcad#7820).
  def.rolledBack = [panels = panelsRolledBack(def.name),
                    walls = wallsRolledBack(def.name, {QStringLiteral("stationary"), QStringLiteral("moving")})](
                       CommandState& state, const CommandContext& model) {
    panels(state, model);
    walls(state, model);
  };
  def.load = [](const QJsonObject& feature, CommandState& state, const CommandContext& model) {
    const QString body = str(feature, "body");
    const bool twin = str(feature, "port_mode") == QStringLiteral("double");
    state.setChoice(QStringLiteral("mode"), twin ? QStringLiteral("double") : QStringLiteral("bend"));
    state.setChoice(QStringLiteral("fixed"), feature.value(QStringLiteral("fixed")).toString(QStringLiteral("stationary")));
    state.setChoice(QStringLiteral("double_shape"), feature.value(QStringLiteral("shape")).toString(QStringLiteral("angle")));
    state.setChoice(QStringLiteral("extend"), feature.value(QStringLiteral("extend")).toString(QStringLiteral("none")));
    const QString movingBody = feature.value(QStringLiteral("moving_body")).toString(body);
    const QJsonObject fixed = feature.value(QStringLiteral("stationary")).toObject();
    const QJsonObject moving = feature.value(QStringLiteral("moving")).toObject();
    if (str(feature, "port_mode") == QStringLiteral("virtual_sharp")) {
      // A coplanar seam has no wall: its panels' faces stand for it.
      loadPanel(state, QStringLiteral("stationary"), body, fixed.value(QStringLiteral("panel")).toObject(), model);
      loadPanel(state, QStringLiteral("moving"), movingBody, moving.value(QStringLiteral("panel")).toObject(), model);
    } else {
      state.setItems(QStringLiteral("stationary"), {wallFace(body, fixed)});
      state.setItems(QStringLiteral("moving"), {wallFace(movingBody, moving)});
      keepLoadedBoundaries(state, QStringLiteral("stationary"), QJsonArray{fixed});
      keepLoadedBoundaries(state, QStringLiteral("moving"), QJsonArray{moving});
    }
    loadAngle(feature, state, model);
    loadOverrides(feature, state, model);
  };
  def.describe = [](const CommandState& state, const CommandContext&) {
    if (state.choice(QStringLiteral("mode")) == QStringLiteral("double")) {
      const QString shape = state.choice(QStringLiteral("double_shape"));
      // (mitcad#3266: the Extend chosen, after the rest.)
      const QString extend = state.choice(QStringLiteral("extend"));
      const QString extended =
          extend == QStringLiteral("none") ? QString() : QStringLiteral(", extended %1").arg(extend);
      if (shape != QStringLiteral("angle")) {
        return QStringLiteral("Added double bend, %1, %2 face whole%3")
            .arg(shape, state.choice(QStringLiteral("fixed")), extended);
      }
      return QStringLiteral("Added double bend, angle %1, %2 face whole%3")
          .arg(text(state, "angle"), state.choice(QStringLiteral("fixed")), extended);
    }
    return QStringLiteral("Added bend, angle %1%2")
        .arg(text(state, "angle"), state.checked(QStringLiteral("flip")) ? QStringLiteral(" flipped") : QString());
  };
  return def;
}

// ---------------------------------------------------------------------------
// Fold

namespace {

// Whether the picked Bend Line is curved (mitcad#6787): it has an arc. The
// fold is then a sharp crease of board, which has no bend's position, radius
// or relief.
bool foldLineIsCurved(const CommandState& state) {
  const Selection line = state.items(QStringLiteral("line"));
  return std::any_of(line.cbegin(), line.cend(),
                     [](const SelectionItem& item) { return item.geometry == QStringLiteral("arc"); });
}

// The input shown for a straight Bend Line only.
InputDef forStraightFold(InputDef input) {
  const std::function<bool(const CommandState&)> shown = input.visible;
  return input.withVisible(
      [shown](const CommandState& state) { return !foldLineIsCurved(state) && (!shown || shown(state)); });
}

} // namespace

CommandDef sheetFoldCommand(const CommandContext& context) {
  CommandDef def;
  def.id = QStringLiteral("sheet.fold");
  def.name = QObject::tr("Fold");
  def.icon = QStringLiteral("sheet-fold");
  def.tooltip = QObject::tr("Bends a flat face along a sketch line on it");
  def.keywords = {QStringLiteral("sheet metal"), QStringLiteral("bend line"), QStringLiteral("curved fold"),
                  QStringLiteral("crease")};
  def.featureType = QStringLiteral("sheet_fold");
  def.inputs = {
      selectionInput(QStringLiteral("face"), QObject::tr("Face"), SelectKind::Face, 1, 1)
          .withTooltip(QObject::tr("The flat face of the sheet to fold"))
          .withAccepts(isPanelFace),
      // Several for a line of straight parts and arcs (mitcad#6787).
      selectionInput(QStringLiteral("line"), QObject::tr("Bend Line"), SelectKind::SketchCurve, 1, 0)
          .withTooltip(QObject::tr("A sketch line on the face; on board also a smooth chain of lines and arcs"))
          .withAccepts([](const SelectionItem& item) {
            return isLine(item) || item.geometry == QStringLiteral("arc");
          })
          .withRefusedHint([](const SelectionItem& item, const CommandState&) {
            return item.kind == SelectKind::SketchCurve
                       ? QObject::tr("A bend line is made of straight lines and arcs, open at both ends.")
                       : QString();
          }),
      choiceInput(QStringLiteral("stationary_side"), QObject::tr("Fixed Side"),
                  {{QStringLiteral("left"), QStringLiteral("Left of the Line")},
                   {QStringLiteral("right"), QStringLiteral("Right of the Line")}},
                  QStringLiteral("left"))
          .withTooltip(QObject::tr("The side of the line, seen along its direction, that stays; the other side folds")),
      angleInput(),
      flipInput(QStringLiteral("flip"), QObject::tr("Flip")),
      forStraightFold(
          choiceInput(QStringLiteral("position"), QObject::tr("Position"), kPositions, QStringLiteral("bend_line"))
              .withTooltip(QObject::tr("Where the bend lies against the line; At Edge: it starts there; Bend End: it ends there"))),
  };
  for (const InputDef& input : overrideInputs(true)) {
    def.inputs << forStraightFold(input);
  }
  def.enabled = [&context] { return hasSheets(context); };
  def.build = [&context](const CommandState& state, const CommandContext&) {
    Built result;
    const SelectionItem face = state.items(QStringLiteral("face")).first();
    const QJsonObject panel = pickedPanel(face, context, result, QStringLiteral("face"));
    if (!result.error.isEmpty()) {
      return result;
    }
    const Selection picked = state.items(QStringLiteral("line"));
    const SelectionItem line = picked.first();
    // The further curves of a bend line of several (mitcad#6787).
    QJsonArray chain;
    for (const SelectionItem& item : picked.mid(1)) {
      if (item.owner != line.owner) {
        return Built::failure(QObject::tr("Select lines and arcs of one sketch."), QStringLiteral("line"));
      }
      chain.append(item.name);
    }
    result.def = {{QStringLiteral("type"), QStringLiteral("sheet_fold")},
                  {QStringLiteral("body"), face.owner},
                  {QStringLiteral("panel"), panel},
                  {QStringLiteral("line"), QJsonObject{{QStringLiteral("sketch"), line.owner}, {QStringLiteral("curve"), line.name}}},
                  {QStringLiteral("stationary_side"), state.choice(QStringLiteral("stationary_side"))},
                  {QStringLiteral("angle"), angleOf(state)}};
    if (!chain.isEmpty()) {
      result.def.insert(QStringLiteral("chain"), chain);
    }
    if (!foldLineIsCurved(state)) {
      result.def.insert(QStringLiteral("position"), state.choice(QStringLiteral("position")));
      addOverrides(result.def, state);
    }
    return result;
  };
  // Its panel found where the feature finds it (mitcad#5908).
  def.rolledBack = panelsRolledBack(def.name);
  def.load = [](const QJsonObject& feature, CommandState& state, const CommandContext& model) {
    loadPanel(state, QStringLiteral("face"), str(feature, "body"), feature.value(QStringLiteral("panel")).toObject(), model);
    const QJsonObject line = feature.value(QStringLiteral("line")).toObject();
    // With what each curve is: an arc makes it a curved fold (mitcad#6787).
    Selection curves{itemOf(line, model)};
    for (const QJsonValue& curve : feature.value(QStringLiteral("chain")).toArray()) {
      curves.append(itemOf(QJsonObject{{QStringLiteral("sketch"), str(line, "sketch")}, {QStringLiteral("curve"), curve}}, model));
    }
    state.setItems(QStringLiteral("line"), curves);
    state.setChoice(QStringLiteral("stationary_side"), str(feature, "stationary_side"));
    state.setChoice(QStringLiteral("position"), feature.value(QStringLiteral("position")).toString(QStringLiteral("bend_line")));
    loadAngle(feature, state, model);
    loadOverrides(feature, state, model);
  };
  // A kerf bend is Kerf Bend's to edit (mitcad#1939, SheetProcessCommands.cpp).
  def.canEdit = [](const QJsonObject& feature) {
    return feature.value(QStringLiteral("allowance")).toObject().value(QStringLiteral("type")).toString() !=
           QStringLiteral("kerf_bend");
  };
  def.describe = [](const CommandState& state, const CommandContext&) {
    return QStringLiteral("Added %1, angle %2, %3 side fixed")
        .arg(foldLineIsCurved(state) ? QStringLiteral("fold along a curved line") : QStringLiteral("fold"),
             text(state, "angle"), state.choice(QStringLiteral("stationary_side")));
  };
  return def;
}

// ---------------------------------------------------------------------------
// Jog (mitcad#7240, app/command-notes/jog.md): a step along a bend line, two
// of the Fold's bends in opposite directions with a flat wall between them.

namespace {

// Between which surfaces the Offset is measured (the model's `measure`).
const Choices kJogMeasures = {{QStringLiteral("outside"), QStringLiteral("Outside")},
                              {QStringLiteral("inside"), QStringLiteral("Inside")},
                              {QStringLiteral("overall"), QStringLiteral("Overall")}};
[[maybe_unused]] constexpr const char* kJogMeasureLabels[] = {QT_TRANSLATE_NOOP("Choice", "Overall")};

// The allowances the panel gives the step's bends in place of the rules'.
bool isJogAllowance(const QString& type) {
  return type == QStringLiteral("k_factor") || type == QStringLiteral("bend_allowance") ||
         type == QStringLiteral("bend_deduction");
}

// Those, and a feature's own of another kind (a script's crease table) as it
// was loaded.
Choices jogAllowances(const CommandState& state) {
  const QString loaded = str(state.object(QStringLiteral("own_allowance")), "type");
  Choices choices;
  for (const auto& choice : kAllowances) {
    if (isJogAllowance(choice.first) || choice.first == loaded) {
      choices.append({choice.first, QCoreApplication::translate("Choice", choice.second.toUtf8().constData())});
    }
  }
  return choices;
}

// The least offset the step's bends fit in, as the last preview said it
// (`flange_sizes.least_offset`); empty while the offset fits.
const QString kLeastOffset = QStringLiteral("least_offset");

QString leastOffset(const CommandState& state) {
  const QJsonValue least = state.object(kLeastOffset).value(QStringLiteral("mm"));
  return least.isDouble() ? QString::number(least.toDouble(), 'g', 12) + QStringLiteral(" mm") : QString();
}

// Keeps it; true when it changed, so that the panel shows the offer or
// takes it away.
bool keepLeastOffset(QJsonObject& report, CommandState& state) {
  const QJsonValue least =
      report.value(QStringLiteral("flange_sizes")).toObject().value(QStringLiteral("least_offset"));
  const QJsonObject kept = least.isDouble() ? QJsonObject{{QStringLiteral("mm"), least}} : QJsonObject();
  const bool changed = kept != state.object(kLeastOffset);
  state.setObject(kLeastOffset, kept);
  return changed;
}

InputNote leastOffsetNote(const CommandState& state) {
  InputNote note;
  const QString least = leastOffset(state);
  if (!least.isEmpty()) {
    note.actions = {QObject::tr("Use %1").arg(least)};
  }
  return note;
}

InputNote jogFigureNote(const CommandState& state) {
  InputNote note;
  note.figure = jogFigure(state.choice(QStringLiteral("measure")));
  return note;
}

QVector<InputDef> jogAllowanceInputs() {
  const auto own = [](const CommandState& s) { return s.checked(QStringLiteral("custom_allowance")); };
  const auto ofType = [own](const char* type) {
    return [own, type](const CommandState& s) {
      return own(s) && s.choice(QStringLiteral("allowance_type")) == QLatin1String(type);
    };
  };
  return {
      checkInput(QStringLiteral("custom_allowance"), QObject::tr("Own Allowance"), false)
          .withTooltip(QObject::tr("Off: the rules' allowance")),
      choiceInput(QStringLiteral("allowance_type"), QObject::tr("Allowance"), kAllowances, QStringLiteral("k_factor"))
          .withChoices(jogAllowances)
          .withTooltip(QObject::tr("How a fold's flat length is worked out"))
          .withVisible(own),
      valueInput(QStringLiteral("k_factor"), QObject::tr("K-Factor"), ValueKind::Unitless, QStringLiteral("0.44"))
          .withTooltip(QObject::tr("Where the neutral surface lies in the thickness, from 0 inside to 1 outside"))
          .withVisible(ofType("k_factor")),
      valueInput(QStringLiteral("bend_allowance"), QObject::tr("Allowance per 90°"), ValueKind::Length,
                 QStringLiteral("2 mm"))
          .withTooltip(QObject::tr("The measured flat length of a 90° fold; other angles in proportion"))
          .withVisible(ofType("bend_allowance")),
      valueInput(QStringLiteral("bend_deduction"), QObject::tr("Deduction per 90°"), ValueKind::Length,
                 QStringLiteral("1 mm"))
          .withTooltip(QObject::tr("The measured bend deduction of a 90° fold; may be close to 0 for a sharp crease"))
          .withVisible(ofType("bend_deduction")),
  };
}

void loadJogAllowance(const QJsonObject& feature, CommandState& state, const CommandContext& model) {
  const QJsonObject own = feature.value(QStringLiteral("allowance")).toObject();
  state.setChecked(QStringLiteral("custom_allowance"), !own.isEmpty());
  if (own.isEmpty()) {
    return;
  }
  const QString type = str(own, "type");
  state.setChoice(QStringLiteral("allowance_type"), type);
  if (type == QStringLiteral("k_factor")) {
    loadValue(state, QStringLiteral("k_factor"), own.value(QStringLiteral("k")), feature, model);
  } else if (type == QStringLiteral("bend_allowance")) {
    loadValue(state, QStringLiteral("bend_allowance"), own.value(QStringLiteral("allowance")), feature, model);
  } else if (type == QStringLiteral("bend_deduction")) {
    loadValue(state, QStringLiteral("bend_deduction"), own.value(QStringLiteral("deduction")), feature, model);
  }
}

} // namespace

CommandDef sheetJogCommand(const CommandContext& context) {
  CommandDef def;
  def.id = QStringLiteral("sheet.jog");
  def.name = QObject::tr("Jog");
  def.icon = QStringLiteral("sheet-jog");
  def.tooltip = QObject::tr("Steps a flat face along a sketch line on it: two bends and a wall between them");
  def.keywords = {QStringLiteral("sheet metal"), QStringLiteral("joggle"), QStringLiteral("offset bend"),
                  QStringLiteral("step"),        QStringLiteral("z-bend"), QStringLiteral("bend line")};
  def.featureType = QStringLiteral("sheet_jog");
  def.inputs = {
      selectionInput(QStringLiteral("face"), QObject::tr("Face"), SelectKind::Face, 1, 1)
          .withTooltip(QObject::tr("The flat face of the sheet to step"))
          .withAccepts(isPanelFace),
      selectionInput(QStringLiteral("line"), QObject::tr("Bend Line"), SelectKind::SketchCurve, 1, 1)
          .withTooltip(QObject::tr("A straight sketch line on the face: the first bend's"))
          .withAccepts(isLine)
          .withRefusedHint([](const SelectionItem& item, const CommandState&) {
            return item.kind == SelectKind::SketchCurve ? QObject::tr("A Jog's bend line is one straight line.")
                                                        : QString();
          }),
      choiceInput(QStringLiteral("stationary_side"), QObject::tr("Fixed Side"),
                  {{QStringLiteral("left"), QStringLiteral("Left of the Line")},
                   {QStringLiteral("right"), QStringLiteral("Right of the Line")}},
                  QStringLiteral("left"))
          .withTooltip(QObject::tr("The side of the line, seen along its direction, that stays; the other side moves")),
      valueInput(QStringLiteral("offset"), QObject::tr("Offset"), ValueKind::Length, QStringLiteral("10 mm"))
          .withStepMinimum(0.0, true)
          .withTooltip(QObject::tr("How far the moved part steps from the fixed one, measured as Measured says"))
          .withPreviewManipulator(flangeSizeHandle(QStringLiteral("offset"))),
      // The least offset that fits, offered while a smaller one is refused.
      noteInput(QStringLiteral("least_offset_note"), leastOffsetNote, nullptr)
          .withVisible([](const CommandState& state) { return !leastOffset(state).isEmpty(); })
          .withNoteEdit([](int, CommandState& state, const CommandContext&) {
            const QString least = leastOffset(state);
            if (!least.isEmpty()) {
              // As if typed: the session evaluates it, and the field and the
              // handle show it. In mm in any design: rounded to its unit it
              // could be less than the least.
              state.setText(QStringLiteral("offset"), least);
              qInfo().noquote() << QStringLiteral("Jog: the least offset %1 taken").arg(least);
            }
          }),
      choiceInput(QStringLiteral("measure"), QObject::tr("Measured"), kJogMeasures, QStringLiteral("outside"))
          .withTooltip(QObject::tr("Outside: outer side to outer side; Inside: the clear step; Overall: both thicknesses too")),
      noteInput(QStringLiteral("figure"), jogFigureNote, nullptr),
      valueInput(QStringLiteral("angle"), QObject::tr("Angle"), ValueKind::Angle, QStringLiteral("90 deg"))
          .withTooltip(QObject::tr("Both bends' angle, up to 90°, a square step"))
          .withPreviewManipulator(flangeSizeHandle(QStringLiteral("angle"))),
      flipInput(QStringLiteral("flip"), QObject::tr("Flip")),
      checkInput(QStringLiteral("keep_length"), QObject::tr("Keep Length"), true)
          .withTooltip(QObject::tr("On: the sheet gets material for the step and keeps its length; off: it gets shorter")),
      choiceInput(QStringLiteral("position"), QObject::tr("Bend Position"), kPositions, QStringLiteral("bend_line"))
          .withTooltip(QObject::tr("Where the first bend lies against the line; At Edge: it starts there; Bend End: it ends there")),
  };
  def.inputs += overrideInputs(true);
  def.inputs += jogAllowanceInputs();
  def.enabled = [&context] { return hasSheets(context) && processAllows(context, QStringLiteral("sheet.jog")); };
  def.disabledReason = [&context] { return processReason(context, QStringLiteral("sheet.jog")); };
  def.previewReported = keepLeastOffset;
  def.build = [&context](const CommandState& state, const CommandContext&) {
    Built result;
    const SelectionItem face = state.items(QStringLiteral("face")).first();
    const QJsonObject panel = pickedPanel(face, context, result, QStringLiteral("face"));
    if (!result.error.isEmpty()) {
      return result;
    }
    const SelectionItem line = state.items(QStringLiteral("line")).first();
    result.def = {{QStringLiteral("type"), QStringLiteral("sheet_jog")},
                  {QStringLiteral("body"), face.owner},
                  {QStringLiteral("panel"), panel},
                  {QStringLiteral("line"), QJsonObject{{QStringLiteral("sketch"), line.owner}, {QStringLiteral("curve"), line.name}}},
                  {QStringLiteral("stationary_side"), state.choice(QStringLiteral("stationary_side"))},
                  {QStringLiteral("offset"), state.expression(QStringLiteral("offset"))},
                  {QStringLiteral("measure"), state.choice(QStringLiteral("measure"))},
                  {QStringLiteral("angle"), state.expression(QStringLiteral("angle"))},
                  {QStringLiteral("position"), state.choice(QStringLiteral("position"))},
                  {QStringLiteral("keep_length"), state.checked(QStringLiteral("keep_length"))}};
    if (state.checked(QStringLiteral("flip"))) {
      result.def.insert(QStringLiteral("flip"), true);
    }
    addOverrides(result.def, state);
    // The allowance chosen here; a loaded one of another kind as it was.
    if (!state.checked(QStringLiteral("custom_allowance"))) {
      result.def.remove(QStringLiteral("allowance"));
    } else if (isJogAllowance(state.choice(QStringLiteral("allowance_type")))) {
      result.def.insert(QStringLiteral("allowance"), allowanceOf(state));
    }
    return result;
  };
  // Its panel found where the feature finds it (mitcad#5908).
  def.rolledBack = panelsRolledBack(def.name);
  def.load = [](const QJsonObject& feature, CommandState& state, const CommandContext& model) {
    loadPanel(state, QStringLiteral("face"), str(feature, "body"), feature.value(QStringLiteral("panel")).toObject(), model);
    state.setItems(QStringLiteral("line"), {itemOf(feature.value(QStringLiteral("line")).toObject(), model)});
    state.setChoice(QStringLiteral("stationary_side"), str(feature, "stationary_side"));
    loadValue(state, QStringLiteral("offset"), feature.value(QStringLiteral("offset")), feature, model);
    state.setChoice(QStringLiteral("measure"), feature.value(QStringLiteral("measure")).toString(QStringLiteral("outside")));
    if (feature.contains(QStringLiteral("angle"))) {
      loadValue(state, QStringLiteral("angle"), feature.value(QStringLiteral("angle")), feature, model);
    }
    state.setChecked(QStringLiteral("flip"), feature.value(QStringLiteral("flip")).toBool());
    state.setChecked(QStringLiteral("keep_length"), feature.value(QStringLiteral("keep_length")).toBool(true));
    state.setChoice(QStringLiteral("position"), feature.value(QStringLiteral("position")).toString(QStringLiteral("bend_line")));
    loadOverrides(feature, state, model);
    loadJogAllowance(feature, state, model);
  };
  def.describe = [](const CommandState& state, const CommandContext&) {
    return QStringLiteral("Added jog, offset %1 (%2), angle %3%4, %5 side fixed%6")
        .arg(text(state, "offset"), state.choice(QStringLiteral("measure")), text(state, "angle"),
             state.checked(QStringLiteral("flip")) ? QStringLiteral(" flipped") : QString(),
             state.choice(QStringLiteral("stationary_side")),
             state.checked(QStringLiteral("keep_length")) ? QString() : QStringLiteral(", length not kept"));
  };
  return def;
}

// ---------------------------------------------------------------------------
// Corner Round and Corner Chamfer

namespace {

// The stored corners an edit loaded, with their body, for `rolledBack`.
const QString kLoadedCorners = QStringLiteral("loaded_corners");

CommandDef cornerCommand(const CommandContext& context, bool round) {
  CommandDef def;
  def.id = round ? QStringLiteral("sheet.corner_round") : QStringLiteral("sheet.corner_chamfer");
  def.name = round ? QObject::tr("Corner Round") : QObject::tr("Corner Chamfer");
  def.icon = round ? QStringLiteral("sheet-corner-round") : QStringLiteral("sheet-corner-chamfer");
  def.tooltip = round ? QObject::tr("Rounds corners of the sheet through its thickness")
                      : QObject::tr("Bevels corners of the sheet through its thickness");
  def.keywords = {QStringLiteral("sheet metal"), round ? QStringLiteral("fillet") : QStringLiteral("chamfer")};
  def.featureType = round ? QStringLiteral("sheet_corner_round") : QStringLiteral("sheet_corner_chamfer");
  def.inputs = {
      selectionInput(QStringLiteral("corners"), QObject::tr("Corners"), SelectKind::Edge, 1, 0)
          .withTooltip(QObject::tr("The edges through the thickness at the corners"))
          // A lofted flange's or a contour roll's corner too (mitcad#5792).
          .withAccepts([&context](const SelectionItem& item) {
            return isCorner(item) || isDevelopedCorner(item, context);
          }),
  };
  if (round) {
    def.inputs << valueInput(QStringLiteral("radius"), QObject::tr("Radius"), ValueKind::Length, QStringLiteral("2 mm"))
                      .withTooltip(QObject::tr("The rounding's radius at each corner, seen on the face"))
                      .withStepMinimum(0.0, true);
  } else {
    // A distance and the bevel's angle besides two distances (mitcad#3125).
    const auto byAngle = [](const CommandState& s) {
      return s.choice(QStringLiteral("chamfer_type")) == QStringLiteral("angle");
    };
    def.inputs << choiceInput(QStringLiteral("chamfer_type"), QObject::tr("Chamfer Type"), kChamferTypes,
                              QStringLiteral("distances"))
                      .withTooltip(QObject::tr("Two distances along the corner's edges, or one and the bevel's angle"))
               << valueInput(QStringLiteral("first"), QObject::tr("Distance 1"), ValueKind::Length, QStringLiteral("2 mm")).withStepMinimum(0.0, true)
                      .withTooltip(QObject::tr("Along the contour's edge coming into the corner"))
               << valueInput(QStringLiteral("second"), QObject::tr("Distance 2"), ValueKind::Length, QStringLiteral("2 mm")).withStepMinimum(0.0, true)
                      .withTooltip(QObject::tr("Along the contour's edge leaving the corner"))
                      .withVisible([byAngle](const CommandState& s) { return !byAngle(s); })
               << valueInput(QStringLiteral("chamfer_angle"), QObject::tr("Angle"), ValueKind::Angle, QStringLiteral("45 deg"))
                      .withTooltip(QObject::tr("The bevel's angle from the contour's edge coming into the corner"))
                      .withVisible(byAngle);
  }
  def.enabled = [&context] { return hasSheets(context); };
  def.build = [&context, round](const CommandState& state, const CommandContext&) {
    Built result;
    const Selection& edges = state.items(QStringLiteral("corners"));
    const QString body = oneBody(edges, result, QStringLiteral("corners"));
    if (body.isEmpty()) {
      return result;
    }
    QJsonArray corners;
    for (const SelectionItem& edge : edges) {
      const QJsonObject pick = sheetPick(edge, context, result, QStringLiteral("corners"));
      if (!result.error.isEmpty()) {
        return result;
      }
      if (!pick.value(QStringLiteral("corner")).isObject()) {
        return Built::failure(QObject::tr("Select edges through the thickness at corners of a flat face."),
                              QStringLiteral("corners"));
      }
      corners.append(pick.value(QStringLiteral("corner")));
    }
    result.def = {{QStringLiteral("type"), round ? QStringLiteral("sheet_corner_round") : QStringLiteral("sheet_corner_chamfer")},
                  {QStringLiteral("body"), body},
                  {QStringLiteral("corners"), corners}};
    if (round) {
      result.def.insert(QStringLiteral("radius"), state.expression(QStringLiteral("radius")));
    } else if (state.choice(QStringLiteral("chamfer_type")) == QStringLiteral("angle")) {
      result.def.insert(QStringLiteral("distances"),
                        QJsonObject{{QStringLiteral("first"), state.expression(QStringLiteral("first"))},
                                    {QStringLiteral("angle"), state.expression(QStringLiteral("chamfer_angle"))}});
    } else {
      result.def.insert(QStringLiteral("distances"), QJsonObject{{QStringLiteral("first"), state.expression(QStringLiteral("first"))},
                                                                 {QStringLiteral("second"), state.expression(QStringLiteral("second"))}});
    }
    return result;
  };
  def.load = [round](const QJsonObject& feature, CommandState& state, const CommandContext& model) {
    const QJsonArray corners = feature.value(QStringLiteral("corners")).toArray();
    state.setItems(QStringLiteral("corners"), cornerEdges(str(feature, "body"), corners, model));
    // Found again once the timeline is rolled back to the feature.
    state.setObject(kLoadedCorners, {{QStringLiteral("body"), str(feature, "body")},
                                     {QStringLiteral("corners"), corners}});
    if (round) {
      loadValue(state, QStringLiteral("radius"), feature.value(QStringLiteral("radius")), feature, model);
    } else {
      const QJsonObject distances = feature.value(QStringLiteral("distances")).toObject();
      loadValue(state, QStringLiteral("first"), distances.value(QStringLiteral("first")), feature, model);
      // A distance and an angle (mitcad#3125), or two distances.
      if (distances.contains(QStringLiteral("angle"))) {
        state.setChoice(QStringLiteral("chamfer_type"), QStringLiteral("angle"));
        loadValue(state, QStringLiteral("chamfer_angle"), distances.value(QStringLiteral("angle")), feature, model);
      } else {
        state.setChoice(QStringLiteral("chamfer_type"), QStringLiteral("distances"));
        loadValue(state, QStringLiteral("second"), distances.value(QStringLiteral("second")), feature, model);
      }
    }
  };
  // The corners `load` took from the model after the edited feature (where
  // its round or bevel took them away) found again where the feature
  // finds them (mitcad#1766): a corner beside a bend is highlighted on the
  // edge between its wall and the bend's side.
  def.rolledBack = [name = def.name](CommandState& state, const CommandContext& model) {
    const QJsonObject loaded = state.object(kLoadedCorners);
    const QJsonArray corners = loaded.value(QStringLiteral("corners")).toArray();
    if (corners.isEmpty()) {
      return;
    }
    const Selection edges = cornerEdges(str(loaded, "body"), corners, model);
    state.setItems(QStringLiteral("corners"), edges);
    QStringList logged;
    for (const SelectionItem& edge : edges) {
      logged << edge.logDescription();
    }
    qDebug().noquote() << QStringLiteral("%1 corners where the feature finds them: %2")
                              .arg(name, logged.join(QStringLiteral("; ")));
  };
  def.describe = [round](const CommandState& state, const CommandContext&) {
    return QStringLiteral("Added corner %1 on %2 corner(s)")
        .arg(round ? QStringLiteral("round") : QStringLiteral("chamfer"))
        .arg(state.items(QStringLiteral("corners")).size());
  };
  return def;
}

} // namespace

CommandDef sheetCornerRoundCommand(const CommandContext& context) { return cornerCommand(context, true); }
CommandDef sheetCornerChamferCommand(const CommandContext& context) { return cornerCommand(context, false); }

// ---------------------------------------------------------------------------
// Corner Relief (mitcad#209): the junction of two bends that leave one panel.

CommandDef sheetCornerReliefCommand(const CommandContext& context) {
  CommandDef def;
  def.id = QStringLiteral("sheet.corner_relief");
  def.name = QObject::tr("Corner Relief");
  def.icon = QStringLiteral("sheet-corner-relief");
  def.tooltip = QObject::tr("Cuts a relief where two bends that leave one flat face meet");
  def.keywords = {QStringLiteral("sheet metal"), QStringLiteral("junction"), QStringLiteral("notch")};
  def.featureType = QStringLiteral("sheet_corner_relief");
  const auto own = [](const CommandState& s) { return s.checked(QStringLiteral("custom_relief")); };
  const auto sized = [own](const CommandState& s) {
    return own(s) && s.choice(QStringLiteral("relief_type")) != QStringLiteral("tear");
  };
  def.inputs = {
      selectionInput(QStringLiteral("bends"), QObject::tr("Bends"), SelectKind::Face, 2, 2)
          .withTooltip(QObject::tr("Faces of the two bends that meet"))
          .withAccepts(isBendFace),
      selectionInput(QStringLiteral("panel"), QObject::tr("Face"), SelectKind::Face, 0, 1)
          .withTooltip(QObject::tr("The flat face the bends leave, or the face held for bends on different faces"))
          .withAccepts(isPanelFace),
      checkInput(QStringLiteral("custom_relief"), QObject::tr("Own Corner Relief"), false)
          .withTooltip(QObject::tr("Off: the rules' corner relief")),
      choiceInput(QStringLiteral("relief_type"), QObject::tr("Relief Shape"), kCornerReliefs, QStringLiteral("round"))
          .withTooltip(QObject::tr("The notch cut where the two bends meet: rectangular, round or a tear"))
          .withVisible(own),
      valueInput(QStringLiteral("relief_width"), QObject::tr("Relief Size"), ValueKind::Length, QStringLiteral("2 mm"))
          .withTooltip(QObject::tr("A round relief's diameter, a rectangular one's side"))
          .withVisible(sized),
  };
  // Reliefs are metal's (mitcad#1939): dimmed for board and laser sheet.
  def.enabled = [&context] {
    return hasSheets(context) && processAllows(context, QStringLiteral("sheet.corner_relief"));
  };
  def.disabledReason = [&context] { return processReason(context, QStringLiteral("sheet.corner_relief")); };
  def.build = [&context](const CommandState& state, const CommandContext&) {
    Built result;
    const Selection& faces = state.items(QStringLiteral("bends"));
    const QString body = oneBody(faces, result, QStringLiteral("bends"));
    if (body.isEmpty()) {
      return result;
    }
    QJsonArray bends;
    for (const SelectionItem& item : faces) {
      bends.append(pickedBend(item, context, result, QStringLiteral("bends")));
    }
    if (!result.error.isEmpty()) {
      return result;
    }
    if (bends[0] == bends[1]) {
      return Built::failure(QObject::tr("Select faces of two different bends."), QStringLiteral("bends"));
    }
    result.def = {{QStringLiteral("type"), QStringLiteral("sheet_corner_relief")},
                  {QStringLiteral("body"), body},
                  {QStringLiteral("bends"), bends}};
    const Selection& panel = state.items(QStringLiteral("panel"));
    if (!panel.isEmpty()) {
      const QJsonObject id = pickedPanel(panel.first(), context, result, QStringLiteral("panel"));
      if (!result.error.isEmpty()) {
        return result;
      }
      result.def.insert(QStringLiteral("panel"), id);
    }
    if (state.checked(QStringLiteral("custom_relief"))) {
      // A relief keeps a depth; a corner relief does not use it, and a tear
      // has no size.
      const QString width = state.choice(QStringLiteral("relief_type")) == QStringLiteral("tear")
                                ? QStringLiteral("1 mm")
                                : state.expression(QStringLiteral("relief_width"));
      result.def.insert(QStringLiteral("relief"),
                        QJsonObject{{QStringLiteral("type"), state.choice(QStringLiteral("relief_type"))},
                                    {QStringLiteral("width"), width},
                                    {QStringLiteral("depth"), width}});
    }
    return result;
  };
  // Its panel and bends found where the feature finds them (mitcad#5908,
  // mitcad#5915).
  def.rolledBack = panelsRolledBack(def.name);
  def.load = [](const QJsonObject& feature, CommandState& state, const CommandContext& model) {
    const QString body = str(feature, "body");
    // Its bends by faces the body has (mitcad#5915).
    loadBends(state, QStringLiteral("bends"), body, feature.value(QStringLiteral("bends")).toArray(), model);
    if (feature.value(QStringLiteral("panel")).isObject()) {
      loadPanel(state, QStringLiteral("panel"), body, feature.value(QStringLiteral("panel")).toObject(), model);
    }
    const QJsonObject relief = feature.value(QStringLiteral("relief")).toObject();
    if (!relief.isEmpty()) {
      state.setChecked(QStringLiteral("custom_relief"), true);
      state.setChoice(QStringLiteral("relief_type"), str(relief, "type"));
      loadValue(state, QStringLiteral("relief_width"), relief.value(QStringLiteral("width")), feature, model);
    }
  };
  def.describe = [](const CommandState& state, const CommandContext&) {
    return QStringLiteral("Added corner relief (%1)")
        .arg(state.checked(QStringLiteral("custom_relief")) ? state.choice(QStringLiteral("relief_type"))
                                                              : QStringLiteral("the rules'"));
  };
  return def;
}

// ---------------------------------------------------------------------------
// Unfold and Refold

namespace {

// Which arc a pick in Bends took where it could mean two (mitcad#6290): on
// a roll whose section is arcs alone a curved face is an arc of the section
// and lies on the arc the roll runs along too. The pick takes the
// section's; the row under Bends says so, and which face takes the other.
// Kept when the picks change (`onChange`, `load`, `init`), so that showing
// the panel asks the model nothing.
const QString kBendsNote = QStringLiteral("bends_note");

void keepBendsNote(CommandState& state, const CommandContext& context) {
  const Selection& picks = std::as_const(state).items(QStringLiteral("bends"));
  const bool either = std::any_of(picks.begin(), picks.end(), [&context](const SelectionItem& item) {
    return rolledPick(item, context).value(QStringLiteral("other_bend")).isObject();
  });
  state.setObject(kBendsNote, either ? QJsonObject{{QStringLiteral("section"), true}} : QJsonObject());
}

InputDef bendsNote() {
  return noteInput(
      kBendsNote,
      [](const CommandState& state) {
        InputNote note;
        if (!state.object(kBendsNote).isEmpty()) {
          note.text = QObject::tr("The curved face takes the arc of the roll's section. For the arc the roll runs "
                                  "along, pick the narrow side of the sheet there.");
        }
        return note;
      },
      nullptr);
}

} // namespace

CommandDef sheetUnfoldCommand(const CommandContext& context) {
  CommandDef def;
  def.id = QStringLiteral("sheet.unfold");
  def.name = QObject::tr("Unfold");
  def.icon = QStringLiteral("sheet-unfold");
  def.tooltip = QObject::tr("Opens chosen bends flat while a face stays where it is");
  def.keywords = {QStringLiteral("sheet metal"), QStringLiteral("flatten"), QStringLiteral("develop")};
  def.featureType = QStringLiteral("sheet_unfold");
  def.inputs = {
      // A contour roll's front or back face too: the roll is laid flat
      // whole (mitcad#5719).
      selectionInput(QStringLiteral("stationary"), QObject::tr("Fixed Face"), SelectKind::Face, 1, 1)
          .withTooltip(QObject::tr("The flat face that stays, or a curved face or formed flange to lay flat"))
          .withAccepts([&context](const SelectionItem& item) {
            return isPanelFace(item) || isRolledSurface(item, context);
          }),
      // None: the curved Fixed Face is laid flat (mitcad#3393).
      // A contour roll's face picked on one of its arcs opens that arc
      // (mitcad#5722).
      selectionInput(QStringLiteral("bends"), QObject::tr("Bends"), SelectKind::Face, 0, 0)
          .withTooltip(QObject::tr("Faces of the bends or roll arcs to open; none to lay a curved face flat"))
          .withAccepts([&context](const SelectionItem& item) { return isBendOrRolledArc(item, context); })
          .withRefusedHint([&context](const SelectionItem& item, const CommandState&) {
            if (isSweptFlangeFace(item, context)) {
              return QObject::tr("The swept flange is straight here: pick one of its bends, or leave Bends empty to "
                                 "lay the whole flange flat.");
            }
            if (isRolledSurface(item, context) || rolledPick(item, context).contains(QStringLiteral("wall"))) {
              return QObject::tr("This part of the contour roll is straight: pick it on one of its arcs, or "
                                 "leave Bends empty to lay the whole roll flat.");
            }
            return QString();
          })
          .withOnChange(keepBendsNote),
      bendsNote(),
  };
  def.enabled = [&context] { return hasSheets(context); };
  // The bends selected before the command.
  def.init = keepBendsNote;
  def.build = [&context](const CommandState& state, const CommandContext&) {
    Built result;
    const SelectionItem fixed = state.items(QStringLiteral("stationary")).first();
    const QJsonObject fixedPick = sheetPick(fixed, context, result, QStringLiteral("stationary"));
    const QJsonObject panel = panelOfPick(fixedPick, result, QStringLiteral("stationary"));
    QJsonArray bends;
    for (const SelectionItem& item : state.items(QStringLiteral("bends"))) {
      if (item.owner != fixed.owner) {
        return Built::failure(QObject::tr("Select bends of the same sheet."), QStringLiteral("bends"));
      }
      const QJsonObject bend = pickedOpenedBend(item, context, result, QStringLiteral("bends"));
      if (!bends.contains(bend)) {
        bends.append(bend);
      }
    }
    if (!result.error.isEmpty()) {
      return result;
    }
    result.def = {{QStringLiteral("type"), QStringLiteral("sheet_unfold")},
                  {QStringLiteral("body"), fixed.owner},
                  {QStringLiteral("stationary"), panel},
                  {QStringLiteral("bends"), bends}};
    // Where on a contour roll the Fixed Face was picked: that part of the
    // roll stays while its arcs open (mitcad#6200). An edit of an Unfold
    // saved without it loads its face without a point and keeps it so.
    const QJsonArray blankAt = fixedPick.value(QStringLiteral("blank_at")).toArray();
    // So does a swept flange's face, laid flat with or without bends picked
    // (mitcad#6670).
    if (!blankAt.isEmpty() && (!bends.isEmpty() || isSweptFlangeFace(fixed, context))) {
      result.def.insert(kStationaryAt, blankAt);
    }
    return result;
  };
  // Its Fixed Face and bends found where the feature finds them
  // (mitcad#5908, mitcad#5915).
  def.rolledBack = panelsRolledBack(def.name);
  def.load = [](const QJsonObject& feature, CommandState& state, const CommandContext& model) {
    const QString body = str(feature, "body");
    // A contour roll's by a face its body has (mitcad#5874), where it was
    // picked (mitcad#6200).
    QJsonObject fixed = feature.value(QStringLiteral("stationary")).toObject();
    if (feature.contains(kStationaryAt)) {
      fixed.insert(kStationaryAt, feature.value(kStationaryAt));
    }
    loadPanel(state, QStringLiteral("stationary"), body, fixed, model);
    // Its bends by faces the body has (mitcad#5915).
    loadBends(state, QStringLiteral("bends"), body, feature.value(QStringLiteral("bends")).toArray(), model);
    keepBendsNote(state, model);
  };
  def.describe = [](const CommandState& state, const CommandContext&) {
    if (state.items(QStringLiteral("bends")).isEmpty()) {
      return QStringLiteral("Added unfold of a curved face");
    }
    return QStringLiteral("Added unfold of %1 bend(s)").arg(state.items(QStringLiteral("bends")).size());
  };
  return def;
}

CommandDef sheetRefoldCommand(const CommandContext& context) {
  CommandDef def;
  def.id = QStringLiteral("sheet.refold");
  def.name = QObject::tr("Refold");
  def.icon = QStringLiteral("sheet-refold");
  def.tooltip = QObject::tr("Folds back the bends or curved face an Unfold opened, with the changes since");
  def.keywords = {QStringLiteral("sheet metal"), QStringLiteral("fold back")};
  def.featureType = QStringLiteral("sheet_refold");
  def.inputs = {
      choiceInput(QStringLiteral("unfold"), QObject::tr("Unfold"), {}, QString())
          .withTooltip(QObject::tr("The Unfold whose bends close"))
          .withChoices([&context](const CommandState&) { return featuresOfType(context, QStringLiteral("sheet_unfold")); }),
      selectionInput(QStringLiteral("bends"), QObject::tr("Bends"), SelectKind::Face, 0, 0)
          .withTooltip(QObject::tr("The bends to close; none: every bend the Unfold still holds open"))
          // A contour roll's arc too (mitcad#5722).
          .withAccepts([&context](const SelectionItem& item) { return isBendOrRolledArc(item, context); })
          .withOnChange(keepBendsNote),
      bendsNote(),
  };
  def.enabled = [&context] { return !featuresOfType(context, QStringLiteral("sheet_unfold")).isEmpty(); };
  def.init = [](CommandState& state, const CommandContext& model) {
    const Choices unfolds = featuresOfType(model, QStringLiteral("sheet_unfold"));
    // The input's default is no Unfold (an empty choice): the newest.
    if (!unfolds.isEmpty() && state.choice(QStringLiteral("unfold")).isEmpty()) {
      state.setChoice(QStringLiteral("unfold"), unfolds.last().first);
    }
    keepBendsNote(state, model);
  };
  def.build = [&context](const CommandState& state, const CommandContext&) {
    Built result;
    const QString unfold = state.choice(QStringLiteral("unfold"));
    if (unfold.isEmpty()) {
      return Built::failure(QObject::tr("The design has no Unfold to close."), QStringLiteral("unfold"));
    }
    QString body;
    try {
      body = context.queryObject({{QStringLiteral("query"), QStringLiteral("feature")}, {QStringLiteral("uid"), unfold}})
                 .value(QStringLiteral("def"))
                 .toObject()
                 .value(QStringLiteral("body"))
                 .toString();
    } catch (const std::exception& error) {
      return Built::failure(mitcad::modelMessage(mitcad::userText(QString::fromUtf8(error.what()))), QStringLiteral("unfold"));
    }
    result.def = {{QStringLiteral("type"), QStringLiteral("sheet_refold")},
                  {QStringLiteral("body"), body},
                  {QStringLiteral("unfold"), unfold}};
    QJsonArray bends;
    for (const SelectionItem& item : state.items(QStringLiteral("bends"))) {
      const QJsonObject bend = pickedOpenedBend(item, context, result, QStringLiteral("bends"));
      if (!bends.contains(bend)) {
        bends.append(bend);
      }
    }
    if (!result.error.isEmpty()) {
      return result;
    }
    if (!bends.isEmpty()) {
      result.def.insert(QStringLiteral("bends"), bends);
    }
    return result;
  };
  // Its bends found where the feature finds them (mitcad#5915).
  def.rolledBack = panelsRolledBack(def.name);
  def.load = [](const QJsonObject& feature, CommandState& state, const CommandContext& model) {
    state.setChoice(QStringLiteral("unfold"), str(feature, "unfold"));
    loadBends(state, QStringLiteral("bends"), str(feature, "body"), feature.value(QStringLiteral("bends")).toArray(),
              model);
    keepBendsNote(state, model);
  };
  def.describe = [](const CommandState& state, const CommandContext& model) {
    const int bends = state.items(QStringLiteral("bends")).size();
    return QStringLiteral("Added refold of %1 (%2)")
        .arg(model.featureName(state.choice(QStringLiteral("unfold"))),
             bends == 0 ? QStringLiteral("all its bends") : QStringLiteral("%1 bend(s)").arg(bends));
  };
  return def;
}

// ---------------------------------------------------------------------------
// Sheet Cut

namespace {

// What Sheet Cut cuts with (mitcad#2675): sketch profiles through the
// thickness, the profiles swept straight along the sketch's normal
// (`sheet_cut` mode `straight`, mitcad#242; in the panel since
// mitcad#2733, so that such a cut opens for an edit in its own mode), a
// plane that trims the free ends of flat faces, or the profiles projected
// along the sketch's normal onto the sheet and cut there square to the
// material (`projected`, mitcad#6262).
const Choices kSheetCutTypes = {{QStringLiteral("profiles"), QStringLiteral("Profiles")},
                                {QStringLiteral("straight"), QStringLiteral("Straight")},
                                {QStringLiteral("plane"), QStringLiteral("To Plane")},
                                {QStringLiteral("projected"), QStringLiteral("Projected")}};
// How far a straight or projected cut reaches along the sketch's normal; Symmetric
// (mitcad#4697, GitHub #1628) through all on both sides of the sketch.
const Choices kSheetCutExtents = {{QStringLiteral("through_all"), QStringLiteral("All")},
                                  {QStringLiteral("distance"), QStringLiteral("Distance")},
                                  {QStringLiteral("symmetric"), QStringLiteral("Symmetric")}};
// The surface a projected cut's profiles meet (mitcad#6262): the sheet's
// own sides, as the rules' and the Flat Pattern's, and the middle of its
// thickness.
const Choices kSheetCutSurfaces = {{QStringLiteral("front"), QStringLiteral("Front")},
                                   {QStringLiteral("middle"), QStringLiteral("Middle")},
                                   {QStringLiteral("back"), QStringLiteral("Back")}};
// Their labels for the catalogues: the panel translates them in the
// context Choice (choiceLabel, framework/CommandPanel.cpp).
[[maybe_unused]] constexpr const char* kSheetCutTypeLabels[] = {
    QT_TRANSLATE_NOOP("Choice", "Profiles"), QT_TRANSLATE_NOOP("Choice", "Straight"),
    QT_TRANSLATE_NOOP("Choice", "To Plane"), QT_TRANSLATE_NOOP("Choice", "All"),
    QT_TRANSLATE_NOOP("Choice", "Distance"), QT_TRANSLATE_NOOP("Choice", "Symmetric"),
    QT_TRANSLATE_NOOP("Choice", "Projected"), QT_TRANSLATE_NOOP("Choice", "Front"),
    QT_TRANSLATE_NOOP("Choice", "Middle"), QT_TRANSLATE_NOOP("Choice", "Back")};

bool cutToPlane(const CommandState& state) {
  return state.choice(QStringLiteral("cut_type")) == QStringLiteral("plane");
}

bool cutStraight(const CommandState& state) {
  return state.choice(QStringLiteral("cut_type")) == QStringLiteral("straight");
}

bool cutProjected(const CommandState& state) {
  return state.choice(QStringLiteral("cut_type")) == QStringLiteral("projected");
}

// The inputs of a sweep along the sketch's normal: the sheet, how far and
// which way.
bool cutSwept(const CommandState& state) { return cutStraight(state) || cutProjected(state); }

// The profile inputs: every type's but To Plane's.
bool cutByProfiles(const CommandState& state) { return !cutToPlane(state); }

// A developed cut's own inputs: its flat face and the bends it opens.
bool cutDeveloped(const CommandState& state) { return !cutToPlane(state) && !cutSwept(state); }

bool sweptByDistance(const CommandState& state) {
  return cutSwept(state) && state.choice(QStringLiteral("extent")) == QStringLiteral("distance");
}

// A sweep through all on both sides (mitcad#4697).
bool sweptSymmetric(const CommandState& state) {
  return cutSwept(state) && state.choice(QStringLiteral("extent")) == QStringLiteral("symmetric");
}

// Flip only where the side changes the cut: not for Symmetric, which
// reaches both sides.
bool sweptFlips(const CommandState& state) { return cutSwept(state) && !sweptSymmetric(state); }

// The sheet a straight or projected cut cuts: the one sheet of the design, when there is
// one, else none (picked in the panel).
QString onlySheet(const CommandContext& context) {
  try {
    const QJsonArray sheets = context.queryArray(QStringLiteral("sheet_bodies"));
    if (sheets.size() == 1) {
      return str(sheets.first().toObject(), "body");
    }
  } catch (const std::exception&) {
  }
  return QString();
}

// A straight sheet cut (mitcad#242, in the panel since mitcad#2733): the
// profiles of one sketch swept along its normal (Flip: against it) through
// the sheet, all the way or for a distance. A projected one (mitcad#6262)
// with the surface the sweep meets.
Built buildSweptCut(const CommandState& state, const CommandContext& context) {
  Built result;
  const Selection& profiles = state.items(QStringLiteral("profiles"));
  if (profiles.isEmpty()) {
    return Built::failure(QObject::tr("Select the profiles to cut."), QStringLiteral("profiles"));
  }
  if (oneSketch(profiles, result, QStringLiteral("profiles"), context).isEmpty()) {
    return result;
  }
  const Selection& bodies = state.items(QStringLiteral("body"));
  if (bodies.isEmpty()) {
    return Built::failure(QObject::tr("Select the sheet to cut."), QStringLiteral("body"));
  }
  QJsonObject extent{{QStringLiteral("type"), QStringLiteral("through_all")}};
  if (sweptByDistance(state)) {
    if (distanceIsZero(state)) {
      return askDistance(false); // as the extent Distance starts (mitcad#8109)
    }
    extent = {{QStringLiteral("type"), QStringLiteral("distance")},
              {QStringLiteral("distance"), state.expression(QStringLiteral("distance"))}};
  } else if (sweptSymmetric(state)) {
    extent = {{QStringLiteral("type"), QStringLiteral("symmetric")}};
  }
  result.def = {{QStringLiteral("type"), QStringLiteral("sheet_cut")},
                {QStringLiteral("body"), bodies.first().owner},
                {QStringLiteral("mode"), state.choice(QStringLiteral("cut_type"))},
                {QStringLiteral("extent"), extent},
                {QStringLiteral("profiles"), profileRefsOf(profiles, state, context)}};
  // A Flip left on from another extent is hidden with Symmetric and not
  // saved: both sides are cut either way.
  if (sweptFlips(state) && state.checked(QStringLiteral("straight_flip"))) {
    result.def.insert(QStringLiteral("flip"), true);
  }
  if (cutProjected(state)) {
    result.def.insert(QStringLiteral("surface"), state.choice(QStringLiteral("surface")));
  }
  return result;
}

// A Sheet Cut to a plane (mitcad#2675): the plane, the flat faces whose
// free ends it trims, and the side kept (flip: the side the plane's
// normal points to).
Built buildPlaneCut(const CommandState& state, const CommandContext& context) {
  Built result;
  const Selection& faces = state.items(QStringLiteral("faces"));
  if (faces.isEmpty() || state.items(QStringLiteral("plane")).isEmpty()) {
    return Built::failure(QObject::tr("Select the plane and the flat faces to trim."), QStringLiteral("faces"));
  }
  const QString body = faces.first().owner;
  QJsonArray panels;
  for (const SelectionItem& item : faces) {
    if (item.owner != body) {
      return Built::failure(QObject::tr("Select flat faces of one sheet."), QStringLiteral("faces"));
    }
    const QJsonObject panel = pickedPanel(item, context, result, QStringLiteral("faces"));
    if (!result.error.isEmpty()) {
      return result;
    }
    if (!panels.contains(panel)) {
      panels.append(panel);
    }
  }
  result.def = {{QStringLiteral("type"), QStringLiteral("sheet_cut")},
                {QStringLiteral("body"), body},
                {QStringLiteral("mode"), QStringLiteral("plane")},
                {QStringLiteral("plane"), state.items(QStringLiteral("plane")).first().reference()},
                {QStringLiteral("panels"), panels}};
  if (state.checked(QStringLiteral("flip"))) {
    result.def.insert(QStringLiteral("flip"), true);
  }
  return result;
}

} // namespace

CommandDef sheetCutCommand(const CommandContext& context) {
  CommandDef def;
  def.id = QStringLiteral("sheet.cut");
  def.name = QObject::tr("Sheet Cut");
  def.icon = QStringLiteral("sheet-cut");
  def.tooltip = QObject::tr("Cuts profiles through a sheet's thickness, or trims flat faces to a plane");
  def.keywords = {QStringLiteral("sheet metal"), QStringLiteral("hole"), QStringLiteral("cutout"),
                  QStringLiteral("trim")};
  def.featureType = QStringLiteral("sheet_cut");
  def.inputs = {
      choiceInput(QStringLiteral("cut_type"), QObject::tr("Type"), kSheetCutTypes, QStringLiteral("profiles"))
          .withTooltip(QObject::tr("Profiles: on a face; Straight: a sweep; To Plane: trims faces; Projected: a sweep "
                                   "cut square")),
      selectionInput(QStringLiteral("profiles"), QObject::tr("Profiles"), SelectKind::Profile, 1, 0)
          .withTooltip(QObject::tr("Closed sketch profiles to cut through the sheet's thickness"))
          .withWholeTexts() // mitcad#7368
          .withVisible(cutByProfiles),
      // A second face parallel to the first cuts it too (mitcad#4772).
      // A lofted flange's or a contour roll's face stands for its one
      // panel (mitcad#5356).
      selectionInput(QStringLiteral("stationary"), QObject::tr("Face"), SelectKind::Face, 1, 2)
          .withTooltip(QObject::tr("The flat face the sketch lies on or is parallel to; a second face is cut too"))
          .withAccepts([&context](const SelectionItem& item) { return isPanelSurface(item, context); })
          .withVisible(cutDeveloped),
      selectionInput(QStringLiteral("bends"), QObject::tr("Across Bends"), SelectKind::Face, 0, 0)
          .withTooltip(QObject::tr("Bends to open for the cut, so that it runs on across them"))
          // A lofted flange's fold or a contour roll's arc: the cut is
          // carried across it (mitcad#5792).
          .withAccepts([&context](const SelectionItem& item) {
            return isBendFace(item) || isLoftedSurface(item) || isRolledSurface(item, context);
          })
          .withVisible(cutDeveloped),
      // Straight (mitcad#2733).
      selectionInput(QStringLiteral("body"), QObject::tr("Body"), SelectKind::Body | SelectKind::Face, 1, 1)
          .withTooltip(QObject::tr("The sheet-metal body to cut, or one of its faces"))
          .withAccepts([&context, isWall = takesSheetWalls(context)](const SelectionItem& item) {
            if (item.kind == SelectKind::Face) {
              return isPanelSurface(item, context) || isBendFace(item) || isWall(item);
            }
            return isSheetBody(item.owner, context);
          })
          .withConvert([](const SelectionItem& item) {
            SelectionItem body{SelectKind::Body, item.owner, QString(), QString()};
            body.occurrence = item.occurrence;
            return body;
          })
          .withVisible(cutSwept),
      // Projected (mitcad#6262).
      choiceInput(QStringLiteral("surface"), QObject::tr("Projected Onto"), kSheetCutSurfaces,
                  QStringLiteral("front"))
          .withTooltip(QObject::tr("The surface of the sheet the profiles meet: its front, the middle of its "
                                   "thickness or its back"))
          .withVisible(cutProjected),
      choiceInput(QStringLiteral("extent"), QObject::tr("Extent"), kSheetCutExtents, QStringLiteral("through_all"))
          .withTooltip(QObject::tr("How far the cut reaches along the sketch's normal; Symmetric: through all "
                                   "on both sides"))
          .withVisible(cutSwept),
      valueInput(QStringLiteral("distance"), QObject::tr("Distance"), ValueKind::Length, QStringLiteral("0 mm"))
          .withStepMinimum(0.0, true)
          .withTooltip(QObject::tr("How far the cut reaches from the sketch along its normal"))
          .withDefaultDistance() // mitcad#3245
          .withVisible(sweptByDistance),
      flipInput(QStringLiteral("straight_flip"), QObject::tr("Flip"))
          .withTooltip(QObject::tr("On: cuts against the sketch's normal"))
          .withVisible(sweptFlips),
      // To Plane (mitcad#2675).
      // A sketch's profile or curve clicked here is no plane: why, in the
      // status bar, instead of a click that does nothing (mitcad#3088).
      selectionInput(QStringLiteral("plane"), QObject::tr("Plane"),
                     kPlaneKinds | SelectKind::Profile | SelectKind::SketchCurve, 1, 1)
          .withTooltip(QObject::tr("The plane the faces are trimmed to"))
          .withAccepts(isPlanar)
          .withRefusedHint([](const SelectionItem& item, const CommandState&) {
            if (item.kind == SelectKind::Profile || item.kind == SelectKind::SketchCurve) {
              return QObject::tr("A sketch's profile or curve is not a plane: pick a construction plane, an "
                                 "origin plane or a flat face. To cut along a profile, choose the Type "
                                 "Profiles or Straight.");
            }
            if (item.kind == SelectKind::Face) {
              return QObject::tr("The face is not flat: pick a construction plane, an origin plane or a flat "
                                 "face.");
            }
            return QString();
          })
          .withVisible(cutToPlane),
      selectionInput(QStringLiteral("faces"), QObject::tr("Faces"), SelectKind::Face, 1, 0)
          .withTooltip(QObject::tr("Flat faces whose free ends are trimmed, such as flange walls"))
          .withAccepts(isPanelFace)
          .withVisible(cutToPlane),
      flipInput(QStringLiteral("flip"), QObject::tr("Flip"))
          .withTooltip(QObject::tr("Off: removes what lies past the plane, where its normal or a face's "
                                   "outside points; on: keeps it"))
          .withVisible(cutToPlane),
  };
  def.enabled = [&context] { return hasSheets(context); };
  def.init = [](CommandState& state, const CommandContext& model) {
    newestProfile(state, model);
    // A straight or projected cut's sheet: the design's only one, when it has one.
    const QString sheet = onlySheet(model);
    if (!sheet.isEmpty()) {
      state.setItems(QStringLiteral("body"), {SelectionItem{SelectKind::Body, sheet, QString(), QString()}});
    }
  };
  def.build = [&context](const CommandState& state, const CommandContext&) {
    if (cutToPlane(state)) {
      return buildPlaneCut(state, context);
    }
    if (cutSwept(state)) {
      return buildSweptCut(state, context);
    }
    Built result;
    const Selection& profiles = state.items(QStringLiteral("profiles"));
    // Profiles of several sketches are one cut (mitcad#209).
    const Selection& faces = state.items(QStringLiteral("stationary"));
    const SelectionItem fixed = faces.first();
    const QJsonObject panel = pickedPanel(fixed, context, result, QStringLiteral("stationary"));
    // A second face, parallel to the sketch (a channel's other flange), is
    // cut from the same profiles (mitcad#4772); the front and the back of
    // one face are that face once.
    QJsonObject second;
    if (faces.size() > 1 && result.error.isEmpty()) {
      if (faces.at(1).owner != fixed.owner) {
        return Built::failure(QObject::tr("Select two faces of one sheet."), QStringLiteral("stationary"));
      }
      second = pickedPanel(faces.at(1), context, result, QStringLiteral("stationary"));
      if (second == panel) {
        second = QJsonObject();
      }
    }
    QJsonArray bends;
    for (const SelectionItem& item : state.items(QStringLiteral("bends"))) {
      const QJsonObject bend = pickedBend(item, context, result, QStringLiteral("bends"));
      if (!bends.contains(bend)) {
        bends.append(bend);
      }
    }
    if (!result.error.isEmpty()) {
      return result;
    }
    result.def = {{QStringLiteral("type"), QStringLiteral("sheet_cut")},
                  {QStringLiteral("body"), fixed.owner},
                  {QStringLiteral("stationary"), panel},
                  {QStringLiteral("open_bends"), bends},
                  {QStringLiteral("profiles"), profileRefsOf(profiles, state, context)}};
    if (!second.isEmpty()) {
      result.def.insert(QStringLiteral("second_stationary"), second);
    }
    return result;
  };
  // Its faces found where the feature finds them (mitcad#5908).
  def.rolledBack = panelsRolledBack(def.name);
  def.load = [](const QJsonObject& feature, CommandState& state, const CommandContext& context) {
    const QString body = str(feature, "body");
    if (str(feature, "mode") == QStringLiteral("plane")) {
      state.setChoice(QStringLiteral("cut_type"), QStringLiteral("plane"));
      state.setItems(QStringLiteral("plane"), {itemOf(feature.value(QStringLiteral("plane")), context)});
      loadPanels(state, QStringLiteral("faces"), body, feature.value(QStringLiteral("panels")).toArray(), context);
      state.setChecked(QStringLiteral("flip"), feature.value(QStringLiteral("flip")).toBool());
      return;
    }
    const QString mode = str(feature, "mode");
    if (mode == QStringLiteral("straight") || mode == QStringLiteral("projected")) {
      // A straight cut opens in its own mode (mitcad#2733), not as a
      // developed one without its flat face; so does a projected one
      // (mitcad#6262), without a stored surface on the front.
      state.setChoice(QStringLiteral("cut_type"), mode);
      if (feature.contains(QStringLiteral("surface"))) {
        state.setChoice(QStringLiteral("surface"), str(feature, "surface"));
      }
      loadProfiles(state, QStringLiteral("profiles"), feature.value(QStringLiteral("profiles")).toArray());
      state.setItems(QStringLiteral("body"), {SelectionItem{SelectKind::Body, body, QString(), QString()}});
      const QJsonObject extent = feature.value(QStringLiteral("extent")).toObject();
      if (str(extent, "type") == QStringLiteral("distance")) {
        state.setChoice(QStringLiteral("extent"), QStringLiteral("distance"));
        loadValue(state, QStringLiteral("distance"), extent.value(QStringLiteral("distance")), feature, context);
      } else if (str(extent, "type") == QStringLiteral("symmetric")) {
        state.setChoice(QStringLiteral("extent"), QStringLiteral("symmetric"));
      } else {
        state.setChoice(QStringLiteral("extent"), QStringLiteral("through_all"));
      }
      state.setChecked(QStringLiteral("straight_flip"), feature.value(QStringLiteral("flip")).toBool());
      return;
    }
    state.setChoice(QStringLiteral("cut_type"), QStringLiteral("profiles"));
    loadProfiles(state, QStringLiteral("profiles"), feature.value(QStringLiteral("profiles")).toArray());
    // Its second face (mitcad#4772), when it cuts two.
    // A contour roll's and a lofted flange's by a face their body has
    // (mitcad#5908).
    QJsonArray panels{feature.value(QStringLiteral("stationary"))};
    if (feature.contains(QStringLiteral("second_stationary"))) {
      panels.append(feature.value(QStringLiteral("second_stationary")));
    }
    loadPanels(state, QStringLiteral("stationary"), body, panels, context);
    // Across Bends by faces the body has: a contour roll's arc and a lofted
    // flange's fold where they lie (mitcad#5915).
    loadBends(state, QStringLiteral("bends"), body, feature.value(QStringLiteral("open_bends")).toArray(), context);
  };
  def.describe = [](const CommandState& state, const CommandContext&) {
    if (cutToPlane(state)) {
      return QStringLiteral("Added sheet cut to a plane of %1 face(s)%2")
          .arg(state.items(QStringLiteral("faces")).size())
          .arg(state.checked(QStringLiteral("flip")) ? QStringLiteral(" flipped") : QString());
    }
    if (cutSwept(state)) {
      const QString kind = cutProjected(state)
                               ? QStringLiteral("projected (%1)").arg(state.choice(QStringLiteral("surface")))
                               : QStringLiteral("straight");
      return QStringLiteral("Added %1 sheet cut of %2 profile(s) %3%4")
          .arg(kind)
          .arg(state.items(QStringLiteral("profiles")).size())
          .arg(sweptByDistance(state)  ? QStringLiteral("for ") + state.text(QStringLiteral("distance"))
               : sweptSymmetric(state) ? QStringLiteral("through all on both sides")
                                       : QStringLiteral("through all"))
          .arg(sweptFlips(state) && state.checked(QStringLiteral("straight_flip")) ? QStringLiteral(" flipped")
                                                                                   : QString());
    }
    return QStringLiteral("Added sheet cut of %1 profile(s) across %2 bend(s)%3")
        .arg(state.items(QStringLiteral("profiles")).size())
        .arg(state.items(QStringLiteral("bends")).size())
        .arg(state.items(QStringLiteral("stationary")).size() > 1 ? QStringLiteral(" on two faces") : QString());
  };
  return def;
}

// ---------------------------------------------------------------------------
// Perforate

CommandDef sheetPerforateCommand(const CommandContext& context) {
  CommandDef def;
  def.id = QStringLiteral("sheet.perforate");
  def.name = QObject::tr("Perforate");
  def.icon = QStringLiteral("perforate");
  def.tooltip = QObject::tr("Cuts a grid of holes through a sheet or within a sketch outline");
  def.keywords = {QStringLiteral("sheet metal"), QStringLiteral("hole"), QStringLiteral("grid")};
  def.featureType = QStringLiteral("sheet_perforate");
  def.inputs = {
      selectionInput(QStringLiteral("body"), QObject::tr("Body"), SelectKind::Body | SelectKind::Face, 1, 1)
          .withTooltip(QObject::tr("Pick a sheet-metal body or one of its faces"))
          .withAccepts([&context, isWall = takesSheetWalls(context)](const SelectionItem& item) {
            if (item.kind == SelectKind::Face) {
              return isPanelFace(item) || isBendFace(item) || isWall(item);
            }
            try {
              for (const QJsonValue& value : context.queryArray(QStringLiteral("sheet_bodies"))) {
                if (str(value.toObject(), "body") == item.owner) {
                  return true;
                }
              }
            } catch (const std::exception&) {
            }
            return false;
          })
          .withConvert([](const SelectionItem& item) {
            SelectionItem body{SelectKind::Body, item.owner, QString(), QString()};
            body.occurrence = item.occurrence;
            return body;
          }),
      valueInput(QStringLiteral("diameter"), QObject::tr("Diameter"), ValueKind::Length, QStringLiteral("5 mm"))
          .withStepMinimum(0.0, true)
          .withTooltip(QObject::tr("The diameter of each round hole")),
      valueInput(QStringLiteral("pitch"), QObject::tr("Pitch", "the spacing of a row"), ValueKind::Length, QStringLiteral("10 mm"))
          .withTooltip(QObject::tr("The distance between neighboring hole centers"))
          .withStepMinimum(0.0, true),
      valueInput(QStringLiteral("margin"), QObject::tr("Margin"), ValueKind::Length, QString())
          .withTooltip(QObject::tr("The clearance from the hole edges to the outline, cutouts and bends"))
          .withAuto([](const CommandState&, const CommandContext&) { return QObject::tr("Same as Diameter"); })
          .withStepMinimum(0.0),
      choiceInput(QStringLiteral("pattern"), QObject::tr("Pattern"),
                  {{QStringLiteral("staggered"), QStringLiteral("Staggered")},
                   {QStringLiteral("square"), QStringLiteral("Square")}},
                  QStringLiteral("staggered"))
          .withTooltip(QObject::tr("Staggered: each row offset from the last; Square: holes in rows and columns")),
      selectionInput(QStringLiteral("stationary"), QObject::tr("Fixed Panel"), SelectKind::Face, 0, 1)
          .withTooltip(QObject::tr("The flat face whose axes set the grid direction"))
          .withAccepts(isPanelFace)
          .withActiveAfterPreselection(), // after a sheet selected before (mitcad#3168)
      selectionInput(QStringLiteral("outline"), QObject::tr("Outline"), SelectKind::Profile, 0, 0)
          .withTooltip(QObject::tr("Closed profiles of a sketch on a flat face of the sheet"))
          .withWholeTexts(), // mitcad#7533
  };
  def.enabled = [&context] { return hasSheets(context); };
  def.build = [&context](const CommandState& state, const CommandContext&) {
    Built result;
    const QString body = state.items(QStringLiteral("body")).first().owner;
    result.def = {{QStringLiteral("type"), QStringLiteral("sheet_perforate")},
                  {QStringLiteral("body"), body},
                  {QStringLiteral("diameter"), state.expression(QStringLiteral("diameter"))},
                  {QStringLiteral("pitch"), state.expression(QStringLiteral("pitch"))},
                  {QStringLiteral("pattern"), state.choice(QStringLiteral("pattern"))}};
    if (!state.text(QStringLiteral("margin")).trimmed().isEmpty()) {
      result.def.insert(QStringLiteral("margin"), state.expression(QStringLiteral("margin")));
    }
    const Selection& fixed = state.items(QStringLiteral("stationary"));
    if (!fixed.isEmpty()) {
      if (fixed.first().owner != body) {
        return Built::failure(QObject::tr("Select a fixed panel on the chosen sheet."), QStringLiteral("stationary"));
      }
      const QJsonObject panel = pickedPanel(fixed.first(), context, result, QStringLiteral("stationary"));
      if (!result.error.isEmpty()) {
        return result;
      }
      result.def.insert(QStringLiteral("stationary"), panel);
    }
    const Selection& profiles = state.items(QStringLiteral("outline"));
    if (!profiles.isEmpty()) {
      result.def.insert(QStringLiteral("outline"),
                        QJsonObject{{QStringLiteral("profiles"), profileRefsOf(profiles, state, context)}});
    }
    return result;
  };
  // Its face found where the feature finds it (mitcad#5908).
  def.rolledBack = panelsRolledBack(def.name);
  def.load = [](const QJsonObject& feature, CommandState& state, const CommandContext& model) {
    const QString body = str(feature, "body");
    state.setItems(QStringLiteral("body"), {SelectionItem{SelectKind::Body, body, QString(), QString()}});
    for (const char* field : {"diameter", "pitch", "margin"}) {
      const QString id = key(field);
      if (feature.contains(id)) {
        loadValue(state, id, feature.value(id), feature, model);
      }
    }
    state.setChoice(QStringLiteral("pattern"), feature.value(QStringLiteral("pattern")).toString(QStringLiteral("staggered")));
    const QJsonObject fixed = feature.value(QStringLiteral("stationary")).toObject();
    if (!fixed.isEmpty()) {
      loadPanel(state, QStringLiteral("stationary"), body, fixed, model);
    }
    const QJsonObject outline = feature.value(QStringLiteral("outline")).toObject();
    loadProfiles(state, QStringLiteral("outline"), outline.value(QStringLiteral("profiles")).toArray());
  };
  return def;
}

// ---------------------------------------------------------------------------
// Flat Pattern: a document item, not a timeline feature (a model command).

CommandDef sheetFlatPatternCommand(const CommandContext& context) {
  CommandDef def;
  def.id = QStringLiteral("sheet.flat_pattern");
  def.name = QObject::tr("Flat Pattern");
  def.icon = QStringLiteral("flat-pattern");
  def.tooltip = QObject::tr("The whole sheet developed flat, for its drawing: a browser item under the body");
  def.keywords = {QStringLiteral("sheet metal"), QStringLiteral("unfold"), QStringLiteral("blank"),
                  QStringLiteral("dxf")};
  def.modelCommand = true;
  def.inputs = {
      selectionInput(QStringLiteral("face"), QObject::tr("Fixed Face"), SelectKind::Face | SelectKind::Body, 1, 1)
          .withTooltip(QObject::tr("A flat face of the sheet that the drawing is seen on, or the sheet's body"))
          // A lofted flange's or a contour roll's face picks its one panel
          // (mitcad#5356).
          .withAccepts([&context](const SelectionItem& item) {
            return item.kind == SelectKind::Body || isPanelSurface(item, context);
          }),
      choiceInput(QStringLiteral("reference_side"), QObject::tr("Seen From"), kSides, QStringLiteral("front"))
          .withTooltip(QObject::tr("The side of the sheet the drawing shows; bends up are folded towards it")),
      checkInput(QStringLiteral("shown"), QObject::tr("Show Flat"), false)
          .withTooltip(QObject::tr("The view shows the flat pattern in place of the folded body")),
  };
  def.enabled = [&context] { return hasSheets(context); };
  // An existing pattern's settings.
  def.init = [](CommandState& state, const CommandContext& model) {
    const Selection& items = state.items(QStringLiteral("face"));
    if (items.isEmpty()) {
      return;
    }
    try {
      for (const QJsonValue& value : model.queryArray(QStringLiteral("sheet_bodies"))) {
        const QJsonObject sheet = value.toObject();
        const QJsonObject flat = sheet.value(QStringLiteral("flat_pattern")).toObject();
        if (str(sheet, "body") == items.first().owner && !flat.isEmpty()) {
          state.setChoice(QStringLiteral("reference_side"), str(flat, "reference_side"));
          state.setChecked(QStringLiteral("shown"), flat.value(QStringLiteral("shown")).toBool());
        }
      }
    } catch (const std::exception&) {
    }
  };
  def.build = [&context](const CommandState& state, const CommandContext&) {
    Built result;
    const SelectionItem item = state.items(QStringLiteral("face")).first();
    QJsonObject command{{QStringLiteral("cmd"), QStringLiteral("set_flat_pattern")},
                        {QStringLiteral("body"), item.owner},
                        {QStringLiteral("reference_side"), state.choice(QStringLiteral("reference_side"))},
                        {QStringLiteral("shown"), state.checked(QStringLiteral("shown"))}};
    if (item.kind == SelectKind::Face) {
      const QJsonObject panel = pickedPanel(item, context, result, QStringLiteral("face"));
      if (!result.error.isEmpty()) {
        return result;
      }
      command.insert(QStringLiteral("stationary"), panel);
      // A lofted flange's or a contour roll's face: the blank lies in the
      // plane touching it (mitcad#5792).
      if (isLoftedSurface(item) || isRolledSurface(item, context)) {
        command.insert(QStringLiteral("face"), item.name);
      }
    }
    result.def = {{QStringLiteral("commands"), QJsonArray{command}}, {QStringLiteral("label"), QObject::tr("Flat Pattern")}};
    return result;
  };
  def.describe = [](const CommandState& state, const CommandContext& model) {
    const QString body = state.items(QStringLiteral("face")).first().owner;
    QString status;
    try {
      const QJsonObject flat = model.queryObject({{QStringLiteral("query"), QStringLiteral("flat_pattern")},
                                                  {QStringLiteral("body"), body}});
      status = str(flat, "status");
      if (status == QStringLiteral("valid")) {
        status += QStringLiteral(", area %1 mm2, %2 bend(s)")
                      .arg(number(flat.value(QStringLiteral("area")).toDouble()))
                      .arg(flat.value(QStringLiteral("bends")).toArray().size());
      }
    } catch (const std::exception&) {
    }
    return QStringLiteral("Flat pattern of %1: %2").arg(model.bodyName(body), status);
  };
  return def;
}

// ---------------------------------------------------------------------------
// Bend Order (mitcad#3124; the model's `set_bend_order`): the order a press
// brake makes the bends in, kept with the Flat Pattern (a model command).

namespace {

// A bend as the panel names it: its feature, and which of its bends when
// the feature made more than one.
QString bendWords(const QJsonObject& bend, const CommandContext& context) {
  const QString name = context.featureName(str(bend, "feature"));
  const int slot = bend.value(QStringLiteral("slot")).toInt();
  return slot == 0 ? name : QObject::tr("%1, bend %2").arg(name).arg(slot + 1);
}

// The sheet's bends as they are numbered now (the bend table's order), in
// words: "1 Flange1, 2 Flange2"; whether the order is set or automatic.
InputNote bendOrderNote(const CommandState& state, const CommandContext& context) {
  const auto said = [](const QString& text) {
    InputNote note;
    note.text = text;
    return note;
  };
  const Selection& picks = state.items(QStringLiteral("bends"));
  if (picks.isEmpty()) {
    return said(QObject::tr("Pick the bends in the order they are made."));
  }
  const QString body = picks.first().owner;
  QStringList numbered;
  bool set = false;
  try {
    const QJsonObject table = context.queryObject(
        {{QStringLiteral("query"), QStringLiteral("bend_table")}, {QStringLiteral("body"), body}});
    int last = 0;
    for (const QJsonValue& value : table.value(QStringLiteral("rows")).toArray()) {
      const QJsonObject row = value.toObject();
      const int order = row.value(QStringLiteral("order")).toInt();
      if (order != last) {
        numbered << QStringLiteral("%1 %2").arg(order).arg(bendWords(row.value(QStringLiteral("bend")).toObject(), context));
        last = order;
      }
    }
    const QJsonObject flat = context.queryObject(
        {{QStringLiteral("query"), QStringLiteral("flat_pattern")}, {QStringLiteral("body"), body}});
    set = flat.value(QStringLiteral("bend_order")).toObject().value(QStringLiteral("set")).toBool();
  } catch (const std::exception&) {
    return said(QObject::tr("The bends cannot be numbered while the sheet's Flat Pattern cannot be made."));
  }
  if (numbered.isEmpty()) {
    return said(QObject::tr("The sheet has no bend lines on its Flat Pattern."));
  }
  const QString now = numbered.join(QStringLiteral(", "));
  return said(set ? QObject::tr("Now: %1").arg(now) : QObject::tr("Now, automatic: %1").arg(now));
}

// The bend lines of the sheets the view shows flat (mitcad#3379), for the
// numbers and picks of Bend Order on them: the shown Flat Pattern's faces
// are one flat face over its bends, so the lines and their numbered dots
// are drawn over the view and a click on a dot picks the bend.
struct FlatBendLine {
  QJsonObject bend;  // {"feature", "slot"}
  int element = 0;   // the dot's element: its place among the lines of every sheet, from 1
  std::vector<std::vector<gp_Pnt>> pieces; // its centre lines, at each placement of the body
  std::vector<gp_Pnt> dots;                // the middle of its longest piece, at each placement
};

struct FlatSheet {
  QString body;
  QList<QJsonObject> order;     // its bends as they are numbered now
  QList<QJsonObject> automatic; // and in their automatic order
  std::vector<FlatBendLine> lines;
};

// Whether the view shows a body's placement under Isolate (as
// MainWindow::isIsolated decides).
bool shownAlone(const Selection& isolation, const QString& body, const QString& occurrence) {
  if (isolation.isEmpty()) {
    return true;
  }
  return std::any_of(isolation.begin(), isolation.end(), [&](const SelectionItem& item) {
    if (item.kind == SelectKind::Body) {
      return item.owner == body && item.occurrence == occurrence;
    }
    return item.kind == SelectKind::Component &&
           (occurrence == item.occurrence || occurrence.startsWith(item.occurrence + QLatin1Char('/')));
  });
}

gp_Vec flatVector(const QJsonValue& value) {
  const QJsonArray v = value.toArray();
  return gp_Vec(v.at(0).toDouble(), v.at(1).toDouble(), v.at(2).toDouble());
}

// The sheets shown flat with a valid Flat Pattern, each with the bend lines
// the bend table numbers (those with a centre line), in design coordinates
// where the view shows the body. Empty when no sheet is shown flat.
std::vector<FlatSheet> shownFlatSheets(const CommandContext& context) {
  std::vector<FlatSheet> sheets;
  QStringList bodies;
  for (const QJsonValue& value : context.queryArray(QStringLiteral("sheet_bodies"))) {
    const QJsonObject sheet = value.toObject();
    const QJsonObject flat = sheet.value(QStringLiteral("flat_pattern")).toObject();
    if (flat.value(QStringLiteral("shown")).toBool() && str(flat, "status") == QStringLiteral("valid")) {
      bodies << str(sheet, "body");
    }
  }
  if (bodies.isEmpty()) {
    return sheets;
  }
  // Where the view shows each of them: the visible placements.
  QHash<QString, std::vector<gp_Trsf>> placements;
  for (const QJsonValue& value : context.queryArray(QStringLiteral("instances"))) {
    const QJsonObject instance = value.toObject();
    const QString body = str(instance, "body");
    if (!bodies.contains(body) || !instance.value(QStringLiteral("visible")).toBool(true)) {
      continue;
    }
    QStringList path;
    for (const QJsonValue& occurrence : instance.value(QStringLiteral("path")).toArray()) {
      path << occurrence.toString();
    }
    if (shownAlone(context.isolation(), body, path.join(QLatin1Char('/')))) {
      placements[body].push_back(trsfOf(instance.value(QStringLiteral("transform")).toArray()));
    }
  }
  int element = 0;
  for (const QString& body : std::as_const(bodies)) {
    const QJsonObject pattern = context.queryObject(
        {{QStringLiteral("query"), QStringLiteral("flat_pattern")}, {QStringLiteral("body"), body}});
    FlatSheet sheet;
    sheet.body = body;
    const QJsonObject order = pattern.value(QStringLiteral("bend_order")).toObject();
    for (const QJsonValue& value : order.value(QStringLiteral("bends")).toArray()) {
      sheet.order << value.toObject().value(QStringLiteral("bend")).toObject();
    }
    for (const QJsonValue& value : order.value(QStringLiteral("automatic")).toArray()) {
      sheet.automatic << value.toObject();
    }
    // Flat coordinates onto the viewed surface, in the body's coordinates
    // (the `flat_pattern` query's `frame`).
    const QJsonObject frame = pattern.value(QStringLiteral("frame")).toObject();
    const gp_Vec origin = flatVector(frame.value(QStringLiteral("origin")));
    const gp_Vec xAxis = flatVector(frame.value(QStringLiteral("x_axis")));
    const gp_Vec yAxis = flatVector(frame.value(QStringLiteral("y_axis")));
    const auto at = [&](const QJsonValue& point) {
      const QJsonArray uv = point.toArray();
      return gp_Pnt((origin + xAxis * uv.at(0).toDouble() + yAxis * uv.at(1).toDouble()).XYZ());
    };
    for (const QJsonValue& value : pattern.value(QStringLiteral("bends")).toArray()) {
      const QJsonObject flatBend = value.toObject();
      const QJsonArray centre = flatBend.value(QStringLiteral("centerlines")).toArray();
      if (centre.isEmpty()) {
        continue; // no line on the pattern: not numbered
      }
      FlatBendLine line;
      line.bend = flatBend.value(QStringLiteral("bend")).toObject();
      line.element = ++element;
      for (const gp_Trsf& placement : placements.value(body)) {
        double longest = -1.0;
        gp_Pnt dot;
        for (const QJsonValue& piece : centre) {
          const gp_Pnt start = at(piece.toObject().value(QStringLiteral("start"))).Transformed(placement);
          const gp_Pnt end = at(piece.toObject().value(QStringLiteral("end"))).Transformed(placement);
          line.pieces.push_back({start, end});
          if (start.Distance(end) > longest) {
            longest = start.Distance(end);
            dot = gp_Pnt((start.XYZ() + end.XYZ()) / 2.0);
          }
        }
        line.dots.push_back(dot);
      }
      sheet.lines.push_back(std::move(line));
    }
    sheets.push_back(std::move(sheet));
  }
  return sheets;
}

// The bends picked on a sheet, in their order (the model's answer for each
// pick; a pick it cannot tell is left out, OK says why).
QList<QJsonObject> pickedBendsOf(const QString& body, const CommandState& state, const CommandContext& context) {
  QList<QJsonObject> bends;
  for (const SelectionItem& item : state.items(QStringLiteral("bends"))) {
    if (item.owner != body) {
      continue;
    }
    Built built;
    const QJsonObject bend = pickedBend(item, context, built, QStringLiteral("bends"));
    if (built.error.isEmpty() && !bend.isEmpty()) {
      bends << bend;
    }
  }
  return bends;
}

// A sheet's bends in the order OK gives them (mitcad#3379), as the model's
// `set_bend_order` makes it (sheet/bend_order.rs, `reordered`): the picks
// numbered from First Number on, the other bends in their order around
// them; the automatic order with Automatic Order checked on the picked
// sheet. The order now for a sheet without picks, and while the picks
// cannot be numbered so (a bend twice, a first number without room: the
// panel says why on OK).
QList<QJsonObject> orderAfterOk(const FlatSheet& sheet, const QList<QJsonObject>& picked, const CommandState& state) {
  if (picked.isEmpty()) {
    return sheet.order;
  }
  if (state.checked(QStringLiteral("automatic"))) {
    return sheet.automatic.isEmpty() ? sheet.order : sheet.automatic;
  }
  for (qsizetype i = 0; i < picked.size(); ++i) {
    if (!sheet.order.contains(picked.at(i)) || picked.mid(0, i).contains(picked.at(i))) {
      return sheet.order;
    }
  }
  const double first = state.value(QStringLiteral("first"));
  const qsizetype last = sheet.order.size() + 1 - picked.size();
  if (!std::isfinite(first) || first < 1.0 || std::abs(first - std::round(first)) > 1e-9 ||
      std::lround(first) > last) {
    return sheet.order;
  }
  QList<QJsonObject> others;
  for (const QJsonObject& bend : sheet.order) {
    if (!picked.contains(bend)) {
      others << bend;
    }
  }
  const qsizetype before = static_cast<qsizetype>(std::lround(first)) - 1;
  return others.mid(0, before) + picked + others.mid(before);
}

} // namespace

CommandDef sheetBendOrderCommand(const CommandContext& context) {
  CommandDef def;
  def.id = QStringLiteral("sheet.bend_order");
  def.name = QObject::tr("Bend Order");
  def.icon = QStringLiteral("sheet-bend-order");
  def.tooltip = QObject::tr("Numbers the bends in the order a press brake makes them");
  def.keywords = {QStringLiteral("sheet metal"), QStringLiteral("bend sequence"), QStringLiteral("press brake"),
                  QStringLiteral("bend table")};
  def.modelCommand = true;
  // On a sheet the view shows flat (mitcad#3379): a numbered dot on each
  // bend line, its number the one OK gives it, filled while the bend is
  // picked; a click on it picks the bend, or takes it out again. The
  // numbers are logged when they change, for UI tests.
  const auto logged = std::make_shared<QString>();
  InputDef bendPicks =
      selectionInput(QStringLiteral("bends"), QObject::tr("Bends"), SelectKind::Face, 1, 0)
          .withTooltip(
              QObject::tr("Faces of the bends, or their dots on a sheet shown flat, in the order they are made"))
          .withAccepts(isBendFace)
          .withOrdered()
          .withToggles([&context, logged](const CommandState& state, const CommandContext&, const QJsonObject&) {
            std::vector<Manipulator> dots;
            QStringList words;
            for (const FlatSheet& sheet : shownFlatSheets(context)) {
              const QList<QJsonObject> picked = pickedBendsOf(sheet.body, state, context);
              const QList<QJsonObject> order = orderAfterOk(sheet, picked, state);
              for (const FlatBendLine& line : sheet.lines) {
                const qsizetype number = order.indexOf(line.bend) + 1;
                if (number > 0) {
                  words << QStringLiteral("%1 %2").arg(bendWords(line.bend, context)).arg(number);
                }
                for (const gp_Pnt& at : line.dots) {
                  Manipulator dot;
                  dot.kind = Manipulator::Kind::Toggle;
                  dot.origin = at;
                  dot.element = line.element;
                  dot.on = picked.contains(line.bend);
                  dot.text = number > 0 ? QString::number(number) : QString();
                  dots.push_back(dot);
                }
              }
            }
            const QString now = words.join(QStringLiteral(", "));
            if (now != *logged) {
              *logged = now;
              qDebug().noquote() << QStringLiteral("Bend Order numbers on the Flat Pattern: %1")
                                        .arg(now.isEmpty() ? QStringLiteral("none") : now);
            }
            return dots;
          })
          .withToggledItem([&context](int element, const CommandState& state,
                                      const CommandContext&) -> std::optional<SelectionItem> {
            for (const FlatSheet& sheet : shownFlatSheets(context)) {
              for (const FlatBendLine& line : sheet.lines) {
                if (line.element != element) {
                  continue;
                }
                // The pick that has the bend already, so that the click
                // takes it out again (a face of it picked on the folded
                // body too).
                for (const SelectionItem& item : state.items(QStringLiteral("bends"))) {
                  Built built;
                  if (item.owner == sheet.body &&
                      pickedBend(item, context, built, QStringLiteral("bends")) == line.bend &&
                      built.error.isEmpty()) {
                    return item;
                  }
                }
                return bendSurface(sheet.body, line.bend, context);
              }
            }
            return std::nullopt;
          });
  bendPicks.togglesUnpreviewed = true; // a model command has no preview
  def.inputs = {
      bendPicks,
      valueInput(QStringLiteral("first"), QObject::tr("First Number"), ValueKind::Unitless, QStringLiteral("1"))
          .withTooltip(QObject::tr("The number the first picked bend takes; one bend with a number moves it there"))
          .withStepMinimum(1.0),
      checkInput(QStringLiteral("automatic"), QObject::tr("Automatic Order"), false)
          .withTooltip(QObject::tr("Numbers the picked sheet's bends from the outside in again, as before any change")),
      noteInput(QStringLiteral("order"), [&context](const CommandState& state) { return bendOrderNote(state, context); },
                nullptr, QObject::tr("Order")),
  };
  // The bend lines of the sheets shown flat, under their dots (mitcad#3379).
  def.viewLines = [&context](const CommandState&, const CommandContext&) {
    std::vector<std::vector<gp_Pnt>> lines;
    for (const FlatSheet& sheet : shownFlatSheets(context)) {
      for (const FlatBendLine& line : sheet.lines) {
        lines.insert(lines.end(), line.pieces.begin(), line.pieces.end());
      }
    }
    return lines;
  };
  // Each panel logs its numbers once at least.
  def.init = [logged](CommandState&, const CommandContext&) { logged->clear(); };
  def.enabled = [&context] { return hasSheets(context); };
  def.build = [&context](const CommandState& state, const CommandContext&) {
    Built result;
    const Selection& picks = state.items(QStringLiteral("bends"));
    if (picks.isEmpty()) {
      return Built::failure(QObject::tr("Select faces of bends, or the dots on the bend lines of a sheet shown flat."),
                            QStringLiteral("bends"));
    }
    const QString body = picks.first().owner;
    QJsonObject command{{QStringLiteral("cmd"), QStringLiteral("set_bend_order")}, {QStringLiteral("body"), body}};
    if (state.checked(QStringLiteral("automatic"))) {
      command.insert(QStringLiteral("automatic"), true);
    } else {
      QJsonArray bends;
      for (const SelectionItem& item : picks) {
        if (item.owner != body) {
          return Built::failure(QObject::tr("Select bends of the same sheet."), QStringLiteral("bends"));
        }
        const QJsonObject bend = pickedBend(item, context, result, QStringLiteral("bends"));
        if (!result.error.isEmpty()) {
          return result;
        }
        if (bends.contains(bend)) {
          return Built::failure(QObject::tr("Pick each bend once."), QStringLiteral("bends"));
        }
        bends.append(bend);
      }
      const double first = state.value(QStringLiteral("first"));
      if (!std::isfinite(first) || first < 1.0 || std::abs(first - std::round(first)) > 1e-9) {
        return Built::failure(QObject::tr("The first number is a whole number from 1 on."), QStringLiteral("first"));
      }
      command.insert(QStringLiteral("bends"), bends);
      command.insert(QStringLiteral("first"), static_cast<int>(std::lround(first)));
    }
    result.def = {{QStringLiteral("commands"), QJsonArray{command}}, {QStringLiteral("label"), QObject::tr("Bend Order")}};
    return result;
  };
  def.describe = [](const CommandState& state, const CommandContext& model) {
    const Selection& picks = state.items(QStringLiteral("bends"));
    const QString body = picks.isEmpty() ? QString() : picks.first().owner;
    if (state.checked(QStringLiteral("automatic"))) {
      return QStringLiteral("Bend order of %1: automatic").arg(model.bodyName(body));
    }
    return QStringLiteral("Bend order of %1: %2 bend(s) numbered from %3")
        .arg(model.bodyName(body))
        .arg(picks.size())
        .arg(number(state.value(QStringLiteral("first"))));
  };
  return def;
}

// ---------------------------------------------------------------------------
// Lofted Flange (mitcad#2512; the model's `sheet_lofted_flange`): a
// transition made as sheet between two sketch profiles, of flat facets bent
// on a press brake or formed smooth.

namespace {

// The labels translated by their own tr() when the command is made.
Choices loftedMethods() {
  return {{QStringLiteral("press_brake"), QStringLiteral("Press Brake")},
          {QStringLiteral("die_formed"), QStringLiteral("Die Formed")}};
}

// How a press brake's facets are sized (the model's `facets` or
// `chord_tolerance`).
Choices facetSizes() {
  return {{QStringLiteral("count"), QStringLiteral("Count")},
          {QStringLiteral("chord"), QStringLiteral("Chord Tolerance")}};
}

// A profile's picks as the model's profile: one region of a sketch, or
// curves of one sketch; false (with `built` failed on `input`) otherwise.
bool loftedProfile(const Selection& picked, const QString& input, QJsonObject& profile, Built& built) {
  if (picked.isEmpty()) {
    built = Built::failure(QObject::tr("Select a profile, or curves of a sketch."), input);
    return false;
  }
  const SelectionItem& first = picked.first();
  if (first.kind == SelectKind::Profile) {
    if (picked.size() > 1) {
      built = Built::failure(QObject::tr("Select one profile, or curves of one sketch."), input);
      return false;
    }
    profile = {{QStringLiteral("sketch"), first.owner}, {QStringLiteral("region"), first.name}};
    return true;
  }
  QJsonArray curves;
  for (const SelectionItem& item : picked) {
    if (item.kind != SelectKind::SketchCurve || item.owner != first.owner) {
      built = Built::failure(QObject::tr("Select one profile, or curves of one sketch."), input);
      return false;
    }
    curves.append(item.name);
  }
  profile = {{QStringLiteral("sketch"), first.owner}, {QStringLiteral("curves"), curves}};
  return true;
}

// The picks of a stored profile.
Selection loftedItems(const QJsonObject& profile, const CommandContext& context) {
  const QString sketch = str(profile, "sketch");
  Selection items;
  if (profile.contains(QStringLiteral("region"))) {
    items.append(itemOf(QJsonObject{{QStringLiteral("sketch"), sketch},
                                    {QStringLiteral("region"), profile.value(QStringLiteral("region"))}},
                        context));
    return items;
  }
  for (const QJsonValue& curve : profile.value(QStringLiteral("curves")).toArray()) {
    items.append(itemOf(QJsonObject{{QStringLiteral("sketch"), sketch}, {QStringLiteral("curve"), curve}}, context));
  }
  return items;
}

bool pressBrake(const CommandState& s) { return s.choice(QStringLiteral("method")) == QStringLiteral("press_brake"); }

// Press brake with bends (mitcad#2560), which may meet in a point and take
// a corner relief there (mitcad#2576).
bool loftedBends(const CommandState& s) { return pressBrake(s) && s.checked(QStringLiteral("bends")); }

// Die formed and laid flat approximately, by triangulation (mitcad#2560).
bool loftedApproximate(const CommandState& s) {
  return !pressBrake(s) && s.choice(QStringLiteral("development")) == QStringLiteral("triangulated");
}

} // namespace

CommandDef sheetLoftedFlangeCommand(const CommandContext& context) {
  CommandDef def;
  def.id = QStringLiteral("sheet.lofted_flange");
  def.name = QObject::tr("Lofted Flange");
  def.icon = QStringLiteral("sheet-lofted-flange");
  def.tooltip = QObject::tr("A transition of sheet between two profiles, of flat facets or formed smooth");
  def.keywords = {QStringLiteral("sheet metal"), QStringLiteral("loft"),   QStringLiteral("transition"),
                  QStringLiteral("duct"),        QStringLiteral("hopper"), QStringLiteral("hood"),
                  QStringLiteral("square to round")};
  def.featureType = QStringLiteral("sheet_lofted_flange");
  const auto own = [](const CommandState& s) { return s.choice(QStringLiteral("rules")) == QStringLiteral("new"); };
  const auto byCount = [](const CommandState& s) {
    return pressBrake(s) && s.choice(QStringLiteral("facet_size")) == QStringLiteral("count");
  };
  const auto byChord = [](const CommandState& s) {
    return pressBrake(s) && s.choice(QStringLiteral("facet_size")) == QStringLiteral("chord");
  };
  const auto ownSeam = [](const CommandState& s) { return s.checked(QStringLiteral("custom_seam")); };
  const auto ownGap = [](const CommandState& s) { return s.checked(QStringLiteral("custom_gap")); };
  def.inputs = {
      selectionInput(QStringLiteral("first"), QObject::tr("First Profile"), SelectKind::Profile | SelectKind::SketchCurve,
                     1, 0)
          .withTooltip(QObject::tr("A profile, or curves of one sketch joined end to end")),
      selectionInput(QStringLiteral("second"), QObject::tr("Second Profile"),
                     SelectKind::Profile | SelectKind::SketchCurve, 1, 0)
          .withTooltip(QObject::tr("The other end: closed if the first is closed, open if it is open")),
      choiceInput(QStringLiteral("method"), QObject::tr("Method"), loftedMethods(), QStringLiteral("press_brake"))
          .withTooltip(QObject::tr("Press Brake: flat facets folded at bend lines; Die Formed: formed smooth")),
      choiceInput(QStringLiteral("facet_size"), QObject::tr("Facets By"), facetSizes(), QStringLiteral("count"))
          .withTooltip(QObject::tr("A count of facets for each rounded region, or a chord tolerance"))
          .withVisible(pressBrake),
      valueInput(QStringLiteral("facets"), QObject::tr("Facets"), ValueKind::Unitless, QStringLiteral("4"))
          .withStepMinimum(1.0)
          .withTooltip(QObject::tr("The flat facets of each region about a corner or an arc"))
          .withVisible(byCount),
      valueInput(QStringLiteral("chord_tolerance"), QObject::tr("Chord Tolerance"), ValueKind::Length,
                 QStringLiteral("0.5 mm"))
          .withStepMinimum(0.0, true)
          .withTooltip(QObject::tr("As few facets as stay within this distance of the arcs"))
          .withVisible(byChord),
      // mitcad#2560: bends of the rules' radius; die formed profiles
      // without a surface that lies flat, by triangulation.
      checkInput(QStringLiteral("bends"), QObject::tr("Bends"), false)
          .withTooltip(QObject::tr("On: the folds are bends of the rules' bend radius; off: sharp folds"))
          .withVisible(pressBrake),
      // mitcad#2576: the corner relief where bends meet in a point.
      checkInput(QStringLiteral("custom_relief"), QObject::tr("Own Corner Relief"), false)
          .withTooltip(QObject::tr("Off: where bends meet in a point, the rules' corner relief opens there"))
          .withVisible(loftedBends),
      valueInput(QStringLiteral("relief"), QObject::tr("Corner Relief"), ValueKind::Length, QStringLiteral("8 mm"))
          .withStepMinimum(0.0, true)
          .withTooltip(QObject::tr("How far from a point where bends meet its relief cuts across the facets"))
          .withVisible([](const CommandState& s) {
            return loftedBends(s) && s.checked(QStringLiteral("custom_relief"));
          }),
      choiceInput(QStringLiteral("development"), QObject::tr("Development"), kConvertDevelopments,
                  QStringLiteral("exact"))
          .withTooltip(QObject::tr("Exact: lies flat as it is. Approximate: other profiles, by triangulation"))
          .withVisible([](const CommandState& s) { return !pressBrake(s); }),
      valueInput(QStringLiteral("triangles"), QObject::tr("Triangles"), ValueKind::Unitless, QStringLiteral("64"))
          .withStepMinimum(2)
          .withTooltip(QObject::tr("The triangles it is laid flat in: more, closer to its surface"))
          .withVisible(loftedApproximate),
      checkInput(QStringLiteral("custom_seam"), QObject::tr("Own Seam"), false)
          .withTooltip(QObject::tr("Off: a closed transition opens along the shortest line between its profiles")),
      valueInput(QStringLiteral("seam"), QObject::tr("Seam"), ValueKind::Unitless, QStringLiteral("0"))
          .withStepMinimum(0.0)
          .withTooltip(QObject::tr("Where the seam runs from: a fraction of the first profile's length, 0 to 1"))
          .withVisible(ownSeam),
      checkInput(QStringLiteral("custom_gap"), QObject::tr("Own Gap"), false)
          .withTooltip(QObject::tr("Off: the gap at the seam is the sheet's thickness")),
      valueInput(QStringLiteral("gap"), QObject::tr("Gap"), ValueKind::Length, QStringLiteral("1 mm"))
          .withStepMinimum(0.0, true)
          .withTooltip(QObject::tr("The gap at the seam of a closed transition"))
          .withVisible(ownGap),
      flipInput(QStringLiteral("flip"), QObject::tr("Flip")),
      rulesInput(context),
      editingInput(),
  };
  def.inputs += ruleInputs(own, false);
  def.enabled = [&context] { return hasSketches(context); };
  def.init = startRules;
  def.build = [](const CommandState& state, const CommandContext& model) {
    Built result;
    QJsonObject first;
    QJsonObject second;
    if (!loftedProfile(state.items(QStringLiteral("first")), QStringLiteral("first"), first, result) ||
        !loftedProfile(state.items(QStringLiteral("second")), QStringLiteral("second"), second, result)) {
      return result;
    }
    result.def = {{QStringLiteral("type"), QStringLiteral("sheet_lofted_flange")},
                  {QStringLiteral("rules"), rulesValue(state, model)},
                  {QStringLiteral("profiles"), QJsonArray{first, second}}};
    if (pressBrake(state)) {
      if (state.choice(QStringLiteral("facet_size")) == QStringLiteral("chord")) {
        result.def.insert(QStringLiteral("chord_tolerance"), state.expression(QStringLiteral("chord_tolerance")));
      } else {
        result.def.insert(QStringLiteral("facets"), state.expression(QStringLiteral("facets")));
      }
      if (state.checked(QStringLiteral("bends"))) {
        result.def.insert(QStringLiteral("bends"), true);
        if (state.checked(QStringLiteral("custom_relief"))) {
          result.def.insert(QStringLiteral("relief"), state.expression(QStringLiteral("relief")));
        }
      }
    } else {
      result.def.insert(QStringLiteral("method"), QStringLiteral("die_formed"));
      if (loftedApproximate(state)) {
        result.def.insert(QStringLiteral("development"), QStringLiteral("triangulated"));
        result.def.insert(QStringLiteral("triangles"), state.expression(QStringLiteral("triangles")));
      }
    }
    if (state.checked(QStringLiteral("custom_seam"))) {
      result.def.insert(QStringLiteral("seam"), state.expression(QStringLiteral("seam")));
    }
    if (state.checked(QStringLiteral("custom_gap"))) {
      result.def.insert(QStringLiteral("gap"), state.expression(QStringLiteral("gap")));
    }
    if (state.checked(QStringLiteral("flip"))) {
      result.def.insert(QStringLiteral("flip"), true);
    }
    return result;
  };
  def.load = [](const QJsonObject& feature, CommandState& state, const CommandContext& model) {
    const QJsonArray profiles = feature.value(QStringLiteral("profiles")).toArray();
    state.setItems(QStringLiteral("first"), loftedItems(profiles.at(0).toObject(), model));
    state.setItems(QStringLiteral("second"), loftedItems(profiles.at(1).toObject(), model));
    state.setChoice(QStringLiteral("rules"), str(feature, "rules"));
    state.setChecked(QStringLiteral("editing"), true);
    state.setChoice(QStringLiteral("method"), feature.value(QStringLiteral("method")).toString(QStringLiteral("press_brake")));
    if (feature.contains(QStringLiteral("chord_tolerance"))) {
      state.setChoice(QStringLiteral("facet_size"), QStringLiteral("chord"));
      loadValue(state, QStringLiteral("chord_tolerance"), feature.value(QStringLiteral("chord_tolerance")), feature,
                model);
    } else {
      state.setChoice(QStringLiteral("facet_size"), QStringLiteral("count"));
      if (feature.contains(QStringLiteral("facets"))) {
        loadValue(state, QStringLiteral("facets"), feature.value(QStringLiteral("facets")), feature, model);
      }
    }
    state.setChecked(QStringLiteral("custom_seam"), feature.contains(QStringLiteral("seam")));
    if (feature.contains(QStringLiteral("seam"))) {
      loadValue(state, QStringLiteral("seam"), feature.value(QStringLiteral("seam")), feature, model);
    }
    state.setChecked(QStringLiteral("custom_gap"), feature.contains(QStringLiteral("gap")));
    if (feature.contains(QStringLiteral("gap"))) {
      loadValue(state, QStringLiteral("gap"), feature.value(QStringLiteral("gap")), feature, model);
    }
    state.setChecked(QStringLiteral("flip"), feature.value(QStringLiteral("flip")).toBool());
    state.setChecked(QStringLiteral("bends"), feature.value(QStringLiteral("bends")).toBool());
    state.setChecked(QStringLiteral("custom_relief"), feature.contains(QStringLiteral("relief")));
    if (feature.contains(QStringLiteral("relief"))) {
      loadValue(state, QStringLiteral("relief"), feature.value(QStringLiteral("relief")), feature, model);
    }
    state.setChoice(QStringLiteral("development"),
                    feature.value(QStringLiteral("development")).toString(QStringLiteral("exact")));
    loadCount(state, QStringLiteral("triangles"), feature.value(QStringLiteral("triangles")), feature, model);
  };
  def.describe = [](const CommandState& state, const CommandContext&) {
    if (!pressBrake(state)) {
      return loftedApproximate(state)
                 ? QStringLiteral("Added lofted flange, die formed, laid flat by %1 triangles")
                       .arg(state.expression(QStringLiteral("triangles")))
                 : QStringLiteral("Added lofted flange, die formed");
    }
    const QString bends = state.checked(QStringLiteral("bends")) ? QStringLiteral(", with bends") : QString();
    return state.choice(QStringLiteral("facet_size")) == QStringLiteral("chord")
               ? QStringLiteral("Added lofted flange, press brake, chord tolerance %1%2")
                     .arg(text(state, "chord_tolerance"), bends)
               : QStringLiteral("Added lofted flange, press brake, %1 facets per region%2")
                     .arg(text(state, "facets"), bends);
  };
  return def;
}

// ---------------------------------------------------------------------------
// Bead (mitcad#2645; the model's `sheet_bead`): stiffening ribs pressed into
// a flat face of a sheet along sketch lines and arcs on that face.

namespace {

// Their labels for the catalogues: the panel translates them in the
// context Choice (choiceLabel, framework/CommandPanel.cpp).
const Choices kBeadProfiles = {{QStringLiteral("round"), QStringLiteral("Round")},
                               {QStringLiteral("u"), QStringLiteral("U")},
                               {QStringLiteral("v"), QStringLiteral("V")},
                               {QStringLiteral("trapezoid"), QStringLiteral("Trapezoid")}};
const Choices kBeadDirections = {{QStringLiteral("out"), QStringLiteral("Out of the Face")},
                                 {QStringLiteral("in"), QStringLiteral("Into the Face")}};
const Choices kBeadEnds = {{QStringLiteral("round"), QStringLiteral("Round")},
                           {QStringLiteral("run_out"), QStringLiteral("Run-Out")}};
[[maybe_unused]] constexpr const char* kBeadLabels[] = {
    QT_TRANSLATE_NOOP("Choice", "U"),           QT_TRANSLATE_NOOP("Choice", "V"),
    QT_TRANSLATE_NOOP("Choice", "Trapezoid"),   QT_TRANSLATE_NOOP("Choice", "Out of the Face"),
    QT_TRANSLATE_NOOP("Choice", "Into the Face"), QT_TRANSLATE_NOOP("Choice", "Run-Out")};

bool isBeadCurve(const SelectionItem& item) {
  return item.geometry == QStringLiteral("line") || item.geometry == QStringLiteral("arc") ||
         item.geometry == QStringLiteral("circle");
}

} // namespace

CommandDef sheetBeadCommand(const CommandContext& context) {
  CommandDef def;
  def.id = QStringLiteral("sheet.bead");
  def.name = QObject::tr("Bead");
  def.icon = QStringLiteral("sheet-bead");
  def.tooltip = QObject::tr("Presses stiffening ribs into a flat face along sketch lines and arcs on it");
  def.keywords = {QStringLiteral("sheet metal"), QStringLiteral("rib"), QStringLiteral("stiffener"),
                  QStringLiteral("form"), QStringLiteral("press")};
  def.featureType = QStringLiteral("sheet_bead");
  const auto trapezoid = [](const CommandState& s) {
    return s.choice(QStringLiteral("profile")) == QStringLiteral("trapezoid");
  };
  const auto runOut = [](const CommandState& s) {
    return s.choice(QStringLiteral("ends")) == QStringLiteral("run_out");
  };
  const auto ownRadius = [](const CommandState& s) { return s.checked(QStringLiteral("custom_radius")); };
  def.inputs = {
      selectionInput(QStringLiteral("body"), QObject::tr("Body"), SelectKind::Body | SelectKind::Face, 1, 1)
          .withTooltip(QObject::tr("Pick a sheet-metal body or one of its faces"))
          .withAccepts([&context](const SelectionItem& item) {
            if (item.kind == SelectKind::Face) {
              return isPanelFace(item);
            }
            try {
              for (const QJsonValue& value : context.queryArray(QStringLiteral("sheet_bodies"))) {
                if (str(value.toObject(), "body") == item.owner) {
                  return true;
                }
              }
            } catch (const std::exception&) {
            }
            return false;
          })
          .withConvert([](const SelectionItem& item) {
            SelectionItem body{SelectKind::Body, item.owner, QString(), QString()};
            body.occurrence = item.occurrence;
            return body;
          }),
      selectionInput(QStringLiteral("curves"), QObject::tr("Center Lines"), SelectKind::SketchCurve, 1, 0)
          .withTooltip(QObject::tr("Lines and arcs of a sketch on a flat face, joined end to end"))
          .withAccepts(isBeadCurve),
      choiceInput(QStringLiteral("profile"), QObject::tr("Profile"), kBeadProfiles, QStringLiteral("round"))
          .withTooltip(QObject::tr("The shape across the bead: round, U, V or trapezoid")),
      valueInput(QStringLiteral("width"), QObject::tr("Width"), ValueKind::Length, QStringLiteral("10 mm"))
          .withStepMinimum(0.0, true)
          .withTooltip(QObject::tr("Across the bead on the face, between its edges")),
      valueInput(QStringLiteral("depth"), QObject::tr("Depth"), ValueKind::Length, QStringLiteral("3 mm"))
          .withStepMinimum(0.0, true)
          .withTooltip(QObject::tr("From the face to the bead's crown")),
      valueInput(QStringLiteral("angle"), QObject::tr("Flank Angle"), ValueKind::Angle, QStringLiteral("60 deg"))
          .withTooltip(QObject::tr("The angle of the trapezoid's flanks to the face"))
          .withVisible(trapezoid),
      choiceInput(QStringLiteral("direction"), QObject::tr("Direction"), kBeadDirections, QStringLiteral("out"))
          .withTooltip(QObject::tr("The bead stands out of the sketch's face, or is pressed into it")),
      choiceInput(QStringLiteral("ends"), QObject::tr("Ends"), kBeadEnds, QStringLiteral("round"))
          .withTooltip(QObject::tr("Round, or a straight ramp from the face up to the crown")),
      valueInput(QStringLiteral("run_out"), QObject::tr("Run-Out"), ValueKind::Length, QString())
          .withStepMinimum(0.0, true)
          .withTooltip(QObject::tr("Along the center line, from an end to where the ramp reaches the crown"))
          .withAuto([](const CommandState&, const CommandContext&) { return QObject::tr("Same as Width"); })
          .withVisible(runOut),
      checkInput(QStringLiteral("custom_radius"), QObject::tr("Own Bend Radius"), false)
          .withTooltip(QObject::tr("Off: the bead's bends have the rules' bend radius")),
      valueInput(QStringLiteral("radius"), QObject::tr("Bend Radius"), ValueKind::Length, QStringLiteral("1 mm"))
          .withStepMinimum(0.0, true)
          .withTooltip(QObject::tr("The inside radius of the bead's bends"))
          .withVisible(ownRadius),
  };
  def.enabled = [&context] { return hasSheets(context); };
  def.build = [](const CommandState& state, const CommandContext&) {
    Built result;
    const QString body = state.items(QStringLiteral("body")).first().owner;
    QString sketch;
    QJsonArray curves;
    for (const SelectionItem& item : state.items(QStringLiteral("curves"))) {
      if (sketch.isEmpty()) {
        sketch = item.owner;
      } else if (item.owner != sketch) {
        return Built::failure(QObject::tr("Select lines and arcs of one sketch."), QStringLiteral("curves"));
      }
      curves.append(item.name);
    }
    result.def = {{QStringLiteral("type"), QStringLiteral("sheet_bead")},
                  {QStringLiteral("body"), body},
                  {QStringLiteral("sketch"), sketch},
                  {QStringLiteral("curves"), curves},
                  {QStringLiteral("profile"), state.choice(QStringLiteral("profile"))},
                  {QStringLiteral("width"), state.expression(QStringLiteral("width"))},
                  {QStringLiteral("depth"), state.expression(QStringLiteral("depth"))},
                  {QStringLiteral("direction"), state.choice(QStringLiteral("direction"))},
                  {QStringLiteral("ends"), state.choice(QStringLiteral("ends"))}};
    if (state.choice(QStringLiteral("profile")) == QStringLiteral("trapezoid")) {
      result.def.insert(QStringLiteral("angle"), state.expression(QStringLiteral("angle")));
    }
    if (state.choice(QStringLiteral("ends")) == QStringLiteral("run_out") &&
        !state.text(QStringLiteral("run_out")).trimmed().isEmpty()) {
      result.def.insert(QStringLiteral("run_out"), state.expression(QStringLiteral("run_out")));
    }
    if (state.checked(QStringLiteral("custom_radius"))) {
      result.def.insert(QStringLiteral("radius"), state.expression(QStringLiteral("radius")));
    }
    return result;
  };
  def.load = [](const QJsonObject& feature, CommandState& state, const CommandContext& model) {
    state.setItems(QStringLiteral("body"), {SelectionItem{SelectKind::Body, str(feature, "body"), QString(), QString()}});
    const QString sketch = str(feature, "sketch");
    Selection curves;
    for (const QJsonValue& curve : feature.value(QStringLiteral("curves")).toArray()) {
      curves.append(itemOf(QJsonObject{{QStringLiteral("sketch"), sketch}, {QStringLiteral("curve"), curve}}, model));
    }
    state.setItems(QStringLiteral("curves"), curves);
    state.setChoice(QStringLiteral("profile"), feature.value(QStringLiteral("profile")).toString(QStringLiteral("round")));
    state.setChoice(QStringLiteral("direction"), feature.value(QStringLiteral("direction")).toString(QStringLiteral("out")));
    state.setChoice(QStringLiteral("ends"), feature.value(QStringLiteral("ends")).toString(QStringLiteral("round")));
    for (const char* field : {"width", "depth", "angle", "run_out"}) {
      const QString id = key(field);
      if (feature.contains(id)) {
        loadValue(state, id, feature.value(id), feature, model);
      }
    }
    if (feature.contains(QStringLiteral("radius"))) {
      state.setChecked(QStringLiteral("custom_radius"), true);
      loadValue(state, QStringLiteral("radius"), feature.value(QStringLiteral("radius")), feature, model);
    }
  };
  def.describe = [](const CommandState& state, const CommandContext&) {
    return QStringLiteral("Added %1 bead, width %2, depth %3, %4, %5 ends")
        .arg(state.choice(QStringLiteral("profile")), text(state, "width"), text(state, "depth"),
             state.choice(QStringLiteral("direction")), state.choice(QStringLiteral("ends")));
  };
  return def;
}

// ---------------------------------------------------------------------------
// Contour Roll (mitcad#3126; the model's `sheet_contour_roll`): an open
// profile of sketch lines and arcs turned about a sketch line of the same
// sketch into a rolled sheet.

namespace {

// Their labels for the catalogues: the panel translates them in the
// context Choice (choiceLabel, framework/CommandPanel.cpp).
const Choices kRollUnrolls = {{QStringLiteral("k_factor"), QStringLiteral("K-Factor")},
                              {QStringLiteral("developed_length"), QStringLiteral("Developed Length")},
                              {QStringLiteral("neutral_radius"), QStringLiteral("Neutral Radius")}};
[[maybe_unused]] constexpr const char* kRollUnrollLabels[] = {QT_TRANSLATE_NOOP("Choice", "K-Factor"),
                                                              QT_TRANSLATE_NOOP("Choice", "Developed Length"),
                                                              QT_TRANSLATE_NOOP("Choice", "Neutral Radius")};

// mitcad#5243: about an axis line of the profile's sketch, or along a path
// of lines and arcs of another sketch; the K-factor across the section.
const Choices kRollGuides = {{QStringLiteral("axis"), QStringLiteral("Axis")},
                             {QStringLiteral("path"), QStringLiteral("Path")}};
[[maybe_unused]] constexpr const char* kRollGuideLabels[] = {QT_TRANSLATE_NOOP("Choice", "Axis"),
                                                             QT_TRANSLATE_NOOP("Choice", "Path"),
                                                             QT_TRANSLATE_NOOP("Choice", "Section K-Factor")};

bool isRollCurve(const SelectionItem& item) {
  return item.geometry == QStringLiteral("line") || item.geometry == QStringLiteral("arc");
}

// The roll runs along a path (mitcad#5243), not about an axis.
bool alongPath(const CommandState& s) {
  return s.choice(QStringLiteral("guide")) == QStringLiteral("path");
}

// A rolled angle of a full turn (the model's FULL_TURN): its seam opens by
// a gap.
bool fullTurn(const CommandState& s) {
  constexpr double kTurn = 6.283185307179586;
  const double angle = s.value(QStringLiteral("angle"));
  return !alongPath(s) && std::isfinite(angle) && angle >= kTurn - 1e-6;
}

} // namespace

CommandDef sheetContourRollCommand(const CommandContext& context) {
  CommandDef def;
  def.id = QStringLiteral("sheet.contour_roll");
  def.name = QObject::tr("Contour Roll");
  def.icon = QStringLiteral("sheet-contour-roll");
  def.tooltip = QObject::tr("A rolled sheet: an open profile of lines and arcs turned about an axis");
  def.keywords = {QStringLiteral("sheet metal"), QStringLiteral("roll"), QStringLiteral("rolled"),
                  QStringLiteral("cylinder"),    QStringLiteral("cone"), QStringLiteral("ring"),
                  QStringLiteral("revolve")};
  def.featureType = QStringLiteral("sheet_contour_roll");
  // mitcad#3216: New Body makes a sheet of its own; Join adds the roll to
  // the sheet whose edge its profile lies along, with that sheet's rules.
  // A roll along a path (mitcad#5243) is a sheet of its own.
  const auto joins = [](const CommandState& s) {
    return !alongPath(s) && s.choice(QStringLiteral("operation")) == QStringLiteral("join");
  };
  const auto aboutAxis = [](const CommandState& s) { return !alongPath(s); };
  const auto own = [joins](const CommandState& s) {
    return !joins(s) && s.choice(QStringLiteral("rules")) == QStringLiteral("new");
  };
  const auto unroll = [](const QString& method) {
    return [method](const CommandState& s) { return s.choice(QStringLiteral("unroll")) == method; };
  };
  def.inputs = {
      selectionInput(QStringLiteral("profile"), QObject::tr("Profile"), SelectKind::SketchCurve, 1, 0)
          .withTooltip(QObject::tr("Lines and arcs of one sketch, joined end to end"))
          .withAccepts(isRollCurve)
          // A profile along a sheet's edge joins that sheet (the model's
          // `contour_roll_join`); another makes a new body.
          .withOnChange([](CommandState& state, const CommandContext& model) {
            const Selection& profile = state.items(QStringLiteral("profile"));
            QString body;
            if (profile.size() == 1) {
              try {
                body = model
                           .queryObject({{QStringLiteral("query"), QStringLiteral("contour_roll_join")},
                                         {QStringLiteral("sketch"), profile.first().owner},
                                         {QStringLiteral("curves"), QJsonArray{profile.first().name}}})
                           .value(QStringLiteral("body"))
                           .toString();
              } catch (const std::exception&) {
              }
            }
            state.setChoice(QStringLiteral("operation"), body.isEmpty() ? QStringLiteral("new_body") : QStringLiteral("join"));
            state.setItems(QStringLiteral("target"), body.isEmpty() ? Selection{} : bodiesOf(QJsonArray{body}));
          }),
      choiceInput(QStringLiteral("guide"), QObject::tr("Roll Along"), kRollGuides, QStringLiteral("axis"))
          .withTooltip(QObject::tr("Axis: turned about a line of its sketch; Path: carried along lines and arcs")),
      choiceInput(QStringLiteral("operation"), QObject::tr("Operation"),
                  {{QStringLiteral("new_body"), QStringLiteral("New Body")}, {QStringLiteral("join"), QStringLiteral("Join")}},
                  QStringLiteral("new_body"))
          .withTooltip(QObject::tr("New Body: a sheet of its own; Join: added to the sheet at the profile's edge"))
          .withVisible(aboutAxis),
      selectionInput(QStringLiteral("target"), QObject::tr("Target Sheet"), SelectKind::Body | SelectKind::Face, 0, 1)
          .withoutMeshes()
          .withTooltip(QObject::tr("The sheet-metal body the roll joins: the body or one of its faces"))
          .withVisible(joins),
      selectionInput(QStringLiteral("axis"), QObject::tr("Axis"), SelectKind::SketchCurve, 1, 1)
          .withTooltip(QObject::tr("A line of the profile's sketch the profile turns about"))
          .withAccepts([](const SelectionItem& item) { return item.geometry == QStringLiteral("line"); })
          .withVisible(aboutAxis),
      selectionInput(QStringLiteral("path"), QObject::tr("Path"), SelectKind::SketchCurve, 1, 0)
          .withTooltip(QObject::tr("Lines and arcs of another sketch, from the profile's plane, square to it"))
          .withAccepts(isRollCurve)
          .withVisible(alongPath),
      valueInput(QStringLiteral("angle"), QObject::tr("Rolled Angle"), ValueKind::Angle, QStringLiteral("90 deg"))
          .withTooltip(QObject::tr("How far the profile turns, up to a full turn of 360 degrees"))
          .withVisible(aboutAxis),
      flipInput(QStringLiteral("flip"), QObject::tr("Flip Side"))
          .withTooltip(QObject::tr("The material on the other side of the profile")),
      flipInput(QStringLiteral("reverse"), QObject::tr("Reverse"))
          .withTooltip(QObject::tr("The roll turns towards the back of the sketch, not its front"))
          .withVisible(aboutAxis),
      choiceInput(QStringLiteral("unroll"), QObject::tr("Unroll Method"), kRollUnrolls, QStringLiteral("k_factor"))
          .withTooltip(QObject::tr("How the length along the roll is laid flat"))
          // Section K-Factor (mitcad#5243); Neutral Radius only about an
          // axis, as each arc of a path has its own radius.
          .withChoices([](const CommandState& s) {
            Choices choices;
            for (const auto& choice : kRollUnrolls) {
              if (!(alongPath(s) && choice.first == QStringLiteral("neutral_radius"))) {
                choices.append({choice.first, QCoreApplication::translate("Choice", qPrintable(choice.second))});
              }
            }
            choices.append({QStringLiteral("section_k_factor"),
                            QCoreApplication::translate("Choice", "Section K-Factor")});
            return choices;
          }),
      valueInput(QStringLiteral("section_k_factor"), QObject::tr("Section K-Factor"), ValueKind::Unitless,
                 QStringLiteral("0.85"))
          .withTooltip(QObject::tr("Where the roll's neutral line lies across the section, from 0 inside to 1 outside"))
          .withVisible(unroll(QStringLiteral("section_k_factor"))),
      valueInput(QStringLiteral("developed_length"), QObject::tr("Developed Length"), ValueKind::Length,
                 QStringLiteral("100 mm"))
          .withStepMinimum(0.0, true)
          .withTooltip(QObject::tr("The flat blank's length along the roll"))
          .withVisible(unroll(QStringLiteral("developed_length"))),
      valueInput(QStringLiteral("neutral_radius"), QObject::tr("Neutral Radius"), ValueKind::Length,
                 QStringLiteral("50 mm"))
          .withStepMinimum(0.0, true)
          .withTooltip(QObject::tr("The radius whose length along the roll is the blank's"))
          .withVisible(unroll(QStringLiteral("neutral_radius"))),
      checkInput(QStringLiteral("custom_radius"), QObject::tr("Own Bend Radius"), false)
          .withTooltip(QObject::tr("Off: corners between two lines bend with the rules' bend radius")),
      valueInput(QStringLiteral("radius"), QObject::tr("Bend Radius"), ValueKind::Length, QStringLiteral("1 mm"))
          .withStepMinimum(0.0, true)
          .withTooltip(QObject::tr("The inside radius of the bends at corners between two lines"))
          .withVisible([](const CommandState& s) { return s.checked(QStringLiteral("custom_radius")); }),
      checkInput(QStringLiteral("custom_gap"), QObject::tr("Own Gap"), false)
          .withTooltip(QObject::tr("Off: a full turn's seam opens by the sheet's thickness"))
          .withVisible(fullTurn),
      valueInput(QStringLiteral("gap"), QObject::tr("Gap"), ValueKind::Length, QStringLiteral("1 mm"))
          .withStepMinimum(0.0, true)
          .withTooltip(QObject::tr("The gap at a full turn's seam, at the neutral radius"))
          .withVisible([](const CommandState& s) { return fullTurn(s) && s.checked(QStringLiteral("custom_gap")); }),
      rulesInput(context).withVisible([joins](const CommandState& s) { return !joins(s); }),
      editingInput(),
  };
  def.inputs += ruleInputs(own, false);
  def.enabled = [&context] { return hasSketches(context); };
  def.init = startRules;
  def.build = [joins](const CommandState& state, const CommandContext& model) {
    Built result;
    QString sketch;
    QJsonArray curves;
    for (const SelectionItem& item : state.items(QStringLiteral("profile"))) {
      if (sketch.isEmpty()) {
        sketch = item.owner;
      } else if (item.owner != sketch) {
        return Built::failure(QObject::tr("Select lines and arcs of one sketch."), QStringLiteral("profile"));
      }
      curves.append(item.name);
    }
    result.def = {{QStringLiteral("type"), QStringLiteral("sheet_contour_roll")},
                  {QStringLiteral("rules"), rulesValue(state, model)},
                  {QStringLiteral("sketch"), sketch},
                  {QStringLiteral("curves"), curves}};
    if (alongPath(state)) {
      // Along a path of another sketch (mitcad#5243).
      QString pathSketch;
      QJsonArray pathCurves;
      for (const SelectionItem& item : state.items(QStringLiteral("path"))) {
        if (pathSketch.isEmpty()) {
          pathSketch = item.owner;
        } else if (item.owner != pathSketch) {
          return Built::failure(QObject::tr("Select the path's lines and arcs in one sketch."), QStringLiteral("path"));
        }
        pathCurves.append(item.name);
      }
      if (pathSketch.isEmpty() || pathSketch == sketch) {
        return Built::failure(QObject::tr("Select the path in a sketch other than the profile's."), QStringLiteral("path"));
      }
      result.def.insert(QStringLiteral("path"), QJsonObject{{QStringLiteral("sketch"), pathSketch},
                                                            {QStringLiteral("curves"), pathCurves}});
    } else {
      const Selection& axis = state.items(QStringLiteral("axis"));
      if (axis.isEmpty() || axis.first().owner != sketch) {
        return Built::failure(QObject::tr("Select a line of the profile's sketch as the axis."), QStringLiteral("axis"));
      }
      result.def.insert(QStringLiteral("axis"), axis.first().name);
      result.def.insert(QStringLiteral("angle"), state.expression(QStringLiteral("angle")));
    }
    if (state.checked(QStringLiteral("flip"))) {
      result.def.insert(QStringLiteral("side"), QStringLiteral("left"));
    }
    if (!alongPath(state) && state.checked(QStringLiteral("reverse"))) {
      result.def.insert(QStringLiteral("reverse"), true);
    }
    const QString method = state.choice(QStringLiteral("unroll"));
    if (method == QStringLiteral("developed_length") || method == QStringLiteral("neutral_radius") ||
        method == QStringLiteral("section_k_factor")) {
      result.def.insert(QStringLiteral("unroll"), method);
      result.def.insert(method, state.expression(method));
    }
    if (state.checked(QStringLiteral("custom_radius"))) {
      result.def.insert(QStringLiteral("radius"), state.expression(QStringLiteral("radius")));
    }
    if (fullTurn(state) && state.checked(QStringLiteral("custom_gap"))) {
      result.def.insert(QStringLiteral("gap"), state.expression(QStringLiteral("gap")));
    }
    if (joins(state)) {
      // Joined to the target sheet, with that sheet's rules (mitcad#3216).
      const Selection& targets = state.items(QStringLiteral("target"));
      if (targets.isEmpty()) {
        return Built::failure(QObject::tr("Select the sheet the roll joins."), QStringLiteral("target"));
      }
      const QString body = targets.first().owner;
      QJsonObject sheet;
      try {
        sheet = model.queryObject({{QStringLiteral("query"), QStringLiteral("sheet_state")}, {QStringLiteral("body"), body}});
      } catch (const std::exception&) {
      }
      if (str(sheet, "status") != QStringLiteral("valid") || str(sheet, "rules").isEmpty()) {
        return Built::failure(QObject::tr("A roll joins a sheet-metal body whose sheet metal is intact: select such a "
                                          "sheet as the target."),
                              QStringLiteral("target"));
      }
      result.def.insert(QStringLiteral("rules"), str(sheet, "rules"));
      result.def.insert(QStringLiteral("body"), body);
    }
    return result;
  };
  def.load = [](const QJsonObject& feature, CommandState& state, const CommandContext& model) {
    const QString sketch = str(feature, "sketch");
    Selection curves;
    for (const QJsonValue& curve : feature.value(QStringLiteral("curves")).toArray()) {
      curves.append(itemOf(QJsonObject{{QStringLiteral("sketch"), sketch}, {QStringLiteral("curve"), curve}}, model));
    }
    state.setItems(QStringLiteral("profile"), curves);
    // Along a path (mitcad#5243), or about an axis.
    const QJsonObject path = feature.value(QStringLiteral("path")).toObject();
    state.setChoice(QStringLiteral("guide"), path.isEmpty() ? QStringLiteral("axis") : QStringLiteral("path"));
    if (path.isEmpty()) {
      state.setItems(QStringLiteral("axis"),
                     {itemOf(QJsonObject{{QStringLiteral("sketch"), sketch},
                                         {QStringLiteral("curve"), feature.value(QStringLiteral("axis"))}},
                             model)});
    } else {
      const QString pathSketch = str(path, "sketch");
      Selection pathCurves;
      for (const QJsonValue& curve : path.value(QStringLiteral("curves")).toArray()) {
        pathCurves.append(
            itemOf(QJsonObject{{QStringLiteral("sketch"), pathSketch}, {QStringLiteral("curve"), curve}}, model));
      }
      state.setItems(QStringLiteral("path"), pathCurves);
    }
    state.setChoice(QStringLiteral("rules"), str(feature, "rules"));
    // A joined roll opens with its operation and target (mitcad#3216).
    const QString body = str(feature, "body");
    state.setChoice(QStringLiteral("operation"), body.isEmpty() ? QStringLiteral("new_body") : QStringLiteral("join"));
    state.setItems(QStringLiteral("target"), body.isEmpty() ? Selection{} : bodiesOf(QJsonArray{body}));
    state.setChecked(QStringLiteral("editing"), true);
    if (feature.contains(QStringLiteral("angle"))) {
      loadValue(state, QStringLiteral("angle"), feature.value(QStringLiteral("angle")), feature, model);
    }
    state.setChecked(QStringLiteral("flip"), str(feature, "side") == QStringLiteral("left"));
    state.setChecked(QStringLiteral("reverse"), feature.value(QStringLiteral("reverse")).toBool());
    state.setChoice(QStringLiteral("unroll"),
                    feature.value(QStringLiteral("unroll")).toString(QStringLiteral("k_factor")));
    for (const char* field : {"developed_length", "neutral_radius", "section_k_factor"}) {
      const QString id = key(field);
      if (feature.contains(id)) {
        loadValue(state, id, feature.value(id), feature, model);
      }
    }
    state.setChecked(QStringLiteral("custom_radius"), feature.contains(QStringLiteral("radius")));
    if (feature.contains(QStringLiteral("radius"))) {
      loadValue(state, QStringLiteral("radius"), feature.value(QStringLiteral("radius")), feature, model);
    }
    state.setChecked(QStringLiteral("custom_gap"), feature.contains(QStringLiteral("gap")));
    if (feature.contains(QStringLiteral("gap"))) {
      loadValue(state, QStringLiteral("gap"), feature.value(QStringLiteral("gap")), feature, model);
    }
  };
  def.describe = [](const CommandState& state, const CommandContext&) {
    const QString method = state.choice(QStringLiteral("unroll"));
    // A joined roll says so (mitcad#3216).
    const QString joined = state.choice(QStringLiteral("operation")) == QStringLiteral("join")
                               ? QStringLiteral(", joined to a sheet")
                               : QString();
    if (method == QStringLiteral("developed_length")) {
      return QStringLiteral("Added contour roll, %1, developed length %2%3")
          .arg(text(state, "angle"), text(state, "developed_length"), joined);
    }
    if (method == QStringLiteral("neutral_radius")) {
      return QStringLiteral("Added contour roll, %1, neutral radius %2%3")
          .arg(text(state, "angle"), text(state, "neutral_radius"), joined);
    }
    // Along a path, and the section's K-factor (mitcad#5243).
    if (alongPath(state)) {
      if (method == QStringLiteral("developed_length")) {
        return QStringLiteral("Added contour roll along a path, developed length %1").arg(text(state, "developed_length"));
      }
      if (method == QStringLiteral("section_k_factor")) {
        return QStringLiteral("Added contour roll along a path, section K-factor %1").arg(text(state, "section_k_factor"));
      }
      return QStringLiteral("Added contour roll along a path, K-factor");
    }
    if (method == QStringLiteral("section_k_factor")) {
      return QStringLiteral("Added contour roll, %1, section K-factor %2%3")
          .arg(text(state, "angle"), text(state, "section_k_factor"), joined);
    }
    return QStringLiteral("Added contour roll, %1, K-factor%2").arg(text(state, "angle"), joined);
  };
  return def;
}

// ---------------------------------------------------------------------------
// Extend (mitcad#3117, GitHub #1057; the model's `sheet_extend`): a straight
// free edge of a flat face moved outward in the face's plane by a distance,
// the strip it adds part of the same sheet.

CommandDef sheetExtendCommand(const CommandContext& context) {
  CommandDef def;
  def.id = QStringLiteral("sheet.extend");
  def.name = QObject::tr("Extend");
  def.icon = QStringLiteral("sheet-extend");
  def.tooltip = QObject::tr("Moves a straight edge of a flat sheet face outward, adding sheet");
  def.keywords = {QStringLiteral("sheet metal"), QStringLiteral("extend"), QStringLiteral("lengthen"),
                  QStringLiteral("edge"), QStringLiteral("tab")};
  def.featureType = QStringLiteral("sheet_extend");
  def.inputs = {
      selectionInput(QStringLiteral("edge"), QObject::tr("Edge"), SelectKind::Edge | SelectKind::Face, 1, 1)
          .withTooltip(QObject::tr("A straight free edge, or its side face, of a flat face of the sheet"))
          .withAccepts(takesSheetWalls(context)),
      valueInput(QStringLiteral("distance"), QObject::tr("Distance"), ValueKind::Length, QStringLiteral("0 mm"))
          .withStepMinimum(0.0, true)
          .withTooltip(QObject::tr("How far the edge moves outward, square to it in the face's plane"))
          .withDefaultDistance(), // mitcad#3245
  };
  def.enabled = [&context] { return hasSheets(context); };
  def.build = [&context](const CommandState& state, const CommandContext&) {
    Built result;
    const SelectionItem item = state.items(QStringLiteral("edge")).first();
    const QJsonObject pick = sheetPick(item, context, result, QStringLiteral("edge"),
                                       loadedBoundary(state, QStringLiteral("edge"), item, 0));
    if (!result.error.isEmpty()) {
      return result;
    }
    const QJsonValue boundary = pick.value(QStringLiteral("boundary"));
    if (!boundary.isObject()) {
      return Built::failure(QObject::tr("Pick an edge of a flat face of the sheet, not of a bend."),
                            QStringLiteral("edge"));
    }
    if (!pick.value(QStringLiteral("straight")).toBool()) {
      return Built::failure(QObject::tr("Only a straight edge can be extended."), QStringLiteral("edge"));
    }
    if (distanceIsZero(state)) {
      return askDistance(false); // as a new Extend starts (mitcad#8109)
    }
    result.def = {{QStringLiteral("type"), QStringLiteral("sheet_extend")},
                  {QStringLiteral("body"), item.owner},
                  {QStringLiteral("boundary"), boundary},
                  {QStringLiteral("distance"), state.expression(QStringLiteral("distance"))}};
    return result;
  };
  // The walls loaded by the names the body has for them there (mitcad#7820).
  def.rolledBack = wallsRolledBack(def.name, {QStringLiteral("edge")});
  def.load = [](const QJsonObject& feature, CommandState& state, const CommandContext& model) {
    state.setItems(QStringLiteral("edge"),
                   Selection{wallFace(str(feature, "body"), feature.value(QStringLiteral("boundary")).toObject())});
    keepLoadedBoundaries(state, QStringLiteral("edge"), featureBoundaries(feature));
    loadValue(state, QStringLiteral("distance"), feature.value(QStringLiteral("distance")), feature, model);
  };
  def.describe = [](const CommandState& state, const CommandContext&) {
    return QStringLiteral("Extended an edge by %1").arg(text(state, "distance"));
  };
  return def;
}

// ---------------------------------------------------------------------------
// Punch (mitcad#3121; the model's `sheet_punch`): a form of the built-in
// library placed at sketch points on a flat face of a sheet.

namespace {

const Choices kPunchForms = {{QStringLiteral("louver"), QStringLiteral("Louver")},
                             {QStringLiteral("dimple"), QStringLiteral("Dimple")},
                             {QStringLiteral("knockout"), QStringLiteral("Knockout")},
                             {QStringLiteral("lance"), QStringLiteral("Lance")},
                             {QStringLiteral("flanged_hole"), QStringLiteral("Flanged Hole")},
                             {QStringLiteral("component"), QStringLiteral("From Component")}};
[[maybe_unused]] constexpr const char* kPunchFormLabels[] = {QT_TRANSLATE_NOOP("Choice", "From Component")};
const Choices kPunchOpenSides = {{QStringLiteral("left"), QStringLiteral("Left")},
                                 {QStringLiteral("right"), QStringLiteral("Right")}};
const Choices kPunchFlat = {{QStringLiteral("formed"), QStringLiteral("Formed")},
                            {QStringLiteral("footprint"), QStringLiteral("Footprint")},
                            {QStringLiteral("mark"), QStringLiteral("Center Mark")}};
[[maybe_unused]] constexpr const char* kPunchLabels[] = {
    QT_TRANSLATE_NOOP("Choice", "Louver"),    QT_TRANSLATE_NOOP("Choice", "Dimple"),
    QT_TRANSLATE_NOOP("Choice", "Knockout"),  QT_TRANSLATE_NOOP("Choice", "Lance"),
    QT_TRANSLATE_NOOP("Choice", "Flanged Hole"), QT_TRANSLATE_NOOP("Choice", "Left"),
    QT_TRANSLATE_NOOP("Choice", "Right"),     QT_TRANSLATE_NOOP("Choice", "Formed"),
    QT_TRANSLATE_NOOP("Choice", "Footprint"), QT_TRANSLATE_NOOP("Choice", "Center Mark")};

// The sizes each form takes, in the model's field names.
QStringList punchSizes(const QString& form) {
  if (form == QStringLiteral("louver") || form == QStringLiteral("lance")) {
    return {QStringLiteral("length"), QStringLiteral("width"), QStringLiteral("height")};
  }
  if (form == QStringLiteral("dimple")) {
    return {QStringLiteral("diameter"), QStringLiteral("depth")};
  }
  if (form == QStringLiteral("knockout")) {
    return {QStringLiteral("diameter")};
  }
  if (form == QStringLiteral("component")) {
    return {}; // its component's options size it (mitcad#3265)
  }
  return {QStringLiteral("diameter"), QStringLiteral("height")};
}

// A sketch point, a circle's or arc's center, or a vertex on the face
// (mitcad#3265).
bool isPunchPoint(const SelectionItem& item) {
  return item.kind == SelectKind::SketchPoint || item.kind == SelectKind::Vertex || isCircular(item);
}

// A component whose bodies a Punch can take as a form of the user's own
// (mitcad#3265): its tool body is its first body, its cutting body its
// second, if any.
struct PunchFormComponent {
  QString uid;
  QString name;
  QStringList bodies;
};

// The design's components other than the root that have bodies, in the
// order of the `components` query.
std::vector<PunchFormComponent> punchFormComponents(const CommandContext& context) {
  std::vector<PunchFormComponent> out;
  try {
    QHash<QString, QStringList> bodies;
    for (const QJsonValue& value : context.queryArray(QStringLiteral("bodies"))) {
      const QJsonObject body = value.toObject();
      const QString component = str(body, "component");
      if (!component.isEmpty() && component != QStringLiteral("C0")) {
        bodies[component].append(str(body, "uid"));
      }
    }
    const QJsonObject components = context.queryObject({{QStringLiteral("query"), QStringLiteral("components")}});
    for (const QJsonValue& value : components.value(QStringLiteral("components")).toArray()) {
      const QJsonObject component = value.toObject();
      const QString uid = str(component, "uid");
      if (bodies.contains(uid)) {
        out.push_back({uid, str(component, "name"), bodies.value(uid)});
      }
    }
  } catch (const std::exception&) {
  }
  return out;
}

// The component a Punch's form is taken from: the one chosen, else the
// first there is; null when the design has none.
std::optional<PunchFormComponent> punchFormComponent(const CommandState& state, const CommandContext& context) {
  const std::vector<PunchFormComponent> all = punchFormComponents(context);
  const QString chosen = state.choice(QStringLiteral("form_component"));
  for (const PunchFormComponent& component : all) {
    if (component.uid == chosen) {
      return component;
    }
  }
  if (all.empty()) {
    return std::nullopt;
  }
  return all.front();
}

// The options of a Punch's form component, as its library part's record
// gives them (`library_parts`), for the panel: "W 8 mm, H 2 mm".
QString punchFormOptions(const QString& component, const CommandContext& context) {
  try {
    const QJsonObject parts = context.queryObject({{QStringLiteral("query"), QStringLiteral("library_parts")}});
    for (const QJsonValue& value : parts.value(QStringLiteral("parts")).toArray()) {
      const QJsonObject part = value.toObject();
      if (str(part, "component") != component) {
        continue;
      }
      const QJsonObject parameters =
          part.value(QStringLiteral("options")).toObject().value(QStringLiteral("parameters")).toObject();
      QStringList shown;
      for (auto it = parameters.constBegin(); it != parameters.constEnd(); ++it) {
        shown.append(QStringLiteral("%1 %2").arg(it.key(), it.value().isString()
                                                                ? it.value().toString()
                                                                : QString::number(it.value().toDouble())));
      }
      return shown.join(QStringLiteral(", "));
    }
  } catch (const std::exception&) {
  }
  return QString();
}

} // namespace

CommandDef sheetPunchCommand(const CommandContext& context) {
  CommandDef def;
  def.id = QStringLiteral("sheet.punch");
  def.name = QObject::tr("Punch");
  def.icon = QStringLiteral("sheet-punch");
  def.tooltip = QObject::tr("Places louvers, dimples, knockouts and other forms at sketch points on a face");
  def.keywords = {QStringLiteral("sheet metal"), QStringLiteral("form"),   QStringLiteral("louver"),
                  QStringLiteral("dimple"),      QStringLiteral("emboss"), QStringLiteral("knockout"),
                  QStringLiteral("lance"),       QStringLiteral("flanged hole"), QStringLiteral("extruded hole")};
  def.featureType = QStringLiteral("sheet_punch");
  const auto formIs = [](std::initializer_list<const char*> forms) {
    QStringList names;
    for (const char* form : forms) {
      names.append(key(form));
    }
    return [names](const CommandState& s) { return names.contains(s.choice(QStringLiteral("form"))); };
  };
  const auto ownRadius = [](const CommandState& s) {
    return s.choice(QStringLiteral("form")) == QStringLiteral("dimple") && s.checked(QStringLiteral("custom_radius"));
  };
  def.inputs = {
      selectionInput(QStringLiteral("body"), QObject::tr("Body"), SelectKind::Body | SelectKind::Face, 1, 1)
          .withTooltip(QObject::tr("Pick a sheet-metal body or one of its faces"))
          .withAccepts([&context](const SelectionItem& item) {
            if (item.kind == SelectKind::Face) {
              return isPanelFace(item);
            }
            try {
              for (const QJsonValue& value : context.queryArray(QStringLiteral("sheet_bodies"))) {
                if (str(value.toObject(), "body") == item.owner) {
                  return true;
                }
              }
            } catch (const std::exception&) {
            }
            return false;
          })
          .withConvert([](const SelectionItem& item) {
            SelectionItem body{SelectKind::Body, item.owner, QString(), QString()};
            body.occurrence = item.occurrence;
            return body;
          }),
      selectionInput(QStringLiteral("points"), QObject::tr("Points"),
                     SelectKind::SketchPoint | SelectKind::SketchCurve | SelectKind::Vertex, 1, 0)
          .withTooltip(QObject::tr("Sketch points on a flat face, centers of circles and arcs, or vertices on it"))
          .withAccepts(isPunchPoint),
      choiceInput(QStringLiteral("form"), QObject::tr("Form"), kPunchForms, QStringLiteral("louver"))
          .withTooltip(QObject::tr("The form placed at every point")),
      // A form of the user's own (mitcad#3265): a component's first body
      // pressed in, its second cut through.
      choiceInput(QStringLiteral("form_component"), QObject::tr("Component"), {}, QString())
          .withTooltip(QObject::tr("Its first body is pressed in, its second, if any, cut through"))
          .withChoices([&context](const CommandState&) {
            Choices out;
            for (const PunchFormComponent& component : punchFormComponents(context)) {
              out.append({component.uid, component.name});
            }
            return out;
          })
          .withVisible(formIs({"component"})),
      noteInput(
          QStringLiteral("form_options"),
          [&context](const CommandState& state) {
            InputNote note;
            const std::optional<PunchFormComponent> component = punchFormComponent(state, context);
            if (!component) {
              note.text = QObject::tr("Insert a component whose first body is the form, standing on its XY plane.");
              return note;
            }
            const QString options = punchFormOptions(component->uid, context);
            note.text = options.isEmpty()
                            ? QObject::tr("Its sizes are the component's own.")
                            : QObject::tr("Its options: %1. Edit Options of the component changes them.").arg(options);
            return note;
          },
          {})
          .withVisible(formIs({"component"})),
      valueInput(QStringLiteral("length"), QObject::tr("Length"), ValueKind::Length, QStringLiteral("30 mm"))
          .withStepMinimum(0.0, true)
          .withTooltip(QObject::tr("Along the form, at its angle"))
          .withVisible(formIs({"louver", "lance"})),
      valueInput(QStringLiteral("width"), QObject::tr("Width"), ValueKind::Length, QStringLiteral("10 mm"))
          .withStepMinimum(0.0, true)
          .withTooltip(QObject::tr("Across the form, on the face"))
          .withVisible(formIs({"louver", "lance"})),
      valueInput(QStringLiteral("diameter"), QObject::tr("Diameter"), ValueKind::Length, QStringLiteral("12 mm"))
          .withStepMinimum(0.0, true)
          .withTooltip(QObject::tr("A dimple on the face, a knockout's disc or a flanged hole's hole"))
          .withVisible(formIs({"dimple", "knockout", "flanged_hole"})),
      valueInput(QStringLiteral("height"), QObject::tr("Height"), ValueKind::Length, QStringLiteral("4 mm"))
          .withStepMinimum(0.0, true)
          .withTooltip(QObject::tr("How far the form stands out of the face"))
          .withVisible(formIs({"louver", "lance", "flanged_hole"})),
      valueInput(QStringLiteral("depth"), QObject::tr("Depth"), ValueKind::Length, QStringLiteral("3 mm"))
          .withStepMinimum(0.0, true)
          .withTooltip(QObject::tr("How far the dimple stands out of the face"))
          .withVisible(formIs({"dimple"})),
      valueInput(QStringLiteral("draft"), QObject::tr("Draft"), ValueKind::Angle, QStringLiteral("30 deg"))
          .withTooltip(QObject::tr("The dimple's wall slanted from square to the face"))
          .withVisible(formIs({"dimple"})),
      valueInput(QStringLiteral("collar_draft"), QObject::tr("Collar Draft"), ValueKind::Angle, QStringLiteral("0 deg"))
          .withTooltip(QObject::tr("The collar slanted out from square to the face: a countersunk form"))
          .withVisible(formIs({"flanged_hole"})),
      valueInput(QStringLiteral("tabs"), QObject::tr("Tabs"), ValueKind::Unitless, QStringLiteral("2"))
          .withTooltip(QObject::tr("The tabs that hold the knockout's disc, 1 to 12"))
          .withVisible(formIs({"knockout"})),
      valueInput(QStringLiteral("tab_width"), QObject::tr("Tab Width"), ValueKind::Length, QString())
          .withStepMinimum(0.0, true)
          .withTooltip(QObject::tr("Each tab's width on the disc's rim"))
          .withAuto([](const CommandState&, const CommandContext&) { return QObject::tr("Twice the thickness"); })
          .withVisible(formIs({"knockout"})),
      valueInput(QStringLiteral("slot"), QObject::tr("Slot"), ValueKind::Length, QString())
          .withStepMinimum(0.0, true)
          .withTooltip(QObject::tr("The width of the slots around the disc"))
          .withAuto([](const CommandState&, const CommandContext&) { return QObject::tr("Same as thickness"); })
          .withVisible(formIs({"knockout"})),
      choiceInput(QStringLiteral("open_side"), QObject::tr("Open Side"), kPunchOpenSides, QStringLiteral("left"))
          .withTooltip(QObject::tr("The louver's open side, seen from the side it stands out of"))
          .withVisible(formIs({"louver"})),
      choiceInput(QStringLiteral("direction"), QObject::tr("Direction"), kBeadDirections, QStringLiteral("out"))
          .withTooltip(QObject::tr("The form stands out of the sketch's face, or out of the other side"))
          .withVisible(formIs({"louver", "dimple", "lance", "flanged_hole", "component"})),
      valueInput(QStringLiteral("angle"), QObject::tr("Angle"), ValueKind::Angle, QStringLiteral("0 deg"))
          .withTooltip(QObject::tr("The form's length turned from the sketch's or the face's x axis")),
      checkInput(QStringLiteral("custom_radius"), QObject::tr("Own Bend Radius"), false)
          .withTooltip(QObject::tr("Off: the dimple's bends have the rules' bend radius"))
          .withVisible(formIs({"dimple"})),
      valueInput(QStringLiteral("radius"), QObject::tr("Bend Radius"), ValueKind::Length, QStringLiteral("1 mm"))
          .withStepMinimum(0.0, true)
          .withTooltip(QObject::tr("The inside radius of the dimple's bends"))
          .withVisible(ownRadius),
      valueInput(QStringLiteral("clearance"), QObject::tr("Clearance"), ValueKind::Length, QString())
          .withStepMinimum(0.0, false)
          .withTooltip(QObject::tr("How far every form keeps clear of the face's bends"))
          .withAuto([](const CommandState&, const CommandContext&) {
            return QObject::tr("Twice the thickness and the bend radius");
          }),
      choiceInput(QStringLiteral("flat"), QObject::tr("Flat Pattern"), kPunchFlat, QStringLiteral("formed"))
          .withTooltip(QObject::tr("How the Flat Pattern and its DXF file draw the forms")),
  };
  def.enabled = [&context] { return hasSheets(context); };
  def.build = [](const CommandState& state, const CommandContext& model) {
    Built result;
    const QString body = state.items(QStringLiteral("body")).first().owner;
    // Sketch points and vertices (mitcad#3265): a punch of vertices only
    // has no sketch.
    Selection sketchItems;
    QJsonArray vertices;
    for (const SelectionItem& item : state.items(QStringLiteral("points"))) {
      if (item.kind == SelectKind::Vertex) {
        vertices.append(item.reference());
      } else {
        sketchItems.append(item);
      }
    }
    const QString sketch = oneSketch(sketchItems, result, QStringLiteral("points"), model);
    if (!result.error.isEmpty() || (sketch.isEmpty() && vertices.isEmpty())) {
      return result;
    }
    QJsonArray points;
    for (const SelectionItem& item : sketchItems) {
      points.append(item.name);
    }
    const QString form = state.choice(QStringLiteral("form"));
    result.def = {{QStringLiteral("type"), QStringLiteral("sheet_punch")},
                  {QStringLiteral("body"), body},
                  {QStringLiteral("form"), form},
                  {QStringLiteral("angle"), state.expression(QStringLiteral("angle"))},
                  {QStringLiteral("flat"), state.choice(QStringLiteral("flat"))}};
    if (!sketch.isEmpty()) {
      result.def.insert(QStringLiteral("sketch"), sketch);
      result.def.insert(QStringLiteral("points"), points);
    }
    if (!vertices.isEmpty()) {
      result.def.insert(QStringLiteral("vertices"), vertices);
    }
    if (form == QStringLiteral("component")) {
      const std::optional<PunchFormComponent> component = punchFormComponent(state, model);
      if (!component) {
        return Built::failure(QObject::tr("Insert a component whose first body is the form."),
                              QStringLiteral("form_component"));
      }
      result.def.insert(QStringLiteral("tool"), component->bodies.first());
      if (component->bodies.size() > 1) {
        result.def.insert(QStringLiteral("cutter"), component->bodies.at(1));
      }
    }
    for (const QString& size : punchSizes(form)) {
      result.def.insert(size, state.expression(size));
    }
    if (form == QStringLiteral("dimple")) {
      result.def.insert(QStringLiteral("draft"), state.expression(QStringLiteral("draft")));
      if (state.checked(QStringLiteral("custom_radius"))) {
        result.def.insert(QStringLiteral("radius"), state.expression(QStringLiteral("radius")));
      }
    } else if (form == QStringLiteral("flanged_hole")) {
      result.def.insert(QStringLiteral("draft"), state.expression(QStringLiteral("collar_draft")));
    } else if (form == QStringLiteral("knockout")) {
      result.def.insert(QStringLiteral("tabs"), state.expression(QStringLiteral("tabs")));
      for (const char* field : {"tab_width", "slot"}) {
        if (!state.text(key(field)).trimmed().isEmpty()) {
          result.def.insert(key(field), state.expression(key(field)));
        }
      }
    } else if (form == QStringLiteral("louver")) {
      result.def.insert(QStringLiteral("open_side"), state.choice(QStringLiteral("open_side")));
    }
    if (form != QStringLiteral("knockout")) {
      result.def.insert(QStringLiteral("direction"), state.choice(QStringLiteral("direction")));
    }
    if (!state.text(QStringLiteral("clearance")).trimmed().isEmpty()) {
      result.def.insert(QStringLiteral("clearance"), state.expression(QStringLiteral("clearance")));
    }
    return result;
  };
  def.load = [](const QJsonObject& feature, CommandState& state, const CommandContext& model) {
    state.setItems(QStringLiteral("body"), {SelectionItem{SelectKind::Body, str(feature, "body"), QString(), QString()}});
    const QString sketch = str(feature, "sketch");
    Selection points;
    for (const QJsonValue& point : feature.value(QStringLiteral("points")).toArray()) {
      const QString id = point.toString();
      points.append(id.startsWith(QLatin1Char('p'))
                        ? itemOf(QJsonObject{{QStringLiteral("sketch"), sketch}, {QStringLiteral("point"), id}}, model)
                        : itemOf(QJsonObject{{QStringLiteral("sketch"), sketch}, {QStringLiteral("curve"), id}}, model));
    }
    // Vertices as points (mitcad#3265).
    for (const QJsonValue& vertex : feature.value(QStringLiteral("vertices")).toArray()) {
      points.append(itemOf(vertex, model));
    }
    state.setItems(QStringLiteral("points"), points);
    const QString form = feature.value(QStringLiteral("form")).toString(QStringLiteral("louver"));
    state.setChoice(QStringLiteral("form"), form);
    // A form of a component: the component of its tool body.
    const QString tool = str(feature, "tool");
    for (const PunchFormComponent& component : punchFormComponents(model)) {
      if (component.bodies.contains(tool)) {
        state.setChoice(QStringLiteral("form_component"), component.uid);
      }
    }
    state.setChoice(QStringLiteral("open_side"), feature.value(QStringLiteral("open_side")).toString(QStringLiteral("left")));
    state.setChoice(QStringLiteral("direction"), feature.value(QStringLiteral("direction")).toString(QStringLiteral("out")));
    state.setChoice(QStringLiteral("flat"), feature.value(QStringLiteral("flat")).toString(QStringLiteral("formed")));
    for (const char* field : {"length", "width", "height", "diameter", "depth", "tab_width", "slot", "angle", "clearance"}) {
      const QString id = key(field);
      if (feature.contains(id)) {
        loadValue(state, id, feature.value(id), feature, model);
      }
    }
    if (feature.contains(QStringLiteral("draft"))) {
      loadValue(state, form == QStringLiteral("flanged_hole") ? QStringLiteral("collar_draft") : QStringLiteral("draft"),
                feature.value(QStringLiteral("draft")), feature, model);
    }
    if (feature.contains(QStringLiteral("tabs"))) {
      loadCount(state, QStringLiteral("tabs"), feature.value(QStringLiteral("tabs")), feature, model);
    }
    if (feature.contains(QStringLiteral("radius"))) {
      state.setChecked(QStringLiteral("custom_radius"), true);
      loadValue(state, QStringLiteral("radius"), feature.value(QStringLiteral("radius")), feature, model);
    }
  };
  def.describe = [](const CommandState& state, const CommandContext&) {
    return QStringLiteral("Added %1 punch at %2 point(s), flat pattern %3")
        .arg(state.choice(QStringLiteral("form")))
        .arg(state.items(QStringLiteral("points")).size())
        .arg(state.choice(QStringLiteral("flat")));
  };
  return def;
}

// ---------------------------------------------------------------------------
// Contour Flange (mitcad#3127, GitHub mitcad/Mitcad#877; reference/sheet-metal.md
// "Contour Flange on an edge"): the walls and bends of a sketched
// cross-section, on a straight free edge of a sheet (`sheet_contour_flange`,
// one feature on the same body, the sheet's rules) or, without an edge, a
// new sheet of its own Distance (`sheet_contour`, mitcad#461).

namespace {

// How much of the edge the section runs along (the model's `extent`): all
// of it, a length from a point, all but the offsets from its ends, or
// between two points or planes.
const Choices kContourWidths = {{QStringLiteral("edge"), QStringLiteral("Edge")},
                                {QStringLiteral("width"), QStringLiteral("Width")},
                                {QStringLiteral("offsets"), QStringLiteral("Offsets from the Ends")},
                                {QStringLiteral("between"), QStringLiteral("Between")}};

// The section's lines: straight sketch curves.
// A line of the section, or an arc between two of its lines, which is the
// bend there (mitcad#5489; the model refuses an arc on an edge in words).
bool isSectionLine(const SelectionItem& item) {
  return item.kind == SelectKind::SketchCurve &&
         (item.geometry == QStringLiteral("line") || item.geometry == QStringLiteral("arc"));
}

// Whether the section goes on edges of a sheet (else it makes a sheet).
bool onEdge(const CommandState& s) { return !s.items(QStringLiteral("edge")).isEmpty(); }

bool contourWidthIs(const CommandState& s, const char* type) {
  return s.items(QStringLiteral("edge")).size() == 1 && s.choice(QStringLiteral("width_type")) == key(type);
}

// The feature type the panel's inputs make.
QString contourType(const CommandState& s) {
  return onEdge(s) ? QStringLiteral("sheet_contour_flange") : QStringLiteral("sheet_contour");
}

// A sheet of its own (mitcad#3317): where the material lies about the
// lines (the model's `side`: right, center, left), as Thin Extrude's Wall
// Location; which way the Distance runs, as Extrude's Direction; New Body
// or New Component.
const Choices kContourWalls = {{QStringLiteral("side1"), QStringLiteral("Side 1")},
                               {QStringLiteral("center"), QStringLiteral("Center")},
                               {QStringLiteral("side2"), QStringLiteral("Side 2")}};
const Choices kContourDirections = {{QStringLiteral("one_side"), QStringLiteral("One Side")},
                                    {QStringLiteral("two_sides"), QStringLiteral("Two Sides")},
                                    {QStringLiteral("symmetric"), QStringLiteral("Symmetric")}};
const Choices kContourOperations = {{QStringLiteral("new_body"), QStringLiteral("New Body")},
                                    {QStringLiteral("new_component"), QStringLiteral("New Component")}};

// What the section's lines measure (mitcad#7307; the model's `length`), by
// Flange's names: between the bends' virtual sharps, or the finished
// straights; a line of its own reading in the Lines list (`lines`).
const Choices kSectionLengths = {{QStringLiteral("virtual_sharp"), QStringLiteral("Virtual Sharp")},
                                 {QStringLiteral("tangent"), QStringLiteral("Tangent Length")}};
const QString kSectionLines = QStringLiteral("lines");
// Where the first bend lies on the edge: the section's start its virtual
// sharp (no `position` in the model), or Flange's positions.
const Choices kSectionPositions = {{QStringLiteral("section_start"), QStringLiteral("Section Start")},
                                   {QStringLiteral("bend_line"), QStringLiteral("Bend Line")},
                                   {QStringLiteral("inside"), QStringLiteral("Inside")},
                                   {QStringLiteral("outside"), QStringLiteral("Outside")},
                                   {QStringLiteral("edge"), QStringLiteral("At Edge")},
                                   {QStringLiteral("side_tangent"), QStringLiteral("Tangent to Side")}};

// The Lines list: one row per line of the section with a Measured of its
// own, picked in the view.
InputDef sectionLinesInput() {
  return listInput(kSectionLines, QObject::tr("Lines"),
                   {selectionInput(QStringLiteral("line"), QObject::tr("Line"), SelectKind::SketchCurve, 0, 1)
                        .withTooltip(QObject::tr("A line of the section"))
                        .withAccepts([](const SelectionItem& item) {
                          return item.kind == SelectKind::SketchCurve && item.geometry == QStringLiteral("line");
                        }),
                    choiceInput(QStringLiteral("length_mode"), QObject::tr("Measured"), kSectionLengths,
                                QStringLiteral("tangent"))
                        .withTooltip(QObject::tr("What this line's length is, in place of the section's Measured"))},
                   QObject::tr("Add Line"), QObject::tr("Line %1"), 0)
      .withTooltip(QObject::tr("Lines of the section measured otherwise than Measured says"));
}

// Measured and the Lines rows into the definition; the defaults are left
// out. A row without a line waits for its pick and is left out too.
void addSectionLengths(const CommandState& state, const QString& sketch, const QJsonArray& curves, Built& result) {
  if (state.choice(QStringLiteral("length_mode")) == QStringLiteral("tangent")) {
    result.def.insert(QStringLiteral("length"), QStringLiteral("tangent"));
  }
  QJsonArray lines;
  QStringList named;
  for (int i = 0; i < state.rows(kSectionLines); ++i) {
    const CommandState row = state.row(kSectionLines, i);
    const Selection& picked = row.items(QStringLiteral("line"));
    if (picked.isEmpty()) {
      continue;
    }
    const SelectionItem& item = picked.first();
    const QString key = CommandState::rowKey(kSectionLines, i, QStringLiteral("line"));
    if (item.owner != sketch || !curves.contains(QJsonValue(item.name))) {
      result = Built::failure(QObject::tr("Pick a line that is in the Section."), key);
      return;
    }
    if (named.contains(item.name)) {
      result = Built::failure(QObject::tr("This line is in the Lines list already."), key);
      return;
    }
    named.append(item.name);
    lines.append(QJsonObject{{QStringLiteral("curve"), item.name},
                             {QStringLiteral("length"), row.choice(QStringLiteral("length_mode"))}});
  }
  if (!lines.isEmpty()) {
    result.def.insert(QStringLiteral("lines"), lines);
  }
}

// An edit's Measured and Lines rows.
void loadSectionLengths(const QJsonObject& feature, CommandState& state, const CommandContext& model) {
  state.setChoice(QStringLiteral("length_mode"),
                  feature.value(QStringLiteral("length")).toString(QStringLiteral("virtual_sharp")));
  const QJsonArray lines = feature.value(QStringLiteral("lines")).toArray();
  state.setRows(kSectionLines, static_cast<int>(lines.size()));
  for (int i = 0; i < static_cast<int>(lines.size()); ++i) {
    const QJsonObject own = lines.at(i).toObject();
    state.setItems(CommandState::rowKey(kSectionLines, i, QStringLiteral("line")),
                   {itemOf(QJsonObject{{QStringLiteral("sketch"), str(feature, "sketch")},
                                       {QStringLiteral("curve"), own.value(QStringLiteral("curve"))}},
                           model)});
    state.setChoice(CommandState::rowKey(kSectionLines, i, QStringLiteral("length_mode")), str(own, "length"));
  }
}

// The finished straight of each line as a dimension on the preview, where a
// line is measured by its Tangent Length (the preview's
// `flange_sizes.lines`): what the feature came out with, read only, as the
// lengths are the sketch's dimensions.
std::vector<PreviewMarker> sectionStraights(const QJsonObject& report) {
  std::vector<PreviewMarker> markers;
  const QJsonArray lines =
      report.value(QStringLiteral("flange_sizes")).toObject().value(QStringLiteral("lines")).toArray();
  for (int i = 0; i < static_cast<int>(lines.size()); ++i) {
    const QJsonObject line = lines.at(i).toObject();
    const std::optional<gp_Pnt> origin = sizePoint(line, QStringLiteral("origin"));
    const std::optional<gp_Dir> direction = sizeDirection(line, QStringLiteral("direction"));
    if (!origin || !direction) {
      continue;
    }
    PreviewMarker marker;
    marker.label = QObject::tr("Line %1").arg(i + 1);
    marker.logged = QStringLiteral("line %1").arg(i + 1);
    marker.point = *origin;
    marker.measuredTo = origin->Translated(gp_Vec(*direction) * line.value(QStringLiteral("length")).toDouble());
    markers.push_back(marker);
  }
  return markers;
}

// What Measured, Lines and Position say in the log, the defaults nothing.
QString sectionLengthsLogged(const CommandState& state) {
  QString said;
  if (state.choice(QStringLiteral("length_mode")) == QStringLiteral("tangent")) {
    said += QStringLiteral(", measured tangent");
  }
  if (state.rows(kSectionLines) > 0) {
    said += QStringLiteral(", %1 own line(s)").arg(state.rows(kSectionLines));
  }
  const QString position = state.choice(QStringLiteral("position"));
  if (onEdge(state) && !position.isEmpty() && position != QStringLiteral("section_start")) {
    said += QStringLiteral(", position %1").arg(position);
  }
  return said;
}

bool contourDirectionIs(const CommandState& s, const char* direction) {
  return !onEdge(s) && s.choice(QStringLiteral("direction")) == key(direction);
}

// The section's longest line (the first of equal ones; none when no line
// has a length): where the Distance arrows start (mitcad#3430).
Selection contourArrowLine(const Selection& section, const CommandContext& context) {
  Selection longest;
  double length = 0.0;
  for (const SelectionItem& item : section) {
    const double size = itemsScale({item}, context);
    if (size > length) {
      length = size;
      longest = {item};
    }
  }
  return longest;
}

// The arrow of a sheet of its own's Distance (Distance 2: `second`) along
// the sketch's normal: turned by Flip, Distance 2 the other way;
// Symmetric's tip at half the distance, where that side's edge lies. It
// starts at the middle of the section's longest line, on the sheet's edge
// in the sketch plane (mitcad#3430): the middle of all the lines, an open
// L's or U's, lies off them, where no sheet is.
std::optional<Manipulator> contourDistanceHandle(const CommandState& state, const CommandContext& context,
                                                 bool second) {
  if (onEdge(state)) {
    return std::nullopt;
  }
  const Selection& section = state.items(QStringLiteral("section"));
  const Selection line = contourArrowLine(section, context);
  std::optional<std::pair<gp_Pnt, gp_Dir>> base = profileNormal(line.isEmpty() ? section : line, context);
  if (!base) {
    return std::nullopt;
  }
  const bool symmetric = contourDirectionIs(state, "symmetric");
  gp_Dir direction = base->second;
  if ((!symmetric && state.checked(QStringLiteral("flip"))) != second) {
    direction.Reverse();
  }
  Manipulator handle = arrow(base->first, direction);
  if (symmetric) {
    handle.factor = 0.5;
  }
  handle.minimum = 0.0;
  handle.scale = itemsScale(section, context);
  // It starts on the section: drawn clear of it, so that a click on a
  // line still picks it.
  handle.clearOfOrigin = true;
  return handle;
}

} // namespace

CommandDef sheetContourFlangeCommand(const CommandContext& context) {
  CommandDef def;
  def.id = QStringLiteral("sheet.contour_flange");
  def.name = QObject::tr("Contour Flange");
  def.icon = QStringLiteral("sheet-contour-flange");
  def.tooltip = QObject::tr("Walls and bends along a sketched section, on a sheet's edge or as a new sheet");
  def.keywords = {QStringLiteral("sheet metal"), QStringLiteral("contour"), QStringLiteral("cross-section"),
                  QStringLiteral("profile"), QStringLiteral("channel"), QStringLiteral("z bend")};
  def.featureType = QStringLiteral("sheet_contour_flange");
  // Without an edge it makes and edits the standalone contour (mitcad#461).
  def.editsAlso = {QStringLiteral("sheet_contour")};
  const auto alone = [](const CommandState& s) { return !onEdge(s); };
  const auto single = [](const CommandState& s) { return s.items(QStringLiteral("edge")).size() == 1; };
  const auto several = [](const CommandState& s) { return s.items(QStringLiteral("edge")).size() > 1; };
  const auto offsets = [](const CommandState& s) { return contourWidthIs(s, "offsets"); };
  const auto width = [](const CommandState& s) { return contourWidthIs(s, "width"); };
  const auto between = [](const CommandState& s) { return contourWidthIs(s, "between"); };
  const auto limited = [](const CommandState& s) { return contourWidthIs(s, "width") || contourWidthIs(s, "between"); };
  const auto ownGap = [](const CommandState& s) {
    return s.items(QStringLiteral("edge")).size() > 1 && s.checked(QStringLiteral("custom_gap"));
  };
  const auto own = [](const CommandState& s) {
    return !onEdge(s) && s.choice(QStringLiteral("rules")) == QStringLiteral("new");
  };
  def.inputs = {
      selectionInput(QStringLiteral("section"), QObject::tr("Section"), SelectKind::SketchCurve, 1, 0)
          .withTooltip(QObject::tr("Lines of one sketch and arcs between them, in running order; without an edge, a sheet per chain"))
          .withAccepts(isSectionLine),
      selectionInput(QStringLiteral("edge"), QObject::tr("Edge"), SelectKind::Edge | SelectKind::Face, 0, 0)
          .withTooltip(QObject::tr("Straight edges of a sheet; the section starts on the first, at right angles to it"))
          .withAccepts(takesSheetWalls(context)),
      // What the lines' lengths are, and the first bend's place (mitcad#7307).
      choiceInput(QStringLiteral("length_mode"), QObject::tr("Measured"), kSectionLengths,
                  QStringLiteral("virtual_sharp"))
          .withTooltip(QObject::tr("What a line's length is: between virtual sharps, or its finished straight")),
      sectionLinesInput(),
      choiceInput(QStringLiteral("position"), QObject::tr("Position"), kSectionPositions,
                  QStringLiteral("section_start"))
          .withTooltip(QObject::tr("Where the first bend lies on the edge; Section Start: its virtual sharp there"))
          .withVisible(onEdge),
      // On an edge: how much of it.
      choiceInput(QStringLiteral("width_type"), QObject::tr("Width"), kContourWidths, QStringLiteral("edge"))
          .withTooltip(QObject::tr("How much of the edge the section runs along"))
          .withVisible(single),
      valueInput(QStringLiteral("start"), QObject::tr("Start Offset"), ValueKind::Length, QStringLiteral("0 mm"))
          .withStepMinimum(0.0)
          .withTooltip(QObject::tr("How far the sheet starts in from the edge's start"))
          .withVisible(offsets),
      valueInput(QStringLiteral("end"), QObject::tr("End Offset"), ValueKind::Length, QStringLiteral("0 mm"))
          .withStepMinimum(0.0)
          .withTooltip(QObject::tr("How far the sheet ends short of the edge's other end"))
          .withVisible(offsets),
      valueInput(QStringLiteral("length"), QObject::tr("Length"), ValueKind::Length, QStringLiteral("10 mm"))
          .withStepMinimum(0.0, true)
          .withTooltip(QObject::tr("How far along the edge from the point"))
          .withVisible(width),
      selectionInput(QStringLiteral("from"), QObject::tr("From"), kPointKinds | kPlaneKinds, 0, 1)
          .withTooltip(QObject::tr("A point, or a plane across the edge; for a Width, none: the section's plane"))
          .withVisible(limited),
      selectionInput(QStringLiteral("to"), QObject::tr("To"), kPointKinds | kPlaneKinds, 0, 1)
          .withTooltip(QObject::tr("The other point, or a plane across the edge"))
          .withVisible(between),
      checkInput(QStringLiteral("reverse"), QObject::tr("Reverse"), false)
          .withTooltip(QObject::tr("Off: the width runs towards the edge's farther end from the point"))
          .withVisible(width),
      // On several edges: their corners, as Flange's.
      choiceInput(QStringLiteral("miter"), QObject::tr("Miter"), kFlangeMiters, QStringLiteral("bisect"))
          .withTooltip(QObject::tr("Where two walls meet: cut on the corner's bisecting plane, or one wall runs past"))
          .withVisible(several),
      checkInput(QStringLiteral("custom_gap"), QObject::tr("Own Corner Gap"), false)
          .withTooltip(QObject::tr("Off: the gap between the walls at a corner is the sheet's thickness"))
          .withVisible(several),
      valueInput(QStringLiteral("corner_gap"), QObject::tr("Corner Gap"), ValueKind::Length, QStringLiteral("1 mm"))
          .withStepMinimum(0.0)
          .withTooltip(QObject::tr("The gap between two walls where they meet; 0 where they only touch along a line"))
          .withVisible(ownGap),
      // A corner's own Miter, as Flange's (mitcad#3380).
      cornerMitersInput(several),
      // Without an edge: a sheet of its own (its options: mitcad#3317).
      choiceInput(QStringLiteral("wall"), QObject::tr("Wall Location"), kContourWalls, QStringLiteral("side1"))
          .withTooltip(
              QObject::tr("Side 1: right of the lines as they run, seen from the sketch's front; Center: half on each side"))
          .withVisible(alone),
      choiceInput(QStringLiteral("direction"), QObject::tr("Direction"), kContourDirections,
                  QStringLiteral("one_side"))
          .withTooltip(QObject::tr("Which way the sheet runs from the sketch's plane"))
          .withVisible(alone),
      valueInput(QStringLiteral("distance"), QObject::tr("Distance"), ValueKind::Length, QStringLiteral("20 mm"))
          .withStepMinimum(0.0, true)
          .withTooltip(QObject::tr("How far the sheet runs along the sketch's normal; Symmetric: its whole width"))
          .withVisible(alone)
          .withKeyboardFirst()
          .withManipulator([](const CommandState& state, const CommandContext& model) {
            return contourDistanceHandle(state, model, false);
          }),
      valueInput(QStringLiteral("distance2"), QObject::tr("Distance 2"), ValueKind::Length, QStringLiteral("10 mm"))
          .withStepMinimum(0.0)
          .withTooltip(QObject::tr("How far the sheet runs the other way"))
          .withVisible([](const CommandState& s) { return contourDirectionIs(s, "two_sides"); })
          .withManipulator([](const CommandState& state, const CommandContext& model) {
            return contourDistanceHandle(state, model, true);
          }),
      flipInput(QStringLiteral("flip"), QObject::tr("Flip")).withVisible([](const CommandState& s) {
        return !onEdge(s) && !contourDirectionIs(s, "symmetric");
      }),
      choiceInput(QStringLiteral("operation"), QObject::tr("Operation"), kContourOperations,
                  QStringLiteral("new_body"))
          .withTooltip(QObject::tr("New Component: the sheet in a new component of the active one"))
          .withVisible(alone),
      rulesInput(context).withVisible(alone),
      editingInput(),
      // The type an edit loaded: an edit keeps it.
      textInput(QStringLiteral("edited"), QString()).withVisible([](const CommandState&) { return false; }),
  };
  def.inputs += ruleInputs(own, false);
  // Radius on both; the bend relief only on an edge, where the section's
  // span may end inside it.
  for (InputDef& input : overrideInputs(true)) {
    if (input.id.startsWith(QStringLiteral("relief")) || input.id == QStringLiteral("custom_relief")) {
      std::function<bool(const CommandState&)> shown = input.visible;
      input.visible = [shown](const CommandState& s) { return onEdge(s) && (!shown || shown(s)); };
    }
    def.inputs << input;
  }
  // On an edge, its offsets and its bend relief as dimensions in the view,
  // as Flange's (mitcad#4052, after mitcad#3717); the section's angles and
  // lengths are its sketch's dimensions (its Length here is the Width's).
  for (InputDef& input : def.inputs) {
    if (input.id == QStringLiteral("start") || input.id == QStringLiteral("end") ||
        input.id == QStringLiteral("relief_width") || input.id == QStringLiteral("relief_depth")) {
      input.withPreviewManipulator(flangeSizeHandle(input.id));
    }
  }
  def.previewMarkers = sectionStraights;
  def.enabled = [&context] { return hasSketches(context); };
  def.init = startRules;
  def.build = [&context](const CommandState& state, const CommandContext&) {
    Built result;
    QString sketch;
    QJsonArray curves;
    for (const SelectionItem& item : state.items(QStringLiteral("section"))) {
      if (sketch.isEmpty()) {
        sketch = item.owner;
      } else if (item.owner != sketch) {
        // Several chains of one contour flange lie in one sketch's plane
        // (mitcad#3317).
        return Built::failure(QObject::tr("Select lines of one sketch: all chains of a section lie in its plane."),
                              QStringLiteral("section"));
      }
      curves.append(item.name);
    }
    const QString type = contourType(state);
    const QString edited = state.text(QStringLiteral("edited"));
    if (!edited.isEmpty() && edited != type) {
      return Built::failure(edited == QStringLiteral("sheet_contour")
                                ? QObject::tr("This contour flange is a sheet of its own; add a new one to put a "
                                              "section on an edge.")
                                : QObject::tr("This contour flange stays on an edge; add a new one for a sheet of "
                                              "its own."),
                            QStringLiteral("edge"));
    }
    if (type == QStringLiteral("sheet_contour")) {
      result.def = {{QStringLiteral("type"), type},
                    {QStringLiteral("rules"), rulesValue(state, context)},
                    {QStringLiteral("sketch"), sketch},
                    {QStringLiteral("curves"), curves},
                    {QStringLiteral("width"), state.expression(QStringLiteral("distance"))}};
      const QString wall = state.choice(QStringLiteral("wall"));
      if (wall == QStringLiteral("side2")) {
        result.def.insert(QStringLiteral("side"), QStringLiteral("left"));
      } else if (wall == QStringLiteral("center")) {
        result.def.insert(QStringLiteral("side"), QStringLiteral("center"));
      }
      const QString direction = state.choice(QStringLiteral("direction"));
      if (direction == QStringLiteral("symmetric")) {
        result.def.insert(QStringLiteral("symmetric"), true);
      } else {
        if (state.checked(QStringLiteral("flip"))) {
          result.def.insert(QStringLiteral("reverse"), true);
        }
        if (direction == QStringLiteral("two_sides")) {
          result.def.insert(QStringLiteral("width2"), state.expression(QStringLiteral("distance2")));
        }
      }
      if (state.choice(QStringLiteral("operation")) == QStringLiteral("new_component")) {
        result.def.insert(QStringLiteral("new_component"), true);
      }
      if (state.checked(QStringLiteral("custom_radius"))) {
        result.def.insert(QStringLiteral("radius"), state.expression(QStringLiteral("radius")));
      }
      addSectionLengths(state, sketch, curves, result);
      return result;
    }
    // On edges of one sheet: each edge's boundary, the first the section's.
    const Selection& edges = state.items(QStringLiteral("edge"));
    const QString body = edges.first().owner;
    QJsonValue boundary;
    QJsonArray further;
    // Along the whole of an edge the sheet keeps in pieces; a width of its
    // own lies on the piece picked.
    const bool whole = edges.size() > 1 || state.choice(QStringLiteral("width_type")) == QStringLiteral("edge");
    for (qsizetype i = 0; i < edges.size(); ++i) {
      const QJsonObject pick = sheetPick(edges.at(i), context, result, QStringLiteral("edge"),
                                         loadedBoundary(state, QStringLiteral("edge"), edges.at(i), i));
      if (!result.error.isEmpty()) {
        return result;
      }
      const QString refusal = flangeEdgeRefusal(pick, i, edges.size());
      if (!refusal.isEmpty()) {
        return Built::failure(refusal, QStringLiteral("edge"));
      }
      if (edges.at(i).owner != body) {
        return Built::failure(QObject::tr("Select edges of one sheet for one contour flange."), QStringLiteral("edge"));
      }
      addPicked(pick, whole, boundary, further);
    }
    result.def = {{QStringLiteral("type"), type},
                  {QStringLiteral("body"), body},
                  {QStringLiteral("boundary"), boundary},
                  {QStringLiteral("sketch"), sketch},
                  {QStringLiteral("curves"), curves}};
    if (!further.isEmpty()) {
      result.def.insert(QStringLiteral("boundaries"), further);
      if (state.choice(QStringLiteral("miter")) != QStringLiteral("bisect")) {
        result.def.insert(QStringLiteral("miter"), state.choice(QStringLiteral("miter")));
      }
      if (state.checked(QStringLiteral("custom_gap"))) {
        result.def.insert(QStringLiteral("corner_gap"), state.expression(QStringLiteral("corner_gap")));
      }
      // The corners with their own Miter (mitcad#3380), by the edges'
      // order: the section's edge first.
      QJsonArray all;
      all.append(boundary);
      for (const QJsonValue next : further) {
        all.append(next);
      }
      const QJsonArray corners = cornerMiters(state, body, all, context, result);
      if (!result.error.isEmpty()) {
        return result;
      }
      if (!corners.isEmpty()) {
        result.def.insert(QStringLiteral("corner_miters"), corners);
      }
    } else {
      const QString widthType = state.choice(QStringLiteral("width_type"));
      const Selection& from = state.items(QStringLiteral("from"));
      const Selection& to = state.items(QStringLiteral("to"));
      if (widthType == QStringLiteral("offsets")) {
        result.def.insert(QStringLiteral("extent"),
                          QJsonObject{{QStringLiteral("type"), QStringLiteral("offsets")},
                                      {QStringLiteral("start"), state.expression(QStringLiteral("start"))},
                                      {QStringLiteral("end"), state.expression(QStringLiteral("end"))}});
      } else if (widthType == QStringLiteral("width")) {
        QJsonObject extent{{QStringLiteral("type"), QStringLiteral("width")},
                           {QStringLiteral("width"), state.expression(QStringLiteral("length"))}};
        if (!from.isEmpty()) {
          extent.insert(QStringLiteral("from"), from.first().reference());
          addLoadedPoint(extent, "from", QStringLiteral("from"), state);
        }
        if (state.checked(QStringLiteral("reverse"))) {
          extent.insert(QStringLiteral("reverse"), true);
        }
        result.def.insert(QStringLiteral("extent"), extent);
      } else if (widthType == QStringLiteral("between")) {
        if (from.isEmpty() || to.isEmpty()) {
          return Built::failure(QObject::tr("Select the two points or planes the section runs between."),
                                from.isEmpty() ? QStringLiteral("from") : QStringLiteral("to"));
        }
        QJsonObject extent{{QStringLiteral("type"), QStringLiteral("between")},
                           {QStringLiteral("from"), from.first().reference()},
                           {QStringLiteral("to"), to.first().reference()}};
        addLoadedPoint(extent, "from", QStringLiteral("from"), state);
        addLoadedPoint(extent, "to", QStringLiteral("to"), state);
        result.def.insert(QStringLiteral("extent"), extent);
      }
    }
    addOverrides(result.def, state);
    const QString position = state.choice(QStringLiteral("position"));
    if (!position.isEmpty() && position != QStringLiteral("section_start")) {
      result.def.insert(QStringLiteral("position"), position);
    }
    addSectionLengths(state, sketch, curves, result);
    return result;
  };
  // The walls loaded by the names the body has for them there (mitcad#7820).
  def.rolledBack = wallsRolledBack(def.name, {QStringLiteral("edge")});
  def.load = [](const QJsonObject& feature, CommandState& state, const CommandContext& model) {
    const QString type = str(feature, "type");
    state.setText(QStringLiteral("edited"), type);
    state.setChecked(QStringLiteral("editing"), true);
    const QString sketch = str(feature, "sketch");
    Selection section;
    for (const QJsonValue& curve : feature.value(QStringLiteral("curves")).toArray()) {
      section.append(itemOf(QJsonObject{{QStringLiteral("sketch"), sketch}, {QStringLiteral("curve"), curve}}, model));
    }
    state.setItems(QStringLiteral("section"), section);
    loadSectionLengths(feature, state, model);
    state.setChoice(QStringLiteral("position"),
                    feature.value(QStringLiteral("position")).toString(QStringLiteral("section_start")));
    if (type == QStringLiteral("sheet_contour")) {
      state.setItems(QStringLiteral("edge"), {});
      state.setChoice(QStringLiteral("rules"), str(feature, "rules"));
      loadValue(state, QStringLiteral("distance"), feature.value(QStringLiteral("width")), feature, model);
      const QString side = str(feature, "side");
      state.setChoice(QStringLiteral("wall"), side == QStringLiteral("left")     ? QStringLiteral("side2")
                                              : side == QStringLiteral("center") ? QStringLiteral("center")
                                                                                 : QStringLiteral("side1"));
      const bool symmetric = feature.value(QStringLiteral("symmetric")).toBool();
      const bool twoSides = feature.contains(QStringLiteral("width2"));
      state.setChoice(QStringLiteral("direction"), symmetric  ? QStringLiteral("symmetric")
                                                   : twoSides ? QStringLiteral("two_sides")
                                                              : QStringLiteral("one_side"));
      if (twoSides) {
        loadValue(state, QStringLiteral("distance2"), feature.value(QStringLiteral("width2")), feature, model);
      }
      state.setChecked(QStringLiteral("flip"), feature.value(QStringLiteral("reverse")).toBool());
      state.setChoice(QStringLiteral("operation"), feature.value(QStringLiteral("new_component")).toBool()
                                                       ? QStringLiteral("new_component")
                                                       : QStringLiteral("new_body"));
      loadOverrides(feature, state, model);
      return;
    }
    const QString body = str(feature, "body");
    Selection edges{wallFace(body, feature.value(QStringLiteral("boundary")).toObject())};
    for (const QJsonValue further : feature.value(QStringLiteral("boundaries")).toArray()) {
      edges.append(wallFace(body, further.toObject()));
    }
    state.setItems(QStringLiteral("edge"), edges);
    keepLoadedBoundaries(state, QStringLiteral("edge"), featureBoundaries(feature));
    state.setChoice(QStringLiteral("miter"), feature.value(QStringLiteral("miter")).toString(QStringLiteral("bisect")));
    // The corners with their own Miter (mitcad#3380).
    loadCornerMiters(feature, state);
    if (feature.contains(QStringLiteral("corner_gap"))) {
      state.setChecked(QStringLiteral("custom_gap"), true);
      loadValue(state, QStringLiteral("corner_gap"), feature.value(QStringLiteral("corner_gap")), feature, model);
    }
    const QJsonObject extent = feature.value(QStringLiteral("extent")).toObject();
    const QString kind = str(extent, "type");
    state.setChoice(QStringLiteral("width_type"), kind.isEmpty() ? QStringLiteral("edge") : kind);
    if (kind == QStringLiteral("offsets")) {
      loadValue(state, QStringLiteral("start"), extent.value(QStringLiteral("start")), feature, model);
      loadValue(state, QStringLiteral("end"), extent.value(QStringLiteral("end")), feature, model);
    } else if (kind == QStringLiteral("width")) {
      loadValue(state, QStringLiteral("length"), extent.value(QStringLiteral("width")), feature, model);
      state.setChecked(QStringLiteral("reverse"), extent.value(QStringLiteral("reverse")).toBool());
    }
    for (const char* limit : {"from", "to"}) {
      keepLoadedPoint(extent, limit, key(limit), state);
      const QJsonValue ref = extent.value(key(limit));
      if (ref.isUndefined() || ref.isNull()) {
        continue;
      }
      const SelectionItem item = itemOf(ref, model);
      if (!item.owner.isEmpty() || !item.name.isEmpty()) {
        state.setItems(key(limit), {item});
      }
    }
    loadOverrides(feature, state, model);
  };
  def.describe = [](const CommandState& state, const CommandContext&) {
    const qsizetype lines = state.items(QStringLiteral("section")).size();
    if (!onEdge(state)) {
      // The wall, the direction and the operation (mitcad#3317).
      QString options = QStringLiteral(", wall %1, %2").arg(state.choice(QStringLiteral("wall")),
                                                              state.choice(QStringLiteral("direction")));
      if (contourDirectionIs(state, "two_sides")) {
        options += QStringLiteral(" %1").arg(text(state, "distance2"));
      }
      if (state.choice(QStringLiteral("operation")) == QStringLiteral("new_component")) {
        options += QStringLiteral(", new component");
      }
      options += sectionLengthsLogged(state);
      return QStringLiteral("Added contour flange of %1 line(s) as a new sheet, distance %2%3")
          .arg(lines)
          .arg(text(state, "distance"), options);
    }
    const qsizetype edges = state.items(QStringLiteral("edge")).size();
    const QString width = edges > 1 ? QStringLiteral("edge") : state.choice(QStringLiteral("width_type"));
    // The corners with their own Miter (mitcad#3380).
    const int own = edges > 1 ? state.rows(kCornerMiters) : 0;
    const QString corners = own > 0 ? QStringLiteral(", %1 corner miters").arg(own) : QString();
    return QStringLiteral("Added contour flange of %1 line(s) on %2 edge(s), width %3%4")
        .arg(lines)
        .arg(edges)
        .arg(width, corners + sectionLengthsLogged(state));
  };
  return def;
}

// ---------------------------------------------------------------------------
// Corner Seam and Rip (mitcad#3123; the model's `sheet_corner_seam` and
// `sheet_rip`): the seam between two walls of an existing sheet that meet at
// a corner, and a rip through a flat face of an existing sheet.

namespace {

// How the two walls of a corner seam meet (the model's `seam`).
const Choices kSeamTypes = {{QStringLiteral("symmetric"), QStringLiteral("Symmetric Gap")},
                            {QStringLiteral("overlap"), QStringLiteral("Overlap")},
                            {QStringLiteral("reverse_overlap"), QStringLiteral("Reverse Overlap")},
                            {QStringLiteral("miter"), QStringLiteral("45° Miter")}};
// Where a rip runs through its face (the model's `mode`).
const Choices kRipModes = {{QStringLiteral("face_extents"), QStringLiteral("Face Extents")},
                           {QStringLiteral("point_to_point"), QStringLiteral("Point to Point")},
                           {QStringLiteral("single_point"), QStringLiteral("Single Point")}};
[[maybe_unused]] constexpr const char* kSeamLabels[] = {
    QT_TRANSLATE_NOOP("Choice", "Symmetric Gap"),  QT_TRANSLATE_NOOP("Choice", "Overlap"),
    QT_TRANSLATE_NOOP("Choice", "Reverse Overlap"), QT_TRANSLATE_NOOP("Choice", "45° Miter"),
    QT_TRANSLATE_NOOP("Choice", "Face Extents"),   QT_TRANSLATE_NOOP("Choice", "Point to Point"),
    QT_TRANSLATE_NOOP("Choice", "Single Point")};

// The boundary of a picked wall, or an error in `built` (a wall that is
// not straight included). `stored`: as for sheetPick.
QJsonValue straightBoundary(const SelectionItem& item, const CommandContext& context, Built& built,
                            const QString& input, const QString& notStraight,
                            const QJsonObject& stored = QJsonObject()) {
  const QJsonObject pick = sheetPick(item, context, built, input, stored);
  if (!built.error.isEmpty()) {
    return {};
  }
  const QJsonValue boundary = pick.value(QStringLiteral("boundary"));
  if (!boundary.isObject() || !pick.value(QStringLiteral("straight")).toBool()) {
    built = Built::failure(notStraight, input);
    return {};
  }
  return boundary;
}

// An optional length typed in the panel goes into the definition; an empty
// one leaves the model's default.
void insertOptional(QJsonObject& def, const CommandState& state, const char* id) {
  if (!state.text(key(id)).trimmed().isEmpty()) {
    def.insert(key(id), state.expression(key(id)));
  }
}

} // namespace

CommandDef sheetCornerSeamCommand(const CommandContext& context) {
  CommandDef def;
  def.id = QStringLiteral("sheet.corner_seam");
  def.name = QObject::tr("Corner Seam");
  def.icon = QStringLiteral("sheet-corner-seam");
  def.tooltip = QObject::tr("Joins two walls of a sheet at a corner with a gap, an overlap or a miter");
  def.keywords = {QStringLiteral("sheet metal"), QStringLiteral("corner"), QStringLiteral("seam"),
                  QStringLiteral("miter"), QStringLiteral("overlap"), QStringLiteral("extend")};
  def.featureType = QStringLiteral("sheet_corner_seam");
  def.inputs = {
      selectionInput(QStringLiteral("edges"), QObject::tr("Wall Ends"), SelectKind::Face | SelectKind::Edge, 2, 2)
          .withTooltip(QObject::tr("The ends of the two walls that meet at the corner, the first wall first"))
          .withAccepts(takesSheetWalls(context)),
      choiceInput(QStringLiteral("seam"), QObject::tr("Seam"), kSeamTypes, QStringLiteral("symmetric"))
          .withTooltip(QObject::tr("How the walls meet: neither over the other, one over the other, or mitered")),
      valueInput(QStringLiteral("gap"), QObject::tr("Gap"), ValueKind::Length, QString())
          .withStepMinimum(0.0)
          .withTooltip(QObject::tr("Between the two walls"))
          .withAuto([](const CommandState&, const CommandContext&) { return QObject::tr("The thickness"); }),
      checkInput(QStringLiteral("extend"), QObject::tr("Extend Corner"), true)
          .withTooltip(QObject::tr("Runs walls that end short of the corner on to the seam")),
  };
  def.enabled = [&context] { return hasSheets(context); };
  def.build = [&context](const CommandState& state, const CommandContext&) {
    Built result;
    const Selection& picks = state.items(QStringLiteral("edges"));
    const QString body = oneBody(picks, result, QStringLiteral("edges"));
    if (body.isEmpty()) {
      return result;
    }
    QJsonArray edges;
    for (qsizetype i = 0; i < picks.size(); ++i) {
      edges.append(straightBoundary(picks.at(i), context, result, QStringLiteral("edges"),
                                    QObject::tr("Select the straight ends of two walls."),
                                    loadedBoundary(state, QStringLiteral("edges"), picks.at(i), i)));
      if (!result.error.isEmpty()) {
        return result;
      }
    }
    if (edges[0].toObject().value(QStringLiteral("panel")) == edges[1].toObject().value(QStringLiteral("panel"))) {
      return Built::failure(QObject::tr("Select the ends of two different walls."), QStringLiteral("edges"));
    }
    result.def = {{QStringLiteral("type"), QStringLiteral("sheet_corner_seam")},
                  {QStringLiteral("body"), body},
                  {QStringLiteral("edges"), edges},
                  {QStringLiteral("seam"), state.choice(QStringLiteral("seam"))},
                  {QStringLiteral("extend"), state.checked(QStringLiteral("extend"))}};
    insertOptional(result.def, state, "gap");
    return result;
  };
  // The walls loaded by the names the body has for them there (mitcad#7820).
  def.rolledBack = wallsRolledBack(def.name, {QStringLiteral("edges")});
  def.load = [](const QJsonObject& feature, CommandState& state, const CommandContext& model) {
    const QString body = str(feature, "body");
    Selection edges;
    for (const QJsonValue& edge : feature.value(QStringLiteral("edges")).toArray()) {
      edges.append(wallFace(body, edge.toObject()));
    }
    state.setItems(QStringLiteral("edges"), edges);
    keepLoadedBoundaries(state, QStringLiteral("edges"), feature.value(QStringLiteral("edges")).toArray());
    state.setChoice(QStringLiteral("seam"), feature.value(QStringLiteral("seam")).toString(QStringLiteral("symmetric")));
    state.setChecked(QStringLiteral("extend"), feature.value(QStringLiteral("extend")).toBool(false));
    if (feature.contains(QStringLiteral("gap"))) {
      loadValue(state, QStringLiteral("gap"), feature.value(QStringLiteral("gap")), feature, model);
    }
  };
  def.describe = [](const CommandState& state, const CommandContext&) {
    return QStringLiteral("Added corner seam, %1, gap %2%3")
        .arg(state.choice(QStringLiteral("seam")), text(state, "gap"),
             state.checked(QStringLiteral("extend")) ? QStringLiteral(", extended") : QString());
  };
  return def;
}

CommandDef sheetRipCommand(const CommandContext& context) {
  CommandDef def;
  def.id = QStringLiteral("sheet.rip");
  def.name = QObject::tr("Rip");
  def.icon = QStringLiteral("sheet-rip");
  def.tooltip = QObject::tr("Rips a flat face of a sheet open along a line, so that it unfolds there");
  def.keywords = {QStringLiteral("sheet metal"), QStringLiteral("slit"), QStringLiteral("split"),
                  QStringLiteral("open"), QStringLiteral("seam")};
  def.featureType = QStringLiteral("sheet_rip");
  const auto byLine = [](const CommandState& s) {
    return s.choice(QStringLiteral("mode")) != QStringLiteral("single_point");
  };
  const auto atPoint = [](const CommandState& s) {
    return s.choice(QStringLiteral("mode")) == QStringLiteral("single_point");
  };
  const std::function<bool(const SelectionItem&)> isWall = takesSheetWalls(context);
  def.inputs = {
      selectionInput(QStringLiteral("face"), QObject::tr("Face"), SelectKind::Face, 1, 1)
          .withTooltip(QObject::tr("The flat face of the sheet to rip"))
          .withAccepts(isPanelFace),
      choiceInput(QStringLiteral("mode"), QObject::tr("Type"), kRipModes, QStringLiteral("face_extents"))
          .withTooltip(QObject::tr("Across the whole face, between two points, or from a point on an edge")),
      selectionInput(QStringLiteral("line"), QObject::tr("Rip Line"), SelectKind::SketchCurve, 0, 1)
          .withTooltip(QObject::tr("A sketch line on the face"))
          .withAccepts(isLine)
          .withVisible(byLine),
      selectionInput(QStringLiteral("edge"), QObject::tr("Edge"), SelectKind::Face | SelectKind::Edge, 0, 1)
          .withTooltip(QObject::tr("A straight edge of the face the rip starts from, square to it"))
          .withAccepts(isWall)
          .withVisible(atPoint),
      // mitcad#3378: where on the edge the rip starts.
      selectionInput(QStringLiteral("point"), QObject::tr("Point"),
                     kPointKinds | SelectKind::Face | SelectKind::Edge, 0, 1)
          .withTooltip(QObject::tr("Where on the edge the rip starts: a vertex, a sketch point or a point on the edge"))
          .withAccepts([isWall](const SelectionItem& item) { return isPointLike(item) || isWall(item); })
          .withVisible(atPoint),
      valueInput(QStringLiteral("offset"), QObject::tr("Offset"), ValueKind::Length, QStringLiteral("0 mm"))
          .withTooltip(QObject::tr("Along the edge from the point, or from the edge's middle"))
          .withVisible(atPoint),
      valueInput(QStringLiteral("gap"), QObject::tr("Gap"), ValueKind::Length, QString())
          .withStepMinimum(0.0, true)
          .withTooltip(QObject::tr("The width of the rip"))
          .withAuto([](const CommandState&, const CommandContext&) { return QObject::tr("The thickness"); }),
  };
  def.enabled = [&context] { return hasSheets(context); };
  def.build = [&context, isWall](const CommandState& state, const CommandContext&) {
    Built result;
    const SelectionItem face = state.items(QStringLiteral("face")).first();
    const QJsonObject panel = pickedPanel(face, context, result, QStringLiteral("face"));
    if (!result.error.isEmpty()) {
      return result;
    }
    const QString mode = state.choice(QStringLiteral("mode"));
    result.def = {{QStringLiteral("type"), QStringLiteral("sheet_rip")},
                  {QStringLiteral("body"), face.owner},
                  {QStringLiteral("panel"), panel},
                  {QStringLiteral("mode"), mode}};
    if (mode == QStringLiteral("single_point")) {
      const Selection& edge = state.items(QStringLiteral("edge"));
      const Selection& point = state.items(QStringLiteral("point"));
      // A point clicked on a wall of the face (mitcad#3378): the model's
      // answer gives its boundary and how far along it the point lies.
      const bool onWall = !point.isEmpty() && isWall(point.first());
      QJsonObject picked;
      if (onWall) {
        if (!point.first().at) {
          return Built::failure(QObject::tr("Select a point on the edge the rip starts from."),
                                QStringLiteral("point"));
        }
        picked = sheetPick(point.first(), context, result, QStringLiteral("point"));
        if (!result.error.isEmpty()) {
          return result;
        }
        if (!picked.value(QStringLiteral("along")).isDouble()) {
          return Built::failure(QObject::tr("Select a point on a straight edge of the face."),
                                QStringLiteral("point"));
        }
      }
      QJsonValue boundary;
      if (!edge.isEmpty()) {
        boundary = straightBoundary(edge.first(), context, result, QStringLiteral("edge"),
                                    QObject::tr("Select a straight edge of the face."),
                                    loadedBoundary(state, QStringLiteral("edge"), edge.first(), 0));
        if (!result.error.isEmpty()) {
          return result;
        }
      } else if (onWall) {
        // The edge the point was clicked on.
        boundary = picked.value(QStringLiteral("boundary"));
      } else {
        return Built::failure(QObject::tr("Select a straight edge of the face."), QStringLiteral("edge"));
      }
      if (boundary.toObject().value(QStringLiteral("panel")).toObject() != panel) {
        return Built::failure(QObject::tr("Select an edge of the face being ripped."), QStringLiteral("edge"));
      }
      if (onWall && picked.value(QStringLiteral("boundary")) != boundary) {
        return Built::failure(QObject::tr("Select a point on the edge the rip starts from."),
                              QStringLiteral("point"));
      }
      result.def.insert(QStringLiteral("edge"), boundary);
      if (onWall) {
        result.def.insert(QStringLiteral("at"), picked.value(QStringLiteral("along")));
      } else if (!point.isEmpty()) {
        result.def.insert(QStringLiteral("point"), point.first().reference());
      }
      result.def.insert(QStringLiteral("offset"), state.expression(QStringLiteral("offset")));
    } else {
      const Selection& line = state.items(QStringLiteral("line"));
      if (line.isEmpty()) {
        return Built::failure(QObject::tr("Select a sketch line on the face."), QStringLiteral("line"));
      }
      result.def.insert(QStringLiteral("line"), QJsonObject{{QStringLiteral("sketch"), line.first().owner},
                                                            {QStringLiteral("curve"), line.first().name}});
    }
    insertOptional(result.def, state, "gap");
    return result;
  };
  // Its face and edge found where the feature finds them (mitcad#5908,
  // mitcad#7820).
  def.rolledBack = [panels = panelsRolledBack(def.name),
                    walls = wallsRolledBack(def.name, {QStringLiteral("edge")})](CommandState& state,
                                                                                 const CommandContext& model) {
    panels(state, model);
    walls(state, model);
  };
  def.load = [](const QJsonObject& feature, CommandState& state, const CommandContext& model) {
    const QString body = str(feature, "body");
    loadPanel(state, QStringLiteral("face"), body, feature.value(QStringLiteral("panel")).toObject(), model);
    state.setChoice(QStringLiteral("mode"), str(feature, "mode"));
    if (feature.value(QStringLiteral("line")).isObject()) {
      const QJsonObject line = feature.value(QStringLiteral("line")).toObject();
      state.setItems(QStringLiteral("line"), {SelectionItem{SelectKind::SketchCurve, str(line, "sketch"),
                                                            str(line, "curve"), QStringLiteral("line")}});
    }
    if (feature.value(QStringLiteral("edge")).isObject()) {
      const SelectionItem wall = wallFace(body, feature.value(QStringLiteral("edge")).toObject());
      state.setItems(QStringLiteral("edge"), {wall});
      keepLoadedBoundaries(state, QStringLiteral("edge"), QJsonArray{feature.value(QStringLiteral("edge"))});
      // The rip's point (mitcad#3378): a point reference as it is, a place
      // on the edge as the wall clicked there (the model's `line` of the
      // edge, from its start to its end).
      if (feature.contains(QStringLiteral("point"))) {
        const SelectionItem item = itemOf(feature.value(QStringLiteral("point")), model);
        if (item.isValid()) {
          state.setItems(QStringLiteral("point"), {item});
        }
      } else if (feature.value(QStringLiteral("at")).isDouble()) {
        try {
          const QJsonObject line = model
                                       .queryObject({{QStringLiteral("query"), QStringLiteral("sheet_reference")},
                                                     {QStringLiteral("body"), body},
                                                     {QStringLiteral("face"), wall.name}})
                                       .value(QStringLiteral("line"))
                                       .toObject();
          const QJsonArray start = line.value(QStringLiteral("start")).toArray();
          const QJsonArray end = line.value(QStringLiteral("end")).toArray();
          if (start.size() == 3 && end.size() == 3) {
            const double along = feature.value(QStringLiteral("at")).toDouble();
            SelectionItem clicked = wall;
            std::array<double, 3> at{};
            for (int i = 0; i < 3; ++i) {
              at[static_cast<std::size_t>(i)] =
                  start[i].toDouble() + along * (end[i].toDouble() - start[i].toDouble());
            }
            clicked.at = at;
            state.setItems(QStringLiteral("point"), {clicked});
          }
        } catch (const std::exception&) {
          // The edge is gone where the model is now: no point to show.
        }
      }
    }
    for (const char* field : {"offset", "gap"}) {
      const QString id = key(field);
      if (feature.contains(id)) {
        loadValue(state, id, feature.value(id), feature, model);
      }
    }
  };
  def.describe = [](const CommandState& state, const CommandContext&) {
    return QStringLiteral("Added rip, %1, gap %2").arg(state.choice(QStringLiteral("mode")), text(state, "gap"));
  };
  return def;
}

// ---------------------------------------------------------------------------
// Bump Bending (mitcad#5823, GitHub mitcad/Mitcad#1830; the model's
// `sheet_bump_bend`): a smooth turn made as small parallel bends, from an
// existing bend of a sheet or from a sketched profile, the hits' count and
// places worked out by the model.

namespace {

// Automatic: the fewest bends within the Maximum Deviation; Manual: the
// Number of Bends.
const Choices kBumpModes = {{QStringLiteral("automatic"), QStringLiteral("Automatic")},
                            {QStringLiteral("manual"), QStringLiteral("Manual")}};

// A curve of a profile: lines, and between them an arc or another open
// curve (the model refuses closed ones and curves out of place in words).
bool isProfileCurve(const SelectionItem& item) {
  return item.kind == SelectKind::SketchCurve && item.geometry != QStringLiteral("circle") &&
         item.geometry != QStringLiteral("ellipse");
}

// Whether the bump bending follows an existing bend (else a profile).
bool bumpOnBend(const CommandState& s) { return !s.items(QStringLiteral("bend")).isEmpty(); }

bool bumpManual(const CommandState& s) { return s.choice(QStringLiteral("mode")) == QStringLiteral("manual"); }

} // namespace

CommandDef sheetBumpBendCommand(const CommandContext& context) {
  CommandDef def;
  def.id = QStringLiteral("sheet.bump_bend");
  def.name = QObject::tr("Bump Bending");
  def.icon = QStringLiteral("sheet-bump-bend");
  def.tooltip = QObject::tr("Makes a large-radius bend or sketched turn as small parallel bends");
  def.keywords = {QStringLiteral("sheet metal"), QStringLiteral("bump bend"), QStringLiteral("step bend"),
                  QStringLiteral("incremental bend"), QStringLiteral("press brake"), QStringLiteral("large radius")};
  def.featureType = QStringLiteral("sheet_bump_bend");
  const auto profile = [](const CommandState& s) { return !bumpOnBend(s); };
  const auto automatic = [](const CommandState& s) { return !bumpManual(s); };
  const auto own = [](const CommandState& s) {
    return !bumpOnBend(s) && s.choice(QStringLiteral("rules")) == QStringLiteral("new");
  };
  def.inputs = {
      selectionInput(QStringLiteral("bend"), QObject::tr("Bend"), SelectKind::Face, 0, 1)
          .withTooltip(QObject::tr("A bend of a sheet to replace; or none, and a sketched section"))
          .withAccepts(isBendFace),
      selectionInput(QStringLiteral("section"), QObject::tr("Section"), SelectKind::SketchCurve, 0, 0)
          .withTooltip(QObject::tr("Lines of one sketch with an arc or a curve between two of them, in running order"))
          .withAccepts(isProfileCurve)
          .withVisible(profile),
      choiceInput(QStringLiteral("wall"), QObject::tr("Wall Location"), kContourWalls, QStringLiteral("side1"))
          .withTooltip(
              QObject::tr("Side 1: right of the lines as they run, seen from the sketch's front; Center: half on each side"))
          .withVisible(profile),
      valueInput(QStringLiteral("distance"), QObject::tr("Distance"), ValueKind::Length, QStringLiteral("100 mm"))
          .withStepMinimum(0.0, true)
          .withTooltip(QObject::tr("How far the sheet runs along the sketch's normal: the length of every bend line"))
          .withVisible(profile),
      flipInput(QStringLiteral("flip"), QObject::tr("Flip")).withVisible(profile),
      rulesInput(context).withVisible(profile),
      checkInput(QStringLiteral("own_tooling"), QObject::tr("Own Tooling Radius"), false)
          .withTooltip(QObject::tr("Off: every bend takes the rules' bend radius")),
      valueInput(QStringLiteral("tooling_radius"), QObject::tr("Tooling Radius"), ValueKind::Length,
                 QStringLiteral("2 mm"))
          .withStepMinimum(0.0, true)
          .withTooltip(QObject::tr("The inside radius each bend of the tooling makes"))
          .withVisible([](const CommandState& s) { return s.checked(QStringLiteral("own_tooling")); }),
      checkInput(QStringLiteral("tooling_limit"), QObject::tr("Tooling Limit"), false)
          .withTooltip(QObject::tr("On: a Tooling Radius below the Minimum Inside Radius is refused")),
      valueInput(QStringLiteral("min_radius"), QObject::tr("Minimum Inside Radius"), ValueKind::Length,
                 QStringLiteral("1 mm"))
          .withStepMinimum(0.0)
          .withTooltip(QObject::tr("The smallest inside radius the tooling makes"))
          .withVisible([](const CommandState& s) { return s.checked(QStringLiteral("tooling_limit")); }),
      choiceInput(QStringLiteral("mode"), QObject::tr("Mode"), kBumpModes, QStringLiteral("automatic"))
          .withTooltip(QObject::tr("Automatic: the fewest bends within the Maximum Deviation; Manual: a number of bends")),
      valueInput(QStringLiteral("count"), QObject::tr("Number of Bends"), ValueKind::Unitless, QStringLiteral("9"))
          .withStepMinimum(1.0)
          .withTooltip(QObject::tr("The bends of each turn; their angle, places and flats follow"))
          .withVisible(bumpManual),
      checkInput(QStringLiteral("angle_limit"), QObject::tr("Limit Angle per Bend"), false)
          .withTooltip(QObject::tr("On: no bend turns more than the Maximum Angle per Bend"))
          .withVisible(automatic),
      valueInput(QStringLiteral("max_angle"), QObject::tr("Maximum Angle per Bend"), ValueKind::Angle,
                 QStringLiteral("10 deg"))
          .withStepMinimum(0.0, true)
          .withTooltip(QObject::tr("The largest angle one bend turns"))
          .withVisible([](const CommandState& s) { return !bumpManual(s) && s.checked(QStringLiteral("angle_limit")); }),
      valueInput(QStringLiteral("deviation"), QObject::tr("Maximum Deviation"), ValueKind::Length,
                 QStringLiteral("0.5 mm"))
          .withStepMinimum(0.0, true)
          .withTooltip(QObject::tr("How far the formed inside may lie from the desired one; Manual warns past it")),
      checkInput(QStringLiteral("compare"), QObject::tr("Compare Sections"), false)
          .withTooltip(QObject::tr("On: the desired and the formed inside sections show while the feature is selected")),
      editingInput(),
  };
  def.inputs += ruleInputs(own, false);
  def.enabled = [&context] { return hasSheets(context) || hasSketches(context); };
  def.init = startRules;
  def.build = [&context](const CommandState& state, const CommandContext&) {
    Built result;
    if (bumpOnBend(state)) {
      const SelectionItem bend = state.items(QStringLiteral("bend")).first();
      const QJsonObject id = pickedBend(bend, context, result, QStringLiteral("bend"));
      if (!result.error.isEmpty()) {
        return result;
      }
      result.def = {{QStringLiteral("type"), QStringLiteral("sheet_bump_bend")},
                    {QStringLiteral("body"), bend.owner},
                    {QStringLiteral("bend"), id}};
    } else {
      QString sketch;
      QJsonArray curves;
      for (const SelectionItem& item : state.items(QStringLiteral("section"))) {
        if (sketch.isEmpty()) {
          sketch = item.owner;
        } else if (item.owner != sketch) {
          return Built::failure(QObject::tr("Select curves of one sketch: a section lies in its plane."),
                                QStringLiteral("section"));
        }
        curves.append(item.name);
      }
      if (curves.isEmpty()) {
        return Built::failure(QObject::tr("Select a bend of a sheet, or the lines and curves of a section."),
                              QStringLiteral("bend"));
      }
      result.def = {{QStringLiteral("type"), QStringLiteral("sheet_bump_bend")},
                    {QStringLiteral("rules"), rulesValue(state, context)},
                    {QStringLiteral("sketch"), sketch},
                    {QStringLiteral("curves"), curves},
                    {QStringLiteral("width"), state.expression(QStringLiteral("distance"))}};
      const QString wall = state.choice(QStringLiteral("wall"));
      if (wall == QStringLiteral("side2")) {
        result.def.insert(QStringLiteral("side"), QStringLiteral("left"));
      } else if (wall == QStringLiteral("center")) {
        result.def.insert(QStringLiteral("side"), QStringLiteral("center"));
      }
      if (state.checked(QStringLiteral("flip"))) {
        result.def.insert(QStringLiteral("reverse"), true);
      }
    }
    if (state.checked(QStringLiteral("own_tooling"))) {
      result.def.insert(QStringLiteral("tooling_radius"), state.expression(QStringLiteral("tooling_radius")));
    }
    if (state.checked(QStringLiteral("tooling_limit"))) {
      result.def.insert(QStringLiteral("min_radius"), state.expression(QStringLiteral("min_radius")));
    }
    if (bumpManual(state)) {
      result.def.insert(QStringLiteral("count"), state.expression(QStringLiteral("count")));
    } else if (state.checked(QStringLiteral("angle_limit"))) {
      result.def.insert(QStringLiteral("max_angle"), state.expression(QStringLiteral("max_angle")));
    }
    result.def.insert(QStringLiteral("deviation"), state.expression(QStringLiteral("deviation")));
    if (state.checked(QStringLiteral("compare"))) {
      result.def.insert(QStringLiteral("compare"), true);
    }
    return result;
  };
  // The replaced bend is not on the body after the feature: it is found
  // again on the body as the feature finds it (panelsRolledBack).
  def.rolledBack = panelsRolledBack(def.name);
  def.load = [](const QJsonObject& feature, CommandState& state, const CommandContext& model) {
    state.setChecked(QStringLiteral("editing"), true);
    if (feature.contains(QStringLiteral("bend"))) {
      loadBends(state, QStringLiteral("bend"), str(feature, "body"),
                QJsonArray{feature.value(QStringLiteral("bend"))}, model);
      state.setItems(QStringLiteral("section"), {});
    } else {
      state.setItems(QStringLiteral("bend"), {});
      const QString sketch = str(feature, "sketch");
      Selection section;
      for (const QJsonValue& curve : feature.value(QStringLiteral("curves")).toArray()) {
        section.append(itemOf(QJsonObject{{QStringLiteral("sketch"), sketch}, {QStringLiteral("curve"), curve}}, model));
      }
      state.setItems(QStringLiteral("section"), section);
      state.setChoice(QStringLiteral("rules"), str(feature, "rules"));
      loadValue(state, QStringLiteral("distance"), feature.value(QStringLiteral("width")), feature, model);
      const QString side = str(feature, "side");
      state.setChoice(QStringLiteral("wall"), side == QStringLiteral("left")     ? QStringLiteral("side2")
                                              : side == QStringLiteral("center") ? QStringLiteral("center")
                                                                                 : QStringLiteral("side1"));
      state.setChecked(QStringLiteral("flip"), feature.value(QStringLiteral("reverse")).toBool());
    }
    state.setChecked(QStringLiteral("own_tooling"), feature.contains(QStringLiteral("tooling_radius")));
    if (feature.contains(QStringLiteral("tooling_radius"))) {
      loadValue(state, QStringLiteral("tooling_radius"), feature.value(QStringLiteral("tooling_radius")), feature,
                model);
    }
    state.setChecked(QStringLiteral("tooling_limit"), feature.contains(QStringLiteral("min_radius")));
    if (feature.contains(QStringLiteral("min_radius"))) {
      loadValue(state, QStringLiteral("min_radius"), feature.value(QStringLiteral("min_radius")), feature, model);
    }
    const bool manual = feature.contains(QStringLiteral("count"));
    state.setChoice(QStringLiteral("mode"), manual ? QStringLiteral("manual") : QStringLiteral("automatic"));
    if (manual) {
      loadCount(state, QStringLiteral("count"), feature.value(QStringLiteral("count")), feature, model);
    }
    state.setChecked(QStringLiteral("angle_limit"), feature.contains(QStringLiteral("max_angle")));
    if (feature.contains(QStringLiteral("max_angle"))) {
      loadValue(state, QStringLiteral("max_angle"), feature.value(QStringLiteral("max_angle")), feature, model);
    }
    if (feature.contains(QStringLiteral("deviation"))) {
      loadValue(state, QStringLiteral("deviation"), feature.value(QStringLiteral("deviation")), feature, model);
    }
    state.setChecked(QStringLiteral("compare"), feature.value(QStringLiteral("compare")).toBool());
  };
  def.describe = [](const CommandState& state, const CommandContext&) {
    const QString source = bumpOnBend(state) ? QStringLiteral("a bend")
                                             : QStringLiteral("a section of %1 curve(s), distance %2")
                                                   .arg(state.items(QStringLiteral("section")).size())
                                                   .arg(text(state, "distance"));
    const QString mode = bumpManual(state) ? QStringLiteral("%1 bends").arg(text(state, "count"))
                                           : QStringLiteral("automatic within %1").arg(text(state, "deviation"));
    return QStringLiteral("Added bump bending of %1, %2").arg(source, mode);
  };
  return def;
}

// ---------------------------------------------------------------------------
// Swept Flange (mitcad#6670, GitHub #1785; the model's
// `sheet_swept_flange`): an open profile of sketch lines and arcs carried
// along connected edges of a flat face, joined to its sheet. The bends along
// the flange and the turns across it each have a radius and a K-factor.

namespace {

// A bend radius or K-factor of the flange's own: its tick, its value and
// the field of the model's definition, with the rules' in its place.
struct SweptValue {
  const char* own;
  const char* value;
};
constexpr SweptValue kSweptValues[] = {{"own_radius", "radius"},
                                       {"own_k_factor", "k_factor"},
                                       {"own_transverse_radius", "transverse_radius"},
                                       {"own_transverse_k_factor", "transverse_k_factor"}};

// The values not the flange's own shown as the picked sheet's rules have
// them, so that a value starts from the one it replaces.
void showSweptRules(CommandState& state, const CommandContext& model) {
  const Selection& path = std::as_const(state).items(QStringLiteral("path"));
  if (path.isEmpty()) {
    return;
  }
  try {
    const QString rules = str(model.queryObject({{QStringLiteral("query"), QStringLiteral("sheet_state")},
                                                 {QStringLiteral("body"), path.first().owner}}),
                              "rules");
    const QJsonObject def =
        model.queryObject({{QStringLiteral("query"), QStringLiteral("feature")}, {QStringLiteral("uid"), rules}})
            .value(QStringLiteral("def"))
            .toObject();
    const QJsonValue k = def.value(QStringLiteral("allowance")).toObject().value(QStringLiteral("k"));
    for (const SweptValue& field : kSweptValues) {
      if (state.checked(key(field.own))) {
        continue;
      }
      const bool radius = QLatin1String(field.value).endsWith(QLatin1String("radius"));
      const QJsonValue value = radius ? def.value(QStringLiteral("bend_radius")) : k;
      if (!value.isUndefined() && !value.isNull()) {
        // The value as the rules have it, not the name of their parameter:
        // the flange's own once it is on. Evaluated again (made NaN), so
        // that the preview takes it.
        state.setText(key(field.value), model.valueText(value, rules));
        state.setValue(key(field.value), std::numeric_limits<double>::quiet_NaN());
      }
    }
  } catch (const std::exception&) {
    // Its own values start at the panel's.
  }
}

} // namespace

CommandDef sheetSweptFlangeCommand(const CommandContext& context) {
  CommandDef def;
  def.id = QStringLiteral("sheet.swept_flange");
  def.name = QObject::tr("Swept Flange");
  def.icon = QStringLiteral("sheet-swept-flange");
  def.tooltip = QObject::tr("A flange of a sketched profile along a sheet's curved or stepped edges");
  def.keywords = {QStringLiteral("sheet metal"), QStringLiteral("sweep"), QStringLiteral("flange"),
                  QStringLiteral("curved edge"), QStringLiteral("stretch"), QStringLiteral("shrink")};
  def.featureType = QStringLiteral("sheet_swept_flange");
  const auto own = [](const char* id) {
    return [id](const CommandState& s) { return s.checked(key(id)); };
  };
  def.inputs = {
      selectionInput(QStringLiteral("profile"), QObject::tr("Flange Profile"), SelectKind::SketchCurve, 1, 0)
          .withTooltip(QObject::tr("Lines and arcs of one sketch, square to the path, from the edge at one end of it"))
          .withAccepts(isRollCurve),
      selectionInput(QStringLiteral("path"), QObject::tr("Edge Path"), SelectKind::Edge | SelectKind::Face, 1, 0)
          .withTooltip(QObject::tr("Connected free edges, or their side faces, of one flat face of the sheet"))
          .withAccepts(takesSheetWalls(context))
          .withOnChange(showSweptRules),
      checkInput(QStringLiteral("tangent_chain"), QObject::tr("Tangent Chain"), true)
          .withTooltip(QObject::tr("The path goes on along the edges that run on tangent from those picked")),
      checkInput(QStringLiteral("own_radius"), QObject::tr("Own Longitudinal Radius"), false)
          .withTooltip(QObject::tr("Off: the bends along the flange have the rules' bend radius")),
      valueInput(QStringLiteral("radius"), QObject::tr("Longitudinal Radius"), ValueKind::Length, QStringLiteral("1 mm"))
          .withStepMinimum(0.0, true)
          .withTooltip(QObject::tr("The inside radius of the bends along the flange, at the profile's corners"))
          .withVisible(own("own_radius")),
      checkInput(QStringLiteral("own_k_factor"), QObject::tr("Own Longitudinal K-Factor"), false)
          .withTooltip(QObject::tr("Off: the bends along the flange are laid flat with the rules' K-factor")),
      valueInput(QStringLiteral("k_factor"), QObject::tr("Longitudinal K-Factor"), ValueKind::Unitless,
                 QStringLiteral("0.44"))
          .withTooltip(QObject::tr("Where the neutral line of the bends along the flange lies, from 0 inside to 1 outside"))
          .withVisible(own("own_k_factor")),
      checkInput(QStringLiteral("own_transverse_radius"), QObject::tr("Own Transverse Radius"), false)
          .withTooltip(QObject::tr("Off: sharp corners of the path are rounded to the rules' bend radius")),
      valueInput(QStringLiteral("transverse_radius"), QObject::tr("Transverse Radius"), ValueKind::Length,
                 QStringLiteral("1 mm"))
          .withStepMinimum(0.0, true)
          .withTooltip(QObject::tr("The flange's least radius where a sharp corner of the path is rounded"))
          .withVisible(own("own_transverse_radius")),
      checkInput(QStringLiteral("own_transverse_k_factor"), QObject::tr("Own Transverse K-Factor"), false)
          .withTooltip(QObject::tr("Off: the turns of the path are laid flat with the rules' K-factor")),
      valueInput(QStringLiteral("transverse_k_factor"), QObject::tr("Transverse K-Factor"), ValueKind::Unitless,
                 QStringLiteral("0.44"))
          .withTooltip(QObject::tr("Where the neutral line lies where the path turns, from 0 inside to 1 outside"))
          .withVisible(own("own_transverse_k_factor")),
  };
  def.enabled = [&context] { return hasSheets(context) && hasSketches(context); };
  // Edges selected before the command.
  def.init = showSweptRules;
  def.build = [&context](const CommandState& state, const CommandContext&) {
    Built result;
    QString sketch;
    QJsonArray curves;
    for (const SelectionItem& item : state.items(QStringLiteral("profile"))) {
      if (sketch.isEmpty()) {
        sketch = item.owner;
      } else if (item.owner != sketch) {
        return Built::failure(QObject::tr("Select lines and arcs of one sketch."), QStringLiteral("profile"));
      }
      curves.append(item.name);
    }
    const Selection& edges = state.items(QStringLiteral("path"));
    const QString body = edges.first().owner;
    QJsonArray path;
    for (qsizetype i = 0; i < edges.size(); ++i) {
      if (edges.at(i).owner != body) {
        return Built::failure(QObject::tr("Select edges of one sheet for one swept flange."), QStringLiteral("path"));
      }
      const QJsonObject pick = sheetPick(edges.at(i), context, result, QStringLiteral("path"),
                                         loadedBoundary(state, QStringLiteral("path"), edges.at(i), i));
      if (!result.error.isEmpty()) {
        return result;
      }
      const QJsonValue boundary = pick.value(QStringLiteral("boundary"));
      if (!boundary.isObject()) {
        return Built::failure(flangeEdgeRefusal(pick, i, edges.size()), QStringLiteral("path"));
      }
      // An edge picked on the front and on the back is one edge.
      if (!path.contains(boundary)) {
        path.append(boundary);
      }
    }
    result.def = {{QStringLiteral("type"), QStringLiteral("sheet_swept_flange")},
                  {QStringLiteral("body"), body},
                  {QStringLiteral("sketch"), sketch},
                  {QStringLiteral("curves"), curves},
                  {QStringLiteral("path"), path}};
    if (state.checked(QStringLiteral("tangent_chain"))) {
      result.def.insert(QStringLiteral("tangent_chain"), true);
    }
    for (const SweptValue& field : kSweptValues) {
      if (state.checked(key(field.own))) {
        result.def.insert(key(field.value), state.expression(key(field.value)));
      }
    }
    return result;
  };
  // The walls loaded by the names the body has for them there (mitcad#7820).
  def.rolledBack = wallsRolledBack(def.name, {QStringLiteral("path")});
  def.load = [](const QJsonObject& feature, CommandState& state, const CommandContext& model) {
    const QString sketch = str(feature, "sketch");
    Selection curves;
    for (const QJsonValue curve : feature.value(QStringLiteral("curves")).toArray()) {
      curves.append(itemOf(QJsonObject{{QStringLiteral("sketch"), sketch}, {QStringLiteral("curve"), curve}}, model));
    }
    state.setItems(QStringLiteral("profile"), curves);
    const QJsonArray path = feature.value(QStringLiteral("path")).toArray();
    Selection edges;
    for (const QJsonValue boundary : path) {
      edges.append(wallFace(str(feature, "body"), boundary.toObject()));
    }
    state.setItems(QStringLiteral("path"), edges);
    keepLoadedBoundaries(state, QStringLiteral("path"), path);
    state.setChecked(QStringLiteral("tangent_chain"), feature.value(QStringLiteral("tangent_chain")).toBool());
    for (const SweptValue& field : kSweptValues) {
      const QJsonValue value = feature.value(key(field.value));
      const bool set = !value.isUndefined() && !value.isNull();
      state.setChecked(key(field.own), set);
      if (set) {
        loadValue(state, key(field.value), value, feature, model);
      }
    }
    showSweptRules(state, model);
  };
  def.describe = [](const CommandState& state, const CommandContext&) {
    const auto value = [&state](const SweptValue& field) {
      return state.checked(key(field.own)) ? text(state, field.value) : QStringLiteral("the rules'");
    };
    return QStringLiteral("Added swept flange along %1 edge(s), longitudinal radius %2, K-factor %3, transverse radius "
                          "%4, K-factor %5")
        .arg(state.items(QStringLiteral("path")).size())
        .arg(value(kSweptValues[0]), value(kSweptValues[1]), value(kSweptValues[2]), value(kSweptValues[3]));
  };
  return def;
}

} // namespace mitcad::cmd

namespace mitcad {

void registerSheetMetalCommands(CommandRegistry& registry, const CommandContext& context,
                                const CommandDef& editRules, const CommandDef& showFlat) {
  using namespace cmd;
  // Their places on the toolbar are the layout's (mitcad#1951).
  registry.add(sheetRulesCommand(context));
  registry.add(editRules);
  registry.add(sheetFaceCommand(context));
  // Hem before Flange: a flange with a hem opens in Hem (mitcad#2112), the
  // first command whose canEdit takes it.
  registry.add(sheetHemCommand(context));
  registry.add(sheetFlangeCommand(context));
  registry.add(sheetConvertCommand(context));
  registry.add(sheetBendCommand(context));
  registry.add(sheetFoldCommand(context));
  registry.add(sheetCornerReliefCommand(context));
  registry.add(sheetCornerRoundCommand(context));
  registry.add(sheetCornerChamferCommand(context));
  registry.add(sheetCutCommand(context));
  registry.add(sheetPerforateCommand(context));
  registry.add(sheetUnfoldCommand(context));
  registry.add(sheetRefoldCommand(context));
  registry.add(sheetFlatPatternCommand(context));
  registry.add(showFlat);
  // Bend Order (mitcad#3124).
  registry.add(sheetBendOrderCommand(context));
  // Sheet parts by material and process (mitcad#1939).
  registerSheetProcessCommands(registry, context);
  // Lofted Flange (mitcad#2512).
  registry.add(sheetLoftedFlangeCommand(context));
  // Bead (mitcad#2645).
  registry.add(sheetBeadCommand(context));
  // Contour Roll (mitcad#3126).
  registry.add(sheetContourRollCommand(context));
  // Extend (mitcad#3117).
  registry.add(sheetExtendCommand(context));
  // Punch (mitcad#3121).
  registry.add(sheetPunchCommand(context));
  // Contour Flange (mitcad#3127).
  registry.add(sheetContourFlangeCommand(context));
  // Corner Seam and Rip (mitcad#3123).
  registry.add(sheetCornerSeamCommand(context));
  registry.add(sheetRipCommand(context));
  // Bump Bending (mitcad#5823).
  registry.add(sheetBumpBendCommand(context));
  // Swept Flange (mitcad#6670).
  registry.add(sheetSweptFlangeCommand(context));
  // Jog (mitcad#7240).
  registry.add(sheetJogCommand(context));
}

} // namespace mitcad
