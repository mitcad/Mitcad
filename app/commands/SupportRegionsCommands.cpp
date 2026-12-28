// SPDX-License-Identifier: MIT
// Support Regions (mitcad#4406, GitHub mitcad/Mitcad#1535; app/COMMANDS.md
// "Support Regions"), on 3D Print's Prepare group after Print Regions:
// areas of a solid or mesh body marked as support enforcers or blockers
// for the slicer (the `support_regions` feature). The body stays as it is;
// a 3MF export for a slicer that reads support painting writes the marks
// on the triangles.
//
// The panel makes one region: Mark As (Enforcer or Blocker), the whole
// Faces picked, and the sketch Profiles projected along their sketch's
// normal onto the body (onto the faces picked when there are any). With
// profiles alone, Body names the body they mark. A feature of several
// regions (made through the model's commands) is edited in its first
// region; the others are kept as they are. While the panel is open the
// view draws the outlines of the areas the preview marks (the preview's
// `support_outlines`), in the body's component's coordinates.
#include <vector>

#include <QJsonArray>
#include <QJsonObject>

#include <gp_Pnt.hxx>

#include "CommandFactories.hpp"
#include "CommandSupport.hpp"

namespace mitcad::cmd {

namespace {

const QString kMarkAs = QStringLiteral("mark_as");
const QString kFaces = QStringLiteral("faces");
const QString kProfiles = QStringLiteral("profiles");
const QString kBody = QStringLiteral("body");
// State objects: the regions after the first of an edited feature
// ({"regions": [...]}), kept as they are; the outlines of the shown
// preview ({"lines": [[[x, y, z], ...], ...]}).
const QString kKept = QStringLiteral("kept");
const QString kOutlines = QStringLiteral("outlines");

// The states, for the catalogues: the panel looks the labels up in the
// context Choice (mitcad#2737).
[[maybe_unused]] const char* const kChoiceNames[] = {
    QT_TRANSLATE_NOOP("Choice", "Enforcer"),
    QT_TRANSLATE_NOOP("Choice", "Blocker"),
};

const Choices kStates = {
    {QStringLiteral("enforcer"), QStringLiteral("Enforcer")},
    {QStringLiteral("blocker"), QStringLiteral("Blocker")},
};

// A face picked for Body: its body.
SelectionItem bodyItemOf(const SelectionItem& item) {
  SelectionItem body{SelectKind::Body, item.owner, QString(),
                     item.geometry == QStringLiteral("mesh") ? QStringLiteral("mesh") : QString()};
  body.occurrence = item.occurrence;
  return body;
}

// The faces of a region of the feature as picks.
Selection regionFaces(const QString& body, const QJsonArray& faces, const CommandContext& context) {
  Selection items;
  for (const QJsonValue& face : faces) {
    const SelectionItem item = itemOf(QJsonObject{{QStringLiteral("body"), body}, {QStringLiteral("face"), face}}, context);
    if (item.isValid()) {
      items.append(item);
    }
  }
  return items;
}

// A point of an outline; false when the value is not three numbers.
bool pointOf(const QJsonValue& value, gp_Pnt& point) {
  const QJsonArray xyz = value.toArray();
  if (xyz.size() != 3) {
    return false;
  }
  point.SetCoord(xyz.at(0).toDouble(), xyz.at(1).toDouble(), xyz.at(2).toDouble());
  return true;
}

} // namespace

CommandDef supportRegionsCommand(const CommandContext& context) {
  CommandDef def;
  def.id = QStringLiteral("make.support_regions");
  def.name = QObject::tr("Support Regions");
  def.icon = QStringLiteral("support-regions");
  def.tooltip = QObject::tr("Marks areas of a body where the slicer adds supports or adds none");
  def.keywords = {QStringLiteral("support"), QStringLiteral("supports"), QStringLiteral("enforcer"),
                  QStringLiteral("blocker"),  QStringLiteral("paint"),    QStringLiteral("print"),
                  QStringLiteral("slicer"),   QStringLiteral("3mf")};
  def.featureType = QStringLiteral("support_regions");
  def.inputs = {
      choiceInput(kMarkAs, QObject::tr("Mark As"), kStates, QStringLiteral("enforcer"))
          .withTooltip(QObject::tr("Enforcer: supports are added there. Blocker: none are")),
      selectionInput(kFaces, QObject::tr("Faces"), SelectKind::Face, 0, 0)
          .withTooltip(QObject::tr("Whole faces to mark; with profiles, the faces they mark on")),
      selectionInput(kProfiles, QObject::tr("Profiles"), SelectKind::Profile, 0, 0)
          .withTooltip(QObject::tr("Sketch profiles projected along their sketch's normal onto the body"))
          .withWholeTexts(), // mitcad#7533
      selectionInput(kBody, QObject::tr("Body"), SelectKind::Body | SelectKind::Face, 0, 1)
          .withTooltip(QObject::tr("The solid or mesh body the profiles mark, when no face is picked"))
          .withConvert(bodyItemOf),
  };
  def.keyInputs = {kMarkAs};
  def.enabled = [&context] { return hasBodies(context); };
  def.build = [](const CommandState& state, const CommandContext& model) {
    Built result;
    const Selection& faces = state.items(kFaces);
    const Selection& profiles = state.items(kProfiles);
    const Selection& bodies = state.items(kBody);
    QString body = bodies.isEmpty() ? QString() : bodies.first().owner;
    if (!faces.isEmpty()) {
      const QString facesBody = oneBody(faces, result, kFaces);
      if (facesBody.isEmpty()) {
        return result;
      }
      if (!body.isEmpty() && body != facesBody) {
        return Built::failure(QObject::tr("The faces picked are not on the body picked."), kBody);
      }
      body = facesBody;
    }
    if (faces.isEmpty() && profiles.isEmpty()) {
      return Built::asking(QObject::tr("Pick faces to mark, or sketch profiles and the body they mark."), kFaces);
    }
    if (body.isEmpty()) {
      return Built::asking(QObject::tr("Pick the body the profiles mark."), kBody);
    }
    QJsonObject region{{QStringLiteral("state"), state.choice(kMarkAs)}};
    if (!faces.isEmpty()) {
      region.insert(QStringLiteral("faces"), names(faces, SelectKind::Face));
    }
    if (!profiles.isEmpty()) {
      region.insert(QStringLiteral("profiles"), profileRefsOf(profiles, state, model));
    }
    QJsonArray regions{region};
    for (const QJsonValue& kept : state.object(kKept).value(QStringLiteral("regions")).toArray()) {
      regions.append(kept);
    }
    result.def = {{QStringLiteral("type"), QStringLiteral("support_regions")},
                  {QStringLiteral("body"), body},
                  {QStringLiteral("regions"), regions}};
    return result;
  };
  def.load = [](const QJsonObject& feature, CommandState& state, const CommandContext& context) {
    const QString body = str(feature, "body");
    state.setItems(kBody, {SelectionItem{SelectKind::Body, body, QString(), QString()}});
    const QJsonArray regions = feature.value(QStringLiteral("regions")).toArray();
    const QJsonObject first = regions.isEmpty() ? QJsonObject() : regions.first().toObject();
    const QString mark = first.value(QStringLiteral("state")).toString();
    state.setChoice(kMarkAs, mark == QStringLiteral("blocker") ? mark : QStringLiteral("enforcer"));
    state.setItems(kFaces, regionFaces(body, first.value(QStringLiteral("faces")).toArray(), context));
    loadProfiles(state, kProfiles, first.value(QStringLiteral("profiles")).toArray());
    QJsonArray kept;
    for (qsizetype i = 1; i < regions.size(); ++i) {
      kept.append(regions.at(i));
    }
    state.setObject(kKept, QJsonObject{{QStringLiteral("regions"), kept}});
    state.setObject(kOutlines, QJsonObject());
  };
  // The outlines of the areas the shown preview marks: kept for the view's
  // lines, which follow the shown report; the inputs stay as they are.
  def.previewReported = [](QJsonObject& report, CommandState& state) {
    const QJsonObject outlines{{QStringLiteral("lines"), report.value(QStringLiteral("support_outlines")).toArray()}};
    if (outlines != state.object(kOutlines)) {
      state.setObject(kOutlines, outlines);
    }
    return false;
  };
  def.viewLines = [](const CommandState& state, const CommandContext&) {
    std::vector<std::vector<gp_Pnt>> lines;
    for (const QJsonValue& outline : state.object(kOutlines).value(QStringLiteral("lines")).toArray()) {
      std::vector<gp_Pnt> line;
      for (const QJsonValue& value : outline.toArray()) {
        gp_Pnt point;
        if (pointOf(value, point)) {
          line.push_back(point);
        }
      }
      if (line.size() > 1) {
        lines.push_back(std::move(line));
      }
    }
    return lines;
  };
  def.describe = [](const CommandState& state, const CommandContext&) {
    return QStringLiteral("Added support regions (%1): %2 face(s), %3 profile(s)")
        .arg(state.choice(kMarkAs))
        .arg(state.items(kFaces).size())
        .arg(state.items(kProfiles).size());
  };
  return def;
}

} // namespace mitcad::cmd
