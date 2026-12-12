// SPDX-License-Identifier: MIT
// A guide step of the in-app tutorials (mitcad#2012): see GuideStep.hpp.
#include "GuideStep.hpp"

#include <algorithm>
#include <cmath>

#include <QJsonArray>
#include <QJsonValue>

namespace mitcad {
namespace {

constexpr int kMaxText = 400;

const QStringList& pickKindNames() {
  // Selection::kindName's ids of what a click in the view picks.
  static const QStringList names{
      QStringLiteral("face"),         QStringLiteral("edge"),         QStringLiteral("vertex"),
      QStringLiteral("body"),         QStringLiteral("profile"),      QStringLiteral("sketch_curve"),
      QStringLiteral("sketch_point"), QStringLiteral("plane"),        QStringLiteral("axis"),
      QStringLiteral("point"),        QStringLiteral("component"),    QStringLiteral("sketch"),
      QStringLiteral("feature")};
  return names;
}

// "face", ["face", "edge"] or true (any); false with the reason otherwise.
bool readKinds(const QJsonValue& value, const QString& where, QStringList* kinds, QString* error) {
  kinds->clear();
  if (value.isBool() && value.toBool()) {
    return true;
  }
  QJsonArray list;
  if (value.isString()) {
    list.append(value);
  } else if (value.isArray()) {
    list = value.toArray();
  } else {
    *error = QStringLiteral("%1 is true, a kind or a list of kinds").arg(where);
    return false;
  }
  for (const QJsonValue& entry : list) {
    const QString kind = entry.toString();
    if (!pickKindNames().contains(kind)) {
      *error = QStringLiteral("%1: \"%2\" is no kind of pick; the kinds are %3")
                   .arg(where, kind, pickKindNames().join(QStringLiteral(", ")));
      return false;
    }
    if (!kinds->contains(kind)) {
      kinds->append(kind);
    }
  }
  return true;
}

// The one key of `object` among `keys` that is there; empty with the
// reason when none or several are.
QString oneOf(const QJsonObject& object, const QStringList& keys, const QString& where, QString* error) {
  QStringList present;
  for (const QString& key : keys) {
    if (object.contains(key)) {
      present << key;
    }
  }
  if (present.size() != 1) {
    *error = QStringLiteral("%1 takes exactly one of %2").arg(where, keys.join(QStringLiteral(", ")));
    return QString();
  }
  return present.first();
}

// A done point (mitcad#2440): a place (guidePointPlaces()), a list of
// places or the coordinates [x, y]; false with the reason otherwise.
bool readPoint(const QJsonValue& value, GuideStep* step, QString* error) {
  const QString usage = QStringLiteral("The done point is a place, a list of places or the coordinates [x, y]; "
                                       "the places are %1")
                            .arg(guidePointPlaces().join(QStringLiteral(", ")));
  if (value.isArray()) {
    const QJsonArray pair = value.toArray();
    if (pair.size() == 2 && pair.at(0).isDouble() && pair.at(1).isDouble()) {
      step->pointAtGiven = true;
      step->pointAt = QPointF(pair.at(0).toDouble(), pair.at(1).toDouble());
      return true;
    }
  }
  QJsonArray list;
  if (value.isString()) {
    list.append(value);
  } else if (value.isArray()) {
    list = value.toArray();
  }
  if (list.isEmpty()) {
    *error = usage;
    return false;
  }
  for (const QJsonValue& entry : list) {
    const QString place = entry.toString();
    if (!guidePointPlaces().contains(place)) {
      *error = entry.isString() ? QStringLiteral("The done point: \"%1\" is no place; the places are %2")
                                      .arg(place, guidePointPlaces().join(QStringLiteral(", ")))
                                : usage;
      return false;
    }
    if (!step->pointPlaces.contains(place)) {
      step->pointPlaces.append(place);
    }
  }
  return true;
}

QString normalValue(const QString& text) {
  QString value;
  for (const QChar c : text.toLower()) {
    // Every space, a no-break space between a number and its unit too.
    if (!c.isSpace()) {
      value.append(c);
    }
  }
  if (value.endsWith(QLatin1String("mm"))) {
    value.chop(2);
  }
  return value;
}

// An entity's reference keys (mitcad#3254): the owner's, the names' by the
// kind they name, and the occurrence.
const QStringList& entityKeys() {
  static const QStringList keys{QStringLiteral("sketch"), QStringLiteral("curve"),  QStringLiteral("point"),
                                QStringLiteral("region"), QStringLiteral("body"),   QStringLiteral("face"),
                                QStringLiteral("edge"),   QStringLiteral("vertex"), QStringLiteral("occurrence")};
  return keys;
}

// The reference key of an entity's name by its kind, and back; empty for a
// body (no name) and for a kind no entity has.
QString entityNameKey(const QString& kind) {
  if (kind == QLatin1String("sketch_curve")) {
    return QStringLiteral("curve");
  }
  if (kind == QLatin1String("sketch_point")) {
    return QStringLiteral("point");
  }
  if (kind == QLatin1String("profile")) {
    return QStringLiteral("region");
  }
  if (kind == QLatin1String("face") || kind == QLatin1String("edge") || kind == QLatin1String("vertex")) {
    return kind;
  }
  return QString();
}

QString entityKind(const QString& nameKey) {
  if (nameKey == QLatin1String("curve")) {
    return QStringLiteral("sketch_curve");
  }
  if (nameKey == QLatin1String("point")) {
    return QStringLiteral("sketch_point");
  }
  if (nameKey == QLatin1String("region")) {
    return QStringLiteral("profile");
  }
  return nameKey; // face, edge, vertex
}

bool ofSketch(const QString& kind) {
  return kind == QLatin1String("sketch_curve") || kind == QLatin1String("sketch_point") ||
         kind == QLatin1String("profile");
}

} // namespace

GuideEntity GuideEntity::parse(const QJsonValue& json, QString* error) {
  const QString usage = QStringLiteral("An entity is {\"sketch\": <sketch>, \"curve\" | \"point\" | \"region\": <id>} "
                                       "or {\"body\": <body>} with \"face\", \"edge\" or \"vertex\": <name> or none, "
                                       "and \"occurrence\" where a component places it");
  if (!json.isObject()) {
    *error = usage;
    return GuideEntity();
  }
  const QJsonObject object = json.toObject();
  for (auto it = object.begin(); it != object.end(); ++it) {
    if (!entityKeys().contains(it.key())) {
      *error = QStringLiteral("An entity has no field \"%1\"; its fields are %2")
                   .arg(it.key(), entityKeys().join(QStringLiteral(", ")));
      return GuideEntity();
    }
    const bool empty = it.value().toString().trimmed().isEmpty();
    if (!it.value().isString() || (it.key() != QLatin1String("occurrence") && empty)) {
      *error = QStringLiteral("An entity's %1 is a name or an id").arg(it.key());
      return GuideEntity();
    }
  }
  const bool sketch = object.contains(QStringLiteral("sketch"));
  const bool body = object.contains(QStringLiteral("body"));
  if (sketch == body) {
    *error = usage;
    return GuideEntity();
  }
  const QStringList nameKeys = sketch ? QStringList{QStringLiteral("curve"), QStringLiteral("point"),
                                                    QStringLiteral("region")}
                                      : QStringList{QStringLiteral("face"), QStringLiteral("edge"),
                                                    QStringLiteral("vertex")};
  QStringList named;
  for (auto it = object.begin(); it != object.end(); ++it) {
    if (nameKeys.contains(it.key())) {
      named << it.key();
    } else if (it.key() != QLatin1String("occurrence") && it.key() != QLatin1String("sketch") &&
               it.key() != QLatin1String("body")) {
      // A body's face with a curve, a sketch's curve with a face.
      *error = usage;
      return GuideEntity();
    }
  }
  // A sketch's entity names one curve, point or region; a body's one face,
  // edge or vertex, or none (the body).
  if (named.size() > 1 || (sketch && named.isEmpty())) {
    *error = usage;
    return GuideEntity();
  }
  GuideEntity entity;
  entity.owner = object.value(sketch ? QStringLiteral("sketch") : QStringLiteral("body")).toString().trimmed();
  if (named.isEmpty()) {
    entity.kind = QStringLiteral("body");
  } else {
    entity.kind = entityKind(named.first());
    entity.name = object.value(named.first()).toString().trimmed();
  }
  entity.occurrence = object.value(QStringLiteral("occurrence")).toString().trimmed();
  return entity;
}

QJsonObject GuideEntity::toJson() const {
  QJsonObject json{{ofSketch(kind) ? QStringLiteral("sketch") : QStringLiteral("body"), owner}};
  if (const QString key = entityNameKey(kind); !key.isEmpty()) {
    json.insert(key, name);
  }
  if (!occurrence.isEmpty()) {
    json.insert(QStringLiteral("occurrence"), occurrence);
  }
  return json;
}

QString GuideEntity::text() const {
  QString shown = QString(kind).replace(QLatin1Char('_'), QLatin1Char(' '));
  shown += name.isEmpty() ? QStringLiteral(" %1").arg(owner) : QStringLiteral(" %1 of %2").arg(name, owner);
  if (!occurrence.isEmpty()) {
    shown += QStringLiteral(" in %1").arg(occurrence);
  }
  return shown;
}

GuideFreshPick guideFreshPick(const QList<GuideEntity>& before, const QList<GuideEntity>& now,
                              const GuideEntity& wanted) {
  GuideFreshPick fresh;
  for (const GuideEntity& entity : now) {
    if (before.contains(entity)) {
      continue; // picked already
    }
    if (wanted.isValid() && entity == wanted) {
      fresh.picked = entity;
      fresh.matches = true;
      return fresh;
    }
    if (!fresh.picked.isValid()) {
      fresh.picked = entity;
    }
  }
  return fresh;
}

const QStringList& guideModes() {
  static const QStringList modes{QStringLiteral("idle"), QStringLiteral("pick_plane"), QStringLiteral("sketch"),
                                 QStringLiteral("command")};
  return modes;
}

const QStringList& guideNavigationCommands() {
  static const QStringList ids{QStringLiteral("view.home"),        QStringLiteral("view.fit"),
                               QStringLiteral("view.front"),       QStringLiteral("view.back"),
                               QStringLiteral("view.left"),        QStringLiteral("view.right"),
                               QStringLiteral("view.top"),         QStringLiteral("view.bottom"),
                               QStringLiteral("view.look_at"),     QStringLiteral("view.orthographic"),
                               QStringLiteral("view.perspective"), QStringLiteral("view.turn_left"),
                               QStringLiteral("view.turn_right"),  QStringLiteral("view.turn_up"),
                               QStringLiteral("view.turn_down"),
                               // mitcad#2473
                               QStringLiteral("view.perspective_orthographic_faces")};
  return ids;
}

const QStringList& guideNavigationActions() {
  static const QStringList actions{QStringLiteral("orbit"), QStringLiteral("pan"), QStringLiteral("zoom")};
  return actions;
}

const QStringList& guidePointPlaces() {
  static const QStringList places{
      QStringLiteral("origin"),        QStringLiteral("x_axis"),       QStringLiteral("y_axis"),
      QStringLiteral("point"),         QStringLiteral("center"),       QStringLiteral("midpoint"),
      QStringLiteral("quadrant"),      QStringLiteral("intersection"), QStringLiteral("curve"),
      QStringLiteral("extension"),     QStringLiteral("body_vertex"),  QStringLiteral("body_midpoint"),
      QStringLiteral("body_edge"),     QStringLiteral("body_center"),  QStringLiteral("body_section"),
      QStringLiteral("grid"),          QStringLiteral("free"),         QStringLiteral("alignment")};
  return places;
}

const QStringList& guideOriginPlanes() {
  static const QStringList planes{QStringLiteral("xy"), QStringLiteral("xz"), QStringLiteral("yz"),
                                  QStringLiteral("face")};
  return planes;
}

const QStringList& guideToolOutcomes() {
  static const QStringList outcomes{QStringLiteral("commit"), QStringLiteral("cancel"), QStringLiteral("ended")};
  return outcomes;
}

bool guideValueMatches(const QString& typed, const QString& wanted) {
  const QString a = normalValue(typed);
  const QString b = normalValue(wanted);
  if (a.isEmpty()) {
    return false;
  }
  if (a == b) {
    return true;
  }
  // The same number written otherwise: "20.0", "20,0".
  bool numberA = false;
  bool numberB = false;
  const double x = QString(a).replace(QLatin1Char(','), QLatin1Char('.')).toDouble(&numberA);
  const double y = QString(b).replace(QLatin1Char(','), QLatin1Char('.')).toDouble(&numberB);
  return numberA && numberB && std::abs(x - y) <= 1e-9 * std::max(1.0, std::abs(y));
}

GuideStep GuideStep::parse(const QJsonObject& json, QString* error) {
  GuideStep step;
  const auto fail = [&step, error](const QString& reason) {
    *error = reason;
    step.id.clear();
    return step;
  };
  static const QStringList known{QStringLiteral("id"),    QStringLiteral("text"),       QStringLiteral("target"),
                                 QStringLiteral("allow"), QStringLiteral("navigation"), QStringLiteral("done"),
                                 QStringLiteral("hold"),  QStringLiteral("holdCommit")};
  for (auto it = json.begin(); it != json.end(); ++it) {
    if (!known.contains(it.key())) {
      return fail(QStringLiteral("A step has no field \"%1\"; its fields are %2")
                      .arg(it.key(), known.join(QStringLiteral(", "))));
    }
  }
  step.id = json.value(QStringLiteral("id")).toString(QStringLiteral("step")).trimmed();
  if (step.id.isEmpty()) {
    step.id = QStringLiteral("step");
  }
  step.text = json.value(QStringLiteral("text")).toString().trimmed();
  if (step.text.isEmpty()) {
    return fail(QStringLiteral("A step needs a text, the callout shown beside its target"));
  }
  if (step.text.size() > kMaxText) {
    return fail(QStringLiteral("A step's text is at most %1 characters").arg(kMaxText));
  }

  const QJsonObject targetJson = json.value(QStringLiteral("target")).toObject();
  QString reason;
  const QString targetKey =
      oneOf(targetJson,
            {QStringLiteral("command"), QStringLiteral("input"), QStringLiteral("browser"), QStringLiteral("view"),
             QStringLiteral("workspace_selector"), QStringLiteral("workspace"), QStringLiteral("tab"),
             QStringLiteral("timeline"), QStringLiteral("plane"), QStringLiteral("field"), QStringLiteral("entity"),
             QStringLiteral("panel_button")},
            QStringLiteral("A step's target"), &reason);
  if (targetKey.isEmpty()) {
    return fail(reason);
  }
  if (targetKey == QLatin1String("panel_button")) {
    // A button of the open panel (mitcad#3862): its OK, where the layout
    // shown has it.
    step.target = Target::PanelButton;
    step.targetName = targetJson.value(targetKey).toString().trimmed().toLower();
    if (step.targetName != QLatin1String(kGuidePanelOk)) {
      return fail(QStringLiteral("The target's panel_button is \"%1\"").arg(QLatin1String(kGuidePanelOk)));
    }
  } else if (targetKey == QLatin1String("entity")) {
    // An exact entity of the design (mitcad#3254), outlined where it is.
    step.target = Target::Entity;
    step.entity = GuideEntity::parse(targetJson.value(targetKey), &reason);
    if (!step.entity.isValid()) {
      return fail(QStringLiteral("The target's entity: %1").arg(reason));
    }
    step.pickKinds = QStringList{step.entity.kind};
  } else if (targetKey == QLatin1String("view")) {
    step.target = Target::View;
    if (!readKinds(targetJson.value(targetKey), QStringLiteral("The target's view"), &step.pickKinds, &reason)) {
      return fail(reason);
    }
  } else if (targetKey == QLatin1String("workspace_selector") || targetKey == QLatin1String("timeline")) {
    // A place of its own, one in a window (mitcad#2370): true.
    step.target = targetKey == QLatin1String("timeline") ? Target::Timeline : Target::WorkspaceSelector;
    const QJsonValue value = targetJson.value(targetKey);
    if (!value.isBool() || !value.toBool()) {
      return fail(QStringLiteral("The target's %1 is true").arg(targetKey));
    }
  } else {
    step.target = targetKey == QLatin1String("command")     ? Target::Command
                  : targetKey == QLatin1String("input")     ? Target::Input
                  : targetKey == QLatin1String("workspace") ? Target::Workspace
                  : targetKey == QLatin1String("tab")       ? Target::Tab
                  : targetKey == QLatin1String("plane")     ? Target::Plane
                  : targetKey == QLatin1String("field")     ? Target::Field
                                                            : Target::Browser;
    step.targetName = targetJson.value(targetKey).toString().trimmed();
    if (step.targetName.isEmpty()) {
      return fail(QStringLiteral("The target's %1 is a name").arg(targetKey));
    }
  }

  const QJsonValue allow = json.value(QStringLiteral("allow"));
  if (!allow.isUndefined()) {
    if (!allow.isArray()) {
      return fail(QStringLiteral("A step's allow is a list of command ids"));
    }
    for (const QJsonValue& id : allow.toArray()) {
      if (!id.isString() || id.toString().isEmpty()) {
        return fail(QStringLiteral("A step's allow is a list of command ids"));
      }
      step.allowed << id.toString();
    }
  }
  const QJsonValue navigationJson = json.value(QStringLiteral("navigation"));
  if (!navigationJson.isUndefined() && !navigationJson.isBool()) {
    return fail(QStringLiteral("A step's navigation is true or false"));
  }
  step.navigation = navigationJson.toBool(true);
  const QJsonValue holdJson = json.value(QStringLiteral("hold"));
  if (!holdJson.isUndefined() && !holdJson.isBool()) {
    return fail(QStringLiteral("A step's hold is true or false"));
  }
  step.hold = holdJson.toBool(false);
  // The panel's OK held back while the step is shown (mitcad#3862).
  const QJsonValue holdCommitJson = json.value(QStringLiteral("holdCommit"));
  if (!holdCommitJson.isUndefined() && !holdCommitJson.isBool()) {
    return fail(QStringLiteral("A step's holdCommit is true or false"));
  }
  step.holdCommit = holdCommitJson.toBool(false);

  const QJsonValue doneValue = json.value(QStringLiteral("done"));
  if (doneValue.isUndefined()) {
    // No done (mitcad#2370): the step points at its target until the page
    // or MCP ends it (a page's Continue), Escape or Leave Tutorial.
    step.done = Done::None;
    return step;
  }
  if (!doneValue.isObject()) {
    return fail(QStringLiteral("A step's done is an object"));
  }
  const QJsonObject doneJson = doneValue.toObject();
  // mitcad#3253: tool_entered, tool_left (with its "outcome" and "in").
  const QString doneKey =
      oneOf(doneJson,
            {QStringLiteral("command"), QStringLiteral("started"), QStringLiteral("input"), QStringLiteral("pick"),
             QStringLiteral("mode"), QStringLiteral("navigate"), QStringLiteral("opened"), QStringLiteral("chosen"),
             QStringLiteral("activated"), QStringLiteral("plane"), QStringLiteral("point"), QStringLiteral("field"),
             QStringLiteral("tool_entered"), QStringLiteral("tool_left")},
            QStringLiteral("A step's done"), &reason);
  if (doneKey.isEmpty()) {
    return fail(reason);
  }
  if (doneKey == QLatin1String("point")) {
    // The next point of a 2D sketch's drawing tool (mitcad#2440).
    step.done = Done::Point;
    if (!readPoint(doneJson.value(doneKey), &step, &reason)) {
      return fail(reason);
    }
  } else if (doneKey == QLatin1String("pick")) {
    step.done = Done::Pick;
    const QJsonValue pick = doneJson.value(doneKey);
    if (pick.isObject()) {
      // A fresh pick of an exact entity (mitcad#3254): the target's, when
      // it has one, is the same entity.
      const GuideEntity entity = GuideEntity::parse(pick, &reason);
      if (!entity.isValid()) {
        return fail(QStringLiteral("The done pick's entity: %1").arg(reason));
      }
      if (step.entity.isValid() && entity != step.entity) {
        return fail(QStringLiteral("A step's target entity and its done pick are one entity"));
      }
      step.entity = entity;
      step.pickKinds = QStringList{entity.kind};
    } else {
      QStringList kinds;
      if (!readKinds(pick, QStringLiteral("The done pick"), &kinds, &reason)) {
        return fail(reason);
      }
      // An entity target's pick is a fresh pick of it (mitcad#3254): any
      // kind given is its kind.
      if (step.entity.isValid() && !kinds.isEmpty() && kinds != QStringList{step.entity.kind}) {
        return fail(QStringLiteral("A step's target entity is a %1: its done pick is true, \"%1\" or the entity")
                        .arg(step.entity.kind));
      }
      // The view target's kinds and the done pick's are one filter.
      step.pickKinds = kinds.isEmpty() ? step.pickKinds : kinds;
    }
  } else {
    step.done = doneKey == QLatin1String("command")     ? Done::Finished
                : doneKey == QLatin1String("started")   ? Done::Started
                : doneKey == QLatin1String("mode")      ? Done::Mode
                : doneKey == QLatin1String("navigate")  ? Done::Navigate
                : doneKey == QLatin1String("opened")    ? Done::Opened
                : doneKey == QLatin1String("chosen")    ? Done::Chosen
                : doneKey == QLatin1String("activated") ? Done::Activated
                : doneKey == QLatin1String("plane")     ? Done::Plane
                : doneKey == QLatin1String("field")     ? Done::Field
                : doneKey == QLatin1String("tool_entered") ? Done::ToolEntered
                : doneKey == QLatin1String("tool_left")    ? Done::ToolLeft
                                                           : Done::Value;
    step.doneName = doneJson.value(doneKey).toString().trimmed();
    if (step.doneName.isEmpty()) {
      return fail(QStringLiteral("The done %1 is a name").arg(doneKey));
    }
    if (step.done == Done::Mode && !guideModes().contains(step.doneName)) {
      return fail(QStringLiteral("The done mode is one of %1").arg(guideModes().join(QStringLiteral(", "))));
    }
    if (step.done == Done::Navigate) {
      if (!guideNavigationActions().contains(step.doneName)) {
        return fail(QStringLiteral("The done navigate is one of %1")
                        .arg(guideNavigationActions().join(QStringLiteral(", "))));
      }
      // The learner navigates to complete it: the view's navigation stays free.
      if (!step.navigation) {
        return fail(QStringLiteral("A done navigate needs the step's navigation"));
      }
    }
    if (step.done == Done::Opened && step.doneName != QLatin1String(kGuideWorkspaceSelector)) {
      return fail(QStringLiteral("The done opened is %1").arg(QLatin1String(kGuideWorkspaceSelector)));
    }
    if (step.done == Done::Value || step.done == Done::Field) {
      step.value = doneJson.value(QStringLiteral("value")).toString().trimmed();
      if (step.value.isEmpty()) {
        return fail(QStringLiteral("A done %1 needs the value typed into it").arg(doneKey));
      }
    }
    // One plane (mitcad#2440): the target's and the done's are the same.
    if (step.done == Done::Plane && step.target == Target::Plane &&
        step.doneName.compare(step.targetName, Qt::CaseInsensitive) != 0) {
      return fail(QStringLiteral("A step's target plane and its done plane are one plane"));
    }
  }
  if (step.done != Done::Value && step.done != Done::Field && doneJson.contains(QStringLiteral("value"))) {
    return fail(QStringLiteral("A done value goes with an input or a field"));
  }
  // A tool's leaving (mitcad#3253): how it ended and the mode after it.
  const QJsonValue outcomeJson = doneJson.value(QStringLiteral("outcome"));
  const QJsonValue inJson = doneJson.value(QStringLiteral("in"));
  if (step.done != Done::ToolLeft && (!outcomeJson.isUndefined() || !inJson.isUndefined())) {
    return fail(QStringLiteral("A done outcome or in goes with a tool_left"));
  }
  if (step.done == Done::ToolLeft) {
    if (!outcomeJson.isUndefined()) {
      step.outcome = outcomeJson.toString().trimmed();
      if (!guideToolOutcomes().contains(step.outcome)) {
        return fail(QStringLiteral("The done outcome is one of %1").arg(guideToolOutcomes().join(QStringLiteral(", "))));
      }
      if (step.doneName == QLatin1String(kGuideSelectionTool)) {
        return fail(QStringLiteral("A done tool_left of selection takes no outcome"));
      }
    }
    if (!inJson.isUndefined()) {
      step.modeAfter = inJson.toString().trimmed();
      if (!guideModes().contains(step.modeAfter)) {
        return fail(QStringLiteral("The done in is one of %1").arg(guideModes().join(QStringLiteral(", "))));
      }
    }
  }
  return step;
}

QJsonObject GuideStep::toJson() const {
  QJsonObject aim;
  switch (target) {
  case Target::Command: aim.insert(QStringLiteral("command"), targetName); break;
  case Target::Input: aim.insert(QStringLiteral("input"), targetName); break;
  case Target::Browser: aim.insert(QStringLiteral("browser"), targetName); break;
  case Target::View:
    aim.insert(QStringLiteral("view"), pickKinds.isEmpty() ? QJsonValue(true) : QJsonValue(QJsonArray::fromStringList(pickKinds)));
    break;
  case Target::WorkspaceSelector: aim.insert(QStringLiteral("workspace_selector"), true); break;
  case Target::Workspace: aim.insert(QStringLiteral("workspace"), targetName); break;
  case Target::Tab: aim.insert(QStringLiteral("tab"), targetName); break;
  case Target::Timeline: aim.insert(QStringLiteral("timeline"), true); break;
  case Target::Plane: aim.insert(QStringLiteral("plane"), targetName); break;
  case Target::Field: aim.insert(QStringLiteral("field"), targetName); break;
  case Target::Entity: aim.insert(QStringLiteral("entity"), entity.toJson()); break;
  case Target::PanelButton: aim.insert(QStringLiteral("panel_button"), targetName); break;
  }
  QJsonObject finished;
  switch (done) {
  case Done::Finished: finished.insert(QStringLiteral("command"), doneName); break;
  case Done::Started: finished.insert(QStringLiteral("started"), doneName); break;
  case Done::Value:
    finished.insert(QStringLiteral("input"), doneName);
    finished.insert(QStringLiteral("value"), value);
    break;
  case Done::Mode: finished.insert(QStringLiteral("mode"), doneName); break;
  case Done::Navigate: finished.insert(QStringLiteral("navigate"), doneName); break;
  case Done::Pick:
    if (entity.isValid()) {
      finished.insert(QStringLiteral("pick"), entity.toJson()); // mitcad#3254
      break;
    }
    finished.insert(QStringLiteral("pick"),
                    pickKinds.isEmpty() ? QJsonValue(true) : QJsonValue(QJsonArray::fromStringList(pickKinds)));
    break;
  case Done::Opened: finished.insert(QStringLiteral("opened"), doneName); break;
  case Done::Chosen: finished.insert(QStringLiteral("chosen"), doneName); break;
  case Done::Activated: finished.insert(QStringLiteral("activated"), doneName); break;
  case Done::None: break; // no done: left out
  case Done::Plane: finished.insert(QStringLiteral("plane"), doneName); break;
  case Done::Point:
    if (pointAtGiven) {
      finished.insert(QStringLiteral("point"), QJsonArray{pointAt.x(), pointAt.y()});
    } else {
      finished.insert(QStringLiteral("point"), pointPlaces.size() == 1
                                                   ? QJsonValue(pointPlaces.first())
                                                   : QJsonValue(QJsonArray::fromStringList(pointPlaces)));
    }
    break;
  case Done::Field:
    finished.insert(QStringLiteral("field"), doneName);
    finished.insert(QStringLiteral("value"), value);
    break;
  case Done::ToolEntered: finished.insert(QStringLiteral("tool_entered"), doneName); break;
  case Done::ToolLeft:
    finished.insert(QStringLiteral("tool_left"), doneName);
    if (!outcome.isEmpty()) {
      finished.insert(QStringLiteral("outcome"), outcome);
    }
    if (!modeAfter.isEmpty()) {
      finished.insert(QStringLiteral("in"), modeAfter);
    }
    break;
  }
  QJsonObject json{{QStringLiteral("id"), id},
                   {QStringLiteral("text"), text},
                   {QStringLiteral("target"), aim},
                   {QStringLiteral("navigation"), navigation}};
  if (done != Done::None) {
    json.insert(QStringLiteral("done"), finished);
  }
  if (!allowed.isEmpty()) {
    json.insert(QStringLiteral("allow"), QJsonArray::fromStringList(allowed));
  }
  if (hold) {
    json.insert(QStringLiteral("hold"), true);
  }
  if (holdCommit) {
    json.insert(QStringLiteral("holdCommit"), true);
  }
  return json;
}

QStringList GuideStep::commands() const {
  QStringList ids;
  if (target == Target::Command) {
    ids << targetName;
  }
  if ((done == Done::Finished || done == Done::Started) && !ids.contains(doneName)) {
    ids << doneName;
  }
  // A tool's command (mitcad#3253): the learner starts it during the step;
  // "selection" is no command.
  if ((done == Done::ToolEntered || done == Done::ToolLeft) && doneName != QLatin1String(kGuideSelectionTool) &&
      !ids.contains(doneName)) {
    ids << doneName;
  }
  return ids;
}

bool GuideStep::waitsForTool(const QString& tool) const {
  return (done == Done::ToolEntered || done == Done::ToolLeft) && tool == doneName;
}

bool GuideStep::allowsCommand(const QString& command) const {
  if (command == QLatin1String(kLeaveTutorialCommand) || commands().contains(command) || allowed.contains(command)) {
    return true;
  }
  return navigation && guideNavigationCommands().contains(command);
}

bool GuideStep::allowsCommandWhileHeld(const QString& command) const {
  return command == QLatin1String(kLeaveTutorialCommand) ||
         (navigation && guideNavigationCommands().contains(command));
}

bool GuideStep::pickMatches(const QString& kind) const { return pickKinds.isEmpty() || pickKinds.contains(kind); }

QString GuideStep::plane() const {
  if (target == Target::Plane) {
    return targetName;
  }
  return done == Done::Plane ? doneName : QString();
}

bool GuideStep::planeMatches(const QStringList& names) const {
  const QString wanted = plane();
  if (wanted.isEmpty()) {
    return true;
  }
  return std::any_of(names.begin(), names.end(),
                     [&wanted](const QString& name) { return name.compare(wanted, Qt::CaseInsensitive) == 0; });
}

bool GuideStep::pointMatches(const GuidePoint& point) const {
  if (done != Done::Point) {
    return false;
  }
  if (pointAtGiven) {
    return std::abs(point.at.x() - pointAt.x()) <= kGuidePointTolerance &&
           std::abs(point.at.y() - pointAt.y()) <= kGuidePointTolerance;
  }
  return std::any_of(pointPlaces.begin(), pointPlaces.end(),
                     [&point](const QString& place) { return point.places.contains(place); });
}

} // namespace mitcad
