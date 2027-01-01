// SPDX-License-Identifier: MIT
#include "MaterialMenuChoices.hpp"

#include <algorithm>
#include <utility>

#include <QJsonArray>
#include <QJsonValue>
#include <QSettings>
#include <QVariant>

namespace mitcad {
namespace {

const char* kRecentKey = "materials/recent";
const char* kRecentAppearancesKey = "appearances/recent";

int indexOf(const QVector<MaterialChoice>& items, const QString& key) {
  for (int i = 0; i < items.size(); ++i) {
    if (items[i].key == key) {
      return i;
    }
  }
  return -1;
}

// A body row's face appearances of its own: without the faces that keep
// the look of the body they came from (`kept`, mitcad#5759), which no
// command clears.
QJsonArray ownFaceAppearances(const QJsonObject& row) {
  QJsonArray own;
  for (const QJsonValue& value : row.value(QStringLiteral("face_appearances")).toArray()) {
    if (!value.toObject().value(QStringLiteral("kept")).toBool()) {
      own.append(value);
    }
  }
  return own;
}

} // namespace

MaterialMenuRows materialMenuRows(const QVector<MaterialChoice>& items, const QStringList& current,
                                  const QStringList& recent, int limit) {
  MaterialMenuRows rows;
  for (int i = 0; i < items.size(); ++i) {
    if (items[i].inDesign || current.contains(items[i].key)) {
      rows.design.append(i);
    }
  }
  for (const QString& key : recent) {
    if (rows.recent.size() >= limit) {
      break;
    }
    const int index = indexOf(items, key);
    if (index >= 0 && !rows.design.contains(index) && !rows.recent.contains(index)) {
      rows.recent.append(index);
    }
  }
  return rows;
}

QString commonMaterial(const QStringList& perTarget) {
  if (perTarget.isEmpty() || perTarget.first().isEmpty()) {
    return QString();
  }
  for (const QString& key : perTarget) {
    if (key != perTarget.first()) {
      return QString();
    }
  }
  return perTarget.first();
}

QStringList withRecentMaterial(const QStringList& recent, const QString& key, int limit) {
  QStringList list = recent;
  list.removeAll(key);
  if (!key.isEmpty()) {
    list.prepend(key);
  }
  while (list.size() > limit) {
    list.removeLast();
  }
  return list;
}

bool isLibraryPlace(const QString& place) { return !place.isEmpty() && place != QStringLiteral("design"); }

QStringList recentMaterials() {
  return QSettings().value(QLatin1String(kRecentKey)).toStringList();
}

void rememberRecentMaterial(const QString& place, const QString& key) {
  if (!isLibraryPlace(place) || key.isEmpty()) {
    return;
  }
  QSettings settings;
  settings.setValue(QLatin1String(kRecentKey), withRecentMaterial(recentMaterials(), key));
}

QStringList materialAppearances(const QJsonObject& fields) {
  QStringList list;
  const auto add = [&list](const QString& id) {
    if (!id.isEmpty() && !list.contains(id)) {
      list << id;
    }
  };
  add(fields.value(QStringLiteral("appearance")).toString());
  const QJsonArray others = fields.value(QStringLiteral("appearances")).toArray();
  for (const QJsonValue& value : others) {
    add(value.toString());
  }
  return list;
}

bool asksToReplaceAppearance(const QJsonObject& body, const QStringList& offered) {
  if (!body.value(QStringLiteral("appearance_set_by_hand")).toBool()) {
    return false;
  }
  return !offered.contains(body.value(QStringLiteral("appearance")).toString());
}

QStringList recentAppearances() {
  return QSettings().value(QLatin1String(kRecentAppearancesKey)).toStringList();
}

void rememberRecentAppearance(const QString& id) {
  if (id.isEmpty()) {
    return;
  }
  QSettings settings;
  settings.setValue(QLatin1String(kRecentAppearancesKey),
                    withRecentMaterial(recentAppearances(), id, kRecentAppearances));
}

QStringList recentAppearanceRows(const QStringList& known, const QStringList& recent, int limit) {
  QStringList rows;
  for (const QString& id : recent) {
    if (rows.size() >= limit) {
      break;
    }
    if (known.contains(id) && !rows.contains(id)) {
      rows << id;
    }
  }
  return rows;
}

AppearanceMenuRows appearanceMenuRows(const QVector<AppearanceChoice>& known, const QStringList& used,
                                      const QStringList& recent, int limit) {
  AppearanceMenuRows rows;
  QStringList others;
  for (const AppearanceChoice& choice : known) {
    if (choice.id.isEmpty() || rows.design.contains(choice.id) || others.contains(choice.id)) {
      continue;
    }
    if (!choice.library || used.contains(choice.id)) {
      rows.design << choice.id;
    } else {
      others << choice.id;
    }
  }
  rows.recent = recentAppearanceRows(others, recent, limit);
  return rows;
}

QStringList usedAppearances(const QJsonArray& bodies, const QJsonArray& materials) {
  QStringList used;
  const auto add = [&used](const QJsonValue& value) {
    const QString id = value.toString();
    if (!id.isEmpty() && !used.contains(id)) {
      used << id;
    }
  };
  for (const QJsonValue& value : bodies) {
    const QJsonObject body = value.toObject();
    add(body.value(QStringLiteral("appearance")));
    for (const QJsonValue& face : body.value(QStringLiteral("face_appearances")).toArray()) {
      add(face.toObject().value(QStringLiteral("appearance")));
    }
  }
  for (const QJsonValue& value : materials) {
    const QJsonObject material = value.toObject();
    // A built-in material is the design's only while something names it.
    const bool named = !material.value(QStringLiteral("bodies")).toArray().isEmpty() ||
                       !material.value(QStringLiteral("components")).toArray().isEmpty();
    if (material.value(QStringLiteral("built_in")).toBool() && !named) {
      continue;
    }
    add(material.value(QStringLiteral("appearance")));
    const QJsonObject perComponent = material.value(QStringLiteral("component_appearances")).toObject();
    for (auto it = perComponent.begin(); it != perComponent.end(); ++it) {
      add(it.value());
    }
  }
  return used;
}

QString targetAppearance(const QJsonObject& body, const QString& face, const QString& materialLook) {
  if (!face.isEmpty()) {
    for (const QJsonValue& value : body.value(QStringLiteral("face_appearances")).toArray()) {
      const QJsonObject own = value.toObject();
      const bool same = own.value(QStringLiteral("face")).toString() == face ||
                        own.value(QStringLiteral("faces")).toArray().contains(QJsonValue(face));
      if (same && !own.value(QStringLiteral("appearance")).toString().isEmpty()) {
        return own.value(QStringLiteral("appearance")).toString();
      }
    }
  }
  const QString own = body.value(QStringLiteral("appearance")).toString();
  return own.isEmpty() ? materialLook : own;
}

namespace {

// The items `offered` says yes to, by group.
template <class Offered>
QVector<MaterialGroupRows> byGroup(const QVector<MaterialChoice>& items, const QStringList& groups,
                                   const Offered& offered) {
  QVector<MaterialGroupRows> result;
  const QString other = QStringLiteral("other");
  for (const QString& group : groups) {
    MaterialGroupRows row;
    row.group = group;
    for (int i = 0; i < items.size(); ++i) {
      if (!offered(i)) {
        continue;
      }
      const QString own = groups.contains(items[i].group) ? items[i].group : other;
      if (own == group) {
        row.items.append(i);
      }
    }
    if (!row.items.isEmpty()) {
      result.append(row);
    }
  }
  return result;
}

} // namespace

QVector<MaterialGroupRows> materialLibraryGroups(const QVector<MaterialChoice>& items, const MaterialMenuRows& rows,
                                                 const QStringList& groups) {
  return byGroup(items, groups, [&](int i) { return items[i].grouped && !rows.design.contains(i); });
}

QVector<MaterialGroupRows> myLibraryGroups(const QVector<MaterialChoice>& items, const QStringList& groups) {
  return byGroup(items, groups, [&items](int i) { return items[i].mine; });
}

QJsonArray materialLookCommands(const QStringList& bodies, const QJsonObject& material, const QString& appearance) {
  QJsonArray commands;
  for (const QString& body : bodies) {
    QJsonObject command = material;
    command.insert(QStringLiteral("cmd"), QStringLiteral("set_body_material"));
    command.insert(QStringLiteral("uid"), body);
    command.insert(QStringLiteral("appearance_id"), appearance);
    commands.append(command);
  }
  return commands;
}

FaceAppearanceClearing faceAppearanceClearing(const QJsonArray& bodies, const QVector<AppearanceTarget>& targets) {
  const auto rowOf = [&bodies](const QString& uid) {
    for (const QJsonValue& value : bodies) {
      if (value.toObject().value(QStringLiteral("uid")).toString() == uid) {
        return value.toObject();
      }
    }
    return QJsonObject();
  };
  FaceAppearanceClearing result;
  // The bodies targeted as a whole: their faces need no command of their own.
  QStringList wholeBodies;
  for (const AppearanceTarget& target : targets) {
    if (target.body.isEmpty() || !target.face.isEmpty() || wholeBodies.contains(target.body)) {
      continue;
    }
    wholeBodies << target.body;
    const QJsonObject row = rowOf(target.body);
    // The faces' own (`face`), not an appearance that follows a feature's
    // faces (`feature`, mitcad#5754), which clear_face_appearances keeps,
    // nor a kept one (`kept`, mitcad#5759).
    const QJsonArray looks = ownFaceAppearances(row);
    const bool own = std::any_of(looks.begin(), looks.end(), [](const QJsonValue& look) {
      return !look.toObject().value(QStringLiteral("face")).toString().isEmpty();
    });
    if (own || !row.value(QStringLiteral("face_appearance_exprs")).toObject().isEmpty()) {
      result.bodies << target.body;
    }
  }
  QStringList picked;
  for (const AppearanceTarget& target : targets) {
    if (target.body.isEmpty() || target.face.isEmpty() || wholeBodies.contains(target.body)) {
      continue;
    }
    const QString key = target.body + QLatin1Char('\n') + target.face;
    if (picked.contains(key)) {
      continue;
    }
    picked << key;
    const QJsonObject row = rowOf(target.body);
    // By the name it was picked by: the model finds the look a face shows by
    // it, and leaves other faces that share the look theirs (mitcad#7455).
    const QJsonArray looks = ownFaceAppearances(row);
    const bool own = std::any_of(looks.begin(), looks.end(), [&target](const QJsonValue& value) {
      const QJsonObject look = value.toObject();
      const QString assigned = look.value(QStringLiteral("face")).toString();
      return !assigned.isEmpty() && (assigned == target.face || look.value(QStringLiteral("faces"))
                                                                    .toArray()
                                                                    .contains(QJsonValue(target.face)));
    });
    if (!own && !row.value(QStringLiteral("face_appearance_exprs")).toObject().contains(target.face)) {
      continue;
    }
    ++result.pickedFaces;
    FaceAppearanceNames* entry = nullptr;
    for (FaceAppearanceNames& known : result.faces) {
      if (known.body == target.body) {
        entry = &known;
      }
    }
    if (entry == nullptr) {
      result.faces.append(FaceAppearanceNames{target.body, QStringList()});
      entry = &result.faces.last();
    }
    entry->faces << target.face;
  }
  return result;
}

} // namespace mitcad
