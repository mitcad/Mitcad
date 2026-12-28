// SPDX-License-Identifier: MIT
#include "SheetLimitInputs.hpp"

#include <algorithm>
#include <cmath>

#include <QCoreApplication>
#include <QObject>

namespace mitcad::cmd {
namespace {

const QString kTimes = QStringLiteral("times");
const QString kLength = QStringLiteral("length");
const QString kManufacturing = QStringLiteral("manufacturing");
const QString kBlankWidth = QStringLiteral("largest_blank_width");
const QString kBlankLength = QStringLiteral("largest_blank_length");
const QString kLongestBend = QStringLiteral("longest_bend");

[[maybe_unused]] constexpr const char* kModeLabels[] = {QT_TRANSLATE_NOOP("Choice", "Times the Thickness"),
                                                        QT_TRANSLATE_NOOP("Choice", "Length")};

QString modeInput(const SheetLimitSize& size) { return QString::fromLatin1(size.field) + QStringLiteral("_as"); }
QString timesInput(const SheetLimitSize& size) { return QString::fromLatin1(size.field) + QStringLiteral("_times"); }
QString lengthInput(const SheetLimitSize& size) { return QString::fromLatin1(size.field) + QStringLiteral("_length"); }

QString plain(double value) { return QString::number(value, 'g', 12); }

bool differs(double now, double before) {
  return std::isfinite(now) && !(std::abs(now - before) <= 1e-9 * std::max({1.0, std::abs(now), std::abs(before)}));
}

InputDef machineLength(const QString& id, const QString& label, const QString& tooltip) {
  InputDef input = valueInput(id, label, ValueKind::Length, QString());
  input.withTooltip(tooltip)
      .withStepMinimum(0.0, true)
      .withAuto([](const CommandState&, const CommandContext&) { return QObject::tr("not checked"); });
  return input;
}

} // namespace

const QVector<SheetLimitSize>& sheetLimitSizes() {
  static const QVector<SheetLimitSize> sizes{
      {"hole_to_bend", QT_TRANSLATE_NOOP("QObject", "Hole to Bend"),
       QT_TRANSLATE_NOOP("QObject", "The least distance from a hole to where a bend starts"), 2.0},
      {"hole_to_edge", QT_TRANSLATE_NOOP("QObject", "Hole to Edge"),
       QT_TRANSLATE_NOOP("QObject", "The least material between a hole and the sheet's edge"), 1.5},
      {"smallest_hole", QT_TRANSLATE_NOOP("QObject", "Smallest Hole"),
       QT_TRANSLATE_NOOP("QObject", "The smallest hole or slot the machine cuts, across it"), 1.0},
      {"smallest_web", QT_TRANSLATE_NOOP("QObject", "Smallest Web"),
       QT_TRANSLATE_NOOP("QObject", "The least material left between two holes"), 1.0}};
  return sizes;
}

QVector<InputDef> sheetLimitInputs() {
  QVector<InputDef> inputs;
  for (const SheetLimitSize& size : sheetLimitSizes()) {
    const QString label = QCoreApplication::translate("QObject", size.label);
    const QString tooltip = QCoreApplication::translate("QObject", size.tooltip);
    const QString mode = modeInput(size);
    InputDef choice = choiceInput(
        mode, label,
        {{kTimes, QStringLiteral("Times the Thickness")}, {kLength, QStringLiteral("Length")}}, kTimes);
    choice.withTooltip(QObject::tr("Whether the size follows the sheet's thickness or is a length of its own"));
    if (inputs.isEmpty()) {
      choice
          .withHeading(QObject::tr("Manufacturing limits"), [](const CommandState&) { return true; },
                       [](const CommandState&, const CommandContext&) {
                         return QObject::tr("For the Manufacturing Check");
                       })
          .withHeadingRemembered(QStringLiteral("sheet_rules.manufacturing"));
    }
    InputDef times = valueInput(timesInput(size), QObject::tr("Thicknesses"), ValueKind::Unitless, plain(size.times));
    times.withTooltip(tooltip).withVisible([mode](const CommandState& state) { return state.choice(mode) != kLength; });
    InputDef length = valueInput(lengthInput(size), QObject::tr("Size"), ValueKind::Length,
                                 plain(size.times) + QStringLiteral(" mm"));
    length.withTooltip(tooltip).withVisible([mode](const CommandState& state) { return state.choice(mode) == kLength; });
    inputs << choice << times << length;
  }
  inputs << machineLength(kBlankWidth, QObject::tr("Largest Blank Width"),
                          QObject::tr("The width of the largest sheet the machine takes; empty: not checked"))
         << machineLength(kBlankLength, QObject::tr("Largest Blank Length"),
                          QObject::tr("The length of the largest sheet the machine takes; empty: not checked"))
         << machineLength(kLongestBend, QObject::tr("Longest Bend"),
                          QObject::tr("The longest bend the press makes; empty: not checked"));
  return inputs;
}

void writeSheetLimits(const CommandState& state, QJsonObject& rules) {
  QJsonObject limits;
  for (const SheetLimitSize& size : sheetLimitSizes()) {
    const QString field = QString::fromLatin1(size.field);
    if (state.choice(modeInput(size)) == kLength) {
      limits.insert(field, QJsonObject{{kLength, state.expression(lengthInput(size))}});
    } else if (state.text(timesInput(size)).trimmed() != plain(size.times)) {
      limits.insert(field, QJsonObject{{kTimes, state.expression(timesInput(size))}});
    }
  }
  const bool width = !state.text(kBlankWidth).trimmed().isEmpty();
  const bool length = !state.text(kBlankLength).trimmed().isEmpty();
  if (width || length) {
    // One side given is a square sheet.
    limits.insert(QStringLiteral("largest_blank"),
                  QJsonObject{{QStringLiteral("width"), state.expression(width ? kBlankWidth : kBlankLength)},
                              {QStringLiteral("length"), state.expression(length ? kBlankLength : kBlankWidth)}});
  }
  if (!state.text(kLongestBend).trimmed().isEmpty()) {
    limits.insert(kLongestBend, state.expression(kLongestBend));
  }
  if (!limits.isEmpty()) {
    rules.insert(kManufacturing, limits);
  }
}

void loadSheetLimits(const QJsonObject& rules, CommandState& state, const CommandContext& context) {
  const QJsonObject limits = rules.value(kManufacturing).toObject();
  for (const SheetLimitSize& size : sheetLimitSizes()) {
    const QJsonObject given = limits.value(QLatin1String(size.field)).toObject();
    const bool asLength = given.contains(kLength);
    state.setChoice(modeInput(size), asLength ? kLength : kTimes);
    state.setText(timesInput(size), plain(size.times));
    if (asLength) {
      loadValue(state, lengthInput(size), given.value(kLength), rules, context);
    } else {
      loadCount(state, timesInput(size), given.value(kTimes), rules, context);
    }
  }
  const QJsonObject blank = limits.value(QStringLiteral("largest_blank")).toObject();
  for (const QString& id : {kBlankWidth, kBlankLength, kLongestBend}) {
    state.setText(id, QString());
  }
  loadValue(state, kBlankWidth, blank.value(QStringLiteral("width")), rules, context);
  loadValue(state, kBlankLength, blank.value(QStringLiteral("length")), rules, context);
  loadValue(state, kLongestBend, limits.value(kLongestBend), rules, context);
}

QStringList sheetLimitValueInputs() {
  QStringList ids;
  for (const SheetLimitSize& size : sheetLimitSizes()) {
    ids << timesInput(size) << lengthInput(size);
  }
  ids << kBlankWidth << kBlankLength << kLongestBend;
  return ids;
}

QStringList sheetLimitChoiceInputs() {
  QStringList ids;
  for (const SheetLimitSize& size : sheetLimitSizes()) {
    ids << modeInput(size);
  }
  return ids;
}

bool sheetLimitsDiffer(const CommandState& state, const QJsonObject& rules) {
  const QJsonObject limits = rules.value(kManufacturing).toObject();
  for (const SheetLimitSize& size : sheetLimitSizes()) {
    const QJsonObject given = limits.value(QLatin1String(size.field)).toObject();
    const bool asLength = given.contains(kLength);
    if ((state.choice(modeInput(size)) == kLength) != asLength ||
        differs(state.value(asLength ? lengthInput(size) : timesInput(size)),
                asLength ? given.value(kLength).toDouble() : given.value(kTimes).toDouble(size.times))) {
      return true;
    }
  }
  const QJsonObject blank = limits.value(QStringLiteral("largest_blank")).toObject();
  const auto machine = [&state](const QString& id, const QJsonValue& was) {
    const bool given = !state.text(id).trimmed().isEmpty();
    return given != was.isDouble() || (given && differs(state.value(id), was.toDouble()));
  };
  return machine(kBlankWidth, blank.value(QStringLiteral("width"))) ||
         machine(kBlankLength, blank.value(QStringLiteral("length"))) ||
         machine(kLongestBend, limits.value(kLongestBend));
}

QJsonObject sheetLimitsAsTexts(const QJsonObject& limits) {
  const auto text = [](QJsonObject& object, const QString& key) {
    if (object.value(key).isDouble()) {
      object.insert(key, plain(object.value(key).toDouble()) + QStringLiteral(" mm"));
    }
  };
  QJsonObject texts = limits;
  text(texts, kLongestBend);
  for (const SheetLimitSize& size : sheetLimitSizes()) {
    const QString field = QString::fromLatin1(size.field);
    if (texts.contains(field)) {
      QJsonObject given = texts.value(field).toObject();
      text(given, kLength);
      texts.insert(field, given);
    }
  }
  const QString blankField = QStringLiteral("largest_blank");
  if (texts.contains(blankField)) {
    QJsonObject blank = texts.value(blankField).toObject();
    text(blank, QStringLiteral("width"));
    text(blank, QStringLiteral("length"));
    texts.insert(blankField, blank);
  }
  return texts;
}

} // namespace mitcad::cmd
