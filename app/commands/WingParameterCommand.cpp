// SPDX-License-Identifier: MIT
// Wing Parameter (mitcad#7785, app/command-notes/wing-parameter.md): makes and
// edits a Measured Parameter for a value of a Wing or a Wing Structure. Apart
// from Measured Parameter's own panel, whose picks need the view, so that the
// unit test wing_parameter runs it (mitcad#7926).
#include "WingParameterCommand.hpp"

#include <algorithm>
#include <exception>

#include <QCoreApplication>
#include <QJsonArray>
#include <QJsonObject>
#include <QJsonValue>
#include <QLatin1String>
#include <QObject>
#include <QPair>
#include <QVector>

#include "FeatureComponent.hpp"

namespace mitcad {
namespace {

using Choices = QVector<QPair<QString, QString>>;

// (Not str() of framework/Json.hpp, which needs the bridge.)
QString textOf(const QJsonObject& object, const char* key) { return object.value(QLatin1String(key)).toString(); }

const QString kValue = QStringLiteral("value");
const QString kNote = QStringLiteral("parameter_note");
// State texts, not inputs: the edited parameter's name, and its line in the
// note.
const QString kParameter = QStringLiteral("parameter");
const QString kParameterLine = QStringLiteral("parameter_line");
const QString kWing = QStringLiteral("wing");
const QString kName = QStringLiteral("name");
const QString kMeaning = QStringLiteral("meaning");
// State texts and objects, not inputs: the name proposed last, the names
// taken, and the wings of the component.
const QString kProposed = QStringLiteral("proposed");
const QString kTaken = QStringLiteral("taken");
const QString kWings = QStringLiteral("wings");

// A value of a wing: its key in the model, its choice, and what it is.
struct WingValue {
  const char* key;
  const char* label;
  const char* meaning;
  bool ofStructure;
};

constexpr WingValue kWingValues[] = {
    {"wingspan", QT_TRANSLATE_NOOP("Choice", "Span"),
     QT_TRANSLATE_NOOP("WingParameter", "Seen from the front, with the wingtips; of the halves the wing has"), false},
    {"planform_area", QT_TRANSLATE_NOOP("Choice", "Planform area"),
     QT_TRANSLATE_NOOP("WingParameter", "Seen from above, without the wingtips; of the halves the wing has"), false},
    {"aspect_ratio", QT_TRANSLATE_NOOP("Choice", "Aspect ratio"),
     QT_TRANSLATE_NOOP("WingParameter", "Of the whole wing, both halves, without the wingtips; no unit"), false},
    {"mean_aerodynamic_chord", QT_TRANSLATE_NOOP("Choice", "Mean aerodynamic chord"),
     QT_TRANSLATE_NOOP("WingParameter", "Without the wingtips"), false},
    {"rib_count", QT_TRANSLATE_NOOP("Choice", "Number of ribs"),
     QT_TRANSLATE_NOOP("WingParameter", "Of the halves that have the structure; no unit"), true},
    {"spar_length", QT_TRANSLATE_NOOP("Choice", "Total spar length"),
     QT_TRANSLATE_NOOP("WingParameter", "Along the axes of all spars, of the halves that have the structure"), true},
    {"structure_volume", QT_TRANSLATE_NOOP("Choice", "Structure volume"),
     QT_TRANSLATE_NOOP("WingParameter", "Of the structure's bodies, each once, without the wing they are made in"), true},
    {"structure_mass", QT_TRANSLATE_NOOP("Choice", "Structure mass"),
     QT_TRANSLATE_NOOP("WingParameter", "In kilograms, as a plain number: the bodies' volumes by their materials"), true},
    {"center_of_gravity_x", QT_TRANSLATE_NOOP("Choice", "Center of gravity X"),
     QT_TRANSLATE_NOOP("WingParameter", "Of the structure, in the coordinates of its component"), true},
    {"center_of_gravity_y", QT_TRANSLATE_NOOP("Choice", "Center of gravity Y"),
     QT_TRANSLATE_NOOP("WingParameter", "Of the structure, in the coordinates of its component"), true},
    {"center_of_gravity_z", QT_TRANSLATE_NOOP("Choice", "Center of gravity Z"),
     QT_TRANSLATE_NOOP("WingParameter", "Of the structure, in the coordinates of its component"), true}};

QJsonArray wingsOf(const CommandState& state) {
  return state.object(kWings).value(QStringLiteral("wings")).toArray();
}

bool structureChosen(const CommandState& state) {
  const QString chosen = state.choice(kWing);
  const QJsonArray wings = wingsOf(state);
  return std::any_of(wings.begin(), wings.end(), [&chosen](const QJsonValue& value) {
    const QJsonObject wing = value.toObject();
    return textOf(wing, "uid") == chosen && textOf(wing, "type") == QStringLiteral("wing_structure");
  });
}

Choices wingChoices(const CommandState& state) {
  Choices choices;
  for (const QJsonValue& value : wingsOf(state)) {
    choices.append(qMakePair(textOf(value.toObject(), "uid"), textOf(value.toObject(), "name")));
  }
  return choices;
}

Choices wingValueChoices(const CommandState& state) {
  const bool structure = structureChosen(state);
  Choices choices;
  for (const WingValue& value : kWingValues) {
    if (structure || !value.ofStructure) {
      choices.append(qMakePair(QString::fromLatin1(value.key), QString::fromLatin1(value.label)));
    }
  }
  return choices;
}

// The Wings and Wing Structures of `component`, whose timeline a Measured
// Parameter of theirs is in.
void readWings(CommandState& state, const QString& component, const CommandContext& context) {
  QJsonArray wings;
  try {
    const QJsonObject timeline = context.queryObject({{QStringLiteral("query"), QStringLiteral("timeline")}});
    for (const QJsonValue& value : timeline.value(QStringLiteral("features")).toArray()) {
      const QJsonObject feature = value.toObject();
      const QString type = textOf(feature, "type");
      if ((type == QStringLiteral("wing") || type == QStringLiteral("wing_structure")) &&
          feature.value(QStringLiteral("component")).toString(QStringLiteral("C0")) == component) {
        wings.append(feature);
      }
    }
  } catch (const std::exception&) {
    // None to choose then.
  }
  state.setObject(kWings, {{QStringLiteral("wings"), wings}});
}

// The names that parameters have already.
void readTaken(CommandState& state, const CommandContext& context) {
  QJsonArray taken;
  try {
    for (const QJsonValue& value : context.queryArray(QStringLiteral("parameters"))) {
      taken.append(textOf(value.toObject(), "name"));
    }
  } catch (const std::exception&) {
    // The model says so when the parameter is added.
  }
  state.setObject(kTaken, {{QStringLiteral("names"), taken}});
}

// The first free name of the chosen value's kind ("wingspan1") in the Name
// field, unless a name of the user's own is there.
void proposeName(CommandState& state) {
  const QString typed = state.text(kName).trimmed();
  if (!typed.isEmpty() && typed != state.text(kProposed)) {
    return;
  }
  const QJsonArray taken = state.object(kTaken).value(QStringLiteral("names")).toArray();
  const QString base = state.choice(kValue);
  int number = 1;
  while (taken.contains(QJsonValue(base + QString::number(number)))) {
    ++number;
  }
  const QString proposed = base + QString::number(number);
  state.setText(kProposed, proposed);
  state.setText(kName, proposed);
}

// A value the chosen wing has: a Wing alone has no ribs and no mass.
void keepValue(CommandState& state) {
  const Choices choices = wingValueChoices(state);
  const QString chosen = state.choice(kValue);
  if (!std::any_of(choices.cbegin(), choices.cend(), [&chosen](const auto& choice) { return choice.first == chosen; })) {
    state.setChoice(kValue, choices.first().first);
  }
}

bool editsParameter(const CommandState& state) { return !state.text(kParameter).isEmpty(); }

} // namespace

QString measuredParameterLine(const QString& parameter, const CommandContext& context) {
  QString shown;
  for (const QJsonValue& value : context.query({{QStringLiteral("query"), QStringLiteral("parameters")}}).toArray()) {
    const QJsonObject found = value.toObject();
    if (found.value(QStringLiteral("name")).toString() == parameter) {
      shown = found.value(QStringLiteral("text")).toString();
      break;
    }
  }
  return shown.isEmpty() ? QObject::tr("Parameter %1, read-only").arg(parameter)
                         : QObject::tr("Parameter %1 = %2, read-only").arg(parameter, shown);
}

CommandDef wingParameterCommand() {
  CommandDef def;
  def.id = QStringLiteral("inspect.wing_parameter");
  def.name = QObject::tr("Wing Parameter");
  def.icon = QStringLiteral("parameters");
  def.tooltip = QObject::tr("Keeps a wing's span, area or mass in a read-only parameter for formulas");
  def.keywords = {QStringLiteral("wing"),         QStringLiteral("span"), QStringLiteral("wing area"),
                  QStringLiteral("aspect ratio"), QStringLiteral("mass"), QStringLiteral("center of gravity"),
                  QStringLiteral("parameter")};
  def.featureType = QStringLiteral("measured_parameter");
  def.inputs = {
      choiceInput(kWing, QObject::tr("Wing"), {}, QString())
          .withChoices(wingChoices)
          .withOnChange([](CommandState& state, const CommandContext&) {
            keepValue(state);
            proposeName(state);
          })
          .withTooltip(QObject::tr("A Wing, or a Wing Structure, which has the wing's values and its own")),
      choiceInput(kValue, QObject::tr("Value"), {}, QString::fromLatin1(kWingValues[0].key))
          .withChoices(wingValueChoices)
          .withOnChange([](CommandState& state, const CommandContext&) { proposeName(state); })
          .withTooltip(QObject::tr("Which value of the wing the parameter keeps")),
      // What the value counts.
      noteInput(
          kMeaning,
          [](const CommandState& state) {
            InputNote note;
            const QString chosen = state.choice(kValue);
            for (const WingValue& value : kWingValues) {
              if (chosen == QLatin1String(value.key)) {
                note.text = QCoreApplication::translate("WingParameter", value.meaning);
              }
            }
            return note;
          },
          nullptr),
      textInput(kName, QObject::tr("Name"))
          .withVisible([](const CommandState& state) { return !editsParameter(state); })
          .withTooltip(QObject::tr("The parameter's name, as later features' formulas use it")),
      noteInput(
          kNote, [](const CommandState& state) { return InputNote{state.text(kParameterLine), {}, {}}; }, nullptr)
          .withVisible(editsParameter),
  };
  def.init = [](CommandState& state, const CommandContext& context) {
    readWings(state, cmd::activeComponentUid(context), context);
    readTaken(state, context);
    // The newest Wing Structure, else the newest Wing.
    QString chosen;
    QString chosenType;
    for (const QJsonValue& value : wingsOf(state)) {
      const QString type = textOf(value.toObject(), "type");
      if (chosen.isEmpty() || type == QStringLiteral("wing_structure") || type == chosenType) {
        chosen = textOf(value.toObject(), "uid");
        chosenType = type;
      }
    }
    state.setChoice(kWing, chosen);
    keepValue(state);
    proposeName(state);
  };
  def.build = [](const CommandState& state, const CommandContext&) {
    const QString wing = state.choice(kWing);
    if (wing.isEmpty()) {
      // Nothing is wrong yet (docs/ui/feedback.md): a hint, OK off.
      return Built::asking(QObject::tr("This component has no wing. Make one with Wing first."), kWing);
    }
    // A new parameter gets its value from the feature.
    QString parameter = state.text(kParameter);
    if (parameter.isEmpty()) {
      const QString name = state.text(kName).trimmed();
      if (name.isEmpty()) {
        return Built::asking(QObject::tr("Type a name for the parameter"), kName);
      }
      parameter = name + QStringLiteral(" = 0");
    }
    return Built::of(QJsonObject{{QStringLiteral("type"), QStringLiteral("measured_parameter")},
                                 {QStringLiteral("parameter"), parameter},
                                 {QStringLiteral("value"), state.choice(kValue)},
                                 {QStringLiteral("wing"), wing}});
  };
  def.canEdit = [](const QJsonObject& feature) { return !textOf(feature, "wing").isEmpty(); };
  def.load = [](const QJsonObject& feature, CommandState& state, const CommandContext& context) {
    QString owner = cmd::activeComponentUid(context);
    try {
      if (feature.contains(QStringLiteral("uid"))) {
        owner = context
                    .queryObject({{QStringLiteral("query"), QStringLiteral("feature")},
                                  {QStringLiteral("uid"), feature.value(QStringLiteral("uid"))}})
                    .value(QStringLiteral("component"))
                    .toString(QStringLiteral("C0"));
      }
    } catch (const std::exception&) {
      // The active component's wings then.
    }
    readWings(state, owner, context);
    const QString parameter = textOf(feature, "parameter");
    state.setText(kParameter, parameter);
    state.setChoice(kWing, textOf(feature, "wing"));
    state.setChoice(kValue, textOf(feature, "value"));
    state.setText(kParameterLine, measuredParameterLine(parameter, context));
  };
  def.describe = [](const CommandState& state, const CommandContext& context) {
    return QStringLiteral("Wing parameter %1: %2 of %3")
        .arg(editsParameter(state) ? state.text(kParameter) : state.text(kName).trimmed(), state.choice(kValue),
             context.featureName(state.choice(kWing)));
  };
  return def;
}

} // namespace mitcad
