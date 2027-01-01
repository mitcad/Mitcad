// SPDX-License-Identifier: MIT
#include "LoftPanelExtras.hpp"

#include <QDebug>
#include <QJsonArray>
#include <QObject>
#include <QStringList>

#include "../browser/DocumentHost.hpp"
#include "CommandSupport.hpp"
#include "LoftEdit.hpp"

namespace mitcad::cmd {
namespace {

const QString kMatching = QStringLiteral("matching");
const QString kPoints = QStringLiteral("points");
const QString kTangentSections = QStringLiteral("tangent_sections");
const QString kSectionSketches = QStringLiteral("section_sketches");
const QString kConnectionLines = QStringLiteral("connection_lines");

// The section (its index in `sections`) whose picks hold `item`; -1 when
// none does.
int sectionOf(const SelectionItem& item, const QVector<Selection>& sections) {
  for (qsizetype i = 0; i < sections.size(); ++i) {
    if (sections.at(i).contains(item)) {
      return static_cast<int>(i);
    }
  }
  return -1;
}

} // namespace

InputDef loftMatchingInput(std::function<bool(const CommandState&)> shown) {
  return listInput(kMatching, QObject::tr("Matching Points"),
                   {selectionInput(kPoints, QObject::tr("Points"), kPointKinds, 1, 0)
                        .withTooltip(QObject::tr("A point on each section, in the sections' order: the points "
                                                 "meet along one line of the loft"))
                        .withOrdered()
                        // A match kept as saved gives way to points picked.
                        .withOnChange(replacingKept(kPoints, kMatching, nullptr))},
                   QObject::tr("Add Match"), QObject::tr("Match %1"), 0)
      .withTooltip(QObject::tr("Which points of the sections meet; for more points, use Point Along Path before you "
                               "start the loft"))
      .withCompleteRowsPreviewed()
      .withVisible(std::move(shown));
}

InputDef loftTangentSectionsInput(SelectFilter kinds, std::function<bool(const CommandState&)> shown) {
  return selectionInput(kTangentSections, QObject::tr("Tangent Sections"), kinds, 0, 0)
      .withTooltip(QObject::tr("Inner sections the loft runs through at right angles to their plane"))
      .withVisible(std::move(shown));
}

InputDef loftSectionSketchesInput(const QString& commandId) {
  const auto note = [](const CommandState& state) {
    InputNote shown;
    const QJsonArray sketches = state.object(kSectionSketches).value(QStringLiteral("sketches")).toArray();
    if (sketches.isEmpty()) {
      return shown;
    }
    shown.text = QObject::tr("Open a section's sketch without leaving the loft");
    for (const QJsonValue& sketch : sketches) {
      shown.actions << QObject::tr("Edit %1").arg(sketch.toObject().value(QStringLiteral("name")).toString());
    }
    return shown;
  };
  const auto open = [commandId](int action, const CommandState& state, const CommandContext& model) {
    const QJsonArray sketches = state.object(kSectionSketches).value(QStringLiteral("sketches")).toArray();
    if (action < 0 || action >= sketches.size()) {
      return;
    }
    const QString sketch = sketches.at(action).toObject().value(QStringLiteral("uid")).toString();
    auto* host = const_cast<DocumentHost*>(dynamic_cast<const DocumentHost*>(&model));
    if (host == nullptr || !host->editSketchFromCommand(commandId, sketch)) {
      qInfo().noquote() << QStringLiteral("Loft: the section sketch %1 was not opened").arg(sketch);
    }
  };
  return noteInput(kSectionSketches, note, open, QObject::tr("Section Sketches"))
      .withTooltip(QObject::tr("Edit a section's sketch; the panel comes back when the sketch is finished"))
      .withVisible([](const CommandState& state) {
        return !state.object(kSectionSketches).value(QStringLiteral("sketches")).toArray().isEmpty();
      });
}

void noteLoftSectionSketches(CommandState& state, const CommandContext& context) {
  QJsonArray sketches;
  QStringList seen;
  for (const SelectionItem& item : state.items(QStringLiteral("sections"))) {
    // A sketch's region or curves, of the active component's sketch (one
    // placed elsewhere opens in its own component's edit).
    const bool ofSketch = item.kind == SelectKind::Profile || item.kind == SelectKind::SketchCurve;
    if (!ofSketch || item.owner.isEmpty() || !item.occurrence.isEmpty() || seen.contains(item.owner)) {
      continue;
    }
    seen << item.owner;
    QString name;
    try {
      name = context.featureName(item.owner);
    } catch (const std::exception&) {
      name.clear();
    }
    if (name.isEmpty()) {
      continue;
    }
    sketches.append(QJsonObject{{QStringLiteral("uid"), item.owner}, {QStringLiteral("name"), name}});
  }
  const QJsonObject now{{QStringLiteral("sketches"), sketches}};
  if (now != state.object(kSectionSketches)) {
    state.setObject(kSectionSketches, now);
  }
}

bool addLoftMatching(QJsonObject& def, const CommandState& state, const QVector<Selection>& sections, bool shown,
                     bool tangent, Built& result) {
  QJsonArray matching;
  for (int i = 0; shown && i < state.rows(kMatching); ++i) {
    const Selection picks = state.row(kMatching, i).items(kPoints);
    // A match kept as saved while it stays alone in its row.
    const QJsonValue kept = keptAlone(picks);
    if (!kept.isUndefined()) {
      matching.append(kept);
      continue;
    }
    QJsonArray points;
    for (const SelectionItem& item : withoutKept(picks)) {
      points.append(item.reference());
    }
    if (!points.isEmpty()) {
      matching.append(QJsonObject{{kPoints, points}});
    }
  }
  if (!matching.isEmpty()) {
    def.insert(kMatching, matching);
  }
  // Tangent Sections by the sections they are, each inner one once.
  QJsonArray inner;
  QList<int> taken;
  const int last = static_cast<int>(sections.size()) - 1;
  const Selection none;
  for (const SelectionItem& item : tangent ? state.items(kTangentSections) : none) {
    const int index = sectionOf(item, sections);
    if (index <= 0 || index >= last) {
      result = Built::failure(QObject::tr("A tangent section is an inner section of the loft: pick a section "
                                          "between the first and the last."),
                              kTangentSections);
      return false;
    }
    if (!taken.contains(index)) {
      taken << index;
      inner.append(index);
    }
  }
  if (!inner.isEmpty()) {
    def.insert(QStringLiteral("inner_tangency"), inner);
  }
  return true;
}

void loadLoftMatching(const QJsonObject& feature, CommandState& state, const CommandContext& context,
                      const QVector<Selection>& sections) {
  const QJsonArray matching = feature.value(kMatching).toArray();
  state.setRows(kMatching, static_cast<int>(matching.size()));
  for (int i = 0; i < matching.size(); ++i) {
    const QJsonObject match = matching.at(i).toObject();
    Selection picks;
    bool shown = true;
    for (const QJsonValue& point : match.value(kPoints).toArray()) {
      if (!isShowable(point, context)) {
        shown = false;
        break;
      }
      picks.append(itemOf(point, context));
    }
    // Points given as coordinates stay the match as saved (mitcad#4669).
    if (!shown || picks.isEmpty()) {
      picks = {keptInputItem(match, QStringLiteral("match"))};
      qDebug().noquote() << QStringLiteral("Loft: match %1 kept as saved").arg(i + 1);
    }
    state.setItems(CommandState::rowKey(kMatching, i, kPoints), picks);
  }
  Selection tangent;
  for (const QJsonValue& index : feature.value(QStringLiteral("inner_tangency")).toArray()) {
    const int i = index.toInt(-1);
    if (i >= 0 && i < sections.size() && !sections.at(i).isEmpty()) {
      tangent.append(sections.at(i).first());
    }
  }
  state.setItems(kTangentSections, tangent);
  noteLoftSectionSketches(state, context);
}

void replaceKeptByPicks(CommandState& state, const QString& id, const QString& list) {
  const auto replace = [&state](const QString& key) {
    const Selection picks = state.items(key);
    const Selection picked = withoutKept(picks);
    if (!picked.isEmpty() && picked.size() != picks.size()) {
      state.setItems(key, picked);
      qDebug().noquote() << QStringLiteral("Loft: %1 kept as saved is replaced by the picks").arg(key);
    }
  };
  if (list.isEmpty()) {
    replace(id);
    return;
  }
  for (int i = 0; i < state.rows(list); ++i) {
    replace(CommandState::rowKey(list, i, id));
  }
}

std::function<void(CommandState&, const CommandContext&)>
replacingKept(const QString& id, const QString& list, std::function<void(CommandState&, const CommandContext&)> then) {
  return [id, list, then](CommandState& state, const CommandContext& model) {
    replaceKeptByPicks(state, id, list);
    if (then) {
      then(state, model);
    }
  };
}

bool takeLoftConnectionLines(QJsonObject& report, CommandState& state) {
  const QJsonObject lines{{QStringLiteral("lines"), report.value(QStringLiteral("preview_lines")).toArray()}};
  if (lines != state.object(kConnectionLines)) {
    state.setObject(kConnectionLines, lines);
    qDebug().noquote()
        << QStringLiteral("Loft: %1 connection lines").arg(lines.value(QStringLiteral("lines")).toArray().size());
  }
  return false;
}

std::vector<std::vector<gp_Pnt>> loftConnectionLines(const CommandState& state, const CommandContext&) {
  std::vector<std::vector<gp_Pnt>> lines;
  for (const QJsonValue& line : state.object(kConnectionLines).value(QStringLiteral("lines")).toArray()) {
    std::vector<gp_Pnt> points;
    for (const QJsonValue& value : line.toArray()) {
      const QJsonArray p = value.toArray();
      if (p.size() == 3) {
        points.emplace_back(p.at(0).toDouble(), p.at(1).toDouble(), p.at(2).toDouble());
      }
    }
    if (points.size() >= 2) {
      lines.push_back(std::move(points));
    }
  }
  return lines;
}

} // namespace mitcad::cmd
