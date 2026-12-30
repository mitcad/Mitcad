// SPDX-License-Identifier: MIT
// The crossover of a loudspeaker study (mitcad#7998,
// app/command-notes/simulate-loudspeaker.md, "The crossover"): Crossover (the
// driver groups and the filters as rows, the level, phase and
// impedance through them drawn as they are typed, the parts into the bill of
// materials), Fit to Target and Save Response. The calculation is the
// model's: this file only makes its rows.
#include "../MainWindow.hpp"
#include "../framework/Command.hpp"
#include "../framework/CommandSession.hpp"
#include "../framework/DialogFolders.hpp"
#include "../framework/Dialogs.hpp"
#include "../framework/Json.hpp"
#include "../framework/ModelMessages.hpp"
#include "../mcp/LogNames.hpp"
#include "ExperimentalNotice.hpp"
#include "LoudspeakerText.hpp"
#include "SimulationUnits.hpp"

#include <algorithm>
#include <cmath>
#include <exception>
#include <memory>
#include <utility>
#include <vector>

#include <QDir>
#include <QFileInfo>
#include <QJsonArray>
#include <QJsonObject>
#include <QMessageBox>
#include <QStringList>
#include <QtLogging>

namespace mitcad {
namespace {

const QString kWays = QStringLiteral("ways");
const QString kFilters = QStringLiteral("filters");
const QString kWay = QStringLiteral("way");
const QString kKind = QStringLiteral("kind");
const QString kParts = QStringLiteral("parts");
const QString kBasis = QStringLiteral("basis");
const QString kResults = QStringLiteral("results");
const QString kCurve = QStringLiteral("curve");
// The study's drivers as loudspeaker_box gives them, {drivers}.
const QString kStudyDrivers = QStringLiteral("study_drivers");

[[maybe_unused]] const char* const kCrossoverChoices[] = {
    QT_TRANSLATE_NOOP("Choice", "Low-Pass"),
    QT_TRANSLATE_NOOP("Choice", "High-Pass"),
    QT_TRANSLATE_NOOP("Choice", "Band-Pass"),
    QT_TRANSLATE_NOOP("Choice", "Level Reduction"),
    QT_TRANSLATE_NOOP("Choice", "Impedance Correction"),
    QT_TRANSLATE_NOOP("Choice", "Resonance Correction"),
    QT_TRANSLATE_NOOP("Choice", "Notch"),
    QT_TRANSLATE_NOOP("Choice", "Inverted Polarity"),
    QT_TRANSLATE_NOOP("Choice", "Active Low-Pass"),
    QT_TRANSLATE_NOOP("Choice", "Active High-Pass"),
    QT_TRANSLATE_NOOP("Choice", "Active Gain"),
    QT_TRANSLATE_NOOP("Choice", "Active Delay"),
    QT_TRANSLATE_NOOP("Choice", "Active Equalizer"),
    QT_TRANSLATE_NOOP("Choice", "Butterworth"),
    QT_TRANSLATE_NOOP("Choice", "Linkwitz–Riley"),
    QT_TRANSLATE_NOOP("Choice", "Bessel"),
    QT_TRANSLATE_NOOP("Choice", "Peak"),
    QT_TRANSLATE_NOOP("Choice", "Low Shelf"),
    QT_TRANSLATE_NOOP("Choice", "High Shelf"),
    QT_TRANSLATE_NOOP("Choice", "Box Response"),
    QT_TRANSLATE_NOOP("Choice", "Air and Walls"),
    QT_TRANSLATE_NOOP("Choice", "Radiation"),
    QT_TRANSLATE_NOOP("Choice", "Choose a driver group"),
    QT_TRANSLATE_NOOP("Choice", "Sold: E12"),
    QT_TRANSLATE_NOOP("Choice", "Sold: E24"),
    QT_TRANSLATE_NOOP("Choice", "Exact")};

using Choices = QVector<QPair<QString, QString>>;

const Choices& filterKinds() {
  static const Choices kinds = {{QStringLiteral("low_pass"), QStringLiteral("Low-Pass")},
                                {QStringLiteral("high_pass"), QStringLiteral("High-Pass")},
                                {QStringLiteral("band_pass"), QStringLiteral("Band-Pass")},
                                {QStringLiteral("level"), QStringLiteral("Level Reduction")},
                                {QStringLiteral("impedance_correction"), QStringLiteral("Impedance Correction")},
                                {QStringLiteral("resonance_correction"), QStringLiteral("Resonance Correction")},
                                {QStringLiteral("notch"), QStringLiteral("Notch")},
                                {QStringLiteral("inverted"), QStringLiteral("Inverted Polarity")},
                                {QStringLiteral("active_low_pass"), QStringLiteral("Active Low-Pass")},
                                {QStringLiteral("active_high_pass"), QStringLiteral("Active High-Pass")},
                                {QStringLiteral("gain"), QStringLiteral("Active Gain")},
                                {QStringLiteral("delay"), QStringLiteral("Active Delay")},
                                {QStringLiteral("equalizer"), QStringLiteral("Active Equalizer")}};
  return kinds;
}

// The number fields of a filter's row: the row's input, the kind it belongs
// to and that kind's key for it (core/model/src/simulation/crossover.rs,
// FilterKind).
struct Field {
  const char* input;
  const char* kind;
  const char* key;
};
const Field kFields[] = {{"frequency", "low_pass", "frequency"},
                         {"frequency", "high_pass", "frequency"},
                         {"frequency", "band_pass", "from"},
                         {"to", "band_pass", "to"},
                         {"reduction", "level", "reduction"},
                         {"frequency", "notch", "frequency"},
                         {"depth", "notch", "depth"},
                         {"quality", "notch", "quality"},
                         {"frequency", "active_low_pass", "frequency"},
                         {"frequency", "active_high_pass", "frequency"},
                         {"gain", "gain", "gain"},
                         {"delay", "delay", "delay"},
                         {"frequency", "equalizer", "frequency"},
                         {"gain", "equalizer", "gain"},
                         {"quality", "equalizer", "quality"}};

QString rowKey(const QString& list, int row, const char* id) {
  return CommandState::rowKey(list, row, QString::fromLatin1(id));
}

QString plainNumber(double value) { return QString::number(value, 'g', 6); }

QString kindOf(const CommandState& row) { return row.choice(kKind); }

bool hasField(const CommandState& row, const char* input) {
  const QString kind = kindOf(row);
  return std::any_of(std::begin(kFields), std::end(kFields), [&kind, input](const Field& field) {
    return QLatin1String(field.input) == QLatin1String(input) && kind == QLatin1String(field.kind);
  });
}

bool hasOrder(const CommandState& row) { return kindOf(row).endsWith(QLatin1String("_pass")); }
bool isPassive(const QString& kind) {
  return kind == QLatin1String("low_pass") || kind == QLatin1String("high_pass") || kind == QLatin1String("band_pass") ||
         kind == QLatin1String("level") || kind == QLatin1String("impedance_correction") ||
         kind == QLatin1String("resonance_correction") || kind == QLatin1String("notch");
}
// Whether its parts are made for a load the user can name.
bool hasLoad(const CommandState& row) {
  return isPassive(kindOf(row)) && !kindOf(row).endsWith(QLatin1String("_correction"));
}

// A row's `kind` as the model keeps it.
QJsonObject kindJson(const CommandState& row) {
  const QString kind = kindOf(row);
  QJsonObject out{{QStringLiteral("type"), kind}};
  for (const Field& field : kFields) {
    if (kind == QLatin1String(field.kind)) {
      out.insert(QLatin1String(field.key), row.value(QLatin1String(field.input)));
    }
  }
  if (hasOrder(row)) {
    out.insert(QStringLiteral("family"), row.choice(QStringLiteral("family")));
    out.insert(QStringLiteral("order"), row.choice(QStringLiteral("order")).toInt());
  }
  if (hasLoad(row) && std::isfinite(row.value(QStringLiteral("load")))) {
    out.insert(QStringLiteral("load"), row.value(QStringLiteral("load")));
  }
  if (kind == QLatin1String("equalizer")) {
    out.insert(QStringLiteral("shape"), row.choice(QStringLiteral("shape")));
  }
  return out;
}

// The values of its parts a fit or the user gave are of the filter as it was:
// another frequency or order makes its own again.
void settleParts(CommandState& state, const CommandContext&) {
  for (int i = 0; i < state.rows(kFilters); ++i) {
    const QJsonObject kept = state.object(rowKey(kFilters, i, "kept"));
    const QJsonObject now = kindJson(state.row(kFilters, i));
    if (!kept.isEmpty() && kept != now) {
      state.setText(rowKey(kFilters, i, "parts"), QString());
    }
    state.setObject(rowKey(kFilters, i, "kept"), now);
  }
}

// A kept filter's kind as kindJson gives it back from its row, where a number
// has six digits: what settleParts compares the first change with.
QJsonObject asTyped(QJsonObject kind) {
  const QString type = kind.value(QStringLiteral("type")).toString();
  for (const Field& field : kFields) {
    if (type == QLatin1String(field.kind)) {
      const QString key = QString::fromLatin1(field.key);
      kind.insert(key, plainNumber(kind.value(key).toDouble()).toDouble());
    }
  }
  const QString load = QStringLiteral("load");
  if (kind.value(load).isDouble()) {
    kind.insert(load, plainNumber(kind.value(load).toDouble()).toDouble());
  }
  return kind;
}

// What a driver group is called while its Name is empty.
QString groupName(int row) { return QStringLiteral("Driver Group %1").arg(row + 1); }

// The ways as the panel has them; empty with `why` where a row is not whole.
QJsonArray waysOf(const CommandState& state, QString* why, QString* input) {
  const auto refuse = [why, input](const QString& text, const QString& at) {
    *why = text;
    *input = at;
    return QJsonArray();
  };
  QStringList studied;
  for (const QJsonValue& value : state.object(kStudyDrivers).value(QStringLiteral("drivers")).toArray()) {
    studied << str(value.toObject(), "occurrence");
  }
  QJsonArray ways;
  for (int i = 0; i < state.rows(kWays); ++i) {
    const CommandState row = state.row(kWays, i);
    const Selection& drivers = row.items(QStringLiteral("drivers"));
    if (drivers.isEmpty()) {
      return refuse(MainWindow::tr("Pick the drivers of Driver Group %1.").arg(i + 1), rowKey(kWays, i, "drivers"));
    }
    QJsonArray places;
    for (const SelectionItem& item : drivers) {
      // A body may lie in a component of the driver's own; the driver is meant.
      const QString driver = simulate::driverPlace(studied, item.occurrence);
      const QString place = driver.isEmpty() ? item.occurrence : driver;
      if (!places.contains(place)) {
        places.append(place);
      }
    }
    const double wire = row.value(QStringLiteral("wire"));
    if (!(wire >= 0.1 && wire <= 5.0)) {
      return refuse(MainWindow::tr("Driver Group %1: the coils' wire is 0.1 to 5\u00a0mm thick.").arg(i + 1),
                    rowKey(kWays, i, "wire"));
    }
    const double amplifier = row.value(QStringLiteral("amplifier"));
    if (!(amplifier >= 1.0 && amplifier <= 16.0) || amplifier != std::floor(amplifier)) {
      return refuse(MainWindow::tr("Driver Group %1: the amplifiers are counted 1, 2, 3.").arg(i + 1),
                    rowKey(kWays, i, "amplifier"));
    }
    const QString name = row.text(QStringLiteral("name")).trimmed();
    ways.append(QJsonObject{{QStringLiteral("name"), name.isEmpty() ? groupName(i) : name},
                            {QStringLiteral("drivers"), places},
                            {QStringLiteral("series"), row.checked(QStringLiteral("series"))},
                            {QStringLiteral("amplifier"), static_cast<int>(amplifier)},
                            {QStringLiteral("wire"), wire}});
  }
  std::vector<QJsonArray> filters(static_cast<std::size_t>(ways.size()));
  for (int i = 0; i < state.rows(kFilters); ++i) {
    const CommandState row = state.row(kFilters, i);
    bool found = false;
    const int way = row.choice(kWay).toInt(&found);
    if (!found || way < 0 || way >= ways.size()) {
      return refuse(MainWindow::tr("Choose which drivers Filter %1 is for.").arg(i + 1), rowKey(kFilters, i, "way"));
    }
    for (const Field& field : kFields) {
      if (kindOf(row) != QLatin1String(field.kind)) {
        continue;
      }
      const double value = row.value(QLatin1String(field.input));
      const bool anySign = QLatin1String(field.input) == QLatin1String("gain");
      const bool zero = QLatin1String(field.input) == QLatin1String("delay");
      if (!std::isfinite(value) || (!anySign && (value < 0.0 || (value == 0.0 && !zero)))) {
        return refuse(MainWindow::tr("Filter %1: each value is a number above 0.").arg(i + 1),
                      rowKey(kFilters, i, field.input));
      }
    }
    QJsonObject filter{{kKind, kindJson(row)}};
    if (isPassive(kindOf(row))) {
      bool right = true;
      const std::vector<double> values = simulate::partValues(row.text(kParts), &right);
      if (!right) {
        return refuse(MainWindow::tr("Filter %1: give its parts' values apart by semicolons.").arg(i + 1),
                      rowKey(kFilters, i, "parts"));
      }
      if (!values.empty()) {
        QJsonArray parts;
        for (const double value : values) {
          parts.append(value);
        }
        filter.insert(kParts, parts);
      }
    }
    if (row.checked(QStringLiteral("held"))) {
      filter.insert(QStringLiteral("held"), true);
    }
    if (row.checked(QStringLiteral("off"))) {
      filter.insert(QStringLiteral("off"), true);
    }
    filters[static_cast<std::size_t>(way)].append(filter);
  }
  for (int way = 0; way < ways.size(); ++way) {
    QJsonObject own = ways.at(way).toObject();
    own.insert(kFilters, filters[static_cast<std::size_t>(way)]);
    ways.replace(way, own);
  }
  return ways;
}

// The place of a filter's row among those of its way.
int placeInWay(const CommandState& state, int row) {
  const QString way = state.choice(rowKey(kFilters, row, "way"));
  int place = 0;
  for (int i = 0; i < row; ++i) {
    place += state.choice(rowKey(kFilters, i, "way")) == way ? 1 : 0;
  }
  return place;
}

Choices basisChoices(const CommandState& state) {
  Choices choices{{QStringLiteral("box"), QStringLiteral("Box Response")}};
  if (simulate::loudspeakerPageSolved(state.object(kResults), QLatin1String(simulate::kOutsidePage))) {
    choices.append({QStringLiteral("radiation"), QStringLiteral("Radiation")});
  }
  return choices;
}

Choices curveChoices(const CommandState& state) {
  return simulate::loudspeakerCurves(state.object(kResults), QLatin1String(simulate::kCrossoverPage));
}

} // namespace

// ---------------------------------------------------------------------------
// Crossover

CommandDef MainWindow::loudspeakerCrossoverCommand() {
  CommandDef def;
  def.id = QStringLiteral("simulate.loudspeaker_crossover");
  def.name = tr("Crossover");
  def.icon = QStringLiteral("simulate-crossover");
  def.tooltip = tr("Shares the frequencies among the drivers by filters, and draws the sum");
  def.keywords = {QStringLiteral("loudspeaker"), QStringLiteral("crossover"), QStringLiteral("filter"),
                  QStringLiteral("low-pass"),    QStringLiteral("high-pass"), QStringLiteral("equalizer"),
                  QStringLiteral("notch"),       QStringLiteral("polarity"),  QStringLiteral("delay")};
  // The answer of the ways as they are typed, asked once for each.
  struct Asked {
    QJsonArray ways;
    QString basis;
    QJsonObject answer;
    QString problem;
  };
  const auto asked = std::make_shared<Asked>();
  const auto through = [this, asked](const CommandState& row) -> const Asked& {
    const CommandState state = row.whole();
    QString why;
    QString input;
    const QJsonArray ways = waysOf(state, &why, &input);
    const QString basis = state.choice(kBasis).isEmpty() ? QStringLiteral("box") : state.choice(kBasis);
    if (!why.isEmpty()) {
      *asked = Asked();
      return *asked; // the panel's own message says it
    }
    if (asked->ways != ways || asked->basis != basis || (asked->answer.isEmpty() && asked->problem.isEmpty())) {
      asked->ways = ways;
      asked->basis = basis;
      asked->answer = QJsonObject();
      asked->problem.clear();
      try {
        asked->answer = queryObject({{QStringLiteral("query"), QStringLiteral("loudspeaker_crossover")},
                                     {QStringLiteral("study"), simulationStudy()},
                                     {kBasis, basis},
                                     {kWays, ways}});
      } catch (const std::exception& e) {
        asked->problem = errorText(e);
      }
    }
    return *asked;
  };
  const auto wayNames = [](const CommandState& row) {
    const CommandState state = row.whole();
    Choices choices{{QString(), QStringLiteral("Choose a driver group")}};
    for (int i = 0; i < state.rows(kWays); ++i) {
      const QString name = state.text(rowKey(kWays, i, "name")).trimmed();
      choices.append({QString::number(i), name.isEmpty() ? groupName(i) : name});
    }
    return choices;
  };
  const auto field = [](const char* id, const QString& label, const char* start, const QString& tooltip) {
    return valueInput(QString::fromLatin1(id), label, ValueKind::Unitless, QString::fromLatin1(start))
        .withVisible([id](const CommandState& row) { return hasField(row, id); })
        .withOnCommit(settleParts)
        .withTooltip(tooltip);
  };
  def.inputs = {
      listInput(kWays, tr("Driver Groups"),
                {textInput(QStringLiteral("name"), tr("Name")).withTooltip(tr("What the curves call these drivers")),
                 selectionInput(QStringLiteral("drivers"), tr("Drivers"), SelectKind::Component | SelectKind::Body, 1, 0)
                     .withTooltip(tr("The drivers that hang on the same filters; a body picks the driver it belongs to")),
                 checkInput(QStringLiteral("series"), tr("In Series"))
                     .withTooltip(tr("Joined one after another; off: side by side")),
                 valueInput(QStringLiteral("amplifier"), tr("Amplifier"), ValueKind::Unitless, QStringLiteral("1"))
                     .withStepMinimum(1.0)
                     .withTooltip(tr("The amplifier they hang on: an active crossover has one for each group")),
                 valueInput(QStringLiteral("wire"), tr("Coil Wire"), ValueKind::Length, QStringLiteral("1 mm"))
                     .withExactDefault()
                     .withTooltip(tr("How thick the coils' wire is: it gives them their resistance"))},
                tr("Add Driver Group"), tr("Driver Group %1"), 0)
          // The filters name their group by its row: they stay with it, and
          // those of the one taken out ask for another.
          .withOnRowRemoved([](CommandState& state, int removed) {
            for (int i = 0; i < state.rows(kFilters); ++i) {
              const QString key = rowKey(kFilters, i, "way");
              state.setChoice(key, simulate::groupAfterRemoval(state.choice(key), removed));
            }
          })
          .withTooltip(tr("The drivers by what filters they share; none: all of them on one amplifier")),
      noteInput(QStringLiteral("new_groups"),
                [](const CommandState&) {
                  InputNote note;
                  note.notice = tr("These driver groups are new to the study: after OK, Air and Walls and Radiation "
                                   "have to be solved again. Filters changed later need no new solve.");
                  return note;
                },
                nullptr)
          .withVisible([](const CommandState& state) {
            const QJsonObject results = state.object(kResults);
            return state.object(QStringLiteral("kept")).value(kWays).toArray().isEmpty() && state.rows(kWays) > 1 &&
                   (simulate::loudspeakerPageSolved(results, QLatin1String(simulate::kInsidePage)) ||
                    simulate::loudspeakerPageSolved(results, QLatin1String(simulate::kOutsidePage)));
          }),
      listInput(
          kFilters, tr("Filters"),
          {choiceInput(kWay, tr("For"), {}, QString())
               .withChoices(wayNames)
               .withTooltip(tr("The driver group whose sound goes through the filter")),
           choiceInput(kKind, tr("Filter"), filterKinds(), QStringLiteral("low_pass"))
               .withOnChange(settleParts)
               .withTooltip(tr("Passive ones are parts between the amplifier and the driver; active ones come before it")),
           choiceInput(QStringLiteral("family"), tr("Family"),
                       {{QStringLiteral("linkwitz_riley"), QStringLiteral("Linkwitz–Riley")},
                        {QStringLiteral("butterworth"), QStringLiteral("Butterworth")},
                        {QStringLiteral("bessel"), QStringLiteral("Bessel")}},
                       QStringLiteral("linkwitz_riley"))
               .withVisible(hasOrder)
               .withOnChange(settleParts)
               .withTooltip(tr("Linkwitz–Riley sums flat and has only even orders; Bessel keeps the time together")),
           choiceInput(QStringLiteral("order"), tr("Order"),
                       {{QStringLiteral("1"), QStringLiteral("1")},
                        {QStringLiteral("2"), QStringLiteral("2")},
                        {QStringLiteral("3"), QStringLiteral("3")},
                        {QStringLiteral("4"), QStringLiteral("4")}},
                       QStringLiteral("2"))
               .withVisible(hasOrder)
               .withOnChange(settleParts)
               .withTooltip(tr("How steep it is: each order takes 6\u00a0dB more in an octave")),
           field("frequency", tr("Frequency (Hz)"), "2500", tr("Where the filter works, or starts to")),
           field("to", tr("To (Hz)"), "5000", tr("The upper end of the band that passes")),
           field("reduction", tr("Reduction (dB)"), "3", tr("How much weaker the drivers play")),
           field("depth", tr("Depth (dB)"), "6", tr("How much it takes at its frequency")),
           field("gain", tr("Gain (dB)"), "0", tr("Above 0 louder, below 0 weaker")),
           field("quality", tr("Q"), "1", tr("How narrow it is: a larger one is narrower")),
           field("delay", tr("Delay (ms)"), "0.1", tr("In a tenth of a millisecond sound goes 34\u00a0mm")),
           choiceInput(QStringLiteral("shape"), tr("Shape"),
                       {{QStringLiteral("peak"), QStringLiteral("Peak")},
                        {QStringLiteral("low_shelf"), QStringLiteral("Low Shelf")},
                        {QStringLiteral("high_shelf"), QStringLiteral("High Shelf")}},
                       QStringLiteral("peak"))
               .withVisible([](const CommandState& row) { return kindOf(row) == QLatin1String("equalizer"); })
               .withTooltip(tr("A peak around its frequency, or all that is below or above it")),
           valueInput(QStringLiteral("load"), tr("Made For (Ω)"), ValueKind::Unitless, QString())
               .withAuto([](const CommandState&, const CommandContext&) { return MainWindow::tr("the drivers"); })
               .withPlaceholder(tr("the drivers"))
               .withVisible(hasLoad)
               .withOnCommit(settleParts)
               .withTooltip(tr("The impedance its parts are worked out for; empty: the drivers' rated one")),
           textInput(kParts, tr("Parts"))
               .withPlaceholderFromModel([through](const CommandState& row, const CommandContext&) {
                 const CommandState state = row.whole();
                 bool found = false;
                 const int way = row.choice(kWay).toInt(&found);
                 return found ? simulate::filterPartsText(through(row).answer, way, placeInWay(state, row.rowIndex()))
                              : QString();
               })
               .withVisible([](const CommandState& row) { return isPassive(kindOf(row)); })
               .withTooltip(tr("Own values (Ω, mH, µF) in the order shown, apart by semicolons; empty: as worked out")),
           checkInput(QStringLiteral("held"), tr("Held"))
               .withTooltip(tr("Fit to Target leaves the filter as it is")),
           checkInput(QStringLiteral("off"), tr("Off")).withTooltip(tr("The sound does not go through it now, but it is kept"))},
          tr("Add Filter"), tr("Filter %1"), 0)
          .withOrderedRows()
          // With one group there is nothing to choose.
          .withOnRowAdded([](CommandState& state, int row) {
            if (state.rows(kWays) == 1) {
              state.setChoice(rowKey(kFilters, row, "way"), QStringLiteral("0"));
            }
          })
          .withTooltip(tr("From the amplifier to the drivers, in this order")),
      choiceInput(kBasis, tr("Drawn By"), {}, QStringLiteral("box"))
          .withChoices(basisChoices)
          .withHeading(tr("Through the filters"))
          .withTooltip(tr("The drivers' sound: by Box Response, or by the solved radiation with the box's edges")),
      choiceInput(kCurve, tr("Chart"), {}, QStringLiteral("level"))
          .withChoices(curveChoices)
          .withTooltip(tr("What is drawn over the frequencies")),
      noteInput(QStringLiteral("chart"),
                [this, through](const CommandState& state) {
                  InputNote note;
                  const Asked& own = through(state);
                  simulate::LoudspeakerCurves curves;
                  curves.results = state.object(kResults);
                  curves.crossover = own.answer;
                  const simulate::Units units = simulate::unitsFor(lengthUnit());
                  const QString page = QLatin1String(simulate::kCrossoverPage);
                  if (!own.answer.isEmpty()) {
                    note.chart = simulate::loudspeakerChart(curves, page, state.choice(kCurve), units);
                    note.table = simulate::loudspeakerNumbers(curves, page, units);
                    note.text = simulate::loudspeakerBasisNote(curves.results);
                  }
                  note.notice = own.problem;
                  note.noticeLevel = NoticeLevel::Warning;
                  return note;
                },
                nullptr),
      simulate::experimentalNote(kResults),
      noteInput(QStringLiteral("bill"),
                [through](const CommandState& state) {
                  InputNote note;
                  if (through(state).answer.value(kParts).toArray().isEmpty()) {
                    return note;
                  }
                  // Both as the model writes them, which leaves out what is usual.
                  if (through(state).answer.value(kWays) != state.object(QStringLiteral("kept")).value(kWays)) {
                    note.text = tr("OK first: then the parts can go into the bill of materials.");
                    return note;
                  }
                  note.actions = {tr("Put Parts in Bill of Materials")};
                  return note;
                },
                [this](int, const CommandState&, const CommandContext&) { listLoudspeakerParts(simulationStudy()); })
          .withTooltip(tr("Adds the resistors, coils and capacitors to the design's purchased items")),
  };
  def.init = [this, asked](CommandState& state, const CommandContext&) {
    *asked = Asked();
    const QString study = simulationStudy();
    const QJsonObject box = flowQuery("loudspeaker_box", study);
    const QJsonObject values = box.value(QStringLiteral("values")).toObject();
    state.setObject(kStudyDrivers, {{QStringLiteral("drivers"), box.value(QStringLiteral("drivers"))}});
    state.setObject(kResults, flowQuery("simulation_results", study, {{QStringLiteral("cache"), simulationCacheFolder()}}));
    QJsonArray ways = values.value(kWays).toArray();
    const bool made = ways.isEmpty();
    if (made) {
      // A group for each driver to start from; OK keeps them.
      for (const QJsonValue& value : box.value(QStringLiteral("drivers")).toArray()) {
        const QJsonObject driver = value.toObject();
        if (str(driver, "kind") != QLatin1String("passive_radiator")) {
          ways.append(QJsonObject{{QStringLiteral("name"), driver.value(QStringLiteral("name"))},
                                  {QStringLiteral("drivers"), QJsonArray{driver.value(QStringLiteral("occurrence"))}}});
        }
      }
    }
    state.setRows(kWays, static_cast<int>(ways.size()));
    int filter = 0;
    for (int i = 0; i < ways.size(); ++i) {
      filter += static_cast<int>(ways.at(i).toObject().value(kFilters).toArray().size());
    }
    state.setRows(kFilters, filter);
    filter = 0;
    for (int i = 0; i < ways.size(); ++i) {
      const QJsonObject way = ways.at(i).toObject();
      state.setText(rowKey(kWays, i, "name"), str(way, "name"));
      Selection drivers;
      for (const QJsonValue& value : way.value(QStringLiteral("drivers")).toArray()) {
        const QString place = value.toString();
        drivers.append(SelectionItem{SelectKind::Component, m_snapshot.occurrenceComponent(place), QString(), QString(), place});
      }
      state.setItems(rowKey(kWays, i, "drivers"), drivers);
      state.setChecked(rowKey(kWays, i, "series"), way.value(QStringLiteral("series")).toBool());
      state.setText(rowKey(kWays, i, "amplifier"), QString::number(way.value(QStringLiteral("amplifier")).toInt(1)));
      state.setText(rowKey(kWays, i, "wire"),
                    plainNumber(way.value(QStringLiteral("wire")).toDouble(1.0)) + QStringLiteral(" mm"));
      for (const QJsonValue& value : way.value(kFilters).toArray()) {
        const QJsonObject own = value.toObject();
        const QJsonObject kind = own.value(kKind).toObject();
        const QString type = str(kind, "type");
        state.setChoice(rowKey(kFilters, filter, "way"), QString::number(i));
        state.setChoice(rowKey(kFilters, filter, "kind"), type);
        state.setObject(rowKey(kFilters, filter, "kept"), asTyped(kind));
        for (const Field& at : kFields) {
          if (type == QLatin1String(at.kind)) {
            state.setText(rowKey(kFilters, filter, at.input),
                          plainNumber(kind.value(QLatin1String(at.key)).toDouble()));
          }
        }
        if (kind.contains(QStringLiteral("order"))) {
          state.setChoice(rowKey(kFilters, filter, "family"), str(kind, "family"));
          state.setChoice(rowKey(kFilters, filter, "order"),
                          QString::number(kind.value(QStringLiteral("order")).toInt()));
        }
        if (kind.contains(QStringLiteral("shape"))) {
          state.setChoice(rowKey(kFilters, filter, "shape"), str(kind, "shape"));
        }
        if (kind.value(QStringLiteral("load")).isDouble()) {
          state.setText(rowKey(kFilters, filter, "load"), plainNumber(kind.value(QStringLiteral("load")).toDouble()));
        }
        QStringList parts;
        for (const QJsonValue& part : own.value(kParts).toArray()) {
          parts << plainNumber(part.toDouble());
        }
        state.setText(rowKey(kFilters, filter, "parts"), parts.join(QStringLiteral("; ")));
        state.setChecked(rowKey(kFilters, filter, "held"), own.value(QStringLiteral("held")).toBool());
        state.setChecked(rowKey(kFilters, filter, "off"), own.value(QStringLiteral("off")).toBool());
        ++filter;
      }
    }
    // Groups that were just made are not those a solved radiation has.
    state.setChoice(kBasis, !made && basisChoices(state).size() > 1 ? QStringLiteral("radiation") : QStringLiteral("box"));
    // What the model answers for the kept ways, to see whether the panel has
    // others.
    const QJsonObject kept =
        made ? QJsonObject() : flowQuery("loudspeaker_crossover", study, {{kBasis, QStringLiteral("box")}});
    state.setObject(QStringLiteral("kept"), {{kWays, kept.value(kWays)}});
    qInfo().noquote() << QStringLiteral("Loudspeaker crossover panel: %1, %2 driver groups, %3 filters")
                             .arg(study)
                             .arg(ways.size())
                             .arg(filter);
  };
  def.build = [](const CommandState& state, const CommandContext&) -> Built {
    QString why;
    QString input;
    static_cast<void>(waysOf(state, &why, &input));
    return why.isEmpty() ? Built::of(QJsonObject()) : Built::asking(why, input);
  };
  def.accept = [this](const CommandState& state, const CommandContext&) {
    QString why;
    QString input;
    const QJsonArray ways = waysOf(state, &why, &input);
    if (!why.isEmpty()) {
      showHint(why);
      return false;
    }
    // The study's other values as they are now: Put Parts in Bill of Materials
    // has written the parts' names since the panel opened.
    QJsonObject values = loudspeakerValues(simulationStudy());
    values.insert(kWays, ways);
    return putLoudspeaker(simulationStudy(), values, "crossover");
  };
  return def;
}

void MainWindow::listLoudspeakerParts(const QString& study) {
  QJsonObject answer;
  if (!runModelCommand({{QStringLiteral("cmd"), QStringLiteral("list_loudspeaker_parts")}, {QStringLiteral("name"), study}},
                       &answer)) {
    qInfo().noquote() << QStringLiteral("Loudspeaker parts not listed: %1").arg(logname::text(m_lastError));
    return;
  }
  int count = 0;
  for (const QJsonValue& value : answer.value(kParts).toArray()) {
    count += value.toObject().value(QStringLiteral("quantity")).toInt();
  }
  qInfo().noquote() << QStringLiteral("Loudspeaker parts of %1 listed: %2").arg(study).arg(count);
  showStatus(tr("%n part(s) of the crossover are in the bill of materials.", nullptr, count), NoticeLevel::Success);
}

// ---------------------------------------------------------------------------
// Fit to Target

CommandDef MainWindow::loudspeakerFitCommand() {
  CommandDef def;
  def.id = QStringLiteral("simulate.loudspeaker_fit");
  def.name = tr("Fit to Target");
  def.icon = QStringLiteral("simulate-fit-target");
  def.tooltip = tr("Changes the filters' values until the level follows a target");
  def.keywords = {QStringLiteral("loudspeaker"), QStringLiteral("crossover"), QStringLiteral("optimize"),
                  QStringLiteral("flat"),        QStringLiteral("target"),    QStringLiteral("filter")};
  // Each fit is an undo step of its own: Close keeps it.
  def.closeOnly = true;
  const auto outcome = std::make_shared<QJsonObject>();
  const auto sold = [](const char* id, const QString& label, const char* start) {
    return choiceInput(QString::fromLatin1(id), label,
                       {{QStringLiteral("e12"), QStringLiteral("Sold: E12")},
                        {QStringLiteral("e24"), QStringLiteral("Sold: E24")},
                        {QStringLiteral("exact"), QStringLiteral("Exact")}},
                       QString::fromLatin1(start))
        .withTooltip(MainWindow::tr("Rounded to values that are sold: 12 or 24 of them in each decade"));
  };
  const auto fitOf = [](const CommandState& state) {
    const auto number = [&state](const char* id) { return state.value(QString::fromLatin1(id)); };
    QJsonObject fit{{QStringLiteral("from"), number("from")},
                    {QStringLiteral("to"), number("to")},
                    {QStringLiteral("slope"), number("slope")},
                    {QStringLiteral("resistors"), state.choice(QStringLiteral("resistors"))},
                    {QStringLiteral("coils"), state.choice(QStringLiteral("coils"))},
                    {QStringLiteral("capacitors"), state.choice(QStringLiteral("capacitors"))}};
    for (const char* id : {"level", "least_impedance"}) {
      if (std::isfinite(number(id))) {
        fit.insert(QLatin1String(id), number(id));
      }
    }
    return fit;
  };
  def.inputs = {
      valueInput(QStringLiteral("from"), tr("From (Hz)"), ValueKind::Unitless, QStringLiteral("200"))
          .withStepMinimum(0.0, true)
          .withTooltip(tr("Where the target starts; below it the box decides")),
      valueInput(QStringLiteral("to"), tr("To (Hz)"), ValueKind::Unitless, QStringLiteral("15000"))
          .withStepMinimum(0.0, true)
          .withTooltip(tr("Where the target ends")),
      valueInput(QStringLiteral("slope"), tr("Slope (dB per Octave)"), ValueKind::Unitless, QStringLiteral("0"))
          .withTooltip(tr("0 is flat; -1 falls by 1\u00a0dB each time the frequency doubles")),
      valueInput(QStringLiteral("level"), tr("Level (dB)"), ValueKind::Unitless, QString())
          .withAuto([](const CommandState&, const CommandContext&) { return MainWindow::tr("as loud as it goes"); })
          .withTooltip(tr("In the middle of the range; empty: as loud as the drivers can follow the target")),
      valueInput(QStringLiteral("least_impedance"), tr("Lowest Impedance (Ω)"), ValueKind::Unitless, QString())
          .withAuto([](const CommandState&, const CommandContext&) { return MainWindow::tr("any"); })
          .withTooltip(tr("What the amplifier stands at the least: 4\u00a0Ω for most")),
      sold("resistors", tr("Resistors"), "e24").withHeading(tr("Parts")),
      sold("coils", tr("Coils"), "e12"),
      sold("capacitors", tr("Capacitors"), "e12"),
      choiceInput(kBasis, tr("Fitted By"), {}, QStringLiteral("box"))
          .withChoices(basisChoices)
          .withHeading(tr("Fit"))
          .withTooltip(tr("By Box Response, or by the solved radiation with the box's edges")),
      noteInput(QStringLiteral("fit"),
                [this, outcome](const CommandState&) {
                  InputNote note;
                  note.text = tr("Filters that are Held in Crossover stay as they are. The others start from their present "
                                 "values.");
                  note.actions = {tr("Fit")};
                  // Of the filters as they are: not after an Undo or a change.
                  if (!outcome->isEmpty() &&
                      outcome->value(kWays) == loudspeakerValues(simulationStudy()).value(kWays)) {
                    const auto decibels = [&outcome](const char* key) {
                      return simulate::withUnit(QString::number(outcome->value(QLatin1String(key)).toDouble(), 'f', 1),
                                                QStringLiteral("dB"));
                    };
                    const auto row = [&note](const QString& name, const QString& value) {
                      NoteTable::Line line;
                      line.name = name;
                      line.cells = {value};
                      note.table.lines.push_back(line);
                    };
                    row(tr("Off the target before"), decibels("before"));
                    row(tr("Fitted"), decibels("fitted"));
                    row(tr("With the values that are sold"), decibels("sold"));
                    row(tr("At the most then"), decibels("largest"));
                  }
                  return note;
                },
                [this, outcome, fitOf](int, const CommandState& state, const CommandContext&) {
                  // A field that is no number is said by its name, neither sent
                  // nor left out of the target.
                  for (const InputDef& input : m_session->def().inputs) {
                    if (input.type == InputDef::Type::Value && !std::isfinite(state.value(input.id)) &&
                        !(input.autoText && state.text(input.id).trimmed().isEmpty())) {
                      showHint(CommandSession::tr("%1: check the value.").arg(input.label));
                      return;
                    }
                  }
                  const QString study = simulationStudy();
                  QJsonObject values = loudspeakerValues(study);
                  values.insert(QStringLiteral("fit"), fitOf(state));
                  QJsonObject answer;
                  const bool done = runModelCommandsAnswered(
                      QJsonArray{QJsonObject{{QStringLiteral("cmd"), QStringLiteral("edit_simulation_study")},
                                             {QStringLiteral("name"), study},
                                             {QStringLiteral("loudspeaker"), values}},
                                 QJsonObject{{QStringLiteral("cmd"), QStringLiteral("fit_loudspeaker")},
                                             {QStringLiteral("name"), study},
                                             {kBasis, state.choice(kBasis)}}},
                      tr("Fit to Target"), answer);
                  if (!done) {
                    qInfo().noquote() << QStringLiteral("Loudspeaker fit refused: %1").arg(logname::text(m_lastError));
                    return;
                  }
                  *outcome = answer;
                  qInfo().noquote() << QStringLiteral("Loudspeaker fit of %1: %2 dB before, %3 dB fitted, %4 dB sold")
                                           .arg(study)
                                           .arg(answer.value(QStringLiteral("before")).toDouble(), 0, 'f', 2)
                                           .arg(answer.value(QStringLiteral("fitted")).toDouble(), 0, 'f', 2)
                                           .arg(answer.value(QStringLiteral("sold")).toDouble(), 0, 'f', 2);
                }),
      noteInput(QStringLiteral("chart"),
                [this](const CommandState& state) {
                  InputNote note;
                  const QString basis = state.choice(kBasis).isEmpty() ? QStringLiteral("box") : state.choice(kBasis);
                  simulate::LoudspeakerCurves curves;
                  curves.results = state.object(kResults);
                  curves.crossover = flowQuery("loudspeaker_crossover", simulationStudy(), {{kBasis, basis}});
                  if (!curves.crossover.isEmpty()) {
                    const simulate::Units units = simulate::unitsFor(lengthUnit());
                    const QString page = QLatin1String(simulate::kCrossoverPage);
                    note.chart = simulate::loudspeakerChart(curves, page, QStringLiteral("level"), units);
                    note.table = simulate::loudspeakerNumbers(curves, page, units);
                    note.text = simulate::loudspeakerBasisNote(curves.results);
                  }
                  return note;
                },
                nullptr),
      simulate::experimentalNote(kResults),
  };
  const auto fill = [this](CommandState& state) {
    state.setObject(kResults, flowQuery("simulation_results", simulationStudy(),
                                        {{QStringLiteral("cache"), simulationCacheFolder()}}));
  };
  def.init = [this, outcome, fill](CommandState& state, const CommandContext&) {
    *outcome = QJsonObject();
    fill(state);
    // The study's values leave out a target that is the usual one
    // (StudyFit::is_default): the inputs then stay at their own defaults,
    // which are the model's.
    const QJsonObject fit = loudspeakerValues(simulationStudy()).value(QStringLiteral("fit")).toObject();
    for (const char* id : {"from", "to", "slope", "level", "least_impedance"}) {
      if (const QJsonValue value = fit.value(QLatin1String(id)); value.isDouble()) {
        state.setText(QString::fromLatin1(id), plainNumber(value.toDouble()));
      }
    }
    for (const char* id : {"resistors", "coils", "capacitors"}) {
      if (const QString series = str(fit, id); !series.isEmpty()) {
        state.setChoice(QString::fromLatin1(id), series);
      }
    }
    state.setChoice(kBasis, basisChoices(state).size() > 1 ? QStringLiteral("radiation") : QStringLiteral("box"));
  };
  def.modelChanged = [fill](CommandState& state, const CommandContext&) { fill(state); };
  def.build = [](const CommandState& state, const CommandContext&) -> Built {
    const double from = state.value(QStringLiteral("from"));
    if (!(from > 0.0) || !(state.value(QStringLiteral("to")) > from)) {
      return Built::failure(tr("The target's range must rise from a frequency above 0."), QStringLiteral("to"));
    }
    return Built::of(QJsonObject());
  };
  def.accept = [](const CommandState&, const CommandContext&) { return true; };
  return def;
}

// ---------------------------------------------------------------------------
// Save Response

CommandDef MainWindow::loudspeakerSaveCommand() {
  CommandDef def;
  def.id = QStringLiteral("simulate.loudspeaker_save");
  def.name = tr("Save Response");
  def.icon = QStringLiteral("simulate-save-response");
  def.tooltip = tr("Saves the level, phase and impedance as .frd and .zma files");
  def.keywords = {QStringLiteral("loudspeaker"), QStringLiteral("export"),   QStringLiteral("frd"),
                  QStringLiteral("zma"),         QStringLiteral("response"), QStringLiteral("impedance"),
                  QStringLiteral("active filters")};
  const auto radiation = [](const CommandState& state) {
    return state.choice(QStringLiteral("page")) == QLatin1String(simulate::kOutsidePage);
  };
  // The angles typed, each one the solve has; `why` for any other.
  const auto anglesOf = [](const CommandState& state, const char* id, QString* why) {
    const QJsonArray known = state.object(kResults)
                                 .value(QStringLiteral("outside"))
                                 .toObject()
                                 .value(QStringLiteral("angles"))
                                 .toArray();
    QJsonArray out;
    for (const QString& entry : simulate::anglesTyped(state.text(QString::fromLatin1(id)))) {
      bool right = false;
      const double angle = entry.toDouble(&right);
      const bool there = right && std::any_of(known.begin(), known.end(), [angle](const QJsonValue& value) {
                           return std::abs(value.toDouble() - angle) < 0.01;
                         });
      if (!there) {
        *why = MainWindow::tr("%1 is not one of the solved angles: they are %2° apart.")
                   .arg(entry, known.size() > 1
                                   ? QString::number(known.at(1).toDouble() - known.at(0).toDouble(), 'g', 3)
                                   : QStringLiteral("0"));
        return QJsonArray();
      }
      if (angle != 0.0) {
        out.append(angle);
      }
    }
    return out;
  };
  def.inputs = {
      choiceInput(QStringLiteral("page"), tr("Response"), {}, QString())
          .withChoices([](const CommandState& state) {
            Choices choices{{QLatin1String(simulate::kBoxPage), QStringLiteral("Box Response")}};
            if (simulate::loudspeakerPageSolved(state.object(kResults), QLatin1String(simulate::kInsidePage))) {
              choices.append({QLatin1String(simulate::kInsidePage), QStringLiteral("Air and Walls")});
            }
            if (simulate::loudspeakerPageSolved(state.object(kResults), QLatin1String(simulate::kOutsidePage))) {
              choices.append({QLatin1String(simulate::kOutsidePage), QStringLiteral("Radiation")});
            }
            return choices;
          })
          .withTooltip(tr("Which result is saved, the solved ones to choose from")),
      textInput(QStringLiteral("horizontal"), tr("To the Sides (°)"))
          .withPlaceholder(QStringLiteral("-30; 15; 30"))
          .withVisible(radiation)
          .withTooltip(tr("Angles saved beside straight ahead: right above 0, left below")),
      textInput(QStringLiteral("vertical"), tr("Upwards (°)"))
          .withPlaceholder(QStringLiteral("-10; 10"))
          .withVisible(radiation)
          .withTooltip(tr("Angles saved beside straight ahead: up above 0, down below")),
      noteInput(QStringLiteral("what"),
                [](const CommandState&) {
                  InputNote note;
                  note.text = tr("The whole loudspeaker and each driver group get a .frd file of their own, each amplifier's "
                                 "impedance a .zma file, and active filters a text file.");
                  return note;
                },
                nullptr),
  };
  def.init = [this](CommandState& state, const CommandContext&) {
    state.setObject(kResults, flowQuery("simulation_results", simulationStudy(),
                                        {{QStringLiteral("cache"), simulationCacheFolder()}}));
    const bool solved = simulate::loudspeakerPageSolved(state.object(kResults), QLatin1String(simulate::kOutsidePage));
    state.setChoice(QStringLiteral("page"), QLatin1String(solved ? simulate::kOutsidePage : simulate::kBoxPage));
  };
  def.build = [anglesOf, radiation](const CommandState& state, const CommandContext&) -> Built {
    if (!simulate::loudspeakerPageSolved(state.object(kResults), QLatin1String(simulate::kBoxPage))) {
      return Built::failure(tr("The box is not ready: the Box panel says why."));
    }
    QString why;
    if (radiation(state)) {
      for (const char* id : {"horizontal", "vertical"}) {
        static_cast<void>(anglesOf(state, id, &why));
        if (!why.isEmpty()) {
          return Built::failure(why, QString::fromLatin1(id));
        }
      }
    }
    return Built::of(QJsonObject());
  };
  def.accept = [this, anglesOf, radiation](const CommandState& state, const CommandContext&) {
    const QString study = simulationStudy();
    const QString suggested = QDir(dialogFolder(DialogGroup::Export)).filePath(study + QStringLiteral(".frd"));
    const QString path = dialogSaveFileName(this, tr("Save Response"), suggested, tr("Frequency response (*.frd)"));
    if (path.isEmpty()) {
      return false;
    }
    rememberDialogFolder(DialogGroup::Export, path);
    QJsonObject command{{QStringLiteral("cmd"), QStringLiteral("save_loudspeaker_response")},
                        {QStringLiteral("name"), study},
                        {QStringLiteral("page"), state.choice(QStringLiteral("page"))},
                        {QStringLiteral("path"), path}};
    if (radiation(state)) {
      QString why;
      command.insert(QStringLiteral("horizontal"), anglesOf(state, "horizontal", &why));
      command.insert(QStringLiteral("vertical"), anglesOf(state, "vertical", &why));
    }
    QJsonObject answer;
    const auto run = [this, &command, &answer] {
      const bool done = runModelCommand(command, &answer);
      if (!done) {
        qInfo().noquote() << QStringLiteral("Loudspeaker response not saved: %1").arg(logname::text(m_lastError));
      }
      return done;
    };
    // The dialog asked about the one file whose name was given: the others
    // stand beside it.
    command.insert(QStringLiteral("dry_run"), true);
    if (!run()) {
      return false;
    }
    int there = 0;
    for (const QJsonValue& value : answer.value(QStringLiteral("existing")).toArray()) {
      there += QFileInfo(value.toString()) == QFileInfo(path) ? 0 : 1;
    }
    if (there > 0 && sheetQuestion(this, tr("Save Response"),
                                   tr("%n more file(s) of this response are in the folder already. Replace them?",
                                      nullptr, there)) != QMessageBox::Yes) {
      qInfo().noquote() << QStringLiteral("Loudspeaker response not saved: %1 file(s) kept").arg(there);
      return false;
    }
    command.remove(QStringLiteral("dry_run"));
    if (!run()) {
      return false;
    }
    const int files = static_cast<int>(answer.value(QStringLiteral("files")).toArray().size());
    qInfo().noquote() << QStringLiteral("Loudspeaker response of %1 saved: %2 files").arg(study).arg(files);
    showStatus(tr("%n file(s) saved.", nullptr, files), NoticeLevel::Success);
    return true;
  };
  return def;
}

} // namespace mitcad
