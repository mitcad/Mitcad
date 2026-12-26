// SPDX-License-Identifier: MIT
#include "CamHoles.hpp"

#include <algorithm>
#include <cmath>
#include <utility>
#include <vector>

#include <QCoreApplication>
#include <QJsonArray>
#include <QStringList>

#include "../framework/UserText.hpp"
#include "CamMessages.hpp"

namespace mitcad::cam {
namespace {

QString tr(const char* text) { return QCoreApplication::translate("mitcad::cam", text); }

} // namespace

QString holeSelectionWords(const QJsonObject& answer, const std::function<QString(double)>& length,
                           const QString& unit) {
  const QJsonObject drilled = answer.value(QStringLiteral("drilled")).toObject();
  if (drilled.contains(QStringLiteral("error"))) {
    return camMessage(userText(drilled.value(QStringLiteral("error")).toString()), unit);
  }
  const QJsonArray holes = answer.value(QStringLiteral("holes")).toArray();
  const QJsonArray picked = drilled.value(QStringLiteral("picked")).toArray();
  const QJsonArray added = drilled.value(QStringLiteral("added")).toArray();
  // The sizes drilled, each once, smallest first: the diameter, and the
  // thread of a tapped hole (H1c), "Ø5 (M6x1 - 6H)".
  std::vector<std::pair<double, QString>> diameters;
  for (const QJsonArray& ids : {picked, added}) {
    for (const auto& id : ids) {
      const QJsonObject hole = holes.at(id.toInt()).toObject();
      const double d = hole.value(QStringLiteral("diameter")).toDouble();
      const QString thread =
          hole.value(QStringLiteral("thread")).toObject().value(QStringLiteral("designation")).toString();
      if (std::none_of(diameters.begin(), diameters.end(), [d, &thread](const auto& e) {
            return std::abs(e.first - d) < 1e-3 && e.second == thread;
          })) {
        diameters.emplace_back(d, thread);
      }
    }
  }
  std::sort(diameters.begin(), diameters.end());
  QStringList sizes;
  for (const auto& [d, thread] : diameters) {
    const QString size = QStringLiteral("Ø%1").arg(length(d));
    sizes << (thread.isEmpty() ? size : QStringLiteral("%1 (%2)").arg(size, thread));
  }
  QString list = sizes.join(QStringLiteral(", "));
  if (sizes.size() > 1) {
    list = QStringList(sizes.mid(0, sizes.size() - 1)).join(QStringLiteral(", ")) + tr(" and ") + sizes.last();
  }
  const int total = int(picked.size() + added.size());
  if (total == 0) {
    return tr("No holes found");
  }
  if (added.isEmpty()) {
    return tr("No more holes found: %1 picked, %2").arg(picked.size()).arg(list);
  }
  const QString count = total == 1 ? tr("1 hole") : tr("%1 holes").arg(total);
  if (picked.isEmpty()) {
    return tr("%1 found: %2").arg(count, list);
  }
  return tr("%1: %2 picked, %3 found, %4").arg(count).arg(picked.size()).arg(added.size()).arg(list);
}

std::vector<HoleMark> holeMarks(const QJsonObject& answer) {
  const QJsonObject drilled = answer.value(QStringLiteral("drilled")).toObject();
  std::vector<int> drilledIds;
  for (const char* key : {"picked", "added"}) {
    for (const auto& id : drilled.value(QLatin1String(key)).toArray()) {
      drilledIds.push_back(id.toInt());
    }
  }
  // Each hole's group, by the groups' order.
  std::vector<std::pair<int, int>> groupOf;
  const QJsonArray groups = answer.value(QStringLiteral("groups")).toArray();
  for (int g = 0; g < groups.size(); ++g) {
    for (const auto& id : groups.at(g).toObject().value(QStringLiteral("holes")).toArray()) {
      groupOf.emplace_back(id.toInt(), g);
    }
  }
  std::vector<HoleMark> marks;
  const QJsonArray holes = answer.value(QStringLiteral("holes")).toArray();
  for (int i = 0; i < holes.size(); ++i) {
    const QJsonObject hole = holes.at(i).toObject();
    const int id = hole.value(QStringLiteral("id")).toInt(i);
    if (hole.value(QStringLiteral("kind")).toString() == QStringLiteral("boss") ||
        hole.value(QStringLiteral("open")) == QJsonValue(false)) {
      continue;
    }
    const QJsonArray center = hole.value(QStringLiteral("center")).toArray();
    if (center.size() != 2) {
      continue;
    }
    double diameter = hole.value(QStringLiteral("diameter")).toDouble();
    for (const auto& step : hole.value(QStringLiteral("steps")).toArray()) {
      diameter = std::max(diameter, step.toObject().value(QStringLiteral("diameter")).toDouble());
    }
    if (!(diameter > 0)) {
      continue;
    }
    HoleMark mark;
    mark.x = center.at(0).toDouble();
    mark.y = center.at(1).toDouble();
    mark.z = hole.value(QStringLiteral("top")).toDouble();
    mark.radius = diameter / 2.0;
    for (const auto& [hid, g] : groupOf) {
      if (hid == id) {
        mark.group = g;
        break;
      }
    }
    mark.drilled = std::find(drilledIds.begin(), drilledIds.end(), id) != drilledIds.end();
    marks.push_back(mark);
  }
  return marks;
}

} // namespace mitcad::cam
