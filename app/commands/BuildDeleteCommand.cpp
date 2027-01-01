// SPDX-License-Identifier: MIT
// Delete (mitcad#7845; app/command-notes/build-delete.md, the user guide's
// "Delete" of the Build tab): what goes is picked by clicks as Components,
// Bodies or Build Operations, all of them in one panel, and OK deletes them
// in one undo step. The model says what is where (`build_operations`), what
// goes along and what stays (`delete_set_plan`), and deletes the set
// (`delete_set`; reference/build.md, "Deleting Build operations"); nothing
// of it is decided here.
#include "BuildDeleteCommand.hpp"

#include <algorithm>
#include <exception>
#include <functional>
#include <memory>
#include <optional>
#include <utility>
#include <vector>

#include <QHash>
#include <QJsonArray>
#include <QJsonValue>
#include <QObject>
#include <QSet>
#include <QStringList>
#include <QtLogging>

#include "../browser/BrowserController.hpp"
#include "../browser/DependencyRows.hpp"
#include "../browser/DocumentHost.hpp"
#include "../build/BuildModel.hpp"
#include "../framework/Json.hpp"
#include "../framework/JointHighlight.hpp"
#include "../framework/Theme.hpp"
#include "CommandSupport.hpp"
#include "mcp/LogNames.hpp"

namespace mitcad {
namespace {

const QString kTake = QStringLiteral("take");
const QString kComponents = QStringLiteral("components");
const QString kBodies = QStringLiteral("bodies");
const QString kOperations = QStringLiteral("operations");
const cmd::Choices kTakes = {
    {kComponents, QString::fromLatin1(QT_TRANSLATE_NOOP("Choice", "Components"))},
    {kBodies, QString::fromLatin1(QT_TRANSLATE_NOOP("Choice", "Bodies"))},
    {kOperations, QString::fromLatin1(QT_TRANSLATE_NOOP("Choice", "Build Operations"))},
};

// The geometry of an item that stands for a Build operation: its owner is
// the operation's id, and the view has no such item.
const QString kOperation = QStringLiteral("operation");

bool isOperation(const SelectionItem& item) {
  return item.kind == SelectKind::Feature && item.geometry == kOperation;
}

SelectionItem operationItem(const QString& id) {
  return {SelectKind::Feature, id, QString(), kOperation};
}

SelectionItem componentItem(const QString& path) {
  return {SelectKind::Component, QString(), QString(), QString(), path};
}

// The design's Build operations and those at a place. Read again only when
// the design has changed: the hover asks at every move of the pointer. An
// inspection off the UI thread has no state of the design to tell that by
// and reads its own.
class Operations {
public:
  using List = std::shared_ptr<const QHash<QString, QJsonObject>>;

  List all(const CommandContext& model) {
    const auto state = model.modelState();
    if (!state) {
      return read(model);
    }
    renew(*state);
    if (!m_all) {
      m_all = read(model);
    }
    return m_all;
  }

  // The ids of the operations at a place, the most particular first.
  QStringList at(const QJsonObject& query, const CommandContext& model) {
    const auto state = model.modelState();
    const QByteArray key = compactJson(query);
    if (state) {
      renew(*state);
      if (const auto known = m_at.constFind(key); known != m_at.cend()) {
        return *known;
      }
    }
    QStringList ids;
    for (const QJsonValue& value : model.queryObject(query).value(kOperations).toArray()) {
      ids << str(value.toObject(), "id");
    }
    if (state) {
      if (m_at.size() > 500) {
        m_at.clear(); // the points of a long hover
      }
      m_at.insert(key, ids);
    }
    return ids;
  }

private:
  static List read(const CommandContext& model) {
    auto found = std::make_shared<QHash<QString, QJsonObject>>();
    const QJsonObject answer = model.queryObject({{QStringLiteral("query"), QStringLiteral("build_operations")}});
    for (const QJsonValue& value : answer.value(kOperations).toArray()) {
      found->insert(str(value.toObject(), "id"), value.toObject());
    }
    return found;
  }

  void renew(const CommandContext::ModelState& state) {
    if (!m_state || !(*m_state == state)) {
      m_state = state;
      m_all.reset();
      m_at.clear();
    }
  }

  std::optional<CommandContext::ModelState> m_state;
  List m_all;
  QHash<QByteArray, QStringList> m_at;
};

using SharedOperations = std::shared_ptr<Operations>;

// --- What a click takes

// The component an item is of and those that hold it, the innermost first.
Selection componentsAt(const SelectionItem& item) {
  Selection there;
  QStringList steps = item.occurrence.split(QLatin1Char('/'), Qt::SkipEmptyParts);
  while (!steps.isEmpty()) {
    there.append(componentItem(steps.join(QLatin1Char('/'))));
    steps.removeLast();
  }
  return there;
}

// A body is one also where its component is placed again: the one picked
// already, so that a click on either takes it out.
Selection bodiesAt(const SelectionItem& item, const CommandState& state) {
  const bool ofBody = item.kind == SelectKind::Body || item.kind == SelectKind::Face ||
                      item.kind == SelectKind::Edge || item.kind == SelectKind::Vertex;
  if (!ofBody || item.owner.isEmpty()) {
    return {};
  }
  for (const SelectionItem& picked : state.items(kBodies)) {
    if (picked.owner == item.owner) {
      return {picked};
    }
  }
  return {SelectionItem{SelectKind::Body, item.owner, QString(), QString(), item.occurrence}};
}

Selection operationsAt(const SelectionItem& item, const CommandContext& model, Operations& operations) {
  if (isOperation(item)) {
    return {item};
  }
  if (item.kind == SelectKind::Body && item.at && item.geometry != QStringLiteral("mesh")) {
    return {}; // in the view its faces say where on it the pointer is
  }
  QJsonObject query{{QStringLiteral("query"), QStringLiteral("build_operations")}};
  if (!item.occurrence.isEmpty()) {
    query.insert(QStringLiteral("occurrence"), item.occurrence);
  }
  if (item.kind == SelectKind::Feature) {
    query.insert(QStringLiteral("feature"), item.owner);
  } else if (item.kind == SelectKind::Face) {
    if (const QString feature = item.creatingFeature(); !feature.isEmpty()) {
      query.insert(QStringLiteral("feature"), feature);
    }
    if (item.at) {
      query.insert(QStringLiteral("point"), QJsonArray{(*item.at)[0], (*item.at)[1], (*item.at)[2]});
    }
    for (const char* end : {"a", "b"}) {
      if (item.name.endsWith(QStringLiteral(":end_") + QLatin1String(end))) {
        query.insert(QStringLiteral("end"), QLatin1String(end));
      }
    }
  } else if (item.kind == SelectKind::Body && item.occurrence.isEmpty()) {
    query.insert(QStringLiteral("feature"), item.owner.section(QLatin1Char('.'), 0, 0));
  }
  if (query.size() == 1) {
    return {};
  }
  QStringList ids;
  try {
    ids = operations.at(query, model);
  } catch (const std::exception& error) {
    // Gone from the design since the view drew it.
    qDebug().noquote() << QStringLiteral("Delete: no operations at %1: %2")
                              .arg(item.logDescription(), logname::text(modelText(error)));
    return {};
  }
  // A timeline cell of one mount of several: that mount before them all.
  if (item.geometry == QStringLiteral("mount")) {
    std::stable_partition(ids.begin(), ids.end(),
                          [](const QString& id) { return id.startsWith(QStringLiteral("mount:")); });
  }
  Selection there;
  for (const QString& id : std::as_const(ids)) {
    there.append(operationItem(id));
  }
  return there;
}

// --- What a pick is drawn as

QStringList textsOf(const QJsonObject& object, const char* key) {
  QStringList texts;
  for (const QJsonValue& value : object.value(QLatin1String(key)).toArray()) {
    texts << value.toString();
  }
  return texts;
}

// The faces of a derived part that `named` takes by their names, in an
// occurrence of its component.
void addPartFaces(Selection& drawn, const QString& part, const QString& occurrence, const CommandContext& model,
                  const std::function<bool(const QString& name)>& named) {
  const QJsonObject faces =
      model.queryObject({{QStringLiteral("query"), QStringLiteral("feature_faces")}, {QStringLiteral("uid"), part}});
  for (const QJsonValue& value : faces.value(QStringLiteral("bodies")).toArray()) {
    const QJsonObject on = value.toObject();
    for (const QString& name : textsOf(on, "names")) {
      if (named(name)) {
        drawn.append(SelectionItem{SelectKind::Face, str(on, "body"), name, QString(), occurrence});
      }
    }
  }
}

// Everything an operation made: its components, the faces of its features
// where the model says they stand (a hole of a mount in every occurrence of
// the profile, mitcad#7941), the faces of the ends it treats and of the cuts
// of its joint. A mount without holes and hardware made nothing that has
// faces: its joint's lines at the mounted component, which stays and is not
// drawn itself.
Selection drawnOperation(const QJsonObject& operation, const CommandContext& model) {
  Selection drawn;
  QHash<QString, QStringList> places; // of the components it worked on
  QSet<QString> made;
  for (const QJsonValue& value : operation.value(QStringLiteral("on")).toArray()) {
    places.insert(str(value.toObject(), "component"), textsOf(value.toObject(), "occurrences"));
  }
  const QStringList own = textsOf(operation, "occurrences");
  for (const QString& path : own) {
    drawn.append(componentItem(path));
  }
  for (const QJsonValue& value : operation.value(QStringLiteral("parts")).toArray()) {
    made.insert(str(value.toObject(), "component"));
    if (own.isEmpty()) {
      for (const QString& path : textsOf(value.toObject(), "occurrences")) {
        drawn.append(componentItem(path));
      }
    }
  }
  const auto placesOf = [&places](const QString& component) {
    const QStringList at = places.value(component);
    return at.isEmpty() ? QStringList{QString()} : at;
  };
  for (const QJsonValue& value : operation.value(QStringLiteral("features")).toArray()) {
    const QJsonObject feature = value.toObject();
    if (made.contains(str(feature, "component"))) {
      continue; // drawn with its component
    }
    for (const QString& path : textsOf(feature, "occurrences")) {
      drawn.append(SelectionItem{SelectKind::Feature, str(feature, "uid"), QString(), QString(), path});
    }
  }
  for (const QJsonValue& value : operation.value(QStringLiteral("joints")).toArray()) {
    const QJsonObject joint = value.toObject();
    for (const QString& holder : textsOf(joint, "occurrences")) {
      for (const QString& path : places.value(str(joint, "mounted"))) {
        // In the same placing of the component the joint is in.
        if (holder.isEmpty() || path.startsWith(holder + QLatin1Char('/'))) {
          drawn.append(SelectionItem{SelectKind::Feature, str(joint, "uid"), path, mountJointGeometry(), holder});
        }
      }
    }
  }
  try {
    for (const QJsonValue& value : operation.value(QStringLiteral("ends")).toArray()) {
      const QJsonObject end = value.toObject();
      const QString part = str(end, "part");
      const QString name = QStringLiteral("%1:end_%2").arg(part, str(end, "end"));
      if (!part.isEmpty()) {
        addPartFaces(drawn, part, placesOf(str(end, "component")).first(), model, [&name](const QString& face) {
          return face == name || face.startsWith(name + QLatin1Char('#'));
        });
      }
    }
    for (const QJsonValue& value : operation.value(QStringLiteral("cuts")).toArray()) {
      const QJsonObject cut = value.toObject();
      const QString part = str(cut, "part");
      const QString name =
          QStringLiteral("%1:joint_%2(").arg(part).arg(cut.value(QStringLiteral("cut")).toInt());
      if (!part.isEmpty()) {
        addPartFaces(drawn, part, placesOf(str(cut, "component")).first(), model,
                     [&name](const QString& face) { return face.startsWith(name); });
      }
    }
  } catch (const std::exception& error) {
    qDebug().noquote() << QStringLiteral("Delete: no faces of %1: %2")
                              .arg(str(operation, "id"), logname::text(modelText(error)));
  }
  return drawn;
}

Selection drawnAs(const SelectionItem& item, const CommandContext& model, Operations& operations) {
  if (!isOperation(item)) {
    return {item};
  }
  try {
    return drawnOperation(operations.all(model)->value(item.owner), model);
  } catch (const std::exception&) {
    return {};
  }
}

// --- What a pick is called

// The name of the occurrence at a path, as the Browser has it.
QString occurrenceName(const QString& path, const CommandContext& model) {
  QString name;
  cmd::eachOccurrence(model, [&path, &name](const QJsonObject& node, const QString& at) {
    if (at == path) {
      name = str(node, "name");
    }
  });
  return name.isEmpty() ? SelectionItem::kindText(SelectKind::Component) : name;
}

// The names from the design to the occurrence at a path, as the view's own
// list of picks joins them (pickListText): two of one name in different
// components are told apart. Empty for no occurrence.
QString placeName(const QString& path, const CommandContext& model) {
  QStringList names;
  cmd::eachOccurrence(model, [&path, &names](const QJsonObject& node, const QString& at) {
    if (at == path || path.startsWith(at + QLatin1Char('/'))) {
      names << str(node, "name"); // each before those inside it
    }
  });
  return names.join(QStringLiteral(" › "));
}

// The occurrence a body is named by: where it was picked, else (a Browser
// row) where the view shows its component. Empty for one of no component.
QString placeOfBody(const SelectionItem& body, const CommandContext& model) {
  if (!body.occurrence.isEmpty()) {
    return body.occurrence;
  }
  try {
    for (const QJsonValue& value : model.queryArray(QStringLiteral("bodies"))) {
      const QJsonObject known = value.toObject();
      if (str(known, "uid") == body.owner) {
        const QString component = str(known, "component");
        return component.isEmpty() ? QString() : cmd::seenOccurrence(component, model);
      }
    }
  } catch (const std::exception&) {
    // The model cannot say now: the body's own name.
  }
  return QString();
}

QString pickName(const SelectionItem& item, const CommandContext& model, Operations& operations) {
  if (item.kind == SelectKind::Component) {
    const QString name = placeName(item.occurrence, model);
    return name.isEmpty() ? occurrenceName(item.occurrence, model) : name;
  }
  if (!isOperation(item)) {
    const QString name = model.itemText(item);
    const QString place = item.kind == SelectKind::Body ? placeName(placeOfBody(item, model), model) : QString();
    return place.isEmpty() ? name : QStringLiteral("%1: %2").arg(place, name);
  }
  try {
    return build::operationText(operations.all(model)->value(item.owner));
  } catch (const std::exception&) {
    return QObject::tr("Build operation");
  }
}

// --- The picks as the model takes them

QJsonObject setOf(const char* key, const char* name, const CommandState& state, const QJsonArray& kept = {}) {
  QSet<QString> staying;
  for (const QJsonValue& value : kept) {
    const QJsonObject entry = value.toObject();
    for (const char* id : {"occurrence", "body", "operation"}) {
      if (const QString text = str(entry, id); !text.isEmpty()) {
        staying.insert(text.section(QLatin1Char('/'), -1));
      }
    }
  }
  const auto going = [&staying](const Selection& items, bool byPath) {
    QJsonArray ids;
    for (const SelectionItem& item : items) {
      const QString id = byPath ? item.occurrence : item.owner;
      if (!staying.contains(id.section(QLatin1Char('/'), -1))) {
        ids.append(id);
      }
    }
    return ids;
  };
  return {{QLatin1String(key), QLatin1String(name)},
          {kComponents, going(state.items(kComponents), true)},
          {kBodies, going(state.items(kBodies), false)},
          {kOperations, going(state.items(kOperations), false)}};
}

bool nothingPicked(const CommandState& state) {
  return state.items(kComponents).isEmpty() && state.items(kBodies).isEmpty() && state.items(kOperations).isEmpty();
}

// --- What the panel says of the set

// Rows of a group by their names: things of one name are one row, which
// counts them and marks them all.
class Rows {
public:
  void add(const QString& name, const QString& kind, const QString& detail, const QJsonArray& places) {
    for (Row& row : m_rows) {
      if (row.name != name || row.kind != kind) {
        continue;
      }
      ++row.count;
      if (!detail.isEmpty() && !row.details.contains(detail)) {
        row.details << detail;
      }
      for (const QJsonValue& place : places) {
        row.places.append(place);
      }
      return;
    }
    m_rows.push_back({name, kind, detail.isEmpty() ? QStringList() : QStringList{detail}, places, 1});
  }

  bool isEmpty() const { return m_rows.empty(); }

  Inspection::Group group(const QString& title, const QString& key) const {
    constexpr int kDetails = 3; // then how many more
    Inspection::Group group;
    group.title = title;
    group.key = key;
    for (const Row& row : m_rows) {
      Inspection::Value value;
      // The name is the row's key: the same name of two kinds is two rows.
      const bool twice = std::count_if(m_rows.begin(), m_rows.end(),
                                       [&row](const Row& other) { return other.name == row.name; }) > 1;
      value.name = twice ? QObject::tr("%1 (%2)").arg(row.name, row.kind) : row.name;
      value.value = row.count == 1 ? (twice ? QString() : row.kind)
                    //: %1 what a row's things are, such as Fastener; %n how many.
                    : twice ? QStringLiteral("× %1").arg(row.count)
                            : QObject::tr("%1 × %n", nullptr, row.count).arg(row.kind);
      QStringList details = row.details.mid(0, kDetails);
      if (row.details.size() > kDetails) {
        details << QObject::tr("And %n more.", nullptr, static_cast<int>(row.details.size()) - kDetails);
      }
      value.detail = details.join(QLatin1Char(' '));
      value.places = row.places;
      group.values.push_back(value);
    }
    return group;
  }

  // For the log: "Screw [Fastener x 4: ...]; ...".
  QString logged() const {
    QStringList rows;
    for (const Row& row : m_rows) {
      rows << QStringLiteral("%1 x%2 (%3)").arg(row.name).arg(row.count).arg(row.details.join(QLatin1Char(' ')));
    }
    return rows.isEmpty() ? QStringLiteral("none") : logname::text(rows.join(QStringLiteral("; ")));
  }

private:
  struct Row {
    QString name;
    QString kind;
    QStringList details;
    QJsonArray places;
    int count = 1;
  };
  std::vector<Row> m_rows;
};

QJsonArray componentPlaces(const QJsonObject& thing) {
  QJsonArray places;
  for (const QString& path : textsOf(thing, "occurrences")) {
    places.append(QJsonObject{{QStringLiteral("kind"), QStringLiteral("occurrence")}, {QStringLiteral("path"), path}});
  }
  return places;
}

QJsonArray featurePlaces(const QString& feature, const QJsonObject& thing) {
  QJsonArray places;
  const QStringList paths = textsOf(thing, "occurrences");
  for (const QString& path : paths.isEmpty() ? QStringList{QString()} : paths) {
    places.append(QJsonObject{{QStringLiteral("kind"), QStringLiteral("feature")},
                              {QStringLiteral("name"), feature},
                              {QStringLiteral("occurrence"), path}});
  }
  return places;
}

// What goes along with the picks.
Rows alongRows(const QJsonObject& plan) {
  Rows rows;
  const QJsonArray going = plan.value(QStringLiteral("delete")).toArray();
  for (const QJsonValue& value : plan.value(QStringLiteral("along")).toArray()) {
    const QJsonObject thing = value.toObject();
    const QString why = str(thing, "why");
    const QString feature = str(thing, "feature");
    const QString kind = why == QStringLiteral("fastener") ? QObject::tr("Fastener")
                         : why == QStringLiteral("cap")    ? QObject::tr("End Cap")
                         : why == QStringLiteral("hole")   ? QObject::tr("Hole")
                         : why == QStringLiteral("joint")  ? QObject::tr("Joint")
                         : feature.isEmpty()               ? QObject::tr("Component")
                                                           : QObject::tr("Feature");
    const QString by = str(going.at(thing.value(QStringLiteral("with")).toInt()).toObject(), "name");
    const QString detail = why == QStringLiteral("dependent") ? QObject::tr("Uses %1.").arg(by)
                                                              : QObject::tr("Goes with %1.").arg(by);
    rows.add(str(thing, "name"), kind, detail,
             why == QStringLiteral("joint")
                 ? QJsonArray{QJsonObject{{QStringLiteral("kind"), QStringLiteral("joint")},
                                          {QStringLiteral("feature"), feature}}}
             : feature.isEmpty() ? componentPlaces(thing)
                                 : featurePlaces(feature, thing));
  }
  return rows;
}

// What stays, and why: first the picks that cannot go.
Rows stayRows(const QJsonObject& plan) {
  Rows rows;
  const auto asStored = [](const QString&, const QString& name) { return name; };
  for (const QJsonValue& value : plan.value(QStringLiteral("keep")).toArray()) {
    const QJsonObject kept = value.toObject();
    QJsonArray places;
    if (const QString path = str(kept, "occurrence"); !path.isEmpty()) {
      places = componentPlaces(QJsonObject{{QStringLiteral("occurrences"), QJsonArray{path}}});
    } else if (const QString body = str(kept, "body"); !body.isEmpty()) {
      places.append(QJsonObject{{QStringLiteral("kind"), QStringLiteral("body")}, {QStringLiteral("body"), body}});
    }
    const QStringList reasons = BrowserController::keptReasons(QJsonArray{kept}, asStored);
    rows.add(str(kept, "name"), QObject::tr("Cannot Be Deleted"), reasons.join(QStringLiteral(". ")) + QLatin1Char('.'),
             places);
  }
  for (const QJsonValue& value : plan.value(QStringLiteral("stays")).toArray()) {
    const QJsonObject thing = value.toObject();
    const QString why = str(thing, "why");
    const QString of = str(thing, "of");
    QString detail;
    QJsonArray places = componentPlaces(thing);
    if (why == QStringLiteral("freed")) {
      detail = of.isEmpty() ? QObject::tr("Stays where it is, placed on nothing.")
                            : QObject::tr("Stays where it is, no longer placed on %1.").arg(of);
    } else if (why == QStringLiteral("length")) {
      detail = of.isEmpty() ? QObject::tr("Its length follows nothing any more.")
                            : QObject::tr("Its length no longer follows %1.").arg(of);
    } else if (why == QStringLiteral("squared")) {
      //: %1 is End A or End B.
      detail = QObject::tr("%1 becomes square.").arg(build::endLabel(str(thing, "end")));
    } else if (why == QStringLiteral("unmounted")) {
      detail = QObject::tr("Stays where it is, without its mount.");
    } else if (why == QStringLiteral("hole")) {
      detail = QObject::tr("Its hole stays: another connection needs it.");
      places = featurePlaces(str(thing, "feature"), thing);
    }
    rows.add(str(thing, "name"), QObject::tr("Component"), detail, places);
  }
  // The setups and operations that use what goes (mitcad#7223).
  for (const QJsonValue& value : plan.value(QStringLiteral("cam")).toArray()) {
    rows.add(dependencyUserText(value.toObject()), QObject::tr("CAM"), QObject::tr("Stays, without what it picked."),
             {});
  }
  return rows;
}

// The picks that go and what goes along, as the view draws them in red.
Selection takenAway(const QJsonObject& plan, const CommandContext& model, Operations& operations) {
  Selection away;
  const auto add = [&away](const SelectionItem& item) {
    if (!away.contains(item)) {
      away.append(item);
    }
  };
  const Operations::List known = operations.all(model);
  for (const QJsonValue& value : plan.value(QStringLiteral("delete")).toArray()) {
    const QJsonObject thing = value.toObject();
    if (const QString id = str(thing, "operation"); !id.isEmpty()) {
      for (const SelectionItem& item : drawnOperation(known->value(id), model)) {
        add(item);
      }
    } else if (const QString path = str(thing, "occurrence"); !path.isEmpty()) {
      add(componentItem(path));
    }
  }
  for (const QJsonValue& value : plan.value(QStringLiteral("along")).toArray()) {
    const QJsonObject thing = value.toObject();
    const QString feature = str(thing, "feature");
    const QStringList paths = textsOf(thing, "occurrences");
    if (feature.isEmpty()) {
      for (const QString& path : paths) {
        add(componentItem(path));
      }
    } else {
      for (const QString& path : paths.isEmpty() ? QStringList{QString()} : paths) {
        add({SelectKind::Feature, feature, QString(), QString(), path});
      }
    }
  }
  return away;
}

// How many go of themselves, and the first one's name.
std::pair<int, QString> goingOf(const QJsonObject& plan) {
  int count = 0;
  QString first;
  for (const QJsonValue& value : plan.value(QStringLiteral("delete")).toArray()) {
    if (!value.toObject().contains(QStringLiteral("with"))) {
      first = count == 0 ? str(value.toObject(), "name") : first;
      ++count;
    }
  }
  return {count, first};
}

QString goingNames(const QJsonObject& plan) {
  QStringList names;
  for (const QJsonValue& value : plan.value(QStringLiteral("delete")).toArray()) {
    const QJsonObject thing = value.toObject();
    names << QStringLiteral("%1 %2").arg(str(thing, "kind"), str(thing, "name")) +
                 (thing.contains(QStringLiteral("with")) ? QStringLiteral(" (with another)") : QString());
  }
  return names.isEmpty() ? QStringLiteral("nothing") : names.join(QStringLiteral(", "));
}

Inspection inspect(const CommandState& state, const CommandContext& model, Operations& operations) {
  Inspection result;
  if (nothingPicked(state)) {
    result.asks = true;
    result.viewHint = QObject::tr("Click what to delete; click it again to leave it out");
    result.error = QObject::tr("Click what to delete in the view, the Browser or the timeline.");
    return result;
  }
  QJsonObject plan;
  try {
    plan = model.queryObject(setOf("query", "delete_set_plan", state));
  } catch (const std::exception& error) {
    result.error = errorText(error);
    return result;
  }
  const Rows along = alongRows(plan);
  const Rows stays = stayRows(plan);
  if (!along.isEmpty()) {
    result.groups.push_back(along.group(QObject::tr("Also Deleted"), QStringLiteral("along")));
  }
  if (!stays.isEmpty()) {
    result.groups.push_back(stays.group(QObject::tr("Stays"), QStringLiteral("stays")));
  }
  result.takesAway = takenAway(plan, model, operations);
  // A body is drawn where it was picked.
  QSet<QString> gone;
  for (const QJsonValue& value : plan.value(QStringLiteral("delete")).toArray()) {
    gone.insert(str(value.toObject(), "body"));
  }
  for (const SelectionItem& body : state.items(kBodies)) {
    if (gone.contains(body.owner)) {
      result.takesAway.append(body);
    }
  }
  if (goingOf(plan).first == 0) {
    result.asks = true; // OK stays off
    result.error = QObject::tr("Nothing picked can be deleted here.");
  } else {
    result.notices = plan.value(QStringLiteral("notices")).toArray();
  }
  result.log = QStringLiteral("deletes %1; also deleted: %2; stays: %3")
                   .arg(logname::text(goingNames(plan)), along.logged(), stays.logged());
  return result;
}

bool apply(DocumentHost& host, CommandState& state, const CommandContext& model) {
  QJsonObject plan;
  try {
    plan = model.queryObject(setOf("query", "delete_set_plan", state));
  } catch (const std::exception& error) {
    host.showStatus(errorText(error), NoticeLevel::Error);
    return false;
  }
  const auto [count, first] = goingOf(plan);
  if (count == 0) {
    host.showStatus(QObject::tr("Nothing picked can be deleted here."), NoticeLevel::Error);
    return false;
  }
  // An open drawing's title block being edited goes into the drawing first,
  // as before the Browser's Delete (mitcad#6420).
  if (!plan.value(kComponents).toArray().isEmpty() &&
      !host.keepBeforeDelete(
          QJsonArray{QJsonObject{{QStringLiteral("cmd"), QStringLiteral("delete_occurrence")}}})) {
    return false;
  }
  const QJsonObject command = setOf("cmd", "delete_set", state, plan.value(QStringLiteral("keep")).toArray());
  const QString label =
      count == 1 ? QObject::tr("Delete %1").arg(first) : QObject::tr("Delete %n Items", nullptr, count);
  if (!host.runNamedModelCommands(QJsonArray{command}, label)) {
    return false;
  }
  qInfo().noquote() << QStringLiteral("Delete: deleted %1").arg(logname::text(goingNames(plan)));
  // The next ones start afresh (Shift-click on OK).
  for (const QString& input : {kComponents, kBodies, kOperations}) {
    state.setItems(input, Selection());
  }
  return true;
}

// Picks that an undo or another change of the design took away are none.
void dropGone(CommandState& state, const CommandContext& model, Operations& operations) {
  Operations::List known;
  try {
    known = operations.all(model);
  } catch (const std::exception&) {
    return; // the model cannot say now
  }
  QSet<QString> paths;
  cmd::eachOccurrence(model, [&paths](const QJsonObject&, const QString& path) { paths.insert(path); });
  const auto keep = [&](const QString& input, const std::function<bool(const SelectionItem&)>& there) {
    const Selection before = std::as_const(state).items(input);
    Selection left;
    QStringList words;
    for (const SelectionItem& item : before) {
      if (there(item)) {
        left.append(item);
        words << pickName(item, model, operations);
      }
    }
    if (left.size() != before.size()) {
      state.setItems(input, left);
      state.setItemWords(input, words);
      qDebug().noquote() << QStringLiteral("Delete %1: %2 pick(s) gone from the design")
                                .arg(input)
                                .arg(before.size() - left.size());
    }
  };
  keep(kComponents, [&paths](const SelectionItem& item) { return paths.contains(item.occurrence); });
  keep(kBodies, [&model](const SelectionItem& item) { return model.bodyShape(item.owner) != nullptr; });
  keep(kOperations, [&known](const SelectionItem& item) { return known->contains(item.owner); });
}

// What was selected before the command: a component and a body as they are,
// a cell of the timeline as its operation, and a face, an edge or a corner
// as what a click on it takes now.
void preselect(const Selection& selected, CommandState& state, const CommandContext& model, Operations& operations) {
  const auto add = [&state](const QString& input, const Selection& there) {
    if (!there.isEmpty() && !std::as_const(state).items(input).contains(there.first())) {
      state.items(input).append(there.first());
    }
  };
  const QString take = state.choice(kTake);
  for (const SelectionItem& item : selected) {
    if (item.kind == SelectKind::Component) {
      add(kComponents, componentsAt(item));
    } else if (item.kind == SelectKind::Body) {
      add(kBodies, bodiesAt(item, state));
    } else if (item.kind == SelectKind::Feature) {
      add(kOperations, operationsAt(item, model, operations));
    } else if (item.kind == SelectKind::Face || item.kind == SelectKind::Edge || item.kind == SelectKind::Vertex) {
      if (take == kOperations) {
        add(kOperations, operationsAt(item, model, operations));
      } else if (take == kBodies || item.occurrence.isEmpty()) {
        add(kBodies, bodiesAt(item, state)); // one of no component is its body
      } else {
        add(kComponents, componentsAt(item));
      }
    }
  }
}

} // namespace

namespace build {

QString operationText(const QJsonObject& operation) {
  const QString kind = str(operation, "kind");
  const QString detail = str(operation, "detail");
  QStringList on;
  for (const QJsonValue& value : operation.value(QStringLiteral("on")).toArray()) {
    on << str(value.toObject(), "name");
  }
  const QString name = str(operation, "name");
  const QString what =
      kind == QStringLiteral("connection")     ? QObject::tr("Connection")
      : kind == QStringLiteral("fasteners")    ? QObject::tr("Fasteners")
      : kind == QStringLiteral("mount")        ? QObject::tr("Mount")
      : kind == QStringLiteral("wood_joint")   ? QObject::tr("Wood Joint")
      : kind == QStringLiteral("weld")         ? QObject::tr("Weld")
      : kind == QStringLiteral("end_cap")      ? QObject::tr("End Cap")
      : kind == QStringLiteral("frame_plate")  ? QObject::tr("Frame Plate")
      : kind == QStringLiteral("end_holes")    ? QObject::tr("End Holes")
      : kind == QStringLiteral("spacing_set")  ? QObject::tr("Spacing Set")
      : kind == QStringLiteral("piping_line")  ? QObject::tr("Piping Line")
      : kind == QStringLiteral("line_frame")   ? QObject::tr("Frame")
      : kind == QStringLiteral("timber_frame") ? QObject::tr("Timber Frame")
      : kind == QStringLiteral("casework")     ? QObject::tr("Casework")
      : kind == QStringLiteral("gear_drive")   ? QObject::tr("Gear Drive")
      : detail == QStringLiteral("mitre")      ? QObject::tr("Miter")
      : detail == QStringLiteral("butt")       ? QObject::tr("Butt End")
      : detail == QStringLiteral("near_side")  ? QObject::tr("End on Near Side")
      : detail == QStringLiteral("far_side")   ? QObject::tr("End on Far Side")
      : detail == QStringLiteral("cope")       ? QObject::tr("Coped End")
      : detail == QStringLiteral("trim")       ? QObject::tr("Trimmed End")
                                               : QObject::tr("Cut End");
  if (kind == QStringLiteral("ends")) {
    return QObject::tr("%1: %2").arg(what, on.join(QStringLiteral(", ")));
  }
  if (kind == QStringLiteral("mount") && on.size() > 1) {
    //: %1 is Mount, %2 the component's name, %n how many are mounted.
    return QObject::tr("%1: %2 × %n", nullptr, static_cast<int>(on.size())).arg(what, name);
  }
  // What it is on, where its own name does not say it.
  const bool saysOn = (kind == QStringLiteral("connection") || kind == QStringLiteral("wood_joint") ||
                       kind == QStringLiteral("weld") || kind == QStringLiteral("end_cap") ||
                       kind == QStringLiteral("frame_plate")) &&
                      !on.isEmpty();
  return saysOn ? QObject::tr("%1: %2 (%3)").arg(what, name, on.join(QStringLiteral(", ")))
                : QObject::tr("%1: %2").arg(what, name);
}

} // namespace build

CommandDef buildDeleteCommand(DocumentHost& host, const CommandContext& context) {
  const auto operations = std::make_shared<Operations>();
  CommandDef def;
  def.id = QStringLiteral("build.delete");
  def.name = QObject::tr("Delete");
  def.icon = QStringLiteral("delete");
  def.tooltip = QObject::tr("Deletes the components, bodies and Build operations you click, all at once");
  def.keywords = {QStringLiteral("remove"),  QStringLiteral("erase"),      QStringLiteral("take away"),
                  QStringLiteral("member"),  QStringLiteral("connection"), QStringLiteral("mount"),
                  QStringLiteral("unmount"), QStringLiteral("frame"),      QStringLiteral("build")};
  const auto drawn = [operations](const SelectionItem& item, const CommandContext& model) {
    return drawnAs(item, model, *operations);
  };
  const auto name = [operations](const SelectionItem& item, const CommandContext& model) {
    return pickName(item, model, *operations);
  };
  // One input for each choice; its row shows while it takes the clicks or
  // holds picks.
  const auto input = [&](const QString& id, const QString& label, SelectFilter kinds, const QString& tip,
                         std::function<Selection(const SelectionItem&, const CommandState&, const CommandContext&)> at,
                         std::function<QString(const SelectionItem&, const CommandContext&)> none) {
    return selectionInput(id, label, kinds, 0, 0)
        .withWholeThings({std::move(at), drawn, name, std::move(none)})
        .withTakenWhile(kTake, id)
        .withPicksListed()
        .withColor(viewColor(ColorRole::PreviewRemove, false))
        // The preview draws them, in red with what goes along.
        .withDrawnPicks([](const SelectionItem&, const CommandState&) { return false; })
        .withVisible([id](const CommandState& state) { return state.choice(kTake) == id || !state.items(id).isEmpty(); })
        .withTooltip(tip);
  };
  def.inputs = {
      choiceInput(kTake, QObject::tr("Pick"), kTakes, kComponents)
          .withRemembered()
          .withTooltip(QObject::tr("What the next click takes; what is picked stays picked")),
      input(kComponents, QObject::tr("Components"), SelectKind::Component | SelectKind::Body,
            QObject::tr("Click components: each goes with its bodies, a component of a Build tool with its "
                        "fasteners and caps"),
            [](const SelectionItem& item, const CommandState&, const CommandContext&) { return componentsAt(item); },
            [](const SelectionItem&, const CommandContext&) {
              return QObject::tr("This is in no component. Choose Bodies to pick it.");
            }),
      input(kBodies, QObject::tr("Bodies"), SelectKind::Body, QObject::tr("Click bodies: their component stays"),
            [](const SelectionItem& item, const CommandState& state, const CommandContext&) {
              return bodiesAt(item, state);
            },
            [](const SelectionItem&, const CommandContext&) { return QObject::tr("Click a body."); }),
      input(kOperations, QObject::tr("Build Operations"),
            SelectKind::Face | SelectKind::Body | SelectKind::Component | SelectKind::Feature,
            QObject::tr("Click a connection, a mount, a cut end or a frame: what it was made on stays"),
            [operations](const SelectionItem& item, const CommandState&, const CommandContext& model) {
              return operationsAt(item, model, *operations);
            },
            [](const SelectionItem& item, const CommandContext& model) {
              return item.occurrence.isEmpty()
                         ? QObject::tr("No Build operation made this. Choose Bodies or Components to delete it.")
                         : QObject::tr("No Build operation is here. Choose Components to delete %1.")
                               .arg(occurrenceName(item.occurrence, model));
            }),
  };
  def.enabled = [&context] { return cmd::hasBodies(context) || build::hasBuildParts(context); };
  def.preselect = [operations](const Selection& selected, CommandState& state, const CommandContext& model) {
    preselect(selected, state, model, *operations);
  };
  def.modelChanged = [operations](CommandState& state, const CommandContext& model) {
    dropGone(state, model, *operations);
  };
  def.inspect = [operations](const CommandState& state, const CommandContext& model) {
    return inspect(state, model, *operations);
  };
  def.apply = [&host](CommandState& state, const CommandContext& model) { return apply(host, state, model); };
  // Shift-click on OK deletes and keeps the panel for more.
  def.okAgain = true;
  def.okAgainKeepsPanel = true;
  return def;
}

} // namespace mitcad
