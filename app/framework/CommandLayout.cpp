// SPDX-License-Identifier: MIT
#include "CommandLayout.hpp"

#include <algorithm>
#include <initializer_list>
#include <iterator>
#include <utility>

#include <QFile>
#include <QJsonArray>
#include <QJsonDocument>
#include <QJsonParseError>
#include <QJsonValue>
#include <QMetaType>
#include <QSet>
#include <QSettings>
#include <QVariant>
#include <QtLogging>

#include "../mcp/LogNames.hpp"
#include "Unfinished.hpp"

namespace mitcad {
namespace {

const QString kSeparator = QStringLiteral("-");
const QString kMenuPrefix = QStringLiteral("menu");
const QString kDefaultResource = QStringLiteral(":/layout/default.json");
int s_loadCount = 0;

// The path a log line shows: "SOLID › MODIFY", "menu › FILE › PROJECT".
QString shownPath(const QString& place) { return QStringList(place.split(QLatin1Char('/'))).join(QStringLiteral(" › ")); }

bool parseEntries(const QJsonValue& value, std::vector<LayoutEntry>* entries, const QString& where, QString* error);

// An entry's `space` (mitcad#6208): "model", "sheet" or none.
bool parseSpace(const QJsonObject& object, LayoutEntry* entry, const QString& where, QString* error) {
  const QJsonValue value = object.value(QStringLiteral("space"));
  if (value.isUndefined()) {
    return true;
  }
  entry->space = value.toString();
  if (entry->space != LayoutEntry::kModelSpace && entry->space != LayoutEntry::kSheetSpace) {
    *error = QStringLiteral("the space of %1 in %2 is neither model nor sheet").arg(entry->id, where);
    return false;
  }
  return true;
}

bool parseEntry(const QJsonValue& value, LayoutEntry* entry, const QString& where, QString* error) {
  if (value.isString()) {
    const QString text = value.toString();
    if (text.isEmpty()) {
      *error = QStringLiteral("an empty entry in %1").arg(where);
      return false;
    }
    *entry = text == kSeparator ? LayoutEntry::separator() : LayoutEntry::command(text);
    return true;
  }
  if (!value.isObject()) {
    *error = QStringLiteral("an entry of %1 is neither a text nor an object").arg(where);
    return false;
  }
  const QJsonObject object = value.toObject();
  if (object.contains(QStringLiteral("command"))) {
    const QString id = object.value(QStringLiteral("command")).toString();
    if (id.isEmpty()) {
      *error = QStringLiteral("a command without an id in %1").arg(where);
      return false;
    }
    *entry = LayoutEntry::command(id, object.value(QStringLiteral("button")).toBool());
    entry->repeat = object.value(QStringLiteral("repeat")).toBool();
    entry->during = object.value(QStringLiteral("while")).toString();
    return parseSpace(object, entry, where, error);
  }
  if (object.contains(QStringLiteral("submenu"))) {
    entry->kind = LayoutEntry::Kind::Submenu;
    entry->id = object.value(QStringLiteral("submenu")).toString();
    entry->icon = object.value(QStringLiteral("icon")).toString();
    if (entry->id.isEmpty()) {
      *error = QStringLiteral("a submenu without a key in %1").arg(where);
      return false;
    }
    return parseSpace(object, entry, where, error) &&
           parseEntries(object.value(QStringLiteral("entries")), &entry->entries, where + QLatin1Char('/') + entry->id,
                        error);
  }
  if (object.contains(QStringLiteral("extra"))) {
    entry->kind = LayoutEntry::Kind::Extra;
    entry->id = object.value(QStringLiteral("extra")).toString();
    if (entry->id.isEmpty()) {
      *error = QStringLiteral("an extra without a key in %1").arg(where);
      return false;
    }
    return parseSpace(object, entry, where, error);
  }
  *error = QStringLiteral("an entry of %1 is no command, submenu or extra").arg(where);
  return false;
}

bool parseEntries(const QJsonValue& value, std::vector<LayoutEntry>* entries, const QString& where, QString* error) {
  if (!value.isArray()) {
    *error = QStringLiteral("%1 has no list of entries").arg(where);
    return false;
  }
  for (const QJsonValue& item : value.toArray()) {
    LayoutEntry entry;
    if (!parseEntry(item, &entry, where, error)) {
      return false;
    }
    entries->push_back(std::move(entry));
  }
  return true;
}

QJsonValue entryJson(const LayoutEntry& entry);

QJsonArray entriesJson(const std::vector<LayoutEntry>& entries) {
  QJsonArray array;
  for (const LayoutEntry& entry : entries) {
    array.append(entryJson(entry));
  }
  return array;
}

QJsonValue entryJson(const LayoutEntry& entry) {
  const auto withSpace = [&entry](QJsonObject object) {
    if (!entry.space.isEmpty()) {
      object.insert(QStringLiteral("space"), entry.space);
    }
    return object;
  };
  switch (entry.kind) {
  case LayoutEntry::Kind::Separator:
    return kSeparator;
  case LayoutEntry::Kind::Command: {
    if (!entry.button && !entry.repeat && entry.during.isEmpty() && entry.space.isEmpty()) {
      return entry.id;
    }
    QJsonObject object{{QStringLiteral("command"), entry.id}};
    if (entry.button) {
      object.insert(QStringLiteral("button"), true);
    }
    if (entry.repeat) {
      object.insert(QStringLiteral("repeat"), true);
    }
    if (!entry.during.isEmpty()) {
      object.insert(QStringLiteral("while"), entry.during);
    }
    return withSpace(object);
  }
  case LayoutEntry::Kind::Extra:
    return withSpace(QJsonObject{{QStringLiteral("extra"), entry.id}});
  case LayoutEntry::Kind::Submenu: {
    QJsonObject object{{QStringLiteral("submenu"), entry.id}};
    if (!entry.icon.isEmpty()) {
      object.insert(QStringLiteral("icon"), entry.icon);
    }
    object.insert(QStringLiteral("entries"), entriesJson(entry.entries));
    return withSpace(object);
  }
  }
  return QJsonValue();
}

QStringList stringList(const QJsonValue& value) {
  QStringList list;
  for (const QJsonValue& item : value.toArray()) {
    if (item.isString() && !item.toString().isEmpty()) {
      list.append(item.toString());
    }
  }
  return list;
}

// A tab's place under its earlier key, as a layer saved before the rename
// names it, under the tab's key now: SHEET METAL is SHEET PARTS
// (mitcad#2602), "SHEET METAL/CREATE" is "SHEET PARTS/CREATE". Any other
// place is returned as it is.
QString renamedTabPlace(const QString& place) {
  static const QString oldKey = QStringLiteral("SHEET METAL");
  static const QString newKey = QStringLiteral("SHEET PARTS");
  if (place == oldKey) {
    return newKey;
  }
  if (place.startsWith(oldKey + QLatin1Char('/'))) {
    return newKey + place.mid(oldKey.size());
  }
  // The Simulate tab became the Simulate workspace's tabs, one per study
  // type (mitcad#5712): a place of its groups is the Static tab's.
  static const QString simulate = QStringLiteral("SIMULATE/");
  if (place.startsWith(simulate)) {
    return QStringLiteral("SIMULATE_STATIC/") + place.mid(simulate.size());
  }
  return place;
}

// Descends from a list of entries along submenu keys.
template <typename Entries>
auto descend(Entries* entries, const QStringList& keys, int from) -> Entries* {
  for (int i = from; i < keys.size() && entries != nullptr; ++i) {
    Entries* next = nullptr;
    for (auto& entry : *entries) {
      if (entry.kind == LayoutEntry::Kind::Submenu && entry.id == keys.at(i)) {
        next = &entry.entries;
        break;
      }
    }
    entries = next;
  }
  return entries;
}

void collectPlaces(const std::vector<LayoutEntry>& entries, const QString& place, QStringList* places) {
  for (const LayoutEntry& entry : entries) {
    if (entry.kind == LayoutEntry::Kind::Submenu) {
      const QString path = place + QLatin1Char('/') + entry.id;
      places->append(path);
      collectPlaces(entry.entries, path, places);
    }
  }
}

// The places of `entries` (at `place`, its submenus below it) that hold the
// command itself; `repeats`: the places where it is a repeat (mitcad#1975),
// else the others.
void collectPlacesOf(const std::vector<LayoutEntry>& entries, const QString& place, const QString& id, bool repeats,
                     QStringList* places) {
  bool here = false;
  for (const LayoutEntry& entry : entries) {
    if (entry.kind == LayoutEntry::Kind::Command && entry.id == id && entry.repeat == repeats && !here) {
      here = true;
      places->append(place);
    } else if (entry.kind == LayoutEntry::Kind::Submenu) {
      collectPlacesOf(entry.entries, place + QLatin1Char('/') + entry.id, id, repeats, places);
    }
  }
}

// The same for every command at once: `place` added to each one's list.
void collectPlacesOfAll(const std::vector<LayoutEntry>& entries, const QString& place, bool repeats,
                        QHash<QString, QStringList>* places) {
  QSet<QString> here;
  for (const LayoutEntry& entry : entries) {
    if (entry.kind == LayoutEntry::Kind::Command && entry.repeat == repeats && !here.contains(entry.id)) {
      here.insert(entry.id);
      (*places)[entry.id].append(place);
    } else if (entry.kind == LayoutEntry::Kind::Submenu) {
      collectPlacesOfAll(entry.entries, place + QLatin1Char('/') + entry.id, repeats, places);
    }
  }
}

// Whether the entries hold the command; `repeats`: also as a repeat.
bool containsCommand(const std::vector<LayoutEntry>& entries, const QString& id, bool repeats) {
  for (const LayoutEntry& entry : entries) {
    if ((entry.kind == LayoutEntry::Kind::Command && entry.id == id && (repeats || !entry.repeat)) ||
        (entry.kind == LayoutEntry::Kind::Submenu && containsCommand(entry.entries, id, repeats))) {
      return true;
    }
  }
  return false;
}

// The commands of the entries that have no home yet, at home in `place`;
// `repeats`: also those that are only a repeat there.
void collectHomes(const std::vector<LayoutEntry>& entries, const LayoutPlace& place, bool repeats,
                  QHash<QString, LayoutPlace>* homes) {
  for (const LayoutEntry& entry : entries) {
    if (entry.kind == LayoutEntry::Kind::Command && (repeats || !entry.repeat)) {
      if (!homes->contains(entry.id)) {
        homes->insert(entry.id, place);
      }
    } else if (entry.kind == LayoutEntry::Kind::Submenu) {
      collectHomes(entry.entries, place, repeats, homes);
    }
  }
}

void collectCommands(const std::vector<LayoutEntry>& entries, QStringList* ids) {
  for (const LayoutEntry& entry : entries) {
    if (entry.kind == LayoutEntry::Kind::Command && !ids->contains(entry.id)) {
      ids->append(entry.id);
    } else if (entry.kind == LayoutEntry::Kind::Submenu) {
      collectCommands(entry.entries, ids);
    }
  }
}

void collectKeys(const std::vector<LayoutEntry>& entries, LayoutEntry::Kind kind, QStringList* keys) {
  for (const LayoutEntry& entry : entries) {
    if (entry.kind == kind && !keys->contains(entry.id)) {
      keys->append(entry.id);
    }
    if (entry.kind == LayoutEntry::Kind::Submenu) {
      collectKeys(entry.entries, kind, keys);
    }
  }
}

std::vector<LayoutEntry> resolvedEntries(const std::vector<LayoutEntry>& entries, const QString& place,
                                         const std::function<QString(const QString&)>& canonical,
                                         const QStringList& optional) {
  std::vector<LayoutEntry> kept;
  for (const LayoutEntry& entry : entries) {
    if (entry.kind == LayoutEntry::Kind::Submenu) {
      LayoutEntry submenu = entry;
      submenu.entries = resolvedEntries(entry.entries, place + QLatin1Char('/') + entry.id, canonical, optional);
      kept.push_back(std::move(submenu));
      continue;
    }
    if (entry.kind != LayoutEntry::Kind::Command) {
      kept.push_back(entry);
      continue;
    }
    const QString id = canonical(entry.id);
    if (id.isEmpty()) {
      if (!optional.contains(entry.id)) {
        qInfo().noquote() << QStringLiteral("Layout: dropped %1 from %2: no such command")
                                 .arg(entry.id, shownPath(place));
      }
      continue;
    }
    LayoutEntry command = entry;
    command.id = id;
    kept.push_back(std::move(command));
  }
  return kept;
}

// The entries shown in a drawing's `space` (mitcad#6208): those of the
// other space left out, a submenu with its entries.
std::vector<LayoutEntry> entriesOfSpace(const std::vector<LayoutEntry>& entries, const QString& space) {
  std::vector<LayoutEntry> kept;
  for (const LayoutEntry& entry : entries) {
    if (!entry.space.isEmpty() && entry.space != space) {
      continue;
    }
    kept.push_back(entry);
    if (entry.kind == LayoutEntry::Kind::Submenu) {
      kept.back().entries = entriesOfSpace(entry.entries, space);
    }
  }
  return kept;
}

// Whether the entries show anything: more than separators.
bool showsAnything(const std::vector<LayoutEntry>& entries) {
  return std::any_of(entries.begin(), entries.end(),
                     [](const LayoutEntry& entry) { return entry.kind != LayoutEntry::Kind::Separator; });
}

// The entries without the commands `ids`, and without a submenu that has
// nothing else (mitcad#7161).
std::vector<LayoutEntry> entriesWithout(const std::vector<LayoutEntry>& entries, const QStringList& ids) {
  std::vector<LayoutEntry> kept;
  for (const LayoutEntry& entry : entries) {
    if (entry.kind == LayoutEntry::Kind::Command && ids.contains(entry.id)) {
      continue;
    }
    LayoutEntry one = entry;
    if (entry.kind == LayoutEntry::Kind::Submenu) {
      one.entries = entriesWithout(entry.entries, ids);
      if (showsAnything(entry.entries) && !showsAnything(one.entries)) {
        continue;
      }
    }
    kept.push_back(std::move(one));
  }
  return kept;
}

// The space of the command's entry among `entries` (its own, else its
// submenu's `around`); false when they do not hold it as `repeats` says.
bool findSpace(const std::vector<LayoutEntry>& entries, const QString& id, bool repeats, const QString& around,
               QString* space) {
  for (const LayoutEntry& entry : entries) {
    const QString here = entry.space.isEmpty() ? around : entry.space;
    if (entry.kind == LayoutEntry::Kind::Command && entry.id == id && (repeats || !entry.repeat)) {
      *space = here;
      return true;
    }
    if (entry.kind == LayoutEntry::Kind::Submenu && findSpace(entry.entries, id, repeats, here, space)) {
      return true;
    }
  }
  return false;
}

int commandIndex(const std::vector<LayoutEntry>& entries, const QString& id) {
  for (std::size_t i = 0; i < entries.size(); ++i) {
    if (entries[i].kind == LayoutEntry::Kind::Command && entries[i].id == id) {
      return static_cast<int>(i);
    }
  }
  return -1;
}

QString opName(LayoutChange::Op op) {
  switch (op) {
  case LayoutChange::Op::Hide:
    return QStringLiteral("hide");
  case LayoutChange::Op::Add:
    return QStringLiteral("add");
  case LayoutChange::Op::Button:
    return QStringLiteral("button");
  case LayoutChange::Op::Order:
    return QStringLiteral("order");
  case LayoutChange::Op::Group:
    return QStringLiteral("group");
  }
  return QString();
}

} // namespace

const QString LayoutEntry::kModelSpace = QStringLiteral("model");
const QString LayoutEntry::kSheetSpace = QStringLiteral("sheet");

LayoutEntry LayoutEntry::command(const QString& id, bool button) {
  LayoutEntry entry;
  entry.kind = Kind::Command;
  entry.id = id;
  entry.button = button;
  return entry;
}

LayoutEntry LayoutEntry::separator() {
  LayoutEntry entry;
  entry.kind = Kind::Separator;
  return entry;
}

CommandLayout CommandLayout::fromJson(const QJsonObject& json, QString* error) {
  CommandLayout layout;
  QString problem;
  const auto fail = [&layout, error, &problem] {
    if (error != nullptr) {
      *error = problem;
    }
    layout = CommandLayout();
    return layout;
  };
  if (!json.value(QStringLiteral("tabs")).isArray() || !json.value(QStringLiteral("menus")).isArray()) {
    problem = QStringLiteral("no tabs and menus");
    return fail();
  }
  for (const QJsonValue& tabValue : json.value(QStringLiteral("tabs")).toArray()) {
    const QJsonObject tabObject = tabValue.toObject();
    LayoutTab tab;
    tab.key = tabObject.value(QStringLiteral("tab")).toString();
    if (tab.key.isEmpty() || !tabObject.value(QStringLiteral("groups")).isArray()) {
      problem = QStringLiteral("a tab without a key or groups");
      return fail();
    }
    for (const QJsonValue& groupValue : tabObject.value(QStringLiteral("groups")).toArray()) {
      const QJsonObject groupObject = groupValue.toObject();
      LayoutGroup group;
      group.key = groupObject.value(QStringLiteral("group")).toString();
      if (group.key.isEmpty()) {
        problem = QStringLiteral("a group of %1 without a key").arg(tab.key);
        return fail();
      }
      group.keep = groupObject.value(QStringLiteral("keep")).toBool();
      if (!parseEntries(groupObject.value(QStringLiteral("entries")), &group.entries,
                        tab.key + QLatin1Char('/') + group.key, &problem)) {
        return fail();
      }
      tab.groups.push_back(std::move(group));
    }
    layout.tabs.push_back(std::move(tab));
  }
  for (const QJsonValue& menuValue : json.value(QStringLiteral("menus")).toArray()) {
    const QJsonObject menuObject = menuValue.toObject();
    LayoutEntry menu;
    menu.kind = LayoutEntry::Kind::Submenu;
    menu.id = menuObject.value(QStringLiteral("menu")).toString();
    if (menu.id.isEmpty()) {
      problem = QStringLiteral("a menu without a key");
      return fail();
    }
    if (!parseEntries(menuObject.value(QStringLiteral("entries")), &menu.entries,
                      kMenuPrefix + QLatin1Char('/') + menu.id, &problem)) {
      return fail();
    }
    layout.menus.push_back(std::move(menu));
  }
  layout.unplaced = stringList(json.value(QStringLiteral("unplaced")));
  layout.optional = stringList(json.value(QStringLiteral("optional")));
  return layout;
}

QJsonObject CommandLayout::toJson() const {
  QJsonArray tabArray;
  for (const LayoutTab& tab : tabs) {
    QJsonArray groupArray;
    for (const LayoutGroup& group : tab.groups) {
      QJsonObject groupObject{{QStringLiteral("group"), group.key},
                              {QStringLiteral("entries"), entriesJson(group.entries)}};
      if (group.keep) {
        groupObject.insert(QStringLiteral("keep"), true);
      }
      groupArray.append(groupObject);
    }
    tabArray.append(QJsonObject{{QStringLiteral("tab"), tab.key}, {QStringLiteral("groups"), groupArray}});
  }
  QJsonArray menuArray;
  for (const LayoutEntry& menu : menus) {
    menuArray.append(
        QJsonObject{{QStringLiteral("menu"), menu.id}, {QStringLiteral("entries"), entriesJson(menu.entries)}});
  }
  return QJsonObject{{QStringLiteral("version"), 1},
                     {QStringLiteral("tabs"), tabArray},
                     {QStringLiteral("menus"), menuArray},
                     {QStringLiteral("unplaced"), QJsonArray::fromStringList(unplaced)},
                     {QStringLiteral("optional"), QJsonArray::fromStringList(optional)}};
}

const LayoutTab* CommandLayout::tab(const QString& key) const {
  const auto found = std::find_if(tabs.begin(), tabs.end(), [&key](const LayoutTab& tab) { return tab.key == key; });
  return found != tabs.end() ? &*found : nullptr;
}

const LayoutGroup* CommandLayout::group(const QString& tabKey, const QString& groupKey) const {
  const LayoutTab* found = tab(tabKey);
  if (found == nullptr) {
    return nullptr;
  }
  for (const LayoutGroup& group : found->groups) {
    if (group.key == groupKey) {
      return &group;
    }
  }
  return nullptr;
}

const LayoutEntry* CommandLayout::menu(const QString& key) const {
  for (const LayoutEntry& menu : menus) {
    if (menu.id == key) {
      return &menu;
    }
  }
  return nullptr;
}

std::vector<LayoutEntry>* CommandLayout::entries(const QString& place) {
  const QStringList keys = place.split(QLatin1Char('/'));
  if (keys.size() < 2) {
    return nullptr;
  }
  if (keys.first() == kMenuPrefix) {
    for (LayoutEntry& menu : menus) {
      if (menu.id == keys.at(1)) {
        return descend(&menu.entries, keys, 2);
      }
    }
    return nullptr;
  }
  for (LayoutTab& tab : tabs) {
    if (tab.key != keys.first()) {
      continue;
    }
    for (LayoutGroup& group : tab.groups) {
      if (group.key == keys.at(1)) {
        return descend(&group.entries, keys, 2);
      }
    }
  }
  return nullptr;
}

const std::vector<LayoutEntry>* CommandLayout::entries(const QString& place) const {
  return const_cast<CommandLayout*>(this)->entries(place);
}

CommandLayout CommandLayout::forSpace(const QString& space) const {
  CommandLayout layout = *this;
  for (LayoutTab& tab : layout.tabs) {
    for (LayoutGroup& group : tab.groups) {
      group.entries = entriesOfSpace(group.entries, space);
    }
  }
  return layout;
}

QString CommandLayout::spaceOf(const QString& id) const {
  for (const bool repeats : {false, true}) {
    for (const LayoutTab& tab : tabs) {
      for (const LayoutGroup& group : tab.groups) {
        QString space;
        if (findSpace(group.entries, id, repeats, QString(), &space)) {
          return space;
        }
      }
    }
  }
  return QString();
}

QString CommandLayout::duringAt(const QString& place, const QString& id) const {
  const std::vector<LayoutEntry>* found = entries(commandPlace(place, id));
  const int index = found != nullptr ? commandIndex(*found, id) : -1;
  return index >= 0 ? (*found)[static_cast<std::size_t>(index)].during : QString();
}

QStringList CommandLayout::places() const {
  QStringList places;
  for (const LayoutTab& tab : tabs) {
    for (const LayoutGroup& group : tab.groups) {
      const QString place = tab.key + QLatin1Char('/') + group.key;
      places.append(place);
      collectPlaces(group.entries, place, &places);
    }
  }
  for (const LayoutEntry& menu : menus) {
    const QString place = kMenuPrefix + QLatin1Char('/') + menu.id;
    places.append(place);
    collectPlaces(menu.entries, place, &places);
  }
  return places;
}

LayoutPlace CommandLayout::home(const QString& id) const {
  // Its first place that is no repeat (mitcad#1975), else its first.
  for (const bool repeats : {false, true}) {
    for (const LayoutTab& tab : tabs) {
      for (const LayoutGroup& group : tab.groups) {
        if (containsCommand(group.entries, id, repeats)) {
          return LayoutPlace{tab.key, group.key};
        }
      }
    }
  }
  return LayoutPlace();
}

QHash<QString, LayoutPlace> CommandLayout::homes() const {
  // In home's order.
  QHash<QString, LayoutPlace> homes;
  for (const bool repeats : {false, true}) {
    for (const LayoutTab& tab : tabs) {
      for (const LayoutGroup& group : tab.groups) {
        collectHomes(group.entries, LayoutPlace{tab.key, group.key}, repeats, &homes);
      }
    }
  }
  return homes;
}

QStringList CommandLayout::placesOf(const QString& id) const {
  // The tabs' places where it is no repeat first, so that the home (as
  // home() finds it) leads, then its repeats, then the menus.
  QStringList places;
  for (const bool repeats : {false, true}) {
    for (const LayoutTab& tab : tabs) {
      for (const LayoutGroup& group : tab.groups) {
        collectPlacesOf(group.entries, tab.key + QLatin1Char('/') + group.key, id, repeats, &places);
      }
    }
  }
  for (const bool repeats : {false, true}) {
    for (const LayoutEntry& menu : menus) {
      collectPlacesOf(menu.entries, kMenuPrefix + QLatin1Char('/') + menu.id, id, repeats, &places);
    }
  }
  return places;
}

QHash<QString, QStringList> CommandLayout::placesOfAll() const {
  // In placesOf's order.
  QHash<QString, QStringList> places;
  for (const bool repeats : {false, true}) {
    for (const LayoutTab& tab : tabs) {
      for (const LayoutGroup& group : tab.groups) {
        collectPlacesOfAll(group.entries, tab.key + QLatin1Char('/') + group.key, repeats, &places);
      }
    }
  }
  for (const bool repeats : {false, true}) {
    for (const LayoutEntry& menu : menus) {
      collectPlacesOfAll(menu.entries, kMenuPrefix + QLatin1Char('/') + menu.id, repeats, &places);
    }
  }
  return places;
}

QStringList CommandLayout::placedCommands() const {
  QStringList ids;
  for (const LayoutTab& tab : tabs) {
    for (const LayoutGroup& group : tab.groups) {
      collectCommands(group.entries, &ids);
    }
  }
  for (const LayoutEntry& menu : menus) {
    collectCommands(menu.entries, &ids);
  }
  return ids;
}

QStringList CommandLayout::groupKeys() const {
  QStringList keys;
  for (const LayoutTab& tab : tabs) {
    for (const LayoutGroup& group : tab.groups) {
      if (!keys.contains(group.key)) {
        keys.append(group.key);
      }
    }
  }
  return keys;
}

QStringList CommandLayout::submenuKeys() const {
  QStringList keys;
  for (const LayoutTab& tab : tabs) {
    for (const LayoutGroup& group : tab.groups) {
      collectKeys(group.entries, LayoutEntry::Kind::Submenu, &keys);
    }
  }
  for (const LayoutEntry& menu : menus) {
    if (!keys.contains(menu.id)) {
      keys.append(menu.id);
    }
    collectKeys(menu.entries, LayoutEntry::Kind::Submenu, &keys);
  }
  return keys;
}

QStringList CommandLayout::extraKeys() const {
  QStringList keys;
  for (const LayoutTab& tab : tabs) {
    for (const LayoutGroup& group : tab.groups) {
      collectKeys(group.entries, LayoutEntry::Kind::Extra, &keys);
    }
  }
  for (const LayoutEntry& menu : menus) {
    collectKeys(menu.entries, LayoutEntry::Kind::Extra, &keys);
  }
  return keys;
}

CommandLayout CommandLayout::resolved(const std::function<QString(const QString& id)>& canonical) const {
  CommandLayout layout = *this;
  for (LayoutTab& tab : layout.tabs) {
    for (LayoutGroup& group : tab.groups) {
      group.entries = resolvedEntries(group.entries, tab.key + QLatin1Char('/') + group.key, canonical, optional);
    }
  }
  for (LayoutEntry& menu : layout.menus) {
    menu.entries = resolvedEntries(menu.entries, kMenuPrefix + QLatin1Char('/') + menu.id, canonical, optional);
  }
  return layout;
}

QString CommandLayout::commandPlace(const QString& place, const QString& id) const {
  const std::vector<LayoutEntry>* found = entries(place);
  if (found == nullptr) {
    return QString();
  }
  if (commandIndex(*found, id) >= 0) {
    return place;
  }
  for (const LayoutEntry& entry : *found) {
    if (entry.kind == LayoutEntry::Kind::Submenu) {
      const QString inner = commandPlace(place + QLatin1Char('/') + entry.id, id);
      if (!inner.isEmpty()) {
        return inner;
      }
    }
  }
  return QString();
}

bool CommandLayout::hasButton(const QString& place, const QString& id) const {
  const std::vector<LayoutEntry>* found = entries(place);
  const int index = found != nullptr ? commandIndex(*found, id) : -1;
  return index >= 0 && (*found)[static_cast<std::size_t>(index)].button;
}

// ---------------------------------------------------------------------------
// The user's layer

LayoutUserLayer LayoutUserLayer::fromJson(const QJsonObject& json, QString* error) {
  LayoutUserLayer layer;
  const auto fail = [&layer, error](const QString& problem) {
    if (error != nullptr) {
      *error = problem;
    }
    layer = LayoutUserLayer();
    return layer;
  };
  if (!json.value(QStringLiteral("changes")).isArray()) {
    return fail(QStringLiteral("no list of changes"));
  }
  for (const QJsonValue& value : json.value(QStringLiteral("changes")).toArray()) {
    if (!value.isObject()) {
      return fail(QStringLiteral("a change is no object"));
    }
    const QJsonObject object = value.toObject();
    LayoutChange change;
    const QString op = object.value(QStringLiteral("op")).toString();
    if (op == QLatin1String("hide")) {
      change.op = LayoutChange::Op::Hide;
    } else if (op == QLatin1String("add")) {
      change.op = LayoutChange::Op::Add;
    } else if (op == QLatin1String("button")) {
      change.op = LayoutChange::Op::Button;
    } else if (op == QLatin1String("order")) {
      change.op = LayoutChange::Op::Order;
    } else if (op == QLatin1String("group")) {
      change.op = LayoutChange::Op::Group;
    } else {
      return fail(QStringLiteral("an unknown change \"%1\"").arg(op));
    }
    change.place = renamedTabPlace(object.value(QStringLiteral("place")).toString());
    change.id = object.value(QStringLiteral("id")).toString();
    change.after = object.value(QStringLiteral("after")).toString();
    change.on = object.value(QStringLiteral("on")).toBool(true);
    change.ids = stringList(object.value(QStringLiteral("ids")));
    if (change.place.isEmpty() || (change.op != LayoutChange::Op::Order && change.id.isEmpty())) {
      return fail(QStringLiteral("a change without its place or command"));
    }
    layer.changes.push_back(std::move(change));
  }
  // A layer without a version is of the first format.
  layer.version = json.value(QStringLiteral("version")).toInt(1);
  layer.hiddenTabs = stringList(json.value(QStringLiteral("hiddenTabs")));
  for (QString& tab : layer.hiddenTabs) {
    tab = renamedTabPlace(tab);
  }
  layer.hiddenTabs.removeDuplicates();
  // The Make tab hidden before it became the Make workspace's tabs (the
  // owner, 18.11.2026): all of them hidden. Its pins go to their
  // commands' tabs (ToolbarPins); its other changes name places that are
  // gone and are left out with the layout's log line.
  if (layer.hiddenTabs.removeAll(QStringLiteral("MAKE")) > 0) {
    for (const QString& tab : {QStringLiteral("MAKE_PRINT"), QStringLiteral("MAKE_LASER"), QStringLiteral("MAKE_SAW"),
                               QStringLiteral("MAKE_CNC")}) {
      if (!layer.hiddenTabs.contains(tab)) {
        layer.hiddenTabs.append(tab);
      }
    }
  }
  // The Simulate tab hidden before it became the Simulate workspace's tabs
  // (mitcad#5712): every study type's tab hidden.
  if (layer.hiddenTabs.removeAll(QStringLiteral("SIMULATE")) > 0) {
    for (const char* tab : {"SIMULATE_STATIC", "SIMULATE_MODAL", "SIMULATE_BUCKLING", "SIMULATE_THERMAL",
                            "SIMULATE_THERMAL_STRESS", "SIMULATE_NONLINEAR", "SIMULATE_TOPOLOGY",
                            "SIMULATE_PRINT_STRENGTH", "SIMULATE_AERODYNAMICS", "SIMULATE_PROPELLER",
                            "SIMULATE_WIND_TURBINE", "SIMULATE_FAN", "SIMULATE_PUMP", "SIMULATE_AIRFLOW", "SIMULATE_FATIGUE", "SIMULATE_DROP",
                            "SIMULATE_VIBRATION", "SIMULATE_LOUDSPEAKER"}) {
      const QString key = QString::fromLatin1(tab);
      if (!layer.hiddenTabs.contains(key)) {
        layer.hiddenTabs.append(key);
      }
    }
  }
  layer.hiddenGroups = stringList(json.value(QStringLiteral("hiddenGroups")));
  for (QString& place : layer.hiddenGroups) {
    place = renamedTabPlace(place);
  }
  layer.hiddenGroups.removeDuplicates();
  // The submenus' button choices (mitcad#3198); a value this version does
  // not know is left out, the submenu follows its commands' buttons.
  const QJsonObject submenus = json.value(QStringLiteral("submenuButtons")).toObject();
  for (auto it = submenus.begin(); it != submenus.end(); ++it) {
    const QString choice = it.value().toString();
    if (choice == QLatin1String("hidden")) {
      layer.submenuButtons.insert(renamedTabPlace(it.key()), SubmenuButton::Hidden);
    } else if (choice == QLatin1String("menu")) {
      layer.submenuButtons.insert(renamedTabPlace(it.key()), SubmenuButton::Menu);
    }
  }
  // The groups' button orders (mitcad#3396); an empty one is left out.
  const QJsonObject orders = json.value(QStringLiteral("buttonOrder")).toObject();
  for (auto it = orders.begin(); it != orders.end(); ++it) {
    QStringList keys = stringList(it.value());
    keys.removeDuplicates();
    if (!keys.isEmpty()) {
      layer.buttonOrders.insert(renamedTabPlace(it.key()), keys);
    }
  }
  const QJsonValue pins = json.value(QStringLiteral("pins"));
  if (!pins.isUndefined() && !pins.isObject()) {
    return fail(QStringLiteral("the pins are no object"));
  }
  const QJsonObject tabs = pins.toObject();
  for (auto it = tabs.begin(); it != tabs.end(); ++it) {
    const QStringList ids = stringList(it.value());
    if (!ids.isEmpty()) {
      QStringList& kept = layer.pins[renamedTabPlace(it.key())];
      for (const QString& id : ids) {
        if (!kept.contains(id)) {
          kept.append(id);
        }
      }
    }
  }
  return layer;
}

namespace {

// The ids of an earlier version's pins value: a string of ids joined by
// commas, or a list (an INI file's unquoted "a,b", a platform store's
// string list).
QStringList pinIds(const QVariant& value) {
  const QStringList parts = value.metaType().id() == QMetaType::QStringList ? value.toStringList()
                                                                            : QStringList{value.toString()};
  QStringList ids;
  for (const QString& part : parts) {
    for (const QString& id : part.split(QLatin1Char(','), Qt::SkipEmptyParts)) {
      const QString trimmed = id.trimmed();
      if (!trimmed.isEmpty() && !ids.contains(trimmed)) {
        ids.append(trimmed);
      }
    }
  }
  return ids;
}

} // namespace

QJsonObject LayoutUserLayer::toJson() const {
  QJsonArray array;
  for (const LayoutChange& change : changes) {
    QJsonObject object{{QStringLiteral("op"), opName(change.op)}, {QStringLiteral("place"), change.place}};
    if (change.op == LayoutChange::Op::Order) {
      object.insert(QStringLiteral("ids"), QJsonArray::fromStringList(change.ids));
    } else {
      object.insert(QStringLiteral("id"), change.id);
    }
    if ((change.op == LayoutChange::Op::Add || change.op == LayoutChange::Op::Group) && !change.after.isEmpty()) {
      object.insert(QStringLiteral("after"), change.after);
    }
    if (change.op == LayoutChange::Op::Button) {
      object.insert(QStringLiteral("on"), change.on);
    }
    array.append(object);
  }
  QJsonObject json{{QStringLiteral("version"), kVersion}, {QStringLiteral("changes"), array}};
  if (!pins.isEmpty()) {
    QJsonObject tabs;
    for (auto it = pins.cbegin(); it != pins.cend(); ++it) {
      tabs.insert(it.key(), QJsonArray::fromStringList(it.value()));
    }
    json.insert(QStringLiteral("pins"), tabs);
  }
  if (!hiddenTabs.isEmpty()) {
    json.insert(QStringLiteral("hiddenTabs"), QJsonArray::fromStringList(hiddenTabs));
  }
  if (!hiddenGroups.isEmpty()) {
    json.insert(QStringLiteral("hiddenGroups"), QJsonArray::fromStringList(hiddenGroups));
  }
  if (!submenuButtons.isEmpty()) {
    QJsonObject submenus;
    for (auto it = submenuButtons.cbegin(); it != submenuButtons.cend(); ++it) {
      if (it.value() != SubmenuButton::Default) {
        submenus.insert(it.key(), it.value() == SubmenuButton::Hidden ? QStringLiteral("hidden")
                                                                      : QStringLiteral("menu"));
      }
    }
    json.insert(QStringLiteral("submenuButtons"), submenus);
  }
  if (!buttonOrders.isEmpty()) {
    QJsonObject orders;
    for (auto it = buttonOrders.cbegin(); it != buttonOrders.cend(); ++it) {
      orders.insert(it.key(), QJsonArray::fromStringList(it.value()));
    }
    json.insert(QStringLiteral("buttonOrder"), orders);
  }
  return json;
}

void LayoutUserLayer::hide(const QString& place, const QString& id) {
  // An add of the command to the same place is undone instead.
  const auto added = std::find_if(changes.begin(), changes.end(), [&](const LayoutChange& change) {
    return change.op == LayoutChange::Op::Add && change.place == place && change.id == id;
  });
  if (added != changes.end()) {
    changes.erase(added);
    return;
  }
  LayoutChange change;
  change.op = LayoutChange::Op::Hide;
  change.place = place;
  change.id = id;
  changes.push_back(change);
}

void LayoutUserLayer::add(const QString& place, const QString& id, const QString& after) {
  // A hide of the command from the same place is undone instead.
  const auto hidden = std::find_if(changes.begin(), changes.end(), [&](const LayoutChange& change) {
    return change.op == LayoutChange::Op::Hide && change.place == place && change.id == id;
  });
  if (hidden != changes.end() && after.isEmpty()) {
    changes.erase(hidden);
    return;
  }
  LayoutChange change;
  change.op = LayoutChange::Op::Add;
  change.place = place;
  change.id = id;
  change.after = after;
  changes.push_back(change);
}

void LayoutUserLayer::move(const QString& from, const QString& to, const QString& id, const QString& after) {
  hide(from, id);
  add(to, id, after);
}

void LayoutUserLayer::setButton(const QString& place, const QString& id, bool on) {
  changes.erase(std::remove_if(changes.begin(), changes.end(),
                               [&](const LayoutChange& change) {
                                 return change.op == LayoutChange::Op::Button && change.place == place &&
                                        change.id == id;
                               }),
                changes.end());
  LayoutChange change;
  change.op = LayoutChange::Op::Button;
  change.place = place;
  change.id = id;
  change.on = on;
  changes.push_back(change);
}

void LayoutUserLayer::setOrder(const QString& place, const QStringList& ids) {
  changes.erase(std::remove_if(changes.begin(), changes.end(),
                               [&](const LayoutChange& change) {
                                 return change.op == LayoutChange::Op::Order && change.place == place;
                               }),
                changes.end());
  LayoutChange change;
  change.op = LayoutChange::Op::Order;
  change.place = place;
  change.ids = ids;
  changes.push_back(change);
}

void LayoutUserLayer::resetButton(const QString& place, const QString& id) {
  changes.erase(std::remove_if(changes.begin(), changes.end(),
                               [&](const LayoutChange& change) {
                                 return change.op == LayoutChange::Op::Button && change.place == place &&
                                        change.id == id;
                               }),
                changes.end());
}

void LayoutUserLayer::setTabHidden(const QString& tab, bool hidden) {
  hiddenTabs.removeAll(tab);
  if (hidden) {
    hiddenTabs.append(tab);
  }
}

void LayoutUserLayer::setGroupHidden(const QString& place, bool hidden) {
  hiddenGroups.removeAll(place);
  if (hidden) {
    hiddenGroups.append(place);
  }
}

namespace {

// Whether Reset Toolbar of `tab` drops the change: one of a place on the
// tab ("SOLID/CREATE", its submenus) or a move of one of the tab's groups.
bool tabChange(const LayoutChange& change, const QString& tab, const QString& prefix) {
  return change.place.startsWith(prefix) || (change.op == LayoutChange::Op::Group && change.place == tab);
}

} // namespace

void LayoutUserLayer::resetTab(const QString& tab) {
  const QString prefix = tab + QLatin1Char('/');
  changes.erase(std::remove_if(changes.begin(), changes.end(),
                               [&prefix, &tab](const LayoutChange& change) { return tabChange(change, tab, prefix); }),
                changes.end());
  pins.remove(tab);
  hiddenGroups.removeIf([&prefix](const QString& place) { return place.startsWith(prefix); });
  for (auto it = submenuButtons.begin(); it != submenuButtons.end();) {
    it = it.key().startsWith(prefix) ? submenuButtons.erase(it) : std::next(it);
  }
  for (auto it = buttonOrders.begin(); it != buttonOrders.end();) {
    it = it.key().startsWith(prefix) ? buttonOrders.erase(it) : std::next(it);
  }
}

bool LayoutUserLayer::tabChanged(const QString& tab) const {
  const QString prefix = tab + QLatin1Char('/');
  const auto onTab = [&prefix](const QString& place) { return place.startsWith(prefix); };
  return pins.contains(tab) || std::any_of(hiddenGroups.cbegin(), hiddenGroups.cend(), onTab) ||
         std::any_of(submenuButtons.keyBegin(), submenuButtons.keyEnd(), onTab) ||
         std::any_of(buttonOrders.keyBegin(), buttonOrders.keyEnd(), onTab) ||
         std::any_of(changes.begin(), changes.end(),
                     [&prefix, &tab](const LayoutChange& change) { return tabChange(change, tab, prefix); });
}

namespace {

// Whether `place` is the group's place or one of its submenus':
// "SKETCH/CREATE" and "SKETCH/CREATE/Lines" for "SKETCH/CREATE".
bool inGroupPlace(const QString& place, const QString& group) {
  return place == group || place.startsWith(group + QLatin1Char('/'));
}

} // namespace

void LayoutUserLayer::resetGroup(const QString& tab, const QString& group) {
  const QString place = tab + QLatin1Char('/') + group;
  // A group move's place is the tab: the group's position stays.
  changes.erase(std::remove_if(changes.begin(), changes.end(),
                               [&place](const LayoutChange& change) {
                                 return change.op != LayoutChange::Op::Group && inGroupPlace(change.place, place);
                               }),
                changes.end());
  for (auto it = submenuButtons.begin(); it != submenuButtons.end();) {
    it = inGroupPlace(it.key(), place) ? submenuButtons.erase(it) : std::next(it);
  }
  buttonOrders.remove(place);
}

bool LayoutUserLayer::groupChanged(const QString& tab, const QString& group) const {
  const QString place = tab + QLatin1Char('/') + group;
  const auto keys = submenuButtons.keys();
  return buttonOrders.contains(place) ||
         std::any_of(changes.begin(), changes.end(),
                     [&place](const LayoutChange& change) {
                       return change.op != LayoutChange::Op::Group && inGroupPlace(change.place, place);
                     }) ||
         std::any_of(keys.cbegin(), keys.cend(), [&place](const QString& key) { return inGroupPlace(key, place); });
}

void LayoutUserLayer::setSubmenuButton(const QString& place, SubmenuButton choice) {
  if (choice == SubmenuButton::Default) {
    submenuButtons.remove(place);
  } else {
    submenuButtons.insert(place, choice);
  }
}

void LayoutUserLayer::setButtonOrder(const QString& group, const QStringList& keys) {
  QStringList kept = keys;
  kept.removeAll(QString());
  kept.removeDuplicates();
  if (kept.isEmpty()) {
    buttonOrders.remove(group);
  } else {
    buttonOrders.insert(group, kept);
  }
}

QStringList LayoutUserLayer::orderedButtons(const QStringList& row, const QStringList& saved) {
  QStringList ordered;
  for (const QString& key : saved) {
    if (row.contains(key) && !ordered.contains(key)) {
      ordered << key;
    }
  }
  for (const QString& key : row) {
    if (!ordered.contains(key)) {
      ordered << key;
    }
  }
  return ordered;
}

QStringList LayoutUserLayer::movedButton(const QStringList& order, const QStringList& shown, const QString& key,
                                         int step) {
  const qsizetype at = shown.indexOf(key);
  const qsizetype next = at + step;
  if (at < 0 || (step != -1 && step != 1) || next < 0 || next >= shown.size() || !order.contains(key)) {
    return {};
  }
  const QString& neighbour = shown.at(next);
  QStringList moved = order;
  moved.removeAll(key);
  const qsizetype to = moved.indexOf(neighbour);
  if (to < 0) {
    return {};
  }
  // Just before the neighbour on the left, just after the one on the right
  // (past a folded button between them, which is not in sight).
  moved.insert(step < 0 ? to : to + 1, key);
  return moved;
}

void LayoutUserLayer::placeButtonLast(const QString& group, const QString& key, const QStringList& row,
                                      bool pinsAfter) {
  QStringList order = buttonOrder(group);
  if (order.isEmpty()) {
    if (!pinsAfter || row.isEmpty()) {
      return; // its menu entry is the group's last, and so is its button
    }
    order = row;
  }
  order.removeAll(key);
  order << key;
  setButtonOrder(group, order);
}

void LayoutUserLayer::reorderPins(const QString& group, const QStringList& pinned) {
  QStringList order = buttonOrder(group);
  qsizetype next = 0;
  for (QString& key : order) {
    if (pinned.contains(key) && next < pinned.size()) {
      key = pinned.at(next++);
    }
  }
  if (!order.isEmpty()) {
    setButtonOrder(group, order);
  }
}

void LayoutUserLayer::setButtonShown(const CommandLayout& defaults, const QString& place, const QString& id,
                                     bool on) {
  if (defaults.hasButton(place, id) == on) {
    resetButton(place, id);
  } else {
    setButton(place, id, on);
  }
}

bool LayoutUserLayer::buttonRemoved(const CommandLayout& defaults, const QString& place, const QString& id) const {
  if (!defaults.hasButton(place, id)) {
    return false;
  }
  return std::any_of(changes.begin(), changes.end(), [&place, &id](const LayoutChange& change) {
    return change.op == LayoutChange::Op::Button && !change.on && change.place == place && change.id == id;
  });
}

std::vector<LayoutButton> LayoutUserLayer::removedButtons(const CommandLayout& defaults, const QString& group) const {
  std::vector<LayoutButton> removed;
  const QString prefix = group + QLatin1Char('/');
  for (const LayoutChange& change : changes) {
    if (change.op != LayoutChange::Op::Button || change.on ||
        (change.place != group && !change.place.startsWith(prefix)) ||
        !defaults.hasButton(change.place, change.id)) {
      continue;
    }
    removed.push_back(LayoutButton{change.place, change.id});
  }
  return removed;
}

void LayoutUserLayer::setGroupOrder(const QString& tab, const QStringList& groups, const QStringList& defaultOrder,
                                    const QString& moved) {
  changes.erase(std::remove_if(changes.begin(), changes.end(),
                               [&tab](const LayoutChange& change) {
                                 return change.op == LayoutChange::Op::Group && change.place == tab;
                               }),
                changes.end());
  // The default's groups in the order wanted, with their places in the
  // default.
  QStringList wanted;
  std::vector<int> places;
  for (const QString& group : groups) {
    const qsizetype at = defaultOrder.indexOf(group);
    if (at >= 0 && !wanted.contains(group)) {
      wanted << group;
      places.push_back(static_cast<int>(at));
    }
  }
  // The most groups that keep the default's order among themselves (a
  // longest increasing run of their places), `moved` counted a little less
  // so that of two runs as long the one without it is kept.
  const std::size_t count = places.size();
  std::vector<int> best(count, 0);
  std::vector<int> previous(count, -1);
  int last = -1;
  for (std::size_t i = 0; i < count; ++i) {
    const int weight = wanted.at(static_cast<qsizetype>(i)) == moved ? 1 : 2;
    best[i] = weight;
    for (std::size_t j = 0; j < i; ++j) {
      if (places[j] < places[i] && best[j] + weight > best[i]) {
        best[i] = best[j] + weight;
        previous[i] = static_cast<int>(j);
      }
    }
    if (last < 0 || best[i] > best[static_cast<std::size_t>(last)]) {
      last = static_cast<int>(i);
    }
  }
  std::vector<bool> kept(count, false);
  for (int i = last; i >= 0; i = previous[static_cast<std::size_t>(i)]) {
    kept[static_cast<std::size_t>(i)] = true;
  }
  // The others moved, left to right, each after the group before it in the
  // order wanted: applied in turn to the default's order they give it.
  for (std::size_t i = 0; i < count; ++i) {
    if (kept[i]) {
      continue;
    }
    LayoutChange change;
    change.op = LayoutChange::Op::Group;
    change.place = tab;
    change.id = wanted.at(static_cast<qsizetype>(i));
    change.after = i > 0 ? wanted.at(static_cast<qsizetype>(i) - 1) : QString();
    changes.push_back(change);
  }
}

QStringList LayoutUserLayer::movedGroup(const QStringList& order, const QStringList& shown, const QString& group,
                                        int step) {
  const qsizetype at = shown.indexOf(group);
  const qsizetype next = at + step;
  if (at < 0 || (step != -1 && step != 1) || next < 0 || next >= shown.size()) {
    return {};
  }
  const qsizetype from = order.indexOf(group);
  const qsizetype to = order.indexOf(shown.at(next));
  if (from < 0 || to < 0) {
    return {};
  }
  QStringList moved = order;
  moved.swapItemsAt(from, to);
  return moved;
}

bool LayoutUserLayer::moveGroupToTab(const CommandLayout& defaults, const QString& from, const QString& to,
                                     const QString& group, const QString& oldAfter) {
  const LayoutTab* fromTab = defaults.tab(from);
  if (fromTab == nullptr || defaults.group(to, group) == nullptr) {
    return false;
  }
  const QString oldPlace = from + QLatin1Char('/') + group;
  const QString newPlace = to + QLatin1Char('/') + group;
  const auto ofGroup = [&oldPlace](const LayoutChange& change) {
    return change.op != LayoutChange::Op::Group &&
           (change.place == oldPlace || change.place.startsWith(oldPlace + QLatin1Char('/')));
  };
  // The group still under `from` too (mitcad#2859): its changes kept there
  // and copied to `to`'s, in their order (one already there not again);
  // `from`'s groups as they were.
  if (defaults.group(from, group) != nullptr) {
    const auto same = [](const LayoutChange& a, const LayoutChange& b) {
      return a.op == b.op && a.place == b.place && a.id == b.id && a.after == b.after && a.on == b.on &&
             a.ids == b.ids;
    };
    std::vector<LayoutChange> copies;
    for (const LayoutChange& change : changes) {
      if (!ofGroup(change)) {
        continue;
      }
      LayoutChange copy = change;
      copy.place = newPlace + change.place.mid(oldPlace.size());
      if (std::none_of(changes.begin(), changes.end(),
                       [&same, &copy](const LayoutChange& other) { return same(other, copy); })) {
        copies.push_back(std::move(copy));
      }
    }
    changes.insert(changes.end(), copies.begin(), copies.end());
    return !copies.empty();
  }
  bool changed = false;
  bool pastGroup = false;
  for (LayoutChange& change : changes) {
    if (change.op == LayoutChange::Op::Group) {
      pastGroup = pastGroup || (change.place == from && (change.id == group || change.after == group));
      continue;
    }
    if (ofGroup(change)) {
      change.place = newPlace + change.place.mid(oldPlace.size());
      changed = true;
    }
  }
  if (!pastGroup) {
    return changed;
  }
  // The earlier version's groups of the tab: the default's with the group
  // after `oldAfter`; the user's moves applied in turn as applied() does
  // (a move past a group the order lacks skipped), then the group left out.
  QStringList defaultOrder;
  for (const LayoutGroup& tabGroup : fromTab->groups) {
    defaultOrder << tabGroup.key;
  }
  QStringList order = defaultOrder;
  const qsizetype afterIndex = order.indexOf(oldAfter);
  order.insert(afterIndex >= 0 ? afterIndex + 1 : order.size(), group);
  for (const LayoutChange& change : changes) {
    if (change.op != LayoutChange::Op::Group || change.place != from || !order.contains(change.id) ||
        change.after == change.id || (!change.after.isEmpty() && !order.contains(change.after))) {
      continue;
    }
    order.removeAll(change.id);
    order.insert(change.after.isEmpty() ? 0 : order.indexOf(change.after) + 1, change.id);
  }
  order.removeAll(group);
  setGroupOrder(from, order, defaultOrder);
  return true;
}

bool LayoutUserLayer::renameGroup(const CommandLayout& defaults, const QString& tab, const QString& from,
                                  const QString& to) {
  if (defaults.group(tab, to) == nullptr || defaults.group(tab, from) != nullptr) {
    return false;
  }
  const QString oldPlace = tab + QLatin1Char('/') + from;
  const QString newPlace = tab + QLatin1Char('/') + to;
  // The place renamed when it is the group's or one of its submenus'.
  const auto renamed = [&oldPlace, &newPlace](const QString& place) -> QString {
    if (place == oldPlace || place.startsWith(oldPlace + QLatin1Char('/'))) {
      return newPlace + place.mid(oldPlace.size());
    }
    return QString();
  };
  bool changed = false;
  for (LayoutChange& change : changes) {
    if (change.op == LayoutChange::Op::Group) {
      if (change.place != tab) {
        continue;
      }
      if (change.id == from) {
        change.id = to;
        changed = true;
      }
      if (change.after == from) {
        change.after = to;
        changed = true;
      }
      continue;
    }
    const QString place = renamed(change.place);
    if (!place.isEmpty()) {
      change.place = place;
      changed = true;
    }
  }
  for (QString& hidden : hiddenGroups) {
    const QString place = renamed(hidden);
    if (!place.isEmpty()) {
      hidden = place;
      changed = true;
    }
  }
  hiddenGroups.removeDuplicates();
  // The maps' keys renamed; a key the new name already has keeps its value.
  const auto renameKeys = [&renamed, &changed](auto& map) {
    const QStringList keys = map.keys();
    for (const QString& key : keys) {
      const QString place = renamed(key);
      if (place.isEmpty()) {
        continue;
      }
      const auto value = map.take(key);
      if (!map.contains(place)) {
        map.insert(place, value);
      }
      changed = true;
    }
  };
  renameKeys(submenuButtons);
  renameKeys(buttonOrders);
  return changed;
}

bool LayoutUserLayer::moveCommandChanges(const CommandLayout& defaults, const QString& id, const QString& from,
                                         const QString& to) {
  if (defaults.commandPlace(to, id) != to || !defaults.commandPlace(from, id).isEmpty()) {
    return false;
  }
  const auto added = [this, &id](const QString& place) {
    return std::any_of(changes.begin(), changes.end(), [&id, &place](const LayoutChange& change) {
      return change.op == LayoutChange::Op::Add && change.place == place && change.id == id;
    });
  };
  // The user's own additions stay theirs: a command the user added back to
  // `from` keeps its changes there, and the user's own move of the command
  // into `to` (a hide at `from` and an add at `to`) stays as it is: its
  // hide is moot once the default has the command at `to` too.
  if (added(from)) {
    return false;
  }
  const bool addedThere = added(to);
  bool changed = false;
  for (LayoutChange& change : changes) {
    if (change.place != from || change.id != id) {
      continue;
    }
    if (change.op == LayoutChange::Op::Button || (change.op == LayoutChange::Op::Hide && !addedThere)) {
      change.place = to;
      changed = true;
    }
  }
  return changed;
}

bool LayoutUserLayer::migrateMeshTab(const CommandLayout& defaults) {
  const QString meshTab = QStringLiteral("MESH");
  const QString modify = QStringLiteral("SOLID/MODIFY");
  const QString menu = QStringLiteral("SOLID/MODIFY/Mesh");
  const QString convert = QStringLiteral("solid.convert_mesh");
  const LayoutTab* mesh = defaults.tab(meshTab);
  const std::vector<LayoutEntry>* menuEntries = defaults.entries(menu);
  const std::vector<LayoutEntry>* modifyEntries = defaults.entries(modify);
  if (mesh == nullptr || menuEntries == nullptr || modifyEntries == nullptr ||
      commandIndex(*menuEntries, convert) < 0 || commandIndex(*modifyEntries, convert) >= 0) {
    return false;
  }
  bool changed = false;
  // Convert Mesh into Solid's Mesh menu: its changes follow it; an addition
  // after it goes after the command before the menu (Wrap Body), where
  // Convert Mesh stood.
  QString beforeMenu;
  for (const LayoutEntry& entry : *modifyEntries) {
    if (entry.kind == LayoutEntry::Kind::Submenu && entry.id == QStringLiteral("Mesh")) {
      break;
    }
    beforeMenu = entry.kind == LayoutEntry::Kind::Command ? entry.id : QString();
  }
  for (LayoutChange& change : changes) {
    if (change.place != modify) {
      continue;
    }
    if ((change.op == LayoutChange::Op::Hide || change.op == LayoutChange::Op::Button) && change.id == convert) {
      change.place = menu;
      changed = true;
    } else if (change.op == LayoutChange::Op::Add && change.after == convert && !beforeMenu.isEmpty()) {
      change.after = beforeMenu;
      changed = true;
    }
  }
  // The MESH group's place that holds a command; empty when none does.
  const auto placeOnMesh = [&defaults, mesh, &meshTab](const QString& id) {
    for (const LayoutGroup& group : mesh->groups) {
      const QString place = defaults.commandPlace(meshTab + QLatin1Char('/') + group.key, id);
      if (!place.isEmpty()) {
        return place;
      }
    }
    return QString();
  };
  const auto same = [](const LayoutChange& a, const LayoutChange& b) {
    return a.op == b.op && a.place == b.place && a.id == b.id && a.after == b.after && a.on == b.on && a.ids == b.ids;
  };
  std::vector<LayoutChange> copies;
  const auto copy = [this, &copies, &same](LayoutChange change) {
    const auto equal = [&same, &change](const LayoutChange& other) { return same(other, change); };
    if (std::none_of(changes.begin(), changes.end(), equal) && std::none_of(copies.begin(), copies.end(), equal)) {
      copies.push_back(std::move(change));
    }
  };
  for (const LayoutChange& change : changes) {
    if (change.place != menu) {
      continue;
    }
    switch (change.op) {
    case LayoutChange::Op::Hide:
    case LayoutChange::Op::Button: {
      const QString place = placeOnMesh(change.id);
      if (!place.isEmpty()) {
        LayoutChange copied = change;
        copied.place = place;
        copy(std::move(copied));
      }
      break;
    }
    case LayoutChange::Op::Order:
      // Of each group the commands it holds, in the menu's order.
      for (const LayoutGroup& group : mesh->groups) {
        QStringList ids;
        for (const QString& id : change.ids) {
          if (commandIndex(group.entries, id) >= 0) {
            ids.append(id);
          }
        }
        if (ids.size() > 1) {
          LayoutChange copied = change;
          copied.place = meshTab + QLatin1Char('/') + group.key;
          copied.ids = ids;
          copy(std::move(copied));
        }
      }
      break;
    case LayoutChange::Op::Add: {
      LayoutChange copied = change;
      copied.place = change.after.isEmpty() ? QString() : placeOnMesh(change.after);
      if (copied.place.isEmpty()) {
        copied.place = meshTab + QStringLiteral("/MODIFY");
        copied.after.clear();
      }
      copy(std::move(copied));
      break;
    }
    case LayoutChange::Op::Group:
      break;
    }
  }
  changed = changed || !copies.empty();
  changes.insert(changes.end(), copies.begin(), copies.end());
  // A mesh command pinned to the Solid tab stays in Solid › Modify, which
  // still holds it in its Mesh menu.
  const QString solid = QStringLiteral("SOLID");
  if (pins.contains(solid)) {
    QStringList kept = pins.value(solid);
    for (QString& pin : kept) {
      if (!pin.contains(QLatin1Char('@')) && defaults.home(pin).tab == meshTab &&
          !defaults.commandPlace(modify, pin).isEmpty()) {
        pin += QStringLiteral("@MODIFY");
        changed = true;
      }
    }
    pins.insert(solid, kept);
  }
  return changed;
}

bool LayoutUserLayer::moveCommandToGroup(const CommandLayout& defaults, const QString& tab, const QString& id,
                                         const QString& from, const QString& to, const QString& before) {
  using Op = LayoutChange::Op;
  const QString oldPlace = tab + QLatin1Char('/') + from;
  const QString newPlace = tab + QLatin1Char('/') + to;
  if (defaults.commandPlace(newPlace, id) != newPlace || !defaults.commandPlace(oldPlace, id).isEmpty()) {
    return false;
  }
  // What the user saw, their changes applied in turn: the command in `from`
  // unless hidden there last (moved within the group it is hidden and added
  // again), in `to` only when they had added it.
  const bool ownButton = defaults.hasButton(newPlace, id);
  bool added = false;
  bool hidden = false;
  bool button = false; // its button in `from`
  for (const LayoutChange& change : changes) {
    if (change.id != id) {
      continue;
    }
    if (change.place == newPlace && (change.op == Op::Add || change.op == Op::Hide)) {
      added = change.op == Op::Add;
    } else if (change.place == oldPlace && (change.op == Op::Add || change.op == Op::Hide)) {
      hidden = change.op == Op::Hide;
    } else if (change.place == oldPlace && change.op == Op::Button) {
      button = change.on;
    }
  }
  bool changed = false;
  std::vector<LayoutChange> kept;
  kept.reserve(changes.size() + 1);
  for (LayoutChange change : changes) {
    if (change.op == Op::Group || (change.place != oldPlace && change.place != newPlace)) {
      kept.push_back(std::move(change));
      continue;
    }
    if (change.op == Op::Order) {
      if (change.place == oldPlace && change.ids.removeAll(id) > 0) {
        changed = true;
        if (change.ids.size() < 2) {
          continue; // an order of one command orders nothing
        }
      }
      kept.push_back(std::move(change));
      continue;
    }
    if (change.id != id) {
      if (change.op == Op::Add && change.place == oldPlace && change.after == id) {
        change.after = before;
        changed = true;
      }
      kept.push_back(std::move(change));
      continue;
    }
    // The button the user gave or took from their own addition in `to`.
    if (change.op == Op::Button && change.place == newPlace && added) {
      kept.push_back(std::move(change));
      continue;
    }
    changed = true;
  }
  if (hidden && !added) {
    LayoutChange hide;
    hide.op = Op::Hide;
    hide.place = newPlace;
    hide.id = id;
    kept.push_back(std::move(hide));
  }
  changes = std::move(kept);
  if (button && !hidden && !ownButton) {
    setButton(newPlace, id, true);
  }
  // The groups' button orders: `from`'s without it. In `to` its button takes
  // its default place, or goes after the ones the user ordered.
  if (buttonOrders.contains(oldPlace) && buttonOrders.value(oldPlace).contains(id)) {
    QStringList keys = buttonOrders.value(oldPlace);
    keys.removeAll(id);
    setButtonOrder(oldPlace, keys);
    changed = true;
  }
  // Its pin. The id alone names the command's one place on the tab: `from`
  // unless the user had hidden it there. A pin beside a button of its own
  // would show nothing, and come back once the user takes that button off.
  if (!hidden && pins.contains(tab)) {
    const QString pinned = id + QLatin1Char('@') + to;
    QStringList list;
    for (const QString& pin : pins.value(tab)) {
      if (pin != id && pin != id + QLatin1Char('@') + from) {
        list.append(pin);
        continue;
      }
      changed = true;
      if (!ownButton && !list.contains(pinned)) {
        list.append(pinned);
      }
    }
    list.removeDuplicates();
    if (list.isEmpty()) {
      pins.remove(tab);
    } else {
      pins.insert(tab, list);
    }
  }
  return changed;
}

bool LayoutUserLayer::keepGroupOrder(const CommandLayout& defaults, const QString& tab, const QString& added) {
  const LayoutTab* defaultTab = defaults.tab(tab);
  if (defaultTab == nullptr || defaults.group(tab, added) == nullptr ||
      std::none_of(changes.begin(), changes.end(), [&tab](const LayoutChange& change) {
        return change.op == LayoutChange::Op::Group && change.place == tab;
      })) {
    return false;
  }
  QStringList defaultOrder;
  for (const LayoutGroup& group : defaultTab->groups) {
    defaultOrder << group.key;
  }
  // The earlier version's order with the user's moves applied in turn, as
  // applied() does, then the new group after its neighbour.
  QStringList order = defaultOrder;
  order.removeAll(added);
  for (const LayoutChange& change : changes) {
    if (change.op != LayoutChange::Op::Group || change.place != tab || !order.contains(change.id) ||
        change.after == change.id || (!change.after.isEmpty() && !order.contains(change.after))) {
      continue;
    }
    order.removeAll(change.id);
    order.insert(change.after.isEmpty() ? 0 : order.indexOf(change.after) + 1, change.id);
  }
  const qsizetype place = defaultOrder.indexOf(added);
  order.insert(place > 0 ? order.indexOf(defaultOrder.at(place - 1)) + 1 : 0, added);
  setGroupOrder(tab, order, defaultOrder);
  return true;
}

CommandLayout LayoutUserLayer::applied(const CommandLayout& base) const {
  CommandLayout layout = base;
  for (const LayoutChange& change : changes) {
    if (change.op == LayoutChange::Op::Group) {
      // The group taken out and put after `after` (first when empty); the
      // groups not moved (a later version's too) stay where they are.
      const auto tab = std::find_if(layout.tabs.begin(), layout.tabs.end(),
                                    [&change](const LayoutTab& candidate) { return candidate.key == change.place; });
      std::vector<LayoutGroup>* groups = tab != layout.tabs.end() ? &tab->groups : nullptr;
      const auto keyed = [groups](const QString& key) {
        return std::find_if(groups->begin(), groups->end(),
                            [&key](const LayoutGroup& candidate) { return candidate.key == key; });
      };
      QString missing;
      if (groups == nullptr || keyed(change.id) == groups->end()) {
        missing = change.id;
      } else if (change.after == change.id ||
                 (!change.after.isEmpty() && keyed(change.after) == groups->end())) {
        missing = change.after;
      }
      if (!missing.isEmpty()) {
        qInfo().noquote() << QStringLiteral("Layout: the user's move of the group %1 skipped: no group %2 on %3")
                                 .arg(change.id, missing, change.place);
        continue;
      }
      const auto from = keyed(change.id);
      LayoutGroup group = std::move(*from);
      groups->erase(from);
      const auto at = change.after.isEmpty() ? groups->begin() : keyed(change.after) + 1;
      groups->insert(at, std::move(group));
      continue;
    }
    std::vector<LayoutEntry>* entries = layout.entries(change.place);
    if (entries == nullptr) {
      qInfo().noquote() << QStringLiteral("Layout: the user's %1 of %2 skipped: no place %3")
                               .arg(opName(change.op), change.id, shownPath(change.place));
      continue;
    }
    switch (change.op) {
    case LayoutChange::Op::Hide:
      entries->erase(std::remove_if(entries->begin(), entries->end(),
                                    [&change](const LayoutEntry& entry) {
                                      return entry.kind == LayoutEntry::Kind::Command && entry.id == change.id;
                                    }),
                     entries->end());
      break;
    case LayoutChange::Op::Add: {
      if (commandIndex(*entries, change.id) >= 0) {
        break;
      }
      const int after = change.after.isEmpty() ? -1 : commandIndex(*entries, change.after);
      const auto at = after >= 0 ? entries->begin() + after + 1 : entries->end();
      LayoutEntry added = LayoutEntry::command(change.id);
      // A command of one of a drawing's spaces (mitcad#6208) stays there
      // in the group the user gave it too.
      added.space = base.spaceOf(change.id);
      // So does one shown only while something lasts (mitcad#6869).
      added.during = base.duringAt(base.placesOf(change.id).value(0), change.id);
      entries->insert(at, std::move(added));
      break;
    }
    case LayoutChange::Op::Button: {
      const int index = commandIndex(*entries, change.id);
      if (index >= 0) {
        (*entries)[static_cast<std::size_t>(index)].button = change.on;
      }
      break;
    }
    case LayoutChange::Op::Order: {
      // The listed commands' places in the list, filled in the given order.
      std::vector<std::size_t> positions;
      std::vector<LayoutEntry> moved;
      for (const QString& id : change.ids) {
        const int index = commandIndex(*entries, id);
        if (index >= 0) {
          positions.push_back(static_cast<std::size_t>(index));
          moved.push_back((*entries)[static_cast<std::size_t>(index)]);
        }
      }
      std::sort(positions.begin(), positions.end());
      for (std::size_t i = 0; i < positions.size(); ++i) {
        (*entries)[positions[i]] = moved[i];
      }
      break;
    }
    case LayoutChange::Op::Group:
      break; // above
    }
  }
  return layout;
}

namespace {

const QString kFileMenu = QStringLiteral("menu/FILE");

bool isFileMenuPlace(const QString& place) {
  return place == kFileMenu || place.startsWith(kFileMenu + QLatin1Char('/'));
}

// The File menu before mitcad#2628: each command's place in it.
QString oldFileMenuPlace(const QString& id) {
  static const std::pair<const char*, const char*> places[] = {
      {"file.new_design", ""},           {"file.open", ""},
      {"file.open_from_project", ""},    {"file.open_read_only", ""},
      {"file.close", ""},                {"file.save", ""},
      {"file.save_as", ""},              {"file.save_to_project", ""},
      {"file.save_version", ""},         {"file.version_history", ""},
      {"file.design_properties", ""},    {"file.design_instructions", ""},
      {"file.review_ai_content", ""},    {"cloud.turn_on", ""},
      {"file.import", ""},               {"file.export", ""},
      {"file.export_script", ""},        {"view.export_snapshot", ""},
      {"view.export_turntable", ""},
      {"file.create_drawing", ""},       {"file.export_drawing", ""},
      {"file.print", ""},                {"file.recover", ""},
      {"file.exit", ""},                 {"file.new_project", "PROJECT"},
      {"file.open_project", "PROJECT"},  {"file.open_remote", "PROJECT"},
      {"file.sync", "PROJECT"},          {"file.check_remote", "PROJECT"},
      {"file.remote_browser", "PROJECT"}, {"file.project_settings", "PROJECT"},
      {"file.web_viewer", "PROJECT"},    {"file.update_web_viewer", "PROJECT"},
      {"cloud.sign_in", "MITCAD CLOUD"}, {"cloud.open", "MITCAD CLOUD"},
      {"cloud.new_project", "MITCAD CLOUD"}, {"cloud.move_project", "MITCAD CLOUD"},
      {"cloud.publish_design", "MITCAD CLOUD"}, {"cloud.retry", "MITCAD CLOUD"},
      {"cloud.pull", "MITCAD CLOUD"},    {"cloud.rights", "MITCAD CLOUD"},
      {"cloud.sign_out", "MITCAD CLOUD"}};
  const QByteArray wanted = id.toUtf8();
  for (const auto& [command, submenu] : places) {
    if (wanted == command) {
      return submenu[0] == '\0' ? kFileMenu : kFileMenu + QLatin1Char('/') + QLatin1String(submenu);
    }
  }
  return QString();
}

} // namespace

int LayoutUserLayer::migrateFileMenu(const CommandLayout& defaults) {
  const QString goneSubmenu = kFileMenu + QStringLiteral("/MITCAD CLOUD");
  // The command's places in the new File menu.
  const auto newPlaces = [&defaults](const QString& id) {
    QStringList places;
    for (const QString& place : defaults.placesOf(id)) {
      if (isFileMenuPlace(place)) {
        places.append(place);
      }
    }
    return places;
  };
  int count = 0;
  std::vector<LayoutChange> kept;
  for (LayoutChange change : changes) {
    if (!isFileMenuPlace(change.place)) {
      kept.push_back(std::move(change));
      continue;
    }
    const bool fromGone = change.place == goneSubmenu;
    if (fromGone) {
      change.place = kFileMenu; // the submenu is gone: its additions go to the File menu
    }
    const QString old = oldFileMenuPlace(change.id);
    const QStringList now = newPlaces(change.id);
    bool keep = true;
    switch (change.op) {
    case LayoutChange::Op::Hide:
      if (!old.isEmpty() && now.isEmpty()) {
        keep = false; // it left the menu
      } else if (!old.isEmpty() && !now.contains(change.place)) {
        change.place = now.first(); // it moved with the default
        ++count;
      }
      break;
    case LayoutChange::Op::Add:
      // The old menu's own entry moved about in it: it left with the menu.
      // A command of the user's own stays.
      if (!old.isEmpty() && now.isEmpty()) {
        keep = false;
      } else if (fromGone) {
        ++count;
      }
      break;
    case LayoutChange::Op::Order:
    case LayoutChange::Op::Button:
    case LayoutChange::Op::Group:
      // An order of the gone submenu means nothing; elsewhere an order of
      // entries no longer there orders nothing.
      keep = !fromGone;
      break;
    }
    if (!keep) {
      ++count;
      continue;
    }
    kept.push_back(std::move(change));
  }
  changes = std::move(kept);
  version = kVersion;
  return count;
}

// ---------------------------------------------------------------------------
// The store

CommandLayoutStore::CommandLayoutStore(const QString& defaultPath, QObject* parent)
    : QObject(parent), m_defaultPath(defaultPath.isEmpty() ? kDefaultResource : defaultPath) {
  load();
}

CommandLayoutStore& CommandLayoutStore::instance() {
  // Made at the first use and kept to the end, after the windows.
  static CommandLayoutStore* store = new CommandLayoutStore();
  return *store;
}

int CommandLayoutStore::loadCount() { return s_loadCount; }

QString CommandLayoutStore::settingsKey() { return QStringLiteral("commandLayout/user"); }

QString CommandLayoutStore::oldPinsGroup() { return QStringLiteral("toolbarPins"); }

bool CommandLayoutStore::migratePins() {
  QSettings settings;
  settings.beginGroup(oldPinsGroup());
  const QStringList tabs = settings.childKeys();
  if (tabs.isEmpty()) {
    return false;
  }
  int count = 0;
  for (const QString& tab : tabs) {
    const QStringList ids = pinIds(settings.value(tab));
    // A tab the layer already has pins of keeps them (the layer is newer).
    const QString key = renamedTabPlace(tab);
    if (!ids.isEmpty() && !m_user.pins.contains(key)) {
      m_user.pins.insert(key, ids);
      count += static_cast<int>(ids.size());
    }
  }
  settings.endGroup();
  settings.remove(oldPinsGroup());
  qInfo().noquote() << QStringLiteral("Layout: moved %1 toolbar pins into the user layer").arg(count);
  return true;
}

void CommandLayoutStore::save() {
  QSettings settings;
  if (m_user.isEmpty()) {
    settings.remove(settingsKey());
    m_stored.clear();
  } else {
    m_stored = QString::fromUtf8(QJsonDocument(m_user.toJson()).toJson(QJsonDocument::Compact));
    settings.setValue(settingsKey(), m_stored);
  }
}

void CommandLayoutStore::setPins(const QString& tab, const QStringList& ids) {
  if (ids.isEmpty()) {
    m_user.pins.remove(tab);
  } else {
    m_user.pins.insert(tab, ids);
  }
  save();
}

void CommandLayoutStore::load() {
  ++s_loadCount;
  m_notice.clear();
  QFile file(m_defaultPath);
  QString error;
  if (!file.open(QIODevice::ReadOnly)) {
    qWarning().noquote() << QStringLiteral("Layout: the default layout %1 cannot be read").arg(m_defaultPath);
    m_defaults = CommandLayout();
  } else {
    QJsonParseError parse;
    const QJsonDocument document = QJsonDocument::fromJson(file.readAll(), &parse);
    m_defaults = CommandLayout::fromJson(document.object(), &error);
    if (parse.error != QJsonParseError::NoError || !error.isEmpty()) {
      qWarning().noquote() << QStringLiteral("Layout: the default layout is malformed: %1")
                                  .arg(parse.error != QJsonParseError::NoError ? parse.errorString() : logname::text(error));
    }
  }
  m_defaultHomes = m_defaults.homes();
  m_user = LayoutUserLayer();
  const QString stored = QSettings().value(settingsKey()).toString();
  m_stored = stored;
  // The format the layer was saved in, before a move below makes it the
  // current one (LayoutUserLayer::kVersion).
  int readVersion = LayoutUserLayer::kVersion;
  if (!stored.isEmpty()) {
    QJsonParseError parse;
    const QJsonDocument document = QJsonDocument::fromJson(stored.toUtf8(), &parse);
    error.clear();
    if (parse.error == QJsonParseError::NoError && document.isObject()) {
      m_user = LayoutUserLayer::fromJson(document.object(), &error);
    } else {
      error = parse.errorString();
    }
    if (!error.isEmpty()) {
      // The default instead; the stored layer stays until the user changes
      // or restores the layout.
      m_user = LayoutUserLayer();
      m_notice = tr("Your toolbar and menu layout could not be read, so the default layout is shown.");
      qWarning().noquote() << QStringLiteral("Layout: the user's layout is malformed (%1): the default is used")
                                  .arg(logname::text(error));
    } else if (m_user.version < LayoutUserLayer::kVersion) {
      readVersion = m_user.version;
      // A layer of an earlier File menu (mitcad#2628), once; a layer of 2
      // may have it already, and stays as it is then. A layer of 3 has it
      // (its own additions of a command of the old File menu stay).
      if (readVersion < 3) {
        const int moved = m_user.migrateFileMenu(m_defaults);
        qInfo().noquote() << QStringLiteral("Layout: the user's layer moved to the File menu of version %1 (%2 "
                                            "changes dropped or moved)")
                                 .arg(3)
                                 .arg(moved);
      }
      m_user.version = LayoutUserLayer::kVersion;
      save();
    }
  }
  // The toolbar's pins of an earlier version (mitcad#1951), once.
  const bool pinsMoved = migratePins();
  // The Assemble group on a tab of its own (mitcad#2690): a layer of an
  // earlier version keeps its changes of the group there, once; with the
  // group back on Solid (mitcad#2859) they are copied, kept on Solid too.
  // Only for a layer of the first format: a later one's changes of
  // SOLID/ASSEMBLE are the Solid group's own, and stay its own.
  const bool groupMoved =
      readVersion < 2 && m_user.moveGroupToTab(m_defaults, QStringLiteral("SOLID"), QStringLiteral("ASSEMBLY"),
                                                 QStringLiteral("ASSEMBLE"), QStringLiteral("MODIFY"));
  if (groupMoved) {
    qInfo().noquote() << QStringLiteral("Layout: the user's changes of SOLID/ASSEMBLE also applied to ASSEMBLY/ASSEMBLE");
  }
  // The Build tab's PROFILE group renamed PLACE, with Mount Component moved
  // into it from CONNECT (mitcad#4609): a layer saved before keeps its
  // changes of both, once (neither does anything again: the default has
  // no PROFILE group and no Mount Component in CONNECT).
  const bool groupRenamed = m_user.renameGroup(m_defaults, QStringLiteral("BUILD"), QStringLiteral("PROFILE"),
                                               QStringLiteral("PLACE"));
  const bool mountMoved = m_user.moveCommandChanges(m_defaults, QStringLiteral("build.mount"),
                                                    QStringLiteral("BUILD/CONNECT"), QStringLiteral("BUILD/PLACE"));
  if (groupRenamed || mountMoved) {
    qInfo().noquote() << QStringLiteral("Layout: the user's changes of BUILD/PROFILE applied to BUILD/PLACE");
  }
  // The Mesh tab (mitcad#5250): a layer of an earlier version keeps its
  // changes of the Solid tab's Mesh menu and of Convert Mesh, and gives
  // them to the Mesh tab, once.
  const bool meshMoved = readVersion < 4 && m_user.migrateMeshTab(m_defaults);
  if (meshMoved) {
    qInfo().noquote() << QStringLiteral("Layout: the user's changes of SOLID/MODIFY/Mesh also applied to the MESH tab");
  }
  // Motion Study from the Assemble groups to the Inspect groups, and the
  // Assembly tab's Inspect group itself (mitcad#7585): a layer of an earlier
  // version keeps what the user did with the command and their order of the
  // tab's groups, once. After the Assemble group's changes were copied to
  // the Assembly tab (above), so that a layer of the first format has them
  // on both tabs.
  bool studyMoved = false;
  if (readVersion < 5) {
    for (const QString& tab : {QStringLiteral("ASSEMBLY"), QStringLiteral("SOLID")}) {
      if (m_user.moveCommandToGroup(m_defaults, tab, QStringLiteral("assemble.motion_study"),
                                    QStringLiteral("ASSEMBLE"), QStringLiteral("INSPECT"),
                                    QStringLiteral("assemble.animate_joint"))) {
        studyMoved = true;
        qInfo().noquote() << QStringLiteral("Layout: the user's changes of assemble.motion_study in %1/ASSEMBLE "
                                            "applied to %1/INSPECT")
                                 .arg(tab);
      }
    }
  }
  const bool orderKept =
      readVersion < 5 && m_user.keepGroupOrder(m_defaults, QStringLiteral("ASSEMBLY"), QStringLiteral("INSPECT"));
  if (orderKept) {
    qInfo().noquote() << QStringLiteral("Layout: the user's order of ASSEMBLY's groups kept with INSPECT");
  }
  if (pinsMoved || groupMoved || groupRenamed || mountMoved || meshMoved || studyMoved || orderKept) {
    save();
  }
  apply();
  qInfo().noquote() << QStringLiteral("Layout: loaded (%1 changes of the user's)").arg(static_cast<int>(m_user.changes.size()));
}

void CommandLayoutStore::apply() {
  m_layout = m_user.applied(m_defaults);
  // The unfinished features (mitcad#7998): their tabs whole, whose groups
  // repeat other tabs' commands, and their commands.
  m_layout.tabs.erase(std::remove_if(m_layout.tabs.begin(), m_layout.tabs.end(),
                                     [](const LayoutTab& tab) { return unfinished::tabHidden(tab.key); }),
                      m_layout.tabs.end());
  const QStringList withheld = m_withheld + unfinished::hiddenCommands();
  if (withheld.isEmpty()) {
    return;
  }
  for (LayoutTab& tab : m_layout.tabs) {
    // A group whose commands are all withheld goes too.
    std::vector<LayoutGroup> kept;
    for (LayoutGroup& group : tab.groups) {
      const bool had = showsAnything(group.entries);
      group.entries = entriesWithout(group.entries, withheld);
      if (!had || showsAnything(group.entries)) {
        kept.push_back(std::move(group));
      }
    }
    tab.groups = std::move(kept);
  }
  m_layout.menus = entriesWithout(m_layout.menus, withheld);
}

void CommandLayoutStore::setWithheld(const QStringList& ids) {
  if (ids == m_withheld) {
    return;
  }
  m_withheld = ids;
  apply();
  qInfo().noquote() << QStringLiteral("Layout: withheld %1")
                           .arg(ids.isEmpty() ? QStringLiteral("nothing") : ids.join(QStringLiteral(", ")));
  emit changed();
}

void CommandLayoutStore::setUserLayer(const LayoutUserLayer& layer) {
  ++s_loadCount;
  m_user = layer;
  m_notice.clear();
  save();
  apply();
  qInfo().noquote() << QStringLiteral("Layout: changed (%1 changes of the user's)").arg(static_cast<int>(m_user.changes.size()));
  emit changed();
}

void CommandLayoutStore::restoreDefault() {
  setUserLayer(LayoutUserLayer());
  qInfo().noquote() << QStringLiteral("Layout: the default restored");
}

void CommandLayoutStore::reload() {
  load();
  emit changed();
}

bool CommandLayoutStore::reloadIfChanged() {
  QSettings settings;
  settings.beginGroup(oldPinsGroup());
  const bool oldPins = !settings.childKeys().isEmpty();
  settings.endGroup();
  if (!oldPins && settings.value(settingsKey()).toString() == m_stored) {
    return false;
  }
  reload();
  return true;
}

const CommandLayout& commandLayout() { return CommandLayoutStore::instance().layout(); }

LayoutPlace defaultHome(const QString& id) { return CommandLayoutStore::instance().defaultHome(id); }

} // namespace mitcad
