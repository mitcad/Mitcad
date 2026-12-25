// SPDX-License-Identifier: MIT
#include "DocumentSnapshot.hpp"
#include "framework/ModelMessages.hpp"

#include <algorithm>
#include <cmath>
#include <utility>

#include <QCoreApplication>
#include <QJsonArray>
#include <QJsonDocument>
#include <QJsonObject>
#include <QRegularExpression>
#include <QSet>
#include <QtLogging>

#include "../framework/Diagnostics.hpp"
#include "../framework/NoticePlaces.hpp"

namespace mitcad {
namespace {

const QString kRoot = QStringLiteral("C0");

QString text(const QJsonObject& object, const char* key) {
  return object.value(QLatin1String(key)).toString();
}

QVector<DocumentSnapshot::Occurrence> occurrencesOf(const QJsonArray& values) {
  QVector<DocumentSnapshot::Occurrence> occurrences;
  for (const QJsonValue& value : values) {
    const QJsonObject o = value.toObject();
    DocumentSnapshot::Occurrence occurrence;
    occurrence.uid = text(o, "uid");
    occurrence.component = text(o, "component");
    occurrence.grounded = o.value(QStringLiteral("grounded")).toBool();
    occurrence.visible = o.value(QStringLiteral("visible")).toBool(true);
    occurrence.transparent = o.value(QStringLiteral("transparent")).toBool();
    occurrence.flexible = o.value(QStringLiteral("flexible")).toBool();
    occurrence.envelope = o.value(QStringLiteral("envelope")).toDouble();
    occurrence.envelopeBody = text(o, "envelope_body");
    occurrence.world = o.value(QStringLiteral("world")).toArray();
    occurrence.children = occurrencesOf(o.value(QStringLiteral("children")).toArray());
    occurrence.name = text(o, "name");
    // The condition it is shown under (mitcad#800, mitcad#809).
    occurrence.visibleWhen = text(o, "visible_when");
    occurrence.folder = text(o, "folder"); // mitcad#2103
    // Machined in this assembly (mitcad#2131).
    occurrence.machinedNote = o.value(QStringLiteral("machined")).toObject().value(QStringLiteral("note")).toString();
    occurrence.pattern = text(o, "pattern"); // mitcad#3657
    // Its Assembly Pose (mitcad#3494); left out: off, not posed, unjoined.
    const QJsonObject pose = o.value(QStringLiteral("assembly_pose")).toObject();
    occurrence.assemblyPoseOn = pose.value(QStringLiteral("on")).toBool();
    occurrence.posed = pose.value(QStringLiteral("posed")).toBool();
    occurrence.joined = pose.value(QStringLiteral("joined")).toBool();
    occurrences.append(occurrence);
  }
  return occurrences;
}

// The paths of uids ("O1/O4"); the query's own paths are of names.
void setPaths(QVector<DocumentSnapshot::Occurrence>& occurrences, const QString& parent) {
  for (DocumentSnapshot::Occurrence& occurrence : occurrences) {
    occurrence.path = parent.isEmpty() ? occurrence.uid : parent + QLatin1Char('/') + occurrence.uid;
    setPaths(occurrence.children, occurrence.path);
  }
}

// The first occurrence of `component`, depth first; with `shownOnly`, the
// first one shown with every occurrence above it.
QString findOccurrence(const QVector<DocumentSnapshot::Occurrence>& occurrences,
                       const QString& component, bool shownOnly) {
  for (const DocumentSnapshot::Occurrence& occurrence : occurrences) {
    if (shownOnly && !occurrence.visible) {
      continue;
    }
    if (occurrence.component == component) {
      return occurrence.path;
    }
    const QString inside = findOccurrence(occurrence.children, component, shownOnly);
    if (!inside.isEmpty()) {
      return inside;
    }
  }
  return QString();
}

// The parameters the Show When conditions of occurrences use (their
// `dependencies`, mitcad#863), added to `names`.
void conditionParameters(const QJsonArray& occurrences, QSet<QString>& names) {
  for (const QJsonValue& value : occurrences) {
    const QJsonObject o = value.toObject();
    if (o.contains(QStringLiteral("visible_when"))) {
      for (const QJsonValue& name : o.value(QStringLiteral("dependencies")).toArray()) {
        names.insert(name.toString());
      }
    }
    conditionParameters(o.value(QStringLiteral("children")).toArray(), names);
  }
}

// The values of the parameters that Show When conditions of bodies and
// occurrences use (mitcad#863), as an expression writes them: a text
// parameter's text quoted ('No'), any other's value with its unit
// (12.5 mm). Empty, without a query, while nothing has a condition.
QHash<QString, QString> conditionValuesOf(const CommandContext& model, const QJsonArray& bodies,
                                          const QJsonObject& components) {
  QSet<QString> names;
  for (const QJsonValue& value : bodies) {
    const QJsonObject b = value.toObject();
    if (b.contains(QStringLiteral("visible_when"))) {
      for (const QJsonValue& name : b.value(QStringLiteral("dependencies")).toArray()) {
        names.insert(name.toString());
      }
    }
  }
  conditionParameters(components.value(QStringLiteral("occurrences")).toArray(), names);
  QHash<QString, QString> values;
  if (names.isEmpty()) {
    return values;
  }
  try {
    for (const QJsonValue& value : model.queryArray(QStringLiteral("parameters"))) {
      const QJsonObject p = value.toObject();
      const QString name = text(p, "name");
      if (!names.contains(name)) {
        continue;
      }
      QString shown = text(p, "text");
      if (text(p, "unit") == QStringLiteral("Text")) {
        shown = QLatin1Char('\'') + shown.replace(QLatin1Char('\''), QStringLiteral("''")) + QLatin1Char('\'');
      }
      values.insert(name, shown);
    }
  } catch (const std::exception&) {
    // No parameters to show: the tooltips name the condition only.
  }
  return values;
}

// The entries of a list with only these fields, for the snapshot's key:
// what the Browser shows of them, so that nothing else in an entry (a
// block's outline, a display state's light bulbs) rebuilds it.
QJsonArray shownFields(const QJsonArray& entries, const QStringList& fields) {
  QJsonArray shown;
  for (const QJsonValue& value : entries) {
    const QJsonObject entry = value.toObject();
    QJsonObject kept;
    for (const QString& field : fields) {
      kept.insert(field, entry.value(field));
    }
    shown.append(kept);
  }
  return shown;
}

} // namespace

DocumentSnapshot DocumentSnapshot::read(const CommandContext& model) {
  DocumentSnapshot snapshot;
  const QJsonObject timeline = model.queryObject({{QStringLiteral("query"), QStringLiteral("timeline")}});
  const QJsonObject components =
      model.queryObject({{QStringLiteral("query"), QStringLiteral("components")}});
  // With each body's last feature (mitcad#1704: the timeline marks it).
  const QJsonArray bodies =
      model.query({{QStringLiteral("query"), QStringLiteral("bodies")}, {QStringLiteral("last_features"), true}})
          .toArray();
  // With each region's hash (mitcad#5649): the read the profiles shown make
  // after the snapshot (DocumentSession::profilesRead), which the window
  // then has already. The key leaves the hashes out, so that it changes as
  // before, by the regions and what uses them, not by their geometry.
  QJsonArray profiles =
      model.query({{QStringLiteral("query"), QStringLiteral("profiles")}, {QStringLiteral("hashes"), true}}).toArray();
  for (QJsonValueRef entry : profiles) {
    QJsonObject region = entry.toObject();
    if (region.contains(QStringLiteral("hash"))) {
      region.remove(QStringLiteral("hash"));
      entry = region;
    }
  }
  const QJsonObject document = model.queryObject({{QStringLiteral("query"), QStringLiteral("document")}});
  const QJsonObject units = document.value(QStringLiteral("units")).toObject();
  snapshot.lengthUnit = units.value(QStringLiteral("length")).toString(QStringLiteral("mm"));
  snapshot.lengthDisplay = lengthDisplayFromName(units.value(QStringLiteral("length_display")).toString());
  // The decimal places of sketch lengths (mitcad#3401).
  snapshot.sketchLengthDecimals = units.value(QStringLiteral("sketch_length_decimals")).toInt(4);
  const QJsonObject byUnit = units.value(QStringLiteral("sketch_length_decimals_by_unit")).toObject();
  for (auto it = byUnit.begin(); it != byUnit.end(); ++it) {
    snapshot.sketchLengthDecimalsByUnit.insert(it.key(), it.value().toInt(4));
  }
  // Trailing zeros and the angles' places (mitcad#3618).
  snapshot.sketchNumbers = sketch::SketchNumberStyles::fromUnits(units);
  snapshot.units = units;
  snapshot.namedViews = model.queryArray(QStringLiteral("named_views"));
  snapshot.analyses = model.queryArray(QStringLiteral("analyses"));
  snapshot.joints = model.queryObject({{QStringLiteral("query"), QStringLiteral("joints")}});
  // Sheet-metal bodies with their rules and Flat Patterns (mitcad#210).
  try {
    snapshot.sheets = model.queryArray(QStringLiteral("sheet_bodies"));
  } catch (const std::exception&) {
  }
  // The boards a Bend Board bent and the shape each has now.
  try {
    snapshot.boardStates = model.queryArray(QStringLiteral("board_states"));
  } catch (const std::exception&) {
  }
  // Motion studies and contact sets (mitcad#454).
  snapshot.motionStudies = model.queryArray(QStringLiteral("motion_studies"));
  snapshot.contactSets = model.queryArray(QStringLiteral("contact_sets"));
  // Saved Positions of the assembly (mitcad#3705).
  try {
    snapshot.assemblyPositions = model.queryObject({{QStringLiteral("query"), QStringLiteral("assembly_positions")}})
                                     .value(QStringLiteral("positions"))
                                     .toArray();
  } catch (const std::exception&) {
  }
  // Measurement objects (mitcad#649), measured at the marker.
  snapshot.measurements = model.queryArray(QStringLiteral("measurements"));
  // Drawings of the root and the components (mitcad#707).
  snapshot.drawings = model.queryArray(QStringLiteral("drawings"));
  // Image references (mitcad#782).
  snapshot.imageReferences = model.queryArray(QStringLiteral("image_references"));
  // Sketch blocks (mitcad#2110).
  try {
    snapshot.sketchBlocks = model.queryObject({{QStringLiteral("query"), QStringLiteral("sketch_blocks")}})
                                .value(QStringLiteral("blocks"))
                                .toArray();
  } catch (const std::exception&) {
  }
  // Selection sets (mitcad#2192).
  try {
    snapshot.selectionSets = model.queryArray(QStringLiteral("selection_sets"));
  } catch (const std::exception&) {
  }
  // Point clouds (mitcad#2240).
  try {
    snapshot.pointClouds = model.queryArray(QStringLiteral("point_clouds"));
  } catch (const std::exception&) {
  }
  // Decals (mitcad#2244).
  try {
    snapshot.decals = model.queryArray(QStringLiteral("decals"));
  } catch (const std::exception&) {
  }
  // Exploded views (mitcad#2113).
  try {
    snapshot.explodeViews = model.queryArray(QStringLiteral("explode_views"));
  } catch (const std::exception&) {
  }
  // Construction sets (mitcad#2514).
  try {
    snapshot.constructionSets = model.queryArray(QStringLiteral("construction_sets"));
  } catch (const std::exception&) {
  }
  // CAM setups with their operations' states (mitcad#1013): a model
  // without CAM has none.
  try {
    const QJsonObject cam = model.queryObject({{QStringLiteral("query"), QStringLiteral("cam_setups")}});
    snapshot.camSetups = cam.value(QStringLiteral("setups")).toArray();
    snapshot.camMachines = cam.value(QStringLiteral("machines")).toArray();
  } catch (const std::exception&) {
  }
  // Mounted components whose holes a later step left behind (mitcad#4374).
  try {
    const QJsonObject mounts = model.queryObject({{QStringLiteral("query"), QStringLiteral("build_mounts")}});
    snapshot.buildMounts = mounts.value(QStringLiteral("mounts")).toArray(); // mitcad#4578
    for (const QJsonValue& value : mounts.value(QStringLiteral("mounts")).toArray()) {
      const QJsonObject mount = value.toObject();
      if (mount.value(QStringLiteral("out_of_date")).toBool()) {
        const QString component = mount.value(QStringLiteral("component")).toString();
        snapshot.staleMounts.insert(component, mount.value(QStringLiteral("message")).toString());
        // Its linked points and holes, which the timeline marks.
        for (const QJsonValue& feature : mount.value(QStringLiteral("features")).toArray()) {
          snapshot.staleMountFeatures.insert(feature.toString(), component);
        }
      }
    }
  } catch (const std::exception&) {
  }
  // Simulation studies with their checks (mitcad#1335): a model without
  // studies has none.
  QJsonObject simulationProblems;
  try {
    snapshot.simulationStudies = model.queryArray(QStringLiteral("simulation_studies"));
    for (const QJsonValue& value : std::as_const(snapshot.simulationStudies)) {
      const QString name = value.toObject().value(QStringLiteral("name")).toString();
      const QJsonObject check = model.queryObject(
          {{QStringLiteral("query"), QStringLiteral("simulation_check")}, {QStringLiteral("study"), name}});
      const QJsonArray problems = check.value(QStringLiteral("problems")).toArray();
      QStringList words;
      for (const QJsonValue& problem : problems) {
        words << problem.toString();
      }
      snapshot.simulationProblems.insert(name, words);
      simulationProblems.insert(name, problems);
      // Notes on bodies placed more than once (mitcad#3896).
      QStringList notes;
      for (const QJsonValue& note : check.value(QStringLiteral("notes")).toArray()) {
        notes << note.toString();
      }
      if (!notes.isEmpty()) {
        snapshot.simulationNotes.insert(name, notes);
      }
    }
  } catch (const std::exception&) {
  }
  const QJsonObject display = document.value(QStringLiteral("display")).toObject();
  snapshot.originShown = display.value(QStringLiteral("origin")).toBool();
  // View › Show (mitcad#1287).
  const QJsonObject show = display.value(QStringLiteral("show")).toObject();
  snapshot.showOrigins = show.value(QStringLiteral("origins")).toBool(true);
  snapshot.showConstruction = show.value(QStringLiteral("construction")).toBool(true);
  snapshot.showSketches = show.value(QStringLiteral("sketches")).toBool(true);
  // Its finer kinds, and those of occurrences and below them (mitcad#5530).
  const auto hiddenOf = [](const QJsonObject& kinds) {
    QSet<QString> hidden;
    for (auto kind = kinds.begin(); kind != kinds.end(); ++kind) {
      if (!kind.value().toBool(true) && DocumentSnapshot::viewKinds(kind.key()) == QStringList{kind.key()}) {
        hidden.insert(kind.key());
      }
    }
    return hidden;
  };
  snapshot.hiddenKinds = hiddenOf(show);
  const QJsonObject scoped = display.value(QStringLiteral("scoped")).toObject();
  for (auto entry = scoped.begin(); entry != scoped.end(); ++entry) {
    const QSet<QString> hidden = hiddenOf(entry.value().toObject());
    if (!hidden.isEmpty()) {
      snapshot.scopedKinds.insert(entry.key(), hidden);
    }
  }
  snapshot.displayStates = model.queryArray(QStringLiteral("display_states"));
  // The folders the components' own eyes hide (mitcad#1771); the root's
  // Annotations folder among them (mitcad#2041).
  const QJsonObject folders = display.value(QStringLiteral("folders")).toObject();
  for (auto entry = folders.begin(); entry != folders.end(); ++entry) {
    const QJsonObject shown = entry.value().toObject();
    QVector<Folder> hidden;
    for (const Folder folder :
         {Folder::Bodies, Folder::Sketches, Folder::Construction, Folder::Annotations, Folder::Origins}) {
      if (!shown.value(folderKey(folder)).toBool(true)) {
        hidden.append(folder);
      }
    }
    if (!hidden.isEmpty()) {
      snapshot.hiddenFolders.insert(entry.key(), hidden);
    }
    // The Joints folder, hidden unless the entry says so (mitcad#4351).
    if (shown.value(folderKey(Folder::Joints)).toBool(false)) {
      snapshot.jointFolders.insert(entry.key());
    }
  }
  // The joints whose own eyes draw their frames (mitcad#4351).
  for (const QJsonValue& joint : display.value(QStringLiteral("joints")).toArray()) {
    snapshot.shownJoints.insert(joint.toString());
  }
  // The occurrences whose Origin folder's eye is on (mitcad#6001).
  for (const QJsonValue& path : display.value(QStringLiteral("occurrence_origins")).toArray()) {
    snapshot.occurrenceOrigins.insert(path.toString());
  }
  // The sketches whose dimensions are drawn outside sketch mode (mitcad#1772).
  for (const QJsonValue& sketch : display.value(QStringLiteral("sketch_dimensions")).toArray()) {
    snapshot.sketchDimensions << sketch.toString();
  }
  // The Center of Mass marker (mitcad#1094): its place follows every
  // recompute, placement and material, so it is read with the rest.
  const QJsonValue centerMarker = display.value(QStringLiteral("center_of_mass"));
  if (centerMarker.isObject()) {
    try {
      snapshot.centerOfMass = model.queryObject({{QStringLiteral("query"), QStringLiteral("center_of_mass")}});
    } catch (const std::exception& e) {
      snapshot.centerOfMass = QJsonObject{{QStringLiteral("marker"), centerMarker},
                                          {QStringLiteral("error"), mitcad::modelMessage(e.what())}};
    }
  }
  for (const QJsonValue& value : display.value(QStringLiteral("isolated")).toArray()) {
    const QJsonObject isolated = value.toObject();
    SelectionItem item;
    item.occurrence = isolated.value(QStringLiteral("occurrence")).toString();
    if (isolated.contains(QStringLiteral("body"))) {
      item.kind = SelectKind::Body;
      item.owner = isolated.value(QStringLiteral("body")).toString();
    } else {
      item.kind = SelectKind::Component;
    }
    snapshot.isolation.append(item);
  }
  // The bodies and sketches the view does not pick, each in one occurrence
  // (mitcad#3244); `display` is in the key already.
  for (const QJsonValue& value : display.value(QStringLiteral("unselectable")).toArray()) {
    const QJsonObject entry = value.toObject();
    SelectionItem item;
    item.occurrence = entry.value(QStringLiteral("occurrence")).toString();
    if (entry.contains(QStringLiteral("body"))) {
      item.kind = SelectKind::Body;
      item.owner = entry.value(QStringLiteral("body")).toString();
    } else if (!entry.contains(QStringLiteral("sketch"))) {
      // A whole occurrence (mitcad#3292, a component row's Selectable):
      // all it places, no owner.
      item.kind = SelectKind::Component;
    } else {
      item.kind = SelectKind::Sketch;
      item.owner = entry.value(QStringLiteral("sketch")).toString();
    }
    snapshot.unselectable.append(item);
  }
  // The units' whole answer: the unit, the display of lengths (mitcad#3252)
  // and the sketch length decimal places (mitcad#3401), so that a change of
  // the display or of the places alone is a new snapshot for the Browser too.
  // Every list read above that the Browser shows is in it: one left out
  // keeps the rows of items that are gone (mitcad#6412: a deleted sketch
  // block's; the display states the same).
  snapshot.key = QJsonDocument(QJsonArray{timeline, components, bodies, profiles, units,
                                          snapshot.namedViews, display, snapshot.analyses, snapshot.joints,
                                          snapshot.sheets, snapshot.motionStudies, snapshot.contactSets,
                                          snapshot.measurements, snapshot.drawings, snapshot.imageReferences,
                                          snapshot.centerOfMass, snapshot.camSetups,
                                          snapshot.camMachines, snapshot.selectionSets, snapshot.pointClouds,
                                          snapshot.decals, snapshot.explodeViews, snapshot.constructionSets,
                                          snapshot.simulationStudies, simulationProblems, snapshot.assemblyPositions,
                                          shownFields(snapshot.sketchBlocks,
                                                      {QStringLiteral("name"), QStringLiteral("instances")}),
                                          shownFields(snapshot.displayStates, {QStringLiteral("name")})})
                     .toJson(QJsonDocument::Compact);
  // The Build mounts (mitcad#4578): a dissolved mount changes only its
  // record, and its timeline cell goes.
  if (!snapshot.buildMounts.isEmpty()) {
    snapshot.key += QJsonDocument(snapshot.buildMounts).toJson(QJsonDocument::Compact);
  }
  // The design's purchased items (mitcad#5005): a row added, edited or
  // removed, or a quantity a parameter changes, is a new Browser.
  try {
    snapshot.purchasedItems = model.queryObject({{QStringLiteral("query"), QStringLiteral("purchased_items")}})
                                  .value(QStringLiteral("items"))
                                  .toArray();
  } catch (const std::exception&) {
  }
  if (!snapshot.purchasedItems.isEmpty()) {
    snapshot.key += QJsonDocument(snapshot.purchasedItems).toJson(QJsonDocument::Compact);
  }
  // The values Show When conditions use (mitcad#863): a parameter changed
  // without changing what is shown still changes the light bulbs' tooltips.
  snapshot.conditionValues = conditionValuesOf(model, bodies, components);
  if (!snapshot.conditionValues.isEmpty()) {
    QJsonObject values;
    for (auto it = snapshot.conditionValues.cbegin(); it != snapshot.conditionValues.cend(); ++it) {
      values.insert(it.key(), it.value());
    }
    snapshot.key += QJsonDocument(values).toJson(QJsonDocument::Compact);
  }

  snapshot.marker = timeline.value(QStringLiteral("marker")).toInt();
  for (const QJsonValue& value : timeline.value(QStringLiteral("groups")).toArray()) {
    const QJsonObject group = value.toObject();
    snapshot.groups.append({group.value(QStringLiteral("name")).toString(),
                            group.value(QStringLiteral("features")).toVariant().toStringList(),
                            group.value(QStringLiteral("folded")).toBool()});
  }
  const QJsonArray features = timeline.value(QStringLiteral("features")).toArray();
  for (int i = 0; i < features.size(); ++i) {
    const QJsonObject f = features[i].toObject();
    Feature feature;
    feature.uid = text(f, "uid");
    feature.name = text(f, "name");
    feature.type = text(f, "type");
    feature.status = text(f, "status");
    feature.importNote = text(f, "import");
    // Its level and notices (mitcad#1040): the error of a failed feature,
    // else its import note and its warnings, as one message.
    feature.level = text(f, "level");
    feature.error = modelMessage(text(f, "error"));
    // Not its remarks (mitcad#1914): what its panel points out while it is
    // open, accepted with the feature, so they mark nothing: neither its
    // message nor its places take them.
    const QStringList remarks = f.value(QStringLiteral("remarks")).toVariant().toStringList();
    QJsonArray notices;
    for (const QJsonValue& value : f.value(QStringLiteral("notices")).toArray()) {
      const QJsonObject notice = value.toObject();
      if (notice.value(QStringLiteral("level")).toString() == QStringLiteral("info") &&
          remarks.contains(notice.value(QStringLiteral("message")).toString())) {
        continue;
      }
      notices.append(value);
    }
    // The places its notices name, painted while the pointer is over it
    // (mitcad#1327), and a failure's error in plain words, as its notice
    // gives it (the model's `error` keeps the topological names).
    feature.places = noticePlaces(notices);
    if (!feature.error.isEmpty()) {
      for (const QJsonValue& value : notices) {
        const QJsonObject notice = value.toObject();
        if (notice.value(QStringLiteral("level")).toString() == QStringLiteral("error")) {
          feature.error = modelMessage(notice.value(QStringLiteral("message")).toString());
          break;
        }
      }
    }
    if (feature.error.isEmpty() && !notices.isEmpty()) {
      QStringList notes;
      QStringList others;
      for (const QJsonValue& value : notices) {
        const QJsonObject notice = value.toObject();
        const QString message = modelMessage(notice.value(QStringLiteral("message")).toString());
        (notice.value(QStringLiteral("level")).toString() == QStringLiteral("info") ? notes : others) << message;
      }
      feature.error = (notes + others).join(QStringLiteral("; "));
    }
    feature.component = f.value(QStringLiteral("component")).toString(kRoot);
    feature.madeComponent = f.value(QStringLiteral("made_component")).toString();
    feature.suppressed = f.value(QStringLiteral("suppressed")).toBool();
    feature.dof = f.value(QStringLiteral("dof")).toInt(-1);
    feature.index = i;
    feature.visible = f.value(QStringLiteral("visible")).toBool(true);
    feature.visibleSet = f.value(QStringLiteral("visible_set")).toBool();
    feature.sketches = f.value(QStringLiteral("sketches")).toVariant().toStringList();
    // The condition it is suppressed under (mitcad#800, mitcad#809).
    feature.suppressedWhen = text(f, "suppressed_when");
    // Warnings Auto Fix can fix (mitcad#1223).
    feature.autoFix = f.value(QStringLiteral("auto_fix")).toInt();
    feature.autoFixChoices = f.value(QStringLiteral("auto_fix_choices")).toArray();
    // Linked projections Project Again repairs (mitcad#1303).
    feature.projectAgain = f.value(QStringLiteral("project_again")).toInt();
    // Whole earlier sketches it projects, linked (mitcad#4678).
    feature.sketchProjections = f.value(QStringLiteral("sketch_projections")).toInt();
    // Infill Zones (mitcad#6068).
    const QJsonObject infill = f.value(QStringLiteral("infill_zones")).toObject();
    feature.infillBody = infill.value(QStringLiteral("body")).toString();
    for (const QJsonValue& density : infill.value(QStringLiteral("densities")).toArray()) {
      feature.infillDensities.append(density.toDouble());
    }
    // A reference's link to its sources (mitcad#3200).
    feature.sourceLink = text(f, "source_link");
    // Its warning acknowledged (mitcad#1935).
    feature.acknowledged = f.value(QStringLiteral("acknowledged")).toBool();
    // A curve feature, as the model marks it (mitcad#5358).
    feature.curveFeature = f.value(QStringLiteral("curve_feature")).toBool();
    // A linked point or hole of a mount whose holes are out of date
    // (mitcad#4374): the mounted component and the model's words.
    if (const auto stale = snapshot.staleMountFeatures.constFind(feature.uid);
        stale != snapshot.staleMountFeatures.cend()) {
      feature.staleMountComponent = stale.value();
      feature.staleMount = snapshot.staleMounts.value(stale.value());
    }
    // Its references to other components' geometry (mitcad#3288).
    for (const QJsonValue& value : f.value(QStringLiteral("geometry_links")).toArray()) {
      const QJsonObject link = value.toObject();
      feature.geometryLinks.append({text(link, "feature"), text(link, "source"), text(link, "target"),
                                    text(link, "body")});
    }
    // Where a sketch of a component was made (mitcad#4478).
    feature.place = text(f, "place");
    // A joint origin's light bulb is construction geometry's (mitcad#55).
    if (feature.isAnySketch() || feature.isConstruction() || feature.type == QStringLiteral("joint_origin")) {
      snapshot.featureShown.insert(feature.uid, feature.visible);
    }
    snapshot.featureIndex.insert(feature.uid, snapshot.features.size());
    snapshot.features.append(feature);
  }

  snapshot.activeComponent = components.value(QStringLiteral("active")).toString(kRoot);
  snapshot.designPreset = components.value(QStringLiteral("design_preset")).toString();
  for (const QJsonValue& value : components.value(QStringLiteral("components")).toArray()) {
    const QJsonObject c = value.toObject();
    Component component;
    component.uid = text(c, "uid");
    component.name = text(c, "name");
    // Named by a text formula (mitcad#3861).
    const QJsonObject componentFormula = c.value(QStringLiteral("name_formula")).toObject();
    component.nameFormula = componentFormula.value(QStringLiteral("formula")).toString();
    component.nameProblem = modelMessage(componentFormula.value(QStringLiteral("problem")).toString());
    component.linked = c.value(QStringLiteral("link")).isString();
    component.link = c.value(QStringLiteral("link")).toString();
    component.library = c.value(QStringLiteral("library")).isObject();
    component.hasOptions = c.value(QStringLiteral("has_options")).toBool(); // mitcad#2865
    component.envelope = c.value(QStringLiteral("envelope")).toDouble();
    component.linkTree = c.value(QStringLiteral("link_tree")).toBool();
    component.linkedIn = c.value(QStringLiteral("linked_in")).toString();
    // Linked with its components in a row (mitcad#2695).
    if (const QJsonValue options = c.value(QStringLiteral("link_options")); options.isObject()) {
      const QJsonObject linkOptions = options.toObject();
      component.linkOptions = true;
      component.linkConfig = linkOptions.value(QStringLiteral("config")).toString();
      component.linkRow = linkOptions.value(QStringLiteral("row")).toString();
      component.linkClosed = linkOptions.value(QStringLiteral("closed")).toBool();
      component.linkError = linkOptions.value(QStringLiteral("error")).toString();
    }
    // Its values kept per occurrence and its variants (mitcad#2691).
    const QJsonObject perOccurrence = c.value(QStringLiteral("per_occurrence")).toObject();
    for (auto it = perOccurrence.constBegin(); it != perOccurrence.constEnd(); ++it) {
      component.perOccurrence.append(qMakePair(it.key(), it.value().toString()));
    }
    if (const QJsonValue variants = c.value(QStringLiteral("variants")); variants.isObject()) {
      const QJsonObject family = variants.toObject();
      const QJsonArray members = family.value(QStringLiteral("components")).toArray();
      if (!members.isEmpty()) {
        component.variantsOf = members.first().toString();
        component.variantsName = family.value(QStringLiteral("name")).toString();
      }
    }
    component.missingFile = c.value(QStringLiteral("missing_file")).toString();
    component.board = c.value(QStringLiteral("board")).isObject();
    // Its chosen colour (mitcad#3134); none: the automatic one.
    component.color = c.value(QStringLiteral("color")).toInt(-1);
    // Its design policy, the Browser's badge (mitcad#4042).
    if (const QJsonValue policy = c.value(QStringLiteral("policy")); policy.isObject()) {
      const QJsonObject settings = policy.toObject();
      component.policyKnown = true;
      component.policyPreset = settings.value(QStringLiteral("preset")).toString();
      component.policyMovement = settings.value(QStringLiteral("movement")).toString(QStringLiteral("free"));
      static const char* const kSettings[] = {"sketches",
                                              "features",
                                              "components",
                                              "attach_to_others",
                                              "attachments_from_others",
                                              "first_sketch_attaches",
                                              "first_sketch_attachments_from_others",
                                              "reference_others",
                                              "references_from_others"};
      for (const char* key : kSettings) {
        if (!settings.value(QLatin1String(key)).toBool(true)) {
          component.policyOff << QLatin1String(key);
        }
      }
    }
    for (const QJsonValue& body : c.value(QStringLiteral("bodies")).toArray()) {
      component.bodies << body.toString();
    }
    snapshot.components.append(component);
  }
  snapshot.occurrences = occurrencesOf(components.value(QStringLiteral("occurrences")).toArray());
  setPaths(snapshot.occurrences, QString());

  for (const QJsonValue& value : bodies) {
    const QJsonObject b = value.toObject();
    Body body;
    body.uid = text(b, "uid");
    body.name = text(b, "name");
    // Named by a text formula (mitcad#3861).
    const QJsonObject bodyFormula = b.value(QStringLiteral("name_formula")).toObject();
    body.nameFormula = bodyFormula.value(QStringLiteral("formula")).toString();
    body.nameProblem = modelMessage(bodyFormula.value(QStringLiteral("problem")).toString());
    body.component = b.value(QStringLiteral("component")).toString(kRoot);
    body.visible = b.value(QStringLiteral("visible")).toBool(true);
    body.transparent = b.value(QStringLiteral("transparent")).toBool();
    body.mesh = b.value(QStringLiteral("mesh")).toBool();
    body.kind = b.value(QStringLiteral("kind")).toString(); // mitcad#4534
    body.folder = b.value(QStringLiteral("folder")).toString(); // mitcad#1802
    body.lastFeature = b.value(QStringLiteral("last_feature")).toString(); // mitcad#1704
    // The print bed face (mitcad#731).
    const QJsonObject bed = b.value(QStringLiteral("print_bed_face")).toObject();
    body.printBedFace = bed.value(QStringLiteral("face")).toString();
    for (const QJsonValue& face : bed.value(QStringLiteral("faces")).toArray()) {
      body.printBedFaces << face.toString();
    }
    body.printBedError = modelMessage(bed.value(QStringLiteral("error")).toString());
    // The print orientation as a direction (mitcad#2910).
    const QJsonObject orientation = b.value(QStringLiteral("print_orientation")).toObject();
    const QJsonArray down = orientation.value(QStringLiteral("down")).toArray();
    if (down.size() == 3) {
      body.printDown = {down.at(0).toDouble(), down.at(1).toDouble(), down.at(2).toDouble()};
      body.printBedError = modelMessage(orientation.value(QStringLiteral("error")).toString());
    }
    // The print appearance (mitcad#6169).
    body.printDepth =
        b.value(QStringLiteral("print_appearance")).toObject().value(QStringLiteral("depth")).toDouble();
    // A grain direction of its own (mitcad#4366).
    body.ownGrain = b.value(QStringLiteral("grain_own")).toBool();
    // Bindings (mitcad#800, mitcad#809).
    body.appearanceExpr = text(b, "appearance_expr");
    body.materialExpr = text(b, "material_expr");
    body.visibleWhen = text(b, "visible_when");
    body.faceAppearanceExprs = b.value(QStringLiteral("face_appearance_exprs")).toObject();
    for (const QJsonValue& warning : b.value(QStringLiteral("warnings")).toArray()) {
      body.warnings << modelMessage(warning.toString());
    }
    snapshot.bodies.insert(body.uid, body);
  }
  return snapshot;
}

const DocumentSnapshot::Feature* DocumentSnapshot::feature(const QString& uid) const {
  const auto found = featureIndex.constFind(uid);
  if (found != featureIndex.cend() && *found < features.size() && features.at(*found).uid == uid) {
    return &features.at(*found);
  }
  // Every feature indexed (as read() makes the snapshot): not there.
  if (featureIndex.size() == features.size()) {
    return nullptr;
  }
  // Features added otherwise (a test's snapshot), looked for one by one.
  for (const Feature& feature : features) {
    if (feature.uid == uid) {
      return &feature;
    }
  }
  return nullptr;
}

namespace {

// An occurrence path in another one or that one itself ("O1/O4" in "O1").
bool inOccurrence(const QString& path, const QString& outer) {
  return !outer.isEmpty() && (path == outer || path.startsWith(outer + QLatin1Char('/')));
}

} // namespace

bool DocumentSnapshot::isolationShows(const Selection& isolation, const QString& body, const QString& occurrence) {
  if (isolation.isEmpty()) {
    return true;
  }
  return std::any_of(isolation.begin(), isolation.end(), [&](const SelectionItem& item) {
    if (item.kind == SelectKind::Body) {
      return item.owner == body && item.occurrence == occurrence;
    }
    return item.kind == SelectKind::Component && inOccurrence(occurrence, item.occurrence);
  });
}

bool DocumentSnapshot::isolationReaches(const Selection& isolation, const QString& occurrence) {
  if (isolation.isEmpty()) {
    return true;
  }
  return std::any_of(isolation.begin(), isolation.end(), [&](const SelectionItem& item) {
    if (item.kind != SelectKind::Body && item.kind != SelectKind::Component) {
      return false;
    }
    return inOccurrence(item.occurrence, occurrence) ||
           (item.kind == SelectKind::Component && inOccurrence(occurrence, item.occurrence));
  });
}

bool DocumentSnapshot::isolationTargets(const Selection& isolation, const QString& occurrence) {
  if (occurrence.isEmpty()) {
    return false;
  }
  return std::any_of(isolation.begin(), isolation.end(), [&](const SelectionItem& item) {
    return item.kind == SelectKind::Component && item.occurrence == occurrence;
  });
}

bool DocumentSnapshot::isolationTargetsBody(const Selection& isolation, const QString& body,
                                            const QString& occurrence) {
  if (body.isEmpty()) {
    return false;
  }
  return std::any_of(isolation.begin(), isolation.end(), [&](const SelectionItem& item) {
    return item.kind == SelectKind::Body && item.owner == body && item.occurrence == occurrence;
  });
}

bool DocumentSnapshot::unselectableHas(const Selection& unselectable, const QString& owner,
                                       const QString& occurrence) {
  return std::any_of(unselectable.begin(), unselectable.end(), [&](const SelectionItem& item) {
    return item.kind != SelectKind::Component && item.owner == owner && item.occurrence == occurrence;
  });
}

bool DocumentSnapshot::unselectableOccurrence(const Selection& unselectable, const QString& occurrence) {
  return !occurrence.isEmpty() &&
         std::any_of(unselectable.begin(), unselectable.end(), [&](const SelectionItem& item) {
           return item.kind == SelectKind::Component && item.occurrence == occurrence;
         });
}

bool DocumentSnapshot::unselectableInside(const Selection& unselectable, const QString& occurrence) {
  if (occurrence.isEmpty()) {
    return false;
  }
  const QString nested = occurrence + QLatin1Char('/');
  return std::any_of(unselectable.begin(), unselectable.end(), [&](const SelectionItem& item) {
    return item.occurrence == occurrence || item.occurrence.startsWith(nested);
  });
}

int DocumentSnapshot::markerSlots(const Selection& isolation, const Selection& unselectable) {
  if (isolation.isEmpty() && unselectable.isEmpty()) {
    return 0;
  }
  const bool both = std::any_of(isolation.begin(), isolation.end(), [&](const SelectionItem& item) {
    if (item.kind == SelectKind::Body) {
      return unselectableHas(unselectable, item.owner, item.occurrence);
    }
    // A component's row is marked while anything inside it is out
    // (mitcad#5140).
    return item.kind == SelectKind::Component && unselectableInside(unselectable, item.occurrence);
  });
  return both ? 2 : 1;
}

QString DocumentSnapshot::folderKey(Folder folder) {
  switch (folder) {
  case Folder::Bodies:
    return QStringLiteral("bodies");
  case Folder::Sketches:
    return QStringLiteral("sketches");
  case Folder::Construction:
    return QStringLiteral("construction");
  case Folder::Annotations:
    return QStringLiteral("annotations");
  case Folder::Origins:
    return QStringLiteral("origins");
  case Folder::Joints:
    return QStringLiteral("joints");
  }
  return QString();
}

QStringList DocumentSnapshot::viewKinds(const QString& kind) {
  if (kind == QStringLiteral("construction")) {
    return {QStringLiteral("planes"), QStringLiteral("axes"), QStringLiteral("points"), QStringLiteral("curves")};
  }
  if (kind == QStringLiteral("sketches")) {
    return {QStringLiteral("planar_sketches"), QStringLiteral("sketches_3d")};
  }
  return {kind};
}

bool DocumentSnapshot::kindShownAt(const QString& kind, const QString& occurrence) const {
  const QStringList kinds = viewKinds(kind);
  for (const QString& one : kinds) {
    bool hidden = hiddenKinds.contains(one);
    for (auto scope = scopedKinds.begin(); !hidden && scope != scopedKinds.end(); ++scope) {
      hidden = (occurrence == scope.key() || occurrence.startsWith(scope.key() + QLatin1Char('/'))) &&
               scope.value().contains(one);
    }
    if (!hidden) {
      return true;
    }
  }
  return false;
}

bool DocumentSnapshot::kindHiddenAbove(const QString& kind, const QString& occurrence) const {
  const QStringList kinds = viewKinds(kind);
  for (const QString& one : kinds) {
    bool hidden = hiddenKinds.contains(one);
    for (auto scope = scopedKinds.begin(); !hidden && scope != scopedKinds.end(); ++scope) {
      hidden = occurrence.startsWith(scope.key() + QLatin1Char('/')) && scope.value().contains(one);
    }
    if (!hidden) {
      return false;
    }
  }
  return true;
}

QString DocumentSnapshot::viewKindOf(const Feature& feature) {
  if (feature.isSketch()) {
    return QStringLiteral("planar_sketches");
  }
  if (feature.isSpatialSketch()) {
    return QStringLiteral("sketches_3d");
  }
  if (feature.type == QStringLiteral("construction_plane")) {
    return QStringLiteral("planes");
  }
  if (feature.type == QStringLiteral("construction_axis") || feature.type == QStringLiteral("coordinate_system")) {
    return QStringLiteral("axes");
  }
  if (feature.type == QStringLiteral("construction_point")) {
    return QStringLiteral("points");
  }
  if (feature.makesCurve()) {
    return QStringLiteral("curves");
  }
  if (feature.type == QStringLiteral("joint_origin")) {
    return QStringLiteral("origins");
  }
  return QString();
}

bool DocumentSnapshot::kindHidden(const Feature& feature, const QString& occurrence) const {
  if (kindHidden(feature)) {
    return true;
  }
  const QString kind = viewKindOf(feature);
  return !kind.isEmpty() && !occurrence.isEmpty() && !kindShownAt(kind, occurrence);
}

bool DocumentSnapshot::kindHidden(const Feature& feature) const {
  // The component's folder hidden by its eye too (mitcad#1771); each kind
  // of View › Show apart since mitcad#5530.
  const QString kind = viewKindOf(feature);
  if (feature.isAnySketch()) {
    return hiddenKinds.contains(kind) || !folderShown(feature.component, Folder::Sketches);
  }
  if (feature.isConstruction()) {
    // A construction feature of another type (none yet) with Construction.
    const bool hidden = kind.isEmpty() ? !showConstruction : hiddenKinds.contains(kind);
    return hidden || !folderShown(feature.component, Folder::Construction);
  }
  // A component's origins hidden for it alone (mitcad#3997): its joint
  // origins (a library component's mount frames) are neither drawn nor
  // picked; placing by them and Joint's browser rows still work.
  return feature.type == QStringLiteral("joint_origin") &&
         (!showOrigins || !folderShown(feature.component, Folder::Origins));
}

bool DocumentSnapshot::kindHidden(const QString& uid) const {
  const Feature* found = feature(uid);
  return found != nullptr && kindHidden(*found);
}

QStringList DocumentSnapshot::conditionParts(const QString& condition) const {
  QStringList parts;
  if (conditionValues.isEmpty()) {
    return parts;
  }
  // The names outside the condition's text literals ('Yes', 'It''s').
  static const QRegularExpression literal(QStringLiteral("'(?:[^']|'')*'"));
  static const QRegularExpression name(QStringLiteral("[\\p{L}_][\\p{L}\\p{N}_]*"));
  QString names = condition;
  names.replace(literal, QStringLiteral(" "));
  QStringList seen;
  for (auto it = name.globalMatch(names); it.hasNext();) {
    const QString found = it.next().captured(0);
    if (!seen.contains(found) && conditionValues.contains(found)) {
      seen << found;
      parts << QStringLiteral("%1 is %2").arg(found, conditionValues.value(found));
    }
  }
  return parts;
}

const DocumentSnapshot::Component* DocumentSnapshot::component(const QString& uid) const {
  for (const Component& component : components) {
    if (component.uid == uid) {
      return &component;
    }
  }
  return nullptr;
}

QString DocumentSnapshot::componentName(const QString& uid) const {
  const Component* found = component(uid);
  return found != nullptr ? shownComponentName(found->uid, found->name) : uid;
}

QString shownComponentName(const QString& uid, const QString& name) {
  // The model's default (ROOT_NAME, core/model/src/assembly.rs); a root
  // the user or an import named otherwise keeps its name.
  if (uid == kRoot && name == QLatin1String("Root")) {
    return QCoreApplication::translate("mitcad::BrowserPanel", "Root");
  }
  return name;
}

QString DocumentSnapshot::firstOccurrence(const QString& component) const {
  if (component == kRoot) {
    return QString();
  }
  // A shown one first (mitcad#1194): an imported component whose first
  // occurrence is in a hidden assembly, and shown at another place, is
  // drawn, picked and its sketches edited where the view shows it.
  const QString shown = findOccurrence(occurrences, component, true);
  return shown.isEmpty() ? findOccurrence(occurrences, component, false) : shown;
}

bool DocumentSnapshot::isOccurrenceShown(const QString& path) const {
  const QVector<Occurrence>* level = &occurrences;
  for (const QString& uid : path.split(QLatin1Char('/'), Qt::SkipEmptyParts)) {
    const Occurrence* found = nullptr;
    for (const Occurrence& occurrence : *level) {
      if (occurrence.uid == uid) {
        found = &occurrence;
      }
    }
    if (found == nullptr || !found->visible) {
      return false;
    }
    level = &found->children;
  }
  return true;
}

QString DocumentSnapshot::occurrenceComponent(const QString& path) const {
  QString reached = kRoot;
  const QVector<Occurrence>* level = &occurrences;
  for (const QString& uid : path.split(QLatin1Char('/'), Qt::SkipEmptyParts)) {
    const auto found = std::find_if(level->begin(), level->end(),
                                    [&uid](const Occurrence& occurrence) { return occurrence.uid == uid; });
    if (found == level->end()) {
      return QString();
    }
    reached = found->component;
    level = &found->children;
  }
  return reached;
}

QVector<const DocumentSnapshot::Feature*> DocumentSnapshot::failures() const {
  QVector<const Feature*> failed;
  for (const Feature& feature : features) {
    if (feature.status == QStringLiteral("error")) {
      failed.append(&feature);
    }
  }
  return failed;
}

QVector<const DocumentSnapshot::Feature*> DocumentSnapshot::warnings() const {
  // Those built with warnings; an import note alone is information
  // (mitcad#1040) and no longer counts.
  // An acknowledged one is not counted (mitcad#1935).
  QVector<const Feature*> warned;
  for (const Feature& feature : features) {
    if (feature.warned()) {
      warned.append(&feature);
    }
  }
  return warned;
}

QVector<const DocumentSnapshot::Feature*> DocumentSnapshot::acknowledgedWarnings() const {
  QVector<const Feature*> seen;
  for (const Feature& feature : features) {
    if (feature.warningAcknowledged()) {
      seen.append(&feature);
    }
  }
  return seen;
}

QJsonObject DocumentSnapshot::shownAnalysis() const {
  for (const QJsonValue& value : analyses) {
    if (value.toObject().value(QStringLiteral("visible")).toBool()) {
      return value.toObject();
    }
  }
  return QJsonObject();
}

QJsonObject DocumentSnapshot::motionStudy(const QString& name) const {
  for (const QJsonValue& value : motionStudies) {
    if (value.toObject().value(QStringLiteral("name")).toString() == name) {
      return value.toObject();
    }
  }
  return QJsonObject();
}

QJsonObject DocumentSnapshot::contactSet(const QString& name) const {
  for (const QJsonValue& value : contactSets) {
    if (value.toObject().value(QStringLiteral("name")).toString() == name) {
      return value.toObject();
    }
  }
  return QJsonObject();
}

QHash<QString, QStringList> DocumentSnapshot::bodiesByFeature() const {
  QStringList uids = bodies.keys();
  uids.sort();
  QHash<QString, QStringList> made;
  for (const QString& uid : std::as_const(uids)) {
    const QString last = bodies.constFind(uid)->lastFeature;
    // The feature that made it: its uid before ".b" (F4 of F4.b0).
    const qsizetype dot = uid.indexOf(QStringLiteral(".b"));
    const QString maker = dot > 0 ? uid.left(dot) : QString();
    if (!maker.isEmpty()) {
      made[maker].append(uid);
    }
    if (!last.isEmpty() && last != maker) {
      made[last].append(uid);
    }
  }
  return made;
}

QJsonObject DocumentSnapshot::analysis(const QString& name) const {
  for (const QJsonValue& value : analyses) {
    if (value.toObject().value(QStringLiteral("name")).toString() == name) {
      return value.toObject();
    }
  }
  return QJsonObject();
}

QJsonObject DocumentSnapshot::imageReference(const QString& name) const {
  for (const QJsonValue& value : imageReferences) {
    if (value.toObject().value(QStringLiteral("name")).toString() == name) {
      return value.toObject();
    }
  }
  return QJsonObject();
}

QJsonObject DocumentSnapshot::decal(const QString& name) const {
  for (const QJsonValue& value : decals) {
    if (value.toObject().value(QStringLiteral("name")).toString() == name) {
      return value.toObject();
    }
  }
  return QJsonObject();
}

QJsonObject DocumentSnapshot::simulationStudy(const QString& name) const {
  for (const QJsonValue& value : simulationStudies) {
    if (value.toObject().value(QStringLiteral("name")).toString() == name) {
      return value.toObject();
    }
  }
  return QJsonObject();
}

QJsonObject DocumentSnapshot::camSetup(int id) const {
  for (const QJsonValue& value : camSetups) {
    if (value.toObject().value(QStringLiteral("id")).toInt() == id) {
      return value.toObject();
    }
  }
  return QJsonObject();
}

QJsonObject DocumentSnapshot::camOperation(int id, QJsonObject* setup) const {
  for (const QJsonValue& value : camSetups) {
    for (const QJsonValue& operation : value.toObject().value(QStringLiteral("operations")).toArray()) {
      if (operation.toObject().value(QStringLiteral("id")).toInt() == id) {
        if (setup != nullptr) {
          *setup = value.toObject();
        }
        return operation.toObject();
      }
    }
  }
  return QJsonObject();
}

QJsonObject DocumentSnapshot::measurement(const QString& name) const {
  for (const QJsonValue& value : measurements) {
    if (value.toObject().value(QStringLiteral("name")).toString() == name) {
      return value.toObject();
    }
  }
  return QJsonObject();
}

QJsonArray DocumentSnapshot::drawingsOf(const QString& component) const {
  QJsonArray out;
  for (const QJsonValue& value : drawings) {
    if (value.toObject().value(QStringLiteral("component")).toString() == component) {
      out.append(value);
    }
  }
  return out;
}

QJsonArray DocumentSnapshot::explodeViewsOf(const QString& component) const {
  QJsonArray out;
  for (const QJsonValue& value : explodeViews) {
    if (value.toObject().value(QStringLiteral("component")).toString() == component) {
      out.append(value);
    }
  }
  return out;
}

QJsonArray DocumentSnapshot::constructionSetsOf(const QString& component) const {
  QJsonArray out;
  for (const QJsonValue& value : constructionSets) {
    if (value.toObject().value(QStringLiteral("component")).toString() == component) {
      out.append(value);
    }
  }
  return out;
}

QString DocumentSnapshot::constructionSetOf(const QString& component, const QString& item) const {
  for (const QJsonValue& value : constructionSets) {
    const QJsonObject set = value.toObject();
    if (set.value(QStringLiteral("component")).toString() != component) {
      continue;
    }
    for (const QJsonValue& member : set.value(QStringLiteral("members")).toArray()) {
      const QJsonObject m = member.toObject();
      if (m.value(QStringLiteral("feature")).toString() == item || m.value(QStringLiteral("body")).toString() == item) {
        return set.value(QStringLiteral("name")).toString();
      }
    }
  }
  return QString();
}

QString DocumentSnapshot::activeConstructionSet() const {
  for (const QJsonValue& value : constructionSets) {
    const QJsonObject set = value.toObject();
    if (set.value(QStringLiteral("active")).toBool()) {
      return set.value(QStringLiteral("name")).toString();
    }
  }
  return QString();
}

QJsonObject DocumentSnapshot::explodeView(const QString& name) const {
  for (const QJsonValue& value : explodeViews) {
    if (value.toObject().value(QStringLiteral("name")).toString() == name) {
      return value.toObject();
    }
  }
  return QJsonObject();
}

QJsonObject DocumentSnapshot::joint(const QString& uid) const {
  for (const QJsonValue& value : joints.value(QStringLiteral("joints")).toArray()) {
    if (value.toObject().value(QStringLiteral("uid")).toString() == uid) {
      return value.toObject();
    }
  }
  // A constraint set (mitcad#148) as a joint of the kind "constraint", with
  // its first row's sides.
  for (const QJsonValue& value : joints.value(QStringLiteral("constraints")).toArray()) {
    QJsonObject set = value.toObject();
    if (set.value(QStringLiteral("uid")).toString() == uid) {
      const QJsonObject row = set.value(QStringLiteral("rows")).toArray().first().toObject();
      set.insert(QStringLiteral("kind"), QStringLiteral("constraint"));
      set.insert(QStringLiteral("a"), row.value(QStringLiteral("a")));
      set.insert(QStringLiteral("b"), row.value(QStringLiteral("b")));
      return set;
    }
  }
  return QJsonObject();
}

QJsonObject DocumentSnapshot::jointDof(const QString& component) const {
  for (const QJsonValue& value : joints.value(QStringLiteral("dof")).toArray()) {
    if (value.toObject().value(QStringLiteral("component")).toString() == component) {
      return value.toObject();
    }
  }
  return QJsonObject();
}

int DocumentSnapshot::occurrenceDof(const QString& uid) const {
  for (const QJsonValue& value : joints.value(QStringLiteral("dof")).toArray()) {
    for (const QJsonValue& unit : value.toObject().value(QStringLiteral("units")).toArray()) {
      if (unit.toObject().value(QStringLiteral("occurrences")).toArray().contains(uid)) {
        return unit.toObject().value(QStringLiteral("dof")).toInt();
      }
    }
  }
  return -1;
}

QJsonObject DocumentSnapshot::sheet(const QString& body) const {
  for (const QJsonValue& value : sheets) {
    if (value.toObject().value(QStringLiteral("body")).toString() == body) {
      return value.toObject();
    }
  }
  return {};
}

QString DocumentSnapshot::boardShape(const QString& body) const {
  for (const QJsonValue& value : boardStates) {
    if (value.toObject().value(QStringLiteral("body")).toString() == body) {
      return value.toObject().value(QStringLiteral("shape")).toString();
    }
  }
  return {};
}

QString featureIcon(const QString& type) {
  static const QHash<QString, QString> icons = {
      // A sketch feature's violet sheet (mitcad#2785), its own asset apart
      // from the Create Sketch command's pencil (mitcad#2869).
      {QStringLiteral("sketch"), QStringLiteral("sketch-feature")},
      // A 3D sketch (mitcad#1524), its own icon since a 2D sketch turns into
      // one in place (mitcad#1544).
      {QStringLiteral("spatial_sketch"), QStringLiteral("sketch-3d-feature")},
      {QStringLiteral("extrude"), QStringLiteral("extrude")},
      {QStringLiteral("revolve"), QStringLiteral("revolve")},
      {QStringLiteral("fillet"), QStringLiteral("fillet")},
      {QStringLiteral("chamfer"), QStringLiteral("chamfer")},
      {QStringLiteral("hole"), QStringLiteral("hole")},
      {QStringLiteral("thread"), QStringLiteral("thread")},
      {QStringLiteral("shell"), QStringLiteral("shell")},
      {QStringLiteral("draft"), QStringLiteral("draft")},
      {QStringLiteral("offset_face"), QStringLiteral("press-pull")},
      {QStringLiteral("press_pull"), QStringLiteral("press-pull")},
      {QStringLiteral("delete_face"), QStringLiteral("delete")},
      {QStringLiteral("remove_body"), QStringLiteral("delete")},
      {QStringLiteral("replace_face"), QStringLiteral("replace-face")},
      {QStringLiteral("split_body"), QStringLiteral("split")},
      {QStringLiteral("split_face"), QStringLiteral("split-face")},
      {QStringLiteral("construction_plane"), QStringLiteral("offset-plane")},
      {QStringLiteral("construction_axis"), QStringLiteral("construction-axis")},
      {QStringLiteral("construction_point"), QStringLiteral("construction-point")},
      {QStringLiteral("intersection_curve"), QStringLiteral("sketch-intersect")},
      {QStringLiteral("coordinate_system"), QStringLiteral("coordinate-system")},
      {QStringLiteral("helix_curve"), QStringLiteral("helix")},
      {QStringLiteral("isoparametric_curve"), QStringLiteral("isoparametric-curve")},
      {QStringLiteral("blend_curve"), QStringLiteral("blend-curve")},
      {QStringLiteral("equation_curve"), QStringLiteral("equation-curve")},
      // Curve on Face and Offset Curve (mitcad#3532).
      {QStringLiteral("curve_on_face"), QStringLiteral("curve-on-face")},
      {QStringLiteral("offset_curve"), QStringLiteral("offset-curve")},
      // Composite Curve (mitcad#3866).
      {QStringLiteral("composite_curve"), QStringLiteral("composite-curve")},
      // Curve Through Points (mitcad#4130).
      {QStringLiteral("curve_through_points"), QStringLiteral("curve-through-points")},
      {QStringLiteral("reference_faces"), QStringLiteral("link")},
      {QStringLiteral("reference_edges"), QStringLiteral("link")},
      {QStringLiteral("base"), QStringLiteral("base-feature")},
      {QStringLiteral("rectangular_pattern"), QStringLiteral("rectangular-pattern")},
      {QStringLiteral("circular_pattern"), QStringLiteral("circular-pattern")},
      {QStringLiteral("path_pattern"), QStringLiteral("path-pattern")},
      {QStringLiteral("pattern_at_points"), QStringLiteral("pattern-at-points")},
      {QStringLiteral("mirror"), QStringLiteral("mirror")},
      {QStringLiteral("combine"), QStringLiteral("combine")},
      {QStringLiteral("move"), QStringLiteral("move")},
      {QStringLiteral("align"), QStringLiteral("align")},
      {QStringLiteral("scale"), QStringLiteral("scale")},
      {QStringLiteral("scale_pattern"), QStringLiteral("scale")},
      {QStringLiteral("box"), QStringLiteral("box")},
      {QStringLiteral("cylinder"), QStringLiteral("cylinder")},
      {QStringLiteral("sphere"), QStringLiteral("sphere")},
      {QStringLiteral("torus"), QStringLiteral("torus")},
      {QStringLiteral("sweep"), QStringLiteral("sweep")},
      {QStringLiteral("loft"), QStringLiteral("loft")},
      {QStringLiteral("pipe"), QStringLiteral("pipe")},
      {QStringLiteral("coil"), QStringLiteral("coil")},
      {QStringLiteral("rib"), QStringLiteral("rib")},
      {QStringLiteral("web"), QStringLiteral("web")},
      {QStringLiteral("component_from_bodies"), QStringLiteral("component")},
      {QStringLiteral("move_occurrence"), QStringLiteral("move")},
      {QStringLiteral("capture_position"), QStringLiteral("position")},
      {QStringLiteral("helix"), QStringLiteral("helix")},
      // Joints (mitcad#55).
      {QStringLiteral("joint"), QStringLiteral("joint")},
      {QStringLiteral("as_built_joint"), QStringLiteral("as-built-joint")},
      {QStringLiteral("joint_origin"), QStringLiteral("joint-origin")},
      {QStringLiteral("rigid_group"), QStringLiteral("rigid-group")},
      {QStringLiteral("pocket_insert"), QStringLiteral("slot")},
      // Assembly constraints (mitcad#148).
      {QStringLiteral("constraint_set"), QStringLiteral("constraint")},
      // Placeholders of imported items that did not come in (mitcad#170).
      {QStringLiteral("placeholder"), QStringLiteral("feature")},
      // Sheet metal (mitcad#206-mitcad#210).
      {QStringLiteral("sheet_rules"), QStringLiteral("sheet-rules")},
      {QStringLiteral("sheet_face"), QStringLiteral("sheet-face")},
      {QStringLiteral("sheet_flange"), QStringLiteral("sheet-flange")},
      {QStringLiteral("sheet_bend"), QStringLiteral("sheet-bend")},
      {QStringLiteral("sheet_fold"), QStringLiteral("sheet-fold")},
      {QStringLiteral("sheet_corner_round"), QStringLiteral("sheet-corner-round")},
      {QStringLiteral("sheet_corner_chamfer"), QStringLiteral("sheet-corner-chamfer")},
      {QStringLiteral("sheet_unfold"), QStringLiteral("sheet-unfold")},
      {QStringLiteral("sheet_refold"), QStringLiteral("sheet-refold")},
      {QStringLiteral("sheet_cut"), QStringLiteral("sheet-cut")},
      {QStringLiteral("sheet_corner_relief"), QStringLiteral("sheet-corner-relief")},
      {QStringLiteral("sheet_convert"), QStringLiteral("sheet-convert")},
      // Lofted Flange (mitcad#2512).
      {QStringLiteral("sheet_lofted_flange"), QStringLiteral("sheet-lofted-flange")},
      // Contour Roll (mitcad#3126).
      {QStringLiteral("sheet_contour_roll"), QStringLiteral("sheet-contour-roll")},
      // Motion links (mitcad#466).
      {QStringLiteral("motion_link"), QStringLiteral("motion-link")},
      // Emboss (mitcad#458).
      {QStringLiteral("emboss"), QStringLiteral("emboss")},
      // Surface modelling (mitcad#456, mitcad#455).
      {QStringLiteral("patch"), QStringLiteral("patch")},
      {QStringLiteral("stitch"), QStringLiteral("stitch")},
      {QStringLiteral("thicken"), QStringLiteral("thicken")},
      {QStringLiteral("offset_surface"), QStringLiteral("offset-surface")},
      {QStringLiteral("ruled_surface"), QStringLiteral("ruled-surface")},
      {QStringLiteral("extend_surface"), QStringLiteral("surface-extend")},
      {QStringLiteral("trim_surface"), QStringLiteral("surface-trim")},
      {QStringLiteral("untrim_surface"), QStringLiteral("surface-untrim")},
      {QStringLiteral("unstitch"), QStringLiteral("unstitch")},
      {QStringLiteral("flatten"), QStringLiteral("flatten")},
      {QStringLiteral("reverse_normal"), QStringLiteral("reverse-normal")},
      {QStringLiteral("blend_surface"), QStringLiteral("blend-surface")},
      {QStringLiteral("boundary_surface"), QStringLiteral("boundary-surface")},
      {QStringLiteral("match_surface"), QStringLiteral("match-surface")},
      {QStringLiteral("fair_surface"), QStringLiteral("fair-surface")},
      // Plastic part features (mitcad#459).
      {QStringLiteral("plastic_rule"), QStringLiteral("plastic")},
      {QStringLiteral("boss"), QStringLiteral("plastic")},
      {QStringLiteral("lip"), QStringLiteral("plastic")},
      {QStringLiteral("groove"), QStringLiteral("plastic")},
      {QStringLiteral("snap_fit"), QStringLiteral("plastic")},
      {QStringLiteral("rest"), QStringLiteral("plastic")},
      // Body transfers (mitcad#465).
      {QStringLiteral("body_transfer"), QStringLiteral("component")},
      // Dogbones (mitcad#1011).
      {QStringLiteral("dogbone"), QStringLiteral("dogbone")},
      // Kerf Cuts features (mitcad/Mitcad#964).
      {QStringLiteral("kerf_cuts"), QStringLiteral("kerf_cuts")},
      // Bend Board features.
      {QStringLiteral("bend_board"), QStringLiteral("bend_board")},
      // Flatten Board and Bend Again features.
      {QStringLiteral("flatten_board"), QStringLiteral("flatten_board")},
      {QStringLiteral("bend_again"), QStringLiteral("bend_again")},
      // Mortise and Tenon (mitcad#1012).
      {QStringLiteral("mortise_tenon"), QStringLiteral("mortise-tenon")},
      // Convert Mesh (mitcad#462, mitcad#1082).
      {QStringLiteral("mesh_convert"), QStringLiteral("convert-mesh")},
      // Envelopes (mitcad#1271, mitcad#1276).
      {QStringLiteral("envelope"), QStringLiteral("envelope")},
      // Forms (mitcad#1757).
      {QStringLiteral("form"), QStringLiteral("form")},
      // Fill Cavity (mitcad#1818).
      {QStringLiteral("fill_cavity"), QStringLiteral("fill-cavity")},
      // Flex (mitcad#1713): a wire, cable, hose or strip.
      {QStringLiteral("flex"), QStringLiteral("flex")},
      // Panelize (mitcad#2005).
      {QStringLiteral("panelize"), QStringLiteral("panelize")},
      // Boundary Fill (mitcad#457, its panel mitcad#2149).
      {QStringLiteral("boundary_fill"), QStringLiteral("boundary-fill")},
      // Cell Grid (mitcad#2238).
      {QStringLiteral("cell_grid"), QStringLiteral("cell-grid")},
      // Cone (mitcad#2239).
      {QStringLiteral("cone"), QStringLiteral("cone")},
      // Wood Joint (mitcad#2604).
      {QStringLiteral("wood_joint"), QStringLiteral("wood-joint")},
      // Bead (mitcad#2645).
      {QStringLiteral("sheet_bead"), QStringLiteral("sheet-bead")},
      // Extend (mitcad#3117).
      {QStringLiteral("sheet_extend"), QStringLiteral("sheet-extend")},
      // Split for the print bed (mitcad#2691).
      {QStringLiteral("split_for_bed"), QStringLiteral("split")},
      // Table Pattern (mitcad#2691).
      {QStringLiteral("table_pattern"), QStringLiteral("table-pattern")},
      // Shaft Spline (mitcad#2646).
      {QStringLiteral("shaft_spline"), QStringLiteral("gear")},
      // Midsurface (mitcad#2643).
      {QStringLiteral("midsurface"), QStringLiteral("midsurface")},
      // Weld (mitcad#2644).
      {QStringLiteral("weld"), QStringLiteral("weld")},
      // Punch (mitcad#3121).
      {QStringLiteral("sheet_punch"), QStringLiteral("sheet-punch")},
      // Contour Flange, on an edge and on its own (mitcad#3127).
      {QStringLiteral("sheet_contour_flange"), QStringLiteral("sheet-contour-flange")},
      {QStringLiteral("sheet_contour"), QStringLiteral("sheet-contour-flange")},
      // Corner Seam and Rip (mitcad#3123).
      {QStringLiteral("sheet_corner_seam"), QStringLiteral("sheet-corner-seam")},
      {QStringLiteral("sheet_rip"), QStringLiteral("sheet-rip")},
      // Split Body's Separate Pieces (mitcad#3208).
      {QStringLiteral("keep_pieces"), QStringLiteral("split")},
      // Router Edge (mitcad#2604, step 6).
      {QStringLiteral("router_edge"), QStringLiteral("router_edge")},
      // Print Regions (mitcad#3837).
      {QStringLiteral("print_regions"), QStringLiteral("print-regions")},
      // Knurl (mitcad#4614).
      {QStringLiteral("knurl"), QStringLiteral("knurl")},
      // Support Regions (mitcad#4406).
      {QStringLiteral("support_regions"), QStringLiteral("support-regions")},
      // Wrap Body (mitcad#5024).
      {QStringLiteral("wrap_body"), QStringLiteral("wrap-body")},
      // Tube (mitcad#5761).
      {QStringLiteral("tube"), QStringLiteral("tube")},
      // Flat Pack (mitcad#5940): the command's own drawing.
      {QStringLiteral("flat_pack"), QStringLiteral("cut-sheet")},
      // Thread Conversion (mitcad#5749).
      {QStringLiteral("thread_conversion"), QStringLiteral("thread")},
      // Infill Zones (mitcad#6068).
      {QStringLiteral("infill_zones"), QStringLiteral("infill-zones")},
  };
  return icons.value(type, QStringLiteral("feature"));
}

QJsonObject bodyVolumes(const CommandContext& model) {
  QJsonObject volumes;
  if (!volumesLogged()) {
    return volumes;
  }
  ScopedTiming timing("volumes");
  try {
    for (const QJsonValue& value : model.query({{QStringLiteral("query"), QStringLiteral("bodies")},
                                                {QStringLiteral("volumes"), true}})
                                       .toArray()) {
      const QJsonObject body = value.toObject();
      volumes.insert(body.value(QStringLiteral("uid")).toString(), body);
    }
  } catch (const std::exception&) {
    // Volumes are only logged.
  }
  return volumes;
}

void logVolumeChanges(const CommandContext& model, const QJsonObject& before) {
  if (!volumesLogged()) {
    return;
  }
  const QJsonObject after = bodyVolumes(model);
  const auto volume = [](const QJsonValue& body) {
    return body.toObject().value(QStringLiteral("volume")).toDouble();
  };
  const auto name = [](const QJsonValue& body) {
    return body.toObject().value(QStringLiteral("name")).toString();
  };
  for (auto it = after.begin(); it != after.end(); ++it) {
    const double now = volume(it.value());
    if (!before.contains(it.key())) {
      qDebug().noquote() << QStringLiteral("New body %1 (%2): volume %3 mm3")
                                .arg(name(it.value()), it.key())
                                .arg(now, 0, 'f', 3);
      continue;
    }
    const double was = volume(before.value(it.key()));
    if (std::abs(now - was) > 1e-9 * std::max(1.0, std::abs(was))) {
      qDebug().noquote() << QStringLiteral("Body %1 (%2): volume %3 -> %4 mm3")
                                .arg(name(it.value()), it.key())
                                .arg(was, 0, 'f', 3)
                                .arg(now, 0, 'f', 3);
    }
  }
  for (auto it = before.begin(); it != before.end(); ++it) {
    if (!after.contains(it.key())) {
      qDebug().noquote() << QStringLiteral("Removed body %1 (%2)").arg(name(it.value()), it.key());
    }
  }
}

} // namespace mitcad
