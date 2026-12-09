// SPDX-License-Identifier: MIT
// The Hole panel's user presets (mitcad#3865): HolePresets.hpp.
#include "HolePresets.hpp"

#include <cmath>

#include <QCoreApplication>
#include <QJsonDocument>
#include <QJsonValue>
#include <QObject>
#include <QSettings>

namespace mitcad::cmd {

namespace {

// Where the presets are kept: one JSON array, each preset
// {"name": …, "settings": holePresetOf(…)}.
const QString kPresetsKey = QStringLiteral("hole/user_presets");
constexpr int kNameLength = 60;
constexpr double kPi = 3.14159265358979323846;
constexpr double kDegree = kPi / 180.0;

// A number as a field shows it: at most 6 decimals, no trailing zeros.
QString plainNumber(double value) {
  QString text = QString::number(value, 'f', 6);
  while (text.contains(QLatin1Char('.')) && (text.endsWith(QLatin1Char('0')) || text.endsWith(QLatin1Char('.')))) {
    text.chop(1);
  }
  return text == QStringLiteral("-0") ? QStringLiteral("0") : text;
}

} // namespace

QVector<HolePresetField> holePresetFields(const QVector<InputDef>& inputs, const QSet<QString>& leftOut) {
  QVector<HolePresetField> fields;
  QSet<QString> seen;
  for (const InputDef& input : inputs) {
    const bool kept = input.type == InputDef::Type::Choice || input.type == InputDef::Type::Check ||
                      input.type == InputDef::Type::Value;
    if (!kept || input.id.isEmpty() || leftOut.contains(input.id) || seen.contains(input.id)) {
      continue;
    }
    seen.insert(input.id);
    fields.append({input.id, input.type, input.valueKind});
  }
  return fields;
}

QJsonObject holePresetOf(const CommandState& state, const QVector<HolePresetField>& fields) {
  QJsonObject choices;
  QJsonObject checks;
  QJsonObject values;
  for (const HolePresetField& field : fields) {
    switch (field.type) {
    case InputDef::Type::Choice:
      if (!state.choice(field.id).isEmpty()) {
        choices.insert(field.id, state.choice(field.id));
      }
      break;
    case InputDef::Type::Check:
      checks.insert(field.id, state.checked(field.id));
      break;
    case InputDef::Type::Value: {
      const double value = state.value(field.id);
      if (!std::isfinite(value)) {
        break;
      }
      // The physical value with its unit (mm, degrees), not the text.
      if (field.kind == ValueKind::Length) {
        values.insert(field.id, QJsonObject{{QStringLiteral("value"), value}, {QStringLiteral("unit"), QStringLiteral("mm")}});
      } else if (field.kind == ValueKind::Angle) {
        values.insert(field.id, QJsonObject{{QStringLiteral("value"), std::round(value / kDegree * 1e9) / 1e9},
                                            {QStringLiteral("unit"), QStringLiteral("deg")}});
      } else {
        values.insert(field.id, QJsonObject{{QStringLiteral("value"), value}, {QStringLiteral("unit"), QString()}});
      }
      break;
    }
    default:
      break;
    }
  }
  return {{QStringLiteral("choices"), choices}, {QStringLiteral("checks"), checks}, {QStringLiteral("values"), values}};
}

QString holePresetValueText(const QJsonObject& stored, ValueKind kind, const CommandContext& model, double& value) {
  const QJsonValue number = stored.value(QStringLiteral("value"));
  if (!number.isDouble() || !std::isfinite(number.toDouble())) {
    return {};
  }
  const double given = number.toDouble();
  const QString unit = stored.value(QStringLiteral("unit")).toString();
  if (kind == ValueKind::Length) {
    double mm = 0.0;
    if (unit == QStringLiteral("mm")) {
      mm = given;
    } else if (unit == QStringLiteral("in")) {
      mm = given * 25.4;
    } else {
      return {};
    }
    value = mm;
    return plainNumber(mm / model.unitMillimetres()) + QLatin1Char(' ') + model.lengthUnit();
  }
  if (kind == ValueKind::Angle) {
    double degrees = 0.0;
    if (unit == QStringLiteral("deg")) {
      degrees = given;
    } else if (unit == QStringLiteral("rad")) {
      degrees = given / kDegree;
    } else {
      return {};
    }
    value = degrees * kDegree;
    return plainNumber(degrees) + QChar(0x00B0);
  }
  if (!unit.isEmpty()) {
    return {};
  }
  value = given;
  return plainNumber(given);
}

QStringList applyHolePreset(const QJsonObject& preset, const QVector<HolePresetField>& fields, CommandState& state,
                            const CommandContext& model) {
  const QJsonObject choices = preset.value(QStringLiteral("choices")).toObject();
  const QJsonObject checks = preset.value(QStringLiteral("checks")).toObject();
  const QJsonObject values = preset.value(QStringLiteral("values")).toObject();
  QStringList set;
  // The choices and checks first: they say what the values are for.
  for (const HolePresetField& field : fields) {
    if (field.type == InputDef::Type::Choice && choices.value(field.id).isString()) {
      state.setChoice(field.id, choices.value(field.id).toString());
      set << field.id;
    } else if (field.type == InputDef::Type::Check && checks.value(field.id).isBool()) {
      state.setChecked(field.id, checks.value(field.id).toBool());
      set << field.id;
    }
  }
  for (const HolePresetField& field : fields) {
    if (field.type != InputDef::Type::Value || !values.value(field.id).isObject()) {
      continue;
    }
    double value = 0.0;
    const QString text = holePresetValueText(values.value(field.id).toObject(), field.kind, model, value);
    if (text.isEmpty()) {
      continue;
    }
    state.setText(field.id, text);
    state.setExpression(field.id, text);
    state.setValue(field.id, value);
    set << field.id;
  }
  return set;
}

QString holePresetNameProblem(const QString& name, const QStringList& names, const QString& renaming) {
  const QString trimmed = name.trimmed();
  if (trimmed.isEmpty()) {
    return QObject::tr("Enter a name for the preset");
  }
  if (trimmed.size() > kNameLength) {
    return QObject::tr("Use a shorter name, at most %1 characters").arg(kNameLength);
  }
  if (trimmed.startsWith(QStringLiteral("__"))) {
    return QObject::tr("Start the name with a letter or a digit");
  }
  for (const QString& other : names) {
    if (other.compare(trimmed, Qt::CaseInsensitive) == 0 && other != renaming) {
      return QObject::tr("Another preset has this name; choose another");
    }
  }
  return {};
}

QVector<QPair<QString, QString>> holePresetChoices(const QStringList& names, const QString& noPreset) {
  // Only the built-in entry is translated; a preset's name is the user's
  // own text (mitcad#3934).
  QVector<QPair<QString, QString>> options{{noPreset, QCoreApplication::translate("Choice", "None")}};
  for (const QString& name : names) {
    options.append({name, name});
  }
  return options;
}

HolePresetStore::HolePresetStore(QSettings& settings) : m_settings(settings) {}

QJsonArray HolePresetStore::read() const {
  const QByteArray text = m_settings.value(kPresetsKey).toByteArray();
  return text.isEmpty() ? QJsonArray() : QJsonDocument::fromJson(text).array();
}

void HolePresetStore::write(const QJsonArray& presets) {
  m_settings.setValue(kPresetsKey, QString::fromUtf8(QJsonDocument(presets).toJson(QJsonDocument::Compact)));
  m_settings.sync();
}

QStringList HolePresetStore::names() const {
  QStringList names;
  for (const QJsonValue& value : read()) {
    const QString name = value.toObject().value(QStringLiteral("name")).toString();
    if (!name.isEmpty()) {
      names << name;
    }
  }
  return names;
}

QJsonObject HolePresetStore::preset(const QString& name) const {
  for (const QJsonValue& value : read()) {
    const QJsonObject entry = value.toObject();
    if (entry.value(QStringLiteral("name")).toString() == name) {
      return entry.value(QStringLiteral("settings")).toObject();
    }
  }
  return {};
}

void HolePresetStore::save(const QString& name, const QJsonObject& settings) {
  QJsonArray presets = read();
  const QJsonObject entry{{QStringLiteral("name"), name}, {QStringLiteral("settings"), settings}};
  for (int i = 0; i < presets.size(); ++i) {
    if (presets.at(i).toObject().value(QStringLiteral("name")).toString() == name) {
      presets.replace(i, entry);
      write(presets);
      return;
    }
  }
  presets.append(entry);
  write(presets);
}

bool HolePresetStore::rename(const QString& from, const QString& to) {
  QJsonArray presets = read();
  int at = -1;
  for (int i = 0; i < presets.size(); ++i) {
    const QString name = presets.at(i).toObject().value(QStringLiteral("name")).toString();
    if (name == to && to != from) {
      return false;
    }
    if (name == from) {
      at = i;
    }
  }
  if (at < 0) {
    return false;
  }
  QJsonObject entry = presets.at(at).toObject();
  entry.insert(QStringLiteral("name"), to);
  presets.replace(at, entry);
  write(presets);
  return true;
}

bool HolePresetStore::remove(const QString& name) {
  QJsonArray presets = read();
  for (int i = 0; i < presets.size(); ++i) {
    if (presets.at(i).toObject().value(QStringLiteral("name")).toString() == name) {
      presets.removeAt(i);
      write(presets);
      return true;
    }
  }
  return false;
}

} // namespace mitcad::cmd
