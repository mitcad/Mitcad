// SPDX-License-Identifier: MIT
#include "EditedRows.hpp"

#include <algorithm>
#include <cmath>
#include <exception>
#include <limits>
#include <utility>
#include <vector>

#include <QChar>
#include <QJsonObject>
#include <QRegularExpression>

#include "Numbers.hpp"
#include "ParameterEdits.hpp"

namespace mitcad {

namespace {

// How far a mark stands off its place (Place::away), in pixels: its dot,
// 9 px or a little more in radius, clear of the edge there.
constexpr double kMarkStandOff = 30.0;
// And how much further each longer line reaches (Place::line): past a dot of
// three characters.
constexpr double kMarkLine = 34.0;

// "name = value" (mitcad#231) apart; no name for a plain value.
std::pair<QString, QString> namedValue(const QString& text) {
  static const QRegularExpression named(QStringLiteral(R"(^(\w+)\s*=(?!=)\s*(.*)$)"),
                                        QRegularExpression::UseUnicodePropertiesOption);
  const QRegularExpressionMatch match = named.match(text.trimmed());
  if (!match.hasMatch()) {
    return {QString(), text.trimmed()};
  }
  return {match.captured(1), match.captured(2).trimmed()};
}

} // namespace

EditedRows::EditedRows(const QString& list, const QString& rowName, const QVector<InputDef>& inputs,
                       const QStringList& more, Names names)
    : m_list(list), m_rowName(rowName), m_names(std::move(names)), m_inputs(inputs) {
  for (const InputDef& input : inputs) {
    m_keys.insert(input.id);
    if (input.type == InputDef::Type::List) {
      m_lists.insert(input.id);
    }
  }
  for (const QString& key : more) {
    if (key.endsWith(QLatin1Char('*'))) {
      m_prefixes << key.chopped(1);
    } else {
      m_keys.insert(key);
    }
  }
}

QString EditedRows::nameOf(const CommandState& state, int row) const {
  return m_names && row >= 0 && row < count(state) ? m_names(at(state, row)) : QString();
}

bool EditedRows::takes(const QString& key) const {
  if (m_keys.contains(key) || std::any_of(m_prefixes.cbegin(), m_prefixes.cend(),
                                          [&key](const QString& prefix) { return key.startsWith(prefix); })) {
    return true;
  }
  const qsizetype dot = key.indexOf(QLatin1Char('.'));
  return dot > 0 && m_lists.contains(key.left(dot)); // "<list>.<row>.<input>"
}

QVector<EditedRows::Value> EditedRows::valuesOf(const CommandState& state, const QString& prefix) const {
  QVector<Value> values;
  for (const InputDef& input : m_inputs) {
    if (input.type == InputDef::Type::Value) {
      values.append(Value{&input, nullptr, -1, input.id});
    } else if (input.type == InputDef::Type::List) {
      for (int index = 0; index < state.rows(prefix + input.id); ++index) {
        for (const InputDef& child : input.children) {
          if (child.type == InputDef::Type::Value) {
            values.append(Value{&child, &input, index, CommandState::rowKey(input.id, index, child.id)});
          }
        }
      }
    }
  }
  return values;
}

CommandState EditedRows::at(const CommandState& state, int row) const {
  CommandState result = state;
  if (row >= 0 && row < count(state) && row != current(state)) {
    result.copyInputs(state, prefix(row), QString(), [this](const QString& key) { return takes(key); });
  }
  return result;
}

void EditedRows::store(CommandState& state) const {
  const int row = current(state);
  if (row >= 0 && row < count(state)) {
    state.copyInputs(state, QString(), prefix(row), [this](const QString& key) { return takes(key); });
  }
}

void EditedRows::show(CommandState& state, int row) const {
  state.copyInputs(state, prefix(row), QString(), [this](const QString& key) { return takes(key); });
  state.setCurrentRow(m_list, row);
  state.setChoice(m_list, QString::number(row + 1));
}

// The key of a new row's inputs: no row's number, so that the rows' shifts
// leave it.
void EditedRows::start(CommandState& state) const {
  state.copyInputs(state, QString(), m_list + QStringLiteral("#new."),
                   [this](const QString& key) { return takes(key); });
  state.setChecked(m_list + QStringLiteral("#new"), true);
}

void EditedRows::reset(CommandState& state) const {
  if (!state.checked(m_list + QStringLiteral("#new"))) {
    return; // no session started it (a definition loaded for its hover text)
  }
  state.copyInputs(state, m_list + QStringLiteral("#new."), QString(),
                   [this](const QString& key) { return takes(key); });
}

void EditedRows::choose(CommandState& state, int row) const {
  if (row < 0 || row >= count(state) || row == current(state)) {
    return;
  }
  store(state);
  show(state, row);
}

void EditedRows::add(CommandState& state, int place) const {
  CommandState values = state;
  reset(values);
  insert(state, place, values);
}

void EditedRows::insert(CommandState& state, int place, const CommandState& values) const {
  const int row = std::clamp(place, 0, count(state));
  const CommandState given = values; // it may be `state`
  store(state);
  state.insertRow(m_list, row);
  state.copyInputs(given, QString(), prefix(row), [this](const QString& key) { return takes(key); });
  show(state, row);
}

void EditedRows::duplicate(CommandState& state, int row) const {
  if (row < 0 || row >= count(state)) {
    return;
  }
  CommandState copy = at(state, row);
  copy.forgetParameters([this](const QString& key) { return takes(key); });
  for (const Value& value : valuesOf(copy, QString())) {
    // A name typed for the first row's parameter is the first row's.
    if (const auto text = namedValue(copy.text(value.key)); !text.first.isEmpty()) {
      copy.setText(value.key, text.second);
    }
    if (const auto expression = namedValue(copy.expression(value.key)); !expression.first.isEmpty()) {
      copy.setExpression(value.key, expression.second);
    }
  }
  insert(state, row + 1, copy);
}

void EditedRows::remove(CommandState& state, int row) const {
  const int now = current(state);
  if (row < 0 || row >= count(state)) {
    return;
  }
  state.removeRow(m_list, row);
  const int left = count(state);
  if (row != now) {
    // The inputs shown stay.
    const int place = row < now ? now - 1 : now;
    state.setCurrentRow(m_list, place);
    state.setChoice(m_list, QString::number(place + 1));
  } else if (left > 0) {
    show(state, std::min(row, left - 1));
  } else {
    reset(state);
    state.setCurrentRow(m_list, -1);
  }
}

void EditedRows::move(CommandState& state, int from, int to) const {
  const int rows = count(state);
  if (from == to || from < 0 || to < 0 || from >= rows || to >= rows) {
    return;
  }
  const int now = current(state);
  store(state);
  state.moveRow(m_list, from, to);
  int place = now;
  if (now == from) {
    place = to;
  } else if (from < now && now <= to) {
    place = now - 1;
  } else if (to <= now && now < from) {
    place = now + 1;
  }
  state.setCurrentRow(m_list, place);
  state.setChoice(m_list, QString::number(place + 1));
}

void EditedRows::clear(CommandState& state) const {
  while (count(state) > 0) {
    state.removeRow(m_list, count(state) - 1);
  }
  reset(state);
  state.setCurrentRow(m_list, -1);
}

InputDef EditedRows::table(const QString& label, const QStringList& headings,
                           std::function<QStringList(const CommandState& row, int index)> cells) const {
  const EditedRows rows = *this;
  return choiceInput(m_list, label, {}, QStringLiteral("1"))
      .withChoiceColumns(headings)
      .withFittedRows()
      .withoutRepeat()
      .withChoices([rows, cells = std::move(cells)](const CommandState& state) {
        QVector<QPair<QString, QString>> lines;
        const int now = rows.current(state);
        for (int row = 0; row < rows.count(state); ++row) {
          const CommandState values = rows.at(state, row);
          QStringList texts = cells(values, row);
          // The current row's fields show their own errors.
          if (row != now && !texts.isEmpty() && rows.isInvalid(values, nullptr)) {
            texts.first().prepend(QChar(0x26A0)); // the panel's warning icon
          }
          lines.append({QString::number(row + 1), texts.join(QLatin1Char('\t'))});
        }
        return lines;
      })
      .withOnChange([rows](CommandState& state, const CommandContext&) {
        rows.choose(state, state.choice(rows.m_list).toInt() - 1);
      });
}

InputDef EditedRows::inView(InputDef table, Places places) const {
  const EditedRows rows = *this;
  table
      .withToggles([rows, places = std::move(places)](const CommandState& state, const CommandContext& context,
                                                      const QJsonObject&) {
        std::vector<Manipulator> marks;
        const int now = rows.current(state);
        for (const Place& place : places(state, context)) {
          if (place.row < 0 || place.row >= rows.count(state)) {
            continue;
          }
          Manipulator mark;
          mark.kind = Manipulator::Kind::Toggle;
          mark.origin = place.at;
          mark.element = place.row + 1; // as the table's lines count
          mark.on = place.row == now;
          mark.text = place.text.isEmpty() ? QString::number(place.row + 1) : place.text;
          if (place.away) {
            mark.direction = *place.away;
            mark.standOff = kMarkStandOff + place.line * kMarkLine;
          }
          marks.push_back(mark);
        }
        return marks;
      })
      .withOnToggle([rows](int element, CommandState& state) { rows.choose(state, element - 1); });
  table.togglesUnpreviewed = true;
  return table;
}

bool EditedRows::isInvalid(const CommandState& row, QString* label) const {
  for (const Value& value : valuesOf(row, QString())) {
    const InputDef& input = *value.input;
    // An empty Auto field has no value on purpose.
    if (!std::isnan(row.value(value.key)) || (input.autoText && row.text(value.key).trimmed().isEmpty()) ||
        (value.list != nullptr && value.list->visible && !value.list->visible(row))) {
      continue;
    }
    const CommandState scope = value.list == nullptr ? row : row.row(value.list->id, value.index);
    if (!input.visible || input.visible(scope)) {
      if (label != nullptr) {
        *label = input.labelIn(scope);
      }
      return true;
    }
  }
  return false;
}

std::optional<EditedRows::Invalid> EditedRows::invalid(const CommandState& state) const {
  for (int row = 0; row < count(state); ++row) {
    QString label;
    if (row != current(state) && isInvalid(at(state, row), &label)) {
      return Invalid{row, label};
    }
  }
  return std::nullopt;
}

void EditedRows::evaluate(CommandState& state, const CommandContext& context, bool all) const {
  for (int row = 0; row < count(state); ++row) {
    if (row == current(state)) {
      continue;
    }
    for (const Value& value : valuesOf(state, prefix(row))) {
      const InputDef& input = *value.input;
      const QString key = prefix(row) + value.key;
      if (!all && std::isfinite(state.value(key))) {
        continue;
      }
      // As CommandSession::evaluate does for a field.
      const auto [name, text] = namedValue(state.text(key));
      state.setValue(key, std::numeric_limits<double>::quiet_NaN());
      if (text.isEmpty()) {
        state.setExpression(key, QString());
        continue;
      }
      try {
        const QJsonObject answer =
            context.queryObject({{QStringLiteral("query"), QStringLiteral("evaluate")},
                                 {QStringLiteral("expression"), text},
                                 {QStringLiteral("printed_fits"), !input.printedFitFeature.isEmpty()},
                                 {QStringLiteral("kind"), valueKindKey(input.valueKind)}});
        state.setValue(key, answer.value(QStringLiteral("value")).toDouble(std::numeric_limits<double>::quiet_NaN()));
        const QString expression = answer.value(QStringLiteral("expression")).toString(text);
        const QString shown = answer.value(QStringLiteral("text")).toString();
        const qsizetype space = shown.lastIndexOf(QLatin1Char(' '));
        const bool bare = parsePlainNumber(text).has_value() && space > 0 && input.valueKind != ValueKind::Ratio;
        const QString normalized = bare ? expression + shown.mid(space) : expression; // "20" -> "20 mm"
        state.setExpression(key, name.isEmpty() ? normalized : QStringLiteral("%1 = %2").arg(name, normalized));
      } catch (const std::exception&) {
        // No value: the table marks the row, and its field says why once
        // the row is the current one.
      }
    }
  }
}

void EditedRows::renameParameter(CommandState& state, const QString& from, const QString& to) const {
  for (int row = 0; row < count(state); ++row) {
    if (row == current(state)) {
      continue;
    }
    for (const Value& value : valuesOf(state, prefix(row))) {
      const QString key = prefix(row) + value.key;
      const QString text = state.text(key);
      if (const QString renamed = renameParameterIn(text, from, to); renamed != text) {
        state.setText(key, renamed);
      }
    }
  }
}

} // namespace mitcad
