// SPDX-License-Identifier: MIT
// Weld (mitcad#2644; reference/build.md and app/COMMANDS.md, "Weld"): the Build
// tab's weld between two parts in the 3D model, in the Connect group, by
// its Type: a fillet (its two legs and penetration), a groove (its depth,
// two bevel angles and two root gaps), both with a gap that is filled or left
// empty and a contour (mitcad#8210), spots or a stake weld, with a figure of
// the weld's section and what follows from its sizes (WeldFigure.hpp,
// mitcad#6571, mitcad#6702). A groove also welds a seam of one part, picked as
// both parts (mitcad#6562). The first part's joint edges are those picked, or every
// edge of the joint when none are; a part of another component (a frame's
// member) is read where it was picked, through the definition's `links`,
// as Extrude's objects are; of two copies of one component, which are one
// body, the second through `other_link` (mitcad#7511). Values left at 0 are
// left out, so that the model's defaults apply; a bevel height only when empty.
//
// Joints: Whole Frame (mitcad#7286; app/command-notes/weld-whole-frame.md)
// welds every joint of a frame, or of the members picked, in one step
// (`build_weld_frame`), previewed by running it and taking it back.
#include "../build/BuildModel.hpp"
#include "../framework/ModelMessages.hpp"
#include "../framework/ModelShapes.hpp"
#include "CommandFactories.hpp"
#include "CommandSupport.hpp"
#include "WeldFigure.hpp"

#include <cmath>
#include <exception>
#include <memory>
#include <optional>
#include <utility>
#include <vector>

#include <QCoreApplication>
#include <QJsonArray>
#include <QJsonDocument>
#include <QJsonObject>

#include <gp_Pnt.hxx>

namespace mitcad::cmd {
namespace {

const Choices kWeldTypes = {{QStringLiteral("fillet"), QStringLiteral("Fillet")},
                            {QStringLiteral("groove"), QStringLiteral("Groove")},
                            {QStringLiteral("spot"), QStringLiteral("Spot")},
                            {QStringLiteral("stake"), QStringLiteral("Stake")}};

const Choices kWeldSides = {{QStringLiteral("arrow"), QStringLiteral("Arrow Side")},
                            {QStringLiteral("other"), QStringLiteral("Other Side")},
                            {QStringLiteral("both"), QStringLiteral("Both Sides")}};

const Choices kWeldBeads = {{QStringLiteral("solid"), QStringLiteral("Solid")},
                            {QStringLiteral("cosmetic"), QStringLiteral("Cosmetic")}};

// The bead's face (mitcad#8210), a groove's flush or a cap.
const QString kFlush = QStringLiteral("flush");
const QString kFilletContour = QStringLiteral("contour");
const QString kGrooveContour = QStringLiteral("groove_contour");
const Choices kWeldContours = {{kFlush, QStringLiteral("Flush")},
                               {QStringLiteral("convex"), QStringLiteral("Convex")},
                               {QStringLiteral("concave"), QStringLiteral("Concave")}};
const Choices kCapContours = {kWeldContours[0], kWeldContours[1]};
[[maybe_unused]] const char* const kWeldContourNames[] = {
    QT_TRANSLATE_NOOP("Choice", "Flush"),
    QT_TRANSLATE_NOOP("Choice", "Convex"),
    QT_TRANSLATE_NOOP("Choice", "Concave"),
};
// An edited weld whose definition says nothing of its contour: a flat face
// stays unsaid, so that its symbol on a drawing stays as it is.
const QString kContourUnsaid = QStringLiteral("weld_contour_unsaid");

const QString kBevelHeight = QStringLiteral("bevel_height");

// How far up the part a fillet's bevel goes, NaN while the field's text has no
// value; none for an empty field, a bevel as far as Leg z1.
std::optional<double> bevelHeightOf(const CommandState& state) {
  if (state.text(kBevelHeight).trimmed().isEmpty()) {
    return std::nullopt;
  }
  return state.value(kBevelHeight);
}

// Joints (mitcad#7286): one weld between two parts, or a whole frame's.
const QString kJoints = QStringLiteral("joints");
const QString kOneJoint = QStringLiteral("one");
const QString kWholeFrame = QStringLiteral("frame");
const Choices kWeldJoints = {{kOneJoint, QStringLiteral("One Joint")},
                             {kWholeFrame, QStringLiteral("Whole Frame")}};
const QString kMembers = QStringLiteral("members");
const QString kSizeFrom = QStringLiteral("size_from");
const QString kFromWall = QStringLiteral("wall");
const QString kTyped = QStringLiteral("typed");
const Choices kSizesFrom = {{kFromWall, QStringLiteral("From the Wall")}, {kTyped, QStringLiteral("Custom")}};
const QString kFrameSize = QStringLiteral("frame_size");
[[maybe_unused]] const char* const kWeldFrameChoiceNames[] = {
    QT_TRANSLATE_NOOP("Choice", "One Joint"),
    QT_TRANSLATE_NOOP("Choice", "Whole Frame"),
    QT_TRANSLATE_NOOP("Choice", "From the Wall"),
};

bool wholeFrame(const CommandState& state) { return state.choice(kJoints) == kWholeFrame; }

QString weldType(const CommandState& state) { return state.choice(QStringLiteral("type")); }

std::function<bool(const CommandState&)> typeIn(const QStringList& types) {
  return [types](const CommandState& state) { return types.contains(weldType(state)); };
}

// The contour of the weld's type; empty for one without.
QString contourOf(const CommandState& state) {
  if (weldType(state) == QStringLiteral("fillet")) {
    return state.choice(kFilletContour);
  }
  return weldType(state) == QStringLiteral("groove") ? state.choice(kGrooveContour) : QString();
}

bool bulges(const CommandState& state) {
  const QString contour = contourOf(state);
  return !contour.isEmpty() && contour != kFlush;
}

// Intermittent welds: a fillet, groove or stake weld whose check is on.
bool intermittent(const CommandState& state) {
  return (wholeFrame(state) || weldType(state) != QStringLiteral("spot")) &&
         state.checked(QStringLiteral("intermittent"));
}

// The corner a fillet lies in, degrees, as the last preview that was built
// told it (`weld_corner`); a right angle before the first.
const QString kCorner = QStringLiteral("corner");

double cornerOf(const CommandState& state) { return state.object(kCorner).value(kCorner).toDouble(90.0); }

// What follows from the sizes (mitcad#6571): a fillet's angles and throat,
// a groove's angle and openings; nothing for the other types.
InputNote referenceNote(const CommandState& state, const LengthFormat& units) {
  constexpr double kDegrees = 180.0 / 3.14159265358979323846;
  const auto value = [&state](const char* id) { return state.value(QString::fromLatin1(id)); };
  InputNote note;
  // How far the face bulges, into the bead less than 0.
  const double height = bulges(state) ? value("contour_height") : 0.0;
  if (weldType(state) == QStringLiteral("fillet")) {
    const double rise = contourOf(state) == QStringLiteral("concave") ? -height : height;
    note.table = filletReferenceTable(filletReference(value("size"), value("leg2"), value("penetration"),
                                                      cornerOf(state), bevelHeightOf(state), rise),
                                      units);
  } else if (weldType(state) == QStringLiteral("groove")) {
    note.table = grooveReferenceTable(
        grooveReference(value("size"), value("bevel1") * kDegrees, value("bevel2") * kDegrees, value("root_gap1"),
                        value("root_gap2"), bulges(state) ? value("cap_overlap") : 0.0, height),
        units);
  }
  return note;
}

// An edited weld's links' target ({"target": <path>}), for weldPath().
const QString kLinksTarget = QStringLiteral("weld_links_target");

// Where the weld's component is seen (empty for the root): parts picked in
// another occurrence are linked to there. An edited weld keeps the target
// its links had while that occurrence is in the design; else the active
// component where the view shows it (mitcad#6471).
QString weldPath(const CommandState& state, const CommandContext& context) {
  const QString kept = str(state.object(kLinksTarget), "target");
  if (!kept.isEmpty() && !occurrenceComponent(kept, context).isEmpty()) {
    return kept;
  }
  return seenOccurrence(activeComponentUid(context), context);
}

// What the last preview of Whole Frame answered, for the note under its
// members, the warnings and the lines of cosmetic welds.
struct FrameWelds {
  QByteArray asked;    // the command the panel makes now
  QByteArray answered; // the one `answer` is of
  QJsonObject answer;
  QByteArray drawn; // the one `lines` are of
  std::vector<std::vector<gp_Pnt>> lines;
};

// build_weld_frame with the panel's values: the members picked, or with one
// pick the whole frame it is in. Empty when nothing of a frame is picked.
QJsonObject frameWeldCommand(const CommandState& state, const CommandContext& context) {
  QJsonArray members;
  for (const SelectionItem& item : state.items(kMembers)) {
    const std::optional<build::BuildPart> part = build::partOf(item, context);
    const QString component = part ? part->component : item.kind == SelectKind::Component ? item.owner : QString();
    if (!component.isEmpty() && !members.contains(component)) {
      members.append(component);
    }
  }
  if (members.isEmpty()) {
    return {};
  }
  QJsonObject command{{QStringLiteral("cmd"), QStringLiteral("build_weld_frame")},
                      {kMembers, members},
                      {QStringLiteral("frame"), members.size() == 1}};
  if (state.choice(kSizeFrom) == kTyped) {
    command.insert(QStringLiteral("size"), state.expression(kFrameSize));
  }
  command.insert(QStringLiteral("bead"), state.choice(QStringLiteral("bead")));
  if (const QString process = state.text(QStringLiteral("process")).trimmed(); !process.isEmpty()) {
    command.insert(QStringLiteral("process"), process);
  }
  if (intermittent(state)) {
    for (const QString& key : {QStringLiteral("length"), QStringLiteral("pitch")}) {
      command.insert(key, state.expression(key));
    }
  }
  return command;
}

// Whole Frame: how many welds it makes and what it leaves alone.
QString frameWeldsNote(const FrameWelds& told) {
  if (told.answered.isEmpty() || told.answered != told.asked) {
    return QString();
  }
  const auto count = [&told](const char* key) { return told.answer.value(QLatin1String(key)).toInt(); };
  QStringList parts{QObject::tr("Welds: %1").arg(count("count"))};
  if (count("welded") > 0) {
    parts << QObject::tr("welded already: %1").arg(count("welded"));
  }
  if (count("bolted") > 0) {
    parts << QObject::tr("bolted: %1").arg(count("bolted"));
  }
  if (const qsizetype out = told.answer.value(QStringLiteral("left_out")).toArray().size(); out > 0) {
    parts << QObject::tr("left out: %1").arg(out);
  }
  return parts.join(QStringLiteral(", "));
}

// The model's warnings and the joints left out, each with its reason.
QStringList frameWeldsWarnings(const QJsonObject& answer) {
  QStringList said;
  for (const QJsonValue& value : answer.value(QStringLiteral("left_out")).toArray()) {
    const QJsonObject joint = value.toObject();
    const QJsonArray names = joint.value(QStringLiteral("names")).toArray();
    said << QObject::tr("%1 and %2 are left out: %3")
                .arg(names.at(0).toString(), names.at(1).toString(), mitcad::modelMessage(str(joint, "reason")));
  }
  for (const QJsonValue& warning : answer.value(QStringLiteral("warnings")).toArray()) {
    said << mitcad::modelMessage(warning.toString());
  }
  return said;
}

// The runs of cosmetic welds, which make no body the preview could draw.
void readFrameLines(FrameWelds& told, const CommandContext& context) {
  if (told.drawn == told.asked) {
    return;
  }
  told.drawn = told.asked;
  told.lines.clear();
  QJsonObject input = QJsonDocument::fromJson(told.asked).object();
  input.remove(QStringLiteral("cmd"));
  try {
    const QJsonObject answer = context.queryObject(
        {{QStringLiteral("query"), QStringLiteral("build_frame_welds")}, {QStringLiteral("input"), input}});
    for (const QJsonValue& weld : answer.value(QStringLiteral("welds")).toArray()) {
      for (const QJsonValue& line : weld.toObject().value(QStringLiteral("lines")).toArray()) {
        std::vector<gp_Pnt> points;
        for (const QJsonValue& value : line.toArray()) {
          if (const std::optional<gp_Pnt> point = pointFrom(value)) {
            points.push_back(*point);
          }
        }
        if (points.size() > 1) {
          told.lines.push_back(std::move(points));
        }
      }
    }
  } catch (const std::exception&) {
    told.lines.clear(); // no lines, the preview says why
  }
}

} // namespace

CommandDef weldCommand(const CommandContext& context) {
  CommandDef def;
  def.id = QStringLiteral("build.weld");
  def.name = QObject::tr("Weld");
  def.icon = QStringLiteral("weld");
  def.tooltip = QObject::tr("A fillet, groove, spot or stake weld between two parts or along one's own seam");
  def.keywords = {QStringLiteral("weld"),  QStringLiteral("weldment"), QStringLiteral("fillet weld"),
                  QStringLiteral("butt"),  QStringLiteral("groove"),   QStringLiteral("spot weld"),
                  QStringLiteral("stake"), QStringLiteral("bead"),     QStringLiteral("frame"),
                  QStringLiteral("seam"),  QStringLiteral("whole frame")};
  def.featureType = QStringLiteral("weld");
  const auto fillet = typeIn({QStringLiteral("fillet")});
  const auto groove = typeIn({QStringLiteral("groove")});
  const auto spot = typeIn({QStringLiteral("spot")});
  const auto notSpot = [](const CommandState& s) { return weldType(s) != QStringLiteral("spot"); };
  const auto sided = typeIn({QStringLiteral("fillet"), QStringLiteral("groove")});
  const auto told = std::make_shared<FrameWelds>();
  def.inputs = {
      choiceInput(kJoints, QObject::tr("Joints"), kWeldJoints, kOneJoint)
          .withTooltip(QObject::tr("One Joint: two parts. Whole Frame: every place the members and their plates meet")),
      choiceInput(QStringLiteral("type"), QObject::tr("Type"), kWeldTypes, QStringLiteral("fillet"))
          .withTooltip(QObject::tr("Fillet: in the corner. Groove: a butt joint's V. Spot: nuggets on a lap. "
                                   "Stake: through the other")),
      // Which size each field sets (mitcad#6571), as the Type's section.
      noteInput(
          QStringLiteral("figure"),
          [](const CommandState& state) {
            InputNote note;
            note.figure = weldFigure(weldType(state), contourOf(state), state.checked(QStringLiteral("fill_gap")));
            return note;
          },
          nullptr),
      selectionInput(QStringLiteral("body"), QObject::tr("Part"), SelectKind::Body, 1, 1)
          .withTooltip(QObject::tr("The part whose edges are welded: a member's end, a plate's edge"))
          .withoutMeshes(),
      selectionInput(QStringLiteral("other"), QObject::tr("Other Part"), SelectKind::Body, 1, 1)
          .withTooltip(QObject::tr("The part it is welded to. Groove: pick the same part to weld its own seam"))
          .withoutMeshes(),
      selectionInput(QStringLiteral("edges"), QObject::tr("Joint Edges"), SelectKind::Edge, 0, 0)
          .withTooltip(QObject::tr("The part's edges on the other part or along the seam; none: the joint's own"))
          .withActiveAfterPreselection(), // after both parts selected before (mitcad#3168)
      // Whole Frame's (mitcad#7286), after Part and Other Part: those take the
      // bodies selected before the command.
      selectionInput(kMembers, QObject::tr("Members"), SelectKind::Body | SelectKind::Component, 1, 0)
          .withTooltip(QObject::tr("One member, or the frame: all of the frame. Several members: the places they "
                                   "meet"))
          .withoutMeshes(),
      choiceInput(kSizeFrom, QObject::tr("Size"), kSizesFrom, kFromWall)
          .withTooltip(QObject::tr("From the Wall: 0.7 times the thinner wall of each joint, 2 mm at least")),
      valueInput(kFrameSize, QObject::tr("Weld Size"), ValueKind::Length, QStringLiteral("3 mm"))
          .withStepMinimum(0.0, true)
          .withTooltip(QObject::tr("A fillet's legs, a groove's depth")),
      valueInput(QStringLiteral("size"), QObject::tr("Size"), ValueKind::Length, QStringLiteral("5 mm"))
          .withStepMinimum(0.0, true)
          .withLabel([](const CommandState& s) {
            const QString type = weldType(s);
            if (type == QStringLiteral("groove")) {
              return QObject::tr("Depth s");
            }
            if (type == QStringLiteral("spot")) {
              return QObject::tr("Diameter");
            }
            if (type == QStringLiteral("stake")) {
              return QObject::tr("Width");
            }
            return QObject::tr("Leg z1");
          })
          .withTooltip(QObject::tr(
              "A fillet's leg up the part, a groove's depth, a spot's diameter or a stake weld's width")),
      valueInput(QStringLiteral("leg2"), QObject::tr("Leg z2"), ValueKind::Length, QStringLiteral("5 mm"))
          .withStepMinimum(0.0, true)
          .withTooltip(QObject::tr("The fillet's leg along the other part"))
          .withVisible(fillet),
      // The play of a part slipped on another (mitcad#7429).
      valueInput(QStringLiteral("root_gap"), QObject::tr("Root Gap"), ValueKind::Length, QStringLiteral("0 mm"))
          .withStepMinimum(0.0)
          .withTooltip(QObject::tr("The widest even gap between the parts that the bead is laid across; 0: only where "
                                   "they touch"))
          .withVisible(fillet),
      valueInput(QStringLiteral("penetration"), QObject::tr("Penetration s"), ValueKind::Length,
                 QStringLiteral("0 mm"))
          .withStepMinimum(0.0)
          .withTooltip(QObject::tr("How far the bead reaches under the part from the joint edge; a solid bead takes "
                                   "that out of the part"))
          .withVisible(fillet),
      // The bevel's own height and the gap under the part (mitcad#8210).
      valueInput(kBevelHeight, QObject::tr("Bevel Height c"), ValueKind::Length, QString())
          .withStepMinimum(0.0)
          .withTooltip(QObject::tr("How far up the part its bevel goes, with a penetration; 0: no bevel; empty: as "
                                   "far as Leg z1"))
          .withAuto([](const CommandState&, const CommandContext&) { return QObject::tr("Same as Leg z1"); })
          .withVisible(fillet),
      valueInput(QStringLiteral("gap_height"), QObject::tr("Gap g"), ValueKind::Length, QStringLiteral("0 mm"))
          .withStepMinimum(0.0)
          .withTooltip(QObject::tr("The height of a slot cut under the part from the penetration to Gap Depth t; "
                                   "0: no slot"))
          .withVisible(fillet),
      valueInput(QStringLiteral("bevel1"), QObject::tr("Bevel Angle Beta1"), ValueKind::Angle,
                 QStringLiteral("30 deg"))
          .withStepMinimum(0.0)
          .withTooltip(QObject::tr("The part's side of the groove, from square to its surface; 0 for no bevel"))
          .withVisible(groove),
      valueInput(QStringLiteral("bevel2"), QObject::tr("Bevel Angle Beta2"), ValueKind::Angle,
                 QStringLiteral("30 deg"))
          .withStepMinimum(0.0)
          .withTooltip(QObject::tr("The other part's side of the groove, from square to its surface; 0 for no bevel"))
          .withVisible(groove),
      // The root's gap on each side of the joint (mitcad#6702).
      valueInput(QStringLiteral("root_gap1"), QObject::tr("Root Gap g1"), ValueKind::Length, QStringLiteral("0 mm"))
          .withStepMinimum(0.0)
          .withTooltip(QObject::tr("From the joint to the groove's root in the part; a wider gap is filled too"))
          .withVisible(groove),
      valueInput(QStringLiteral("root_gap2"), QObject::tr("Root Gap g2"), ValueKind::Length, QStringLiteral("0 mm"))
          .withStepMinimum(0.0)
          .withTooltip(
              QObject::tr("From the joint to the groove's root in the other part; a wider gap is filled too"))
          .withVisible(groove),
      // The gap's depth and the bead's face (mitcad#8210).
      valueInput(QStringLiteral("gap_depth"), QObject::tr("Gap Depth t"), ValueKind::Length, QStringLiteral("0 mm"))
          .withStepMinimum(0.0)
          .withTooltip(QObject::tr("How deep the gap goes, under the part or from the groove's surface; 0: no gap"))
          .withVisible(sided),
      checkInput(QStringLiteral("fill_gap"), QObject::tr("Fill Gap"), true)
          .withTooltip(QObject::tr("On: the bead fills the gap down to Gap Depth t. Off: the gap stays empty"))
          .withVisible(sided),
      choiceInput(kFilletContour, QObject::tr("Contour"), kWeldContours, kFlush)
          .withTooltip(QObject::tr("The bead's face: straight, or an arc out of the bead or into it"))
          .withVisible(fillet),
      choiceInput(kGrooveContour, QObject::tr("Contour"), kCapContours, kFlush)
          .withTooltip(QObject::tr("The bead's face: level with the surface, or a cap over it"))
          .withVisible(groove),
      valueInput(QStringLiteral("contour_height"), QObject::tr("Contour Height h"), ValueKind::Length,
                 QStringLiteral("1 mm"))
          .withStepMinimum(0.0)
          .withTooltip(QObject::tr("How far the face bulges at its middle, from a straight face or over the surface"))
          .withVisible(bulges),
      valueInput(QStringLiteral("cap_overlap"), QObject::tr("Cap Overlap c"), ValueKind::Length,
                 QStringLiteral("0 mm"))
          .withStepMinimum(0.0)
          .withTooltip(QObject::tr("How far the cap lies on the surface beyond each edge of the groove"))
          .withVisible([groove](const CommandState& s) { return groove(s) && bulges(s); }),
      // What follows from the sizes, read only (mitcad#6571).
      noteInput(
          QStringLiteral("reference"),
          [&context](const CommandState& state) { return referenceNote(state, context.lengthFormat()); }, nullptr),
      checkInput(QStringLiteral("intermittent"), QObject::tr("Intermittent"), false)
          .withTooltip(QObject::tr("Welds of one length at a pitch along each joint edge"))
          .withVisible(notSpot),
      valueInput(QStringLiteral("length"), QObject::tr("Weld Length"), ValueKind::Length, QStringLiteral("50 mm"))
          .withStepMinimum(0.0, true)
          .withTooltip(QObject::tr("Each weld's length"))
          .withVisible(intermittent),
      valueInput(QStringLiteral("pitch"), QObject::tr("Pitch", "the spacing of a row"), ValueKind::Length, QStringLiteral("100 mm"))
          .withStepMinimum(0.0, true)
          .withTooltip(QObject::tr("From one weld's middle to the next"))
          .withVisible(intermittent),
      valueInput(QStringLiteral("spot_pitch"), QObject::tr("Spot Pitch"), ValueKind::Length, QStringLiteral("0 mm"))
          .withStepMinimum(0.0)
          .withTooltip(QObject::tr("From one spot to the next; 0: four diameters"))
          .withVisible(spot),
      choiceInput(QStringLiteral("side"), QObject::tr("Side"), kWeldSides, QStringLiteral("arrow"))
          .withTooltip(QObject::tr("The picked edges, the edges across the part from them, or both"))
          .withVisible(sided),
      textInput(QStringLiteral("process"), QObject::tr("Process"))
          .withTooltip(QObject::tr("The welding process, such as 135 or 141, for the weld symbol's tail")),
      // A weld's bead, apart from the sheet-metal Bead (QObject) in the
      // catalogues (mitcad#4598).
      choiceInput(QStringLiteral("bead"), QCoreApplication::translate("WeldLabel", "Bead"), kWeldBeads,
                  QStringLiteral("solid"))
          .withTooltip(QObject::tr("A solid body, or the weld's runs drawn as curves")),
  };
  // Whole Frame has its own rows and shares the bead, the process and the
  // intermittent welds.
  const QStringList frameOnly{kMembers, kSizeFrom, kFrameSize};
  const QStringList shared{QStringLiteral("intermittent"), QStringLiteral("length"), QStringLiteral("pitch"),
                           QStringLiteral("process"), QStringLiteral("bead")};
  for (InputDef& input : def.inputs) {
    const auto own = input.visible;
    if (input.id == kJoints) {
      // A weld edited is one joint's.
      input.visible = [](const CommandState& state) { return state.object(kLinksTarget).isEmpty(); };
    } else if (input.id == kFrameSize) {
      input.visible = [](const CommandState& state) { return wholeFrame(state) && state.choice(kSizeFrom) == kTyped; };
    } else if (frameOnly.contains(input.id)) {
      input.visible = wholeFrame;
    } else if (input.id == QStringLiteral("intermittent")) {
      input.visible = [own](const CommandState& state) { return wholeFrame(state) || own(state); };
    } else if (!shared.contains(input.id)) {
      input.visible = [own](const CommandState& state) { return !wholeFrame(state) && (!own || own(state)); };
    }
    if (input.id == kMembers) {
      input.rowNote = [told](const CommandState&, const CommandContext&) { return frameWeldsNote(*told); };
    }
  }
  def.enabled = [&context] { return hasBodies(context); };

  def.modelCommandWhen = wholeFrame;
  def.previewModelCommands = true;
  def.previewModelWarnings = true;
  def.modelAnswerWarnings = [told](const QJsonObject& answer) {
    told->answered = told->asked;
    told->answer = answer;
    return frameWeldsWarnings(answer);
  };
  def.viewLines = [told](const CommandState& state, const CommandContext& model) {
    if (!wholeFrame(state) || state.choice(QStringLiteral("bead")) != QStringLiteral("cosmetic") ||
        told->asked.isEmpty()) {
      return std::vector<std::vector<gp_Pnt>>();
    }
    readFrameLines(*told, model);
    return told->lines;
  };

  def.build = [told](const CommandState& state, const CommandContext& model) {
    Built result;
    if (wholeFrame(state)) {
      const QJsonObject command = frameWeldCommand(state, model);
      told->asked = command.isEmpty() ? QByteArray() : QJsonDocument(command).toJson(QJsonDocument::Compact);
      if (command.isEmpty()) {
        return Built::failure(QObject::tr("Pick a frame, or members of one placed by the Build tab."), kMembers);
      }
      return Built::of({{QStringLiteral("commands"), QJsonArray{command}},
                        {QStringLiteral("label"), QStringLiteral("Weld Frame")}});
    }
    const SelectionItem& body = state.items(QStringLiteral("body")).first();
    const SelectionItem& other = state.items(QStringLiteral("other")).first();
    const QString type = weldType(state);
    // A groove welds one part's own seam (mitcad#6562); two copies of a
    // component are two parts (mitcad#7511).
    const bool copies = other.owner == body.owner && other.occurrence != body.occurrence;
    if (other.owner == body.owner && !copies && type != QStringLiteral("groove")) {
      return Built::failure(QObject::tr("Weld the part to another part."), QStringLiteral("other"));
    }
    QJsonObject d{{QStringLiteral("type"), QStringLiteral("weld")},
                  {QStringLiteral("kind"), type},
                  {QStringLiteral("body"), body.owner},
                  {QStringLiteral("other"), other.owner},
                  {QStringLiteral("size"), state.expression(QStringLiteral("size"))}};
    QJsonArray edges;
    for (const SelectionItem& edge : state.items(QStringLiteral("edges"))) {
      if (edge.owner != body.owner || edge.occurrence != body.occurrence) {
        return Built::failure(QObject::tr("Pick the joint edges on the first part."), QStringLiteral("edges"));
      }
      edges.append(edge.name);
    }
    if (!edges.isEmpty()) {
      d.insert(QStringLiteral("edges"), edges);
    }
    const auto value = [&](const char* key, const char* input) {
      d.insert(QString::fromLatin1(key), state.expression(QString::fromLatin1(input)));
    };
    if (type == QStringLiteral("fillet")) {
      value("leg2", "leg2");
      if (nonZero(state, QStringLiteral("penetration"))) {
        value("penetration", "penetration");
      }
      // (0 is a bevel height of its own, not the model's default.)
      if (bevelHeightOf(state)) {
        d.insert(kBevelHeight, state.expression(kBevelHeight));
      }
      for (const char* key : {"root_gap", "gap_height"}) {
        if (nonZero(state, QString::fromLatin1(key))) {
          value(key, key);
        }
      }
    }
    if (type == QStringLiteral("groove")) {
      value("bevel1", "bevel1");
      value("bevel2", "bevel2");
      for (const char* gap : {"root_gap1", "root_gap2"}) {
        if (nonZero(state, QString::fromLatin1(gap))) {
          value(gap, gap);
        }
      }
    }
    if (const QString contour = contourOf(state); !contour.isEmpty()) {
      if (nonZero(state, QStringLiteral("gap_depth"))) {
        value("gap_depth", "gap_depth");
      }
      if (!state.checked(QStringLiteral("fill_gap"))) {
        d.insert(QStringLiteral("fill_gap"), false);
      }
      if (contour != kFlush || state.object(kContourUnsaid).isEmpty()) {
        d.insert(QStringLiteral("contour"), contour);
      }
      if (contour != kFlush) {
        value("contour_height", "contour_height");
        if (type == QStringLiteral("groove") && nonZero(state, QStringLiteral("cap_overlap"))) {
          value("cap_overlap", "cap_overlap");
        }
      }
    }
    if (intermittent(state)) {
      value("length", "length");
      value("pitch", "pitch");
    }
    if (type == QStringLiteral("spot") && nonZero(state, QStringLiteral("spot_pitch"))) {
      value("pitch", "spot_pitch");
    }
    const QString side = state.choice(QStringLiteral("side"));
    if ((type == QStringLiteral("fillet") || type == QStringLiteral("groove")) && !side.isEmpty() &&
        side != QStringLiteral("arrow")) {
      d.insert(QStringLiteral("side"), side);
    }
    const QString process = state.text(QStringLiteral("process")).trimmed();
    if (!process.isEmpty()) {
      d.insert(QStringLiteral("process"), process);
    }
    if (state.choice(QStringLiteral("bead")) == QStringLiteral("cosmetic")) {
      d.insert(QStringLiteral("bead"), QStringLiteral("cosmetic"));
    }
    // A part of another component (a frame's member) is read where it
    // was picked.
    QJsonObject links;
    const QString here = weldPath(state, model);
    addObjectLink(links, body, here);
    if (copies) {
      QJsonObject seen;
      if (!other.occurrence.isEmpty()) {
        seen.insert(QStringLiteral("source"), other.occurrence);
      }
      if (!here.isEmpty()) {
        seen.insert(QStringLiteral("target"), here);
      }
      d.insert(QStringLiteral("other_link"), seen);
    } else {
      addObjectLink(links, other, here);
    }
    if (!links.isEmpty()) {
      d.insert(QStringLiteral("links"), links);
    }
    result.def = d;
    return result;
  };

  def.load = [](const QJsonObject& feature, CommandState& state, const CommandContext& context) {
    const QString kind = feature.value(QStringLiteral("kind")).toString();
    state.setChoice(QStringLiteral("type"), kind);
    state.setChoice(QStringLiteral("side"), feature.value(QStringLiteral("side")).toString(QStringLiteral("arrow")));
    state.setChoice(QStringLiteral("bead"), feature.value(QStringLiteral("bead")).toString(QStringLiteral("solid")));
    const QJsonObject links = feature.value(QStringLiteral("links")).toObject();
    Selection body = bodiesOf({feature.value(QStringLiteral("body"))});
    Selection other = bodiesOf({feature.value(QStringLiteral("other"))});
    // Its own component's part where the links lead, so that it is written
    // without a link again whichever occurrence is shown now.
    const QJsonObject otherLink = feature.value(QStringLiteral("other_link")).toObject();
    const QString target = str(links.isEmpty() ? otherLink : links.constBegin().value().toObject(), "target");
    state.setObject(kLinksTarget, QJsonObject{{QStringLiteral("target"), target}});
    for (Selection* part : {&body, &other}) {
      for (SelectionItem& item : *part) {
        item.occurrence = target;
        linkObject(item, links);
      }
    }
    // The second part by a link of its own (mitcad#7511).
    if (feature.contains(QStringLiteral("other_link"))) {
      for (SelectionItem& item : other) {
        item.occurrence = str(otherLink, "source");
      }
    }
    Selection edges;
    for (const QJsonValue& name : feature.value(QStringLiteral("edges")).toArray()) {
      SelectionItem edge = itemOf(QJsonObject{{QStringLiteral("body"), feature.value(QStringLiteral("body"))},
                                              {QStringLiteral("edge"), name}},
                                  context);
      if (!body.isEmpty()) {
        edge.occurrence = body.first().occurrence;
      }
      edges.append(edge);
    }
    state.setItems(QStringLiteral("body"), body);
    state.setItems(QStringLiteral("other"), other);
    state.setItems(QStringLiteral("edges"), edges);
    for (const char* key :
         {"size", "leg2", "penetration", "root_gap", "bevel1", "bevel2", "root_gap1", "root_gap2", "bevel_height",
          "gap_height", "gap_depth", "contour_height", "cap_overlap", "length"}) {
      loadValue(state, QString::fromLatin1(key), feature.value(QLatin1String(key)), feature, context);
    }
    state.setChecked(QStringLiteral("fill_gap"), feature.value(QStringLiteral("fill_gap")).toBool(true));
    const QString contour = feature.value(QStringLiteral("contour")).toString();
    if (contour.isEmpty()) {
      state.setObject(kContourUnsaid, QJsonObject{{kContourUnsaid, true}});
    }
    state.setChoice(kind == QStringLiteral("groove") ? kGrooveContour : kFilletContour,
                    contour.isEmpty() ? kFlush : contour);
    // A weld saved with one leg or with the groove's included angle
    // (before mitcad#6571): both legs as long, half the angle each side.
    if (!feature.contains(QStringLiteral("leg2"))) {
      state.setText(QStringLiteral("leg2"), state.text(QStringLiteral("size")));
    }
    const auto halves = [&](const char* key, const char* first, const char* second) {
      const QJsonValue whole = feature.value(QLatin1String(key));
      if (!whole.isNull() && !whole.isUndefined()) {
        const QString half = halfOf(context.valueText(whole, feature.value(QStringLiteral("uid")).toString()));
        state.setText(QString::fromLatin1(first), half);
        state.setText(QString::fromLatin1(second), half);
      }
    };
    halves("angle", "bevel1", "bevel2");
    // One root gap (before mitcad#6702): half of it on each side.
    if (kind == QStringLiteral("groove")) {
      halves("root_gap", "root_gap1", "root_gap2");
    }
    loadValue(state, kind == QStringLiteral("spot") ? QStringLiteral("spot_pitch") : QStringLiteral("pitch"),
              feature.value(QStringLiteral("pitch")), feature, context);
    state.setChecked(QStringLiteral("intermittent"), feature.contains(QStringLiteral("length")));
    state.setText(QStringLiteral("process"), feature.value(QStringLiteral("process")).toString());
  };

  // The corner the previewed fillet lies in, for its reference values
  // (mitcad#6571): a changed one shows the rows again (the preview,
  // computed already, comes from the cache).
  def.previewReported = [](QJsonObject& report, CommandState& state) {
    const QJsonValue corner = report.value(QStringLiteral("weld_corner"));
    if (!corner.isDouble() || std::abs(corner.toDouble() - cornerOf(state)) < 0.01) {
      return false;
    }
    state.setObject(kCorner, QJsonObject{{kCorner, corner}});
    return true;
  };

  def.describe = [told](const CommandState& state, const CommandContext&) {
    if (wholeFrame(state)) {
      const auto count = [&told](const char* key) { return told->answer.value(QLatin1String(key)).toInt(); };
      return QStringLiteral("Welded the frame: %1 weld(s), %2 welded already, %3 bolted, %4 left out")
          .arg(count("count"))
          .arg(count("welded"))
          .arg(count("bolted"))
          .arg(told->answer.value(QStringLiteral("left_out")).toArray().size());
    }
    return QStringLiteral("Added weld (%1)").arg(label(kWeldTypes, weldType(state)));
  };
  return def;
}

} // namespace mitcad::cmd
