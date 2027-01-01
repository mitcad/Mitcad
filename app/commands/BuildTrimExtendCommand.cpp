// SPDX-License-Identifier: MIT
// Trim/Extend (mitcad#8196; app/command-notes/trim-extend.md; reference/build.md,
// "BUILD: profile assemblies", *Ends trimmed to a face*): the flat face
// first (Tool), then any number of profiles (Frame Member); the model cuts
// each at the end nearer to the face, shorter or longer, parallel to the
// face and the gap off it (`build_trim`). Nothing changes before OK: the
// `build_trims` query says what would, drawn as the new ends with how much
// each profile grows or shrinks, and a refusal is said in words with the
// profile it is about painted.
#include "BuildTrimExtendCommand.hpp"

#include <cmath>
#include <exception>
#include <optional>
#include <vector>

#include <QJsonArray>
#include <QJsonObject>
#include <QJsonValue>
#include <QObject>
#include <QSet>
#include <QString>
#include <QStringList>
#include <QtLogging>

#include <BRepBuilderAPI_MakeEdge.hxx>
#include <BRepBuilderAPI_MakeFace.hxx>
#include <BRepBuilderAPI_MakePolygon.hxx>
#include <BRep_Builder.hxx>
#include <TopoDS_Compound.hxx>
#include <TopoDS_Shape.hxx>
#include <gp_Pnt.hxx>

#include "../browser/DocumentHost.hpp"
#include "../build/BuildModel.hpp"
#include "../framework/Json.hpp"
#include "../framework/ModelMessages.hpp"
#include "../framework/ModelShapes.hpp"
#include "CommandSupport.hpp"
#include "mcp/LogNames.hpp"

namespace mitcad {
namespace {

using build::BuildPart;

constexpr double kPi = 3.14159265358979323846;
// A length that changes by less is said to stay, mm.
constexpr double kSame = 1e-4;

const QString kTool = QStringLiteral("tool");
const QString kMembers = QStringLiteral("members");
const QString kEnd = QStringLiteral("end");
const QString kGap = QStringLiteral("gap");
const QString kNearFace = QStringLiteral("near_face");
const QString kNearClick = QStringLiteral("near_click");
const cmd::Choices kEndChoices = {{kNearFace, QStringLiteral("Nearer to the Face")},
                                  {kNearClick, QStringLiteral("Nearer to the Click")}};

// A pick on a profile kept as its body, with where it was clicked: a click
// anywhere on a profile chosen already leaves it out again.
SelectionItem memberItem(const SelectionItem& item) {
  if (item.kind != SelectKind::Face && item.kind != SelectKind::Edge) {
    return item;
  }
  SelectionItem body{SelectKind::Body, item.owner, QString(), QString(), item.occurrence};
  body.at = item.at;
  return body;
}

// A picked profile and the item that chose it.
struct Member {
  BuildPart part;
  SelectionItem item;
};

// The picked profiles, each once; the picks that are no Build component go
// to `others`.
std::vector<Member> pickedMembers(const CommandState& state, const CommandContext& model, Selection& others) {
  std::vector<Member> members;
  QSet<QString> seen;
  build::PartFinder finder(model);
  for (const SelectionItem& item : state.items(kMembers)) {
    const std::optional<BuildPart> part = finder.partOf(item);
    if (!part) {
      others.append(item);
      continue;
    }
    if (!seen.contains(part->component)) {
      seen.insert(part->component);
      members.push_back({*part, item});
    }
  }
  return members;
}

// The members as build_trim takes them: with End at the click the end it
// was nearer to (end A is at z = 0 of the component), else none, which is
// the model's nearer end.
QJsonArray membersJson(const std::vector<Member>& members, const CommandState& state) {
  QJsonArray out;
  for (const Member& member : members) {
    QJsonObject entry{{QStringLiteral("component"), member.part.component}};
    if (state.choice(kEnd) == kNearClick && member.item.at && std::isfinite(member.part.length)) {
      entry.insert(kEnd, (*member.item.at)[2] > member.part.length / 2.0 ? QStringLiteral("b") : QStringLiteral("a"));
    }
    out.append(entry);
  }
  return out;
}

// The command's fields, of build_trim and of the build_trims query; none,
// with the reason, for a face that cannot be given.
std::optional<QJsonObject> trimFields(const std::vector<Member>& members, const CommandState& state,
                                      const CommandContext& model, QString& problem) {
  const std::optional<QJsonObject> face = build::faceTargetOf(state.items(kTool).first(), model, problem);
  if (!face) {
    return std::nullopt;
  }
  QJsonObject fields{{QStringLiteral("to"), *face}, {kMembers, membersJson(members, state)}};
  if (cmd::nonZero(state, kGap)) {
    fields.insert(kGap, state.expression(kGap));
  }
  return fields;
}

// The new end's face, of its corners; empty when OCCT cannot make it.
TopoDS_Shape endFace(const QJsonArray& outline) {
  try {
    BRepBuilderAPI_MakePolygon polygon;
    for (const QJsonValue& value : outline) {
      if (const std::optional<gp_Pnt> point = pointFrom(value)) {
        polygon.Add(*point);
      }
    }
    polygon.Close();
    if (!polygon.IsDone()) {
      return TopoDS_Shape();
    }
    BRepBuilderAPI_MakeFace face(polygon.Wire(), true);
    return face.IsDone() ? TopoDS_Shape(face.Face()) : TopoDS_Shape();
  } catch (...) {
    return TopoDS_Shape(); // OCCT's Standard_Failure: no preview of it
  }
}

// The way the end goes along the axis, from where it is now.
TopoDS_Shape wayOf(const gp_Pnt& from, const gp_Pnt& to) {
  try {
    BRepBuilderAPI_MakeEdge edge(from, to);
    return edge.IsDone() ? TopoDS_Shape(edge.Edge()) : TopoDS_Shape();
  } catch (...) {
    return TopoDS_Shape(); // OCCT's Standard_Failure: no preview of it
  }
}

std::vector<PreviewMarker> markersOfReport(const QJsonObject& report) {
  std::vector<PreviewMarker> markers;
  for (const QJsonValue& value : report.value(QStringLiteral("markers")).toArray()) {
    const QJsonObject marker = value.toObject();
    if (const std::optional<gp_Pnt> point = pointFrom(marker.value(QStringLiteral("point")))) {
      markers.push_back({str(marker, "label"), *point});
    }
  }
  return markers;
}

// "C2 b 600 -> 487.5 mm, 30 deg", for the log.
QString endLog(const QJsonObject& end) {
  const auto rounded = [](double value) { return cmd::number(std::round(value * 1e3) / 1e3); };
  return QStringLiteral("%1 %2 %3 -> %4 mm, %5 deg")
      .arg(str(end, "component"), str(end, "end"), rounded(end.value(QStringLiteral("from_length")).toDouble()),
           rounded(end.value(QStringLiteral("length")).toDouble()),
           rounded(end.value(QStringLiteral("angle")).toDouble() * 180.0 / kPi));
}

// One profile's line of the panel.
QString endLine(const QJsonObject& end, const CommandContext& model) {
  const double length = end.value(QStringLiteral("length")).toDouble();
  const double change = length - end.value(QStringLiteral("from_length")).toDouble();
  const QString name = cmd::componentName(str(end, "component"), model).toHtmlEscaped();
  const QString label = build::endLabel(str(end, "end"));
  const QString by = cmd::shortLength(std::abs(change), model);
  const QString whole = cmd::shortLength(length, model);
  //: %1 a component's name, %2 "End A" or "End B", %3 and %4 lengths ("80 mm")
  QString line = change > kSame    ? QObject::tr("%1, %2: %3 longer, %4 in all").arg(name, label, by, whole)
                 : change < -kSame ? QObject::tr("%1, %2: %3 shorter, %4 in all").arg(name, label, by, whole)
                                   : QObject::tr("%1, %2: stays %3 long").arg(name, label, whole);
  const double degrees = end.value(QStringLiteral("angle")).toDouble() * 180.0 / kPi;
  if (degrees > 1e-3) {
    line += QObject::tr(", cut at %1°").arg(cmd::number(std::round(degrees * 100.0) / 100.0));
  }
  if (end.value(QStringLiteral("coped")).toBool()) {
    line += QObject::tr(" (its cope is taken off)");
  }
  return line;
}

} // namespace

CommandDef buildTrimExtendCommand(DocumentHost& host, const CommandContext& context) {
  CommandDef def;
  def.id = QStringLiteral("build.trim_extend");
  def.name = QObject::tr("Trim/Extend");
  def.icon = QStringLiteral("build-trim-extend");
  def.tooltip = QObject::tr("Cuts the ends of several profiles to one face, shortened or extended");
  def.keywords = {QStringLiteral("trim"),   QStringLiteral("extend"), QStringLiteral("shorten"),
                  QStringLiteral("lengthen"), QStringLiteral("cut"),  QStringLiteral("fit"),
                  QStringLiteral("miter"),  QStringLiteral("brace"),  QStringLiteral("frame"),
                  QStringLiteral("build")};
  def.inputs = {
      selectionInput(kTool, QObject::tr("Tool"), SelectKind::Face | SelectKind::Plane, 0, 1)
          .withPickRule([](const CommandState&) { return SelectFilter(SelectKind::Face | SelectKind::Plane); },
                        [](const SelectionItem& item, const CommandState&) {
                          return item.kind != SelectKind::Face || item.geometry == QStringLiteral("plane");
                        })
          .withTooltip(QObject::tr("The flat face or the plane the ends are cut to; it stays where it is")),
      selectionInput(kMembers, QObject::tr("Frame Member"), SelectKind::Face | SelectKind::Body, 0, 0)
          .withConvert(memberItem)
          .withTooltip(QObject::tr("The profiles to trim or extend, any number; click one again to leave it out")),
      choiceInput(kEnd, QObject::tr("End"), kEndChoices, kNearFace)
          .withTooltip(QObject::tr("The end that is cut, nearer to the face or to the click; the other end stays")),
      valueInput(kGap, QObject::tr("Gap"), ValueKind::Length, QStringLiteral("0 mm"))
          .withStepMinimum(0.0)
          .withTooltip(QObject::tr("The room left between the face and the ends, square to the face")),
  };
  def.enabled = [&context] { return build::hasBuildParts(context); };
  // The panel stays for the next profiles, its values as they are.
  def.repeats = true;
  def.previewMarkers = markersOfReport;
  def.inspect = [](const CommandState& state, const CommandContext& model) {
    Inspection result;
    Selection others;
    const std::vector<Member> members = pickedMembers(state, model, others);
    if (state.items(kTool).isEmpty()) {
      result.viewHint = QObject::tr("Click the flat face or the plane the ends go to");
      result.error = QObject::tr("Pick the face or the plane to trim to.");
      result.asks = true; // a wait for the click, not a failure (mitcad#2854)
      result.log = QStringLiteral("waiting for the face");
      return result;
    }
    if (!others.isEmpty()) {
      result.highlights = others;
      result.error = QObject::tr("Only profiles of the Build tab are trimmed: click the marked one again to leave it out.");
      result.log = QStringLiteral("%1 pick(s) that are no Build component").arg(others.size());
      return result;
    }
    if (members.empty()) {
      result.viewHint = QObject::tr("Click the profiles to trim or extend, any number");
      result.error = QObject::tr("Pick the profiles to trim or extend.");
      result.asks = true;
      result.log = QStringLiteral("waiting for the profiles");
      return result;
    }
    QString problem;
    std::optional<QJsonObject> query = trimFields(members, state, model, problem);
    if (!query) {
      result.error = problem;
      result.log = QStringLiteral("not previewed: %1").arg(logname::text(problem));
      return result;
    }
    query->insert(QStringLiteral("query"), QStringLiteral("build_trims"));
    QJsonObject answer;
    try {
      answer = model.queryObject(*query);
    } catch (const std::exception& error) {
      result.error = errorText(error);
      result.log = QStringLiteral("not previewed: %1").arg(logname::text(modelText(error)));
      return result;
    }
    QStringList lines;
    QStringList logged;
    QJsonArray markers;
    BRep_Builder builder;
    TopoDS_Compound faces;
    TopoDS_Compound ways;
    builder.MakeCompound(faces);
    builder.MakeCompound(ways);
    bool anyFace = false;
    bool anyWay = false;
    for (const QJsonValue& value : answer.value(QStringLiteral("ends")).toArray()) {
      const QJsonObject end = value.toObject();
      lines << endLine(end, model);
      logged << endLog(end);
      if (const TopoDS_Shape face = endFace(end.value(QStringLiteral("outline")).toArray()); !face.IsNull()) {
        builder.Add(faces, face);
        anyFace = true;
      }
      const std::optional<gp_Pnt> from = pointFrom(end.value(QStringLiteral("from")));
      const std::optional<gp_Pnt> to = pointFrom(end.value(QStringLiteral("point")));
      if (!to) {
        continue;
      }
      if (from && from->Distance(*to) > kSame) {
        if (const TopoDS_Shape way = wayOf(*from, *to); !way.IsNull()) {
          builder.Add(ways, way);
          anyWay = true;
        }
      }
      // How much longer or shorter, at the new end.
      const double change = end.value(QStringLiteral("length")).toDouble() - end.value(QStringLiteral("from_length")).toDouble();
      const QString by = cmd::shortLength(std::abs(change), model);
      const QString label = change > kSame    ? QStringLiteral("+%1").arg(by)
                            : change < -kSame ? QStringLiteral("\u2212%1").arg(by)
                                              : str(end, "end").toUpper();
      markers.append(QJsonObject{{QStringLiteral("label"), label}, {QStringLiteral("point"), build::pointJson(*to)}});
    }
    if (anyFace) {
      result.shape = faces;
    }
    if (anyWay) {
      result.guide = ways;
    }
    result.report = {{QStringLiteral("markers"), markers}};
    // Refusals in words, the profile each is about painted.
    const QJsonArray problems = answer.value(QStringLiteral("problems")).toArray();
    QStringList refused;
    for (const QJsonValue& value : problems) {
      const QJsonObject entry = value.toObject();
      refused << mitcad::modelMessage(str(entry, "problem"));
      const QString component = str(entry, "component");
      for (const Member& member : members) {
        if (!component.isEmpty() && member.part.component == component) {
          result.highlights.append(member.item);
        }
      }
    }
    if (!refused.isEmpty()) {
      result.error = refused.join(QStringLiteral(" "));
    }
    result.text = lines.join(QStringLiteral("<br>"));
    result.log = QStringLiteral("%1 profile(s): %2; gap %3; %4 problem(s)%5")
                     .arg(members.size())
                     .arg(logged.join(QStringLiteral(", ")), state.expression(kGap))
                     .arg(problems.size())
                     .arg(refused.isEmpty() ? QString() : QStringLiteral(": ") + logname::text(refused.join(QStringLiteral(" "))));
    return result;
  };
  def.apply = [&host](CommandState& state, const CommandContext& model) {
    Selection others;
    const std::vector<Member> members = pickedMembers(state, model, others);
    if (state.items(kTool).isEmpty() || members.empty()) {
      host.showStatus(state.items(kTool).isEmpty() ? QObject::tr("Pick the face or the plane to trim to.")
                                                   : QObject::tr("Pick the profiles to trim or extend."),
                      NoticeLevel::Error);
      return false;
    }
    QString problem;
    std::optional<QJsonObject> command = trimFields(members, state, model, problem);
    if (!command) {
      host.showStatus(problem, NoticeLevel::Error);
      return false;
    }
    command->insert(QStringLiteral("cmd"), QStringLiteral("build_trim"));
    QJsonObject answer;
    if (!host.runModelCommand(*command, &answer)) {
      return false; // the model's refusal is shown, nothing is changed; the panel stays
    }
    QStringList made;
    for (const QJsonValue& value : answer.value(QStringLiteral("ends")).toArray()) {
      made << endLog(value.toObject());
    }
    qInfo().noquote() << QStringLiteral("Trim/Extend: %1 profile(s), gap %2: %3")
                             .arg(made.size())
                             .arg(state.expression(kGap), made.join(QStringLiteral(", ")));
    QStringList notes;
    for (const QJsonValue& warning : answer.value(QStringLiteral("warnings")).toArray()) {
      notes << mitcad::modelMessage(warning.toString());
    }
    if (!notes.isEmpty()) {
      host.showStatus(notes.join(QLatin1Char(' ')), NoticeLevel::Warning);
    }
    // The next profiles start afresh, on the same face or another.
    state.setItems(kMembers, Selection());
    return true;
  };
  return def;
}

} // namespace mitcad
