// SPDX-License-Identifier: MIT
#include "FormData.hpp"

#include <algorithm>
#include <cmath>

#include <QCoreApplication>
#include <QJsonArray>
#include <QRegularExpression>

#include "../framework/Numbers.hpp"

namespace mitcad::forms {
namespace {

QString key(const char* text) { return QString::fromLatin1(text); }

QString string(const QJsonObject& json, const char* name) { return json.value(key(name)).toString(); }

bool flag(const QJsonObject& json, const char* name, bool fallback) {
  const QJsonValue value = json.value(key(name));
  return value.isBool() ? value.toBool() : fallback;
}

std::optional<double> number(const QJsonObject& json, const char* name) {
  const QJsonValue value = json.value(key(name));
  if (value.isDouble()) {
    return value.toDouble();
  }
  return std::nullopt;
}

// A range's bound in the field's unit: `<name>_number` where the model
// gives it beside a canonical value, else `<name>`.
std::optional<double> bound(const QJsonObject& allowed, const char* name) {
  const QByteArray inUnit = QByteArray(name) + "_number";
  if (const std::optional<double> value = number(allowed, inUnit.constData())) {
    return value;
  }
  return number(allowed, name);
}

QStringList strings(const QJsonValue& value) {
  QStringList out;
  for (const QJsonValue& item : value.toArray()) {
    out << item.toString();
  }
  return out;
}

Choice readChoice(const QJsonValue& item) {
  Choice choice;
  if (!item.isObject()) {
    // A bare value (a text or a number) in place of an object.
    choice.value = item;
    choice.text = item.isString() ? item.toString() : numberText(item.toDouble());
    return choice;
  }
  const QJsonObject json = item.toObject();
  choice.value = json.value(key("value"));
  choice.text = string(json, "text");
  if (choice.text.isEmpty()) {
    choice.text = choice.value.isString() ? choice.value.toString() : numberText(choice.value.toDouble());
  }
  choice.label = string(json, "label");
  choice.picture = string(json, "picture");
  choice.expression = string(json, "expression");
  return choice;
}

Field readField(const QJsonObject& json) {
  Field field;
  field.name = string(json, "name");
  field.label = string(json, "label");
  field.help = string(json, "help");
  field.type = string(json, "type");
  field.unit = string(json, "unit");
  field.widget = string(json, "widget");
  field.expression = string(json, "expression");
  field.value = json.value(key("value"));
  field.text = string(json, "text");
  if (field.text.isEmpty()) {
    field.text = field.value.isString() ? field.value.toString() : field.expression;
  }
  field.formula = json.value(key("formula")).toString(); // null: none
  field.overridden = flag(json, "overridden", false);
  field.driven = flag(json, "driven", false);
  field.option = flag(json, "option", false);
  field.visible = flag(json, "visible", true);
  field.restrictedBy = strings(json.value(key("restricted_by")));
  field.warnings = strings(json.value(key("warnings")));
  field.perOccurrence = flag(json, "per_occurrence", false);
  // `allowed`: a list of choices (as an array, or an object's `values`),
  // or a range.
  const QJsonValue allowed = json.value(key("allowed"));
  QJsonArray list;
  if (allowed.isArray()) {
    list = allowed.toArray();
  } else if (allowed.isObject() && allowed.toObject().value(key("values")).isArray()) {
    list = allowed.toObject().value(key("values")).toArray();
  }
  for (const QJsonValue& item : list) {
    field.choices << readChoice(item);
  }
  if (allowed.isObject()) {
    const QJsonObject range = allowed.toObject();
    field.min = bound(range, "min");
    field.max = bound(range, "max");
    field.step = bound(range, "step");
    field.minText = string(range, "min_text");
    field.maxText = string(range, "max_text");
  }
  return field;
}

Section readSection(const QJsonObject& json) {
  Section section;
  section.group = string(json, "group");
  section.label = string(json, "label");
  section.help = string(json, "help");
  section.icon = string(json, "icon");
  section.collapsed = flag(json, "collapsed", false);
  section.visible = flag(json, "visible", true);
  for (const QJsonValue& value : json.value(key("fields")).toArray()) {
    section.fields << readField(value.toObject());
  }
  for (const QJsonValue& value : json.value(key("sections")).toArray()) {
    section.sections << readSection(value.toObject());
  }
  return section;
}

bool sectionEmpty(const Section& section) {
  return section.fields.isEmpty() &&
         std::all_of(section.sections.cbegin(), section.sections.cend(), [](const Section& inner) {
           return sectionEmpty(inner);
         });
}

const Field* findField(const QVector<Field>& fields, const QVector<Section>& sections, const QString& name) {
  for (const Field& field : fields) {
    if (field.name == name) {
      return &field;
    }
  }
  for (const Section& section : sections) {
    if (const Field* found = findField(section.fields, section.sections, name)) {
      return found;
    }
  }
  return nullptr;
}

QString fieldLog(const Field& field) {
  QStringList marks{controlName(field.control())};
  if (field.driven) {
    marks << QStringLiteral("by formula");
  }
  if (field.overridden) {
    marks << QStringLiteral("overridden");
  }
  if (field.perOccurrence) {
    marks << QStringLiteral("per occurrence");
  }
  if (!field.binding.isEmpty()) {
    marks << QStringLiteral("bound");
  }
  if (field.unapplied) {
    marks << QStringLiteral("not applied");
  }
  if (!field.visible) {
    marks << QStringLiteral("hidden");
  }
  QString value = field.text;
  if (!field.binding.isEmpty()) {
    value = field.binding;
  } else if (field.control() == Control::CheckBox) {
    value = field.checked() ? QStringLiteral("on") : QStringLiteral("off");
  } else if (const int index = field.choiceIndex(); index >= 0) {
    value = field.choices.at(index).shown();
  }
  return QStringLiteral("%1 = %2 (%3)").arg(field.name, value, marks.join(QStringLiteral(", ")));
}

void sectionLog(const Section& section, QStringList& parts) {
  QStringList fields;
  for (const Field& field : section.fields) {
    fields << fieldLog(field);
  }
  QString head = section.group;
  if (section.collapsed) {
    head += QStringLiteral(", collapsed");
  }
  if (!section.visible) {
    head += QStringLiteral(", hidden");
  }
  parts << QStringLiteral("[%1] %2").arg(head, fields.join(QStringLiteral(", "))).trimmed();
  for (const Section& inner : section.sections) {
    sectionLog(inner, parts);
  }
}

} // namespace

QString Choice::shown() const { return label.isEmpty() ? text : label; }

QString Field::shownLabel() const {
  if (!label.isEmpty()) {
    return label;
  }
  QString shown = name;
  return shown.replace(QLatin1Char('_'), QLatin1Char(' '));
}

Control Field::control() const {
  if (type == QStringLiteral("boolean") || widget == QStringLiteral("checkbox")) {
    return Control::CheckBox;
  }
  if (!choices.isEmpty() || type == QStringLiteral("choice")) {
    return widget == QStringLiteral("pictures") && !choices.isEmpty() ? Control::Pictures : Control::DropDown;
  }
  if (type == QStringLiteral("text")) {
    return Control::Text;
  }
  if (widget == QStringLiteral("slider") && min && max && *max > *min) {
    return Control::Slider;
  }
  if (type == QStringLiteral("integer")) {
    return Control::Spin;
  }
  return Control::Number;
}

double Field::number() const {
  static const QRegularExpression leading(QStringLiteral("^\\s*([-+]?(?:\\d+[.,]?\\d*|[.,]\\d+)(?:[eE][-+]?\\d+)?)"));
  const QRegularExpressionMatch match = leading.match(text);
  if (match.hasMatch()) {
    if (const std::optional<double> parsed = parsePlainNumber(match.captured(1))) {
      return *parsed;
    }
  }
  return value.toDouble();
}

bool Field::checked() const {
  if (value.isBool()) {
    return value.toBool();
  }
  if (value.isDouble()) {
    return value.toDouble() != 0.0;
  }
  const QString shown = text.trimmed();
  return shown == QStringLiteral("1") || shown.compare(QStringLiteral("true"), Qt::CaseInsensitive) == 0;
}

int Field::choiceIndex() const {
  for (int i = 0; i < choices.size(); ++i) {
    const Choice& choice = choices.at(i);
    if (choice.value.isString() && value.isString()) {
      if (choice.value.toString() == value.toString()) {
        return i;
      }
    } else if (choice.value.isDouble() && value.isDouble()) {
      if (std::abs(choice.value.toDouble() - value.toDouble()) <= 1e-9 * std::max(1.0, std::abs(value.toDouble()))) {
        return i;
      }
    }
  }
  // As the model writes the value's text.
  for (int i = 0; i < choices.size(); ++i) {
    if (choices.at(i).text == text) {
      return i;
    }
  }
  return -1;
}

QString Field::shape() const {
  QStringList parts{name,
                    shownLabel(),
                    help,
                    type,
                    unit,
                    controlName(control()),
                    driven ? QStringLiteral("driven") : QStringLiteral("free"),
                    bindable ? QStringLiteral("bindable") : QString(),
                    binding.isEmpty() ? QString() : QStringLiteral("bound")};
  for (const Choice& choice : choices) {
    parts << choice.text << choice.label << choice.picture;
  }
  if (control() == Control::Slider || control() == Control::Spin) {
    parts << numberText(min.value_or(0.0)) << numberText(max.value_or(0.0)) << numberText(step.value_or(0.0));
  }
  return parts.join(QChar(0x1f));
}

QString Section::shownLabel() const {
  if (!label.isEmpty()) {
    return label;
  }
  return group.mid(group.lastIndexOf(QLatin1Char('/')) + 1);
}

bool Form::isEmpty() const {
  return fields.isEmpty() &&
         std::all_of(sections.cbegin(), sections.cend(), [](const Section& section) { return sectionEmpty(section); });
}

const Field* Form::field(const QString& name) const { return findField(fields, sections, name); }

const Row* Form::findRow(const QString& name) const {
  for (const Row& item : rows) {
    if (item.name == name) {
      return &item;
    }
  }
  return nullptr;
}

RowChoice Form::rowChoice() const { return forms::rowChoice(!rows.isEmpty(), closed, rowsByOptions); }

RowChoice rowChoice(bool rows, bool closed, bool rowsByOptions) {
  if (!rows) {
    return RowChoice::None;
  }
  if (!closed) {
    return RowChoice::Preset;
  }
  return rowsByOptions ? RowChoice::Shown : RowChoice::Row;
}

QString rowChooserLabel(RowChoice choice) {
  switch (choice) {
  case RowChoice::Preset:
    return QCoreApplication::translate("ConfigurationRows", "Preset");
  case RowChoice::Row:
    return QCoreApplication::translate("ConfigurationRows", "Row");
  case RowChoice::None:
  case RowChoice::Shown:
    break;
  }
  return {};
}

QString rowChooserTip(RowChoice choice) {
  switch (choice) {
  case RowChoice::Preset:
    return QCoreApplication::translate("ConfigurationRows",
                                       "Choose a preset: it fills in the options' values, which can still be changed");
  case RowChoice::Row:
    return QCoreApplication::translate("ConfigurationRows", "Choose a row: a saved combination of the options' values");
  case RowChoice::None:
  case RowChoice::Shown:
    break;
  }
  return {};
}

QString noRowText(RowChoice choice) {
  switch (choice) {
  case RowChoice::Preset:
    return QCoreApplication::translate("ConfigurationRows", "Custom");
  case RowChoice::Row:
    return QCoreApplication::translate("ConfigurationRows", "No row");
  case RowChoice::None:
  case RowChoice::Shown:
    break;
  }
  return {};
}

QString shownRow(const QString& name, const QString& designation) {
  return designation.trimmed().isEmpty() ? name : designation;
}

QString shownRowTip(const QString& name) {
  return QCoreApplication::translate("ConfigurationRows", "The row these option values choose: %1").arg(name);
}

QString rowChoiceName(RowChoice choice) {
  switch (choice) {
  case RowChoice::Preset:
    return QStringLiteral("preset");
  case RowChoice::Row:
    return QStringLiteral("row");
  case RowChoice::Shown:
    return QStringLiteral("shown");
  case RowChoice::None:
    break;
  }
  return QStringLiteral("none");
}

Form readForm(const QJsonObject& json) {
  Form form;
  for (const QJsonValue& value : json.value(key("fields")).toArray()) {
    form.fields << readField(value.toObject());
  }
  for (const QJsonValue& value : json.value(key("sections")).toArray()) {
    form.sections << readSection(value.toObject());
  }
  for (const QJsonValue& value : json.value(key("rows")).toArray()) {
    const QJsonObject row = value.toObject();
    form.rows << Row{string(row, "name"), string(row, "designation")};
  }
  form.row = json.value(key("row")).toString();
  form.closed = flag(json, "closed", false);
  form.rowsByOptions = flag(json, "rows_by_options", false);
  form.problems = strings(json.value(key("problems")));
  for (const QJsonValue& value : json.value(key("warnings")).toArray()) {
    const QString message = value.toObject().value(key("message")).toString();
    if (!message.isEmpty() && !form.warnings.contains(message)) {
      form.warnings << message;
    }
  }
  return form;
}

namespace {

// Whether a field shown says `text`: its value, or the label of its choice.
bool fieldsShow(const QVector<Field>& fields, const QVector<Section>& sections, const QString& text) {
  const auto says = [&text](const QString& shown) {
    return shown.trimmed().compare(text, Qt::CaseInsensitive) == 0;
  };
  for (const Field& field : fields) {
    if (!field.visible) {
      continue;
    }
    const int choice = field.choiceIndex();
    if (says(field.text) || says(field.value.toString()) ||
        (choice >= 0 && choice < field.choices.size() && says(field.choices.at(choice).label))) {
      return true;
    }
  }
  return std::any_of(sections.cbegin(), sections.cend(), [&text](const Section& section) {
    return section.visible && fieldsShow(section.fields, section.sections, text);
  });
}

} // namespace

QString cardDesignation(const Form& form) {
  const Row* row = form.row.isEmpty() ? nullptr : form.findRow(form.row);
  const QString designation = row != nullptr ? row->designation.trimmed() : QString();
  return designation.isEmpty() || fieldsShow(form.fields, form.sections, designation) ? QString() : designation;
}

bool cardShowsDesignation(const Form& form, const QString& designation) {
  const QString wanted = designation.trimmed();
  if (wanted.isEmpty()) {
    return false;
  }
  const auto same = [&wanted](const QString& shown) {
    return shown.trimmed().compare(wanted, Qt::CaseInsensitive) == 0;
  };
  if (fieldsShow(form.fields, form.sections, wanted)) {
    return true;
  }
  switch (form.rowChoice()) {
  case RowChoice::Shown:
    return same(cardDesignation(form));
  case RowChoice::Preset:
  case RowChoice::Row:
    return !form.row.isEmpty() && same(form.row);
  case RowChoice::None:
    break;
  }
  return false;
}

QJsonObject configureCommand(const QString& name, const QJsonValue& value) {
  return {{QStringLiteral("cmd"), QStringLiteral("configure")}, {QStringLiteral("values"), QJsonObject{{name, value}}}};
}

QJsonObject resetCommand(const QString& name) { return configureCommand(name, QJsonValue(QJsonValue::Null)); }

QJsonObject applyRowCommand(const QString& row) {
  return {{QStringLiteral("cmd"), QStringLiteral("apply_configuration")}, {QStringLiteral("name"), row}};
}

QString quotedText(const QString& text) {
  QString inner = text;
  inner.replace(QLatin1Char('\''), QStringLiteral("''"));
  return QLatin1Char('\'') + inner + QLatin1Char('\'');
}

QJsonValue parameterExpression(const Field& field, const QJsonValue& value) {
  if (value.isNull() || value.isUndefined()) {
    return QJsonValue(QJsonValue::Null);
  }
  // A choice's own constant.
  for (const Choice& choice : field.choices) {
    const bool same = (choice.value.isString() && value.isString() && choice.value.toString() == value.toString()) ||
                      (choice.value.isDouble() && value.isDouble() &&
                       std::abs(choice.value.toDouble() - value.toDouble()) <=
                           1e-9 * std::max(1.0, std::abs(value.toDouble())));
    if (same && !choice.expression.isEmpty()) {
      return choice.expression;
    }
    if (same && choice.value.isString()) {
      return quotedText(choice.value.toString());
    }
  }
  if (value.isBool()) {
    return value.toBool() ? QStringLiteral("1") : QStringLiteral("0");
  }
  if (value.isDouble()) {
    return numberText(value.toDouble());
  }
  const QString text = value.toString();
  if (field.type == QStringLiteral("text") || field.control() == Control::Text ||
      (field.control() == Control::DropDown && field.unit.compare(QStringLiteral("Text"), Qt::CaseInsensitive) == 0)) {
    return quotedText(text);
  }
  return text;
}

QJsonValue typedValue(const Field& field, const QString& typed) {
  const QString trimmed = typed.trimmed();
  if (field.type == QStringLiteral("text") || field.control() == Control::Text) {
    // A text as typed, without the quotes an expression would have.
    if (trimmed.size() >= 2 && trimmed.startsWith(QLatin1Char('\'')) && trimmed.endsWith(QLatin1Char('\''))) {
      return trimmed.mid(1, trimmed.size() - 2);
    }
    return trimmed;
  }
  QString normalized;
  if (const std::optional<double> plain = parsePlainNumber(trimmed, &normalized)) {
    if (field.unit.isEmpty()) {
      return field.type == QStringLiteral("integer") ? QJsonValue(std::round(*plain)) : QJsonValue(*plain);
    }
    return QStringLiteral("%1 %2").arg(normalized, field.unit);
  }
  return trimmed;
}

std::optional<SliderScale> sliderScale(const Field& field) {
  if (!field.min || !field.max || !(*field.max > *field.min)) {
    return std::nullopt;
  }
  SliderScale scale;
  scale.min = *field.min;
  scale.max = *field.max;
  double step = field.step.value_or(0.0);
  if (field.type == QStringLiteral("integer")) {
    step = std::max(1.0, std::round(step));
  }
  scale.positions = 1000;
  scale.increment = (scale.max - scale.min) / scale.positions;
  if (step > 0.0) {
    const double steps = std::floor((scale.max - scale.min) / step + 1e-9);
    if (steps >= 1.0 && steps <= 10000.0) {
      scale.positions = static_cast<int>(steps);
      scale.increment = step;
    }
  }
  return scale;
}

int sliderPosition(const SliderScale& scale, double number) {
  if (!(scale.increment > 0.0)) {
    return 0;
  }
  return std::clamp(static_cast<int>(std::lround((number - scale.min) / scale.increment)), 0, scale.positions);
}

double sliderNumber(const SliderScale& scale, int position) {
  const double number = scale.min + scale.increment * std::clamp(position, 0, scale.positions);
  return std::min(number, scale.max);
}

QJsonValue sliderValue(const Field& field, const SliderScale& scale, int position) {
  const double number = sliderNumber(scale, position);
  if (field.type == QStringLiteral("integer")) {
    return std::round(number);
  }
  if (field.unit.isEmpty()) {
    return number;
  }
  return QStringLiteral("%1 %2").arg(numberText(number), field.unit);
}

QString numberText(double number) {
  // Twelve significant digits: no binary noise of the steps (0.1 * 3).
  QString text = QString::number(number, 'g', 12);
  return text == QStringLiteral("-0") ? QStringLiteral("0") : text;
}

QString controlName(Control control) {
  switch (control) {
  case Control::Number:
    return QStringLiteral("field");
  case Control::Spin:
    return QStringLiteral("spin");
  case Control::Slider:
    return QStringLiteral("slider");
  case Control::CheckBox:
    return QStringLiteral("checkbox");
  case Control::DropDown:
    return QStringLiteral("dropdown");
  case Control::Pictures:
    return QStringLiteral("pictures");
  case Control::Text:
    return QStringLiteral("text");
  }
  return QStringLiteral("field");
}

QString sentence(const QString& message) {
  QString text = message.trimmed();
  if (text.isEmpty()) {
    return text;
  }
  text[0] = text.at(0).toUpper();
  const QChar last = text.back();
  if (last != QLatin1Char('.') && last != QLatin1Char('!') && last != QLatin1Char('?') && last != QChar(0x2026)) {
    text += QLatin1Char('.');
  }
  return text;
}

QString formLog(const Form& form) {
  QStringList parts;
  if (!form.rows.isEmpty()) {
    parts << QStringLiteral("row %1").arg(form.row.isEmpty() ? QStringLiteral("none") : form.row);
  }
  QStringList top;
  for (const Field& field : form.fields) {
    top << fieldLog(field);
  }
  if (!top.isEmpty()) {
    parts << top.join(QStringLiteral(", "));
  }
  for (const Section& section : form.sections) {
    sectionLog(section, parts);
  }
  return parts.isEmpty() ? QStringLiteral("empty") : parts.join(QStringLiteral("; "));
}

} // namespace mitcad::forms
