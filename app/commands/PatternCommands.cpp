// SPDX-License-Identifier: MIT
// Rectangular, Circular and Path Pattern and Mirror (U4; reference/solid-features.md,
// "Patterns", "mirror"): of bodies, of features (picked in the timeline or
// through a face they made), of faces of one body, or of components
// (occurrences of the same component, placed by the command's rows or, for
// the three patterns, by Follow Pattern at the instances of an existing
// pattern, mitcad#3111). A pattern's instances can be suppressed one by
// one (P9).
#include <algorithm>
#include <cmath>
#include <cstddef>
#include <exception>
#include <functional>
#include <optional>
#include <vector>

#include <QJsonArray>
#include <QtLogging>

#include <gp_Pnt.hxx>

#include "../build/BuildModel.hpp"
#include "CommandFactories.hpp"
#include "CommandSupport.hpp"
#include "MoveTarget.hpp"
#include "PatternFollow.hpp"
#include "PatternOptions.hpp"
#include "PatternPlaces.hpp"

// The fixed choices' labels, for the catalogues (docs/translations.md, "Fixed
// choices"): the panel translates them in the context Choice.
[[maybe_unused]] static const char* const kPatternCommandsChoiceNames[] = {
    // Rectangular Pattern's Layout (mitcad#3209).
    QT_TRANSLATE_NOOP("Choice", "Grid"),
    // Components in the four commands and their Placement (mitcad#3111).
    QT_TRANSLATE_NOOP("Choice", "Components"),
    QT_TRANSLATE_NOOP("Choice", "Directions"),
    QT_TRANSLATE_NOOP("Choice", "Axis"),
    QT_TRANSLATE_NOOP("Choice", "Path"),
    QT_TRANSLATE_NOOP("Choice", "Follow Pattern"),
};

namespace mitcad::cmd {
namespace {

std::function<bool(const CommandState&)> choiceIs(const QString& id, const QString& value) {
  return [id, value](const CommandState& state) { return state.choice(id) == value; };
}

const Choices kComputes = {{QStringLiteral("adjust"), QStringLiteral("Adjust")},
                           {QStringLiteral("identical"), QStringLiteral("Identical")},
                           {QStringLiteral("optimized"), QStringLiteral("Optimized")}};
const Choices kSpacings = {{QStringLiteral("spacing"), QStringLiteral("Spacing")},
                           {QStringLiteral("extent"), QStringLiteral("Extent")}};
// Rectangular Pattern's: also up to an object (mitcad#3316).
const Choices kRectangularSpacings = {{QStringLiteral("spacing"), QStringLiteral("Spacing")},
                                      {QStringLiteral("extent"), QStringLiteral("Extent")},
                                      {toObjectDistance(), QStringLiteral("To Object")}};
const Choices kDirectionTypes = {{oneDirection(), QStringLiteral("One Direction")},
                                 {symmetricDirection(), QStringLiteral("Symmetric")}};

// The Direction Type and Distance Type rows (mitcad#545; reference/solid-features.md,
// "Patterns": `symmetric`, `distance_type`). The defaults are the
// definition's: one direction, spacing.
InputDef directionTypeInput(const QString& id, const QString& name) {
  return choiceInput(id, name, kDirectionTypes, oneDirection())
      .withTooltip(QObject::tr("One Direction: copies along the direction; Symmetric: on both sides of the "
                               "original"));
}

InputDef distanceTypeInput() {
  return choiceInput(QStringLiteral("distance_type"), QObject::tr("Distance Type"), kSpacings,
                     QStringLiteral("spacing"))
      .withTooltip(QObject::tr("Spacing: from one copy to the next; Extent: from the first copy to the last"));
}

// Rectangular Pattern's Distance Type, with To Object (mitcad#3316).
InputDef rectangularDistanceTypeInput() {
  return choiceInput(QStringLiteral("distance_type"), QObject::tr("Distance Type"), kRectangularSpacings,
                     QStringLiteral("spacing"))
      .withTooltip(QObject::tr("Spacing: copy to copy; Extent: first copy to last; To Object: the last copy "
                               "reaches an object"));
}

bool patternsToObject(const CommandState& state) {
  return state.choice(QStringLiteral("distance_type")) == toObjectDistance();
}

// A direction's From and To Object picks of Distance Type To Object
// (mitcad#3316): a planar face, a plane, an edge (its middle, a circle's
// centre) or a point; the model measures along the direction between them.
// For Components they may be on any occurrence (mitcad#6559): From usually
// on the one patterned, To Object anywhere in the assembly.
InputDef toObjectPick(const QString& id, const QString& name, const QString& tooltip,
                      std::function<bool(const CommandState&)> shown) {
  return selectionInput(id, name, kPlaneKinds | kPointKinds | SelectKind::Edge, 1, 1)
      .withoutMeshes()
      .withAccepts([](const SelectionItem& item) {
        if (item.kind == SelectKind::Face) {
          return isPlanar(item);
        }
        if (item.kind == SelectKind::Edge) {
          return isStraightLine(item) || isCircular(item);
        }
        return true;
      })
      .withTooltip(tooltip)
      .withVisible([shown](const CommandState& s) { return patternsToObject(s) && shown(s); });
}

// The From, To Object and Offset rows of a direction (suffix "", "2", "3").
QVector<InputDef> toObjectInputs(const QString& n, const QString& suffix,
                                 std::function<bool(const CommandState&)> shown) {
  const auto label = [&suffix](const QString& name) {
    return suffix.isEmpty() ? name : QStringLiteral("%1 %2").arg(name, suffix);
  };
  return {
      toObjectPick(QStringLiteral("from") + n, label(QObject::tr("From")),
                   QObject::tr("A face, edge or point of the original the distance is measured from"), shown),
      toObjectPick(QStringLiteral("to") + n, label(QObject::tr("To Object")),
                   QObject::tr("The face, plane, edge or point the last copy reaches"), shown),
      valueInput(QStringLiteral("offset") + n, label(QObject::tr("Offset")), ValueKind::Length,
                 QStringLiteral("0 mm"))
          .withTooltip(QObject::tr("How far before the object the last copy stops"))
          .withVisible([shown](const CommandState& s) { return patternsToObject(s) && shown(s); }),
  };
}

// A length row whose label follows the Distance Type: "Spacing" or
// "Extent" (with the direction's suffix).
InputDef lengthInput(const QString& id, const QString& suffix) {
  return valueInput(id, lengthLabel(QStringLiteral("spacing"), suffix), ValueKind::Length, QStringLiteral("20 mm"))
      .withLabel([suffix](const CommandState& state) {
        return lengthLabel(state.choice(QStringLiteral("distance_type")), suffix);
      });
}

// The Operation of Mirror and the patterns (mitcad#539, mitcad#2617,
// mitcad#5483): New Body or Join, shown for bodies only; the definition's
// `combine` (PatternOptions: patternOperationInput, setPatternOperation,
// patternOperationOf).
InputDef operationInput(const QString& tooltip) { return patternOperationInput(tooltip); }

// Components (mitcad#3111): the copies are occurrences of the picked
// occurrences' components, placed in the active component.
bool componentsMode(const CommandState& state) {
  return state.choice(QStringLiteral("object_type")) == QStringLiteral("components");
}

// The objects of a pattern or mirror: the Pattern Type and its pick.
QVector<InputDef> patternObjects() {
  // The Compute Option is for features and faces: bodies and components
  // are placed as they are.
  const auto computed = [](const CommandState& s) {
    const QString type = s.choice(QStringLiteral("object_type"));
    return type == QStringLiteral("features") || type == QStringLiteral("faces");
  };
  return {
      choiceInput(QStringLiteral("object_type"), QObject::tr("Pattern Type"),
                  {{QStringLiteral("bodies"), QStringLiteral("Bodies")},
                   {QStringLiteral("features"), QStringLiteral("Features")},
                   {QStringLiteral("faces"), QStringLiteral("Faces")},
                   {QStringLiteral("components"), QStringLiteral("Components")}},
                  QStringLiteral("bodies"))
          .withTooltip(QObject::tr("What is copied: whole bodies, features of the timeline, a pocket's or boss's "
                                   "faces, or components")),
      selectionInput(QStringLiteral("bodies"), QObject::tr("Objects"), SelectKind::Body, 1, 0)
          .withTooltip(QObject::tr("The bodies to copy"))
          .withVisible(choiceIs(QStringLiteral("object_type"), QStringLiteral("bodies"))),
      selectionInput(QStringLiteral("features"), QObject::tr("Objects"), SelectKind::Feature | SelectKind::Face, 1, 0)
          .withTooltip(QObject::tr("Features in the timeline, or a face a feature made"))
          .withAccepts([](const SelectionItem& item) { return !item.creatingFeature().isEmpty(); })
          .withConvert([](const SelectionItem& item) {
            return SelectionItem{SelectKind::Feature, item.creatingFeature(), QString(), QString()};
          })
          .withVisible(choiceIs(QStringLiteral("object_type"), QStringLiteral("features"))),
      selectionInput(QStringLiteral("faces"), QObject::tr("Objects"), SelectKind::Face, 1, 0)
          .withoutMeshes()
          .withTooltip(QObject::tr("All faces of a pocket or a boss: a cut's walls and floor, or a boss's sides "
                                   "and top"))
          .withVisible(choiceIs(QStringLiteral("object_type"), QStringLiteral("faces"))),
      // Components (mitcad#3111): occurrences picked in the browser or
      // by a body they place, as Pattern at Points takes them.
      selectionInput(QStringLiteral("components"), QObject::tr("Objects"), SelectKind::Component | SelectKind::Body, 1,
                     0)
          .withTooltip(QObject::tr("Component occurrences in the browser, or bodies they place"))
          .withAccepts([](const SelectionItem& item) { return !item.occurrence.isEmpty(); })
          .withConvert([](const SelectionItem& item) {
            return SelectionItem{SelectKind::Component, QString(), QString(), QString(), item.occurrence};
          })
          .withVisible(componentsMode),
      choiceInput(QStringLiteral("compute"), QObject::tr("Compute Option"), kComputes, QStringLiteral("adjust"))
          .withTooltip(QObject::tr("Adjust computes each copy where it is; Identical moves the "
                                   "original's result"))
          .withVisible(computed),
      // The occurrence that places the pattern's component: where a new
      // pattern's is seen (setPatternHome), a loaded pattern of
      // components' own `context`.
      textInput(QStringLiteral("context"), QString()).withVisible([](const CommandState&) { return false; }),
  };
}

// The pattern's own component (an edit's feature's, else the active one),
// kept in the state beside the hidden input `context`.
const QString kPatternHome = QStringLiteral("pattern_home");

// Where a pattern in `component` that is not one of components yet would be
// seen (mitcad#6481): the shown occurrence when the component's first is
// hidden. The definition's `context` once it repeats components: the model
// carries the picks into the component through it.
void setPatternHome(CommandState& state, const QString& component, const CommandContext& context) {
  state.setObject(kPatternHome, {{QStringLiteral("component"), component}});
  state.setText(QStringLiteral("context"), contextToWrite(component, context));
}

// The component of a feature, from the `feature` query (an edited
// pattern's); the root's when the model cannot say.
QString featureComponent(const QJsonValue& uid, const CommandContext& context) {
  try {
    return context
        .queryObject({{QStringLiteral("query"), QStringLiteral("feature")}, {QStringLiteral("uid"), uid}})
        .value(QStringLiteral("component"))
        .toString(QStringLiteral("C0"));
  } catch (const std::exception&) {
    return QStringLiteral("C0");
  }
}

// A new pattern goes into the active component (CommandDef::init, which an
// edit does not run).
void startInActiveComponent(CommandDef& def) {
  def.init = [](CommandState& state, const CommandContext& context) {
    try {
      setPatternHome(state, componentsOf(context).value(QStringLiteral("active")).toString(QStringLiteral("C0")),
                     context);
    } catch (const std::exception&) {
      // The model cannot say: no context, its first occurrence.
    }
  };
}

// The occurrences a loaded pattern's definition names with its picks, by
// their inputs (null for a pick without one), while the picks stay as they
// were loaded (mitcad#6494): OK writes them back as they are. The panel
// shows a pick without one where the view shows its component, which must
// not become a part of the definition.
const QString kLoadedPicks = QStringLiteral("loaded_picks");

void keepLoadedPick(CommandState& state, const QString& input, const QJsonValue& occurrence) {
  QJsonObject kept = state.object(kLoadedPicks);
  kept.insert(input, occurrence.isString() ? occurrence : QJsonValue(QJsonValue::Null));
  state.setObject(kLoadedPicks, kept);
}

// Each pick of another component's geometry forgets how it was loaded when
// the user changes it.
void forgetChangedPicks(CommandDef& def) {
  static const QStringList picks = {
      QStringLiteral("direction1"), QStringLiteral("direction2"), QStringLiteral("direction3"), QStringLiteral("axis"),
      QStringLiteral("axis2"),      QStringLiteral("path"),       QStringLiteral("plane"),      QStringLiteral("follow")};
  for (InputDef& input : def.inputs) {
    if (!picks.contains(input.id)) {
      continue;
    }
    input.withOnChange([id = input.id](CommandState& state, const CommandContext&) {
      QJsonObject kept = state.object(kLoadedPicks);
      kept.remove(id);
      state.setObject(kLoadedPicks, kept);
    });
  }
}

// The occurrence a pick is written with that names none itself
// (mitcad#6494): "" for geometry of the root and a pattern in a component
// below it, which the model would else read as the pattern's own
// component's; where the component is seen for another one's; none for the
// pattern's own geometry (its origin's axes and planes too).
std::optional<QString> unnamedPickOccurrence(const SelectionItem& item, const CommandState& state,
                                             const CommandContext& context) {
  const QString started = str(state.object(kPatternHome), "component");
  const QString home = started.isEmpty() ? QStringLiteral("C0") : started;
  // Faces and edges come from the view and the Browser with the occurrence
  // that places their body, unless that is the root's. A sketch or a
  // construction feature is in the component it was made in.
  const bool ofBody = item.kind == SelectKind::Face || item.kind == SelectKind::Edge;
  if (!ofBody && !item.owner.startsWith(QLatin1Char('F'))) {
    return std::nullopt;
  }
  const QString component = ofBody ? QStringLiteral("C0") : featureComponent(item.owner, context);
  if (component == home) {
    return std::nullopt;
  }
  if (component == QStringLiteral("C0")) {
    return QString();
  }
  const QString seen = seenOccurrence(component, context);
  return seen.isEmpty() ? std::nullopt : std::optional<QString>(seen);
}

// A pick of a pattern of components picked on another occurrence
// (mitcad#3111): its occurrence goes to the definition's `key`, so that
// the model carries the axis, path or plane into the pattern's component;
// "" for the root's (mitcad#6494). An unchanged pick of a loaded pattern
// keeps what it was stored with.
void addPickOccurrence(QJsonObject& def, const QString& key, const QString& input, const CommandState& state,
                       const CommandContext& context) {
  const Selection& picked = state.items(input);
  if (!componentsMode(state) || picked.isEmpty()) {
    return;
  }
  const QJsonObject loaded = state.object(kLoadedPicks);
  if (loaded.contains(input)) {
    if (loaded.value(input).isString()) {
      def.insert(key, loaded.value(input));
    }
    return;
  }
  const SelectionItem& item = picked.first();
  const std::optional<QString> occurrence =
      item.occurrence.isEmpty() ? unnamedPickOccurrence(item, state, context) : std::optional<QString>(item.occurrence);
  if (occurrence) {
    def.insert(key, *occurrence);
  }
}

// A stored reference shown with the occurrence it was picked on.
SelectionItem pickOf(const QJsonValue& reference, const QJsonValue& occurrence, const CommandContext& context) {
  SelectionItem item = itemOf(reference, context);
  if (occurrence.isString()) {
    item.occurrence = occurrence.toString();
  }
  return item;
}

// The component a Rectangular Pattern works in, kept in a hidden input
// (mitcad#6559): the active one for a new pattern, the feature's own in an
// edit.
const QString kPatternComponent = QStringLiteral("pattern_component");

InputDef patternComponentInput() {
  return textInput(kPatternComponent, QString()).withVisible([](const CommandState&) { return false; });
}

// The component of the edited pattern `feature`; the root's when the model
// cannot say.
QString componentOfPattern(const QJsonObject& feature, const CommandContext& context) {
  if (!feature.contains(QStringLiteral("uid"))) {
    return QStringLiteral("C0");
  }
  try {
    return context
        .queryObject({{QStringLiteral("query"), QStringLiteral("feature")},
                      {QStringLiteral("uid"), feature.value(QStringLiteral("uid"))}})
        .value(QStringLiteral("component"))
        .toString(QStringLiteral("C0"));
  } catch (const std::exception&) {
    return QStringLiteral("C0");
  }
}

// An origin plane, axis or point. Picked without an occurrence it is the
// active component's own (component_origin::originComponent), not the
// root's as other geometry without one.
bool isOriginGeometry(const QString& uid) {
  static const QStringList origin{QStringLiteral("xy"), QStringLiteral("xz"), QStringLiteral("yz"),
                                  QStringLiteral("x"),  QStringLiteral("y"),  QStringLiteral("z"),
                                  QStringLiteral("origin")};
  return origin.contains(uid);
}

// The assembly's occurrences; empty when the model cannot say.
QJsonArray occurrencesOf(const CommandContext& context) {
  try {
    return context.queryObject({{QStringLiteral("query"), QStringLiteral("components")}})
        .value(QStringLiteral("occurrences"))
        .toArray();
  } catch (const std::exception&) {
    return QJsonArray();
  }
}

// The occurrence that places the pattern's component: its `context`, else
// the component's first placement; empty for the root.
QString patternFrame(const CommandState& state, const QJsonArray& tree) {
  const QString context = state.text(QStringLiteral("context"));
  const QString component = state.text(kPatternComponent);
  if (!context.isEmpty() || component.isEmpty() || component == QStringLiteral("C0")) {
    return context;
  }
  return frameOccurrenceOf(QStringList(), component, tree);
}

// The occurrence a From or a To Object of a pattern of components was
// picked on (mitcad#6559), as Move/Copy writes its points': the picked
// occurrence's path, "" for geometry of the root while the pattern works in
// a deeper component, none for geometry of the pattern's own component.
void addObjectOccurrence(QJsonObject& direction, const QString& key, const SelectionItem& picked,
                         const CommandState& state, const CommandContext& context) {
  if (!componentsMode(state) || (picked.occurrence.isEmpty() && isOriginGeometry(picked.owner))) {
    return;
  }
  const QJsonArray tree = occurrencesOf(context);
  const std::optional<QString> path = pickedOccurrenceToWrite(picked.occurrence, state.text(kPatternComponent),
                                                              patternFrame(state, tree), tree);
  if (path) {
    direction.insert(key + QStringLiteral("_occurrence"), *path);
  }
}

// A loaded From or To Object on the occurrence it was picked on; one of a
// pattern of components without a path is the pattern's own component's.
SelectionItem objectOf(const QJsonObject& direction, const QString& key, const CommandState& state,
                       const CommandContext& context) {
  const QJsonValue occurrence = direction.value(key + QStringLiteral("_occurrence"));
  SelectionItem item = pickOf(direction.value(key), occurrence, context);
  if (componentsMode(state) && !occurrence.isString()) {
    item.occurrence = patternFrame(state, occurrencesOf(context));
  }
  return item;
}

// The `context` of a pattern of components: a new one's where its component
// is seen when that is not the first occurrence (setPatternHome), a loaded
// one's as it was, none when it had none.
void addContext(QJsonObject& def, const CommandState& state) {
  const QString context = state.text(QStringLiteral("context"));
  if (componentsMode(state) && !context.isEmpty()) {
    def.insert(QStringLiteral("context"), context);
  }
}

// Placement of a pattern of components (mitcad#3111): by the command's own
// rows (Directions, Axis, Path) or Follow Pattern, at the instances of an
// existing pattern (a fastener set at every hole of a hole pattern).
QString ownPlacement() { return QStringLiteral("own"); }
QString followPlacement() { return QStringLiteral("follow"); }

bool follows(const CommandState& state) {
  return componentsMode(state) && state.choice(QStringLiteral("placement")) == followPlacement();
}

// The command's own rows: shown unless the components follow a pattern.
bool ownRows(const CommandState& state) { return !follows(state); }

// The Placement row and the Pattern to Follow pick; `own` names the
// command's own placement (Directions, Axis, Path). A pattern components
// can follow: Rectangular, Circular or Path Pattern, or Pattern at Points
// (no mirror: its copy is not moved and turned); PatternFollow.hpp, which
// also keeps a refused feature query from leaving the pointer's handler
// (mitcad#4158, mitcad#4206).
QVector<InputDef> followInputs(const CommandContext& context, const QString& own) {
  return {
      choiceInput(QStringLiteral("placement"), QObject::tr("Placement"),
                  {{ownPlacement(), own}, {followPlacement(), QStringLiteral("Follow Pattern")}}, ownPlacement())
          .withTooltip(QObject::tr("Follow Pattern: a copy at every instance of an existing pattern, such as a "
                                   "pattern of holes"))
          .withVisible(componentsMode),
      selectionInput(QStringLiteral("follow"), QObject::tr("Pattern to Follow"), SelectKind::Feature | SelectKind::Face,
                     1, 1)
          .withTooltip(QObject::tr("A pattern in the timeline, or a face of one of its copies"))
          .withAccepts([&context](const SelectionItem& item) { return followablePick(item, context); })
          .withConvert([](const SelectionItem& item) {
            return SelectionItem{SelectKind::Feature, followedFeature(item), QString(), QString(), item.occurrence};
          })
          .withVisible(follows),
  };
}

// The pattern followed, with the occurrence that places its component
// (where it is picked, else where its component is seen, "" for the root's:
// unnamedPickOccurrence()); a failure when none is picked. A pattern of the
// own component is followed without one; an unchanged loaded one keeps what
// it was stored with.
void addFollow(QJsonObject& def, const CommandState& state, const CommandContext& model, Built& result) {
  if (!follows(state)) {
    return;
  }
  const Selection& picked = state.items(QStringLiteral("follow"));
  if (picked.isEmpty()) {
    result = Built::failure(QObject::tr("Select the pattern the components follow."), QStringLiteral("follow"));
    return;
  }
  QJsonObject follow{{QStringLiteral("feature"), picked.first().owner}};
  addPickOccurrence(follow, QStringLiteral("occurrence"), QStringLiteral("follow"), state, model);
  def.insert(QStringLiteral("follow"), follow);
}

// A loaded pattern that follows another shows Follow Pattern and it.
void loadFollow(const QJsonObject& feature, CommandState& state) {
  const QJsonObject follow = feature.value(QStringLiteral("follow")).toObject();
  if (follow.isEmpty()) {
    state.setChoice(QStringLiteral("placement"), ownPlacement());
    return;
  }
  state.setChoice(QStringLiteral("placement"), followPlacement());
  state.setItems(QStringLiteral("follow"),
                 {SelectionItem{SelectKind::Feature, follow.value(QStringLiteral("feature")).toString(), QString(),
                                QString(), follow.value(QStringLiteral("occurrence")).toString()}});
  keepLoadedPick(state, QStringLiteral("follow"), follow.value(QStringLiteral("occurrence")));
}

// The Pattern Type from the selection made before the command
// (mitcad#1290), shared by the four commands of `patternObjects()`: a
// preselected timeline feature, or a face a feature made, went to the
// hidden Features input, so the panel starts with Pattern Type Features
// and the feature in Objects; a body keeps Bodies.
void choosePatternTypeOnPreselection(CommandDef& def) {
  def.preselected = [](const Selection&, CommandState& state, const CommandContext&) {
    choosePreselectedPatternType(state);
  };
}

// The selection input in use, for the objects' middle.
QString objectsKey(const CommandState& state) {
  return state.choice(QStringLiteral("object_type"));
}

QJsonObject objectsOf(const CommandState& state, Built& error) {
  const QString type = state.choice(QStringLiteral("object_type"));
  const Selection& items = state.items(type);
  if (type == QStringLiteral("bodies")) {
    return {{QStringLiteral("type"), type}, {QStringLiteral("bodies"), bodyUids(items)}};
  }
  if (type == QStringLiteral("features")) {
    QJsonArray features;
    for (const SelectionItem& item : items) {
      features.append(item.owner);
    }
    return {{QStringLiteral("type"), type}, {QStringLiteral("features"), features}};
  }
  // Components (mitcad#3111): the occurrences' paths, each once.
  if (type == QStringLiteral("components")) {
    QJsonArray occurrences;
    for (const SelectionItem& item : items) {
      if (!occurrences.contains(item.occurrence)) {
        occurrences.append(item.occurrence);
      }
    }
    return {{QStringLiteral("type"), type}, {QStringLiteral("occurrences"), occurrences}};
  }
  const QString body = oneBody(items, error, QStringLiteral("faces"));
  return {{QStringLiteral("type"), type},
          {QStringLiteral("body"), body},
          {QStringLiteral("faces"), names(items, SelectKind::Face)}};
}

void addCompute(QJsonObject& def, const CommandState& state) {
  const QString compute = state.choice(QStringLiteral("compute"));
  const QString type = state.choice(QStringLiteral("object_type"));
  if ((type == QStringLiteral("features") || type == QStringLiteral("faces")) && compute != QStringLiteral("adjust")) {
    def.insert(QStringLiteral("compute"), compute);
  }
}

void loadObjects(const QJsonObject& feature, CommandState& state, const CommandContext& context) {
  const QJsonObject objects = feature.value(QStringLiteral("objects")).toObject();
  const QString type = str(objects, "type");
  state.setChoice(QStringLiteral("object_type"), type);
  // Its component; the context of one of components is its own, below.
  setPatternHome(state, featureComponent(feature.value(QStringLiteral("uid")), context), context);
  if (type == QStringLiteral("bodies")) {
    state.setItems(type, bodiesOf(objects.value(QStringLiteral("bodies")).toArray()));
  } else if (type == QStringLiteral("features")) {
    Selection items;
    for (const QJsonValue& uid : objects.value(QStringLiteral("features")).toArray()) {
      items.append({SelectKind::Feature, uid.toString(), QString(), QString()});
    }
    state.setItems(type, items);
  } else if (type == QStringLiteral("components")) {
    // Components (mitcad#3111), with the kept context, or none.
    Selection items;
    for (const QJsonValue& path : objects.value(QStringLiteral("occurrences")).toArray()) {
      items.append(SelectionItem{SelectKind::Component, QString(), QString(), QString(), path.toString()});
    }
    state.setItems(type, items);
    state.setText(QStringLiteral("context"), feature.value(QStringLiteral("context")).toString());
  } else {
    Selection items;
    for (const QJsonValue& face : objects.value(QStringLiteral("faces")).toArray()) {
      items.append(itemOf(QJsonObject{{QStringLiteral("body"), objects.value(QStringLiteral("body"))},
                                      {QStringLiteral("face"), face}},
                          context));
    }
    state.setItems(type, items);
  }
  state.setChoice(QStringLiteral("compute"), feature.value(QStringLiteral("compute")).toString(QStringLiteral("adjust")));
}

// The suppressed instances (P9): element numbers in a text ("2, 5"), and a
// dot at each instance in the view that a click turns off and on.
// Element 0 is the original.
QList<int> suppressedOf(const CommandState& state) {
  QList<int> numbers;
  for (const QString& part : state.text(QStringLiteral("suppressed")).split(QLatin1Char(','), Qt::SkipEmptyParts)) {
    bool ok = false;
    const int number = part.trimmed().toInt(&ok);
    if (ok && !numbers.contains(number)) {
      numbers.append(number);
    }
  }
  return numbers;
}

InputDef suppressedInput() {
  return textInput(QStringLiteral("suppressed"), QObject::tr("Suppressed"), QString())
      .withTooltip(QObject::tr("Copies left out, by number, like 2, 5: click the dots in the view"))
      .withToggles([](const CommandState& state, const CommandContext&, const QJsonObject& preview) {
        // Each dot where the model says its element is (mitcad#3050): at
        // the copy as built (an Adjust copy rebuilt at its place included),
        // at the original moved there while the element is suppressed.
        std::vector<Manipulator> toggles;
        const QList<int> off = suppressedOf(state);
        const std::vector<std::optional<gp_Pnt>> points = elementPointsOf(preview);
        for (std::size_t i = 1; i < points.size(); ++i) {
          if (!points[i]) {
            continue;
          }
          const int element = static_cast<int>(i);
          Manipulator toggle;
          toggle.kind = Manipulator::Kind::Toggle;
          toggle.origin = *points[i];
          toggle.element = element;
          toggle.on = !off.contains(element);
          toggles.push_back(toggle);
        }
        return toggles;
      });
}

void addSuppressed(QJsonObject& def, const CommandState& state) {
  QJsonArray numbers;
  for (const int number : suppressedOf(state)) {
    numbers.append(number);
  }
  if (!numbers.isEmpty()) {
    def.insert(QStringLiteral("suppressed_elements"), numbers);
  }
}

void loadSuppressed(const QJsonObject& feature, CommandState& state) {
  QStringList numbers;
  for (const QJsonValue& number : feature.value(QStringLiteral("suppressed_elements")).toArray()) {
    numbers << QString::number(number.toInt());
  }
  state.setText(QStringLiteral("suppressed"), numbers.join(QStringLiteral(", ")));
}

// Where the handles start: the original's place the model reports in the
// preview (mitcad#3144: a joined feature's own extrusion, not the body
// faces it merged into, the same place as the copies' dots of
// mitcad#3050), the picked objects' middle before a preview.
std::optional<gp_Pnt> seedOf(const CommandState& state, const CommandContext& model, const QJsonObject& preview) {
  return patternSeedOf(preview, centerOf(state.items(objectsKey(state)), model));
}

// Rectangular Pattern's Layout in use (mitcad#3209): Two Sides only while
// Direction 2 is picked, Grid otherwise.
QString layoutIn(const CommandState& state) {
  return state.items(QStringLiteral("direction2")).isEmpty() ? gridLayout() : state.choice(QStringLiteral("layout"));
}

// A direction's Direction Type (choice input `type`) as it is built: one
// direction in a two-sided layout, which hides the choice.
QString builtDirectionType(const CommandState& state, const QString& type) {
  return directionTypeIn(layoutIn(state), state.choice(type));
}

// An arrow from the original's place along an axis input, against it while
// the check input `flip` is on and the direction is not symmetric (choice
// input `type`). The value is signed: a handle dragged past the original
// gives a negative distance.
std::function<std::optional<Manipulator>(const CommandState&, const CommandContext&, const QJsonObject&)>
alongAxis(const QString& axis, const QString& flip, const QString& type) {
  return [axis, flip, type](const CommandState& state, const CommandContext& model,
                            const QJsonObject& preview) -> std::optional<Manipulator> {
    const Selection& axisItems = state.items(axis);
    const auto center = seedOf(state, model, preview);
    if (axisItems.isEmpty() || !center) {
      return std::nullopt;
    }
    const auto line = axisOf(axisItems.first(), model);
    if (!line) {
      return std::nullopt;
    }
    return arrow(*center,
                 flipApplies(builtDirectionType(state, type), state.checked(flip)) ? line->second.Reversed()
                                                                                    : line->second);
  };
}

// A ring about an axis input's line through the foot of the original's
// place, its reference toward that place: a circular pattern's Total Angle
// about that axis.
std::function<std::optional<Manipulator>(const CommandState&, const CommandContext&, const QJsonObject&)>
ringAbout(const QString& id) {
  return [id](const CommandState& state, const CommandContext& model,
              const QJsonObject& preview) -> std::optional<Manipulator> {
    const Selection& axis = state.items(id);
    const auto center = seedOf(state, model, preview);
    if (axis.isEmpty() || !center) {
      return std::nullopt;
    }
    const auto line = axisOf(axis.first(), model);
    if (!line) {
      return std::nullopt;
    }
    const gp_Vec along(line->second);
    const gp_Vec out(line->first, *center);
    const gp_Pnt foot = line->first.Translated(along * out.Dot(along));
    Manipulator m = ring(foot, line->second);
    if (foot.Distance(*center) > 1e-9) {
      m.reference = gp_Dir(gp_Vec(foot, *center));
    }
    return m;
  };
}

InputDef lineInput(const QString& id, const QString& name, int min) {
  return selectionInput(id, name, SelectKind::Axis | SelectKind::Edge | SelectKind::SketchCurve, min, 1)
      .withTooltip(QObject::tr("An axis, a straight edge or a sketch line"))
      .withAccepts([](const SelectionItem& item) { return item.kind == SelectKind::Axis || isLine(item); });
}

// ---------------------------------------------------------------------------
// Increments, Boundary and copies placed by hand (mitcad#5440; app/COMMANDS.md
// "Pattern increments, boundary and overrides")

const QString kOverrides = QStringLiteral("overrides");

// A label with a direction's suffix: "Distance Step", "Distance Step 2".
QString withSuffix(const QString& name, const QString& suffix) {
  return suffix.isEmpty() ? name : QStringLiteral("%1 %2").arg(name, suffix);
}

// The parameters a parameter step can name: the design's user parameters
// and the features' dimensions ("d33 (Extrude4 Distance)"), not the
// values a sketch measures nor texts. The model refuses one of the
// pattern's own values.
Choices stepParameterChoices(const CommandContext& context) {
  Choices choices;
  QJsonArray parameters;
  try {
    parameters = context.queryArray(QStringLiteral("parameters"));
  } catch (const std::exception&) {
  }
  for (const QJsonValue& value : parameters) {
    const QJsonObject parameter = value.toObject();
    if (parameter.value(QStringLiteral("kind")).toString() == QStringLiteral("reference") ||
        parameter.value(QStringLiteral("unit")).toString() == QStringLiteral("text")) {
      continue;
    }
    const QString name = parameter.value(QStringLiteral("name")).toString();
    const QString comment = parameter.value(QStringLiteral("comment")).toString();
    choices.append({name, comment.isEmpty() ? name : QStringLiteral("%1 (%2)").arg(name, comment)});
  }
  return choices;
}

bool featuresPicked(const CommandState& state) {
  return state.whole().choice(QStringLiteral("object_type")) == QStringLiteral("features");
}

// A direction's increments (suffix "" or "2", "3"; the id's number `n`):
// Distance Step (a circular pattern's Angle Step) where `stepShown` says,
// Size per Step (%), and Parameter Steps for features, all where `shown`
// says. Value fields, any number or expression, either sign, no preset.
QVector<InputDef> incrementInputs(const QString& n, const QString& suffix, bool angular,
                                  const std::function<bool(const CommandState&)>& shown,
                                  const std::function<bool(const CommandState&)>& stepShown,
                                  const CommandContext& context) {
  InputDef step = angular ? valueInput(QStringLiteral("angle_step") + n, withSuffix(QObject::tr("Angle Step"), suffix),
                                       ValueKind::Angle, QStringLiteral("0 deg"))
                                .withTooltip(QObject::tr("Added to the angle between copies at each step after the "
                                                         "first; negative closes them up"))
                          : valueInput(QStringLiteral("distance_step") + n,
                                       withSuffix(QObject::tr("Distance Step"), suffix), ValueKind::Length,
                                       QStringLiteral("0 mm"))
                                .withTooltip(QObject::tr("Added to the spacing at each step after the first; "
                                                         "negative closes the copies up"));
  step.withVisible([shown, stepShown](const CommandState& s) { return shown(s) && stepShown(s); });
  return {
      step,
      valueInput(QStringLiteral("size_step") + n,
                 suffix.isEmpty() ? QObject::tr("Size per Step (%)") : QObject::tr("Size per Step %1 (%)").arg(suffix),
                 ValueKind::Unitless, QStringLiteral("100"))
          .withTooltip(QObject::tr("Each copy's size as a share of the one before it; 100: the same size"))
          .withVisible(shown),
      listInput(QStringLiteral("param_steps") + n, withSuffix(QObject::tr("Parameter Steps"), suffix),
                {choiceInput(QStringLiteral("parameter"), QObject::tr("Parameter"), {}, QString())
                     .withChoices([&context](const CommandState&) { return stepParameterChoices(context); })
                     .withTooltip(QObject::tr("The parameter each copy steps")),
                 valueInput(QStringLiteral("step"), QObject::tr("Step"), ValueKind::Unitless, QStringLiteral("0"))
                     .withTooltip(QObject::tr("Added at each step, in the parameter's unit; either sign"))},
                QObject::tr("Add Parameter"), QObject::tr("Parameter %1"), 0)
          .withRowsOnOneLine(QStringLiteral("+"))
          .withTooltip(QObject::tr("Parameters each copy is built with, stepped along the direction"))
          .withVisible([shown](const CommandState& s) { return shown(s) && featuresPicked(s); }),
  };
}

// Writes a direction's increments into `holder`: the Distance Step (key
// `stepKey`) when shown, the Size per Step, and the parameter steps of
// features, each only when it is not the field's default, so that a
// pattern without increments saves as before. Returns the key of a
// parameter step without its parameter, else nothing.
QString addIncrements(QJsonObject& holder, const CommandState& state, const QString& n, const QString& stepKey,
                      bool stepShown) {
  const QString step = stepKey + n;
  if (stepShown && !isDefaultStep(state.expression(step), state.value(step), 0.0)) {
    holder.insert(stepKey, state.expression(step));
  }
  const QString size = QStringLiteral("size_step") + n;
  if (!isDefaultStep(state.expression(size), state.value(size), 100.0)) {
    holder.insert(QStringLiteral("size_step"), state.expression(size));
  }
  if (!featuresPicked(state)) {
    return QString();
  }
  const QString list = QStringLiteral("param_steps") + n;
  QJsonArray steps;
  for (int i = 0; i < state.rows(list); ++i) {
    const CommandState row = state.row(list, i);
    const QString parameter = row.choice(QStringLiteral("parameter"));
    if (parameter.isEmpty()) {
      return CommandState::rowKey(list, i, QStringLiteral("parameter"));
    }
    steps.append(QJsonObject{{QStringLiteral("parameter"), parameter},
                             {QStringLiteral("step"), row.expression(QStringLiteral("step"))}});
  }
  if (!steps.isEmpty()) {
    holder.insert(QStringLiteral("param_steps"), steps);
  }
  return QString();
}

// Shows a direction's stored increments.
void loadIncrements(const QJsonObject& holder, CommandState& state, const QString& n, const QString& stepKey,
                    const QJsonObject& feature, const CommandContext& context) {
  loadValue(state, stepKey + n, holder.value(stepKey), feature, context);
  loadValue(state, QStringLiteral("size_step") + n, holder.value(QStringLiteral("size_step")), feature, context);
  const QString list = QStringLiteral("param_steps") + n;
  const QJsonArray steps = holder.value(QStringLiteral("param_steps")).toArray();
  state.setRows(list, static_cast<int>(steps.size()));
  for (int i = 0; i < static_cast<int>(steps.size()); ++i) {
    const QJsonObject step = steps.at(i).toObject();
    state.setChoice(CommandState::rowKey(list, i, QStringLiteral("parameter")),
                    step.value(QStringLiteral("parameter")).toString());
    loadValue(state, CommandState::rowKey(list, i, QStringLiteral("step")), step.value(QStringLiteral("step")), feature,
              context);
  }
}

// The cell of a pattern's element (its steps along the directions), from
// the panel's quantities and Direction Types; empty when not known.
using CellOf = std::function<QJsonArray(int element, const CommandState& state)>;

// The first override waiting for its copy (its Copy empty); -1 when none.
int waitingOverride(const CommandState& state) {
  for (int i = 0; i < state.rows(kOverrides); ++i) {
    if (state.row(kOverrides, i).text(QStringLiteral("copy")).trimmed().isEmpty()) {
      return i;
    }
  }
  return -1;
}

// Suppressed whose dots also pick the copy of an override waiting for one
// (mitcad#5440): while a row of Overrides has no copy, a click on a dot
// fills its Copy instead of leaving the copy out.
InputDef suppressedInput(const CellOf& cellOf) {
  return suppressedInput().withOnToggle([cellOf](int element, CommandState& state) {
    const int row = waitingOverride(state);
    if (row >= 0) {
      const QJsonArray cell = cellOf(element, state);
      if (!cell.isEmpty()) {
        state.setText(CommandState::rowKey(kOverrides, row, QStringLiteral("copy")), cellText(cell));
      }
      return;
    }
    state.setText(QStringLiteral("suppressed"), toggledNumbers(state.text(QStringLiteral("suppressed")), element));
  });
}

// A whole quantity from a value field; 0 when it is not a number yet.
int quantityIn(const CommandState& state, const QString& key) {
  const double value = state.value(key);
  return std::isfinite(value) && value >= 1.0 && value < 1e6 ? static_cast<int>(std::lround(value)) : 0;
}

// The Overrides rows (mitcad#5440): each a copy picked by its steps (Copy,
// filled by a click on its dot), its own offsets or angles about the axes
// (`offsets`: lengths for Rectangular Pattern, angles for Circular), and
// its turn about its place.
InputDef overridesInput(const std::vector<InputDef>& offsets, const std::function<bool(const CommandState&)>& shown) {
  std::vector<InputDef> children{
      textInput(QStringLiteral("copy"), QObject::tr("Copy"), QString())
          .withPlaceholder(QObject::tr("Click a dot"))
          .withTooltip(QObject::tr("The copy's steps along the directions, like 2, 1: click its dot in the view"))};
  children.insert(children.end(), offsets.begin(), offsets.end());
  children.push_back(valueInput(QStringLiteral("angle"), QObject::tr("Angle"), ValueKind::Angle, QStringLiteral("0 deg"))
                         .withTooltip(QObject::tr("Turns the copy about its place")));
  return listInput(kOverrides, QObject::tr("Overrides"), children, QObject::tr("Add Override"),
                   QObject::tr("Override %1"), 0)
      .withTooltip(QObject::tr("Copies placed by hand: their own offset and angle, no increments"))
      .withVisible(shown);
}

// Writes the overrides: each copy's cell, offsets (key `offsetsKey`,
// `offsetIds` the fields shown) and angle, the zero ones left out.
// Returns the key of a row whose Copy is not a copy, else nothing.
QString addOverrides(QJsonObject& def, const CommandState& state, const QString& offsetsKey,
                     const QStringList& offsetIds) {
  QJsonArray overrides;
  for (int i = 0; i < state.rows(kOverrides); ++i) {
    const CommandState row = state.row(kOverrides, i);
    const QJsonArray cell = cellOf(row.text(QStringLiteral("copy")));
    if (cell.isEmpty()) {
      return CommandState::rowKey(kOverrides, i, QStringLiteral("copy"));
    }
    QJsonObject over{{QStringLiteral("cell"), cell}};
    QJsonArray offsets;
    int kept = 0;
    for (int d = 0; d < offsetIds.size(); ++d) {
      const QString id = offsetIds.at(d);
      offsets.append(row.expression(id));
      if (!isDefaultStep(row.expression(id), row.value(id), 0.0)) {
        kept = d + 1;
      }
    }
    while (offsets.size() > kept) {
      offsets.removeLast();
    }
    if (!offsets.isEmpty()) {
      over.insert(offsetsKey, offsets);
    }
    if (!isDefaultStep(row.expression(QStringLiteral("angle")), row.value(QStringLiteral("angle")), 0.0)) {
      over.insert(QStringLiteral("angle"), row.expression(QStringLiteral("angle")));
    }
    overrides.append(over);
  }
  if (!overrides.isEmpty()) {
    def.insert(kOverrides, overrides);
  }
  return QString();
}

// Shows the stored overrides.
void loadOverrides(const QJsonObject& feature, CommandState& state, const QString& offsetsKey,
                   const QStringList& offsetIds, const CommandContext& context) {
  const QJsonArray overrides = feature.value(kOverrides).toArray();
  state.setRows(kOverrides, static_cast<int>(overrides.size()));
  for (int i = 0; i < static_cast<int>(overrides.size()); ++i) {
    const QJsonObject over = overrides.at(i).toObject();
    state.setText(CommandState::rowKey(kOverrides, i, QStringLiteral("copy")),
                  cellText(over.value(QStringLiteral("cell")).toArray()));
    const QJsonArray offsets = over.value(offsetsKey).toArray();
    for (int d = 0; d < offsetIds.size() && d < static_cast<int>(offsets.size()); ++d) {
      loadValue(state, CommandState::rowKey(kOverrides, i, offsetIds.at(d)), offsets.at(d), feature, context);
    }
    loadValue(state, CommandState::rowKey(kOverrides, i, QStringLiteral("angle")), over.value(QStringLiteral("angle")),
              feature, context);
  }
}

// "Added rectangular pattern of 1 bodies: <its options>" (mitcad#545: the
// definition's Direction Types and Distance Type, for the log).
QString describePattern(const char* kind, const CommandState& state, const Built& built) {
  const QString options = built.error.isEmpty() ? patternOptionsText(built.def) : QString();
  return QStringLiteral("Added %1 pattern of %2 %3%4")
      .arg(QString::fromLatin1(kind))
      .arg(state.items(objectsKey(state)).size())
      .arg(state.choice(QStringLiteral("object_type")),
           options.isEmpty() ? QString() : QStringLiteral(": ") + options);
}

} // namespace

// ---------------------------------------------------------------------------
// A pattern of a mounted component (mitcad#4374): Build's repeat

namespace {

// The component Build mounted that the picked occurrences place, when they
// all place that one: a pattern of it is Build's repeat (`build_mount_edit`
// with `repeat`: each copy its own component, joint, holes and screws), not
// shared copies. Empty for anything else.
QString mountedPicked(const CommandState& state, const CommandContext& model) {
  if (state.choice(QStringLiteral("object_type")) != QStringLiteral("components")) {
    return QString();
  }
  const Selection& items = state.items(QStringLiteral("components"));
  QString component;
  for (const SelectionItem& item : items) {
    const QString placed = build::componentAt(item.occurrence, model);
    if (placed.isEmpty() || (!component.isEmpty() && placed != component)) {
      return QString();
    }
    component = placed;
  }
  if (component.isEmpty()) {
    return QString();
  }
  try {
    const QJsonObject mounts = model.queryObject({{QStringLiteral("query"), QStringLiteral("build_mounts")}});
    for (const QJsonValue& value : mounts.value(QStringLiteral("mounts")).toArray()) {
      if (value.toObject().value(QStringLiteral("component")).toString() == component) {
        return component;
      }
    }
  } catch (const std::exception&) {
  }
  return QString();
}

// A Rectangular, Circular Pattern, Pattern on Path or Mirror of a mounted
// component (mitcad#4374; Rectangular too since mitcad#4606, which was
// Build's repeat of Direction 1 only): the definition the feature would have, given to
// `build_mount_edit` as its `pattern`, so that the model mounts each copy
// where the pattern puts it (its own component, joint, holes and screws, on
// the profile side it lands on) instead of adding the feature. A definition
// that is not complete yet stays the panel's message.
Built mountedPattern(const QString& component, const Built& built, const char* kind) {
  if (!built.error.isEmpty()) {
    return built;
  }
  const QJsonObject command{{QStringLiteral("cmd"), QStringLiteral("build_mount_edit")},
                            {QStringLiteral("component"), component},
                            {QStringLiteral("pattern"), built.def}};
  qDebug().noquote() << QStringLiteral("%1: %2 mounted by Build where the pattern puts it")
                            .arg(QString::fromLatin1(kind), component);
  return Built::of(QJsonObject{{QStringLiteral("label"), QObject::tr("Pattern Mounted Component")},
                               {QStringLiteral("commands"), QJsonArray{command}}});
}

// The pattern's definition as built, or for Components that all place one
// mounted component, Build's mount of each copy (mountedPattern).
Built mountedOr(const Built& result, const CommandState& state, const CommandContext& model, const char* kind) {
  const QString mounted = mountedPicked(state, model);
  return mounted.isEmpty() ? result : mountedPattern(mounted, result, kind);
}

} // namespace

// ---------------------------------------------------------------------------
// Rectangular Pattern

CommandDef rectangularPatternCommand(const CommandContext& context) {
  CommandDef def;
  def.id = QStringLiteral("solid.rectangular_pattern");
  def.name = QObject::tr("Rectangular Pattern");
  def.icon = QStringLiteral("rectangular-pattern");
  def.tooltip = QObject::tr("Copies in rows, columns and layers along up to three directions");
  def.keywords = {QStringLiteral("array"), QStringLiteral("linear pattern"), QStringLiteral("copy")};
  def.featureType = QStringLiteral("rectangular_pattern");
  // Components that follow a pattern (mitcad#3111) hide the direction rows.
  const auto second = [](const CommandState& s) {
    return ownRows(s) && !s.items(QStringLiteral("direction2")).isEmpty();
  };
  // Layout Two Sides (mitcad#3209): Direction 2 is a second run from the
  // original, one way each, no Direction 3.
  const auto twoSided = [](const CommandState& s) { return layoutIn(s) == twoSidedLayout(); };
  const auto grid = [twoSided](const CommandState& s) { return ownRows(s) && !twoSided(s); };
  // Direction 3 (mitcad#1446): a 3D grid; its rows as Direction 2's.
  const auto third = [twoSided](const CommandState& s) {
    return ownRows(s) && !s.items(QStringLiteral("direction3")).isEmpty() && !twoSided(s);
  };
  // Flip only for a direction of one way (mitcad#545): a symmetric one has
  // copies on both sides.
  // A pattern to an object (mitcad#3316) measures its distance: no
  // distance row and no Flip (the object gives the way).
  const auto measured = [](const CommandState& s) { return ownRows(s) && !patternsToObject(s); };
  const auto flipShown = [measured](const char* suffix) {
    const QString type = QStringLiteral("direction_type") + QString::fromLatin1(suffix);
    return [type, measured](const CommandState& s) {
      return measured(s) && builtDirectionType(s, type) != symmetricDirection();
    };
  };
  const auto always = [](const CommandState& s) { return ownRows(s); };
  def.inputs = patternObjects();
  choosePatternTypeOnPreselection(def);
  startInActiveComponent(def);
  // The hover text names the Pattern Type first (mitcad#1235).
  def.keyInputs = {QStringLiteral("object_type")};
  // Components: along the directions or Follow Pattern (mitcad#3111).
  def.inputs += followInputs(context, QStringLiteral("Directions"));
  def.inputs += {
      rectangularDistanceTypeInput().withVisible(ownRows),
      lineInput(QStringLiteral("direction1"), QObject::tr("Direction 1"), 1).withVisible(ownRows),
      directionTypeInput(QStringLiteral("direction_type1"), QObject::tr("Direction Type")).withVisible(grid),
      valueInput(QStringLiteral("quantity1"), QObject::tr("Quantity"), ValueKind::Unitless, QStringLiteral("3"))
          .withStepMinimum(1)
          .withTooltip(QObject::tr("How many along Direction 1, the original counted"))
          .withVisible(ownRows),
      lengthInput(QStringLiteral("distance1"), QString())
          .withTooltip(QObject::tr("Copy to copy, or first to last; 0 with a Parameter Step and no Distance Step: "
                                   "the steps place them"))
          .withVisible(measured)
          .withPreviewManipulator(alongAxis(QStringLiteral("direction1"), QStringLiteral("flip1"),
                                     QStringLiteral("direction_type1"))),
  };
  def.inputs += toObjectInputs(QStringLiteral("1"), QString(), always);
  def.inputs += {
      flipInput(QStringLiteral("flip1"), QObject::tr("Flip"))
          .withTooltip(QObject::tr("Copies against the direction"))
          .withVisible(flipShown("1")),
      lineInput(QStringLiteral("direction2"), QObject::tr("Direction 2"), 0)
          .withTooltip(QObject::tr("A second direction; none: one row"))
          .withVisible(ownRows),
      choiceInput(QStringLiteral("layout"), QObject::tr("Layout"),
                  {{gridLayout(), QStringLiteral("Grid")}, {twoSidedLayout(), QStringLiteral("Two Sides")}},
                  gridLayout())
          .withTooltip(QObject::tr("Grid: copies in rows and columns; Two Sides: Direction 2 as a second run "
                                   "from the original"))
          .withVisible(second),
      directionTypeInput(QStringLiteral("direction_type2"), QObject::tr("Direction Type 2"))
          .withVisible([second, grid](const CommandState& s) { return second(s) && grid(s); }),
      valueInput(QStringLiteral("quantity2"), QObject::tr("Quantity 2"), ValueKind::Unitless, QStringLiteral("2")).withStepMinimum(1)
          .withTooltip(QObject::tr("How many along Direction 2, the original counted"))
          .withVisible(second),
      lengthInput(QStringLiteral("distance2"), QStringLiteral("2"))
          .withTooltip(QObject::tr("Copy to copy, or first to last; 0 with a Parameter Step and no Distance Step: "
                                   "the steps place them"))
          .withVisible([second, measured](const CommandState& s) { return second(s) && measured(s); })
          .withPreviewManipulator(alongAxis(QStringLiteral("direction2"), QStringLiteral("flip2"),
                                     QStringLiteral("direction_type2"))),
  };
  def.inputs += toObjectInputs(QStringLiteral("2"), QStringLiteral("2"), second);
  def.inputs += {
      flipInput(QStringLiteral("flip2"), QObject::tr("Flip 2"))
          .withTooltip(QObject::tr("Copies against the second direction"))
          .withVisible([second, shown = flipShown("2")](const CommandState& s) { return second(s) && shown(s); }),
      lineInput(QStringLiteral("direction3"), QObject::tr("Direction 3"), 0)
          .withTooltip(QObject::tr("A third direction; none: one layer"))
          .withVisible(grid),
      directionTypeInput(QStringLiteral("direction_type3"), QObject::tr("Direction Type 3")).withVisible(third),
      valueInput(QStringLiteral("quantity3"), QObject::tr("Quantity 3"), ValueKind::Unitless, QStringLiteral("2")).withStepMinimum(1)
          .withTooltip(QObject::tr("How many along Direction 3, the original counted"))
          .withVisible(third),
      lengthInput(QStringLiteral("distance3"), QStringLiteral("3"))
          .withTooltip(QObject::tr("Copy to copy, or first to last; 0 with a Parameter Step and no Distance Step: "
                                   "the steps place them"))
          .withVisible([third, measured](const CommandState& s) { return third(s) && measured(s); })
          .withPreviewManipulator(alongAxis(QStringLiteral("direction3"), QStringLiteral("flip3"),
                                     QStringLiteral("direction_type3"))),
  };
  def.inputs += toObjectInputs(QStringLiteral("3"), QStringLiteral("3"), third);
  def.inputs += {
      flipInput(QStringLiteral("flip3"), QObject::tr("Flip 3"))
          .withTooltip(QObject::tr("Copies against the third direction"))
          .withVisible([third, shown = flipShown("3")](const CommandState& s) { return third(s) && shown(s); }),
      // Join (mitcad#5483): as Circular Pattern's.
      operationInput(QObject::tr("Join the copies to their original body where they touch")),
      // A click on a dot also picks an override's copy (mitcad#5440).
      suppressedInput(CellOf([](int element, const CommandState& state) {
        const bool twoSided = layoutIn(state) == twoSidedLayout();
        QVector<int> quantities;
        QVector<bool> symmetric;
        for (const char* n : {"1", "2", "3"}) {
          const QString suffix = QString::fromLatin1(n);
          if (suffix != QStringLiteral("1") &&
              (state.items(QStringLiteral("direction") + suffix).isEmpty() ||
               (suffix == QStringLiteral("3") && twoSided))) {
            break;
          }
          quantities << quantityIn(state, QStringLiteral("quantity") + suffix);
          symmetric << (builtDirectionType(state, QStringLiteral("direction_type") + suffix) == symmetricDirection());
        }
        return quantities.contains(0) ? QJsonArray() : elementCell(element, quantities, symmetric, twoSided);
      })),
  };
  // Increments, Boundary and Overrides (mitcad#5440), after the rows that
  // were there: of bodies, features and faces placed by the directions
  // (not components).
  const auto placed = [](const CommandState& s) { return ownRows(s) && !componentsMode(s); };
  const auto spaced = [](const CommandState& s) {
    return s.choice(QStringLiteral("distance_type")) == QStringLiteral("spacing");
  };
  QVector<InputDef> increments = incrementInputs(QStringLiteral("1"), QString(), false, placed, spaced, context);
  increments.first().withHeading(QObject::tr("Increments"));
  increments += incrementInputs(
      QStringLiteral("2"), QStringLiteral("2"), false,
      [second, placed](const CommandState& s) { return second(s) && placed(s); }, spaced, context);
  increments += incrementInputs(
      QStringLiteral("3"), QStringLiteral("3"), false,
      [third, placed](const CommandState& s) { return third(s) && placed(s); }, spaced, context);
  // Size per Step across the pattern only (mitcad#5710): in the plane of
  // Directions 1 and 2, each copy keeping its depth or height.
  increments += checkInput(QStringLiteral("size_step_in_plane"), QObject::tr("Scale Across the Pattern Only"), false)
                    .withTooltip(QObject::tr("Size per Step only across Directions 1 and 2: a cut keeps its depth"))
                    .withVisible([second, placed](const CommandState& s) { return second(s) && placed(s); });
  def.inputs += increments;
  def.inputs += {
      selectionInput(QStringLiteral("boundary"), QObject::tr("Boundary"), SelectKind::Face | SelectKind::Profile, 0, 1)
          .withoutMeshes()
          .withAccepts([](const SelectionItem& item) { return item.kind == SelectKind::Profile || isPlanar(item); })
          .withEmptyText(QObject::tr("None"))
          .withHeading(QObject::tr("Boundary and overrides"))
          .withTooltip(QObject::tr("A planar face or a sketch profile: copies whose place lies outside it are left "
                                   "out"))
          .withVisible(placed),
      overridesInput(
          {valueInput(QStringLiteral("offset1"), QObject::tr("Offset"), ValueKind::Length, QStringLiteral("0 mm"))
               .withTooltip(QObject::tr("Moves the copy along Direction 1 from its even place")),
           valueInput(QStringLiteral("offset2"), QObject::tr("Offset 2"), ValueKind::Length, QStringLiteral("0 mm"))
               .withTooltip(QObject::tr("Moves the copy along Direction 2 from its even place"))
               .withVisible([](const CommandState& s) { return !s.whole().items(QStringLiteral("direction2")).isEmpty(); }),
           valueInput(QStringLiteral("offset3"), QObject::tr("Offset 3"), ValueKind::Length, QStringLiteral("0 mm"))
               .withTooltip(QObject::tr("Moves the copy along Direction 3 from its even place"))
               .withVisible([](const CommandState& s) {
                 return !s.whole().items(QStringLiteral("direction3")).isEmpty() &&
                        layoutIn(s.whole()) != twoSidedLayout();
               })},
          placed),
      patternComponentInput(),
  };
  forgetChangedPicks(def); // the inputs are complete here
  def.enabled = [&context] { return hasBodies(context); };
  def.init = [started = def.init](CommandState& state, const CommandContext& model) {
    started(state, model); // startInActiveComponent, above
    state.setText(kPatternComponent, activeComponentUid(model));
  };

  // The model keeps one signed distance per direction (mitcad#447): Flip
  // negates the distance that is built, and a loaded pattern shows its
  // stored signed distance with Flip off. A symmetric direction hides Flip
  // and builds the distance as typed (mitcad#545): its copies lie on both
  // sides, and only an even quantity's extra copy follows the sign.
  // A mounted component's pattern mounts each copy where it lands
  // (mitcad#4374, mitcad#4606: `build_mount_edit`'s `pattern`): each copy
  // its own component, joint, holes and screws, Build's repeat when they
  // all lie along its own side; previewed where they land.
  def.modelCommandWhen = [&context](const CommandState& state) { return !mountedPicked(state, context).isEmpty(); };
  def.previewModelCommands = true;
  def.build = [](const CommandState& state, const CommandContext& model) {
    Built result;
    const QJsonObject objects = objectsOf(state, result);
    if (!result.error.isEmpty()) {
      return result;
    }
    // Components that follow a pattern (mitcad#3111) keep the hidden
    // direction rows as they are, spaced (To Object would ask for hidden
    // picks), Direction 1 the X axis when none is picked.
    const bool toObject = patternsToObject(state) && !follows(state);
    // A parameter step without its parameter (mitcad#5440).
    QString missing;
    const auto direction = [&state, &model, toObject, &missing](const char* suffix) {
      const QString n = QString::fromLatin1(suffix);
      const QString type = builtDirectionType(state, QStringLiteral("direction_type") + n);
      const Selection& picked = state.items(QStringLiteral("direction") + n);
      QJsonObject d{{QStringLiteral("axis"), picked.isEmpty() ? QJsonValue(QStringLiteral("x")) : picked.first().reference()},
                    {QStringLiteral("quantity"), state.expression(QStringLiteral("quantity") + n)}};
      // An axis picked on another occurrence (mitcad#3111).
      addPickOccurrence(d, QStringLiteral("occurrence"), QStringLiteral("direction") + n, state, model);
      if (toObject) {
        // Measured from From to To Object (mitcad#3316); the build checks
        // both are picked. Those of a pattern of components with the
        // occurrences they are picked on (mitcad#6559).
        for (const char* key : {"from", "to"}) {
          const QString name = QString::fromLatin1(key);
          const SelectionItem& object = state.items(name + n).first();
          d.insert(name, object.reference());
          addObjectOccurrence(d, name, object, state, model);
        }
        if (nonZero(state, QStringLiteral("offset") + n)) {
          d.insert(QStringLiteral("offset"), state.expression(QStringLiteral("offset") + n));
        }
      } else {
        const QString distance = state.expression(QStringLiteral("distance") + n);
        d.insert(QStringLiteral("distance"),
                 flipApplies(type, state.checked(QStringLiteral("flip") + n)) ? negated(distance) : distance);
      }
      setDirectionType(d, type);
      // Its increments (mitcad#5440): not for components; the Distance
      // Step with Distance Type Spacing.
      if (!componentsMode(state)) {
        const QString unnamed =
            addIncrements(d, state, n, QStringLiteral("distance_step"),
                          state.choice(QStringLiteral("distance_type")) == QStringLiteral("spacing"));
        if (missing.isEmpty()) {
          missing = unnamed;
        }
      }
      return d;
    };
    // Two Sides (mitcad#3209): two runs from the original, no third
    // direction.
    const QString layout = layoutIn(state);
    const bool third = layout != twoSidedLayout() && !state.items(QStringLiteral("direction3")).isEmpty();
    if (toObject) {
      for (const char* n : {"1", "2", "3"}) {
        const QString suffix = QString::fromLatin1(n);
        if ((suffix == QStringLiteral("2") && state.items(QStringLiteral("direction2")).isEmpty()) ||
            (suffix == QStringLiteral("3") && !third)) {
          continue;
        }
        if (state.items(QStringLiteral("from") + suffix).isEmpty()) {
          return Built::failure(QObject::tr("Select the face, edge or point to measure from."),
                                QStringLiteral("from") + suffix);
        }
        if (state.items(QStringLiteral("to") + suffix).isEmpty()) {
          return Built::failure(QObject::tr("Select the object the last copy reaches."),
                                QStringLiteral("to") + suffix);
        }
      }
    }
    const QString distanceType = patternsToObject(state) && follows(state) ? QStringLiteral("spacing")
                                                                           : state.choice(QStringLiteral("distance_type"));
    result.def = {{QStringLiteral("type"), QStringLiteral("rectangular_pattern")},
                  {QStringLiteral("objects"), objects},
                  {QStringLiteral("direction1"), direction("1")},
                  {QStringLiteral("distance_type"), distanceType}};
    if (!state.items(QStringLiteral("direction2")).isEmpty()) {
      result.def.insert(QStringLiteral("direction2"), direction("2"));
      // Scale Across the Pattern Only (mitcad#5710); left out when off.
      setSizeStepMode(result.def,
                      !componentsMode(state) && state.checked(QStringLiteral("size_step_in_plane")));
    }
    setLayout(result.def, layout);
    if (third) {
      result.def.insert(QStringLiteral("direction3"), direction("3"));
    }
    if (!missing.isEmpty()) {
      return Built::failure(QObject::tr("Choose the parameter of each parameter step."), missing);
    }
    // The Boundary and the Overrides (mitcad#5440), not for components.
    if (!componentsMode(state) && !follows(state)) {
      const Selection& boundary = state.items(QStringLiteral("boundary"));
      if (!boundary.isEmpty()) {
        const SelectionItem& item = boundary.first();
        result.def.insert(QStringLiteral("boundary"),
                          item.kind == SelectKind::Profile
                              ? QJsonObject{{QStringLiteral("type"), QStringLiteral("profile")},
                                            {QStringLiteral("profile"), item.reference()}}
                              : QJsonObject{{QStringLiteral("type"), QStringLiteral("face")},
                                            {QStringLiteral("face"), item.reference()}});
      }
      const QString unpicked =
          addOverrides(result.def, state, QStringLiteral("offsets"),
                       {QStringLiteral("offset1"), QStringLiteral("offset2"), QStringLiteral("offset3")});
      if (!unpicked.isEmpty()) {
        return Built::failure(QObject::tr("Click the dot of the copy to override, or type its steps (2, 1)."),
                              unpicked);
      }
    }
    setPatternOperation(result.def, state.choice(QStringLiteral("object_type")),
                        state.choice(QStringLiteral("operation")));
    addCompute(result.def, state);
    addSuppressed(result.def, state);
    setCellNames(result.def, state.choice(QStringLiteral("object_type")), state);
    // Components (mitcad#3111): the context and the pattern followed.
    addContext(result.def, state);
    addFollow(result.def, state, model, result);
    return mountedOr(result, state, model, "Rectangular Pattern");
  };

  // An imported or saved pattern shows its stored Direction Types and
  // Distance Type (mitcad#545), and its Layout (mitcad#3209).
  def.load = [](const QJsonObject& feature, CommandState& state, const CommandContext& context) {
    loadObjects(feature, state, context);
    // The component the edited pattern works in (mitcad#6559).
    state.setText(kPatternComponent, componentOfPattern(feature, context));
    state.setChoice(QStringLiteral("distance_type"),
                    feature.value(QStringLiteral("distance_type")).toString(QStringLiteral("spacing")));
    state.setChoice(QStringLiteral("layout"), layoutOf(feature));
    for (const char* n : {"1", "2", "3"}) {
      const QString suffix = QString::fromLatin1(n);
      const QJsonObject d = feature.value(QStringLiteral("direction") + suffix).toObject();
      if (d.isEmpty()) {
        continue;
      }
      // With the occurrence it is picked on (mitcad#3111).
      state.setItems(QStringLiteral("direction") + suffix,
                     {pickOf(d.value(QStringLiteral("axis")), d.value(QStringLiteral("occurrence")), context)});
      keepLoadedPick(state, QStringLiteral("direction") + suffix, d.value(QStringLiteral("occurrence")));
      state.setChoice(QStringLiteral("direction_type") + suffix, directionTypeOf(d));
      loadCount(state, QStringLiteral("quantity") + suffix, d.value(QStringLiteral("quantity")), feature, context);
      loadValue(state, QStringLiteral("distance") + suffix, d.value(QStringLiteral("distance")), feature, context);
      state.setChecked(QStringLiteral("flip") + suffix, false);
      // To Object (mitcad#3316): the objects measured from and to, and
      // the offset.
      for (const char* key : {"from", "to"}) {
        const QString name = QString::fromLatin1(key);
        const QJsonValue reference = d.value(name);
        if (!reference.isUndefined() && !reference.isNull()) {
          state.setItems(name + suffix, {objectOf(d, name, state, context)});
        }
      }
      loadValue(state, QStringLiteral("offset") + suffix, d.value(QStringLiteral("offset")), feature, context);
      // Its increments (mitcad#5440).
      loadIncrements(d, state, suffix, QStringLiteral("distance_step"), feature, context);
    }
    // Scale Across the Pattern Only (mitcad#5710).
    state.setChecked(QStringLiteral("size_step_in_plane"), scalesAcrossPatternOnly(feature));
    state.setChoice(QStringLiteral("operation"), patternOperationOf(feature));
    loadSuppressed(feature, state);
    loadCellNames(feature, state);
    loadFollow(feature, state);
    // The Boundary and the Overrides (mitcad#5440).
    const QJsonObject boundary = feature.value(QStringLiteral("boundary")).toObject();
    if (!boundary.isEmpty()) {
      const QJsonValue reference = boundary.value(boundary.value(QStringLiteral("type")).toString() ==
                                                          QStringLiteral("profile")
                                                      ? QStringLiteral("profile")
                                                      : QStringLiteral("face"));
      state.setItems(QStringLiteral("boundary"), {itemOf(reference, context)});
    }
    loadOverrides(feature, state, QStringLiteral("offsets"),
                  {QStringLiteral("offset1"), QStringLiteral("offset2"), QStringLiteral("offset3")}, context);
  };

  def.canEdit = [&context](const QJsonObject& feature) {
    for (const char* key : {"direction1", "direction2", "direction3"}) {
      const QJsonObject d = feature.value(QLatin1String(key)).toObject();
      if (!d.isEmpty() && !isShowable(d.value(QStringLiteral("axis")), context)) {
        return false;
      }
      // To Object's picks (mitcad#3316).
      for (const char* pick : {"from", "to"}) {
        const QJsonValue reference = d.value(QLatin1String(pick));
        if (!reference.isUndefined() && !reference.isNull() && !isShowable(reference, context)) {
          return false;
        }
        // The root's origin in a pattern of a deeper component
        // (mitcad#6559): the row would show that component's own.
        const QJsonValue occurrence = d.value(QLatin1String(pick) + QStringLiteral("_occurrence"));
        if (occurrence.isString() && occurrence.toString().isEmpty() && isOriginGeometry(reference.toString()) &&
            componentOfPattern(feature, context) != QStringLiteral("C0")) {
          return false;
        }
      }
    }
    // A Boundary face the panel can show (mitcad#5440).
    const QJsonObject boundary = feature.value(QStringLiteral("boundary")).toObject();
    if (boundary.value(QStringLiteral("type")).toString() == QStringLiteral("face") &&
        !isShowable(boundary.value(QStringLiteral("face")), context)) {
      return false;
    }
    return true;
  };

  def.describe = [build = def.build](const CommandState& state, const CommandContext& model) {
    return describePattern("rectangular", state, build(state, model));
  };
  return def;
}

// ---------------------------------------------------------------------------
// Circular Pattern

CommandDef circularPatternCommand(const CommandContext& context) {
  CommandDef def;
  def.id = QStringLiteral("solid.circular_pattern");
  def.name = QObject::tr("Circular Pattern");
  def.icon = QStringLiteral("circular-pattern");
  def.tooltip = QObject::tr("Copies about an axis");
  def.keywords = {QStringLiteral("array"), QStringLiteral("polar pattern"), QStringLiteral("radial")};
  def.featureType = QStringLiteral("circular_pattern");
  // Axis 2 (mitcad#1588): the copies turned again about a second axis; its
  // rows stay hidden until it is picked, as Rectangular Pattern's
  // Direction 2 rows do.
  // Components that follow a pattern (mitcad#3111) hide the axis rows.
  const auto second = [](const CommandState& s) {
    return ownRows(s) && !s.items(QStringLiteral("axis2")).isEmpty();
  };
  def.inputs = patternObjects();
  choosePatternTypeOnPreselection(def);
  startInActiveComponent(def);
  // The hover text names the Pattern Type first (mitcad#1235).
  def.keyInputs = {QStringLiteral("object_type")};
  // Components: about the axis or Follow Pattern (mitcad#3111).
  def.inputs += followInputs(context, QStringLiteral("Axis"));
  def.inputs += {
      selectionInput(QStringLiteral("axis"), QObject::tr("Axis"), kAxisKinds, 1, 1)
          .withTooltip(QObject::tr("An axis, a straight or circular edge, a sketch line or a "
                                   "cylindrical face"))
          .withAccepts(isAxial)
          .withVisible(ownRows),
      valueInput(QStringLiteral("quantity"), QObject::tr("Quantity"), ValueKind::Unitless, QStringLiteral("4"))
          .withStepMinimum(1)
          .withTooltip(QObject::tr("How many about the axis, the original counted"))
          .withVisible(ownRows),
      valueInput(QStringLiteral("angle"), QObject::tr("Total Angle"), ValueKind::Angle, QStringLiteral("360 deg"))
          .withPreviewManipulator(ringAbout(QStringLiteral("axis")))
          .withTooltip(QObject::tr("The angle the copies spread over; a full turn spaces them evenly; 0: Parameter "
                                   "Steps place them"))
          .withVisible(ownRows),
      // The angle centred on the originals (mitcad#545); a full turn is the
      // same either way.
      checkInput(QStringLiteral("symmetric"), QObject::tr("Symmetric"), false)
          .withTooltip(QObject::tr("Copies on both sides of the original, the angle centered on it"))
          .withVisible(ownRows),
      selectionInput(QStringLiteral("axis2"), QObject::tr("Axis 2"), kAxisKinds, 0, 1)
          .withTooltip(QObject::tr("A second axis the copies turn about again; none: one axis"))
          .withAccepts(isAxial)
          .withVisible(ownRows),
      valueInput(QStringLiteral("quantity2"), QObject::tr("Quantity 2"), ValueKind::Unitless, QStringLiteral("2"))
          .withStepMinimum(1)
          .withTooltip(QObject::tr("How many about the second axis, the original counted"))
          .withVisible(second),
      valueInput(QStringLiteral("angle2"), QObject::tr("Total Angle 2"), ValueKind::Angle, QStringLiteral("360 deg"))
          .withTooltip(QObject::tr("The angle the copies spread over about the second axis; a full turn: evenly; "
                                   "0: steps place them"))
          .withVisible(second)
          .withPreviewManipulator(ringAbout(QStringLiteral("axis2"))),
      checkInput(QStringLiteral("symmetric2"), QObject::tr("Symmetric 2"), false)
          .withTooltip(QObject::tr("Copies on both sides about the second axis, the angle centered on them"))
          .withVisible(second),
      // Join (mitcad#2617): the copies of a body joined to it where they
      // touch, as Mirror's; a sheet metal body's copies one sheet.
      operationInput(QObject::tr("Join the copies to their original body where they touch")),
      // A click on a dot also picks an override's copy (mitcad#5440).
      suppressedInput(CellOf([](int element, const CommandState& state) {
        // A full turn has no copies before the original.
        const auto full = [&state](const char* angle) {
          constexpr double kTurn = 6.283185307179586;
          return std::abs(std::abs(state.value(QString::fromLatin1(angle))) - kTurn) <= 1e-9;
        };
        QVector<int> quantities{quantityIn(state, QStringLiteral("quantity"))};
        QVector<bool> symmetric{state.checked(QStringLiteral("symmetric")) && !full("angle")};
        if (!state.items(QStringLiteral("axis2")).isEmpty()) {
          quantities << quantityIn(state, QStringLiteral("quantity2"));
          symmetric << (state.checked(QStringLiteral("symmetric2")) && !full("angle2"));
        }
        return quantities.contains(0) ? QJsonArray() : elementCell(element, quantities, symmetric, false);
      })),
  };
  // Increments and Overrides (mitcad#5440), after the rows that were
  // there: not for components.
  const auto placed = [](const CommandState& s) { return ownRows(s) && !componentsMode(s); };
  const auto always = [](const CommandState&) { return true; };
  QVector<InputDef> increments = incrementInputs(QStringLiteral("1"), QString(), true, placed, always, context);
  increments.first().withHeading(QObject::tr("Increments"));
  increments += incrementInputs(
      QStringLiteral("2"), QStringLiteral("2"), true,
      [second, placed](const CommandState& s) { return second(s) && placed(s); }, always, context);
  def.inputs += increments;
  def.inputs += overridesInput(
      {valueInput(QStringLiteral("offset1"), QObject::tr("Offset"), ValueKind::Angle, QStringLiteral("0 deg"))
           .withTooltip(QObject::tr("Turns the copy further about the axis from its even place")),
       valueInput(QStringLiteral("offset2"), QObject::tr("Offset 2"), ValueKind::Angle, QStringLiteral("0 deg"))
           .withTooltip(QObject::tr("Turns the copy further about the second axis from its even place"))
           .withVisible([](const CommandState& s) { return !s.whole().items(QStringLiteral("axis2")).isEmpty(); })},
      placed);
  forgetChangedPicks(def); // the inputs are complete here
  def.enabled = [&context] { return hasBodies(context); };
  // A mounted component's pattern is Build's mount of each copy
  // (mitcad#4374): its own component, joint, holes and screws.
  def.modelCommandWhen = [&context](const CommandState& state) { return !mountedPicked(state, context).isEmpty(); };
  def.previewModelCommands = true; // the copies where they land (mitcad#4606)

  def.build = [](const CommandState& state, const CommandContext& model) {
    Built result;
    const QJsonObject objects = objectsOf(state, result);
    if (!result.error.isEmpty()) {
      return result;
    }
    // Components that follow a pattern (mitcad#3111) keep the hidden axis
    // rows, the Z axis when none is picked.
    const Selection& axis = state.items(QStringLiteral("axis"));
    result.def = {{QStringLiteral("type"), QStringLiteral("circular_pattern")},
                  {QStringLiteral("objects"), objects},
                  {QStringLiteral("axis"), axis.isEmpty() ? QJsonValue(QStringLiteral("z")) : axis.first().reference()},
                  {QStringLiteral("quantity"), state.expression(QStringLiteral("quantity"))},
                  {QStringLiteral("angle"), state.expression(QStringLiteral("angle"))}};
    // An axis picked on another occurrence (mitcad#3111).
    addPickOccurrence(result.def, QStringLiteral("axis_occurrence"), QStringLiteral("axis"), state, model);
    if (state.checked(QStringLiteral("symmetric"))) {
      result.def.insert(QStringLiteral("symmetric"), true);
    }
    // The definition gets `axis2` only when a second axis is picked, so a
    // pattern without one saves as before.
    if (!state.items(QStringLiteral("axis2")).isEmpty()) {
      QJsonObject axis2{{QStringLiteral("axis"), state.items(QStringLiteral("axis2")).first().reference()},
                        {QStringLiteral("quantity"), state.expression(QStringLiteral("quantity2"))},
                        {QStringLiteral("angle"), state.expression(QStringLiteral("angle2"))}};
      if (state.checked(QStringLiteral("symmetric2"))) {
        axis2.insert(QStringLiteral("symmetric"), true);
      }
      addPickOccurrence(axis2, QStringLiteral("occurrence"), QStringLiteral("axis2"), state, model);
      // Its increments (mitcad#5440).
      if (!componentsMode(state)) {
        const QString missing = addIncrements(axis2, state, QStringLiteral("2"), QStringLiteral("angle_step"), true);
        if (!missing.isEmpty()) {
          return Built::failure(QObject::tr("Choose the parameter of each parameter step."), missing);
        }
      }
      result.def.insert(QStringLiteral("axis2"), axis2);
    }
    // The increments about the first axis and the Overrides (mitcad#5440),
    // not for components.
    if (!componentsMode(state)) {
      const QString missing = addIncrements(result.def, state, QStringLiteral("1"), QStringLiteral("angle_step"), true);
      if (!missing.isEmpty()) {
        return Built::failure(QObject::tr("Choose the parameter of each parameter step."), missing);
      }
      const QString unpicked = addOverrides(result.def, state, QStringLiteral("angles"),
                                            {QStringLiteral("offset1"), QStringLiteral("offset2")});
      if (!unpicked.isEmpty()) {
        return Built::failure(QObject::tr("Click the dot of the copy to override, or type its steps (2, 1)."),
                              unpicked);
      }
    }
    setPatternOperation(result.def, state.choice(QStringLiteral("object_type")),
                        state.choice(QStringLiteral("operation")));
    addCompute(result.def, state);
    addSuppressed(result.def, state);
    setCellNames(result.def, state.choice(QStringLiteral("object_type")), state);
    // Components (mitcad#3111): the context and the pattern followed.
    addContext(result.def, state);
    addFollow(result.def, state, model, result);
    return mountedOr(result, state, model, "Circular Pattern");
  };

  def.load = [](const QJsonObject& feature, CommandState& state, const CommandContext& context) {
    loadObjects(feature, state, context);
    loadFollow(feature, state);
    state.setItems(QStringLiteral("axis"), {pickOf(feature.value(QStringLiteral("axis")),
                                                   feature.value(QStringLiteral("axis_occurrence")), context)});
    keepLoadedPick(state, QStringLiteral("axis"), feature.value(QStringLiteral("axis_occurrence")));
    loadCount(state, QStringLiteral("quantity"), feature.value(QStringLiteral("quantity")), feature, context);
    loadValue(state, QStringLiteral("angle"), feature.value(QStringLiteral("angle")), feature, context);
    state.setChecked(QStringLiteral("symmetric"), feature.value(QStringLiteral("symmetric")).toBool());
    const QJsonObject axis2 = feature.value(QStringLiteral("axis2")).toObject();
    if (!axis2.isEmpty()) {
      state.setItems(QStringLiteral("axis2"), {pickOf(axis2.value(QStringLiteral("axis")),
                                                      axis2.value(QStringLiteral("occurrence")), context)});
      keepLoadedPick(state, QStringLiteral("axis2"), axis2.value(QStringLiteral("occurrence")));
      loadCount(state, QStringLiteral("quantity2"), axis2.value(QStringLiteral("quantity")), feature, context);
      loadValue(state, QStringLiteral("angle2"), axis2.value(QStringLiteral("angle")), feature, context);
      state.setChecked(QStringLiteral("symmetric2"), axis2.value(QStringLiteral("symmetric")).toBool());
      loadIncrements(axis2, state, QStringLiteral("2"), QStringLiteral("angle_step"), feature, context);
    }
    state.setChoice(QStringLiteral("operation"), patternOperationOf(feature));
    loadSuppressed(feature, state);
    loadCellNames(feature, state);
    // The increments and the Overrides (mitcad#5440).
    loadIncrements(feature, state, QStringLiteral("1"), QStringLiteral("angle_step"), feature, context);
    loadOverrides(feature, state, QStringLiteral("angles"), {QStringLiteral("offset1"), QStringLiteral("offset2")},
                  context);
  };

  def.canEdit = [&context](const QJsonObject& feature) {
    const QJsonObject axis2 = feature.value(QStringLiteral("axis2")).toObject();
    return isShowable(feature.value(QStringLiteral("axis")), context) &&
           (axis2.isEmpty() || isShowable(axis2.value(QStringLiteral("axis")), context));
  };

  def.describe = [build = def.build](const CommandState& state, const CommandContext& model) {
    return describePattern("circular", state, build(state, model));
  };
  return def;
}

// ---------------------------------------------------------------------------
// Pattern on Path

namespace {

// The path holds edges of a body (mitcad#2105): Tangent Chain applies.
bool pathHasEdges(const CommandState& state) {
  const Selection& items = state.items(QStringLiteral("path"));
  return std::any_of(items.begin(), items.end(),
                     [](const SelectionItem& item) { return item.kind == SelectKind::Edge; });
}

} // namespace

CommandDef pathPatternCommand(const CommandContext& context) {
  CommandDef def;
  def.id = QStringLiteral("solid.path_pattern");
  def.name = QObject::tr("Pattern on Path");
  def.icon = QStringLiteral("path-pattern");
  def.tooltip = QObject::tr("Copies along sketch curves, a chain of lines and arcs, or edges of a body");
  def.keywords = {QStringLiteral("array"), QStringLiteral("path pattern"), QStringLiteral("curve")};
  def.featureType = QStringLiteral("path_pattern");
  def.inputs = patternObjects();
  choosePatternTypeOnPreselection(def);
  startInActiveComponent(def);
  // The hover text names the Pattern Type first (mitcad#1235).
  def.keyInputs = {QStringLiteral("object_type")};
  // Components: along the path or Follow Pattern (mitcad#3111); following,
  // the path rows hide.
  def.inputs += followInputs(context, QStringLiteral("Path"));
  def.inputs += {
      // Several curves are a chain, joined end to end (mitcad#464).
      // Or an Intersection Curve (mitcad#1405), picked in the view or on the
      // timeline.
      // Or curves of a 3D sketch, or its route whole from the Browser or
      // the timeline (mitcad#1550).
      // Or edges of one body, joined end to end; with Tangent Chain one
      // edge brings the edges that continue it smoothly (mitcad#2105).
      selectionInput(QStringLiteral("path"), QObject::tr("Path"),
                     SelectKind::SketchCurve | SelectKind::Feature | SelectKind::Sketch | SelectKind::Edge, 1, 0)
          .withTooltip(QObject::tr("A sketch curve or a chain of them, an intersection curve, 3D sketch curves, or "
                                   "edges of a body"))
          .withHoverChain(SelectKind::Edge, QStringLiteral("tangent_chain"))
          .withAccepts([&context](const SelectionItem& item) {
            if (item.kind == SelectKind::Edge) {
              return true;
            }
            // A planar sketch gives lines, arcs and circles; a 3D sketch
            // any curve that is a path piece.
            if (item.kind == SelectKind::SketchCurve && !isLine(item) && !isCircular(item)) {
              return isSpatialSketch(item.owner, context) && spatialPathTakes(item, context);
            }
            return item.kind == SelectKind::SketchCurve || spatialPathTakes(item, context);
          })
          .withRefusedHint([&context](const SelectionItem& item, const CommandState&) {
            // A spline, an ellipse or another curve of a 2D sketch: the
            // pattern follows a 2D sketch's lines and arcs only
            // (PathChain::of_sketch, core/model/src/features/pattern.rs),
            // said in words rather than picking nothing (mitcad#2594).
            if (item.kind == SelectKind::SketchCurve && !isLine(item) && !isCircular(item) &&
                !isSpatialSketch(item.owner, context)) {
              return QObject::tr("Pattern on Path follows a sketch's lines, arcs and circles. To follow this curve, "
                                 "use it in a 3D sketch, or pick a body edge that runs along it.");
            }
            return spatialPathRefusal(item, context);
          })
          .withOnPick([](const SelectionItem& item, CommandState& state,
                         const CommandContext& model) { takeWholeRoute(item, state, model, QStringLiteral("path")); },
                      false)
          .withItemsText([](const Selection& items, const CommandState& state, const CommandContext& model) {
            return spatialRouteListing(items, false, keptPathReversed(state, QStringLiteral("path")), model,
                                       QStringLiteral("path"));
          })
          .withItemsWords([](const Selection& items, const CommandState& state, const CommandContext& model) {
            return spatialRouteWords(items, false, keptPathReversed(state, QStringLiteral("path")), model,
                                     QStringLiteral("path"));
          })
          .withVisible(ownRows),
      distanceTypeInput().withVisible(ownRows),
      directionTypeInput(QStringLiteral("direction_type"), QObject::tr("Direction Type")).withVisible(ownRows),
      valueInput(QStringLiteral("quantity"), QObject::tr("Quantity"), ValueKind::Unitless, QStringLiteral("3"))
          .withStepMinimum(1)
          .withTooltip(QObject::tr("How many along the path, the original counted"))
          .withVisible(ownRows),
      lengthInput(QStringLiteral("distance"), QString()).withVisible(ownRows),
      valueInput(QStringLiteral("start"), QObject::tr("Start Point"), ValueKind::Unitless, QStringLiteral("0"))
          .withTooltip(QObject::tr("Where the original is on the path, 0 at its start and 1 at its end"))
          .withVisible(ownRows),
      choiceInput(QStringLiteral("orientation"), QObject::tr("Orientation"),
                  {{QStringLiteral("identical"), QStringLiteral("Identical")},
                   {QStringLiteral("path"), QStringLiteral("Path Direction")}},
                  QStringLiteral("identical"))
          .withTooltip(QObject::tr("Identical: every copy turned as the original. Path Direction: copies turn as "
                                   "the path turns"))
          .withVisible(ownRows),
      // Flip stays while symmetric (mitcad#545): the definition keeps it, and
      // it puts an even quantity's extra copy at the other side.
      flipInput(QStringLiteral("flip"), QObject::tr("Flip"))
          .withTooltip(QObject::tr("Copies the other way along the path"))
          .withVisible(ownRows),
      // As Fillet's (mitcad#2105): shown while the path holds edges.
      checkInput(QStringLiteral("tangent_chain"), QObject::tr("Tangent Chain"), true)
          .withTooltip(QObject::tr("Also take the edges that continue the selected ones smoothly"))
          .withVisible([](const CommandState& s) { return ownRows(s) && pathHasEdges(s); }),
      // Join (mitcad#5483): as Circular Pattern's.
      operationInput(QObject::tr("Join the copies to their original body where they touch")),
      suppressedInput(),
  };
  // Increments along the path (mitcad#5440), after the rows that were
  // there: not for components; the Distance Step with Distance Type Spacing.
  {
    QVector<InputDef> increments = incrementInputs(
        QStringLiteral("1"), QString(), false, [](const CommandState& s) { return ownRows(s) && !componentsMode(s); },
        [](const CommandState& s) { return s.choice(QStringLiteral("distance_type")) == QStringLiteral("spacing"); },
        context);
    increments.first().withHeading(QObject::tr("Increments"));
    def.inputs += increments;
  }
  forgetChangedPicks(def); // the inputs are complete here
  def.enabled = [&context] { return hasBodies(context); };
  // A mounted component's pattern is Build's mount of each copy
  // (mitcad#4374); along its own side, evenly, Build's repeat.
  def.modelCommandWhen = [&context](const CommandState& state) { return !mountedPicked(state, context).isEmpty(); };
  def.previewModelCommands = true; // the copies where they land (mitcad#4606)

  // Where the run starts on the path and which way it goes (mitcad#3419):
  // each copy is the original carried as the path's point at Start Point
  // moves along the path, so a run that ends before the path's first bend
  // stands in a straight row beside the path. The preview marks that point,
  // an arrow the way the copies go (Flip turns it), the run's end and the
  // first bend.
  def.previewMarkers = [](const QJsonObject& report) {
    std::vector<PreviewMarker> markers;
    const std::optional<PathRunPlaces> run = pathRunOf(report);
    if (!run) {
      return markers;
    }
    markers.push_back({QObject::tr("Start Point"), run->start});
    if (run->direction) {
      // Drawn as an arrow without its label; the label names it in the log.
      markers.push_back({QObject::tr("Start Point"), run->start, *run->direction});
    }
    for (const std::optional<gp_Pnt>& end : {run->end, run->back}) {
      if (end) {
        markers.push_back({QObject::tr("End of run"), *end});
      }
    }
    if (run->bend) {
      markers.push_back({QObject::tr("First bend"), *run->bend});
    }
    return markers;
  };

  def.build = [](const CommandState& state, const CommandContext& context) {
    Built result;
    const QJsonObject objects = objectsOf(state, result);
    if (!result.error.isEmpty()) {
      return result;
    }
    const QString id = QStringLiteral("path");
    const Selection& curves = state.items(id);
    // Components that follow a pattern (mitcad#3111) with no path picked
    // keep a fixed line in its place (the path rows are hidden).
    QJsonValue path = QJsonObject{{QStringLiteral("start"), QJsonArray{0, 0, 0}},
                                  {QStringLiteral("end"), QJsonArray{1, 0, 0}}};
    if (!curves.isEmpty() || !follows(state)) {
      if (curves.isEmpty()) {
        return Built::failure(QObject::tr("Select the path."), id);
      }
      // A 3D sketch's curves or the sketch whole: its typed path, running
      // as an edited one ran (mitcad#1550).
      const bool spatial = !spatialOwner(curves, context).isEmpty() ||
                           (curves.size() == 1 && wholeSketchPick(curves.first()));
      path = spatial ? pathOf(curves, false, result, id, context, keptPathReversed(state, id))
             : curves.size() > 1 || curves.first().kind == SelectKind::Feature || curves.first().kind == SelectKind::Edge
                 ? pathOf(curves, false, result, id, PathPicks::CurveFeatures)
                 : curves.first().reference();
      if (!result.error.isEmpty()) {
        return result;
      }
    }
    result.def = {{QStringLiteral("type"), QStringLiteral("path_pattern")},
                  {QStringLiteral("objects"), objects},
                  {QStringLiteral("path"), path},
                  {QStringLiteral("quantity"), state.expression(QStringLiteral("quantity"))},
                  {QStringLiteral("distance"), state.expression(QStringLiteral("distance"))},
                  {QStringLiteral("distance_type"), state.choice(QStringLiteral("distance_type"))}};
    if (nonZero(state, QStringLiteral("start"))) {
      result.def.insert(QStringLiteral("start"), state.value(QStringLiteral("start")));
    }
    if (state.checked(QStringLiteral("flip"))) {
      result.def.insert(QStringLiteral("flip"), true);
    }
    if (state.choice(QStringLiteral("orientation")) == QStringLiteral("path")) {
      result.def.insert(QStringLiteral("along_path"), true);
    }
    if (pathHasEdges(state) && !state.checked(QStringLiteral("tangent_chain"))) {
      result.def.insert(QStringLiteral("tangent_chain"), false);
    }
    setDirectionType(result.def, state.choice(QStringLiteral("direction_type")));
    // Its increments (mitcad#5440), not for components.
    if (!componentsMode(state)) {
      const QString missing =
          addIncrements(result.def, state, QStringLiteral("1"), QStringLiteral("distance_step"),
                        state.choice(QStringLiteral("distance_type")) == QStringLiteral("spacing"));
      if (!missing.isEmpty()) {
        return Built::failure(QObject::tr("Choose the parameter of each parameter step."), missing);
      }
    }
    setPatternOperation(result.def, state.choice(QStringLiteral("object_type")),
                        state.choice(QStringLiteral("operation")));
    addCompute(result.def, state);
    addSuppressed(result.def, state);
    setCellNames(result.def, state.choice(QStringLiteral("object_type")), state);
    // Components (mitcad#3111): a sketch path picked on another
    // occurrence, the context and the pattern followed.
    addPickOccurrence(result.def, QStringLiteral("path_occurrence"), QStringLiteral("path"), state, context);
    addContext(result.def, state);
    addFollow(result.def, state, context, result);
    return mountedOr(result, state, context, "Pattern on Path");
  };

  def.load = [](const QJsonObject& feature, CommandState& state, const CommandContext& context) {
    loadObjects(feature, state, context);
    state.setChoice(QStringLiteral("operation"), patternOperationOf(feature));
    loadSuppressed(feature, state);
    loadCellNames(feature, state);
    loadFollow(feature, state);
    // Its increments (mitcad#5440).
    loadIncrements(feature, state, QStringLiteral("1"), QStringLiteral("distance_step"), feature, context);
    const QJsonValue path = feature.value(QStringLiteral("path"));
    if (path.toObject().contains(QStringLiteral("curves")) || path.toObject().contains(QStringLiteral("feature")) ||
        path.toObject().contains(QStringLiteral("edges"))) {
      state.setItems(QStringLiteral("path"), pathItems(path, context).value_or(Selection{}));
    } else if (!path.toObject().contains(QStringLiteral("start"))) {
      // (A pattern of components that follows another keeps a fixed
      // line, which the panel does not show, mitcad#3111.)
      state.setItems(QStringLiteral("path"), {itemOf(path, context)});
    }
    // A sketch path picked on another occurrence (mitcad#3111).
    const QJsonValue pathOccurrence = feature.value(QStringLiteral("path_occurrence"));
    if (pathOccurrence.isString()) {
      Selection items = state.items(QStringLiteral("path"));
      for (SelectionItem& item : items) {
        item.occurrence = pathOccurrence.toString();
      }
      state.setItems(QStringLiteral("path"), items);
    }
    keepLoadedPick(state, QStringLiteral("path"), pathOccurrence);
    // A 3D sketch's path keeps its direction (mitcad#1550).
    keepPathDirection(path, state, QStringLiteral("path"));
    state.setChoice(QStringLiteral("distance_type"),
                    feature.value(QStringLiteral("distance_type")).toString(QStringLiteral("spacing")));
    state.setChoice(QStringLiteral("direction_type"), directionTypeOf(feature));
    loadCount(state, QStringLiteral("quantity"), feature.value(QStringLiteral("quantity")), feature, context);
    loadValue(state, QStringLiteral("distance"), feature.value(QStringLiteral("distance")), feature, context);
    state.setText(QStringLiteral("start"), number(feature.value(QStringLiteral("start")).toDouble()));
    state.setChecked(QStringLiteral("flip"), feature.value(QStringLiteral("flip")).toBool());
    state.setChecked(QStringLiteral("tangent_chain"), feature.value(QStringLiteral("tangent_chain")).toBool(true));
    state.setChoice(QStringLiteral("orientation"), feature.value(QStringLiteral("along_path")).toBool()
                                                       ? QStringLiteral("path")
                                                       : QStringLiteral("identical"));
  };

  // A fixed line as the path has no input; a 3D sketch's path is its
  // curves (mitcad#1550); a body's path its edges (mitcad#2105).
  // Components that follow a pattern (mitcad#3111) need no path.
  def.canEdit = [](const QJsonObject& feature) {
    const QJsonObject path = feature.value(QStringLiteral("path")).toObject();
    return path.contains(QStringLiteral("sketch")) || path.contains(QStringLiteral("spatial_sketch")) ||
           path.contains(QStringLiteral("edges")) || feature.value(QStringLiteral("follow")).isObject();
  };

  def.describe = [build = def.build](const CommandState& state, const CommandContext& model) {
    return describePattern("path", state, build(state, model));
  };
  return def;
}

// ---------------------------------------------------------------------------
// Mirror

CommandDef mirrorCommand(const CommandContext& context) {
  CommandDef def;
  def.id = QStringLiteral("solid.mirror");
  def.name = QObject::tr("Mirror");
  def.icon = QStringLiteral("mirror");
  def.tooltip = QObject::tr("A mirror image about a plane");
  // A plain entry after the Pattern submenu, in its section (mitcad#579).
  def.keywords = {QStringLiteral("reflect"), QStringLiteral("symmetry")};
  def.featureType = QStringLiteral("mirror");
  def.inputs = patternObjects();
  choosePatternTypeOnPreselection(def);
  startInActiveComponent(def);
  def.inputs.first().label = QObject::tr("Type");
  def.inputs += {
      selectionInput(QStringLiteral("plane"), QObject::tr("Mirror Plane"), kPlaneKinds, 1, 1)
          .withTooltip(QObject::tr("The plane or planar face the objects are mirrored across"))
          .withAccepts(isPlanar),
      operationInput(QObject::tr("Join a mirrored body to its original where they touch")),
  };
  forgetChangedPicks(def); // the inputs are complete here
  def.enabled = [&context] { return hasBodies(context); };
  // Mirror across several planes one after another (mitcad#3095, GitHub
  // mitcad/Mitcad#896): Shift + click on OK adds this mirror and opens the
  // next with the Type, Operation and Compute Option just used, its object
  // and plane picks empty, so the original and its copy can be picked
  // together; each mirror stays one feature of one plane.
  def.okAgain = true;
  // A mounted component's mirror is Build's mount of its copy
  // (mitcad#4374): on the side of a profile the mirror puts it on.
  def.modelCommandWhen = [&context](const CommandState& state) { return !mountedPicked(state, context).isEmpty(); };
  def.previewModelCommands = true; // the copies where they land (mitcad#4606)

  def.build = [](const CommandState& state, const CommandContext& model) {
    Built result;
    const QJsonObject objects = objectsOf(state, result);
    if (!result.error.isEmpty()) {
      return result;
    }
    result.def = {{QStringLiteral("type"), QStringLiteral("mirror")},
                  {QStringLiteral("objects"), objects},
                  {QStringLiteral("plane"), state.items(QStringLiteral("plane")).first().reference()}};
    setPatternOperation(result.def, state.choice(QStringLiteral("object_type")),
                        state.choice(QStringLiteral("operation")));
    addCompute(result.def, state);
    // Components (mitcad#3111): a plane picked on another occurrence, and
    // the context.
    addPickOccurrence(result.def, QStringLiteral("plane_occurrence"), QStringLiteral("plane"), state, model);
    addContext(result.def, state);
    return mountedOr(result, state, model, "Mirror");
  };

  def.load = [](const QJsonObject& feature, CommandState& state, const CommandContext& context) {
    loadObjects(feature, state, context);
    state.setItems(QStringLiteral("plane"), {pickOf(feature.value(QStringLiteral("plane")),
                                                    feature.value(QStringLiteral("plane_occurrence")), context)});
    keepLoadedPick(state, QStringLiteral("plane"), feature.value(QStringLiteral("plane_occurrence")));
    state.setChoice(QStringLiteral("operation"), patternOperationOf(feature));
  };

  def.canEdit = [&context](const QJsonObject& feature) {
    return isShowable(feature.value(QStringLiteral("plane")), context);
  };

  def.describe = [](const CommandState& state, const CommandContext&) {
    return QStringLiteral("Added mirror of %1 %2")
        .arg(state.items(objectsKey(state)).size())
        .arg(state.choice(QStringLiteral("object_type")));
  };
  return def;
}

} // namespace mitcad::cmd
