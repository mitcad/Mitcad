// SPDX-License-Identifier: MIT
#include "MaterialTargets.hpp"

#include <utility>

#include <QCoreApplication>
#include <QJsonArray>
#include <QJsonValue>
#include <QPair>

namespace mitcad {

// The texts' translation context.
class MaterialTargetTexts {
  Q_DECLARE_TR_FUNCTIONS(mitcad::MaterialTargetTexts)
};

namespace {

QString text(const QJsonObject& object, const char* key) {
  return object.value(QLatin1String(key)).toString();
}

QString noMaterial() { return MaterialTargetTexts::tr("No material"); }

// The pending Material tool choice (presetMaterialToolChoice).
QString& pendingPreset() {
  static QString key;
  return key;
}

} // namespace

QStringList MaterialTargets::uids() const {
  QStringList list;
  for (const MaterialTargetBody& body : bodies) {
    list << body.uid;
  }
  return list;
}

QStringList MaterialTargets::perBody() const {
  QStringList list;
  for (const MaterialTargetBody& body : bodies) {
    list << body.material;
  }
  return list;
}

QString MaterialTargets::sourceComponent() const {
  const QString only = bodies.isEmpty() ? QString() : bodies.first().component;
  for (const MaterialTargetBody& body : bodies) {
    if (body.component != only) {
      return sourceLink;
    }
  }
  return only.isEmpty() ? sourceLink : only;
}

MaterialTargets readMaterialTargets(const QJsonObject& answer) {
  MaterialTargets targets;
  if (!answer.value(QStringLiteral("bodies")).isArray()) {
    return targets;
  }
  targets.valid = true;
  targets.component = text(answer, "component");
  targets.defaultMaterial = text(answer, "default");
  targets.sourceEdits = answer.value(QStringLiteral("source_edits")).toBool();
  targets.shared = text(answer, "shared");
  targets.mixed = answer.value(QStringLiteral("mixed")).toBool();
  targets.bindings = answer.value(QStringLiteral("bindings")).toInt();
  targets.overrides = answer.value(QStringLiteral("overrides")).toInt();
  targets.sourceLink = text(answer, "source_link");
  for (const QJsonValue& value : answer.value(QStringLiteral("bodies")).toArray()) {
    const QJsonObject row = value.toObject();
    MaterialTargetBody body;
    body.uid = text(row, "uid");
    body.name = text(row, "name");
    body.component = text(row, "component");
    body.visible = row.value(QStringLiteral("visible")).toBool(true);
    body.material = text(row, "material");
    body.materialName = text(row, "material_name");
    body.source = text(row, "source");
    body.own = text(row, "own");
    body.expression = text(row, "expression");
    body.linked = text(row, "linked");
    body.given = text(row, "given");
    body.givenName = text(row, "given_name");
    body.overridden = row.value(QStringLiteral("override")).toBool();
    targets.bodies.append(body);
  }
  return targets;
}

QStringList currentMaterialLines(const MaterialTargets& targets) {
  QVector<QPair<QString, int>> counts;
  for (const MaterialTargetBody& body : targets.bodies) {
    const QString name = body.material.isEmpty() ? noMaterial() : body.materialName;
    bool found = false;
    for (auto& [shown, count] : counts) {
      if (shown == name) {
        ++count;
        found = true;
      }
    }
    if (!found) {
      counts.append({name, 1});
    }
  }
  QStringList lines;
  for (const auto& [name, count] : std::as_const(counts)) {
    lines << (count == 1 ? MaterialTargetTexts::tr("%1 (1 body)").arg(name)
                        : MaterialTargetTexts::tr("%1 (%2 bodies)").arg(name).arg(count));
  }
  return lines;
}

MaterialReplacement replacedBy(const MaterialTargets& targets, const QString& material) {
  MaterialReplacement result;
  for (const MaterialTargetBody& body : targets.bodies) {
    if (!body.expression.isEmpty()) {
      ++result.bindings;
    } else if (body.material != material) {
      ++result.bodies;
    }
    if (!body.visible) {
      ++result.hidden;
    }
  }
  return result;
}

QString askAssignText(const MaterialTargets& targets) {
  if (targets.mixed) {
    return MaterialTargetTexts::tr("The bodies of this component are made of different materials.");
  }
  return MaterialTargetTexts::tr("A material binding drives bodies of this component.");
}

QString askAssignDetails(const MaterialTargets& targets, const QString& material, const QString& materialName) {
  const MaterialReplacement replaced = replacedBy(targets, material);
  const int all = static_cast<int>(targets.bodies.size());
  QStringList parts;
  parts << MaterialTargetTexts::tr("Now: %1.").arg(currentMaterialLines(targets).join(QStringLiteral(", ")));
  if (replaced.bodies > 0) {
    parts << (replaced.bodies == 1
                  ? MaterialTargetTexts::tr("Assigning %1 replaces the material of 1 of the %2 bodies.")
                        .arg(materialName)
                        .arg(all)
                  : MaterialTargetTexts::tr("Assigning %1 replaces the material of %2 of the %3 bodies.")
                        .arg(materialName)
                        .arg(replaced.bodies)
                        .arg(all));
  }
  if (replaced.bindings > 0) {
    parts << (replaced.bindings == 1 ? MaterialTargetTexts::tr("It removes 1 material binding.")
                                     : MaterialTargetTexts::tr("It removes %1 material bindings.").arg(replaced.bindings));
  }
  if (replaced.hidden > 0) {
    parts << MaterialTargetTexts::tr("Hidden bodies are assigned too.");
  }
  parts << MaterialTargetTexts::tr("Choose Bodies… lets you pick which bodies get it.");
  return parts.join(QLatin1Char('\n'));
}

QString askAssignTextForComponents(const MaterialTargets& targets) {
  if (targets.mixed) {
    return MaterialTargetTexts::tr("The bodies of the selected components are made of different materials.");
  }
  return MaterialTargetTexts::tr("A material binding drives bodies of the selected components.");
}

QString targetBodiesLine(const MaterialTargets& targets, const QHash<QString, QString>& componentNames, int limit) {
  QStringList named;
  int more = 0;
  for (const MaterialTargetBody& body : targets.bodies) {
    if (named.size() >= limit) {
      ++more;
      continue;
    }
    const QString component = componentNames.value(body.component, body.component);
    named << (component.isEmpty() ? body.name : MaterialTargetTexts::tr("%1 in %2").arg(body.name, component));
  }
  if (more > 0) {
    named << (more == 1 ? MaterialTargetTexts::tr("1 more") : MaterialTargetTexts::tr("%1 more").arg(more));
  }
  return MaterialTargetTexts::tr("Bodies: %1.").arg(named.join(QStringLiteral(", ")));
}

QStringList sourceMaterialNames(const MaterialTargets& targets) {
  QStringList names;
  for (const MaterialTargetBody& body : targets.bodies) {
    if (body.linked.isEmpty()) {
      continue;
    }
    const QString name = body.given.isEmpty() ? noMaterial() : body.givenName;
    if (!names.contains(name)) {
      names << name;
    }
  }
  return names;
}

void presetMaterialToolChoice(const QString& key) { pendingPreset() = key; }

QString takeMaterialToolPreset() {
  QString key = pendingPreset();
  pendingPreset().clear();
  return key;
}

} // namespace mitcad
