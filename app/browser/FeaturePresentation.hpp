// SPDX-License-Identifier: MIT
#pragma once

#include <exception>

#include "DocumentSnapshot.hpp"
#include "../framework/CommandRegistry.hpp"

namespace mitcad {

// The same command labels and loaded dimension texts as the feature editor.
// No references or internal ids are copied into the user-facing summary.
inline QString featurePresentation(const DocumentSnapshot::Feature& feature,
                                   const DocumentSnapshot& snapshot, const CommandContext& model,
                                   const CommandRegistry& registry, QString* heading = nullptr) {
  QString kind = feature.type;
  kind.replace(QLatin1Char('_'), QLatin1Char(' '));
  if (!kind.isEmpty()) kind[0] = kind[0].toUpper();
  QStringList dimensions;
  // The key value's line (mitcad#1235), before the sizes; not counted in
  // their three places.
  QString key;
  // A planar sketch is edited in sketch mode, not by a command's panel: no
  // panel loads its values, and its whole definition (a dense drawing's
  // 50 192 entities) is not read for its summary (mitcad#5910). Read again
  // should a command come to edit sketches.
  const bool noPanel =
      feature.type == QLatin1String("sketch") &&
      registry.editorOf(QJsonObject{{QStringLiteral("type"), feature.type}, {QStringLiteral("uid"), feature.uid}}) ==
          nullptr;
  try {
    // A sketch has no editor here (mitcad#5910): nothing is read for it. Any other
    // feature's definition is read, brief: a sketch that does have an editor
    // without what it draws (mitcad#5495), which no editor here loads (a dense
    // drawing's tens of thousands of items were written out and read again for
    // each card and tooltip), and an imported body without its stored geometry
    // (mitcad#8062).
    QJsonObject definition = noPanel ? QJsonObject()
                                     : model.queryObject({{QStringLiteral("query"), QStringLiteral("feature")},
                                                          {QStringLiteral("uid"), feature.uid},
                                                          {QStringLiteral("brief"), true}})
                                           .value(QStringLiteral("def"))
                                           .toObject();
    // With its uid, for a command that edits the features it made
    // (CommandDef::editsMade, mitcad#4533).
    definition.insert(QStringLiteral("uid"), feature.uid);
    const CommandDef* editor = registry.editorOf(definition);
    if (editor != nullptr && editor->loadForHover) {
      kind = editor->name;
      CommandState state;
      for (const InputDef& input : editor->inputs) {
        state.setChoice(input.id, input.defaultChoice);
        state.setChecked(input.id, input.defaultChecked);
        state.setText(input.id, input.defaultText);
      }
      definition.insert(QStringLiteral("uid"), feature.uid);
      // (Its own load where `load` would change state a running panel
      // keeps, mitcad#1971.)
      (editor->hoverLoad ? editor->hoverLoad : editor->load)(definition, state, model);
      if (editor->keyText) key = editor->keyText(state, model).trimmed();
      if (key.isEmpty()) {
        QStringList keys;
        for (const QString& id : editor->keyInputs) {
          for (const InputDef& input : editor->inputs) {
            if (input.id != id || input.type != InputDef::Type::Choice || (input.visible && !input.visible(state))) {
              continue;
            }
            const QString chosen = state.choice(id);
            for (const auto& option : input.choicesIn(state)) {
              if (option.first == chosen) keys << QStringLiteral("%1: %2").arg(input.labelIn(state), option.second);
            }
          }
        }
        key = keys.join(QStringLiteral("; "));
      }
      // A value input's text as "Label: value"; false once three are shown.
      const auto add = [&dimensions](const InputDef& input, const CommandState& in) {
        if (input.type != InputDef::Type::Value || input.id.startsWith(QStringLiteral("at_")) ||
            (input.visible && !input.visible(in))) return true;
        const QString value = in.text(input.id).trimmed();
        if (!value.isEmpty()) dimensions << QStringLiteral("%1: %2").arg(input.labelIn(in), value).toHtmlEscaped();
        return dimensions.size() < 3;
      };
      bool room = true;
      for (const InputDef& input : editor->inputs) {
        if (!room) break;
        if (input.type != InputDef::Type::List) {
          room = add(input, state);
          continue;
        }
        // The sizes of a list's rows too: a Fillet's radius, a Chamfer's
        // distances are in its edge sets (mitcad#957).
        if (input.visible && !input.visible(state)) continue;
        for (int r = 0; room && r < state.rows(input.id); ++r) {
          const CommandState row = state.row(input.id, r);
          for (const InputDef& child : input.children) {
            room = add(child, row);
            if (!room) break;
          }
        }
      }
    }
  } catch (const std::exception&) {
    // The kind, name and state remain useful when a definition cannot load.
  }
  // A Fillet's or a Chamfer's picked edges, as many as its build kept
  // (mitcad#957: `feature_inputs` reads them, computing nothing).
  if (feature.type == QLatin1String("fillet") || feature.type == QLatin1String("chamfer")) {
    try {
      const qsizetype edges = model.queryObject({{QStringLiteral("query"), QStringLiteral("feature_inputs")},
                                                 {QStringLiteral("uid"), feature.uid}})
                                  .value(QStringLiteral("edges"))
                                  .toArray()
                                  .size();
      // Spelled out: without a translation loaded, "%n edge(s)" would show
      // as written ("4 edge(s)").
      if (edges > 0) {
        dimensions.prepend((edges == 1 ? QObject::tr("1 edge")
                                       : QObject::tr("%1 edges").arg(static_cast<int>(edges)))
                               .toHtmlEscaped());
      }
    } catch (const std::exception&) {
      // No count when the inputs cannot be read.
    }
  }
  // A mount frame's joint origin by the frame's name in words (mitcad#7050).
  const QString name = feature.shownName();
  if (heading) *heading = QStringLiteral("%1: %2").arg(kind, name);
  QString result = QStringLiteral("<b>%1: %2</b><br>%3")
                       .arg(kind.toHtmlEscaped(), name.toHtmlEscaped(),
                            QObject::tr("Component: %1").arg(snapshot.componentName(feature.component)).toHtmlEscaped());
  if (!key.isEmpty()) result += QStringLiteral("<br>%1").arg(key.toHtmlEscaped());
  if (!dimensions.isEmpty()) result += QStringLiteral("<br>%1").arg(dimensions.join(QStringLiteral("; ")));
  return result;
}

} // namespace mitcad
