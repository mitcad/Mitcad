// SPDX-License-Identifier: MIT
#include "SpaceData.hpp"

#include <algorithm>
#include <utility>

#include <QCoreApplication>
#include <QDir>
#include <QDirIterator>
#include <QFileInfo>
#include <QJsonArray>
#include <QRegularExpression>
#include <QJsonValue>
#include <QUrl>

#include "../files/CloudAddress.hpp"
#include "../mcp/LogNames.hpp"
#include "../projects/ProjectRowText.hpp"
#include "../projects/ProjectsTree.hpp"

namespace mitcad::spaces {
namespace {

// The context lupdate gives tr() in this namespace, where the catalogue keeps these texts.
QString tr(const char* text) { return QCoreApplication::translate("mitcad::spaces", text); }

bool failed(const QJsonObject& answer) { return answer.value(QStringLiteral("error")).isObject(); }

QString errorClass(const QJsonObject& answer) {
  return answer.value(QStringLiteral("error")).toObject().value(QStringLiteral("class")).toString();
}

QJsonObject command(const char* name, const QString& service) {
  return {{QStringLiteral("cmd"), QString::fromLatin1(name)}, {QStringLiteral("service"), service}};
}

Usage readUsage(const QJsonValue& value) {
  Usage usage;
  const QJsonObject object = value.toObject();
  if (object.value(QStringLiteral("used_bytes")).isDouble()) {
    usage.used = static_cast<qint64>(object.value(QStringLiteral("used_bytes")).toDouble());
    usage.limit = object.value(QStringLiteral("limit_bytes")).isDouble()
                      ? static_cast<qint64>(object.value(QStringLiteral("limit_bytes")).toDouble())
                      : -1;
  }
  return usage;
}

// A number in the header's short form: one decimal under 10 ("1.2", "5",
// "188").
QString shortNumber(double value) {
  const QString text = QString::number(value, 'f', value >= 10.0 ? 0 : 1);
  return text.endsWith(QLatin1String(".0")) ? text.chopped(2) : text;
}

// Bytes in the header's short form: "1.2 GB", "5 GB", "340 MB", "12 KB".
QString bytesText(qint64 bytes) {
  const double value = static_cast<double>(bytes);
  if (value >= 1e9) {
    return QStringLiteral("%1 GB").arg(shortNumber(value / 1e9));
  }
  if (value >= 1e6) {
    return QStringLiteral("%1 MB").arg(shortNumber(value / 1e6));
  }
  return QStringLiteral("%1 KB").arg(shortNumber(value / 1e3));
}

// What was not done, for the failure's second half on a network failure.
QString nothingDone(Action action) {
  switch (action) {
  case Action::Move:
    return tr("nothing was moved");
  case Action::Rename:
    return tr("nothing was renamed");
  case Action::Delete:
    return tr("nothing was deleted");
  case Action::Restore:
    return tr("it is still in the trash");
  case Action::NewFolder:
  case Action::Create:
    return tr("nothing was made");
  default:
    return tr("nothing changed");
  }
}

// "Could not move Terrace", by the action.
QString couldNot(Action action, const QString& name) {
  switch (action) {
  case Action::Load:
    return tr("Could not read the projects in MitCad Cloud");
  case Action::Open:
    return tr("Could not open %1").arg(name);
  case Action::Move:
    return tr("Could not move %1").arg(name);
  case Action::Rename:
    return tr("Could not rename %1").arg(name);
  case Action::NewFolder:
    return tr("Could not make the folder %1").arg(name);
  case Action::Delete:
    return tr("Could not delete %1").arg(name);
  case Action::MakePrivate:
    return tr("Could not make %1 private").arg(name);
  case Action::MakePublic:
    return tr("Could not make %1 public").arg(name);
  case Action::Create:
    return tr("Could not make %1").arg(name);
  case Action::Download:
    return tr("Could not download a copy of %1").arg(name);
  case Action::Publish:
    return tr("Could not publish %1").arg(name);
  case Action::Tag:
    return tr("Could not change the tags of %1").arg(name);
  case Action::Describe:
    return tr("Could not change the description of %1").arg(name);
  case Action::Restore:
    return tr("Could not restore %1").arg(name);
  }
  return tr("Could not do it");
}

} // namespace

bool proPlan(const QString& plan) {
  const QString word = plan.trimmed().toLower();
  return !word.isEmpty() && word != QLatin1String("community") && word != QLatin1String("free");
}

QVector<Group> groups(bool cloudShown, const QString& plan, const QVector<Space>& spaces) {
  QVector<Group> list;
  Group projects;
  projects.kind = GroupKind::Projects;
  projects.key = QStringLiteral("projects");
  projects.title = tr("Projects");
  projects.addText = tr("Add Project…");
  list << projects;
  if (!cloudShown) {
    return list;
  }
  for (const Space& space : spaces) {
    if (!space.personal()) {
      continue;
    }
    Group mine;
    mine.kind = GroupKind::Public;
    mine.key = QStringLiteral("public");
    mine.title = tr("My public projects");
    mine.addText = tr("New Public Project…");
    mine.spaceId = space.id;
    mine.rootId = space.rootId;
    mine.spaceName = mine.title;
    mine.role = space.role;
    // The personal space's quota: on the public group's header.
    mine.usage = space.usage;
    list << mine;
    if (proPlan(plan)) {
      Group hidden = mine;
      hidden.kind = GroupKind::Private;
      hidden.key = QStringLiteral("private");
      hidden.title = tr("My private projects");
      hidden.addText = tr("New Private Project…");
      hidden.spaceName = hidden.title;
      hidden.usage = Usage();
      list << hidden;
    }
    break;
  }
  for (const Space& space : spaces) {
    if (space.personal()) {
      continue;
    }
    Group organisation;
    organisation.kind = GroupKind::Organisation;
    organisation.key = QStringLiteral("org:") + space.id;
    organisation.title = space.name;
    organisation.addText = tr("New Project…");
    organisation.spaceId = space.id;
    organisation.rootId = space.rootId;
    organisation.spaceName = space.name;
    organisation.role = space.role;
    organisation.usage = space.usage;
    list << organisation;
  }
  return list;
}

QVector<Group> targetGroups(const QVector<Group>& groups) {
  QVector<Group> list;
  for (const Group& group : groups) {
    const bool kind = group.kind == GroupKind::Public || group.kind == GroupKind::Organisation;
    const bool writes = group.role == QLatin1String("editor") || group.role == QLatin1String("manager");
    if (kind && writes) {
      list << group;
    }
  }
  return list;
}

bool inGroup(const Item& item, const Group& group) {
  if (!group.cloud() || item.spaceId != group.spaceId) {
    return false;
  }
  if (item.folder()) {
    return true;
  }
  switch (group.kind) {
  case GroupKind::Public:
    return !item.isPrivate;
  case GroupKind::Private:
    return item.isPrivate;
  default:
    return true;
  }
}

QString usageText(const Usage& usage) {
  if (!usage.known()) {
    return {};
  }
  if (usage.limit <= 0) {
    return tr("%1 used").arg(bytesText(usage.used));
  }
  // "1.2 of 5 GB": the unit once when both are in it.
  const QString used = bytesText(usage.used);
  const QString limit = bytesText(usage.limit);
  const QString unit = limit.section(QLatin1Char(' '), 1);
  if (used.section(QLatin1Char(' '), 1) == unit) {
    return tr("%1 of %2").arg(used.section(QLatin1Char(' '), 0, 0), limit);
  }
  return tr("%1 of %2").arg(used, limit);
}

bool nearlyFull(const Usage& usage) {
  return usage.known() && usage.limit > 0 && usage.used * 10 >= usage.limit * 9;
}

QString usageTip(const Usage& usage, const QString& where) {
  if (!usage.known()) {
    return {};
  }
  if (usage.limit <= 0) {
    return tr("%1 uses %2").arg(where, bytesText(usage.used));
  }
  if (usage.used >= usage.limit) {
    return tr("%1 is full: %2 of %3 used. Saving stops until there is room")
        .arg(where, bytesText(usage.used), bytesText(usage.limit));
  }
  if (nearlyFull(usage)) {
    return tr("%1 is nearly full: %2 of %3 used. Saving stops when it is full")
        .arg(where, bytesText(usage.used), bytesText(usage.limit));
  }
  return tr("%1 uses %2 of %3").arg(where, bytesText(usage.used), bytesText(usage.limit));
}

QJsonObject spacesCommand(const QString& service) { return command("spaces", service); }

QJsonObject childrenCommand(const QString& service, const QString& id) {
  QJsonObject cmd = command("children", service);
  cmd.insert(QStringLiteral("id"), id);
  return cmd;
}

QJsonObject newFolderCommand(const QString& service, const QString& parentId, const QString& name) {
  QJsonObject cmd = command("folder_create", service);
  cmd.insert(QStringLiteral("parent_id"), parentId);
  cmd.insert(QStringLiteral("name"), name.trimmed());
  return cmd;
}

QJsonObject renameCommand(const QString& service, const QString& id, const QString& name) {
  QJsonObject cmd = command("resource_rename", service);
  cmd.insert(QStringLiteral("id"), id);
  cmd.insert(QStringLiteral("name"), name.trimmed());
  return cmd;
}

QStringList tagsFromText(const QString& text) {
  QStringList out;
  for (const QString& raw : text.split(QLatin1Char(','))) {
    QString word;
    for (const QChar c : raw.trimmed().toLower()) {
      if (c.isSpace()) {
        word += QLatin1Char('-');
      } else if (c.isLetterOrNumber() || c == QLatin1Char('-')) {
        word += c;
      }
    }
    while (word.startsWith(QLatin1Char('-'))) {
      word.remove(0, 1);
    }
    while (word.endsWith(QLatin1Char('-'))) {
      word.chop(1);
    }
    word = word.left(32);
    if (!word.isEmpty() && !out.contains(word)) {
      out << word;
    }
  }
  return out.mid(0, 12);
}

QString tagsText(const QStringList& tags) { return tags.join(QStringLiteral(", ")); }

QJsonObject tagsCommand(const QString& service, const QString& id, const QStringList& tags) {
  QJsonObject cmd = command("resource_tags", service);
  cmd.insert(QStringLiteral("id"), id);
  cmd.insert(QStringLiteral("tags"), QJsonArray::fromStringList(tags));
  return cmd;
}

QJsonObject suggestTagsCommand(const QString& service, const QString& typed) {
  QJsonObject cmd = command("tags_suggest", service);
  cmd.insert(QStringLiteral("q"), typed.trimmed().toLower());
  return cmd;
}

QJsonObject descriptionCommand(const QString& service, const QString& id, const QString& description) {
  QJsonObject cmd = command("resource_description", service);
  cmd.insert(QStringLiteral("id"), id);
  cmd.insert(QStringLiteral("description"), description.trimmed());
  return cmd;
}

QVector<Design> readDesigns(const QJsonObject& project) {
  QVector<Design> list;
  for (const QJsonValue& value : project.value(QStringLiteral("files")).toArray()) {
    const QJsonObject file = value.toObject();
    Design design;
    design.fileId = file.value(QStringLiteral("file_id")).toString();
    design.path = file.value(QStringLiteral("path")).toString();
    if (design.fileId.isEmpty() || !design.path.endsWith(QLatin1String(".mitcad"), Qt::CaseInsensitive)) {
      continue;
    }
    for (const QJsonValue& tag : file.value(QStringLiteral("tags")).toArray()) {
      design.tags << tag.toString();
    }
    list << design;
  }
  return list;
}

const Design* findDesign(const QVector<Design>& designs, const QString& path) {
  const QString wanted = QDir::fromNativeSeparators(path);
  for (const Design& design : designs) {
    if (design.path == wanted) {
      return &design;
    }
  }
  // A service that names a design by its file name alone: the one design
  // of that name.
  const QString fileName = wanted.section(QLatin1Char('/'), -1);
  const Design* found = nullptr;
  for (const Design& design : designs) {
    if (design.path.section(QLatin1Char('/'), -1) == fileName) {
      if (found != nullptr) {
        return nullptr;
      }
      found = &design;
    }
  }
  return found;
}

bool publishedProject(const QJsonObject& project) {
  const QString state = project.value(QStringLiteral("state")).toString();
  if (!state.isEmpty()) {
    return state == QLatin1String("published");
  }
  return !project.value(QStringLiteral("publications")).toArray().isEmpty();
}

QJsonObject moveCommand(const QString& service, const QStringList& ids, const QString& parentId) {
  QJsonObject cmd = command("resource_move", service);
  cmd.insert(QStringLiteral("ids"), QJsonArray::fromStringList(ids));
  cmd.insert(QStringLiteral("parent_id"), parentId);
  return cmd;
}

QJsonObject deleteCommand(const QString& service, const QString& id) {
  QJsonObject cmd = command("resource_delete", service);
  cmd.insert(QStringLiteral("id"), id);
  return cmd;
}

QJsonObject restoreCommand(const QString& service, const QString& id) {
  QJsonObject cmd = command("resource_restore", service);
  cmd.insert(QStringLiteral("id"), id);
  return cmd;
}

QJsonObject privateCommand(const QString& service, const QString& id, bool makePrivate, const QString& licence) {
  QJsonObject cmd = command("resource_private", service);
  cmd.insert(QStringLiteral("id"), id);
  cmd.insert(QStringLiteral("private"), makePrivate);
  if (!licence.isEmpty()) {
    cmd.insert(QStringLiteral("licence"), licence);
  }
  return cmd;
}

QJsonObject createCommand(const QString& service, const QString& parentId, const QString& name, const QString& dir,
                          const QString& licence, bool makePrivate) {
  QJsonObject cmd = command("create_project", service);
  cmd.insert(QStringLiteral("parent_id"), parentId);
  cmd.insert(QStringLiteral("name"), name.trimmed());
  cmd.insert(QStringLiteral("dir"), dir);
  if (!licence.isEmpty()) {
    cmd.insert(QStringLiteral("licence"), licence);
  }
  if (makePrivate) {
    cmd.insert(QStringLiteral("private"), true);
  }
  return cmd;
}

QJsonObject openCommand(const QString& service, const QString& id, const QString& dir) {
  QJsonObject cmd = command("open", service);
  cmd.insert(QStringLiteral("id"), id);
  cmd.insert(QStringLiteral("dir"), dir);
  return cmd;
}

QJsonObject downloadCommand(const QString& service, const QString& id, const QString& dir) {
  QJsonObject cmd = command("download_copy", service);
  cmd.insert(QStringLiteral("id"), id);
  cmd.insert(QStringLiteral("dir"), dir);
  return cmd;
}

QJsonObject moveToCloudCommand(const QString& service, const QString& parentId, const QString& name,
                               const QString& dir, const QString& licence, const QString& source,
                               const QString& part, bool allHistory) {
  QJsonObject cmd = createCommand(service, parentId, name, dir, licence, false);
  cmd.insert(QStringLiteral("source"), source);
  if (!part.isEmpty()) {
    cmd.insert(QStringLiteral("part"), part);
  }
  if (allHistory) {
    cmd.insert(QStringLiteral("history"), QStringLiteral("all"));
  }
  return cmd;
}

QJsonObject publishDesignCommand(const QString& service, const QString& parentId, const QString& name,
                                 const QString& dir, const QString& licence, bool makePrivate, const QString& design,
                                 const QString& client, const QJsonObject& instructions) {
  QJsonObject cmd = createCommand(service, parentId, name, dir, licence, makePrivate);
  cmd.insert(QStringLiteral("design"), design);
  if (!client.isEmpty()) {
    cmd.insert(QStringLiteral("client"), client);
  }
  // The instructions for AI assistants the publisher chose (mitcad#5776):
  // "design_instructions" true, "project_instructions" the text; none else.
  if (instructions.value(QStringLiteral("design_instructions")).toBool()) {
    cmd.insert(QStringLiteral("design_instructions"), true);
  }
  // Its Notebook, when the publisher chose it (mitcad#8137).
  if (instructions.value(QStringLiteral("notebook")).toBool()) {
    cmd.insert(QStringLiteral("notebook"), true);
  }
  const QString project = instructions.value(QStringLiteral("project_instructions")).toString();
  if (!project.isEmpty()) {
    cmd.insert(QStringLiteral("project_instructions"), project);
  }
  return cmd;
}

QVector<Space> readSpaces(const QJsonObject& answer, QString* plan) {
  QVector<Space> list;
  if (plan != nullptr) {
    *plan = failed(answer) ? QString() : answer.value(QStringLiteral("plan")).toString();
  }
  if (failed(answer)) {
    return list;
  }
  for (const QJsonValue& value : answer.value(QStringLiteral("spaces")).toArray()) {
    const QJsonObject object = value.toObject();
    Space space;
    space.id = object.value(QStringLiteral("id")).toString();
    space.kind = object.value(QStringLiteral("kind")).toString();
    space.name = object.value(QStringLiteral("name")).toString();
    // The Start page and the pickers log their rows by these names: a report
    // masks them (mitcad#6885).
    logname::remember(logname::Kind::Project, space.name);
    space.rootId = object.value(QStringLiteral("root_id")).toString(space.id);
    space.role = object.value(QStringLiteral("role")).toString();
    space.usage = readUsage(object.value(QStringLiteral("usage")));
    if (!space.id.isEmpty()) {
      list << space;
    }
  }
  // The personal space first, as the groups have it.
  std::stable_sort(list.begin(), list.end(), [](const Space& a, const Space& b) { return a.personal() && !b.personal(); });
  return list;
}

Item readItem(const QJsonObject& resource) {
  Item item;
  item.id = resource.value(QStringLiteral("id")).toString();
  item.kind = resource.value(QStringLiteral("kind")).toString() == QLatin1String("folder") ? Item::Kind::Folder
                                                                                            : Item::Kind::Project;
  item.name = resource.value(QStringLiteral("name")).toString();
  logname::remember(logname::Kind::Project, item.name);
  item.parentId = resource.value(QStringLiteral("parent_id")).toString();
  item.spaceId = resource.value(QStringLiteral("space_id")).toString();
  item.access = resource.value(QStringLiteral("access")).toString();
  item.licence = resource.value(QStringLiteral("licence")).toString();
  item.isPrivate = resource.value(QStringLiteral("private")).toBool();
  for (const QJsonValue& tag : resource.value(QStringLiteral("tags")).toArray()) {
    item.tags << tag.toString();
  }
  item.description = resource.value(QStringLiteral("description")).toString();
  return item;
}

QVector<Item> readItems(const QJsonObject& answer) {
  QVector<Item> list;
  if (failed(answer)) {
    return list;
  }
  for (const QJsonValue& value : answer.value(QStringLiteral("items")).toArray()) {
    const QJsonObject resource = value.toObject();
    const QString kind = resource.value(QStringLiteral("kind")).toString();
    // The Start page shows folders and projects (a file shared alone opens
    // from Open from Cloud).
    if (kind != QLatin1String("folder") && kind != QLatin1String("project")) {
      continue;
    }
    list << readItem(resource);
  }
  return list;
}

QString failureText(const QJsonObject& answer, Action action, const QString& name, const QString& where) {
  if (!failed(answer)) {
    return {};
  }
  const QString cls = errorClass(answer);
  const QString head = couldNot(action, name);
  if (cls == QLatin1String("network") || cls == QLatin1String("timed_out")) {
    return tr("Could not reach MitCad Cloud: %1. Try again when you are online.").arg(nothingDone(action));
  }
  if (cls == QLatin1String("pro_required")) {
    return tr("%1: private projects need MitCad Cloud Pro.").arg(head);
  }
  // The service runs without paid plans (mitcad#2386): no project of a
  // personal space can be made private.
  if (cls == QLatin1String("always_public")) {
    return tr("%1: every project in My public projects is public, from its first save.").arg(head);
  }
  if (cls == QLatin1String("forbidden")) {
    if (!where.isEmpty() && (action == Action::Move || action == Action::Rename || action == Action::Delete)) {
      return tr("%1: in %2 you may open projects but not move, rename or delete them. An admin of the "
                "organization can.")
          .arg(head, where);
    }
    return tr("%1: you do not have the right for this.").arg(head);
  }
  if (cls == QLatin1String("name_taken")) {
    return tr("%1: that name is taken there. Choose another one.").arg(head);
  }
  if (cls == QLatin1String("not_found")) {
    return tr("%1: it is no longer in MitCad Cloud, or you no longer have access to it.").arg(head);
  }
  if (cls == QLatin1String("signed_out") || cls == QLatin1String("sign_in_ended")) {
    return tr("%1: sign in to MitCad Cloud first.").arg(head);
  }
  if (cls == QLatin1String("locked")) {
    return tr("%1: someone is editing a design in it.").arg(head);
  }
  if (cls == QLatin1String("quota_exceeded")) {
    return tr("%1: the storage is full.").arg(head);
  }
  if (cls == QLatin1String("too_many_requests")) {
    return tr("%1: too many attempts. Try again in a moment.").arg(head);
  }
  // The service's own reason when it gives one in words (mitcad#2355:
  // "Personal spaces have no folders; make a project."), never one that
  // carries an id; else the core's own words (they never carry ids).
  const QJsonObject error = answer.value(QStringLiteral("error")).toObject();
  QString message = error.value(QStringLiteral("detail")).toObject().value(QStringLiteral("message")).toString().simplified();
  static const QRegularExpression id(QStringLiteral("[0-9a-fA-F]{8}-[0-9a-fA-F]{4}-|[0-9a-fA-F]{24,}"));
  if (message.size() > 300 || id.match(message).hasMatch()) {
    message.clear();
  }
  if (message.isEmpty()) {
    message = error.value(QStringLiteral("message")).toString();
  }
  if (message.isEmpty()) {
    message = tr("MitCad Cloud refused it");
  }
  if (message.endsWith(QLatin1Char('.'))) {
    message.chop(1);
  }
  return QStringLiteral("%1: %2.").arg(head, message);
}

bool nameTaken(const QJsonObject& answer) { return errorClass(answer) == QLatin1String("name_taken"); }

QString nameTakenText(const QString& name, const QString& where) {
  return tr("%1 is in %2 already: choose another name.").arg(name, where);
}

QString nameProblem(const QString& name) {
  const QString trimmed = name.trimmed();
  if (trimmed.isEmpty()) {
    return tr("Type a name.");
  }
  if (trimmed.contains(QLatin1Char('/'))) {
    return tr("A name cannot hold a slash.");
  }
  if (trimmed.size() > 200) {
    return tr("A name has at most 200 characters.");
  }
  return {};
}

QString noticeText(const Change& change) {
  if (change.kind == Change::Kind::Rename) {
    const QString old = change.entries.isEmpty() ? QString() : change.entries.first().name;
    return tr("Renamed %1 to %2.").arg(old, change.newName);
  }
  if (change.kind == Change::Kind::Delete) {
    const QString name = change.entries.isEmpty() ? QString() : change.entries.first().name;
    return tr("Deleted %1 from MitCad Cloud.").arg(name);
  }
  if (change.entries.size() == 1) {
    return tr("Moved %1 to %2.").arg(change.entries.first().name, change.toName);
  }
  const int n = static_cast<int>(change.entries.size());
  return change.projects
             ? QCoreApplication::translate("mitcad::spaces", "Moved %n projects to %1.", nullptr, n).arg(change.toName)
             : QCoreApplication::translate("mitcad::spaces", "Moved %n items to %1.", nullptr, n).arg(change.toName);
}

QString undoneText(const Change& change) {
  if (change.kind == Change::Kind::Rename) {
    const QString old = change.entries.isEmpty() ? QString() : change.entries.first().name;
    return tr("Renamed %1 back to %2.").arg(change.newName, old);
  }
  if (change.kind == Change::Kind::Delete) {
    const QString name = change.entries.isEmpty() ? QString() : change.entries.first().name;
    return tr("Restored %1.").arg(name);
  }
  if (change.entries.size() == 1) {
    return tr("Moved %1 back.").arg(change.entries.first().name);
  }
  return QCoreApplication::translate("mitcad::spaces", "Moved %n back.", nullptr,
                                     static_cast<int>(change.entries.size()));
}

QVector<QJsonObject> undoCommands(const Change& change, const QString& service) {
  QVector<QJsonObject> commands;
  if (change.kind == Change::Kind::Rename) {
    if (!change.entries.isEmpty()) {
      commands << renameCommand(service, change.entries.first().id, change.entries.first().name);
    }
    return commands;
  }
  if (change.kind == Change::Kind::Delete) {
    for (const Change::Entry& entry : change.entries) {
      commands << restoreCommand(service, entry.id);
    }
    return commands;
  }
  // One move back per folder they came from, in the order they moved.
  QStringList froms;
  QHash<QString, QStringList> ids;
  for (const Change::Entry& entry : change.entries) {
    if (!froms.contains(entry.from)) {
      froms << entry.from;
    }
    ids[entry.from] << entry.id;
  }
  for (const QString& from : std::as_const(froms)) {
    commands << moveCommand(service, ids.value(from), from);
  }
  return commands;
}

Change movedChange(const QJsonObject& answer, const QString& toId, const QString& toName,
                   const QHash<QString, Item>& known) {
  Change change;
  change.kind = Change::Kind::Move;
  change.toId = toId;
  change.toName = toName;
  for (const QJsonValue& value : answer.value(QStringLiteral("moved")).toArray()) {
    const QJsonObject moved = value.toObject();
    Change::Entry entry;
    entry.id = moved.value(QStringLiteral("id")).toString();
    entry.name = moved.value(QStringLiteral("name")).toString();
    entry.from = moved.value(QStringLiteral("from")).toString();
    if (known.value(entry.id).folder() ||
        moved.value(QStringLiteral("resource")).toObject().value(QStringLiteral("kind")).toString() ==
            QLatin1String("folder")) {
      change.projects = false;
    }
    change.entries << entry;
  }
  return change;
}

QVector<Part> splitParts(const QString& root, const QString& projectName) {
  QVector<Part> parts;
  const QDir dir(root);
  const auto designsIn = [](const QString& folder, bool deep) {
    int count = 0;
    QDirIterator it(folder, {QStringLiteral("*.mitcad")}, QDir::Files,
                    deep ? QDirIterator::Subdirectories : QDirIterator::NoIteratorFlags);
    while (it.hasNext()) {
      it.next();
      ++count;
    }
    return count;
  };
  QStringList folders = dir.entryList(QDir::Dirs | QDir::NoDotAndDotDot, QDir::Name | QDir::IgnoreCase);
  for (const QString& folder : std::as_const(folders)) {
    if (folder.startsWith(QLatin1Char('.'))) {
      continue; // .mitcad, .git
    }
    const int designs = designsIn(dir.filePath(folder), true);
    if (designs > 0) {
      parts << Part{folder, folder, designs};
    }
  }
  const int top = designsIn(root, false);
  if (top > 0) {
    parts << Part{QStringLiteral("/"), projectName, top};
  }
  return parts;
}

bool splitByDefault(int topFolders) { return topFolders > 3; }

QVector<Item> searchItems(const QHash<QString, Item>& items, const QString& text) {
  QVector<Item> found;
  const QString wanted = text.trimmed();
  if (wanted.isEmpty()) {
    return found;
  }
  for (const Item& item : items) {
    if (item.name.contains(wanted, Qt::CaseInsensitive)) {
      found << item;
    }
  }
  std::sort(found.begin(), found.end(), [](const Item& a, const Item& b) {
    const int folded = a.name.compare(b.name, Qt::CaseInsensitive);
    return folded != 0 ? folded < 0 : a.id < b.id;
  });
  return found;
}

QString projectIcon(const ProjectRow& row, const RowMarks& marks) {
  if (marks.icon == QLatin1String("warning")) {
    return marks.icon;
  }
  switch (row.kind) {
  case ProjectRow::Kind::Cloud:
    return QStringLiteral("git-remote");
  case ProjectRow::Kind::MitCadCloud:
    return marks.icon.isEmpty() ? QStringLiteral("cloud-synced") : marks.icon;
  case ProjectRow::Kind::Missing:
  case ProjectRow::Kind::Unreadable:
    return QStringLiteral("warning");
  default:
    return QStringLiteral("folder");
  }
}

QString kindText(const ProjectRow& row) {
  switch (row.kind) {
  case ProjectRow::Kind::Cloud: {
    const QString host = remoteHost(row.remoteUrl);
    return host.isEmpty() ? tr("Versions also in a git remote") : tr("Versions also on %1").arg(host);
  }
  case ProjectRow::Kind::MitCadCloud:
    return tr("MitCad Cloud");
  default:
    return tr("Only on this computer");
  }
}

QString remoteHost(const QString& url) {
  const QString text = url.trimmed();
  if (text.isEmpty()) {
    return {};
  }
  // A Windows folder ("C:/srv/team.git", "C:\srv\team.git"): no host, not
  // a host "C".
  if (text.size() >= 3 && text.at(0).isLetter() && text.at(1) == QLatin1Char(':') &&
      (text.at(2) == QLatin1Char('/') || text.at(2) == QLatin1Char('\\'))) {
    return {};
  }
  const QUrl parsed(text);
  if (parsed.isValid() && !parsed.host().isEmpty()) {
    return parsed.host();
  }
  // scp-like "git@github.com:owner/repo.git" (as git: no slash before the
  // colon, else a folder).
  const qsizetype at = text.indexOf(QLatin1Char('@'));
  const qsizetype colon = text.indexOf(QLatin1Char(':'), at + 1);
  if (colon > at + 1 && !text.contains(QLatin1String("://")) && !text.left(colon).contains(QLatin1Char('/'))) {
    return text.mid(at + 1, colon - at - 1);
  }
  // A shared folder: no host.
  return {};
}

QString groupsLine(const QVector<Group>& groups) {
  QStringList names;
  for (const Group& group : groups) {
    const QString usage = usageText(group.usage);
    names << (usage.isEmpty() ? group.title : QStringLiteral("%1 (%2)").arg(group.title, usage));
  }
  return QStringLiteral("Start page groups: %1").arg(names.join(QStringLiteral(" | ")));
}

QString groupLine(const Group& group, const QStringList& rows) {
  return QStringLiteral("Start page group %1: %2")
      .arg(group.key, rows.isEmpty() ? QStringLiteral("none") : rows.join(QStringLiteral(" | ")));
}

QString projectName(const ProjectRow& row) {
  if (!row.displayName.trimmed().isEmpty()) {
    return row.displayName.trimmed();
  }
  const QString folder = !row.folderName.isEmpty() ? row.folderName : QFileInfo(QDir::cleanPath(row.root)).fileName();
  return folder.isEmpty() ? row.name : folder;
}

QVector<ProjectRow> withStartNames(QVector<ProjectRow> rows) {
  for (ProjectRow& row : rows) {
    row.name = projectName(row);
  }
  return rows;
}

QString remoteText(const ProjectRow& row) {
  if (row.kind != ProjectRow::Kind::Cloud || row.remoteUrl.trimmed().isEmpty()) {
    return {};
  }
  // As the Projects panel names it: without the scheme, the user and ".git".
  const QString address = repositoryAddressOf(row.remoteUrl);
  return address.isEmpty() ? QString() : tr("Remote: %1").arg(address);
}

} // namespace mitcad::spaces
