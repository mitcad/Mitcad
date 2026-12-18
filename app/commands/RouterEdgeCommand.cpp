// SPDX-License-Identifier: MIT
// Router Edge (mitcad#2604, step 6; reference/manufacturing.md and app/COMMANDS.md,
// "Router Edge"): a router bit's profile cut into a body, in the SOLID
// tab's MODIFY group beside Fillet and Chamfer. The router sits on a planar
// face; the bit runs along edges of it, guided by its bearing, or along
// sketch curves in a plane parallel to it, plunged to a depth. The bit is
// chosen by its Profile and sizes, as a router bit of the tool library has
// them, or taken from a router bit of the design's machines (Bit), which
// fills them in; a Custom profile is drawn as sketch lines (Profile Curves),
// or is a custom bit's points, kept as they are.
#include <exception>
#include <optional>
#include <QCoreApplication>
#include <QJsonArray>
#include <QJsonObject>

#include "CommandFactories.hpp"
#include "CommandSupport.hpp"

namespace mitcad::cmd {
namespace {

const QString kAlong = QStringLiteral("along");
const QString kEdges = QStringLiteral("edges");
const QString kPath = QStringLiteral("path");
const QString kProfile = QStringLiteral("profile");

const Choices kAlongs = {{kEdges, QStringLiteral("Edges")}, {kPath, QStringLiteral("A Path")}};

const Choices kProfiles = {{QStringLiteral("roundover"), QStringLiteral("Roundover")},
                           {QStringLiteral("cove"), QStringLiteral("Cove")},
                           {QStringLiteral("ogee"), QStringLiteral("Ogee")},
                           {QStringLiteral("bead"), QStringLiteral("Bead")},
                           {QStringLiteral("chamfer"), QStringLiteral("Chamfer")},
                           {QStringLiteral("straight"), QStringLiteral("Straight")},
                           {QStringLiteral("dovetail"), QStringLiteral("Dovetail")},
                           {QStringLiteral("custom"), QStringLiteral("Custom")}};

const QString kBit = QStringLiteral("bit");
const QString kTyped = QStringLiteral("typed");
const QString kBits = QStringLiteral("bits");
const QString kPoints = QStringLiteral("points");
const QString kProfileCurves = QStringLiteral("profile_curves");

const Choices kEnds = {{QStringLiteral("through"), QStringLiteral("Through")},
                       {QStringLiteral("stopped"), QStringLiteral("Stopped")},
                       {QStringLiteral("stopped_start"), QStringLiteral("Stopped at Start")},
                       {QStringLiteral("stopped_end"), QStringLiteral("Stopped at End")}};

// The labels the lists above add, in the panel's context (lupdate reads
// them here; the panel translates every choice label in "Choice").
[[maybe_unused]] const char* const kChoiceLabels[] = {
    QT_TRANSLATE_NOOP("Choice", "Edges"),     QT_TRANSLATE_NOOP("Choice", "A Path"),
    QT_TRANSLATE_NOOP("Choice", "Roundover"), QT_TRANSLATE_NOOP("Choice", "Cove"),
    QT_TRANSLATE_NOOP("Choice", "Ogee"),      QT_TRANSLATE_NOOP("Choice", "Bead"),
    QT_TRANSLATE_NOOP("Choice", "Chamfer"),   QT_TRANSLATE_NOOP("Choice", "Straight"),
    QT_TRANSLATE_NOOP("Choice", "Dovetail"),  QT_TRANSLATE_NOOP("Choice", "Through"),
    QT_TRANSLATE_NOOP("Choice", "Stopped"),   QT_TRANSLATE_NOOP("Choice", "Stopped at Start"),
    QT_TRANSLATE_NOOP("Choice", "Stopped at End"), QT_TRANSLATE_NOOP("Choice", "Custom"),
    QT_TRANSLATE_NOOP("Choice", "Sizes Typed Here")};

// The router bits of the design's machines' tool libraries (the model's
// cam_machines), for the Bit choice (mitcad#2604, step 6): each with its
// key (machine id and tool number), its label and its bit.
QJsonArray libraryBits(const CommandContext& context) {
  QJsonArray out;
  QJsonObject machines;
  try {
    machines = context.queryObject({{QStringLiteral("query"), QStringLiteral("cam_machines")}});
  } catch (const std::exception&) {
    return out;
  }
  for (const QJsonValue& machineValue : machines.value(QStringLiteral("machines")).toArray()) {
    const QJsonObject machine = machineValue.toObject();
    const QString machineName = str(machine.value(QStringLiteral("machine")).toObject(), "name");
    const QJsonArray tools =
        machine.value(QStringLiteral("tools")).toObject().value(QStringLiteral("tools")).toArray();
    for (const QJsonValue& toolValue : tools) {
      const QJsonObject tool = toolValue.toObject();
      const QJsonObject shape = tool.value(QStringLiteral("shape")).toObject();
      if (str(shape, "kind") != QStringLiteral("router")) {
        continue;
      }
      const int number = tool.value(QStringLiteral("number")).toInt();
      const QJsonObject bit = shape.value(QStringLiteral("bit")).toObject();
      const QString name = str(tool, "name").isEmpty() ? str(bit, "profile") : str(tool, "name");
      out.append(QJsonObject{
          {QStringLiteral("key"), QStringLiteral("%1/%2").arg(str(machine, "id")).arg(number)},
          {QStringLiteral("label"), QStringLiteral("%1 %2: %3").arg(machineName).arg(number).arg(name)},
          {kBit, bit}});
    }
  }
  return out;
}

Choices bitChoices(const CommandState& state) {
  // In the interface language: the panel shows this list as it is
  // (mitcad#3938); the library's bits under their names.
  Choices choices{{kTyped, QCoreApplication::translate("Choice", "Sizes Typed Here")}};
  for (const QJsonValue& value : state.object(kBits).value(kBits).toArray()) {
    choices.append({str(value.toObject(), "key"), str(value.toObject(), "label")});
  }
  return choices;
}

QJsonObject chosenBit(const CommandState& state) {
  const QString key = state.choice(kBit);
  for (const QJsonValue& value : state.object(kBits).value(kBits).toArray()) {
    if (str(value.toObject(), "key") == key) {
      return value.toObject().value(kBit).toObject();
    }
  }
  return {};
}

// A bit chosen from the tool library fills the Profile and its sizes (and
// a custom bit's points, which the panel keeps for its build).
void fillFromBit(CommandState& state, const CommandContext& context) {
  const QJsonObject bit = chosenBit(state);
  if (bit.isEmpty()) {
    return;
  }
  const QString profile = str(bit, "profile");
  state.setChoice(kProfile, profile);
  for (const char* key : {"radius", "diameter", "quirk", "length"}) {
    if (bit.contains(QLatin1String(key))) {
      state.setText(QLatin1String(key), lengthText(bit.value(QLatin1String(key)).toDouble(), context));
    }
  }
  state.setText(QStringLiteral("tip_diameter"), bit.contains(QStringLiteral("tip_diameter"))
                                                   ? lengthText(bit.value(QStringLiteral("tip_diameter")).toDouble(), context)
                                                   : QString());
  state.setText(QStringLiteral("bearing"), lengthText(bit.value(QStringLiteral("bearing")).toDouble(0.0), context));
  if (bit.contains(QStringLiteral("angle"))) {
    state.setText(profile == QStringLiteral("dovetail") ? QStringLiteral("dovetail_angle")
                                                        : QStringLiteral("chamfer_angle"),
                  QStringLiteral("%1 deg").arg(bit.value(QStringLiteral("angle")).toDouble(), 0, 'g', 12));
  }
  state.setObject(kPoints, QJsonObject{{kPoints, bit.value(kPoints)}});
}

bool alongPath(const CommandState& state) { return state.choice(kAlong) == kPath; }

bool alongEdges(const CommandState& state) { return !alongPath(state); }

std::function<bool(const CommandState&)> profileIn(const QStringList& profiles) {
  return [profiles](const CommandState& state) { return profiles.contains(state.choice(kProfile)); };
}

// The profiles sized by a radius; the others by a diameter.
const QStringList kByRadius = {QStringLiteral("roundover"), QStringLiteral("cove"), QStringLiteral("ogee"),
                               QStringLiteral("bead")};
const QStringList kByDiameter = {QStringLiteral("chamfer"), QStringLiteral("straight"),
                                 QStringLiteral("dovetail")};
// The profiles whose cut needs a depth: a straight or dovetail bit's, and
// a chamfer's, whose size it sets; the others go as deep as their profile
// is high along an edge.
const QStringList kWithDepth = {QStringLiteral("chamfer"), QStringLiteral("straight"),
                                QStringLiteral("dovetail")};

bool depthShown(const CommandState& state) {
  return alongPath(state) || kWithDepth.contains(state.choice(kProfile));
}

} // namespace

CommandDef routerEdgeCommand(const CommandContext& context) {
  CommandDef def;
  def.id = QStringLiteral("solid.router_edge");
  def.name = QObject::tr("Router Edge");
  def.icon = QStringLiteral("router_edge");
  def.tooltip = QObject::tr("A router bit's profile along edges of a face, or a groove along a path on it");
  def.keywords = {QStringLiteral("router"),    QStringLiteral("roundover"), QStringLiteral("ogee"),
                  QStringLiteral("cove"),      QStringLiteral("bead"),      QStringLiteral("molding"),
                  QStringLiteral("profile"),   QStringLiteral("woodwork"),  QStringLiteral("dovetail"),
                  QStringLiteral("groove"),    QStringLiteral("cnc")};
  def.featureType = QStringLiteral("router_edge");
  // The bit's profile or groove only cuts (mitcad#4891): its tool is drawn as
  // a cut's.
  def.cutPreview = true;
  def.inputs = {
      selectionInput(QStringLiteral("face"), QObject::tr("Face"), SelectKind::Face, 1, 1)
          .withoutMeshes()
          .withTooltip(QObject::tr("The planar face the router sits on: the bit's axis is square to it"))
          .withAccepts(isPlanar)
          .withRefusedHint([](const SelectionItem&, const CommandState&) {
            return QObject::tr("Select a planar face: the router sits on it.");
          }),
      choiceInput(kAlong, QObject::tr("Along"), kAlongs, kEdges)
          .withTooltip(QObject::tr("Edges: the bearing runs along them. A Path: the bit's center follows sketch "
                                   "curves")),
      // Required while shown (mitcad#4890): the row reads "Select", never
      // "None (all)", and the panel's grey hint says what to pick in the
      // command's words before any build runs.
      selectionInput(kEdges, QObject::tr("Edges"), SelectKind::Edge, 1, 0)
          .withoutMeshes()
          .withTooltip(QObject::tr("Straight or round edges of the face"))
          .withMissingText([](const CommandState&, const CommandContext&) {
            return QObject::tr("Select edges of the face.");
          })
          .withVisible(alongEdges),
      selectionInput(kPath, QObject::tr("Path"), SelectKind::SketchCurve, 1, 0)
          .withTooltip(QObject::tr("Sketch lines and arcs in a plane parallel to the face"))
          .withMissingText([](const CommandState&, const CommandContext&) {
            return QObject::tr("Select the sketch curves the bit follows.");
          })
          .withVisible(alongPath),
      choiceInput(kBit, QObject::tr("Bit"), {}, kTyped)
          .withChoices(bitChoices)
          .withOnChange(fillFromBit)
          .withTooltip(QObject::tr("A router bit of the design's machines fills the profile and its sizes")),
      choiceInput(kProfile, QObject::tr("Profile"), kProfiles, QStringLiteral("roundover"))
          .withTooltip(QObject::tr("The shape the bit cuts; Custom: sketch lines of its half profile")),
      selectionInput(kProfileCurves, QObject::tr("Profile Curves"), SelectKind::SketchCurve, 0, 0)
          .withTooltip(QObject::tr("Sketch lines of the bit's half profile: its axis the sketch's Y axis, from "
                                   "its lowest point up"))
          .withVisible(profileIn({QStringLiteral("custom")})),
      valueInput(QStringLiteral("radius"), QObject::tr("Radius"), ValueKind::Length, QStringLiteral("6 mm"))
          .withStepMinimum(0.0, true)
          .withTooltip(QObject::tr("The radius of the profile's round: a roundover's, a cove's, an ogee's or a bead's"))
          .withVisible(profileIn(kByRadius)),
      valueInput(QStringLiteral("diameter"), QObject::tr("Diameter"), ValueKind::Length, QStringLiteral("12 mm"))
          .withStepMinimum(0.0, true)
          .withTooltip(QObject::tr("The bit's largest cutting diameter"))
          .withVisible(profileIn(kByDiameter)),
      valueInput(QStringLiteral("dovetail_angle"), QObject::tr("Angle"), ValueKind::Angle, QStringLiteral("14 deg"))
          .withTooltip(QObject::tr("The dovetail's sides from the bit's axis"))
          .withVisible(profileIn({QStringLiteral("dovetail")})),
      valueInput(QStringLiteral("chamfer_angle"), QObject::tr("Angle"), ValueKind::Angle, QStringLiteral("45 deg"))
          .withTooltip(QObject::tr("The chamfer's side from the bit's axis"))
          .withVisible(profileIn({QStringLiteral("chamfer")})),
      valueInput(QStringLiteral("quirk"), QObject::tr("Quirk"), ValueKind::Length, QStringLiteral("1 mm"))
          .withStepMinimum(0.0)
          .withTooltip(QObject::tr("The step into both faces beside the bead"))
          .withVisible(profileIn({QStringLiteral("bead")})),
      valueInput(QStringLiteral("length"), QObject::tr("Cutting Length"), ValueKind::Length, QStringLiteral("25 mm"))
          .withStepMinimum(0.0, true)
          .withTooltip(QObject::tr("How long the bit's cutting edge is: the deepest cut it makes"))
          .withVisible(profileIn({QStringLiteral("straight"), QStringLiteral("dovetail")})),
      valueInput(QStringLiteral("tip_diameter"), QObject::tr("Tip Diameter"), ValueKind::Length, QString())
          .withAuto([](const CommandState&, const CommandContext&) { return QString(); })
          .withStepMinimum(0.0)
          .withTooltip(QObject::tr("The cutting diameter at the bottom of the profile; Auto: the bearing's"))
          .withVisible(profileIn(kByRadius + QStringList{QStringLiteral("chamfer")})),
      valueInput(QStringLiteral("bearing"), QObject::tr("Bearing Diameter"), ValueKind::Length,
                 QStringLiteral("12.7 mm"))
          .withStepMinimum(0.0)
          .withTooltip(QObject::tr("The bearing that runs along the side below the edge; 0: none"))
          .withVisible(alongEdges),
      valueInput(QStringLiteral("depth"), QObject::tr("Depth"), ValueKind::Length, QStringLiteral("6 mm"))
          .withStepMinimum(0.0, true)
          .withTooltip(QObject::tr("How deep the bit goes below the face"))
          .withVisible(depthShown),
      choiceInput(QStringLiteral("ends"), QObject::tr("Ends"), kEnds, QStringLiteral("through"))
          .withTooltip(QObject::tr("Through: the cut runs out of the body. Stopped: it ends with the bit's round"))
          .withVisible(alongPath),
  };
  def.enabled = [&context] { return hasBodies(context); };
  def.init = [](CommandState& state, const CommandContext& model) {
    state.setObject(kBits, QJsonObject{{kBits, libraryBits(model)}});
  };

  def.build = [](const CommandState& state, const CommandContext&) {
    Built result;
    const Selection& faces = state.items(QStringLiteral("face"));
    const QString body = oneBody(faces, result, QStringLiteral("face"));
    if (body.isEmpty()) {
      return result;
    }
    const QString profile = state.choice(kProfile);
    result.def = {{QStringLiteral("type"), QStringLiteral("router_edge")},
                  {QStringLiteral("body"), body},
                  {QStringLiteral("face"), faces.first().name},
                  {QStringLiteral("profile"), profile}};
    if (alongPath(state)) {
      const Selection& curves = state.items(kPath);
      if (curves.isEmpty()) {
        return Built::failure(QObject::tr("Select the sketch curves the bit follows."), kPath);
      }
      const QJsonValue path = pathOf(curves, true, result, kPath);
      if (!result.error.isEmpty()) {
        return result;
      }
      result.def.insert(kPath, path);
      const QString ends = state.choice(QStringLiteral("ends"));
      if (ends != QStringLiteral("through")) {
        result.def.insert(QStringLiteral("ends"), ends);
      }
    } else {
      const Selection& edges = state.items(kEdges);
      if (edges.isEmpty()) {
        return Built::failure(QObject::tr("Select edges of the face."), kEdges);
      }
      for (const SelectionItem& edge : edges) {
        if (edge.owner != body) {
          return Built::failure(QObject::tr("Select edges of the face's body."), kEdges);
        }
      }
      result.def.insert(kEdges, names(edges, SelectKind::Edge));
      result.def.insert(QStringLiteral("bearing"), state.expression(QStringLiteral("bearing")));
    }
    if (kByRadius.contains(profile)) {
      result.def.insert(QStringLiteral("radius"), state.expression(QStringLiteral("radius")));
    } else if (kByDiameter.contains(profile)) {
      result.def.insert(QStringLiteral("diameter"), state.expression(QStringLiteral("diameter")));
    }
    // A custom profile: the sketch lines picked, else the points of a
    // custom bit chosen from the tool library (or loaded with the feature).
    if (profile == QStringLiteral("custom")) {
      const Selection& curves = state.items(kProfileCurves);
      const QJsonArray points = state.object(kPoints).value(kPoints).toArray();
      if (!curves.isEmpty()) {
        const QJsonValue sketch = pathOf(curves, false, result, kProfileCurves);
        if (!result.error.isEmpty()) {
          return result;
        }
        result.def.insert(QStringLiteral("profile_sketch"), sketch);
      } else if (points.size() >= 2) {
        result.def.insert(kPoints, points);
      } else {
        return Built::failure(QObject::tr("Select the sketch lines of the bit's profile, or a custom bit of the "
                                          "tool library as the Bit."),
                              kProfileCurves);
      }
    }
    if (profile == QStringLiteral("dovetail")) {
      result.def.insert(QStringLiteral("angle"), state.expression(QStringLiteral("dovetail_angle")));
    } else if (profile == QStringLiteral("chamfer")) {
      result.def.insert(QStringLiteral("angle"), state.expression(QStringLiteral("chamfer_angle")));
    }
    if ((kByRadius.contains(profile) || profile == QStringLiteral("chamfer")) &&
        !state.text(QStringLiteral("tip_diameter")).trimmed().isEmpty()) {
      result.def.insert(QStringLiteral("tip_diameter"), state.expression(QStringLiteral("tip_diameter")));
    }
    if (profile == QStringLiteral("bead")) {
      result.def.insert(QStringLiteral("quirk"), state.expression(QStringLiteral("quirk")));
    }
    if (profile == QStringLiteral("straight") || profile == QStringLiteral("dovetail")) {
      result.def.insert(QStringLiteral("length"), state.expression(QStringLiteral("length")));
    }
    if (depthShown(state)) {
      result.def.insert(QStringLiteral("depth"), state.expression(QStringLiteral("depth")));
    }
    return result;
  };

  def.load = [](const QJsonObject& feature, CommandState& state, const CommandContext& context) {
    const QString body = str(feature, "body");
    state.setItems(QStringLiteral("face"),
                   {itemOf(QJsonObject{{QStringLiteral("body"), body}, {QStringLiteral("face"), feature.value(
                                                                                                QStringLiteral("face"))}},
                           context)});
    if (feature.contains(kPath)) {
      state.setChoice(kAlong, kPath);
      if (const std::optional<Selection> curves = pathItems(feature.value(kPath), context)) {
        state.setItems(kPath, *curves);
      }
      state.setChoice(QStringLiteral("ends"), feature.value(QStringLiteral("ends")).toString(QStringLiteral("through")));
    } else {
      state.setChoice(kAlong, kEdges);
      Selection edges;
      for (const QJsonValue& edge : feature.value(kEdges).toArray()) {
        edges.append({SelectKind::Edge, body, edge.toString(), QString()});
      }
      state.setItems(kEdges, edges);
    }
    const QString profile = feature.value(kProfile).toString();
    state.setChoice(kProfile, profile);
    // Without a value the inputs' own start, as the model's defaults are.
    for (const char* key : {"radius", "diameter", "quirk", "length", "bearing", "tip_diameter", "depth"}) {
      const QString id = QLatin1String(key);
      if (feature.contains(id)) {
        loadValue(state, id, feature.value(id), feature, context);
      }
    }
    if (feature.contains(QStringLiteral("angle"))) {
      loadValue(state, profile == QStringLiteral("dovetail") ? QStringLiteral("dovetail_angle")
                                                             : QStringLiteral("chamfer_angle"),
                feature.value(QStringLiteral("angle")), feature, context);
    }
    // A custom profile: its sketch lines, or its points kept as they are.
    if (feature.contains(QStringLiteral("profile_sketch"))) {
      if (const std::optional<Selection> curves = pathItems(feature.value(QStringLiteral("profile_sketch")), context)) {
        state.setItems(kProfileCurves, *curves);
      }
    }
    state.setObject(kPoints, QJsonObject{{kPoints, feature.value(kPoints)}});
  };

  def.describe = [](const CommandState& state, const CommandContext&) {
    return QStringLiteral("Added router edge (%1) along %2")
        .arg(label(kProfiles, state.choice(kProfile)),
             alongPath(state) ? QStringLiteral("a path") : QStringLiteral("edges"));
  };
  return def;
}

} // namespace mitcad::cmd
