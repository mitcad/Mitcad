// SPDX-License-Identifier: MIT
// Comparing a flow study's results (mitcad#6123; app/COMMANDS.md "The
// Simulate workspace: flow studies"):
//
// - Compare Results: the kept results and the present one side by side in a
//   table, one curve of all of them in a chart, and a kept result used, given
//   another name or deleted;
// - Parameter Range: one or two of the design's parameters, or the angle and
//   the speed of a static study's Aircraft Load (mitcad#8144), from a first to a
//   last value in steps, solved on a copy of the design on a worker thread;
//   how many steps and how long before the start, the steps as they finish,
//   the best one by a number, and its values put into the design.
//
// Both panels change the design only by their buttons, each an undo step of
// its own: they have Close, no OK.
#include "../MainWindow.hpp"
#include "../framework/Command.hpp"
#include "../framework/CommandSession.hpp"
#include "../framework/Json.hpp"
#include "../framework/LengthUnits.hpp"
#include "../framework/ModelMessages.hpp"
#include "ExperimentalNotice.hpp"
#include "FlowStudyPanels.hpp"
#include "GpuFaultLog.hpp"
#include "SimulationPreferences.hpp"
#include "mcp/LogNames.hpp"

#include <algorithm>
#include <cmath>
#include <exception>
#include <memory>
#include <optional>
#include <utility>

#include <QJsonArray>
#include <QJsonDocument>
#include <QJsonObject>
#include <QStringList>
#include <QThread>
#include <QTimer>
#include <QtLogging>

namespace mitcad {
namespace {

using Choices = QVector<QPair<QString, QString>>;

// The chart's row and its chooser, for a comparison read by `comparison`.
template <typename Read>
InputDef curveChoice(Read comparison) {
  return choiceInput(QStringLiteral("chart"), MainWindow::tr("Chart"), {}, QString())
      .withChoices([comparison](const CommandState& state) {
        Choices choices;
        for (const simulate::FlowCurveChoice& curve : comparison(state).curves()) {
          choices.append(qMakePair(curve.key, curve.label));
        }
        return choices;
      })
      .withHeading(MainWindow::tr("Chart"))
      .withVisible([comparison](const CommandState& state) { return !comparison(state).curves().empty(); })
      .withTooltip(MainWindow::tr("The curve drawn for every result, told apart by its dashes"));
}

void chooseFirstCurve(CommandState& state, const simulate::FlowComparison& comparison) {
  const std::vector<simulate::FlowCurveChoice> curves = comparison.curves();
  const QString chosen = state.choice(QStringLiteral("chart"));
  const bool known = std::any_of(curves.begin(), curves.end(),
                                 [&chosen](const simulate::FlowCurveChoice& curve) { return curve.key == chosen; });
  if (!known) {
    state.setChoice(QStringLiteral("chart"), curves.empty() ? QString() : curves.front().key);
  }
}

// ---------------------------------------------------------------------------
// The range's inputs

// A range's parameter in the panel: `suffix` empty for the first one, "2"
// for the second. Its first and last value have an input for each kind of
// unit, as the design's parameters have.
struct RangeKind {
  simulate::ParameterKind parameter;
  ValueKind kind;
  const char* key;
};
const RangeKind kRangeKinds[] = {{simulate::ParameterKind::Length, ValueKind::Length, "length"},
                                 {simulate::ParameterKind::Angle, ValueKind::Angle, "angle"},
                                 {simulate::ParameterKind::Number, ValueKind::Unitless, "number"},
                                 // An Aircraft Load's speed (mitcad#8144).
                                 {simulate::ParameterKind::None, ValueKind::Unitless, "speed"}};

const RangeKind* rangeKindOf(const QString& unit) {
  if (unit == QLatin1String("m/s")) {
    return &kRangeKinds[3];
  }
  if (unit == QStringLiteral("°")) {
    return &kRangeKinds[1]; // an Aircraft Load's angle, typed as every angle
  }
  if (simulate::parameterKind(unit) == simulate::ParameterKind::None) {
    return nullptr;
  }
  for (const RangeKind& kind : kRangeKinds) {
    if (simulate::parameterKind(unit) == kind.parameter) {
      return &kind;
    }
  }
  return nullptr;
}

// The values of a static study's Aircraft Loads a range takes beside the
// design's parameters (mitcad#8144), as rows of range_parameters: `label` in
// words, `flight` true, the angle in degrees and the speed in m/s, `value`
// null while the aircraft study is not solved. `shown` is the unit the panel
// has the speed in.
QJsonObject flightRow(const QString& load, const char* word, const QString& label, const QString& unit,
                      const QJsonValue& value, const simulate::QuantityUnit& shown) {
  return QJsonObject{{QStringLiteral("name"), load + QLatin1Char('.') + QLatin1String(word)},
                     {QStringLiteral("label"), QStringLiteral("%1: %2").arg(load, label)},
                     {QStringLiteral("unit"), unit},
                     {QStringLiteral("value"), value},
                     {QStringLiteral("flight"), true},
                     {QStringLiteral("shown_unit"), shown.name},
                     {QStringLiteral("shown_size"), shown.size}};
}

QJsonObject rangeParameter(const CommandState& state, const QString& name) {
  for (const QJsonValue& value : state.object(QStringLiteral("range_parameters")).value(QStringLiteral("all")).toArray()) {
    if (str(value.toObject(), "name") == name) {
      return value.toObject();
    }
  }
  return QJsonObject();
}

QString rangeKey(const char* which, const RangeKind& kind, const QString& suffix) {
  return QStringLiteral("%1_%2%3").arg(QString::fromLatin1(which), QString::fromLatin1(kind.key), suffix);
}

// The first and the last value offered for a parameter: a tenth under and
// over its value now, from 0 to 1 for one that is 0.
void offerRange(CommandState& state, const QString& suffix) {
  const QJsonObject parameter = rangeParameter(state, state.choice(QStringLiteral("parameter") + suffix));
  const RangeKind* kind = parameter.isEmpty() ? nullptr : rangeKindOf(str(parameter, "unit"));
  if (kind == nullptr) {
    return;
  }
  // An Aircraft Load's flight (mitcad#8144): a few degrees and a fifth of the
  // speed to both sides of the flight it has, or a usual range while the
  // aircraft study is not solved.
  if (parameter.value(QStringLiteral("flight")).toBool()) {
    const bool angle = kind->kind == ValueKind::Angle;
    const QJsonValue known = parameter.value(QStringLiteral("value"));
    const double size = parameter.value(QStringLiteral("shown_size")).toDouble(1.0);
    const double now = known.toDouble(angle ? 5.0 : 15.0) / size;
    const auto put = [&](const char* which, double value) {
      const QString key = rangeKey(which, *kind, suffix);
      const QString number = QString::number(value, 'g', 3);
      const QString text = angle ? number + QStringLiteral(" deg") : number;
      state.setText(key, text);
      state.setExpression(key, text);
      state.setValue(key, angle ? number.toDouble() * 3.14159265358979323846 / 180.0 : number.toDouble());
    };
    put("first", angle ? now - 3.0 : 0.8 * now);
    put("last", angle ? now + 3.0 : 1.2 * now);
    return;
  }
  // The model's values are in mm and radians; the fields say them in the
  // parameter's own length unit and in degrees.
  const bool angle = kind->kind == ValueKind::Angle;
  const bool length = kind->kind == ValueKind::Length;
  // A unit lengthUnitSize does not know (km) is said in mm.
  const double millimetres = lengthUnitSize(str(parameter, "unit"));
  const QString lengthUnit = millimetres == 1.0 ? QStringLiteral("mm") : str(parameter, "unit");
  const double size = angle ? 3.14159265358979323846 / 180.0 : length ? millimetres : 1.0;
  const double now = parameter.value(QStringLiteral("value")).toDouble() / size;
  const QString unit = length  ? QLatin1Char(' ') + lengthUnit
                       : angle ? QStringLiteral(" deg")
                               : QString();
  const auto put = [&](const char* which, double value) {
    const QString key = rangeKey(which, *kind, suffix);
    const QString text = QString::number(value, 'g', 6) + unit;
    state.setText(key, text);
    state.setExpression(key, text);
    state.setValue(key, value * size);
  };
  put("first", now == 0.0 ? 0.0 : 0.9 * now);
  put("last", now == 0.0 ? 1.0 : 1.1 * now);
}

// The parameters as solve_simulation_range takes them; empty while one is
// not complete.
QJsonArray rangeOf(const CommandState& state) {
  QJsonArray out;
  for (const QString& suffix : {QString(), QStringLiteral("2")}) {
    if (!suffix.isEmpty() && !state.checked(QStringLiteral("second"))) {
      continue;
    }
    const QString name = state.choice(QStringLiteral("parameter") + suffix);
    const QJsonObject parameter = rangeParameter(state, name);
    const RangeKind* kind = parameter.isEmpty() ? nullptr : rangeKindOf(str(parameter, "unit"));
    const double steps = state.value(QStringLiteral("steps") + suffix);
    if (kind == nullptr || !std::isfinite(steps)) {
      return QJsonArray();
    }
    // An Aircraft Load's angle is in degrees and its speed in m/s.
    const double size = !parameter.value(QStringLiteral("flight")).toBool() ? 1.0
                        : kind->kind == ValueKind::Angle
                            ? 180.0 / 3.14159265358979323846
                            : parameter.value(QStringLiteral("shown_size")).toDouble(1.0);
    const double first = size * state.value(rangeKey("first", *kind, suffix));
    const double last = size * state.value(rangeKey("last", *kind, suffix));
    if (!std::isfinite(first) || !std::isfinite(last)) {
      return QJsonArray();
    }
    out.append(QJsonObject{{QStringLiteral("parameter"), name},
                           {QStringLiteral("first"), first},
                           {QStringLiteral("last"), last},
                           {QStringLiteral("steps"), static_cast<int>(std::lround(std::max(0.0, steps)))}});
  }
  return out;
}

} // namespace

// ---------------------------------------------------------------------------
// Compare Results

CommandDef MainWindow::flowCompareCommand() {
  CommandDef def;
  def.id = QStringLiteral("simulate.compare_results");
  def.name = tr("Compare Results");
  def.icon = QStringLiteral("simulate-compare");
  def.tooltip = tr("Shows the current study's kept results and the present one side by side");
  def.keywords = {QStringLiteral("simulation"), QStringLiteral("results"), QStringLiteral("compare"),
                  QStringLiteral("table"), QStringLiteral("kept"), QStringLiteral("chart")};
  def.closeOnly = true;
  const auto comparison = [](const CommandState& state) {
    return simulate::FlowComparison(state.object(QStringLiteral("comparison")));
  };
  const auto hasKept = [](const CommandState& state) { return !state.choice(QStringLiteral("result")).isEmpty(); };
  def.inputs = {
      noteInput(QStringLiteral("table"),
                [this, comparison](const CommandState& state) {
                  InputNote note;
                  const simulate::FlowComparison compared = comparison(state);
                  note.table = compared.table(simulate::unitsFor(lengthUnit()));
                  if (compared.isEmpty()) {
                    note.text = tr("Nothing to compare yet: Keep Result keeps the present result under a name.");
                  } else if (compared.present() == QLatin1String("out_of_date")) {
                    note.text = tr("The present result is out of date and not in the table: Solve brings it back.");
                  }
                  // Rows that differ by more than the design.
                  const QStringList settings = compared.differingSettings();
                  if (!settings.isEmpty()) {
                    note.notice = tr("The results were not solved with the same settings: %1.")
                                      .arg(settings.join(QStringLiteral(", ")));
                    note.noticeLevel = NoticeLevel::Warning;
                  }
                  return note;
                },
                nullptr),
      curveChoice(comparison),
      noteInput(QStringLiteral("curves"),
                [this, comparison](const CommandState& state) {
                  InputNote note;
                  const simulate::FlowComparison compared = comparison(state);
                  note.chart = compared.chart(state.choice(QStringLiteral("chart")), simulate::unitsFor(lengthUnit()));
                  if (compared.rows() > simulate::FlowComparison::chartRows()) {
                    note.text = tr("The chart shows the last %1 results.").arg(simulate::FlowComparison::chartRows());
                  }
                  return note;
                },
                nullptr),
      // What makes some of the numbers less sure, an airflow's unchecked
      // drag among it: said wherever the numbers stand.
      noteInput(QStringLiteral("warnings"),
                [comparison](const CommandState& state) {
                  InputNote note;
                  QStringList lines;
                  for (const QString& warning : comparison(state).warnings()) {
                    lines << modelMessage(warning);
                  }
                  note.notice = lines.join(QLatin1Char('\n'));
                  note.noticeLevel = NoticeLevel::Warning;
                  return note;
                },
                nullptr)
          .withVisible([comparison](const CommandState& state) { return !comparison(state).warnings().isEmpty(); }),
      simulate::experimentalNote(QStringLiteral("comparison")),
      choiceInput(QStringLiteral("result"), tr("Result"), {}, QString())
          .withChoices([comparison](const CommandState& state) {
            Choices choices;
            const simulate::FlowComparison compared = comparison(state);
            for (int row = 0; row < compared.rows(); ++row) {
              if (row != compared.presentRow()) {
                choices.append(qMakePair(compared.rowName(row), compared.rowName(row)));
              }
            }
            return choices;
          })
          .withOnChange([](CommandState& state, const CommandContext&) {
            state.setText(QStringLiteral("name"), state.choice(QStringLiteral("result")));
          })
          .withHeading(tr("Kept result"))
          .withVisible(hasKept)
          .withTooltip(tr("The kept result the buttons below work on")),
      noteInput(
          QStringLiteral("use"),
          [](const CommandState&) {
            InputNote note;
            note.actions = {tr("Use These Values"), tr("Delete")};
            return note;
          },
          [this](int action, const CommandState& state, const CommandContext&) {
            const QString result = state.choice(QStringLiteral("result"));
            if (action == 0) {
              useFlowValues(simulationStudy(), result);
            } else {
              deleteFlowResult(simulationStudy(), result);
            }
          })
          .withFieldColumn()
          .withVisible(hasKept)
          .withTooltip(tr("Puts the kept result's parameter values into the design, or deletes it: one undo step")),
      textInput(QStringLiteral("name"), tr("Name"))
          .withVisible(hasKept)
          .withTooltip(tr("Another name for the kept result: Rename gives it")),
      noteInput(
          QStringLiteral("rename"),
          [](const CommandState& state) {
            InputNote note;
            const QString name = state.text(QStringLiteral("name")).trimmed();
            if (!name.isEmpty() && name != state.choice(QStringLiteral("result"))) {
              note.actions = {tr("Rename")};
            }
            return note;
          },
          [this](int, const CommandState& state, const CommandContext&) {
            renameFlowResult(simulationStudy(), state.choice(QStringLiteral("result")),
                             state.text(QStringLiteral("name")).trimmed());
          })
          .withFieldColumn()
          .withVisible(hasKept)
          .withTooltip(tr("Gives the kept result the name above")),
  };
  const auto fill = [this](CommandState& state) {
    const QString study = simulationStudy();
    const QJsonObject answer = flowQuery("simulation_comparison", study);
    state.setObject(QStringLiteral("comparison"), answer);
    const simulate::FlowComparison compared(answer);
    chooseFirstCurve(state, compared);
    // The chosen result while it is kept; else (deleted, renamed) the last.
    QStringList kept;
    for (int row = 0; row < compared.rows(); ++row) {
      if (row != compared.presentRow()) {
        kept << compared.rowName(row);
      }
    }
    if (!kept.contains(state.choice(QStringLiteral("result")))) {
      state.setChoice(QStringLiteral("result"), kept.isEmpty() ? QString() : kept.last());
      state.setText(QStringLiteral("name"), state.choice(QStringLiteral("result")));
    }
    qInfo().noquote() << QStringLiteral("Flow study comparison: %1, %2 kept, present %3")
                             .arg(study)
                             .arg(kept.size())
                             .arg(compared.present());
  };
  def.init = [fill](CommandState& state, const CommandContext&) { fill(state); };
  def.modelChanged = [fill](CommandState& state, const CommandContext&) { fill(state); };
  // A kept result's row in the Browser opens the panel on it.
  def.editedKind = QStringLiteral("kept result");
  def.load = [fill](const QJsonObject& kept, CommandState& state, const CommandContext&) {
    state.setChoice(QStringLiteral("result"), str(kept, "result"));
    state.setText(QStringLiteral("name"), str(kept, "result"));
    fill(state);
  };
  def.build = [](const CommandState&, const CommandContext&) -> Built { return Built::of(QJsonObject()); };
  def.accept = [](const CommandState&, const CommandContext&) { return true; };
  return def;
}

// ---------------------------------------------------------------------------
// Parameter Range

// A range running: its study, the job prepared on the document's thread with
// its copy of the design, and what the worker brought back.
struct MainWindow::FlowRangeRun {
  QString study;
  std::optional<rust::Box<SimulationRange>> prepared;
  QString error;
  int done = -1; // the steps finished when last looked at
};

CommandDef MainWindow::flowRangeCommand() {
  CommandDef def;
  def.id = QStringLiteral("simulate.flow_range");
  def.name = tr("Parameter Range");
  def.icon = QStringLiteral("simulate-range");
  def.tooltip = tr("Solves the study over a range of a design parameter, on a copy of the design");
  def.keywords = {QStringLiteral("simulation"), QStringLiteral("parameter"), QStringLiteral("range"),
                  QStringLiteral("sweep"), QStringLiteral("optimize"), QStringLiteral("best"),
                  QStringLiteral("steps")};
  def.closeOnly = true;
  const auto comparison = [this](const CommandState& state) {
    return simulate::FlowComparison(state.object(QStringLiteral("range")),
                                    str(m_snapshot.simulationStudy(simulationStudy()), "kind"));
  };
  const auto hasRows = [comparison](const CommandState& state) { return !comparison(state).isEmpty(); };
  const auto addParameter = [&def](const QString& suffix) {
    const auto shown = [suffix](const CommandState& state) {
      return suffix.isEmpty() || state.checked(QStringLiteral("second"));
    };
    InputDef parameter =
        choiceInput(QStringLiteral("parameter") + suffix, tr("Parameter"), {}, QString())
            .withChoices([](const CommandState& state) {
              Choices choices;
              for (const QJsonValue& value :
                   state.object(QStringLiteral("range_parameters")).value(QStringLiteral("all")).toArray()) {
                const QString name = str(value.toObject(), "name");
                const QString label = str(value.toObject(), "label");
                choices.append(qMakePair(name, label.isEmpty() ? name : label));
              }
              return choices;
            })
            .withOnChange([suffix](CommandState& state, const CommandContext&) { offerRange(state, suffix); })
            .withVisible(shown)
            .withTooltip(tr("What takes the values from first to last: a design parameter, or an Aircraft Load's angle or speed"));
    def.inputs.push_back(parameter);
    for (const RangeKind& kind : kRangeKinds) {
      const RangeKind* own = &kind; // of the table, which stays
      const auto ofKind = [suffix, own, shown](const CommandState& state) {
        const QJsonObject chosen = rangeParameter(state, state.choice(QStringLiteral("parameter") + suffix));
        return shown(state) && !chosen.isEmpty() && rangeKindOf(str(chosen, "unit")) == own;
      };
      // A speed's field says its unit, m/s or ft/s.
      const auto labeled = [suffix](const QString& label) {
        return [suffix, label](const CommandState& state) {
          const QJsonObject chosen = rangeParameter(state, state.choice(QStringLiteral("parameter") + suffix));
          return str(chosen, "unit") == QLatin1String("m/s")
                     ? QStringLiteral("%1 (%2)").arg(label, str(chosen, "shown_unit"))
                     : label;
        };
      };
      def.inputs.push_back(valueInput(rangeKey("first", kind, suffix), tr("First"), kind.kind, QStringLiteral("0"))
                               .withLabel(labeled(tr("First")))
                               .withVisible(ofKind)
                               .withoutMakeDefault()
                               .withTooltip(tr("The parameter's value in the first step")));
      def.inputs.push_back(valueInput(rangeKey("last", kind, suffix), tr("Last"), kind.kind, QStringLiteral("0"))
                               .withLabel(labeled(tr("Last")))
                               .withVisible(ofKind)
                               .withoutMakeDefault()
                               .withTooltip(tr("The parameter's value in the last step")));
    }
    def.inputs.push_back(valueInput(QStringLiteral("steps") + suffix, tr("Steps"), ValueKind::Unitless, QStringLiteral("5"))
                             .withVisible(shown)
                             .withStepMinimum(2.0)
                             .withTooltip(tr("How many evenly spaced values, from 2 to 50")));
  };
  addParameter(QString());
  def.inputs.push_back(checkInput(QStringLiteral("second"), tr("Second Parameter"))
                           .withOnChange([](CommandState& state, const CommandContext&) {
                             // Another parameter than the first one.
                             const QString first = state.choice(QStringLiteral("parameter"));
                             for (const QJsonValue& value : state.object(QStringLiteral("range_parameters"))
                                                                .value(QStringLiteral("all"))
                                                                .toArray()) {
                               const QString name = str(value.toObject(), "name");
                               if (state.choice(QStringLiteral("parameter2")).isEmpty() && name != first) {
                                 state.setChoice(QStringLiteral("parameter2"), name);
                                 offerRange(state, QStringLiteral("2"));
                               }
                             }
                           })
                           .withVisible([](const CommandState& state) {
                             return state.object(QStringLiteral("range_parameters"))
                                        .value(QStringLiteral("all"))
                                        .toArray()
                                        .size() > 1;
                           })
                           .withTooltip(tr("Solves every pair of the two parameters' values")));
  addParameter(QStringLiteral("2"));
  // The count of steps and the time before the start; asked again only when
  // the range changes.
  const auto estimated = std::make_shared<std::pair<QByteArray, QJsonObject>>();
  def.inputs.push_back(noteInput(
      QStringLiteral("solve"),
      [this, estimated](const CommandState& state) {
        InputNote note;
        const QString study = simulationStudy();
        if (m_flowRange) {
          // Once canceled, no second Cancel Range (mitcad#6426).
          if (m_flowRangeCanceling) {
            note.text = simulationCancelingText(SimulationWork::Range);
            return note;
          }
          note.text = simulate::rangeSolvingText(m_flowRange->study,
                                                 parseObject((*m_flowRange->prepared)->progress()));
          note.actions = {tr("Cancel Range")};
          return note;
        }
        const QJsonArray parameters = rangeOf(state);
        if (parameters.isEmpty()) {
          return note;
        }
        // A parameter the study does not list yet: the model tells the time
        // of listed ones only, and Solve Range lists it first.
        const QJsonArray listed =
            state.object(QStringLiteral("range_parameters")).value(QStringLiteral("listed")).toArray();
        QStringList added;
        int steps = 1;
        for (const QJsonValue& value : parameters) {
          const QString name = str(value.toObject(), "parameter");
          steps *= value.toObject().value(QStringLiteral("steps")).toInt();
          if (!listed.contains(name)) {
            added << name;
          }
        }
        if (!added.isEmpty()) {
          note.text = simulate::rangeAddsText(steps, added);
          note.actions = {tr("Solve Range")};
          return note;
        }
        const QJsonObject request{{QStringLiteral("query"), QStringLiteral("simulation_range_estimate")},
                            {QStringLiteral("study"), study},
                            {QStringLiteral("parameters"), parameters},
                            {QStringLiteral("gpu"), simulate::gpuAllowed()}};
        const QByteArray key = compactJson(request);
        if (estimated->first != key || estimated->second.value(QStringLiteral("seconds")).isNull()) {
          estimated->first = key;
          try {
            estimated->second = queryObject(request);
          } catch (const std::exception& e) {
            estimated->second = QJsonObject{{QStringLiteral("refused"), errorText(e)}};
          }
        }
        const QJsonObject& estimate = estimated->second;
        if (estimate.contains(QStringLiteral("refused"))) {
          note.notice = str(estimate, "refused");
          note.noticeLevel = NoticeLevel::Error;
          return note;
        }
        note.text = simulate::rangeEstimateText(estimate);
        if (estimate.value(QStringLiteral("note")).isString()) {
          note.text += QLatin1Char('\n') + modelMessage(str(estimate, "note"));
        }
        note.actions = {tr("Solve Range")};
        return note;
      },
      [this](int, const CommandState& state, const CommandContext&) {
        if (m_flowRange) {
          cancelFlowRange();
        } else {
          solveFlowRange(simulationStudy(), rangeOf(state));
        }
      })
                           .withTooltip(tr("Solves the steps one after another on a copy: the design stays as it is")));
  def.inputs.push_back(choiceInput(QStringLiteral("best_by"), tr("Best By"), {}, QString())
                           .withChoices([this, comparison](const CommandState& state) {
                             const QString kind = str(m_snapshot.simulationStudy(simulationStudy()), "kind");
                             Choices choices;
                             for (const QString& name : comparison(state).numberNames()) {
                               choices.append(qMakePair(name, simulate::flowName(name, kind)));
                             }
                             return choices;
                           })
                           .withOnChange([this](CommandState& state, const CommandContext&) { fillFlowRange(state, true); })
                           .withHeading(tr("Steps"))
                           .withVisible(hasRows)
                           .withTooltip(tr("The number the best step is chosen by")));
  def.inputs.push_back(
      choiceInput(QStringLiteral("goal"), tr("Goal"),
                  {{QStringLiteral("highest"), QString::fromLatin1(QT_TRANSLATE_NOOP("Choice", "Highest"))},
                   {QStringLiteral("lowest"), QString::fromLatin1(QT_TRANSLATE_NOOP("Choice", "Lowest"))}},
                  QStringLiteral("highest"))
          .withOnChange([this](CommandState& state, const CommandContext&) { fillFlowRange(state, true); })
          .withVisible(hasRows)
          .withTooltip(tr("Whether the best step has the highest or the lowest number")));
  def.inputs.push_back(noteInput(
                           QStringLiteral("table"),
                           [this, comparison](const CommandState& state) {
                             InputNote note;
                             const QJsonObject range = state.object(QStringLiteral("range"));
                             const simulate::FlowComparison steps = comparison(state);
                             note.table = steps.table(simulate::unitsFor(lengthUnit()),
                                                      range.value(QStringLiteral("best"))
                                                              .toObject()
                                                              .value(QStringLiteral("step"))
                                                              .toInt() -
                                                          1);
                             if (str(range, "ended") == QLatin1String("cancelled")) {
                               note.text = tr("Canceled after %1 of %2 steps.")
                                               .arg(steps.rows())
                                               .arg(range.value(QStringLiteral("steps")).toInt());
                             } else if (range.contains(QStringLiteral("current")) &&
                                        !range.value(QStringLiteral("current")).toBool()) {
                               note.text = tr("The design changed since this range was solved.");
                             }
                             // The steps that failed, each with why.
                             QStringList failures;
                             for (int row = 0; row < steps.rows(); ++row) {
                               if (!steps.rowFailure(row).isEmpty()) {
                                 failures << tr("%1: %2").arg(steps.rowName(row), modelMessage(steps.rowFailure(row)));
                               }
                             }
                             note.notice = failures.join(QLatin1Char('\n'));
                             note.noticeLevel = NoticeLevel::Warning;
                             return note;
                           },
                           nullptr)
                           .withVisible(hasRows));
  def.inputs.push_back(choiceInput(QStringLiteral("step"), tr("Step"), {}, QString())
                           .withChoices([comparison](const CommandState& state) {
                             Choices choices;
                             const simulate::FlowComparison steps = comparison(state);
                             for (int row = 0; row < steps.rows(); ++row) {
                               choices.append(qMakePair(QString::number(row + 1), steps.rowName(row)));
                             }
                             return choices;
                           })
                           .withVisible(hasRows)
                           .withTooltip(tr("The step whose values go into the design; the best one at first")));
  def.inputs.push_back(noteInput(
                           QStringLiteral("use"),
                           [](const CommandState&) {
                             InputNote note;
                             note.actions = {tr("Use These Values")};
                             return note;
                           },
                           [this](int, const CommandState& state, const CommandContext&) {
                             useFlowValues(simulationStudy(), QString(), state.choice(QStringLiteral("step")).toInt());
                           })
                           .withFieldColumn()
                           .withVisible(hasRows)
                           .withTooltip(tr("Puts the step's parameter values into the design: one undo step")));
  def.inputs.push_back(curveChoice(comparison));
  def.inputs.push_back(noteInput(
      QStringLiteral("curves"),
      [this, comparison](const CommandState& state) {
        InputNote note;
        const simulate::FlowComparison steps = comparison(state);
        note.chart = steps.chart(state.choice(QStringLiteral("chart")), simulate::unitsFor(lengthUnit()));
        if (steps.chartLines() > simulate::FlowComparison::chartRows()) {
          const int shown = simulate::FlowComparison::chartRows();
          //: %1 how many, %2 a parameter's name: the chart has a line for each of its values.
          note.text = steps.overSecond().isEmpty()
                          ? tr("The chart shows the last %1 steps.").arg(shown)
                          : tr("The chart shows the last %1 values of %2.").arg(QString::number(shown), steps.overSecond());
        }
        return note;
      },
      nullptr));
  def.inputs.push_back(simulate::experimentalNote(QStringLiteral("range")));
  def.init = [this](CommandState& state, const CommandContext&) {
    fillFlowRange(state, false);
    // The study's own parameters first in the list: the first one offered.
    const QJsonArray all = state.object(QStringLiteral("range_parameters")).value(QStringLiteral("all")).toArray();
    if (!all.isEmpty()) {
      state.setChoice(QStringLiteral("parameter"), str(all.first().toObject(), "name"));
      offerRange(state, QString());
    }
    // The range solved last, as it was asked for.
    const QJsonArray last = state.object(QStringLiteral("range")).value(QStringLiteral("range")).toArray();
    for (qsizetype i = 0; i < last.size() && i < 2; ++i) {
      const QJsonObject asked = last.at(i).toObject();
      const QString suffix = i == 0 ? QString() : QStringLiteral("2");
      const QString name = str(asked, "parameter");
      if (!rangeParameter(state, name).isEmpty()) {
        state.setChoice(QStringLiteral("parameter") + suffix, name);
        offerRange(state, suffix);
        state.setText(QStringLiteral("steps") + suffix, QString::number(asked.value(QStringLiteral("steps")).toInt()));
        state.setChecked(QStringLiteral("second"), i == 1);
      }
    }
    qInfo().noquote() << QStringLiteral("Flow study range panel: %1").arg(simulationStudy());
  };
  def.modelChanged = [this](CommandState& state, const CommandContext&) { fillFlowRange(state, false); };
  def.build = [](const CommandState&, const CommandContext&) -> Built { return Built::of(QJsonObject()); };
  def.accept = [](const CommandState&, const CommandContext&) { return true; };
  return def;
}

QJsonArray MainWindow::aircraftLoadParameters(const QString& study) {
  QJsonArray rows;
  const simulate::QuantityUnit speed = simulate::flowUnit(QStringLiteral("m/s"), simulate::unitsFor(lengthUnit()));
  const QJsonObject own = m_snapshot.simulationStudy(study);
  if (str(own, "kind") != QLatin1String("static")) {
    return rows;
  }
  dropAircraftPicture(); // the forces of an earlier solve
  for (const QJsonValue& value : own.value(QStringLiteral("loads")).toArray()) {
    const QJsonObject load = value.toObject();
    if (str(load, "type") != QLatin1String("aircraft")) {
      continue;
    }
    // Its own flight's values, else the solved flight's.
    const QJsonObject solved =
        aircraftForces(str(load, "study"), QJsonObject()).answer.value(QStringLiteral("solved")).toObject();
    const auto now = [&load, &solved](const char* key) {
      const QJsonValue given = load.value(QLatin1String(key));
      return given.isDouble() ? given : solved.value(QLatin1String(key));
    };
    rows.append(flightRow(str(load, "name"), "angle", tr("Angle of Attack"), QStringLiteral("°"), now("angle"),
                          {QStringLiteral("°"), 1.0}));
    rows.append(flightRow(str(load, "name"), "speed", tr("Speed"), QStringLiteral("m/s"), now("speed"), speed));
  }
  return rows;
}

void MainWindow::fillFlowRange(CommandState& state, bool chosen) {
  const QString study = simulationStudy();
  if (!chosen) {
    // The parameters as the Design parameters section offers them, the
    // study's own first.
    CommandState section;
    fillFlowParameters(section, study);
    const QJsonObject read = section.object(QStringLiteral("flow_parameters"));
    QStringList listed;
    for (const QJsonValue& value : read.value(QStringLiteral("listed")).toArray()) {
      listed << str(value.toObject(), "name");
    }
    QJsonArray own;
    QJsonArray other;
    for (const QJsonValue& value : read.value(QStringLiteral("all")).toArray()) {
      if (rangeKindOf(str(value.toObject(), "unit")) == nullptr) {
        continue;
      }
      if (listed.contains(str(value.toObject(), "name"))) {
        own.append(value);
      } else {
        other.append(value);
      }
    }
    // The values of its Aircraft Loads: no parameters of the design, so
    // nothing has to list them.
    for (const QJsonValue& value : aircraftLoadParameters(study)) {
      own.append(value);
      listed << str(value.toObject(), "name");
    }
    for (const QJsonValue& value : std::as_const(other)) {
      own.append(value);
    }
    state.setObject(QStringLiteral("range_parameters"),
                    {{QStringLiteral("all"), own}, {QStringLiteral("listed"), QJsonArray::fromStringList(listed)}});
  }
  QJsonObject range = flowQuery("simulation_range", study);
  const simulate::FlowComparison steps(range, str(m_snapshot.simulationStudy(study), "kind"));
  QString by = state.choice(QStringLiteral("best_by"));
  const QStringList names = steps.numberNames();
  if (!names.contains(by)) {
    by = names.contains(QStringLiteral("efficiency")) ? QStringLiteral("efficiency") : names.value(0);
    state.setChoice(QStringLiteral("best_by"), by);
    // A static study's first number is a displacement: the smaller the better.
    if (by.endsWith(QLatin1String(".max_displacement"))) {
      state.setChoice(QStringLiteral("goal"), QStringLiteral("lowest"));
    }
  }
  if (!by.isEmpty()) {
    range = flowQuery("simulation_range", study,
                      {{QStringLiteral("best_by"), by},
                       {QStringLiteral("goal"), state.choice(QStringLiteral("goal")) == QLatin1String("lowest")
                                                    ? QStringLiteral("lowest")
                                                    : QStringLiteral("highest")}});
  }
  state.setObject(QStringLiteral("range"), range);
  chooseFirstCurve(state, steps);
  const int best = range.value(QStringLiteral("best")).toObject().value(QStringLiteral("step")).toInt();
  const int step = state.choice(QStringLiteral("step")).toInt();
  if (chosen || step < 1 || step > steps.rows() || m_flowRange) {
    state.setChoice(QStringLiteral("step"), steps.isEmpty() ? QString() : QString::number(std::max(1, best)));
  }
}

bool MainWindow::stopFlowRange() {
  if (!m_flowRange || m_flowRangeCanceling) {
    return false;
  }
  m_flowRangeCanceling = true;
  qInfo().noquote() << QStringLiteral("Flow study %1 range cancelling").arg(m_flowRange->study);
  (*m_flowRange->prepared)->cancel();
  return true;
}

void MainWindow::cancelFlowRange() {
  // Cancel Range disabled until it stops, "Canceling …" at once
  // (mitcad#6426).
  if (stopFlowRange()) {
    const QString text = simulationCancelingText(SimulationWork::Range);
    qInfo().noquote() << QStringLiteral("Simulation work canceling: %1").arg(text);
    showStatus(text, NoticeLevel::Progress);
    updateActions();
    refreshFlowPanel();
  }
}

void MainWindow::solveFlowRange(const QString& study, const QJsonArray& parameters) {
  if (m_flowRange || parameters.isEmpty()) {
    return;
  }
  // One at a time (mitcad#6426): a solve or a meshing that runs first.
  if (m_simulationSolve || m_simulationMeshing) {
    showHint(tr("%1: Cancel Solve stops it.").arg(simulationWorkText()));
    return;
  }
  if (modelBusy()) {
    m_documentSession->whenIdle(this, [this, study, parameters] { solveFlowRange(study, parameters); });
    return;
  }
  // The range takes the parameters the study lists: one chosen here joins
  // them, as in the Design parameters section.
  QStringList names;
  for (const QJsonValue& value :
       flowQuery("simulation_parameters", study).value(QStringLiteral("parameters")).toArray()) {
    names << str(value.toObject(), "name");
  }
  QStringList flights;
  for (const QJsonValue& value : aircraftLoadParameters(study)) {
    flights << str(value.toObject(), "name");
  }
  const qsizetype before = names.size();
  for (const QJsonValue& value : parameters) {
    const QString name = str(value.toObject(), "parameter");
    if (!names.contains(name) && !flights.contains(name)) {
      names << name;
    }
  }
  if (names.size() != before &&
      !runModelCommand({{QStringLiteral("cmd"), QStringLiteral("set_simulation_parameters")},
                        {QStringLiteral("name"), study},
                        {QStringLiteral("parameters"), QJsonArray::fromStringList(names)}})) {
    qInfo().noquote() << QStringLiteral("Flow study %1 range refused: %2").arg(study, logname::text(m_lastError));
    return;
  }
  auto run = std::make_shared<FlowRangeRun>();
  run->study = study;
  const QJsonObject command{{QStringLiteral("cmd"), QStringLiteral("solve_simulation_range")},
                            {QStringLiteral("name"), study},
                            {QStringLiteral("parameters"), parameters},
                            {QStringLiteral("cache"), simulationCacheFolder()},
                            {QStringLiteral("gpu"), simulate::gpuAllowed()}};
  try {
    run->prepared.emplace(idleDocument().prepare_simulation_range(rustStr(compactJson(command))));
  } catch (const std::exception& e) {
    qInfo().noquote() << QStringLiteral("Flow study %1 range refused: %2").arg(study, logname::text(modelText(e)));
    showStatus(errorText(e), NoticeLevel::Error);
    return;
  }
  m_flowRange = run;
  m_flowRangeStudy = study;
  m_flowRangeOf = {study, simulationIdentity(study)};
  m_flowRangeCanceling = false;
  updateActions(); // Solve is its Cancel Range (mitcad#6426)
  qInfo().noquote() << QStringLiteral("Flow study %1 range started: %2")
                           .arg(study, QString::fromUtf8(QJsonDocument(parameters).toJson(QJsonDocument::Compact)));
  auto* timer = new QTimer(this);
  timer->setInterval(250);
  connect(timer, &QTimer::timeout, this, [this, run] {
    if (m_flowRange != run) {
      return; // let go with its design (detachSimulationWork)
    }
    run->study = simulationWorkName(m_flowRangeStudy, m_flowRangeOf);
    const QJsonObject progress = parseObject((*run->prepared)->progress());
    // Cancel beside it (mitcad#6426).
    showSimulationProgress(simulate::rangeSolvingText(run->study, progress), SimulationWork::Range);
    const int done = progress.value(QStringLiteral("done")).toInt();
    if (done != run->done) {
      run->done = done;
      qInfo().noquote() << QStringLiteral("Flow study %1 range progress: %2 of %3")
                               .arg(run->study)
                               .arg(done)
                               .arg(progress.value(QStringLiteral("steps")).toInt());
      refreshFlowPanel(); // the finished steps in the open panel's table
    }
  });
  QThread* thread = QThread::create([run] {
    try {
      // The answer is read from the session by the panel (simulation_range).
      static_cast<void>((*run->prepared)->run());
    } catch (const std::exception& e) {
      run->error = modelText(e);
    }
  });
  thread->setObjectName(QStringLiteral("simulation range"));
  keepSimulationThread(thread); // waited for when the window closes (mitcad#6426)
  connect(thread, &QThread::finished, this, [this, run, thread, timer] {
    timer->stop();
    timer->deleteLater();
    thread->deleteLater();
    if (m_flowRange != run) { // its design closed before it stopped
      qInfo().noquote() << QStringLiteral("Flow study %1 range ended after its design closed").arg(run->study);
      return;
    }
    const bool gone = m_flowRangeStudy.isEmpty(); // its study was deleted (mitcad#7414)
    run->study = gone ? m_flowRangeOf.name : m_flowRangeStudy;
    m_flowRange.reset();
    m_flowRangeStudy.clear();
    m_flowRangeCanceling = false;
    updateActions();
    refreshFlowPanel();
    simulate::logGpuFault(run->study); // the device's own error (mitcad#3882)
    if (!run->error.isEmpty()) {
      qInfo().noquote() << QStringLiteral("Flow study %1 range stopped: %2").arg(run->study, logname::text(run->error));
      showStatus(userText(run->error), NoticeLevel::Error);
      return;
    }
    if (gone) {
      qInfo().noquote() << QStringLiteral("Flow study %1 range ended after its study was deleted").arg(run->study);
      showStatus(simulationGoneText(run->study), NoticeLevel::Information);
      return;
    }
    const QJsonObject range = flowQuery("simulation_range", run->study);
    const int rows = static_cast<int>(range.value(QStringLiteral("rows")).toArray().size());
    qInfo().noquote() << QStringLiteral("Flow study %1 range %2: %3 step(s)")
                             .arg(run->study, str(range, "ended"))
                             .arg(rows);
    if (str(range, "ended") == QLatin1String("cancelled")) {
      showStatus(tr("%1's range was canceled: its %n finished step(s) are kept.", nullptr, rows).arg(run->study),
                 NoticeLevel::Information);
    } else {
      showStatus(tr("%1's range is solved: Parameter Range shows its steps.").arg(run->study), NoticeLevel::Success);
    }
  });
  timer->start();
  thread->start();
  refreshFlowPanel();
}

} // namespace mitcad
