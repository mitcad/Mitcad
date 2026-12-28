// SPDX-License-Identifier: MIT
#include "CloudSpaces.hpp"

#include <algorithm>
#include <utility>

#include <QCoreApplication>
#include <QDir>
#include <QFileInfo>
#include <QJsonArray>
#include <QtLogging>

#include "MoveProject.hpp"
#include "../mcp/LogNames.hpp"

namespace mitcad {
namespace {

// The context lupdate gives tr() in this namespace, where the catalogue keeps these texts.
QString tr(const char* text) { return QCoreApplication::translate("mitcad", text); }

QString errorClass(const QJsonObject& answer) {
  return answer.value(QStringLiteral("error")).toObject().value(QStringLiteral("class")).toString();
}

void logFailure(const QJsonObject& answer) {
  const QString cls = errorClass(answer);
  if (!cls.isEmpty()) {
    qInfo().noquote() << QStringLiteral("Cloud spaces: failed: %1").arg(cls);
  }
}

// The answer of a command that was not sent (off, or no account).
QJsonObject notSent() {
  return {{QStringLiteral("error"),
           QJsonObject{{QStringLiteral("class"), QStringLiteral("signed_out")},
                       {QStringLiteral("message"), tr("Turn on MitCad Cloud and sign in first.")},
                       {QStringLiteral("detail"), QJsonValue()}}},
          {QStringLiteral("session"), QJsonValue()}};
}

} // namespace

CloudSpaces::CloudSpaces(Host host, QObject* parent) : QObject(parent), m_host(std::move(host)) {}

bool CloudSpaces::available() const {
  return m_host.enabled && m_host.enabled() && m_host.account && m_host.account();
}

QString CloudSpaces::service() const { return m_host.service ? m_host.service() : QString(); }

void CloudSpaces::send(const QJsonObject& command, Answer done) {
  if (!available() || !m_host.run) {
    qInfo().noquote() << QStringLiteral("Cloud spaces: not sent (MitCad Cloud is off)");
    done(notSent());
    return;
  }
  m_host.run(command, std::move(done));
}

void CloudSpaces::reset() {
  ++m_generation;
  m_loaded = false;
  m_loading = false;
  m_loadError.clear();
  m_plan.clear();
  m_spaces.clear();
  m_items.clear();
  m_filled.clear();
  m_filling.clear();
  m_last = spaces::Change();
  m_canUndo = false;
  emit changed();
}

void CloudSpaces::load() {
  if (!available()) {
    if (m_loaded || !m_items.isEmpty()) {
      reset();
    }
    return;
  }
  const quint64 generation = ++m_generation;
  m_loading = true;
  send(spaces::spacesCommand(service()), [this, generation](const QJsonObject& answer) {
    if (generation != m_generation) {
      return;
    }
    const QString error = spaces::failureText(answer, spaces::Action::Load, QString(), QString());
    if (!error.isEmpty()) {
      logFailure(answer);
      m_loading = false;
      m_loadError = error;
      emit changed();
      return;
    }
    m_loadError.clear();
    m_spaces = spaces::readSpaces(answer, &m_plan);
    // What was fetched before stays until each listing answers: the rows do
    // not blink on each show.
    QSet<QString> opened = m_filled;
    qInfo().noquote() << QStringLiteral("Cloud spaces: loaded, plan %1, %2 spaces")
                             .arg(m_plan.isEmpty() ? QStringLiteral("unknown") : m_plan)
                             .arg(m_spaces.size());
    m_loaded = true;
    // Each space's top level, and the folders that were open again.
    QStringList parents;
    for (const spaces::Space& space : std::as_const(m_spaces)) {
      parents << space.rootId;
    }
    for (const QString& id : std::as_const(opened)) {
      if (!parents.contains(id) && m_items.contains(id)) {
        parents << id;
      }
    }
    for (const QString& parent : std::as_const(parents)) {
      m_filling.insert(parent);
    }
    m_loading = !parents.isEmpty();
    for (const QString& parent : std::as_const(parents)) {
      send(spaces::childrenCommand(service(), parent), [this, generation, parent](const QJsonObject& listing) {
             if (generation != m_generation) {
               return;
             }
             m_filling.remove(parent);
             if (errorClass(listing).isEmpty()) {
               store(parent, spaces::readItems(listing));
             } else {
               logFailure(listing);
             }
             m_loading = !m_filling.isEmpty();
             emit changed();
           });
    }
    emit changed();
  });
}

QVector<spaces::Group> CloudSpaces::groups() const {
  return spaces::groups(available() && m_loaded, m_plan, m_spaces);
}

void CloudSpaces::store(const QString& parentId, const QVector<spaces::Item>& items) {
  // What was below it before and is gone now goes (moved or deleted
  // elsewhere); what moved here from elsewhere takes its new place.
  QStringList gone;
  for (auto it = m_items.cbegin(); it != m_items.cend(); ++it) {
    if (it->parentId == parentId) {
      gone << it.key();
    }
  }
  for (spaces::Item item : items) {
    if (item.parentId.isEmpty()) {
      item.parentId = parentId;
    }
    if (item.spaceId.isEmpty()) {
      if (const spaces::Space* space = spaceOf(parentId)) {
        item.spaceId = space->id;
      }
    }
    gone.removeAll(item.id);
    m_items.insert(item.id, item);
  }
  for (const QString& id : std::as_const(gone)) {
    forget(id);
  }
  m_filled.insert(parentId);
}

void CloudSpaces::forget(const QString& id) {
  QStringList below;
  for (auto it = m_items.cbegin(); it != m_items.cend(); ++it) {
    if (it->parentId == id) {
      below << it.key();
    }
  }
  for (const QString& child : std::as_const(below)) {
    forget(child);
  }
  m_items.remove(id);
  m_filled.remove(id);
}

QVector<spaces::Item> CloudSpaces::children(const QString& parentId, const spaces::Group& group) const {
  QVector<spaces::Item> list;
  for (const spaces::Item& item : m_items) {
    if (item.parentId == parentId && spaces::inGroup(item, group)) {
      list << item;
    }
  }
  std::sort(list.begin(), list.end(), [](const spaces::Item& a, const spaces::Item& b) {
    if (a.folder() != b.folder()) {
      return a.folder();
    }
    const int folded = a.name.compare(b.name, Qt::CaseInsensitive);
    return folded != 0 ? folded < 0 : a.id < b.id;
  });
  return list;
}

int CloudSpaces::count(const QString& parentId, const spaces::Group& group) const {
  if (!filled(parentId)) {
    return -1;
  }
  return static_cast<int>(children(parentId, group).size());
}

const spaces::Item* CloudSpaces::item(const QString& id) const {
  const auto it = m_items.constFind(id);
  return it == m_items.cend() ? nullptr : &it.value();
}

const spaces::Space* CloudSpaces::spaceOf(const QString& id) const {
  QString spaceId;
  if (const spaces::Item* found = item(id)) {
    spaceId = found->spaceId;
  }
  for (const spaces::Space& space : m_spaces) {
    if (space.rootId == id || space.id == id || (!spaceId.isEmpty() && space.id == spaceId)) {
      return &space;
    }
  }
  return nullptr;
}

QString CloudSpaces::placeName(const QString& id) const {
  if (const spaces::Item* found = item(id)) {
    return found->name;
  }
  for (const spaces::Space& space : m_spaces) {
    if (space.rootId == id) {
      return space.personal() ? tr("My public projects") : space.name;
    }
  }
  return {};
}

QString CloudSpaces::pathText(const QString& id) const {
  QStringList parts;
  QString at = id;
  for (int guard = 0; guard < 64 && !at.isEmpty(); ++guard) {
    const spaces::Item* found = item(at);
    if (found == nullptr) {
      break;
    }
    parts.prepend(found->name);
    at = found->parentId;
  }
  if (const spaces::Space* space = spaceOf(id)) {
    QString top = space->personal() ? tr("My public projects") : space->name;
    if (const spaces::Item* found = item(id); found != nullptr && space->personal() && found->isPrivate) {
      top = tr("My private projects");
    }
    parts.prepend(top);
  }
  return parts.join(QStringLiteral(" › "));
}

QString CloudSpaces::workingSpace(const QString& id) const {
  const spaces::Space* space = spaceOf(id);
  return space != nullptr ? space->name : QString();
}

QString CloudSpaces::whereOf(const QString& id) const {
  const spaces::Space* space = spaceOf(id);
  return space != nullptr && !space->personal() ? space->name : QString();
}

void CloudSpaces::fill(const QString& folderId) {
  if (folderId.isEmpty() || filled(folderId) || filling(folderId) || !available()) {
    return;
  }
  m_filling.insert(folderId);
  const quint64 generation = m_generation;
  send(spaces::childrenCommand(service(), folderId), [this, generation, folderId](const QJsonObject& answer) {
    if (generation != m_generation) {
      return;
    }
    m_filling.remove(folderId);
    if (!errorClass(answer).isEmpty()) {
      logFailure(answer);
      emit notice(spaces::failureText(answer, spaces::Action::Open, placeName(folderId), whereOf(folderId)), false,
                  true);
      emit changed();
      return;
    }
    const QVector<spaces::Item> items = spaces::readItems(answer);
    store(folderId, items);
    qInfo().noquote() << QStringLiteral("Cloud spaces: filled %1 (%2)").arg(logname::project(placeName(folderId)))
                             .arg(items.size());
    emit changed();
  });
}

void CloudSpaces::rename(const QString& id, const QString& name, Done done) {
  const spaces::Item* found = item(id);
  if (found == nullptr) {
    done(tr("It is no longer listed."), false);
    return;
  }
  const QString old = found->name;
  const QString parent = found->parentId;
  if (name.trimmed() == old) {
    done(QString(), false);
    return;
  }
  send(spaces::renameCommand(service(), id, name), [this, id, old, parent, name, done](const QJsonObject& answer) {
    if (spaces::nameTaken(answer)) {
      logFailure(answer);
      done(spaces::nameTakenText(name.trimmed(), placeName(parent)), true);
      return;
    }
    const QString error = spaces::failureText(answer, spaces::Action::Rename, old, whereOf(id));
    if (!error.isEmpty()) {
      logFailure(answer);
      done(error, false);
      return;
    }
    const spaces::Item renamed = spaces::readItem(answer.value(QStringLiteral("resource")).toObject());
    if (auto it = m_items.find(id); it != m_items.end()) {
      it->name = renamed.name.isEmpty() ? name.trimmed() : renamed.name;
    }
    m_last = spaces::Change();
    m_last.kind = spaces::Change::Kind::Rename;
    m_last.entries << spaces::Change::Entry{id, old, parent};
    m_last.newName = m_items.value(id).name;
    m_canUndo = true;
    qInfo().noquote() << QStringLiteral("Cloud spaces: renamed %1 to %2")
                             .arg(logname::project(old), logname::project(m_last.newName));
    emit changed();
    emit notice(spaces::noticeText(m_last), true, false);
    done(QString(), false);
  });
}

void CloudSpaces::setTags(const QString& id, const QStringList& tags, Done done, const QString& designName) {
  const spaces::Item* found = item(id);
  const QString name = found != nullptr ? found->name : designName;
  send(spaces::tagsCommand(service(), id, tags), [this, id, name, done](const QJsonObject& answer) {
    const QString error = spaces::failureText(answer, spaces::Action::Tag, name, whereOf(id));
    if (!error.isEmpty()) {
      logFailure(answer);
      done(error, false);
      return;
    }
    const spaces::Item changedItem = spaces::readItem(answer.value(QStringLiteral("resource")).toObject());
    if (auto it = m_items.find(id); it != m_items.end()) {
      it->tags = changedItem.tags;
    }
    qInfo().noquote() << QStringLiteral("Cloud spaces: tags of %1: %2")
                             .arg(logname::project(name), changedItem.tags.isEmpty() ? QStringLiteral("none")
                                                                   : changedItem.tags.join(QStringLiteral(" | ")));
    emit changed();
    done(QString(), false);
  });
}

void CloudSpaces::setDescription(const QString& id, const QString& description, Done done) {
  const spaces::Item* found = item(id);
  const QString name = found != nullptr ? found->name : QString();
  send(spaces::descriptionCommand(service(), id, description), [this, id, name, done](const QJsonObject& answer) {
    const QString error = spaces::failureText(answer, spaces::Action::Describe, name, whereOf(id));
    if (!error.isEmpty()) {
      logFailure(answer);
      done(error, false);
      return;
    }
    const spaces::Item changedItem = spaces::readItem(answer.value(QStringLiteral("resource")).toObject());
    if (auto it = m_items.find(id); it != m_items.end()) {
      it->description = changedItem.description;
    }
    qInfo().noquote() << QStringLiteral("Cloud spaces: description of %1: %2")
                             .arg(logname::project(name), changedItem.description.isEmpty()
                                            ? QStringLiteral("none")
                                            : QString::number(changedItem.description.size()) +
                                                  QStringLiteral(" characters"));
    emit changed();
    done(QString(), false);
  });
}

void CloudSpaces::suggestTags(const QString& typed, std::function<void(const QStringList& tags)> done) {
  send(spaces::suggestTagsCommand(service(), typed), [done](const QJsonObject& answer) {
    QStringList found;
    for (const QJsonValue& entry : answer.value(QStringLiteral("tags")).toArray()) {
      const QString tag = entry.toObject().value(QStringLiteral("tag")).toString();
      if (!tag.isEmpty()) {
        found << tag;
      }
    }
    done(found);
  });
}

void CloudSpaces::publish(const QString& projectId, const QJsonObject& fields, const QStringList& images,
                          const QStringList& viewer,
                          std::function<void(const QString& error, const QJsonObject& publication)> done) {
  const spaces::Item* found = item(projectId);
  if (found == nullptr) {
    done(tr("It is no longer listed."), {});
    return;
  }
  QJsonObject command = fields;
  command.insert(QStringLiteral("cmd"), QStringLiteral("publish"));
  command.insert(QStringLiteral("service"), service());
  command.insert(QStringLiteral("project_id"), projectId);
  command.insert(QStringLiteral("space_id"), found->spaceId);
  command.insert(QStringLiteral("images"), QJsonArray::fromStringList(images));
  if (!viewer.isEmpty()) {
    command.insert(QStringLiteral("viewer"), QJsonArray::fromStringList(viewer));
  }
  const QString name = found->name;
  qInfo().noquote() << QStringLiteral("Cloud spaces: publishing %1 with %2 pictures and %3")
                           .arg(logname::project(name))
                           .arg(images.size())
                           .arg(viewer.isEmpty() ? QStringLiteral("no 3D view")
                                                 : QStringLiteral("a 3D view of %1 designs").arg(viewer.size()));
  send(command, [this, projectId, name, done](const QJsonObject& answer) {
    const QString error = spaces::failureText(answer, spaces::Action::Publish, name, whereOf(projectId));
    if (!error.isEmpty()) {
      logFailure(answer);
      done(error, {});
      return;
    }
    const QJsonObject publication = answer.value(QStringLiteral("publication")).toObject();
    qInfo().noquote() << QStringLiteral("Cloud spaces: published %1 as %2")
                             .arg(logname::project(name), publication.value(QStringLiteral("short_id")).toString());
    done(QString(), publication);
  });
}

void CloudSpaces::projectPublic(const QString& projectId, std::function<void(const QJsonObject& project)> done) {
  QJsonObject command{{QStringLiteral("cmd"), QStringLiteral("project_public")},
                      {QStringLiteral("service"), service()},
                      {QStringLiteral("project_id"), projectId}};
  send(command, [done](const QJsonObject& answer) {
    done(answer.value(QStringLiteral("error")).isObject() ? QJsonObject()
                                                          : answer.value(QStringLiteral("project")).toObject());
  });
}

void CloudSpaces::move(const QStringList& ids, const QString& toId, Done done) {
  QStringList moving;
  for (const QString& id : ids) {
    const spaces::Item* found = item(id);
    // Already there, or the folder itself: nothing to move.
    if (found != nullptr && found->parentId != toId && id != toId) {
      moving << id;
    }
  }
  if (moving.isEmpty()) {
    done(QString(), false);
    return;
  }
  // A folder never into itself or below itself (said here, before asking).
  for (QString at = toId; !at.isEmpty();) {
    if (moving.contains(at)) {
      done(tr("Could not move %1: a folder cannot go into itself.").arg(placeName(at)), false);
      return;
    }
    const spaces::Item* found = item(at);
    at = found != nullptr ? found->parentId : QString();
  }
  const QString first = placeName(moving.first());
  const QString toName = placeName(toId);
  send(spaces::moveCommand(service(), moving, toId), [this, moving, toId, toName, first, done](const QJsonObject& answer) {
    if (spaces::nameTaken(answer)) {
      logFailure(answer);
      done(spaces::nameTakenText(first, toName), true);
      return;
    }
    const QString error = spaces::failureText(answer, spaces::Action::Move, first, whereOf(moving.first()));
    if (!error.isEmpty()) {
      logFailure(answer);
      done(error, false);
      return;
    }
    m_last = spaces::movedChange(answer, toId, toName, m_items);
    for (const spaces::Change::Entry& entry : std::as_const(m_last.entries)) {
      if (auto it = m_items.find(entry.id); it != m_items.end()) {
        it->parentId = toId;
      }
    }
    m_canUndo = !m_last.entries.isEmpty();
    for (const spaces::Change::Entry& entry : std::as_const(m_last.entries)) {
      qInfo().noquote() << QStringLiteral("Cloud spaces: moved %1 to %2")
                               .arg(logname::project(entry.name), logname::project(toName));
    }
    emit changed();
    QString refusal;
    const QJsonObject refused = answer.value(QStringLiteral("refused")).toObject();
    if (!refused.isEmpty()) {
      const QString id = refused.value(QStringLiteral("id")).toString();
      const QJsonObject failure{{QStringLiteral("error"), refused.value(QStringLiteral("error"))}};
      refusal = spaces::failureText(failure, spaces::Action::Move, placeName(id), whereOf(id));
    }
    QString text = spaces::noticeText(m_last);
    if (!refusal.isEmpty()) {
      text += QLatin1Char(' ');
      text += refusal;
    }
    emit notice(text, m_canUndo, false);
    done(QString(), false);
  });
}

void CloudSpaces::newFolder(const QString& parentId, const QString& name,
                            std::function<void(const QString&, bool, const QString&)> done) {
  const QString problem = spaces::nameProblem(name);
  if (!problem.isEmpty()) {
    done(problem, true, QString());
    return;
  }
  send(spaces::newFolderCommand(service(), parentId, name), [this, parentId, name, done](const QJsonObject& answer) {
    if (spaces::nameTaken(answer)) {
      logFailure(answer);
      done(spaces::nameTakenText(name.trimmed(), placeName(parentId)), true, QString());
      return;
    }
    const QString error = spaces::failureText(answer, spaces::Action::NewFolder, name.trimmed(), whereOf(parentId));
    if (!error.isEmpty()) {
      logFailure(answer);
      done(error, false, QString());
      return;
    }
    spaces::Item folder = spaces::readItem(answer.value(QStringLiteral("resource")).toObject());
    if (folder.parentId.isEmpty()) {
      folder.parentId = parentId;
    }
    if (folder.spaceId.isEmpty()) {
      if (const spaces::Space* space = spaceOf(parentId)) {
        folder.spaceId = space->id;
      }
    }
    if (folder.access.isEmpty()) {
      folder.access = QStringLiteral("manager");
    }
    m_items.insert(folder.id, folder);
    // A new folder is empty: nothing to fetch when it opens.
    m_filled.insert(folder.id);
    qInfo().noquote() << QStringLiteral("Cloud spaces: folder made %1 in %2")
                             .arg(logname::project(folder.name), logname::project(placeName(parentId)));
    emit changed();
    done(QString(), false, folder.id);
  });
}

void CloudSpaces::remove(const QString& id, Done done) {
  const QString name = placeName(id);
  send(spaces::deleteCommand(service(), id), [this, id, name, done](const QJsonObject& answer) {
    const QString error = spaces::failureText(answer, spaces::Action::Delete, name, whereOf(id));
    if (!error.isEmpty()) {
      logFailure(answer);
      done(error, false);
      return;
    }
    // It went to the service's trash (mitcad#2386): Undo takes it back,
    // what was fetched of it put back as it was.
    spaces::Change change;
    change.kind = spaces::Change::Kind::Delete;
    const spaces::Item* found = item(id);
    change.entries << spaces::Change::Entry{id, name, found != nullptr ? found->parentId : QString()};
    QStringList queue{id};
    while (!queue.isEmpty()) {
      const QString at = queue.takeFirst();
      if (const spaces::Item* each = item(at)) {
        change.removed << *each;
      }
      if (m_filled.contains(at)) {
        change.filled << at;
      }
      for (auto it = m_items.cbegin(); it != m_items.cend(); ++it) {
        if (it->parentId == at) {
          queue << it.key();
        }
      }
    }
    forget(id);
    m_last = change;
    m_canUndo = !change.removed.isEmpty();
    qInfo().noquote() << QStringLiteral("Cloud spaces: deleted %1").arg(logname::project(name));
    emit changed();
    emit notice(spaces::noticeText(m_last), m_canUndo, false);
    done(QString(), false);
  });
}

void CloudSpaces::setPrivate(const QString& id, bool makePrivate, const QString& licence, Done done) {
  const QString name = placeName(id);
  send(spaces::privateCommand(service(), id, makePrivate, licence),
       [this, id, name, makePrivate, done](const QJsonObject& answer) {
         const QString error = spaces::failureText(
             answer, makePrivate ? spaces::Action::MakePrivate : spaces::Action::MakePublic, name, whereOf(id));
         if (!error.isEmpty()) {
           logFailure(answer);
           done(error, false);
           return;
         }
         const spaces::Item updated = spaces::readItem(answer.value(QStringLiteral("resource")).toObject());
         if (auto it = m_items.find(id); it != m_items.end()) {
           it->isPrivate = makePrivate;
           if (!updated.licence.isEmpty() || !makePrivate) {
             it->licence = updated.licence;
           }
         }
         qInfo().noquote() << QStringLiteral("Cloud spaces: made %1 %2")
                                  .arg(logname::project(name),
                                       makePrivate ? QStringLiteral("private") : QStringLiteral("public"));
         emit changed();
         emit notice(makePrivate ? tr("%1 is private now: it moved to My private projects, in the same folder.").arg(name)
                                 : tr("%1 is public now: it moved to My public projects, in the same folder.").arg(name),
                     false, false);
         done(QString(), false);
       });
}

void CloudSpaces::undo(Done done) {
  if (!m_canUndo) {
    done(QString(), false);
    return;
  }
  const spaces::Change change = m_last;
  m_canUndo = false;
  runUndo(spaces::undoCommands(change, service()), 0, [this, change, done](const QString& error, bool taken) {
    if (error.isEmpty()) {
      // Back where they were; a delete's items back as they were listed.
      for (const spaces::Item& removed : change.removed) {
        m_items.insert(removed.id, removed);
      }
      for (const QString& filled : change.filled) {
        m_filled.insert(filled);
      }
      for (const spaces::Change::Entry& entry : change.entries) {
        if (auto it = m_items.find(entry.id); it != m_items.end()) {
          if (change.kind == spaces::Change::Kind::Rename) {
            it->name = entry.name;
          } else {
            it->parentId = entry.from;
          }
        }
      }
      const QString text = spaces::undoneText(change);
      qInfo().noquote() << QStringLiteral("Cloud spaces: undone: %1").arg(logname::text(text));
      emit changed();
      emit notice(text, false, false);
    }
    done(error, taken);
  });
}

void CloudSpaces::runUndo(const QVector<QJsonObject>& commands, int at, Done done) {
  if (at >= commands.size()) {
    done(QString(), false);
    return;
  }
  send(commands.at(at), [this, commands, at, done](const QJsonObject& answer) {
    const QString cmd = commands.at(at).value(QStringLiteral("cmd")).toString();
    const bool rename = cmd == QLatin1String("resource_rename");
    const bool restore = cmd == QLatin1String("resource_restore");
    const QString id = rename || restore ? commands.at(at).value(QStringLiteral("id")).toString()
                                         : commands.at(at).value(QStringLiteral("ids")).toArray().first().toString();
    const spaces::Action action = rename ? spaces::Action::Rename
                                  : restore ? spaces::Action::Restore
                                            : spaces::Action::Move;
    // A deleted one is no longer listed: its name from the change.
    QString name = placeName(id);
    for (const spaces::Item& removed : std::as_const(m_last.removed)) {
      if (name.isEmpty() && removed.id == id) {
        name = removed.name;
      }
    }
    const QString error = spaces::failureText(answer, action, name, whereOf(id));
    if (!error.isEmpty()) {
      logFailure(answer);
      done(error, spaces::nameTaken(answer));
      return;
    }
    runUndo(commands, at + 1, done);
  });
}

void CloudSpaces::createProject(const QString& parentId, const QString& name, const QString& licence,
                                bool makePrivate, Done done, const QStringList& tags) {
  const QString problem = spaces::nameProblem(name);
  if (!problem.isEmpty()) {
    done(problem, true);
    return;
  }
  const QString dir = m_host.folder ? m_host.folder(workingSpace(parentId), name.trimmed(), QString()) : QString();
  if (dir.isEmpty()) {
    done(tr("Could not make %1: there is no folder for it on this computer.").arg(name.trimmed()), false);
    return;
  }
  send(spaces::createCommand(service(), parentId, name, dir, licence, makePrivate),
       [this, parentId, name, done, tags](const QJsonObject& answer) {
         if (spaces::nameTaken(answer)) {
           logFailure(answer);
           done(spaces::nameTakenText(name.trimmed(), placeName(parentId)), true);
           return;
         }
         const QString error = spaces::failureText(answer, spaces::Action::Create, name.trimmed(), whereOf(parentId));
         if (!error.isEmpty()) {
           logFailure(answer);
           done(error, false);
           return;
         }
         spaces::Item project = spaces::readItem(answer.value(QStringLiteral("project")).toObject());
         if (project.parentId.isEmpty()) {
           project.parentId = parentId;
         }
         if (project.spaceId.isEmpty()) {
           if (const spaces::Space* space = spaceOf(parentId)) {
             project.spaceId = space->id;
           }
         }
         if (project.access.isEmpty()) {
           project.access = QStringLiteral("manager");
         }
         m_items.insert(project.id, project);
         qInfo().noquote() << QStringLiteral("Cloud spaces: made project %1 in %2")
                                  .arg(logname::project(project.name), logname::project(placeName(parentId)));
         emit changed();
         done(QString(), false);
         // Its tags with it: set once the project exists.
         if (!tags.isEmpty() && !project.id.isEmpty()) {
           setTags(project.id, tags, [](const QString&, bool) {});
         }
         if (m_host.openWorkingCopy) {
           m_host.openWorkingCopy(answer.value(QStringLiteral("root")).toString());
         }
       });
}

void CloudSpaces::publishDesign(const QString& parentId, const QString& name, const QString& licence,
                                bool makePrivate, const QString& design, const QStringList& tags, Published done,
                                const QJsonObject& instructions) {
  const QString problem = spaces::nameProblem(name);
  if (!problem.isEmpty()) {
    done(problem, true, {}, {});
    return;
  }
  const QString dir = m_host.folder ? m_host.folder(workingSpace(parentId), name.trimmed(), QString()) : QString();
  if (dir.isEmpty()) {
    done(tr("Could not make %1: there is no folder for it on this computer.").arg(name.trimmed()), false, {}, {});
    return;
  }
  const QString client = QStringLiteral("MitCad %1").arg(QCoreApplication::applicationVersion());
  // The core copies the saved design (with the B-rep files it refers to)
  // into the new project's working copy and uploads it; the design and its
  // project are only read.
  send(spaces::publishDesignCommand(service(), parentId, name, dir, licence, makePrivate, design, client,
                                    instructions),
       [this, parentId, name, design, done, tags, dir](const QJsonObject& answer) {
         if (spaces::nameTaken(answer)) {
           logFailure(answer);
           done(spaces::nameTakenText(name.trimmed(), placeName(parentId)), true, {}, {});
           return;
         }
         const QString error = spaces::failureText(answer, spaces::Action::Create, name.trimmed(), whereOf(parentId));
         if (!error.isEmpty()) {
           logFailure(answer);
           done(error, false, {}, {});
           return;
         }
         QJsonObject made = answer.value(QStringLiteral("project")).toObject();
         // Its working copy here, for the caller to list (owner 26.11.2026:
         // Publish… of the copy found no designs, so no pictures or 3D view).
         made.insert(QStringLiteral("root"), QDir::cleanPath(dir));
         spaces::Item project = spaces::readItem(made);
         if (project.parentId.isEmpty()) {
           project.parentId = parentId;
         }
         if (project.spaceId.isEmpty()) {
           if (const spaces::Space* space = spaceOf(parentId)) {
             project.spaceId = space->id;
           }
         }
         if (project.access.isEmpty()) {
           project.access = QStringLiteral("manager");
         }
         m_items.insert(project.id, project);
         qInfo().noquote() << QStringLiteral("Cloud spaces: published a copy of %1 as %2 in %3")
                                  .arg(logname::file(QFileInfo(design).fileName()), logname::project(project.name),
                                       logname::project(placeName(parentId)));
         emit changed();
         // Its tags with it, set once the project exists; the end told once
         // they are.
         if (tags.isEmpty() || project.id.isEmpty()) {
           done(QString(), false, made, QString());
           return;
         }
         setTags(project.id, tags, [done, made](const QString& tagsError, bool) {
           done(QString(), false, made, tagsError);
         });
       });
}

void CloudSpaces::open(const QString& id, Done done) {
  const spaces::Item* found = item(id);
  if (found == nullptr) {
    done(tr("It is no longer listed."), false);
    return;
  }
  const QString name = found->name;
  const QString dir = m_host.folder ? m_host.folder(workingSpace(id), name, id) : QString();
  send(spaces::openCommand(service(), id, dir), [this, id, name, done](const QJsonObject& answer) {
    const QString error = spaces::failureText(answer, spaces::Action::Open, name, whereOf(id));
    if (!error.isEmpty()) {
      logFailure(answer);
      done(error, false);
      return;
    }
    qInfo().noquote() << QStringLiteral("Cloud spaces: opened %1").arg(logname::project(name));
    done(QString(), false);
    if (m_host.openWorkingCopy) {
      m_host.openWorkingCopy(answer.value(QStringLiteral("root")).toString());
    }
  });
}

void CloudSpaces::downloadCopy(const QString& id, const QString& dir,
                               std::function<void(const QString&, const QString&)> done) {
  const QString name = placeName(id);
  send(spaces::downloadCommand(service(), id, dir), [this, id, name, done](const QJsonObject& answer) {
    const QString error = spaces::failureText(answer, spaces::Action::Download, name, whereOf(id));
    if (!error.isEmpty()) {
      logFailure(answer);
      done(error, QString());
      return;
    }
    qInfo().noquote() << QStringLiteral("Cloud spaces: downloaded a copy of %1").arg(logname::project(name));
    done(QString(), answer.value(QStringLiteral("root")).toString());
  });
}

void CloudSpaces::moveLocal(const QString& source, const QString& name, const QString& parentId,
                            const QString& licence, bool allHistory, const QVector<spaces::Part>& parts,
                            const QStringList& tags, Moved done) {
  const QString problem = spaces::nameProblem(name);
  if (!problem.isEmpty()) {
    done(problem, true, 0, {}, {});
    return;
  }
  if (!parts.isEmpty()) {
    // A project per folder: a folder named after the project, then each
    // part in it, one after the other.
    newFolder(parentId, name.trimmed(),
              [this, source, licence, allHistory, parts, tags, done](const QString& error, bool taken,
                                                                     const QString& folderId) {
                if (!error.isEmpty()) {
                  done(error, taken, 0, {}, {});
                  return;
                }
                movePart(source, folderId, licence, allHistory, parts, 0, {}, tags, {}, done);
              });
    return;
  }
  const QString dir = m_host.folder ? m_host.folder(workingSpace(parentId), name.trimmed(), QString()) : QString();
  if (dir.isEmpty()) {
    done(tr("Could not make %1: there is no folder for it on this computer.").arg(name.trimmed()), false, 0, {}, {});
    return;
  }
  QJsonObject command =
      spaces::moveToCloudCommand(service(), parentId, name, dir, licence, source, QString(), allHistory);
  command.insert(QStringLiteral("client"), QStringLiteral("MitCad %1").arg(QCoreApplication::applicationVersion()));
  send(command, [this, parentId, name, tags, done](const QJsonObject& answer) {
    if (spaces::nameTaken(answer)) {
      logFailure(answer);
      done(spaces::nameTakenText(name.trimmed(), placeName(parentId)), true, 0, {}, {});
      return;
    }
    const QString error = spaces::failureText(answer, spaces::Action::Create, name.trimmed(), whereOf(parentId));
    if (!error.isEmpty()) {
      logFailure(answer);
      done(error, false, 0, {}, {});
      return;
    }
    spaces::Item project = spaces::readItem(answer.value(QStringLiteral("project")).toObject());
    if (project.parentId.isEmpty()) {
      project.parentId = parentId;
    }
    if (project.spaceId.isEmpty()) {
      if (const spaces::Space* space = spaceOf(parentId)) {
        project.spaceId = space->id;
      }
    }
    if (project.access.isEmpty()) {
      project.access = QStringLiteral("manager");
    }
    if (!project.id.isEmpty()) {
      m_items.insert(project.id, project);
    }
    qInfo().noquote() << QStringLiteral("Cloud spaces: moved the local project %1 to MitCad Cloud")
                             .arg(logname::project(name.trimmed()));
    emit changed();
    // Its tags with it, set once the project exists; the end told once they
    // are.
    if (tags.isEmpty() || project.id.isEmpty()) {
      done(QString(), false, 1, answer, QString());
      return;
    }
    setTags(project.id, tags, [done, answer](const QString& tagsError, bool) {
      done(QString(), false, 1, answer, tagsError);
    });
  });
}

void CloudSpaces::movePart(const QString& source, const QString& folderId, const QString& licence, bool allHistory,
                           const QVector<spaces::Part>& parts, int at, const QStringList& madeIds,
                           const QStringList& tags, const QJsonObject& versions, Moved done) {
  const int made = static_cast<int>(madeIds.size());
  if (at >= parts.size()) {
    qInfo().noquote() << QStringLiteral("Cloud spaces: moved %1 parts to %2").arg(made)
                             .arg(logname::project(placeName(folderId)));
    emit changed();
    if (tags.isEmpty()) {
      done(QString(), false, made, versions, QString());
      return;
    }
    tagEach(madeIds, tags, 0, QString(),
            [done, made, versions](const QString& failure) { done(QString(), false, made, versions, failure); });
    return;
  }
  const spaces::Part part = parts.at(at);
  const QString dir = m_host.folder ? m_host.folder(workingSpace(folderId), part.name, QString()) : QString();
  QJsonObject command =
      spaces::moveToCloudCommand(service(), folderId, part.name, dir, licence, source, part.part, allHistory);
  command.insert(QStringLiteral("client"), QStringLiteral("MitCad %1").arg(QCoreApplication::applicationVersion()));
  send(command, [this, source, folderId, licence, allHistory, parts, at, madeIds, tags, versions, part, made,
                 done](const QJsonObject& answer) {
    const QString error = spaces::failureText(answer, spaces::Action::Create, part.name, whereOf(folderId));
    if (!error.isEmpty()) {
      logFailure(answer);
      emit changed();
      // What the projects made before it still wait for goes with it.
      const QString waits = moving::savedVersionsText(versions);
      done(waits.isEmpty() ? error : error + QLatin1Char(' ') + waits, false, made, {}, {});
      return;
    }
    spaces::Item project = spaces::readItem(answer.value(QStringLiteral("project")).toObject());
    if (project.parentId.isEmpty()) {
      project.parentId = folderId;
    }
    if (project.access.isEmpty()) {
      project.access = QStringLiteral("manager");
    }
    QStringList ids = madeIds;
    if (!project.id.isEmpty()) {
      m_items.insert(project.id, project);
      ids << project.id;
    }
    qInfo().noquote() << QStringLiteral("Cloud spaces: moved the part %1").arg(logname::project(part.name));
    movePart(source, folderId, licence, allHistory, parts, at + 1, ids, tags,
             moving::withSavedVersions(versions, answer), done);
  });
}

void CloudSpaces::tagEach(const QStringList& ids, const QStringList& tags, int at, const QString& failure,
                          std::function<void(const QString& failure)> done) {
  if (at >= ids.size()) {
    done(failure);
    return;
  }
  setTags(ids.at(at), tags, [this, ids, tags, at, failure, done](const QString& error, bool) {
    tagEach(ids, tags, at + 1, failure.isEmpty() ? error : failure, done);
  });
}

} // namespace mitcad
