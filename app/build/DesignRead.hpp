// SPDX-License-Identifier: MIT
#pragma once

// What the BUILD commands read of the whole design when one starts and
// after each part placed (mitcad#6088): the components, the BUILD parts and
// the junctions, each query asked once however many junctions there are.

#include <QHash>
#include <QJsonArray>
#include <QJsonObject>
#include <QPair>
#include <QString>
#include <QVector>

#include "../framework/Command.hpp"

namespace mitcad::build {

// The components' names by their uids, of a `components` answer.
QHash<QString, QString> componentNames(const QJsonObject& components);

// "L junction of Part1 and Part2", with ", connected" when it has
// connectors; a component without a name in `names` by its uid.
QString junctionText(const QJsonObject& junction, const QHash<QString, QString>& names);

struct DesignRead {
  // The `components` answer; empty when the model cannot say.
  QJsonObject components;
  // The `parts` of build_parts and the `junctions` of build_junctions.
  QJsonArray parts;
  QJsonArray junctions;
  // Each junction's id and text.
  QVector<QPair<QString, QString>> junctionChoices;
};
DesignRead readDesign(const CommandContext& context);

} // namespace mitcad::build
