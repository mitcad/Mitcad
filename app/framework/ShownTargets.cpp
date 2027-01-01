// SPDX-License-Identifier: MIT
#include "ShownTargets.hpp"

#include <algorithm>

#include <QSet>

namespace mitcad {
namespace {

const QString kShownTargets = QStringLiteral("shown_targets"); // the state's object
const QString kShown = QStringLiteral("shown");
const QString kHidden = QStringLiteral("hidden");
const QString kRoot = QStringLiteral("C0");

// Whether an occurrence of the `components` query's tree places `component`.
bool placedIn(const QJsonArray& occurrences, const QString& component) {
  return std::any_of(occurrences.begin(), occurrences.end(), [&component](const QJsonValue& value) {
    const QJsonObject occurrence = value.toObject();
    return occurrence.value(QStringLiteral("component")).toString() == component ||
           placedIn(occurrence.value(QStringLiteral("children")).toArray(), component);
  });
}

} // namespace

QJsonObject shownTargets(const QJsonObject& components, const QJsonArray& bodies, const QJsonArray& instances) {
  const QString active = components.value(QStringLiteral("active")).toString(kRoot);
  if (active != kRoot && !placedIn(components.value(QStringLiteral("occurrences")).toArray(), active)) {
    return {};
  }
  QSet<QString> seen;
  for (const QJsonValue& value : instances) {
    const QJsonObject instance = value.toObject();
    // A machined occurrence's piece stands for its component's body
    // (mitcad#2131).
    const QString source = instance.value(QStringLiteral("machined_from")).toString();
    seen.insert(source.isEmpty() ? instance.value(QStringLiteral("body")).toString() : source);
  }
  QJsonArray shown;
  QJsonArray hidden;
  for (const QJsonValue& value : bodies) {
    const QJsonObject body = value.toObject();
    if (body.value(QStringLiteral("component")).toString(kRoot) != active ||
        body.value(QStringLiteral("mesh")).toBool()) {
      continue;
    }
    const QString uid = body.value(QStringLiteral("uid")).toString();
    (seen.contains(uid) ? shown : hidden).append(uid);
  }
  return {{kShown, shown}, {kHidden, hidden}};
}

bool takeShownTargets(CommandState& state, const CommandDef& def, const CommandContext& model) {
  bool operation = false;
  bool targets = false;
  for (const InputDef& input : def.inputs) {
    operation = operation || (input.type == InputDef::Type::Choice && input.id == QStringLiteral("operation"));
    targets = targets || (input.targetScope && input.id == QStringLiteral("objects"));
  }
  if (!operation || !targets) {
    return false;
  }
  const QJsonArray instances =
      model.query({{QStringLiteral("query"), QStringLiteral("instances")}, {QStringLiteral("shown"), true}}).toArray();
  const QJsonObject taken = shownTargets(model.queryObject({{QStringLiteral("query"), QStringLiteral("components")}}),
                                         model.queryArray(QStringLiteral("bodies")), instances);
  if (taken == state.object(kShownTargets)) {
    return false;
  }
  state.setObject(kShownTargets, taken);
  return true;
}

bool hiddenTargetsLeftOut(const CommandState& state) {
  const QString operation = state.choice(QStringLiteral("operation"));
  return (operation == QStringLiteral("join") || operation == QStringLiteral("intersect")) &&
         state.items(QStringLiteral("objects")).isEmpty() &&
         !state.object(kShownTargets).value(kHidden).toArray().isEmpty();
}

QJsonArray shownParticipants(const CommandState& state, const QJsonArray& used) {
  QJsonArray participants;
  for (const QJsonValue& uid : state.object(kShownTargets).value(kShown).toArray()) {
    if (!used.contains(uid)) {
      participants.append(uid);
    }
  }
  return participants;
}

QStringList hiddenTargets(const CommandState& state) {
  QStringList uids;
  for (const QJsonValue& uid : state.object(kShownTargets).value(kHidden).toArray()) {
    uids << uid.toString();
  }
  return uids;
}

} // namespace mitcad
