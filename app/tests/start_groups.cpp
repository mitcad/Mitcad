// SPDX-License-Identifier: MIT
// The Start page's projects grouped by where they live (mitcad#2336,
// cloud/SpaceData.hpp, cloud/CloudSpaces.hpp): the groups by the account's
// kind (free, Pro, an organization) and with the cloud off; the usage on a
// header; one icon and text per project kind; against a stand-in for the
// service's commands: the listing fetched, a folder filled when opened, a
// folder made, a name already there asked again, a project moved and the
// move undone, a rename and its undo, a delete, Make Private refused
// without Pro and allowed with it, nothing sent while off; the search over
// what was fetched; Move to MitCad Cloud split into a project per folder.
#include "UnitTests.hpp"
#include "cloud/CloudSpaces.hpp"
#include "cloud/SpaceData.hpp"
#include "files/StartBrowser.hpp"
#include "projects/ProjectRowText.hpp"
#include "projects/ProjectsTree.hpp"

#include <cstdio>
#include <functional>
#include <utility>

#include <QCoreApplication>
#include <QDir>
#include <QFile>
#include <QFileInfo>
#include <QHash>
#include <QJsonArray>
#include <QJsonObject>
#include <QJsonValue>
#include <QSettings>
#include <QString>
#include <QStringList>
#include <QTemporaryDir>
#include <QVector>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "start_groups.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

using namespace mitcad;

spaces::Space space(const QString& id, const QString& kind, const QString& name) {
  spaces::Space s;
  s.id = id;
  s.kind = kind;
  s.name = name;
  s.rootId = id;
  s.role = kind == QLatin1String("personal") ? QStringLiteral("manager") : QStringLiteral("editor");
  return s;
}

QStringList titles(const QVector<spaces::Group>& groups) {
  QStringList list;
  for (const spaces::Group& group : groups) {
    list << group.title;
  }
  return list;
}

void groupTests() {
  const QVector<spaces::Space> free{space(QStringLiteral("s1"), QStringLiteral("personal"), QStringLiteral("Ada"))};
  // The cloud off (or no account): Projects alone.
  CHECK(titles(spaces::groups(false, QStringLiteral("pro"), free)) == QStringList{QStringLiteral("Projects")});
  // A free account: My public projects after Projects.
  QVector<spaces::Group> groups = spaces::groups(true, QStringLiteral("community"), free);
  CHECK(titles(groups) == (QStringList{QStringLiteral("Projects"), QStringLiteral("My public projects")}));
  CHECK(groups.at(0).addText == QStringLiteral("Add Project…"));
  CHECK(groups.at(1).addText == QStringLiteral("New Public Project…"));
  CHECK(groups.at(1).key == QLatin1String("public"));
  CHECK(groups.at(1).rootId == QLatin1String("s1"));
  CHECK(!groups.at(0).cloud() && groups.at(1).cloud());
  // Pro: My private projects too.
  groups = spaces::groups(true, QStringLiteral("pro"), free);
  CHECK(titles(groups) == (QStringList{QStringLiteral("Projects"), QStringLiteral("My public projects"),
                                       QStringLiteral("My private projects")}));
  CHECK(groups.at(2).addText == QStringLiteral("New Private Project…"));
  CHECK(spaces::proPlan(QStringLiteral("pro")) && spaces::proPlan(QStringLiteral("Enterprise")));
  CHECK(!spaces::proPlan(QString()) && !spaces::proPlan(QStringLiteral("community")) &&
        !spaces::proPlan(QStringLiteral("free")));
  // An organization: its own group, named after it, after the personal ones.
  QVector<spaces::Space> withOrg = free;
  withOrg.prepend(space(QStringLiteral("o1"), QStringLiteral("organisation"), QStringLiteral("Example Machines")));
  groups = spaces::groups(true, QStringLiteral("community"), withOrg);
  CHECK(titles(groups) == (QStringList{QStringLiteral("Projects"), QStringLiteral("My public projects"),
                                       QStringLiteral("Example Machines")}));
  CHECK(groups.at(2).addText == QStringLiteral("New Project…"));
  CHECK(groups.at(2).key == QLatin1String("org:o1"));

  // Who shows what: a personal space's projects by their privacy, its
  // folders in both; an organization's all of its own.
  spaces::Item item;
  item.spaceId = QStringLiteral("s1");
  const QVector<spaces::Group> pro = spaces::groups(true, QStringLiteral("pro"), free);
  CHECK(spaces::inGroup(item, pro.at(1)) && !spaces::inGroup(item, pro.at(2)));
  item.isPrivate = true;
  CHECK(!spaces::inGroup(item, pro.at(1)) && spaces::inGroup(item, pro.at(2)));
  item.kind = spaces::Item::Kind::Folder;
  CHECK(spaces::inGroup(item, pro.at(1)) && spaces::inGroup(item, pro.at(2)));
  CHECK(!spaces::inGroup(item, pro.at(0)));
  CHECK(!spaces::inGroup(item, groups.at(2)));

  // The usage on a header.
  spaces::Usage usage;
  CHECK(spaces::usageText(usage).isEmpty());
  usage.used = 1'200'000'000;
  usage.limit = 5'000'000'000;
  CHECK(spaces::usageText(usage) == QStringLiteral("1.2 of 5 GB"));
  CHECK(!spaces::nearlyFull(usage));
  usage.used = 188'000'000'000;
  usage.limit = 200'000'000'000;
  CHECK(spaces::usageText(usage) == QStringLiteral("188 of 200 GB"));
  CHECK(spaces::nearlyFull(usage));
  CHECK(spaces::usageTip(usage, QStringLiteral("Example Machines")) ==
        QStringLiteral("Example Machines is nearly full: 188 GB of 200 GB used. Saving stops when it is full"));
  usage.used = 340'000'000;
  usage.limit = 5'000'000'000;
  CHECK(spaces::usageText(usage) == QStringLiteral("340 MB of 5 GB"));
  usage.limit = -1;
  CHECK(spaces::usageText(usage) == QStringLiteral("340 MB used"));
  CHECK(spaces::groupsLine(spaces::groups(true, QStringLiteral("community"), free)) ==
        QStringLiteral("Start page groups: Projects | My public projects"));
}

void iconTests() {
  ProjectRow local;
  local.kind = ProjectRow::Kind::Local;
  CHECK(spaces::projectIcon(local, RowMarks()) == QLatin1String("folder"));
  CHECK(spaces::kindText(local) == QStringLiteral("Only on this computer"));
  // A git remote: its own icon, never the cloud's, and its host in words.
  ProjectRow git;
  git.kind = ProjectRow::Kind::Cloud;
  git.remoteUrl = QStringLiteral("https://github.com/ada/robot-arm.git");
  RowMarks marks;
  marks.icon = QStringLiteral("cloud-synced");
  marks.text = QString(QChar(0x2191)) + QStringLiteral("2");
  CHECK(spaces::projectIcon(git, marks) == QLatin1String("git-remote"));
  CHECK(spaces::kindText(git) == QStringLiteral("Versions also on github.com"));
  CHECK(!spaces::kindText(git).contains(QLatin1String("loud")));
  git.remoteUrl = QStringLiteral("git@gitlab.com:ada/robot-arm.git");
  CHECK(spaces::remoteHost(git.remoteUrl) == QLatin1String("gitlab.com"));
  git.remoteUrl = QStringLiteral("/srv/shared/robot-arm");
  CHECK(spaces::remoteHost(git.remoteUrl).isEmpty());
  // A Windows folder is no host "C".
  CHECK(spaces::remoteHost(QStringLiteral("C:/srv/shared/robot-arm.git")).isEmpty());
  CHECK(spaces::remoteHost(QStringLiteral("D:\\shared\\robot-arm")).isEmpty());
  CHECK(spaces::remoteHost(QStringLiteral("./team:x/robot-arm")).isEmpty());
  CHECK(spaces::kindText(git) == QStringLiteral("Versions also in a git remote"));
  // A problem shows as one.
  marks.icon = QStringLiteral("warning");
  CHECK(spaces::projectIcon(git, marks) == QLatin1String("warning"));
  // A MitCad Cloud working copy: its sync state's cloud icon.
  ProjectRow cloud;
  cloud.kind = ProjectRow::Kind::MitCadCloud;
  CHECK(spaces::projectIcon(cloud, RowMarks()) == QLatin1String("cloud-synced"));
  marks.icon = QStringLiteral("cloud-offline");
  CHECK(spaces::projectIcon(cloud, marks) == QLatin1String("cloud-offline"));
  CHECK(spaces::kindText(cloud) == QStringLiteral("MitCad Cloud"));
}

// A stand-in for the service's spaces, answering the core's commands as
// they come: Ada's personal space with the folder Workshop (Roof trusses
// in it), the empty folder Archive and the projects Terrace and Lamp
// shade; the organization Example Machines, where she is an Editor.
struct StandIn {
  struct Res {
    QString id;
    QString kind;
    QString name;
    QString parent;
    QString space;
    bool isPrivate = false;
    QString licence;
  };
  QHash<QString, Res> resources;
  // Deleted, with what went with them, until restored (mitcad#2386).
  QHash<QString, Res> trash;
  // The tags kept on each resource (mitcad#2486: a moved project's).
  QHash<QString, QStringList> tags;
  QString plan = QStringLiteral("community");
  // Each project made ends with saved versions that wait (mitcad#6491).
  bool interrupted = false;
  QStringList sent; // the commands, in order
  QVector<QJsonObject> commands;
  int next = 100;

  StandIn() {
    add(QStringLiteral("w"), QStringLiteral("folder"), QStringLiteral("Workshop"), QStringLiteral("s1"));
    add(QStringLiteral("rt"), QStringLiteral("project"), QStringLiteral("Roof trusses"), QStringLiteral("w"));
    add(QStringLiteral("a"), QStringLiteral("folder"), QStringLiteral("Archive"), QStringLiteral("s1"));
    add(QStringLiteral("t"), QStringLiteral("project"), QStringLiteral("Terrace"), QStringLiteral("s1"));
    add(QStringLiteral("l"), QStringLiteral("project"), QStringLiteral("Lamp shade"), QStringLiteral("s1"));
    add(QStringLiteral("d"), QStringLiteral("folder"), QStringLiteral("Drivetrain"), QStringLiteral("o1"));
  }

  void add(const QString& id, const QString& kind, const QString& name, const QString& parent) {
    Res res;
    res.id = id;
    res.kind = kind;
    res.name = name;
    res.parent = parent;
    res.space = parent == QLatin1String("o1") || resources.value(parent).space == QLatin1String("o1")
                    ? QStringLiteral("o1")
                    : QStringLiteral("s1");
    resources.insert(id, res);
  }

  QJsonObject json(const Res& res) const {
    const bool manager = res.space == QLatin1String("s1");
    return {{QStringLiteral("id"), res.id},
            {QStringLiteral("kind"), res.kind},
            {QStringLiteral("name"), res.name},
            {QStringLiteral("parent_id"), res.parent},
            {QStringLiteral("space_id"), res.space},
            {QStringLiteral("access"), manager ? QStringLiteral("manager") : QStringLiteral("editor")},
            {QStringLiteral("private"), res.isPrivate},
            {QStringLiteral("licence"), res.licence}};
  }

  static QJsonObject error(const QString& cls) {
    return {{QStringLiteral("error"), QJsonObject{{QStringLiteral("class"), cls},
                                                   {QStringLiteral("message"), QStringLiteral("refused")}}},
            {QStringLiteral("session"), QJsonValue()}};
  }

  bool taken(const QString& parent, const QString& name, const QString& except = QString()) const {
    for (const Res& res : resources) {
      if (res.parent == parent && res.name == name && res.id != except) {
        return true;
      }
    }
    return false;
  }

  QJsonObject answer(const QJsonObject& command) {
    const QString cmd = command.value(QStringLiteral("cmd")).toString();
    sent << cmd;
    commands << command;
    QJsonObject out{{QStringLiteral("error"), QJsonValue()}, {QStringLiteral("session"), QJsonValue()}};
    if (cmd == QLatin1String("spaces")) {
      out.insert(QStringLiteral("plan"), plan);
      out.insert(QStringLiteral("spaces"),
                 QJsonArray{QJsonObject{{QStringLiteral("id"), QStringLiteral("o1")},
                                        {QStringLiteral("kind"), QStringLiteral("organisation")},
                                        {QStringLiteral("name"), QStringLiteral("Example Machines")},
                                        {QStringLiteral("root_id"), QStringLiteral("o1")},
                                        {QStringLiteral("role"), QStringLiteral("editor")},
                                        {QStringLiteral("usage"), QJsonValue()}},
                            QJsonObject{{QStringLiteral("id"), QStringLiteral("s1")},
                                        {QStringLiteral("kind"), QStringLiteral("personal")},
                                        {QStringLiteral("name"), QStringLiteral("Ada Example")},
                                        {QStringLiteral("root_id"), QStringLiteral("s1")},
                                        {QStringLiteral("role"), QStringLiteral("manager")},
                                        {QStringLiteral("usage"),
                                         QJsonObject{{QStringLiteral("used_bytes"), 1.2e9},
                                                     {QStringLiteral("limit_bytes"), 5e9}}}}});
      return out;
    }
    const QString id = command.value(QStringLiteral("id")).toString();
    if (cmd == QLatin1String("children")) {
      QJsonArray items;
      for (const Res& res : resources) {
        if (res.parent == id) {
          items << json(res);
        }
      }
      out.insert(QStringLiteral("items"), items);
      return out;
    }
    const QString name = command.value(QStringLiteral("name")).toString();
    if (cmd == QLatin1String("folder_create") || cmd == QLatin1String("create_project")) {
      const QString parent = command.value(QStringLiteral("parent_id")).toString();
      if (taken(parent, name)) {
        return error(QStringLiteral("name_taken"));
      }
      if (command.value(QStringLiteral("private")).toBool() && !spaces::proPlan(plan)) {
        return error(QStringLiteral("pro_required"));
      }
      const QString made = QStringLiteral("n%1").arg(next++);
      add(made, cmd == QLatin1String("folder_create") ? QStringLiteral("folder") : QStringLiteral("project"), name,
          parent);
      resources[made].isPrivate = command.value(QStringLiteral("private")).toBool();
      out.insert(cmd == QLatin1String("folder_create") ? QStringLiteral("resource") : QStringLiteral("project"),
                 json(resources.value(made)));
      out.insert(QStringLiteral("root"), command.value(QStringLiteral("dir")).toString());
      if (interrupted && cmd == QLatin1String("create_project")) {
        const QString design = name + QStringLiteral(".mitcad");
        out.insert(QStringLiteral("status"), QJsonObject{{QStringLiteral("history_waiting"), QJsonArray{design}}});
      }
      return out;
    }
    if (cmd == QLatin1String("resource_rename")) {
      if (taken(resources.value(id).parent, name, id)) {
        return error(QStringLiteral("name_taken"));
      }
      resources[id].name = name;
      out.insert(QStringLiteral("resource"), json(resources.value(id)));
      return out;
    }
    if (cmd == QLatin1String("resource_move")) {
      const QString parent = command.value(QStringLiteral("parent_id")).toString();
      QJsonArray moved;
      for (const QJsonValue& value : command.value(QStringLiteral("ids")).toArray()) {
        Res& res = resources[value.toString()];
        if (res.space != QLatin1String("s1")) {
          return error(QStringLiteral("forbidden"));
        }
        if (taken(parent, res.name, res.id)) {
          return error(QStringLiteral("name_taken"));
        }
        moved << QJsonObject{{QStringLiteral("id"), res.id},
                             {QStringLiteral("name"), res.name},
                             {QStringLiteral("from"), res.parent},
                             {QStringLiteral("resource"), json(res)}};
        res.parent = parent;
      }
      out.insert(QStringLiteral("moved"), moved);
      out.insert(QStringLiteral("refused"), QJsonValue());
      return out;
    }
    if (cmd == QLatin1String("resource_delete")) {
      // Into the trash with everything below it.
      QStringList queue{id};
      while (!queue.isEmpty()) {
        const QString at = queue.takeFirst();
        for (const Res& res : std::as_const(resources)) {
          if (res.parent == at) {
            queue << res.id;
          }
        }
        if (resources.contains(at)) {
          trash.insert(at, resources.take(at));
        }
      }
      out.insert(QStringLiteral("deleted"), id);
      return out;
    }
    if (cmd == QLatin1String("resource_restore")) {
      if (!trash.contains(id)) {
        return error(QStringLiteral("not_found"));
      }
      const Res res = trash.value(id);
      if (taken(res.parent, res.name)) {
        return error(QStringLiteral("name_taken"));
      }
      QStringList queue{id};
      while (!queue.isEmpty()) {
        const QString at = queue.takeFirst();
        for (const Res& each : std::as_const(trash)) {
          if (each.parent == at) {
            queue << each.id;
          }
        }
        resources.insert(at, trash.take(at));
      }
      out.insert(QStringLiteral("resource"), json(resources.value(id)));
      return out;
    }
    if (cmd == QLatin1String("resource_private")) {
      const bool makePrivate = command.value(QStringLiteral("private")).toBool();
      if (makePrivate && !spaces::proPlan(plan)) {
        return error(QStringLiteral("pro_required"));
      }
      resources[id].isPrivate = makePrivate;
      resources[id].licence = command.value(QStringLiteral("licence")).toString();
      out.insert(QStringLiteral("resource"), json(resources.value(id)));
      return out;
    }
    if (cmd == QLatin1String("open")) {
      out.insert(QStringLiteral("root"), command.value(QStringLiteral("dir")).toString());
      return out;
    }
    if (cmd == QLatin1String("resource_tags")) {
      if (!resources.contains(id)) {
        return error(QStringLiteral("not_found"));
      }
      QStringList list;
      for (const QJsonValue& value : command.value(QStringLiteral("tags")).toArray()) {
        list << value.toString();
      }
      tags.insert(id, list);
      QJsonObject resource = json(resources.value(id));
      resource.insert(QStringLiteral("tags"), QJsonArray::fromStringList(list));
      out.insert(QStringLiteral("resource"), resource);
      return out;
    }
    return error(QStringLiteral("invalid"));
  }
};

struct Fixture {
  StandIn standIn;
  bool on = true;
  bool account = true;
  QStringList opened;
  CloudSpaces spaces;

  Fixture() : spaces(host()) {}

  CloudSpaces::Host host() {
    CloudSpaces::Host host;
    host.enabled = [this] { return on; };
    host.account = [this] { return account; };
    host.service = [] { return QStringLiteral("https://cloud.example"); };
    host.run = [this](const QJsonObject& command, const CloudSpaces::Answer& done) { done(standIn.answer(command)); };
    host.folder = [](const QString& space, const QString& project, const QString&) {
      return QStringLiteral("/copies/%1/%2").arg(space, project);
    };
    host.openWorkingCopy = [this](const QString& root) { opened << root; };
    return host;
  }
};

QStringList names(const QVector<spaces::Item>& items) {
  QStringList list;
  for (const spaces::Item& item : items) {
    list << (item.folder() ? item.name + QLatin1Char('/') : item.name);
  }
  return list;
}

void controllerTests() {
  Fixture f;
  QStringList notices;
  QObject::connect(&f.spaces, &CloudSpaces::notice, [&notices](const QString& text, bool, bool) { notices << text; });
  // The listing: the spaces, then each one's top level, once.
  f.spaces.load();
  CHECK(f.spaces.loaded());
  CHECK(!f.spaces.pro());
  CHECK(f.standIn.sent == (QStringList{QStringLiteral("spaces"), QStringLiteral("children"), QStringLiteral("children")}));
  const QVector<spaces::Group> groups = f.spaces.groups();
  CHECK(titles(groups) == (QStringList{QStringLiteral("Projects"), QStringLiteral("My public projects"),
                                       QStringLiteral("Example Machines")}));
  const spaces::Group mine = groups.at(1);
  CHECK(spaces::usageText(mine.usage) == QStringLiteral("1.2 of 5 GB"));
  CHECK(names(f.spaces.children(QStringLiteral("s1"), mine)) ==
        (QStringList{QStringLiteral("Archive/"), QStringLiteral("Workshop/"), QStringLiteral("Lamp shade"),
                     QStringLiteral("Terrace")}));
  // A folder's contents only when it is opened.
  CHECK(!f.spaces.filled(QStringLiteral("w")));
  CHECK(f.spaces.count(QStringLiteral("w"), mine) == -1);
  f.spaces.fill(QStringLiteral("w"));
  CHECK(f.spaces.filled(QStringLiteral("w")));
  CHECK(names(f.spaces.children(QStringLiteral("w"), mine)) == QStringList{QStringLiteral("Roof trusses")});
  CHECK(f.spaces.pathText(QStringLiteral("rt")) == QStringLiteral("My public projects › Workshop › Roof trusses"));
  const int sentBefore = static_cast<int>(f.standIn.sent.size());
  f.spaces.fill(QStringLiteral("w"));
  CHECK(f.standIn.sent.size() == sentBefore); // not fetched again
  // The search over what was fetched: no request.
  CHECK(names(f.spaces.search(QStringLiteral("roof"))) == QStringList{QStringLiteral("Roof trusses")});
  CHECK(names(f.spaces.search(QStringLiteral("  "))).isEmpty());
  CHECK(f.standIn.sent.size() == sentBefore);

  // A folder made; the same name again is asked again in place.
  QString error;
  bool nameTaken = false;
  QString garden;
  f.spaces.newFolder(QStringLiteral("s1"), QStringLiteral(" Garden "), [&](const QString& e, bool t, const QString& id) {
    error = e;
    nameTaken = t;
    garden = id;
  });
  CHECK(error.isEmpty() && !nameTaken && !garden.isEmpty());
  CHECK(f.standIn.commands.last().value(QStringLiteral("name")).toString() == QLatin1String("Garden"));
  CHECK(f.spaces.filled(garden)); // empty: nothing to fetch when it opens
  f.spaces.newFolder(QStringLiteral("s1"), QStringLiteral("Garden"), [&](const QString& e, bool t, const QString&) {
    error = e;
    nameTaken = t;
  });
  CHECK(nameTaken);
  CHECK(error == QStringLiteral("Garden is in My public projects already: choose another name."));
  f.spaces.newFolder(QStringLiteral("s1"), QStringLiteral("a/b"), [&](const QString& e, bool t, const QString&) {
    error = e;
    nameTaken = t;
  });
  CHECK(nameTaken && error == QStringLiteral("A name cannot hold a slash."));

  // A project moved into it, and the move undone.
  const auto done = [&](const QString& e, bool t) {
    error = e;
    nameTaken = t;
  };
  f.spaces.move({QStringLiteral("l")}, garden, done);
  CHECK(error.isEmpty());
  CHECK(f.spaces.item(QStringLiteral("l"))->parentId == garden);
  CHECK(f.spaces.canUndo());
  CHECK(notices.last() == QStringLiteral("Moved Lamp shade to Garden."));
  CHECK(f.standIn.resources.value(QStringLiteral("l")).parent == garden);
  f.spaces.undo(done);
  CHECK(error.isEmpty());
  CHECK(f.spaces.item(QStringLiteral("l"))->parentId == QLatin1String("s1"));
  CHECK(f.standIn.resources.value(QStringLiteral("l")).parent == QLatin1String("s1"));
  CHECK(notices.last() == QStringLiteral("Moved Lamp shade back."));
  CHECK(!f.spaces.canUndo()); // once
  // Two at once, back to their own places.
  f.spaces.move({QStringLiteral("l"), QStringLiteral("t")}, garden, done);
  CHECK(notices.last() == QStringLiteral("Moved 2 projects to Garden."));
  f.spaces.undo(done);
  CHECK(f.standIn.resources.value(QStringLiteral("t")).parent == QLatin1String("s1"));
  // A folder onto itself, and a space (no project or folder): nothing to
  // move, and nothing is sent.
  const int sent = static_cast<int>(f.standIn.sent.size());
  f.spaces.move({QStringLiteral("w")}, QStringLiteral("w"), done);
  CHECK(error.isEmpty());
  f.spaces.fill(garden);
  f.spaces.move({QStringLiteral("s1")}, garden, done);
  CHECK(f.standIn.sent.size() == sent);
  // A folder into one below it: refused before anything is sent.
  QString beds;
  f.spaces.newFolder(garden, QStringLiteral("Beds"), [&beds](const QString&, bool, const QString& id) { beds = id; });
  CHECK(!beds.isEmpty());
  const int beforeBelow = static_cast<int>(f.standIn.sent.size());
  f.spaces.move({garden}, beds, done);
  CHECK(error == QStringLiteral("Could not move Garden: a folder cannot go into itself."));
  CHECK(f.standIn.sent.size() == beforeBelow);
  CHECK(f.spaces.item(garden)->parentId == QLatin1String("s1"));

  // A rename and its undo.
  f.spaces.rename(QStringLiteral("t"), QStringLiteral("Terrace deck"), done);
  CHECK(error.isEmpty());
  CHECK(f.spaces.item(QStringLiteral("t"))->name == QLatin1String("Terrace deck"));
  CHECK(notices.last() == QStringLiteral("Renamed Terrace to Terrace deck."));
  f.spaces.rename(QStringLiteral("t"), QStringLiteral("Lamp shade"), done);
  CHECK(nameTaken && error == QStringLiteral("Lamp shade is in My public projects already: choose another name."));
  f.spaces.undo(done);
  CHECK(f.spaces.item(QStringLiteral("t"))->name == QLatin1String("Terrace"));
  CHECK(notices.last() == QStringLiteral("Renamed Terrace deck back to Terrace."));

  // A refusal in words: the organization's rights.
  f.spaces.fill(QStringLiteral("o1"));
  f.spaces.move({QStringLiteral("d")}, QStringLiteral("o1"), done); // already there
  CHECK(error.isEmpty());
  QJsonObject forbidden = StandIn::error(QStringLiteral("forbidden"));
  CHECK(spaces::failureText(forbidden, spaces::Action::Move, QStringLiteral("Stair template"),
                            QStringLiteral("Example Machines")) ==
        QStringLiteral("Could not move Stair template: in Example Machines you may open projects but not move, rename "
                       "or delete them. An admin of the organization can."));
  CHECK(spaces::failureText(StandIn::error(QStringLiteral("network")), spaces::Action::Move, QStringLiteral("Terrace"),
                            QString()) ==
        QStringLiteral("Could not reach MitCad Cloud: nothing was moved. Try again when you are online."));

  // Make Private needs Pro.
  f.spaces.setPrivate(QStringLiteral("t"), true, QString(), done);
  CHECK(error == QStringLiteral("Could not make Terrace private: private projects need MitCad Cloud Pro."));
  // Without paid plans the service keeps every project public
  // (always_public, mitcad#2386): the same "cannot make private".
  CHECK(spaces::failureText(StandIn::error(QStringLiteral("always_public")), spaces::Action::MakePrivate,
                            QStringLiteral("Terrace"), QString()) ==
        QStringLiteral("Could not make Terrace private: every project in My public projects is public, from its "
                       "first save."));
  CHECK(!f.spaces.item(QStringLiteral("t"))->isPrivate);
  f.standIn.plan = QStringLiteral("pro");
  f.spaces.load();
  CHECK(f.spaces.pro());
  CHECK(f.spaces.groups().size() == 4);
  f.spaces.setPrivate(QStringLiteral("t"), true, QString(), done);
  CHECK(error.isEmpty());
  CHECK(f.spaces.item(QStringLiteral("t"))->isPrivate);
  const spaces::Group hidden = f.spaces.groups().at(2);
  CHECK(hidden.kind == spaces::GroupKind::Private);
  CHECK(names(f.spaces.children(QStringLiteral("s1"), hidden)).contains(QStringLiteral("Terrace")));
  CHECK(!names(f.spaces.children(QStringLiteral("s1"), f.spaces.groups().at(1))).contains(QStringLiteral("Terrace")));
  // Made public again with its license.
  f.spaces.setPrivate(QStringLiteral("t"), false, QStringLiteral("CC-BY-4.0"), done);
  CHECK(!f.spaces.item(QStringLiteral("t"))->isPrivate);
  CHECK(f.standIn.commands.last().value(QStringLiteral("licence")).toString() == QLatin1String("CC-BY-4.0"));

  // A new public project opens as the window's project once made.
  f.spaces.createProject(garden, QStringLiteral("Shed"), QStringLiteral("CC-BY-4.0"), false, done);
  CHECK(error.isEmpty());
  CHECK(f.opened == QStringList{QStringLiteral("/copies/Ada Example/Shed")});
  CHECK(f.standIn.commands.last().value(QStringLiteral("parent_id")).toString() == garden);
  CHECK(f.standIn.commands.last().value(QStringLiteral("licence")).toString() == QLatin1String("CC-BY-4.0"));
  CHECK(!f.standIn.commands.last().contains(QStringLiteral("private")));
  f.spaces.createProject(garden, QStringLiteral("Shed"), QString(), false, done);
  CHECK(nameTaken && error == QStringLiteral("Shed is in Garden already: choose another name."));

  // A delete takes the folder and what was fetched of it, into the
  // service's trash; Undo restores it as it was (mitcad#2386).
  const int itemsBefore = static_cast<int>(f.spaces.items().size());
  f.spaces.remove(garden, done);
  CHECK(error.isEmpty());
  CHECK(f.spaces.item(garden) == nullptr);
  CHECK(notices.last() == QStringLiteral("Deleted Garden from MitCad Cloud."));
  CHECK(f.spaces.canUndo());
  f.spaces.undo(done);
  CHECK(error.isEmpty());
  CHECK(f.standIn.sent.last() == QLatin1String("resource_restore"));
  CHECK(f.standIn.commands.last().value(QStringLiteral("id")).toString() == garden);
  CHECK(f.spaces.item(garden) != nullptr && f.spaces.item(garden)->parentId == QLatin1String("s1"));
  CHECK(f.spaces.filled(garden));
  CHECK(f.spaces.items().size() == itemsBefore); // its project back too
  CHECK(f.standIn.resources.contains(garden));
  CHECK(notices.last() == QStringLiteral("Restored Garden."));
  CHECK(!f.spaces.canUndo()); // once
  // Its name taken in the meantime: the restore's refusal in words.
  f.spaces.remove(QStringLiteral("l"), done);
  f.standIn.add(QStringLiteral("l2"), QStringLiteral("project"), QStringLiteral("Lamp shade"), QStringLiteral("s1"));
  f.spaces.undo(done);
  CHECK(nameTaken);
  CHECK(error == QStringLiteral("Could not restore Lamp shade: that name is taken there. Choose another one."));
  CHECK(f.spaces.item(QStringLiteral("l")) == nullptr);
  // Deleted again: gone for the rest.
  f.spaces.remove(garden, done);
  CHECK(error.isEmpty());
  CHECK(f.spaces.item(garden) == nullptr);

  // Off: nothing sent, nothing kept.
  f.on = false;
  const int before = static_cast<int>(f.standIn.sent.size());
  f.spaces.rename(QStringLiteral("t"), QStringLiteral("Deck"), done);
  CHECK(!error.isEmpty());
  CHECK(f.standIn.sent.size() == before);
  f.spaces.load();
  CHECK(!f.spaces.loaded());
  CHECK(f.spaces.items().isEmpty());
  CHECK(titles(f.spaces.groups()) == QStringList{QStringLiteral("Projects")});
  // Connected as the app's own identity (no account): the same.
  f.on = true;
  f.account = false;
  f.spaces.load();
  CHECK(f.standIn.sent.size() == before);
}

void undoTests() {
  spaces::Change change;
  change.kind = spaces::Change::Kind::Move;
  change.entries << spaces::Change::Entry{QStringLiteral("a"), QStringLiteral("A"), QStringLiteral("f1")};
  change.entries << spaces::Change::Entry{QStringLiteral("b"), QStringLiteral("B"), QStringLiteral("f2")};
  change.entries << spaces::Change::Entry{QStringLiteral("c"), QStringLiteral("C"), QStringLiteral("f1")};
  change.toName = QStringLiteral("Garden");
  const QVector<QJsonObject> commands = spaces::undoCommands(change, QStringLiteral("https://cloud.example"));
  // One move back per folder they came from.
  CHECK(commands.size() == 2);
  CHECK(commands.at(0).value(QStringLiteral("parent_id")).toString() == QLatin1String("f1"));
  CHECK(commands.at(0).value(QStringLiteral("ids")).toArray().size() == 2);
  CHECK(commands.at(1).value(QStringLiteral("parent_id")).toString() == QLatin1String("f2"));
  change.projects = false;
  CHECK(spaces::noticeText(change) == QStringLiteral("Moved 3 items to Garden."));
  // A delete's Undo is its restore (mitcad#2386).
  spaces::Change deleted;
  deleted.kind = spaces::Change::Kind::Delete;
  deleted.entries << spaces::Change::Entry{QStringLiteral("t"), QStringLiteral("Terrace"), QStringLiteral("s1")};
  const QVector<QJsonObject> restore = spaces::undoCommands(deleted, QStringLiteral("https://cloud.example"));
  CHECK(restore.size() == 1);
  CHECK(restore.at(0).value(QStringLiteral("cmd")).toString() == QLatin1String("resource_restore"));
  CHECK(restore.at(0).value(QStringLiteral("id")).toString() == QLatin1String("t"));
  CHECK(spaces::noticeText(deleted) == QStringLiteral("Deleted Terrace from MitCad Cloud."));
  CHECK(spaces::undoneText(deleted) == QStringLiteral("Restored Terrace."));
}

void splitTests(const QString& base) {
  // A project with three top-level folders, one without designs, and a
  // design at its top.
  const QDir root(base + QStringLiteral("/Workbench"));
  for (const QString& path : {QStringLiteral(".mitcad/project.json"), QStringLiteral("legs/leg.mitcad"),
                              QStringLiteral("legs/feet/foot.mitcad"), QStringLiteral("top/board.mitcad"),
                              QStringLiteral("photos/bench.png"), QStringLiteral("bench.mitcad")}) {
    QDir().mkpath(QFileInfo(root.filePath(path)).absolutePath());
    QFile file(root.filePath(path));
    CHECK(file.open(QIODevice::WriteOnly));
    file.write("{}");
  }
  const QVector<spaces::Part> parts = spaces::splitParts(root.path(), QStringLiteral("Workbench"));
  CHECK(parts.size() == 3);
  CHECK(parts.at(0).part == QLatin1String("legs") && parts.at(0).designs == 2);
  CHECK(parts.at(1).part == QLatin1String("top") && parts.at(1).designs == 1);
  CHECK(parts.at(2).part == QLatin1String("/") && parts.at(2).name == QLatin1String("Workbench"));
  CHECK(!spaces::splitByDefault(3));
  CHECK(spaces::splitByDefault(4));

  // Moved as a project per folder: a folder named after the project, then
  // one project per part from the same source, each with the card's tags
  // (mitcad#2486).
  Fixture f;
  f.spaces.load();
  QString error;
  QString tagsError;
  QJsonObject answer;
  int made = 0;
  bool taken = false;
  const QStringList tags{QStringLiteral("bench"), QStringLiteral("oak")};
  const auto moved = [&](const QString& e, bool t, int count, const QJsonObject& a, const QString& te) {
    error = e;
    taken = t;
    made = count;
    answer = a;
    tagsError = te;
  };
  f.spaces.moveLocal(root.path(), QStringLiteral("Workbench"), QStringLiteral("s1"), QStringLiteral("CC-BY-4.0"), false,
                     parts, tags, moved);
  CHECK(error.isEmpty() && !taken);
  CHECK(made == 3);
  CHECK(answer.isEmpty()); // nothing to open
  CHECK(tagsError.isEmpty());
  int tagged = 0;
  for (auto it = f.standIn.tags.constBegin(); it != f.standIn.tags.constEnd(); ++it) {
    CHECK(it.value() == tags);
    CHECK(f.standIn.resources.value(it.key()).kind == QLatin1String("project"));
    ++tagged;
  }
  CHECK(tagged == 3);
  QStringList partsSent;
  QString folder;
  for (const QJsonObject& command : std::as_const(f.standIn.commands)) {
    if (command.value(QStringLiteral("cmd")).toString() == QLatin1String("folder_create")) {
      CHECK(command.value(QStringLiteral("name")).toString() == QLatin1String("Workbench"));
    }
    if (command.value(QStringLiteral("cmd")).toString() == QLatin1String("create_project")) {
      partsSent << command.value(QStringLiteral("part")).toString();
      CHECK(command.value(QStringLiteral("source")).toString() == root.path());
      folder = command.value(QStringLiteral("parent_id")).toString();
    }
  }
  CHECK(partsSent == (QStringList{QStringLiteral("legs"), QStringLiteral("top"), QStringLiteral("/")}));
  CHECK(f.spaces.item(folder) != nullptr && f.spaces.item(folder)->name == QLatin1String("Workbench"));
  CHECK(f.opened.isEmpty()); // a split opens nothing
  // Interrupted with all saved history (mitcad#6491): the designs whose
  // versions wait are told together, of every part; still nothing to open.
  Fixture waits;
  waits.standIn.interrupted = true;
  waits.spaces.load();
  waits.spaces.moveLocal(root.path(), QStringLiteral("Workbench"), QStringLiteral("s1"), QStringLiteral("CC-BY-4.0"),
                         true, parts, tags, moved);
  CHECK(error.isEmpty() && made == 3);
  CHECK(!answer.contains(QStringLiteral("root")));
  const QJsonArray waiting =
      answer.value(QStringLiteral("status")).toObject().value(QStringLiteral("history_waiting")).toArray();
  CHECK(waiting == (QJsonArray{QStringLiteral("legs.mitcad"), QStringLiteral("top.mitcad"),
                               QStringLiteral("Workbench.mitcad")}));
  // As one project: no part, its tags set once it exists; nothing opened
  // here (the caller opens the answer's working copy after its notice).
  Fixture one;
  one.spaces.load();
  one.spaces.moveLocal(root.path(), QStringLiteral("Workbench"), QStringLiteral("s1"), QStringLiteral("CC-BY-4.0"), true,
                       {}, tags, moved);
  CHECK(error.isEmpty() && made == 1);
  QJsonObject create;
  for (const QJsonObject& command : std::as_const(one.standIn.commands)) {
    if (command.value(QStringLiteral("cmd")).toString() == QLatin1String("create_project")) {
      create = command;
    }
  }
  CHECK(!create.contains(QStringLiteral("part")));
  CHECK(create.value(QStringLiteral("history")).toString() == QLatin1String("all"));
  CHECK(create.value(QStringLiteral("source")).toString() == root.path());
  CHECK(create.value(QStringLiteral("client")).toString().startsWith(QStringLiteral("MitCad ")));
  CHECK(one.standIn.sent.last() == QLatin1String("resource_tags"));
  CHECK(answer.value(QStringLiteral("root")).toString().endsWith(QStringLiteral("/Workbench")));
  const QString madeId = answer.value(QStringLiteral("project")).toObject().value(QStringLiteral("id")).toString();
  CHECK(one.standIn.tags.value(madeId) == tags);
  CHECK(one.opened.isEmpty());
  // A name already in the folder: refused under the name, nothing made.
  Fixture again;
  again.spaces.load();
  again.spaces.moveLocal(root.path(), QStringLiteral("Terrace"), QStringLiteral("s1"), QStringLiteral("CC-BY-4.0"),
                         false, {}, tags, moved);
  CHECK(!error.isEmpty() && taken && made == 0);
  CHECK(!again.standIn.sent.contains(QStringLiteral("resource_tags")));
  // Into an organization's space (the card's Group, mitcad#2486): its root,
  // no license, its tags.
  Fixture org;
  org.spaces.load();
  org.spaces.moveLocal(root.path(), QStringLiteral("Workbench"), QStringLiteral("o1"), QString(), false, {}, tags,
                       moved);
  CHECK(error.isEmpty() && made == 1);
  QJsonObject intoOrg;
  for (const QJsonObject& command : std::as_const(org.standIn.commands)) {
    if (command.value(QStringLiteral("cmd")).toString() == QLatin1String("create_project")) {
      intoOrg = command;
    }
  }
  CHECK(intoOrg.value(QStringLiteral("parent_id")).toString() == QLatin1String("o1"));
  CHECK(!intoOrg.contains(QStringLiteral("licence")));
  CHECK(!intoOrg.contains(QStringLiteral("private")));
  CHECK(answer.value(QStringLiteral("root")).toString().contains(QStringLiteral("Example Machines")));
}

// The groups the card's move and publish forms offer (mitcad#2486), as New
// Project in MitCad Cloud's dialog listed them: My public projects and each
// organization's space where the account is an Editor or a Manager; never
// Projects, never a Reader's.
void targetTests() {
  Fixture f;
  f.spaces.load();
  const QVector<spaces::Group> groups = f.spaces.groups();
  CHECK(titles(spaces::targetGroups(groups)) ==
        (QStringList{QStringLiteral("My public projects"), QStringLiteral("Example Machines")}));
  QVector<spaces::Group> reader = groups;
  for (spaces::Group& group : reader) {
    if (group.kind == spaces::GroupKind::Organisation) {
      group.role = QStringLiteral("reader");
    }
  }
  CHECK(titles(spaces::targetGroups(reader)) == (QStringList{QStringLiteral("My public projects")}));
  CHECK(spaces::targetGroups({}).isEmpty());
}

void rowTests() {
  // A cloud project that is not on this computer is remembered by its id,
  // and falls back to Recent while the cloud is not shown.
  start::Row cloud;
  cloud.kind = start::Row::Kind::Cloud;
  cloud.root = QStringLiteral("00000000-0000-4000-8000-000000000042");
  start::saveRow(cloud);
  CHECK(QSettings().value(start::rowKey()).toString() == QLatin1String("cloud"));
  CHECK(start::loadRow() == cloud);
  CHECK(start::shownRow(cloud, true) == cloud);
  CHECK(start::shownRow(cloud, false) == start::Row());
  start::saveRow(start::Row());
}

// The Start page's name of a project made from a git remote (mitcad#5502):
// a project whose name was never set is its folder's name, not the remote's
// path the Projects panel's default name is; the remote is the tooltip's
// line. The row is the one projectRows reads from the core's answer for a
// project with a shared-folder remote and no display name (projectRows
// itself is in ProjectsTree.cpp, which needs the core's bridge, so it is
// not linked here): its name is the remote's path, as reported.
void nameTests() {
  const QString remote = QStringLiteral("/work/remotes/icons.git");
  ProjectRow row;
  row.kind = ProjectRow::Kind::Cloud;
  row.root = QStringLiteral("/work/projects/Icons");
  row.folderName = QStringLiteral("Icons");
  row.known = true;
  row.remoteUrl = remote;
  row.name = QDir::toNativeSeparators(remote);
  const QVector<ProjectRow> read{row};
  const QVector<ProjectRow> named = spaces::withStartNames(read);
  CHECK(named.size() == 1);
  CHECK(named.value(0).name == QStringLiteral("Icons"));
  CHECK(named.value(0).root == read.at(0).root);
  CHECK(spaces::projectName(read.at(0)) == QStringLiteral("Icons"));
  CHECK(start::projectsLine(named) == QStringLiteral("Start page projects: Icons (cloud)"));
  CHECK(spaces::remoteText(read.at(0)) == QStringLiteral("Remote: ") + QDir::toNativeSeparators(remote));
  // Without the folder's name read, the root's last folder.
  ProjectRow bare = read.at(0);
  bare.folderName.clear();
  CHECK(spaces::projectName(bare) == QStringLiteral("Icons"));
  // A display name set in Project Settings is the name.
  ProjectRow set = read.at(0);
  set.displayName = QStringLiteral("Icon set");
  CHECK(spaces::projectName(set) == QStringLiteral("Icon set"));
  // A remote on a server: the folder's name too; the address without the
  // scheme and ".git" in the tooltip.
  ProjectRow hosted = read.at(0);
  hosted.remoteUrl = QStringLiteral("https://github.com/acme/gripper.git");
  CHECK(spaces::projectName(hosted) == QStringLiteral("Icons"));
  CHECK(spaces::remoteText(hosted) == QStringLiteral("Remote: github.com/acme/gripper"));
  // A project only on this computer: its folder's name, no remote line.
  ProjectRow local;
  local.kind = ProjectRow::Kind::Local;
  local.root = QStringLiteral("/work/projects/Shop");
  local.folderName = QStringLiteral("Shop");
  local.name = QStringLiteral("Shop");
  CHECK(spaces::projectName(local) == QStringLiteral("Shop"));
  CHECK(spaces::remoteText(local).isEmpty());
}

} // namespace

int startGroupsTests() {
  QTemporaryDir directory;
  CHECK(directory.isValid());
  const QString organization = QCoreApplication::organizationName();
  const QString application = QCoreApplication::applicationName();
  const QSettings::Format format = QSettings::defaultFormat();
  QCoreApplication::setOrganizationName(QStringLiteral("MitcadStartGroupsTest"));
  QCoreApplication::setApplicationName(QStringLiteral("MitcadStartGroupsTest"));
  QSettings::setDefaultFormat(QSettings::IniFormat);
  QSettings::setPath(QSettings::IniFormat, QSettings::UserScope, directory.path());
  QSettings().clear();

  groupTests();
  iconTests();
  controllerTests();
  targetTests();
  undoTests();
  splitTests(directory.path());
  rowTests();
  nameTests();

  QSettings().clear();
  QCoreApplication::setOrganizationName(organization);
  QCoreApplication::setApplicationName(application);
  QSettings::setDefaultFormat(format);
  return failures;
}
MITCAD_UNIT_TEST(startGroupsTests);
