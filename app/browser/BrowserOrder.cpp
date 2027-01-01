// SPDX-License-Identifier: MIT
#include "BrowserOrder.hpp"

#include <algorithm>
#include <utility>

#include <QJsonArray>
#include <QJsonObject>
#include <QJsonValue>

namespace mitcad::browser_order {

namespace {

// The occurrence at `path` in a tree of them; null when there is none.
const DocumentSnapshot::Occurrence* findOccurrence(const QVector<DocumentSnapshot::Occurrence>& level,
                                                   const QString& path) {
  for (const DocumentSnapshot::Occurrence& occurrence : level) {
    if (occurrence.path == path) {
      return &occurrence;
    }
    if (path.startsWith(occurrence.path + QLatin1Char('/'))) {
      return findOccurrence(occurrence.children, path);
    }
  }
  return nullptr;
}

// The rows as the Browser lists them: each folder's (in folderOrder), then
// those in no folder, each as "<folder>|<path>".
QStringList listed(const QVector<Sibling>& siblings) {
  QStringList rows;
  QStringList groups = folderOrder(siblings);
  groups << QString();
  for (const QString& group : std::as_const(groups)) {
    for (const QString& path : groupOf(siblings, group)) {
      rows << group + QLatin1Char('|') + path;
    }
  }
  return rows;
}

} // namespace

QString parentPath(const QString& path) {
  const qsizetype slash = path.lastIndexOf(QLatin1Char('/'));
  return slash < 0 ? QString() : path.left(slash);
}

QVector<Sibling> siblingsIn(const DocumentSnapshot& snapshot, const QString& parent) {
  const DocumentSnapshot::Occurrence* owner = parent.isEmpty() ? nullptr : findOccurrence(snapshot.occurrences, parent);
  if (!parent.isEmpty() && owner == nullptr) {
    return {};
  }
  QVector<Sibling> siblings;
  for (const DocumentSnapshot::Occurrence& occurrence : owner != nullptr ? owner->children : snapshot.occurrences) {
    siblings.append({occurrence.path, occurrence.name, occurrence.folder});
  }
  return siblings;
}

QStringList folderOrder(const QVector<Sibling>& siblings) {
  QStringList folders;
  for (const Sibling& sibling : siblings) {
    if (!sibling.folder.isEmpty() && !folders.contains(sibling.folder)) {
      folders << sibling.folder;
    }
  }
  return folders;
}

QStringList orderedFolders(const QStringList& found, const QStringList& kept) {
  QStringList folders;
  for (const QString& folder : kept) {
    if (found.contains(folder)) {
      folders << folder;
    }
  }
  for (const QString& folder : found) {
    if (!kept.contains(folder)) {
      folders << folder;
    }
  }
  return folders;
}

QStringList foldersIn(const DocumentSnapshot& snapshot, const QString& parent) {
  const DocumentSnapshot::Occurrence* owner = parent.isEmpty() ? nullptr : findOccurrence(snapshot.occurrences, parent);
  return orderedFolders(folderOrder(siblingsIn(snapshot, parent)),
                        snapshot.folderOrderOf(owner != nullptr ? owner->component : QStringLiteral("C0"),
                                               QStringLiteral("components")));
}

QJsonObject folderReorderCommand(const QString& component, const QString& kind, const QStringList& shown,
                                 const QStringList& kept, const QStringList& moved, const QString& anchor,
                                 bool after) {
  QStringList moving;
  QStringList order;
  for (const QString& folder : shown) {
    if (moved.contains(folder) && folder != anchor) {
      moving << folder;
    } else {
      order << folder;
    }
  }
  const qsizetype beside = order.indexOf(anchor);
  if (moving.isEmpty() || beside < 0) {
    return {};
  }
  const qsizetype at = beside + (after ? 1 : 0);
  order = order.mid(0, at) + moving + order.mid(at);
  if (order == shown) {
    return {};
  }
  QStringList all;
  qsizetype next = 0;
  for (const QString& folder : kept) {
    all << (shown.contains(folder) ? order.at(next++) : folder);
  }
  all += order.mid(next);
  return {{QStringLiteral("cmd"), QStringLiteral("reorder_folder")},
          {QStringLiteral("component"), component},
          {QStringLiteral("kind"), kind},
          {QStringLiteral("folder"), all.first()},
          {QStringLiteral("with"), QJsonArray::fromStringList(all.mid(1))},
          {QStringLiteral("index"), 0}};
}

QStringList groupOf(const QVector<Sibling>& siblings, const QString& folder) {
  QStringList paths;
  for (const Sibling& sibling : siblings) {
    if (sibling.folder == folder) {
      paths << sibling.path;
    }
  }
  return paths;
}

QString newFolderName(const QStringList& taken) {
  for (int n = 1;; ++n) {
    const QString name = QStringLiteral("Folder%1").arg(n);
    if (!taken.contains(name)) {
      return name;
    }
  }
}

QJsonArray occurrenceFolderCommands(const QVector<Sibling>& siblings, const QStringList& paths,
                                    const QString& folder) {
  QJsonArray commands;
  for (const Sibling& sibling : siblings) {
    if (!paths.contains(sibling.path) || sibling.folder == folder) {
      continue;
    }
    QJsonObject command{{QStringLiteral("cmd"), QStringLiteral("set_occurrence_folder")},
                        {QStringLiteral("occurrence"), sibling.path}};
    if (!folder.isEmpty()) {
      command.insert(QStringLiteral("folder"), folder);
    }
    commands.append(command);
  }
  return commands;
}

namespace {

// `command` for each of `uids` that `folders` has and that is not in
// `folder` already.
QJsonArray uidFolderCommands(const QString& command, const QHash<QString, QString>& folders, const QStringList& uids,
                             const QString& folder) {
  QJsonArray commands;
  for (const QString& uid : uids) {
    if (!folders.contains(uid) || folders.value(uid) == folder) {
      continue;
    }
    QJsonObject step{{QStringLiteral("cmd"), command}, {QStringLiteral("uid"), uid}};
    if (!folder.isEmpty()) {
      step.insert(QStringLiteral("folder"), folder);
    }
    commands.append(step);
  }
  return commands;
}

} // namespace

QJsonArray bodyFolderCommands(const QHash<QString, QString>& folders, const QStringList& bodies,
                              const QString& folder) {
  return uidFolderCommands(QStringLiteral("set_body_folder"), folders, bodies, folder);
}

QJsonArray featureFolderCommands(bool sketches, const QHash<QString, QString>& folders, const QStringList& features,
                                 const QString& folder) {
  return uidFolderCommands(sketches ? QStringLiteral("set_sketch_folder") : QStringLiteral("set_construction_folder"),
                           folders, features, folder);
}

QString neighbor(const QVector<Sibling>& siblings, const QString& path, int step) {
  QString folder;
  bool found = false;
  for (const Sibling& sibling : siblings) {
    if (sibling.path == path) {
      folder = sibling.folder;
      found = true;
    }
  }
  if (!found) {
    return QString();
  }
  const QStringList group = groupOf(siblings, folder);
  const qsizetype at = group.indexOf(path) + step;
  return at >= 0 && at < group.size() ? group.at(at) : QString();
}

QJsonArray moveCommands(const QVector<Sibling>& siblings, const QStringList& moved, const QString& folder,
                        const QString& anchor, bool after) {
  QStringList order; // the siblings' paths in the model's order
  for (const Sibling& sibling : siblings) {
    order << sibling.path;
  }
  QStringList moving;
  for (const QString& path : moved) {
    if (order.contains(path) && !moving.contains(path) && path != anchor) {
      moving << path;
    }
  }
  if (moving.isEmpty() || (!anchor.isEmpty() && !groupOf(siblings, folder).contains(anchor))) {
    return {};
  }
  QJsonArray commands = occurrenceFolderCommands(siblings, moving, folder);
  // The occurrences the reorder places together, and where: in a folder,
  // all of its occurrences in their new order, where its first one was
  // (its place among the folders kept); in no folder, those moved, next to
  // the anchor.
  QStringList together;
  qsizetype index = 0;
  if (!folder.isEmpty()) {
    QStringList group;
    for (const QString& path : groupOf(siblings, folder)) {
      if (!moving.contains(path)) {
        group << path;
      }
    }
    const qsizetype at = anchor.isEmpty() ? group.size() : group.indexOf(anchor) + (after ? 1 : 0);
    together = group.mid(0, at) + moving + group.mid(at);
    // Where the folder's first occurrence is now, among the siblings that
    // stay where they are.
    qsizetype first = order.size();
    for (const QString& path : groupOf(siblings, folder)) {
      first = std::min(first, order.indexOf(path));
    }
    if (first == order.size()) {
      for (const QString& path : moving) {
        first = std::min(first, order.indexOf(path));
      }
    }
    for (qsizetype i = 0; i < first; ++i) {
      index += together.contains(order.at(i)) ? 0 : 1;
    }
  } else {
    together = moving;
    QStringList rest = order;
    for (const QString& path : moving) {
      rest.removeAll(path);
    }
    index = anchor.isEmpty() ? rest.size() : rest.indexOf(anchor) + (after ? 1 : 0);
  }
  // Left out when the Browser would list the rows as it does now (a row
  // moved after the row in no folder before it, a folder's first row in
  // its place).
  QStringList result = order;
  for (const QString& path : std::as_const(together)) {
    result.removeAll(path);
  }
  for (qsizetype i = 0; i < together.size(); ++i) {
    result.insert(index + i, together.at(i));
  }
  QVector<Sibling> then;
  for (const QString& path : std::as_const(result)) {
    const auto found = std::find_if(siblings.begin(), siblings.end(),
                                    [&path](const Sibling& sibling) { return sibling.path == path; });
    Sibling row = *found;
    if (moving.contains(path)) {
      row.folder = folder;
    }
    then.append(row);
  }
  if (listed(then) != listed(siblings)) {
    QJsonArray with;
    for (qsizetype i = 1; i < together.size(); ++i) {
      with.append(together.at(i));
    }
    QJsonObject reorder{{QStringLiteral("cmd"), QStringLiteral("reorder_occurrence")},
                        {QStringLiteral("occurrence"), together.first()},
                        {QStringLiteral("index"), static_cast<int>(index)}};
    if (!with.isEmpty()) {
      reorder.insert(QStringLiteral("with"), with);
    }
    commands.append(reorder);
  }
  return commands;
}

ParentVerdict ParentVerdicts::of(const QString& parent) const {
  if (!problems.isEmpty()) {
    return {false, problems};
  }
  return parents.value(parent);
}

namespace {

QJsonObject reparentRequest(const char* kind, const QStringList& occurrences) {
  QJsonObject out{{QString::fromLatin1(kind), QStringLiteral("reparent_occurrence")},
                  {QStringLiteral("occurrence"), occurrences.value(0)}};
  if (occurrences.size() > 1) {
    out.insert(QStringLiteral("with"), QJsonArray::fromStringList(occurrences.mid(1)));
  }
  return out;
}

QStringList strings(const QJsonValue& value) {
  QStringList out;
  for (const QJsonValue& item : value.toArray()) {
    if (const QString text = item.toString(); !text.isEmpty()) {
      out << text;
    }
  }
  return out;
}

} // namespace

QJsonObject reparentQuery(const QStringList& occurrences) { return reparentRequest("query", occurrences); }

QJsonObject reparentQuery(const QStringList& occurrences, const QString& parent) {
  QJsonObject out = reparentRequest("query", occurrences);
  out.insert(QStringLiteral("parent"), parent);
  return out;
}

QJsonObject reparentCommand(const QStringList& occurrences, const QString& parent) {
  QJsonObject out = reparentRequest("cmd", occurrences);
  out.insert(QStringLiteral("parent"), parent);
  return out;
}

QStringList rigidGroup(const QJsonObject& answer) {
  QStringList paths;
  for (const QJsonValue& value : answer.value(QStringLiteral("rigid_group")).toArray()) {
    const QString path = value.toObject().value(QStringLiteral("path")).toString();
    if (!path.isEmpty() && !paths.contains(path)) {
      paths << path;
    }
  }
  return paths;
}

ParentVerdicts parentVerdicts(const QJsonObject& answer) {
  ParentVerdicts out;
  out.problems = strings(answer.value(QStringLiteral("problems")));
  for (const QJsonValue& value : answer.value(QStringLiteral("destinations")).toArray()) {
    const QJsonObject row = value.toObject();
    ParentVerdict verdict;
    verdict.eligible = row.value(QStringLiteral("eligible")).toBool();
    if (!verdict.eligible) {
      // Each blocker on its own; `reason` joins them (older answers have
      // only it).
      verdict.reasons = strings(row.value(QStringLiteral("reasons")));
      if (verdict.reasons.isEmpty()) {
        if (const QString reason = row.value(QStringLiteral("reason")).toString(); !reason.isEmpty()) {
          verdict.reasons << reason;
        }
      }
    }
    out.parents.insert(row.value(QStringLiteral("occurrence")).toString(), verdict);
  }
  return out;
}

bool planAllows(const QJsonObject& answer, QStringList* problems) {
  const QJsonObject plan = answer.value(QStringLiteral("plan")).toObject();
  QStringList found = strings(answer.value(QStringLiteral("problems")));
  found << strings(plan.value(QStringLiteral("problems")));
  found.removeDuplicates();
  const bool allowed = found.isEmpty() && plan.value(QStringLiteral("eligible")).toBool();
  if (problems != nullptr) {
    *problems = found;
  }
  return allowed;
}

} // namespace mitcad::browser_order
