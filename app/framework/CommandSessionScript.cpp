// SPDX-License-Identifier: MIT
// A command panel filled and read by an agent through live MCP (mitcad#265):
// the inputs go through the panel's own actions, as the user's typing,
// choosing and picking would.
#include "CommandSession.hpp"

#include <algorithm>
#include <cmath>

#include <QJsonArray>
#include <QJsonObject>
#include <QLineEdit>
#include <QSignalBlocker>
#include <QStringList>

#include "LengthUnits.hpp"

namespace mitcad {
namespace {

// A value input's quantity as a tutorial page compares it (mitcad#3862):
// "30 mm" (lengths in mm, whatever the design's unit), "45 deg", or a
// plain number; null while it does not evaluate.
QJsonValue tutorialQuantity(double value, ValueKind kind) {
  if (!std::isfinite(value)) {
    return QJsonValue();
  }
  constexpr int kDecimals = 6;
  constexpr double kPi = 3.14159265358979323846;
  switch (kind) {
  case ValueKind::Length:
    return plainDecimal(value, kDecimals) + QStringLiteral(" mm");
  case ValueKind::Angle:
    return plainDecimal(value * 180.0 / kPi, kDecimals) + QStringLiteral(" deg");
  case ValueKind::Unitless:
  case ValueKind::Ratio:
    break;
  }
  return value;
}

QString typeName(InputDef::Type type) {
  switch (type) {
  case InputDef::Type::Selection:
    return QStringLiteral("selection");
  case InputDef::Type::Value:
    return QStringLiteral("value");
  case InputDef::Type::Choice:
    return QStringLiteral("choice");
  case InputDef::Type::Check:
    return QStringLiteral("check");
  case InputDef::Type::Flip:
    return QStringLiteral("flip");
  case InputDef::Type::Text:
    return QStringLiteral("text");
  case InputDef::Type::CutTargets:
    return QStringLiteral("cut_targets");
  case InputDef::Type::List:
    return QStringLiteral("list");
  case InputDef::Type::Note:
    return QStringLiteral("note");
  }
  return QStringLiteral("value");
}

} // namespace

bool CommandSession::scriptInputs(const QJsonObject& inputs, const ItemReader& read, QString& error) {
  if (m_done || m_presenter == nullptr) {
    error = tr("%1 has ended").arg(m_def.name);
    return false;
  }
  // The user's press of the third button never takes what an agent fills in
  // (mitcad#7113).
  noteAgentChange();
  for (auto it = inputs.constBegin(); it != inputs.constEnd(); ++it) {
    const QString& key = it.key();
    const QJsonValue value = it.value();
    const auto slot = slotOf(key);
    if (!slot) {
      QStringList keys;
      for (const Slot& shown : slotsOf(true)) {
        keys << shown.key;
      }
      error = tr("%1 has no input %2 (its inputs: %3)").arg(m_def.name, key, keys.join(QStringLiteral(", ")));
      return false;
    }
    if (!m_presenter->inputEnabled(key)) {
      error = tr("%1: the input %2 is not available now").arg(m_def.name, key);
      return false;
    }
    // The actions as the panel set them (setPresenter).
    const CommandPresenter::Actions& actions = m_presenter->actions();
    const InputDef& input = *slot->def;
    switch (input.type) {
    case InputDef::Type::Value:
    case InputDef::Type::Text: {
      if (!value.isString() && !value.isDouble()) {
        error = tr("%1: %2 takes a number or a text").arg(m_def.name, key);
        return false;
      }
      const QString text = value.isDouble() ? QString::number(value.toDouble(), 'g', 15) : value.toString();
      // The Qt panel's field shows it (the AppKit form follows the state).
      if (m_panel) {
        if (auto* field = m_panel->findChild<QLineEdit*>(QStringLiteral("input_") + key)) {
          const QSignalBlocker block(field);
          field->setText(text);
        }
      }
      if (!actions.textEdited) {
        error = tr("%1: %2 cannot be typed into").arg(m_def.name, key);
        return false;
      }
      actions.textEdited(key, text);
      if (actions.valueCommitted) {
        actions.valueCommitted(key);
      }
      break;
    }
    case InputDef::Type::Choice: {
      const QString chosen = value.toString();
      QStringList offered;
      bool known = false;
      for (const auto& option : input.choicesIn(scopeOf(*slot))) {
        if (isChoiceSeparator(option.first)) {
          continue; // a line between the options, no choice (mitcad#828)
        }
        offered << option.first;
        known = known || option.first == chosen;
      }
      if (!value.isString() || !known) {
        error = tr("%1: %2 takes one of %3").arg(m_def.name, key, offered.join(QStringLiteral(", ")));
        return false;
      }
      if (actions.choiceChanged) {
        actions.choiceChanged(key, chosen);
      }
      break;
    }
    case InputDef::Type::Check:
    case InputDef::Type::Flip:
      if (!value.isBool()) {
        error = tr("%1: %2 takes true or false").arg(m_def.name, key);
        return false;
      }
      if (actions.checkChanged) {
        actions.checkChanged(key, value.toBool());
      }
      break;
    case InputDef::Type::CutTargets:
      if (!value.isObject()) {
        error = tr("%1: %2 takes an object").arg(m_def.name, key);
        return false;
      }
      if (actions.objectChanged) {
        actions.objectChanged(key, value.toObject());
      }
      break;
    case InputDef::Type::Selection: {
      if (!value.isArray()) {
        error = tr("%1: %2 takes an array of entities").arg(m_def.name, key);
        return false;
      }
      Selection items;
      for (const QJsonValue& entry : value.toArray()) {
        QString problem;
        const std::optional<SelectionItem> item = read(entry, problem);
        if (!item) {
          error = tr("%1: %2: %3").arg(m_def.name, key, problem);
          return false;
        }
        if (!input.acceptsIn(*item, m_state)) {
          // In words, and the item as agents name it (this answers MCP).
          error = tr("%1: %2 does not take %3").arg(m_def.name, input.label, m_host.itemText(*item)) +
                  QStringLiteral(" (%1)").arg(item->logDescription());
          return false;
        }
        const SelectionItem taken = input.takenIn(*item, m_state, m_host);
        if (input.wholeThings && !taken.isValid()) { // mitcad#7845
          error = tr("%1: %2").arg(m_def.name, input.wholeThings->none(*item, m_host));
          return false;
        }
        items.append(taken);
      }
      // One item in an edit where a new feature takes several (mitcad#2670).
      const int max = input.maxWhen(isEditing());
      if (max > 0 && items.size() > max) {
        error = tr("%1: %2 takes at most %3").arg(m_def.name, input.label).arg(max);
        return false;
      }
      m_state.setItems(key, uniqueProfiles(items, resolver()));
      activate(key);
      selectionChanged(key);
      break;
    }
    case InputDef::Type::List:
      error = tr("%1: %2 is a list: give its rows' inputs by their keys (%2.0.<input>); rows are added in the "
                 "application")
                  .arg(m_def.name, key);
      return false;
    case InputDef::Type::Note:
      error = tr("%1: %2 is a note: it takes no value").arg(m_def.name, key);
      return false;
    }
  }
  m_presenter->refresh(m_state);
  return true;
}

bool CommandSession::scriptBusy() const {
  // A value waiting for the model to take it (numericInputAction) too: its
  // preview follows its drain (mitcad#2189).
  return !m_done && (m_previewTimer.isActive() || m_asyncPending || m_commitRequested || m_committing ||
                     m_cancelRequested || m_host.modelBusy() || !m_pendingNumbers.isEmpty() ||
                     !m_inspectionWaits.isEmpty());
}

QJsonObject CommandSession::scriptState() {
  QJsonObject inputs;
  for (const Slot& slot : slotsOf(true)) {
    const InputDef& input = *slot.def;
    QJsonObject entry{{QStringLiteral("label"), input.label}, {QStringLiteral("type"), typeName(input.type)}};
    if (input.privateFromAgents) {
      // That it is there, as ui_dialog's read says it (mitcad#6274).
      entry.insert(QStringLiteral("withheld"), true);
      entry.insert(QStringLiteral("note"), QStringLiteral("Not shown to AI assistants"));
      inputs.insert(slot.key, entry);
      continue;
    }
    switch (input.type) {
    case InputDef::Type::Value: {
      entry.insert(QStringLiteral("text"), m_state.text(slot.key));
      entry.insert(QStringLiteral("expression"), m_state.expression(slot.key));
      const double number = m_state.value(slot.key);
      entry.insert(QStringLiteral("value"), std::isfinite(number) ? QJsonValue(number) : QJsonValue());
      break;
    }
    case InputDef::Type::Text:
      entry.insert(QStringLiteral("text"), m_state.text(slot.key));
      break;
    case InputDef::Type::Choice:
      entry.insert(QStringLiteral("choice"), m_state.choice(slot.key));
      break;
    case InputDef::Type::Check:
    case InputDef::Type::Flip:
      entry.insert(QStringLiteral("checked"), m_state.checked(slot.key));
      break;
    case InputDef::Type::CutTargets:
      entry.insert(QStringLiteral("object"), m_state.object(slot.key));
      break;
    case InputDef::Type::Selection: {
      QJsonArray items;
      for (const SelectionItem& item : m_state.items(slot.key)) {
        items.append(item.logDescription());
      }
      entry.insert(QStringLiteral("items"), items);
      entry.insert(QStringLiteral("active"), slot.key == m_active);
      break;
    }
    case InputDef::Type::List:
      entry.insert(QStringLiteral("rows"), m_state.rows(slot.key));
      break;
    case InputDef::Type::Note:
      entry.insert(QStringLiteral("text"), input.noteFor ? input.noteFor(m_state).text : QString());
      break;
    }
    inputs.insert(slot.key, entry);
  }
  QString message;
  bool error = false;
  const bool ready = previewReady(message, error);
  QJsonObject answer{{QStringLiteral("id"), m_def.id},
                    {QStringLiteral("name"), m_def.name},
                    {QStringLiteral("editing"), m_editUid.isEmpty() ? QJsonValue() : QJsonValue(m_editUid)},
                    {QStringLiteral("inputs"), inputs},
                    {QStringLiteral("ready"), ready},
                    {QStringLiteral("preview_ok"), m_previewOk},
                    {QStringLiteral("preview_failed"), m_failed},
                    {QStringLiteral("busy"), scriptBusy()}};
  if (!ready) {
    answer.insert(QStringLiteral("message"), message);
    answer.insert(QStringLiteral("message_is_error"), error);
  }
  const QJsonValue warnings = m_shownReport.value(QStringLiteral("warnings"));
  if (warnings.isArray() && !warnings.toArray().isEmpty()) {
    answer.insert(QStringLiteral("preview_warnings"), warnings);
  }
  if (!m_activationOffer.isEmpty()) {
    // The component to activate for the picks (mitcad#1634): an agent's
    // pick never activates it by itself.
    answer.insert(QStringLiteral("activate"), m_activationOffer);
  }
  if (m_presenter != nullptr) {
    answer.insert(QStringLiteral("panel"), m_presenter->shownState());
  }
  return answer;
}

QJsonObject CommandSession::tutorialState() const {
  // The inputs scriptState lists, of what the panel shows now (Extrude's
  // Distance not while its Extent is All), reduced to what a lesson
  // compares: no typed text, expression, pick's name, file or path.
  QJsonObject inputs;
  for (const Slot& slot : slotsOf(true)) {
    const InputDef& input = *slot.def;
    switch (input.type) {
    case InputDef::Type::Value:
      inputs.insert(slot.key, tutorialQuantity(m_state.value(slot.key), input.valueKind));
      break;
    case InputDef::Type::Choice: {
      // Only the command's own choices (Operation's cut, Extent's
      // through_all); a list made from the design or from files (a
      // parameter's, a component's, a material's name) is left out.
      const QString chosen = m_state.choice(slot.key);
      const bool own = std::any_of(input.choices.cbegin(), input.choices.cend(), [&chosen](const auto& option) {
        return option.first == chosen && !isChoiceSeparator(option.first);
      });
      if (own && !chosen.isEmpty()) {
        inputs.insert(slot.key, chosen);
      }
      break;
    }
    case InputDef::Type::Check:
    case InputDef::Type::Flip:
      inputs.insert(slot.key, m_state.checked(slot.key));
      break;
    case InputDef::Type::Selection:
      inputs.insert(slot.key, static_cast<int>(m_state.items(slot.key).size()));
      break;
    case InputDef::Type::Text:
    case InputDef::Type::CutTargets:
    case InputDef::Type::List:
    case InputDef::Type::Note:
      break;
    }
  }
  return {{QStringLiteral("command"), m_def.id}, {QStringLiteral("inputs"), inputs}};
}

bool CommandSession::restoreInputs(const QHash<QString, QString>& choices,
                                   const QHash<QString, Selection>& selections) {
  if (m_done || m_presenter == nullptr) {
    return false;
  }
  const CommandPresenter::Actions& actions = m_presenter->actions();
  for (auto it = choices.constBegin(); it != choices.constEnd(); ++it) {
    const auto slot = slotOf(it.key());
    if (slot && slot->def->type == InputDef::Type::Choice && m_state.choice(it.key()) != it.value() &&
        actions.choiceChanged) {
      actions.choiceChanged(it.key(), it.value());
    }
  }
  QString last;
  for (const Slot& slot : slotsOf(false)) {
    if (slot.def->type != InputDef::Type::Selection) {
      continue;
    }
    const Selection items = selections.value(slot.key);
    if (!items.isEmpty() && isShown(slot) && !slot.def->standingReference) {
      last = slot.key;
    }
    // The same items where they were clicked: a point on a face is where
    // its click hit it (mitcad#4114: Measure's Points on Faces), which the
    // items' == leaves out.
    const Selection& now = m_state.items(slot.key);
    const bool sameClicks = std::equal(items.cbegin(), items.cend(), now.cbegin(), now.cend(),
                                       [](const SelectionItem& a, const SelectionItem& b) { return a.at == b.at; });
    if (items == now && sameClicks) {
      continue;
    }
    m_state.setItems(slot.key, items);
    selectionChanged(slot.key);
  }
  // A pick's reaction may have set a choice back while only some of the
  // row's picks were in (Measure's Main Distance, mitcad#5597: Selection 1
  // restored beside the old Selection 2 may offer no Maximum): the row's
  // choices again, now that all its picks are in.
  for (auto it = choices.constBegin(); it != choices.constEnd(); ++it) {
    const auto slot = slotOf(it.key());
    if (slot && slot->def->type == InputDef::Type::Choice && m_state.choice(it.key()) != it.value() &&
        actions.choiceChanged) {
      actions.choiceChanged(it.key(), it.value());
    }
  }
  if (!last.isEmpty()) {
    activate(last);
  }
  m_presenter->refresh(m_state);
  return true;
}

} // namespace mitcad
