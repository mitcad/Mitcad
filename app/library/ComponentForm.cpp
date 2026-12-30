// SPDX-License-Identifier: MIT
#include "ComponentForm.hpp"

#include <algorithm>
#include <utility>

#include <QCoreApplication>
#include <QSet>

#include "MountFrames.hpp"
#include "PartOptions.hpp"

namespace mitcad::componentform {
namespace {

QString key(const char* text) { return QString::fromLatin1(text); }

QString command(const QJsonObject& json) { return json.value(key("cmd")).toString(); }

// A value of the form's commands as the expression its field keeps.
QJsonValue expressionOf(const forms::Form& form, const QString& name, const QJsonValue& value) {
  if (const forms::Field* field = form.field(name)) {
    return forms::parameterExpression(*field, value);
  }
  forms::Field unknown;
  unknown.name = name;
  return forms::parameterExpression(unknown, value);
}

bool isFormula(const QJsonValue& value) { return value.isString() && !isConstantExpression(value.toString()); }

QString shown(const QJsonValue& value) {
  if (value.isNull() || value.isUndefined()) {
    return QStringLiteral("as its row");
  }
  return value.isString() ? value.toString() : forms::numberText(value.toDouble());
}

} // namespace

bool failed(const QJsonObject& answer) { return answer.value(key("error")).isObject(); }

QString failure(const QJsonObject& answer) {
  return answer.value(key("error")).toObject().value(key("message")).toString();
}

QJsonObject formQuery(const ComponentEdit& edit) {
  QJsonObject query{{key("query"), key("form")}, {key("component"), edit.component}};
  QJsonObject parameters = edit.now;
  for (auto it = edit.occurrenceValues.begin(); it != edit.occurrenceValues.end(); ++it) {
    if (!it.value().isNull()) {
      parameters.insert(it.key(), it.value());
    }
  }
  // The component's own values while nothing is tried.
  if (parameters != edit.own || !edit.config.isEmpty()) {
    query.insert(key("parameters"), parameters);
  }
  if (!edit.config.isEmpty()) {
    query.insert(key("config"), edit.config);
  }
  if (edit.askOccurrence && !edit.occurrence.isEmpty()) {
    query.insert(key("occurrence"), edit.occurrence);
  }
  return query;
}

bool take(ComponentEdit& edit, const forms::Form& form, const QJsonObject& made) {
  const QString name = command(made);
  if (name == key("configure")) {
    const QJsonObject values = made.value(key("values")).toObject();
    for (auto it = values.begin(); it != values.end(); ++it) {
      const QJsonValue expression = expressionOf(form, it.key(), it.value());
      const forms::Field* field = form.field(it.key());
      if ((field != nullptr && field->perOccurrence) || edit.perOccurrence.contains(it.key())) {
        edit.occurrenceValues.insert(it.key(), expression);
      } else if (expression.isNull()) {
        edit.now.remove(it.key());
      } else {
        edit.now.insert(it.key(), expression);
      }
    }
    return true;
  }
  if (name == key("apply_configuration")) {
    const QString row = made.value(key("name")).toString();
    edit.config = row == edit.startConfig ? QString() : row;
    // Another row: its values, but for the options bound to the parent's
    // parameters (mitcad#2695). Its own row again: its own values. The
    // bindings made here stay either way.
    QJsonObject kept = edit.config.isEmpty() ? edit.own : QJsonObject();
    for (auto it = edit.now.begin(); it != edit.now.end(); ++it) {
      if (isFormula(it.value())) {
        kept.insert(it.key(), it.value());
      }
    }
    edit.now = kept;
    return true;
  }
  return false;
}

bool followRow(ComponentEdit& edit, const forms::Form& form) {
  if (form.rowChoice() != forms::RowChoice::Shown || form.row.isEmpty()) {
    return false;
  }
  const QString config = form.row == edit.startConfig ? QString() : form.row;
  if (config == edit.config) {
    return false;
  }
  edit.config = config;
  return true;
}

void takeMoves(ComponentEdit& edit, const QJsonObject& answer) {
  const QJsonArray moves = answer.value(key("moves")).toArray();
  for (const QJsonValue& value : moves) {
    const QJsonObject move = value.toObject();
    const QString option = move.value(key("option")).toString();
    const auto tried = edit.now.constFind(option);
    if (tried != edit.now.constEnd() && !isFormula(tried.value())) {
      edit.now.insert(option, move.value(key("to_expression")));
    }
  }
}

void bind(ComponentEdit& edit, const QString& option, const QString& expression) {
  const QString trimmed = expression.trimmed();
  if (trimmed.isEmpty()) {
    edit.now.remove(option);
    return;
  }
  edit.now.insert(option, trimmed);
}

QHash<QString, QString> bindings(const ComponentEdit& edit) {
  QHash<QString, QString> out;
  for (auto it = edit.now.begin(); it != edit.now.end(); ++it) {
    if (isFormula(it.value())) {
      out.insert(it.key(), it.value().toString());
    }
  }
  return out;
}

namespace {
void collectPerOccurrence(const QVector<forms::Field>& fields, const QVector<forms::Section>& sections,
                          QStringList& out) {
  for (const forms::Field& field : fields) {
    if (field.perOccurrence) {
      out << field.name;
    }
  }
  for (const forms::Section& section : sections) {
    collectPerOccurrence(section.fields, section.sections, out);
  }
}
} // namespace

QStringList perOccurrenceFields(const forms::Form& form) {
  QStringList out;
  collectPerOccurrence(form.fields, form.sections, out);
  return out;
}

QJsonArray commands(const ComponentEdit& edit) {
  QJsonObject parameters;
  QSet<QString> names;
  for (auto it = edit.own.begin(); it != edit.own.end(); ++it) {
    names.insert(it.key());
  }
  for (auto it = edit.now.begin(); it != edit.now.end(); ++it) {
    names.insert(it.key());
  }
  QStringList sorted(names.cbegin(), names.cend());
  sorted.sort();
  for (const QString& name : std::as_const(sorted)) {
    if (edit.perOccurrence.contains(name)) {
      continue;
    }
    const QJsonValue before = edit.own.value(name);
    const QJsonValue after = edit.now.value(name);
    if (before != after) {
      parameters.insert(name, after.isUndefined() ? QJsonValue(QJsonValue::Null) : after);
    }
  }
  QJsonArray out;
  if (!parameters.isEmpty() || !edit.config.isEmpty() || edit.modeledThreads) {
    QJsonObject set = setComponentParametersCommand(edit.component, parameters);
    if (edit.modeledThreads) {
      set.insert(key("modeled_threads"), *edit.modeledThreads);
    }
    if (!edit.config.isEmpty()) {
      set.insert(key("config"), edit.config);
    }
    if (edit.onlyThis && edit.occurrences > 1 && !edit.occurrence.isEmpty()) {
      set.insert(key("occurrence"), edit.occurrence);
    }
    out << set;
  }
  if (!edit.occurrenceValues.isEmpty() && !edit.occurrence.isEmpty()) {
    out << QJsonObject{{key("cmd"), key("set_occurrence_parameters")},
                       {key("occurrence"), edit.occurrence},
                       {key("parameters"), edit.occurrenceValues}};
  }
  return out;
}

QString summary(const ComponentEdit& edit) {
  QStringList parts;
  const QJsonArray made = commands(edit);
  for (const QJsonValue& value : made) {
    const QJsonObject one = value.toObject();
    if (one.contains(key("config"))) {
      parts << QStringLiteral("row %1").arg(one.value(key("config")).toString());
    }
    if (one.contains(key("modeled_threads"))) {
      parts << QStringLiteral("modeled threads %1")
                   .arg(one.value(key("modeled_threads")).toBool() ? QStringLiteral("on") : QStringLiteral("off"));
    }
    const QJsonObject parameters = one.value(key("parameters")).toObject();
    QStringList names = parameters.keys();
    names.sort();
    for (const QString& name : std::as_const(names)) {
      parts << QStringLiteral("%1 = %2").arg(name, shown(parameters.value(name)));
    }
  }
  if (parts.isEmpty()) {
    return QStringLiteral("no change");
  }
  QString text = parts.join(QStringLiteral(", "));
  if (edit.onlyThis && edit.occurrences > 1 && !edit.occurrence.isEmpty()) {
    text += QStringLiteral(" (only %1)").arg(edit.occurrence);
  }
  return text;
}

QString allOccurrencesText(int count) {
  return QCoreApplication::translate("ComponentForm", "All %n occurrences", nullptr, count);
}

QString onlyThisOccurrenceText(const QString& occurrence) {
  if (occurrence.isEmpty()) {
    return QCoreApplication::translate("ComponentForm", "Only this occurrence");
  }
  return QCoreApplication::translate("ComponentForm", "Only %1").arg(occurrence);
}

QString thisOccurrenceText(const QString& occurrence) {
  if (occurrence.isEmpty()) {
    return QCoreApplication::translate("ComponentForm", "This occurrence");
  }
  return QCoreApplication::translate("ComponentForm", "This occurrence (%1)").arg(occurrence);
}

QString occurrenceSectionGroup() { return QStringLiteral("(occurrence)"); }

namespace {

bool keptPerOccurrence(const QJsonValue& field) { return field.toObject().value(key("per_occurrence")).toBool(); }

// `fields` without the per-occurrence ones, which go to `taken` in order.
QJsonArray takeOccurrenceFields(const QJsonArray& fields, QJsonArray& taken) {
  QJsonArray kept;
  for (const QJsonValue& value : fields) {
    if (keptPerOccurrence(value)) {
      taken.append(value);
    } else {
      kept.append(value);
    }
  }
  return kept;
}

// `sections` without their per-occurrence fields (into `taken`, in the
// form's order); a section left with no field and no section of its own
// goes.
QJsonArray takeFromSections(const QJsonArray& sections, QJsonArray& taken) {
  QJsonArray kept;
  for (const QJsonValue& value : sections) {
    QJsonObject section = value.toObject();
    const qsizetype before = taken.size();
    const QJsonArray fields = takeOccurrenceFields(section.value(key("fields")).toArray(), taken);
    const QJsonArray inner = takeFromSections(section.value(key("sections")).toArray(), taken);
    if (taken.size() == before) {
      kept.append(section);
      continue;
    }
    if (fields.isEmpty() && inner.isEmpty()) {
      continue;
    }
    section.insert(key("fields"), fields);
    section.insert(key("sections"), inner);
    kept.append(section);
  }
  return kept;
}

} // namespace

QJsonObject withOccurrenceSection(const QJsonObject& answer, const QString& heading) {
  if (heading.isEmpty()) {
    return answer;
  }
  QJsonArray taken;
  const QJsonArray fields = takeOccurrenceFields(answer.value(key("fields")).toArray(), taken);
  QJsonArray sections = takeFromSections(answer.value(key("sections")).toArray(), taken);
  if (taken.isEmpty()) {
    return answer;
  }
  bool visible = false;
  for (const QJsonValue& value : std::as_const(taken)) {
    visible = visible || value.toObject().value(key("visible")).toBool(true);
  }
  sections.append(QJsonObject{{key("group"), occurrenceSectionGroup()},
                              {key("label"), heading},
                              {key("help"), QString()},
                              {key("icon"), QString()},
                              {key("collapsed"), false},
                              {key("visible"), visible},
                              {key("fields"), taken},
                              {key("sections"), QJsonArray()}});
  QJsonObject out = answer;
  out.insert(key("fields"), fields);
  out.insert(key("sections"), sections);
  return out;
}

int wholeRowsHeight(QList<int> bottoms, int rows, int formHeight, int margin, int tolerance) {
  std::sort(bottoms.begin(), bottoms.end());
  QList<int> ends; // each row's lowest bottom
  for (const int bottom : std::as_const(bottoms)) {
    if (!ends.isEmpty() && bottom - ends.last() <= tolerance) {
      ends.last() = bottom;
    } else {
      ends << bottom;
    }
  }
  if (rows <= 0 || ends.size() < rows) {
    return formHeight;
  }
  return std::min(formHeight, ends.at(rows - 1) + margin);
}

int formAreaMinimumHeight(int formHeight, int rowHeight, int headingHeight, int leadingRows) {
  return std::min(formHeight, (kFormRowsInSight + std::max(0, leadingRows)) * rowHeight + headingHeight);
}

QJsonObject libraryFormQuery(const LibraryEdit& edit, const forms::Form* form) {
  QJsonObject library;
  for (const char* name : {"id", "rev", "component", "standard"}) {
    const QString value = edit.library.value(key(name)).toString();
    if (!value.isEmpty()) {
      library.insert(key(name), value);
    }
  }
  if (!edit.config.isEmpty()) {
    library.insert(key("config"), edit.config);
  }
  const QJsonObject values = form != nullptr ? insertParameters(edit, *form) : edit.values;
  return {{key("query"), key("form")}, {key("library"), library}, {key("values"), values}};
}

QJsonObject askForm(LibraryEdit& edit, const forms::Form* form,
                    const std::function<QJsonObject(const QJsonObject&)>& query,
                    const std::function<QString(const QString& row)>& standardOf) {
  const QJsonObject answer = query(libraryFormQuery(edit, form));
  if (failed(answer)) {
    return answer;
  }
  const QString named = standardOf(forms::readForm(answer).row);
  if (named == edit.library.value(key("standard")).toString()) {
    return answer;
  }
  if (named.isEmpty()) {
    edit.library.remove(key("standard"));
  } else {
    edit.library.insert(key("standard"), named);
  }
  return query(libraryFormQuery(edit, form));
}

bool take(LibraryEdit& edit, const QJsonObject& made) {
  const QString name = command(made);
  if (name == key("configure")) {
    const QJsonObject values = made.value(key("values")).toObject();
    for (auto it = values.begin(); it != values.end(); ++it) {
      if (it.value().isNull()) {
        edit.values.remove(it.key());
      } else {
        edit.values.insert(it.key(), it.value());
      }
    }
    return true;
  }
  if (name == key("apply_configuration")) {
    edit.config = made.value(key("name")).toString();
    edit.values = QJsonObject();
    return true;
  }
  return false;
}

void takeMoves(LibraryEdit& edit, const QJsonObject& answer) {
  const QJsonArray moves = answer.value(key("moves")).toArray();
  if (moves.isEmpty()) {
    return;
  }
  const forms::Form form = forms::readForm(answer);
  for (const QJsonValue& value : moves) {
    const QJsonObject move = value.toObject();
    const QString option = move.value(key("option")).toString();
    if (!edit.values.contains(option)) {
      continue;
    }
    // A text as `configure` takes it, not quoted; a number with its unit.
    const forms::Field* field = form.field(option);
    edit.values.insert(option, field != nullptr && field->value.isString() ? field->value
                                                                           : move.value(key("to_expression")));
  }
}

namespace {

// The fields whose value differs between two readings of a form.
void changedFields(const QVector<forms::Field>& fields, const QVector<forms::Section>& sections,
                   const forms::Form& before, QStringList& out) {
  for (const forms::Field& field : fields) {
    const forms::Field* was = before.field(field.name);
    if (was == nullptr || was->value != field.value) {
      out << field.name;
    }
  }
  for (const forms::Section& section : sections) {
    changedFields(section.fields, section.sections, before, out);
  }
}

} // namespace

ByHand byHand(const QJsonObject& made, const forms::Form& before, const forms::Form& after) {
  ByHand out;
  const QString name = command(made);
  if (name == key("configure")) {
    const QJsonObject values = made.value(key("values")).toObject();
    for (auto it = values.begin(); it != values.end(); ++it) {
      (it.value().isNull() ? out.reset : out.set) << it.key();
    }
  } else if (name == key("apply_configuration")) {
    out.set << QString::fromLatin1(kRowByName);
    changedFields(after.fields, after.sections, before, out.set);
  }
  return out;
}

bool takeSize(LibraryEdit& edit, const forms::Form& form, const QJsonObject& size) {
  const LibraryEdit before = edit;
  const bool byRows = form.closed;
  if (byRows) {
    const QString row = size.value(key("config")).toString();
    if (!row.isEmpty() && row != insertConfig(edit, form)) {
      edit.config = row;
    }
  }
  const QJsonObject options = size.value(key("options")).toObject();
  for (auto it = options.begin(); it != options.end(); ++it) {
    const forms::Field* field = form.field(it.key());
    const QString text = it.value().toString();
    // (A number's text comes without its unit.)
    const bool shownNow = field != nullptr && (field->text == text || field->value.toString() == text ||
                                               (field->value.isDouble() && forms::numberText(field->number()) == text));
    if (edit.values.contains(it.key()) ? !shownNow : !byRows && !shownNow) {
      edit.values.insert(it.key(), text);
    }
  }
  return edit.config != before.config || edit.values != before.values;
}

QJsonObject insertParameters(const LibraryEdit& edit, const forms::Form& form) {
  QJsonObject out;
  for (auto it = edit.values.begin(); it != edit.values.end(); ++it) {
    const QJsonValue expression = expressionOf(form, it.key(), it.value());
    if (!expression.isNull()) {
      out.insert(it.key(), expression);
    }
  }
  return out;
}

QString insertConfig(const LibraryEdit& edit, const forms::Form& form) {
  return form.row.isEmpty() ? edit.config : form.row;
}

} // namespace mitcad::componentform
