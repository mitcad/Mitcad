// SPDX-License-Identifier: MIT
#include "LoftEnds.hpp"

namespace mitcad::cmd {
namespace {

// The state's object holding an end as the edited loft had it.
QString keptKey(const QString& endKey) { return endKey + QStringLiteral("_kept"); }

// The keys the panel writes from its own inputs (addLoftEnds).
bool panelWrites(const QString& key) {
  return key == QStringLiteral("type") || key == QStringLiteral("weight") || key == QStringLiteral("angle") ||
         key == QStringLiteral("face");
}

} // namespace

void keepLoftEnd(CommandState& state, const QString& endKey, const QJsonObject& end) {
  state.setObject(keptKey(endKey), end);
}

void addKeptLoftEnd(QJsonObject& end, const CommandState& state, const QString& endKey) {
  const QJsonObject kept = state.object(keptKey(endKey));
  const QString type = end.value(QStringLiteral("type")).toString();
  if (kept.isEmpty() || type.isEmpty() || kept.value(QStringLiteral("type")).toString() != type) {
    return;
  }
  for (auto it = kept.constBegin(); it != kept.constEnd(); ++it) {
    if (!panelWrites(it.key()) && !end.contains(it.key())) {
      end.insert(it.key(), it.value());
    }
  }
}

const QVector<QPair<QString, QString>>& loftEndChoices(const CommandState& state, bool last) {
  using Choices = QVector<QPair<QString, QString>>;
  static const QString perpendicular = QStringLiteral("perpendicular");
  static const Choices profileEnds = {{QStringLiteral("free"), QStringLiteral("Free")},
                                      {QStringLiteral("direction"), QStringLiteral("Direction")},
                                      {perpendicular, QStringLiteral("Perpendicular to Face")}};
  static const Choices faceEnds = {{QStringLiteral("free"), QStringLiteral("Free")},
                                   {QStringLiteral("tangent"), QStringLiteral("Tangent")},
                                   {QStringLiteral("smooth"), QStringLiteral("Smooth")},
                                   {perpendicular, QStringLiteral("Perpendicular to Face")}};
  static const Choices pointEnds = {{QStringLiteral("point_sharp"), QStringLiteral("Point Sharp")},
                                    {QStringLiteral("point_tangent"), QStringLiteral("Point Tangent")}};
  // A chain of a body's edges (Surface Loft's): the model's
  // EndCondition::fits takes Free, Tangent (continuing a face across the
  // edges: Tangent to Face, mitcad#4438) and Perpendicular to Face there.
  static const Choices edgeEnds = {{QStringLiteral("free"), QStringLiteral("Free")},
                                   {QStringLiteral("tangent"), QStringLiteral("Tangent to Face")},
                                   {perpendicular, QStringLiteral("Perpendicular to Face")}};
  const Selection& sections = state.items(QStringLiteral("sections"));
  if (sections.isEmpty()) {
    return profileEnds;
  }
  const SelectionItem& section = last ? sections.last() : sections.first();
  switch (section.kind) {
  case SelectKind::Profile:
  case SelectKind::SketchCurve: // Surface Loft's (mitcad#2345)
    return profileEnds;
  case SelectKind::Face:
    return faceEnds;
  case SelectKind::Edge:
    return edgeEnds;
  default:
    return pointEnds;
  }
}

bool loftEndTakesFace(const CommandState& state, bool last, const QString& condition) {
  if (condition == QStringLiteral("perpendicular")) {
    return true;
  }
  if (condition != QStringLiteral("tangent")) {
    return false;
  }
  const Selection& sections = state.items(QStringLiteral("sections"));
  return !sections.isEmpty() && (last ? sections.last() : sections.first()).kind == SelectKind::Edge;
}

void settleLoftEnds(CommandState& state) {
  const QString free = QStringLiteral("free");
  for (const bool last : {false, true}) {
    const QString key = last ? QStringLiteral("end_condition") : QStringLiteral("start_condition");
    const QString chosen = state.choice(key);
    const auto& choices = loftEndChoices(state, last);
    bool takesFree = false;
    bool takesChosen = false;
    for (const auto& choice : choices) {
      takesFree = takesFree || choice.first == free;
      takesChosen = takesChosen || choice.first == chosen;
    }
    if (takesChosen || choices.isEmpty()) {
      continue;
    }
    // A point has no Free: its first condition, Point Sharp, which the
    // definition leaves out as it does Free (mitcad#4290).
    state.setChoice(key, takesFree ? free : choices.first().first);
  }
}

} // namespace mitcad::cmd
