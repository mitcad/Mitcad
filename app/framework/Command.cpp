// SPDX-License-Identifier: MIT
#include "Command.hpp"

#include <algorithm>
#include <exception>
#include <set>
#include <utility>

#include <QCoreApplication>
#include <QJsonArray>
#include <QJsonDocument>
#include <QJsonObject>

#include <TopExp_Explorer.hxx>
#include <TopoDS.hxx>

namespace mitcad {

namespace {

const Selection kNoItems;

} // namespace

// ---------------------------------------------------------------------------
// CommandContext

QueryAnswer CommandContext::queryAnswer(const QJsonObject& request) const {
  const QJsonValue value = query(request);
  const QJsonDocument document = value.isArray() ? QJsonDocument(value.toArray()) : QJsonDocument(value.toObject());
  return {value, value.isArray() || value.isObject() ? document.toJson(QJsonDocument::Compact) : QByteArray()};
}

QJsonArray CommandContext::queryArray(const QString& name) const {
  return query({{QStringLiteral("query"), name}}).toArray();
}

QJsonObject CommandContext::queryObject(const QJsonObject& request) const {
  return query(request).toObject();
}

void CommandContext::readAside(const QJsonObject& request, std::function<void(const QJsonValue& answer)> done) const {
  QJsonValue answer;
  try {
    answer = query(request);
  } catch (const std::exception&) {
    answer = QJsonValue(); // nothing to list
  }
  done(answer);
}

CommandContext::SketchFacts& CommandContext::sketchFacts(const QString& sketch) const {
  const std::optional<ModelState> state = modelState();
  if (!state || !m_sketchFactsState || !(*m_sketchFactsState == *state)) {
    m_sketchFacts.clear();
    m_sketchFactsState = state;
  }
  return m_sketchFacts[sketch];
}

CommandContext::HandleFacts* CommandContext::handleFacts() const {
  if (!m_handleFactsUsed) {
    return nullptr;
  }
  const std::optional<ModelState> state = modelState();
  if (!state) {
    m_handleFacts.reset();
    return nullptr;
  }
  if (!m_handleFacts || !m_handleFactsState || !(*m_handleFactsState == *state)) {
    m_handleFacts.emplace();
    m_handleFactsState = state;
  }
  return &*m_handleFacts;
}

CommandContext::KeptHandleFacts::KeptHandleFacts(const CommandContext& context, bool held)
    : m_context(context), m_held(held), m_before(context.m_handleFactsUsed) {
  if (!held) {
    context.forgetHandleFacts();
  }
  context.m_handleFactsUsed = true;
}

CommandContext::KeptHandleFacts::~KeptHandleFacts() {
  m_context.m_handleFactsUsed = m_before;
  if (!m_held) {
    m_context.forgetHandleFacts();
  }
}

QString CommandContext::bodyName(const QString& uid) const {
  for (const QJsonValue& value : queryArray(QStringLiteral("bodies"))) {
    const QJsonObject body = value.toObject();
    if (body.value(QStringLiteral("uid")).toString() == uid) {
      return body.value(QStringLiteral("name")).toString(uid);
    }
  }
  return uid;
}

QString CommandContext::featureName(const QString& uid) const {
  for (const QJsonValue& value :
       queryObject({{QStringLiteral("query"), QStringLiteral("timeline")}})
           .value(QStringLiteral("features"))
           .toArray()) {
    const QJsonObject feature = value.toObject();
    if (feature.value(QStringLiteral("uid")).toString() == uid) {
      return feature.value(QStringLiteral("name")).toString(uid);
    }
  }
  return uid;
}

QString CommandContext::valueText(const QJsonValue& slot, const QString& owner) const {
  if (slot.isDouble()) {
    return QString::number(slot.toDouble());
  }
  const QString name = slot.toString();
  for (const QJsonValue& value : queryArray(QStringLiteral("parameters"))) {
    const QJsonObject parameter = value.toObject();
    if (parameter.value(QStringLiteral("name")).toString() != name) {
      continue;
    }
    // The feature's own dimension shows its expression; a
    // parameter it borrows keeps being referred to by name.
    if (parameter.value(QStringLiteral("owner")).toString() == owner) {
      return parameter.value(QStringLiteral("expression")).toString();
    }
    return name;
  }
  return name;
}

int CommandContext::edgeCount(const Selection& items) const {
  std::set<std::pair<QString, int>> edges;
  for (const SelectionItem& item : items) {
    const auto shape = bodyShape(item.owner);
    if (!shape) {
      continue;
    }
    const std::string name = item.name.toStdString();
    if (item.kind == SelectKind::Edge) {
      for (const int edge : shape->find_edges(name)) {
        edges.emplace(item.owner, edge);
      }
    } else if (item.kind == SelectKind::Face) {
      for (const int face : shape->find_faces(name)) {
        for (TopExp_Explorer it(shape->face(face), TopAbs_EDGE); it.More(); it.Next()) {
          const int edge = shape->edge_index(it.Current());
          if (edge >= 0) {
            edges.emplace(item.owner, edge);
          }
        }
      }
    }
  }
  return static_cast<int>(edges.size());
}

QString CommandContext::lengthUnit() const {
  try {
    return queryObject({{QStringLiteral("query"), QStringLiteral("document")}})
        .value(QStringLiteral("units"))
        .toObject()
        .value(QStringLiteral("length"))
        .toString(QStringLiteral("mm"));
  } catch (const std::exception&) {
    return QStringLiteral("mm");
  }
}

LengthFormat CommandContext::lengthFormat() const {
  LengthFormat format;
  try {
    const QJsonObject units =
        queryObject({{QStringLiteral("query"), QStringLiteral("document")}}).value(QStringLiteral("units")).toObject();
    format.unit = units.value(QStringLiteral("length")).toString(QStringLiteral("mm"));
    format.display = lengthDisplayFromName(units.value(QStringLiteral("length_display")).toString());
  } catch (const std::exception&) {
    format.unit = QStringLiteral("mm");
  }
  return format;
}

QJsonObject CommandContext::documentUnits() const {
  try {
    return queryObject({{QStringLiteral("query"), QStringLiteral("document")}})
        .value(QStringLiteral("units"))
        .toObject();
  } catch (const std::exception&) {
    return {};
  }
}

double CommandContext::unitMillimetres() const {
  static const QHash<QString, double> sizes = {
      {QStringLiteral("mm"), 1.0},     {QStringLiteral("cm"), 10.0},
      {QStringLiteral("m"), 1000.0},   {QStringLiteral("um"), 0.001},
      {QStringLiteral("in"), 25.4},    {QStringLiteral("ft"), 304.8},
      {QStringLiteral("mil"), 0.0254}, {QStringLiteral("yd"), 914.4}};
  return sizes.value(lengthUnit(), 1.0);
}

// ---------------------------------------------------------------------------
// Inputs

bool InputDef::accepts(const SelectionItem& item) const {
  return type == Type::Selection && filter.testFlag(item.kind) &&
         !(refusesMeshes && item.geometry == QStringLiteral("mesh")) && (takesOpenings || !isOpeningEdge(item)) &&
         (!test || test(item));
}

bool InputDef::takesWholeOpenings(const CommandState& state) const {
  return takesOpenings && !freeEdgesOnly && (wholeOpeningCheck.isEmpty() || state.checked(wholeOpeningCheck));
}

SelectFilter InputDef::filterIn(const CommandState& state) const {
  return filterNow ? (filterNow(state) & filter) : filter;
}

bool InputDef::acceptsIn(const SelectionItem& item, const CommandState& state) const {
  return accepts(item) && filterIn(state).testFlag(item.kind) && (!testNow || testNow(item, state));
}

bool InputDef::takes(const SelectionItem& item) const {
  if (accepts(item)) {
    return true;
  }
  return alsoTakes.testFlag(item.kind) && convert && accepts(convert(item));
}

bool InputDef::takesIn(const SelectionItem& item, const CommandState& state) const {
  if (acceptsIn(item, state)) {
    return true;
  }
  return alsoTakes.testFlag(item.kind) && convert && acceptsIn(convert(item), state);
}

QString valueKindKey(ValueKind kind) {
  switch (kind) {
  case ValueKind::Angle:
    return QStringLiteral("angle");
  case ValueKind::Unitless:
    return QStringLiteral("unitless");
  case ValueKind::Ratio:
    return QStringLiteral("ratio");
  case ValueKind::Length:
    break;
  }
  return QStringLiteral("length");
}

InputDef selectionInput(const QString& id, const QString& label, SelectFilter filter, int min,
                        int max) {
  InputDef input;
  input.type = InputDef::Type::Selection;
  input.id = id;
  input.label = label;
  input.filter = filter;
  input.min = min;
  input.max = max;
  return input;
}

InputDef valueInput(const QString& id, const QString& label, ValueKind kind,
                    const QString& defaultText) {
  InputDef input;
  input.type = InputDef::Type::Value;
  input.id = id;
  input.label = label;
  input.valueKind = kind;
  input.defaultText = defaultText;
  return input;
}

InputDef choiceInput(const QString& id, const QString& label,
                     const QVector<QPair<QString, QString>>& choices,
                     const QString& defaultChoice) {
  InputDef input;
  input.type = InputDef::Type::Choice;
  input.id = id;
  input.label = label;
  input.choices = choices;
  input.defaultChoice = defaultChoice.isEmpty() && !choices.isEmpty() ? choices.first().first
                                                                      : defaultChoice;
  return input;
}

InputDef checkInput(const QString& id, const QString& label, bool defaultChecked) {
  InputDef input;
  input.type = InputDef::Type::Check;
  input.id = id;
  input.label = label;
  input.defaultChecked = defaultChecked;
  return input;
}

InputDef flipInput(const QString& id, const QString& label) {
  InputDef input;
  input.type = InputDef::Type::Flip;
  input.id = id;
  input.label = label;
  return input;
}

InputDef textInput(const QString& id, const QString& label, const QString& defaultText) {
  InputDef input;
  input.type = InputDef::Type::Text;
  input.id = id;
  input.label = label;
  input.defaultText = defaultText;
  return input;
}

InputDef listInput(const QString& id, const QString& label, std::vector<InputDef> children,
                   const QString& addLabel, const QString& rowLabel, int minRows) {
  InputDef input;
  input.type = InputDef::Type::List;
  input.id = id;
  input.label = label;
  input.children = std::move(children);
  input.addLabel = addLabel;
  input.rowLabel = rowLabel;
  input.minRows = minRows;
  return input;
}

InputDef noteInput(const QString& id, std::function<InputNote(const CommandState&)> note,
                   std::function<void(int action, const CommandState&, const CommandContext&)> onAction,
                   const QString& label) {
  InputDef input;
  input.type = InputDef::Type::Note;
  input.id = id;
  input.label = label;
  input.noteFor = std::move(note);
  input.onNoteAction = std::move(onAction);
  return input;
}

std::function<bool(const Selection&)> takenWholeByOneOf(const std::vector<InputDef>& inputs) {
  return [inputs](const Selection& selection) {
    if (selection.isEmpty()) {
      return false;
    }
    const SelectKind kind = selection.first().kind;
    if (std::any_of(selection.begin(), selection.end(),
                    [kind](const SelectionItem& item) { return item.kind != kind; })) {
      return false;
    }
    return std::any_of(inputs.begin(), inputs.end(), [&selection](const InputDef& input) {
      return std::all_of(selection.begin(), selection.end(),
                         [&input](const SelectionItem& item) { return input.takes(item); });
    });
  };
}

const Selection& CommandState::items(const QString& id) const {
  const auto it = m_items.constFind(key(id));
  return it == m_items.cend() ? kNoItems : it.value();
}

CommandState CommandState::row(const QString& list, int index) const {
  CommandState scoped = *this;
  scoped.m_prefix = rowKey(key(list), index, QString());
  return scoped;
}

namespace {

// Renumbers the keys of a list's rows after one was taken out.
template <typename T>
void dropRow(QHash<QString, T>& values, const QString& list, int index) {
  const QString prefix = list + QLatin1Char('.');
  QHash<QString, T> kept;
  for (auto it = values.cbegin(); it != values.cend(); ++it) {
    const QString& key = it.key();
    if (!key.startsWith(prefix)) {
      kept.insert(key, it.value());
      continue;
    }
    const int dot = static_cast<int>(key.indexOf(QLatin1Char('.'), prefix.size()));
    bool number = false;
    const int row = key.mid(prefix.size(), dot - prefix.size()).toInt(&number);
    if (!number || dot < 0) {
      kept.insert(key, it.value());
    } else if (row != index) {
      kept.insert(prefix + QString::number(row > index ? row - 1 : row) + key.mid(dot), it.value());
    }
  }
  values = kept;
}

// Gives a list's rows their new places (mitcad#2506): row `from` goes to
// `to`, the rows between shift by one towards `from`.
template <typename T>
void placeRow(QHash<QString, T>& values, const QString& list, int from, int to) {
  const QString prefix = list + QLatin1Char('.');
  QHash<QString, T> placed;
  for (auto it = values.cbegin(); it != values.cend(); ++it) {
    const QString& key = it.key();
    if (!key.startsWith(prefix)) {
      placed.insert(key, it.value());
      continue;
    }
    const int dot = static_cast<int>(key.indexOf(QLatin1Char('.'), prefix.size()));
    bool number = false;
    const int row = key.mid(prefix.size(), dot - prefix.size()).toInt(&number);
    if (!number || dot < 0) {
      placed.insert(key, it.value());
      continue;
    }
    int now = row;
    if (row == from) {
      now = to;
    } else if (from < to && row > from && row <= to) {
      now = row - 1;
    } else if (to < from && row >= to && row < from) {
      now = row + 1;
    }
    placed.insert(prefix + QString::number(now) + key.mid(dot), it.value());
  }
  values = placed;
}

// Makes room for a row at `at`: the rows from there on move up by one
// (mitcad#7196).
template <typename T>
void openRow(QHash<QString, T>& values, const QString& list, int at) {
  const QString prefix = list + QLatin1Char('.');
  QHash<QString, T> shifted;
  for (auto it = values.cbegin(); it != values.cend(); ++it) {
    const QString& key = it.key();
    const int dot = key.startsWith(prefix) ? static_cast<int>(key.indexOf(QLatin1Char('.'), prefix.size())) : -1;
    bool number = false;
    const int row = dot < 0 ? -1 : key.mid(prefix.size(), dot - prefix.size()).toInt(&number);
    shifted.insert(number && row >= at ? prefix + QString::number(row + 1) + key.mid(dot) : key, it.value());
  }
  values = shifted;
}

// CommandState::copyInputs for one kind of what a state has.
template <typename T>
void copyKeys(QHash<QString, T>& to, QHash<QString, T> from, const QString& fromPrefix, const QString& toPrefix,
              const std::function<bool(const QString&)>& takes) {
  const auto taken = [&takes](const QString& key, const QString& prefix) {
    return key.startsWith(prefix) && takes(key.mid(prefix.size()));
  };
  QStringList gone;
  for (auto it = to.cbegin(); it != to.cend(); ++it) {
    if (taken(it.key(), toPrefix)) {
      gone << it.key();
    }
  }
  for (const QString& key : std::as_const(gone)) {
    to.remove(key);
  }
  for (auto it = from.cbegin(); it != from.cend(); ++it) {
    if (taken(it.key(), fromPrefix)) {
      to.insert(toPrefix + it.key().mid(fromPrefix.size()), it.value());
    }
  }
}

} // namespace

void CommandState::insertRow(const QString& list, int at) {
  const QString full = key(list);
  const int count = m_rows.value(full);
  if (at < 0 || at > count) {
    return;
  }
  openRow(m_items, full, at);
  openRow(m_texts, full, at);
  openRow(m_objects, full, at);
  openRow(m_expressions, full, at);
  openRow(m_values, full, at);
  openRow(m_parameters, full, at);
  openRow(m_parameterTips, full, at);
  openRow(m_itemsTexts, full, at);
  openRow(m_itemWords, full, at);
  openRow(m_itemsWords, full, at);
  openRow(m_missing, full, at);
  openRow(m_pickNotices, full, at);
  openRow(m_choices, full, at);
  openRow(m_checks, full, at);
  openRow(m_rows, full, at); // the rows of a list in a row
  m_rows[full] = count + 1;
}

void CommandState::copyInputs(const CommandState& from, const QString& fromPrefix, const QString& toPrefix,
                              const std::function<bool(const QString& key)>& takes) {
  // (Each of `from`'s tables is copied before this one's changes: they may
  // be the same state's.)
  copyKeys(m_items, from.m_items, fromPrefix, toPrefix, takes);
  copyKeys(m_texts, from.m_texts, fromPrefix, toPrefix, takes);
  copyKeys(m_objects, from.m_objects, fromPrefix, toPrefix, takes);
  copyKeys(m_expressions, from.m_expressions, fromPrefix, toPrefix, takes);
  copyKeys(m_values, from.m_values, fromPrefix, toPrefix, takes);
  copyKeys(m_parameters, from.m_parameters, fromPrefix, toPrefix, takes);
  copyKeys(m_parameterTips, from.m_parameterTips, fromPrefix, toPrefix, takes);
  copyKeys(m_itemsTexts, from.m_itemsTexts, fromPrefix, toPrefix, takes);
  copyKeys(m_itemWords, from.m_itemWords, fromPrefix, toPrefix, takes);
  copyKeys(m_itemsWords, from.m_itemsWords, fromPrefix, toPrefix, takes);
  copyKeys(m_missing, from.m_missing, fromPrefix, toPrefix, takes);
  copyKeys(m_pickNotices, from.m_pickNotices, fromPrefix, toPrefix, takes);
  copyKeys(m_choices, from.m_choices, fromPrefix, toPrefix, takes);
  copyKeys(m_checks, from.m_checks, fromPrefix, toPrefix, takes);
  copyKeys(m_rows, from.m_rows, fromPrefix, toPrefix, takes);
}

void CommandState::forgetParameters(const std::function<bool(const QString& key)>& takes) {
  const auto taken = [&takes](QHash<QString, QString>::iterator entry) { return takes(entry.key()); };
  m_parameters.removeIf(taken);
  m_parameterTips.removeIf(taken);
}

void CommandState::moveRow(const QString& list, int from, int to) {
  const QString full = key(list);
  const int count = m_rows.value(full);
  if (from == to || from < 0 || to < 0 || from >= count || to >= count) {
    return;
  }
  placeRow(m_items, full, from, to);
  placeRow(m_texts, full, from, to);
  placeRow(m_objects, full, from, to);
  placeRow(m_expressions, full, from, to);
  placeRow(m_values, full, from, to);
  placeRow(m_parameters, full, from, to);
  placeRow(m_parameterTips, full, from, to);
  placeRow(m_itemsTexts, full, from, to);
  placeRow(m_itemWords, full, from, to);
  placeRow(m_itemsWords, full, from, to);
  placeRow(m_missing, full, from, to);
  placeRow(m_pickNotices, full, from, to);
  placeRow(m_choices, full, from, to);
  placeRow(m_checks, full, from, to);
  placeRow(m_rows, full, from, to);
}

void CommandState::removeRow(const QString& list, int index) {
  const QString full = key(list);
  dropRow(m_items, full, index);
  dropRow(m_texts, full, index);
  dropRow(m_objects, full, index);
  dropRow(m_expressions, full, index);
  dropRow(m_values, full, index);
  dropRow(m_parameters, full, index);
  dropRow(m_parameterTips, full, index);
  dropRow(m_itemsTexts, full, index);
  dropRow(m_itemWords, full, index);
  dropRow(m_itemsWords, full, index);
  dropRow(m_missing, full, index);
  dropRow(m_pickNotices, full, index);
  dropRow(m_choices, full, index);
  dropRow(m_checks, full, index);
  dropRow(m_rows, full, index);
  m_rows[full] = std::max(0, m_rows.value(full) - 1);
}

// ---------------------------------------------------------------------------
// CommandDef

int CommandDef::inputIndex(const QString& inputId) const {
  for (int i = 0; i < inputs.size(); ++i) {
    if (inputs[i].id == inputId) {
      return i;
    }
  }
  return -1;
}

const InputDef* CommandDef::primarySelection() const {
  for (const InputDef& input : inputs) {
    if (input.type == InputDef::Type::Selection && !input.notPrimary) {
      return &input;
    }
    if (input.type == InputDef::Type::List) {
      // The first row's (a fillet's first set of edges).
      for (const InputDef& child : input.children) {
        if (child.type == InputDef::Type::Selection && !child.notPrimary) {
          return &child;
        }
      }
    }
  }
  return nullptr;
}

namespace {

// An input's default in a state, as CommandSession sets it at the start.
void setDefault(const InputDef& input, const QString& key, CommandState& state) {
  switch (input.type) {
  case InputDef::Type::Value:
  case InputDef::Type::Text:
    state.setText(key, input.defaultText);
    break;
  case InputDef::Type::Choice:
    state.setChoice(key, input.defaultChoice);
    break;
  case InputDef::Type::Check:
  case InputDef::Type::Flip:
    state.setChecked(key, input.defaultChecked);
    break;
  case InputDef::Type::List:
    state.setRows(key, input.minRows);
    break;
  case InputDef::Type::Selection:
  case InputDef::Type::CutTargets:
  case InputDef::Type::Note:
    break;
  }
}

} // namespace

CommandState CommandDef::initialState() const {
  CommandState state;
  for (const InputDef& input : inputs) {
    setDefault(input, input.id, state);
    if (input.type == InputDef::Type::List) {
      for (int i = 0; i < input.minRows; ++i) {
        for (const InputDef& child : input.children) {
          setDefault(child, CommandState::rowKey(input.id, i, child.id), state);
        }
      }
    }
  }
  return state;
}

bool CommandDef::completedBy(const Selection& selection, bool creation) const {
  // Spread over its inputs, the selection gives each of them its item
  // (mitcad#2111).
  if (takesSpread && takesSpread(selection)) {
    return !completes || completes(selection);
  }
  const InputDef* first = primarySelection();
  const int count = static_cast<int>(selection.size());
  if (first == nullptr || count == 0 || count < first->min || (first->max > 0 && count > first->max) ||
      !std::all_of(selection.begin(), selection.end(),
                   [first](const SelectionItem& item) { return first->takes(item); })) {
    return false;
  }
  // Any other selection input it needs at the start is a further pick.
  const CommandState state = initialState();
  const auto needed = [first](const InputDef& input, const CommandState& scope) {
    return &input != first && input.type == InputDef::Type::Selection && input.min > 0 &&
           (!input.visible || input.visible(scope));
  };
  for (const InputDef& input : inputs) {
    if (needed(input, state)) {
      return false;
    }
    if (input.type != InputDef::Type::List || (input.visible && !input.visible(state))) {
      continue;
    }
    for (int i = 0; i < state.rows(input.id); ++i) {
      const CommandState row = state.row(input.id, i);
      if (std::any_of(input.children.begin(), input.children.end(),
                      [&needed, &row](const InputDef& child) { return needed(child, row); })) {
        return false;
      }
    }
  }
  if (completes) {
    return completes(selection);
  }
  // A face or a plane is only where a creation command goes (a box on it,
  // a hole in it): its sizes and places are picked next.
  // So is a shaft, an axis or a point the placement input takes
  // (InputDef::places, mitcad#656).
  const bool places = first->places || std::any_of(selection.begin(), selection.end(), [](const SelectionItem& item) {
    return item.kind == SelectKind::Face || item.kind == SelectKind::Plane;
  });
  return !(creation && places);
}

bool builtAsks(const QVector<InputDef>& inputs, const CommandState& state, const Built& built) {
  if (built.asks) {
    return true;
  }
  if (built.error.isEmpty() || built.input.isEmpty()) {
    return false;
  }
  const auto waits = [&state, &built](const InputDef& input) {
    return input.type == InputDef::Type::Selection && state.items(built.input).isEmpty();
  };
  for (const InputDef& input : inputs) {
    if (input.visible && !input.visible(state)) {
      continue; // a hidden row is not one the user can pick in
    }
    if (input.type != InputDef::Type::List) {
      if (input.id == built.input) {
        return waits(input);
      }
      continue;
    }
    for (int i = 0; i < state.rows(input.id); ++i) {
      for (const InputDef& child : input.children) {
        if (CommandState::rowKey(input.id, i, child.id) != built.input) {
          continue;
        }
        const CommandState row = state.row(input.id, i);
        return (!child.visible || child.visible(row)) && waits(child);
      }
    }
  }
  return false;
}

QVector<ChoiceListEntry> choiceListEntries(const InputDef& input, const CommandState& state) {
  const QString current = state.choice(input.id);
  std::set<QString> listed;
  if (input.choicesFor) {
    for (const auto& option : input.choicesFor(state)) {
      listed.insert(option.first);
    }
  }
  QVector<ChoiceListEntry> entries;
  for (const auto& [value, label] : input.choices) {
    if ((input.choicesFor && listed.count(value) == 0) ||
        (input.choiceOffered && value != current && !input.choiceOffered(state, value))) {
      continue;
    }
    entries.append({value, input.choiceListNames.value(value, label), label,
                    input.choiceRefused ? input.choiceRefused(state, value) : QString()});
  }
  return entries;
}

int choiceListIndex(const InputDef& input, const QVector<ChoiceListEntry>& entries, const CommandState& state) {
  const QString current = state.choice(input.id);
  for (int i = 0; i < entries.size(); ++i) {
    if (entries.at(i).value == current) {
      return i;
    }
  }
  return input.choicesFor && !entries.isEmpty() ? 0 : -1;
}

} // namespace mitcad
