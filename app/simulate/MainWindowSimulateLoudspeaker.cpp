// SPDX-License-Identifier: MIT
// Loudspeaker studies in the Simulate workspace (mitcad#7998,
// app/command-notes/simulate-loudspeaker.md): what the shared solve and view
// need to know of them, Drivers, Box (ports, damping material and losses, with
// the air found and the usual boxes beside it), Loudspeaker Settings and
// Check. Driver Data is in MainWindowSimulateLoudspeakerDriver.cpp, the
// crossover in …LoudspeakerCrossover.cpp, the results in
// …LoudspeakerResults.cpp.
#include "../MainWindow.hpp"
#include "../framework/Command.hpp"
#include "../framework/CommandRegistry.hpp"
#include "../framework/CommandSession.hpp"
#include "../framework/Json.hpp"
#include "../framework/ModelMessages.hpp"
#include "../framework/TestSync.hpp"
#include "../mcp/LogNames.hpp"
#include "FlowStudyPanels.hpp"
#include "KeptInUnit.hpp"
#include "LoudspeakerText.hpp"
#include "SimulationPreferences.hpp"
#include "SimulationUnits.hpp"

#include <algorithm>
#include <cmath>
#include <exception>
#include <memory>

#include <QJsonArray>
#include <QJsonObject>
#include <QStringList>
#include <QtLogging>

namespace mitcad {
namespace {

const QString kLoudspeaker = QStringLiteral("loudspeaker");
const QString kBox = QStringLiteral("box");
const QString kPorts = QStringLiteral("ports");
const QString kDamping = QStringLiteral("damping");

// The choices' labels, given in English to the panels, which translate them
// in the "Choice" context.
[[maybe_unused]] const char* const kLoudspeakerChoices[] = {
    QT_TRANSLATE_NOOP("Choice", "Wool"),
    QT_TRANSLATE_NOOP("Choice", "Foam"),
    QT_TRANSLATE_NOOP("Choice", "Felt"),
    QT_TRANSLATE_NOOP("Choice", "Other Material"),
    QT_TRANSLATE_NOOP("Choice", "In the Open"),
    QT_TRANSLATE_NOOP("Choice", "On a Large Floor"),
    QT_TRANSLATE_NOOP("Choice", "Against a Large Wall"),
    QT_TRANSLATE_NOOP("Choice", "On a Floor and Against a Wall"),
    QT_TRANSLATE_NOOP("Choice", "Feet"),
    QT_TRANSLATE_NOOP("Choice", "Its Whole Bottom"),
    QT_TRANSLATE_NOOP("Choice", "Nothing"),
    QT_TRANSLATE_NOOP("Choice", "By the Free Memory"),
    QT_TRANSLATE_NOOP("Choice", "Direct"),
    QT_TRANSLATE_NOOP("Choice", "Iterative"),
    QT_TRANSLATE_NOOP("Choice", "Where the Driver Looks"),
    QT_TRANSLATE_NOOP("Choice", "As Set Before"),
    QT_TRANSLATE_NOOP("Choice", "None")};

QString plainNumber(double value) { return QString::number(value, 'g', 12); }

QString rowKey(const QString& list, int row, const char* id) {
  return CommandState::rowKey(list, row, QString::fromLatin1(id));
}

bool isTyped(const CommandState& state, const QString& id) { return !state.text(id).trimmed().isEmpty(); }

// A port's rim as the picks give it; {} without an edge.
QJsonObject rimOf(const Selection& items) {
  if (items.isEmpty()) {
    return QJsonObject();
  }
  QJsonArray edges;
  for (const SelectionItem& item : items) {
    edges.append(item.name);
  }
  return {{QStringLiteral("body"), QJsonObject{{QStringLiteral("body"), items.first().owner},
                                               {QStringLiteral("occurrence"), items.first().occurrence}}},
          {QStringLiteral("edges"), edges}};
}

Selection picksOf(const QJsonObject& rim) {
  const QJsonObject body = rim.value(QStringLiteral("body")).toObject();
  Selection items;
  for (const QJsonValue& edge : rim.value(QStringLiteral("edges")).toArray()) {
    items.append(SelectionItem{SelectKind::Edge, str(body, "body"), edge.toString(), QString(), str(body, "occurrence")});
  }
  return items;
}

// Whether the edges are of one body where it is placed once.
bool ofOneBody(const Selection& items) {
  return std::all_of(items.begin(), items.end(), [&items](const SelectionItem& item) {
    return item.owner == items.first().owner && item.occurrence == items.first().occurrence;
  });
}

const QVector<QPair<QString, QString>>& ways() {
  static const QVector<QPair<QString, QString>> choices = {
      {QStringLiteral("x"), QStringLiteral("+X")}, {QStringLiteral("-x"), QStringLiteral("−X")},
      {QStringLiteral("y"), QStringLiteral("+Y")}, {QStringLiteral("-y"), QStringLiteral("−Y")},
      {QStringLiteral("z"), QStringLiteral("+Z")}, {QStringLiteral("-z"), QStringLiteral("−Z")}};
  return choices;
}

QJsonArray wayOf(const QString& key) {
  const double size = key.startsWith(QLatin1Char('-')) ? -1.0 : 1.0;
  const QChar axis = key.isEmpty() ? QLatin1Char('z') : key.back();
  return QJsonArray{axis == QLatin1Char('x') ? size : 0.0, axis == QLatin1Char('y') ? size : 0.0,
                    axis == QLatin1Char('z') ? size : 0.0};
}

// The key of a direction along an axis; "kept" for another one.
QString keyOf(const QJsonArray& way) {
  for (const auto& [key, label] : ways()) {
    const QJsonArray along = wayOf(key);
    double dot = 0.0;
    double size = 0.0;
    for (int axis = 0; axis < 3; ++axis) {
      dot += along.at(axis).toDouble() * way.at(axis).toDouble();
      size += way.at(axis).toDouble() * way.at(axis).toDouble();
    }
    if (size > 0.0 && dot >= std::sqrt(size) * (1.0 - 1e-9)) {
      return key;
    }
  }
  return QStringLiteral("kept");
}

// The six ways along the axes after `first`, and the one kept before when it
// is none of them.
std::function<QVector<QPair<QString, QString>>(const CommandState&)> wayChoices(const QString& id,
                                                                                const QPair<QString, QString>& first) {
  return [id, first](const CommandState& state) {
    QVector<QPair<QString, QString>> choices;
    if (!first.first.isEmpty()) {
      choices.append(first);
    }
    choices += ways();
    if (state.choice(id) == QLatin1String("kept")) {
      choices.append({QStringLiteral("kept"), QStringLiteral("As Set Before")});
    }
    return choices;
  };
}

QStringList limitLines(const QJsonObject& answer) {
  QStringList lines;
  for (const QJsonValue& value : answer.value(QStringLiteral("limits")).toArray()) {
    lines << modelMessage(value.toString());
  }
  return lines;
}

} // namespace

void MainWindow::registerSimulateLoudspeakerCommands() {
  simulate::FlowStudyKind kind;
  kind.kind = kLoudspeaker;
  kind.resultsCommand = QStringLiteral("simulate.loudspeaker_results");
  kind.settingsCommand = QStringLiteral("simulate.loudspeaker_settings");
  kind.show = [this](const QString& study, const QJsonObject& display) { return showLoudspeaker(study, display); };
  kind.solving = [this, told = std::make_shared<QString>()](const QString& study, const QJsonObject& progress) {
    const QString text = simulate::loudspeakerSolvingText(study, progress);
    const QJsonObject own = progress.value(kLoudspeaker).toObject();
    QString part = str(own, "part");
    if (part == QLatin1String("radiation")) {
      part += QStringLiteral(", %1 of %2")
                  .arg(own.value(QStringLiteral("solved")).toInt())
                  .arg(own.value(QStringLiteral("wanted")).toInt());
    }
    if (!part.isEmpty() && part != *told) {
      *told = part;
      qInfo().noquote() << QStringLiteral("Loudspeaker solving of %1: %2").arg(study, part);
    }
    if (text.isEmpty()) {
      return false;
    }
    showSimulationProgress(text, SimulationWork::Solve);
    return true;
  };
  kind.solved = [this](const QString& study, const QJsonObject& answer) {
    const bool stopped = answer.value(QStringLiteral("stopped")).toBool();
    qInfo().noquote() << QStringLiteral("Loudspeaker solve of %1 %2").arg(study, stopped ? QStringLiteral("stopped")
                                                                                          : QStringLiteral("finished"));
    qInfo().noquote() << simulate::loudspeakerLog(study, answer);
    showStatus(simulate::loudspeakerSolvedText(study, answer),
               stopped ? NoticeLevel::Information : NoticeLevel::Success);
    return true;
  };
  addFlowStudyKind(kind);
  m_registry->add(loudspeakerDriversCommand());
  m_registry->add(driverDataCommand());
  m_registry->add(loudspeakerBoxCommand());
  m_registry->add(loudspeakerSettingsCommand());
  m_registry->add(loudspeakerCrossoverCommand());
  m_registry->add(loudspeakerFitCommand());
  m_registry->add(loudspeakerResultsCommand());
  m_registry->add(loudspeakerSaveCommand());
}

QJsonObject MainWindow::loudspeakerValues(const QString& study) {
  return flowQuery("loudspeaker_box", study).value(QStringLiteral("values")).toObject();
}

bool MainWindow::putLoudspeaker(const QString& study, const QJsonObject& values, const char* panel) {
  const bool done = runModelCommand({{QStringLiteral("cmd"), QStringLiteral("edit_simulation_study")},
                                     {QStringLiteral("name"), study},
                                     {kLoudspeaker, values}});
  qInfo().noquote() << QStringLiteral("Loudspeaker %1 of %2 %3")
                           .arg(QString::fromLatin1(panel), study,
                                done ? QStringLiteral("set")
                                     : QStringLiteral("refused: %1").arg(logname::text(m_lastError)));
  if (done) {
    qInfo().noquote() << simulate::loudspeakerLog(study, flowQuery("simulation_results", study));
  }
  return done;
}

void MainWindow::checkLoudspeaker(const QString& study) {
  const QJsonObject box = flowQuery("loudspeaker_box", study);
  const QJsonObject values = box.value(QStringLiteral("values")).toObject();
  qInfo().noquote() << QStringLiteral("Simulation check %1: ready").arg(study);
  QStringList said{tr("%1 is ready to solve.").arg(study)};
  if (const QString groups = simulate::loudspeakerGroupsHint(box); !groups.isEmpty()) {
    said << groups;
  }
  if (!values.value(QStringLiteral("radiation")).toObject().value(QStringLiteral("solve")).toBool()) {
    showStatus(said.join(QLatin1Char(' ')), said.size() > 1 ? NoticeLevel::Information : NoticeLevel::Success);
    return;
  }
  // The time and the memory before the solve, which can be hours to 20 kHz.
  QJsonObject estimate;
  try {
    estimate = queryObject({{QStringLiteral("query"), QStringLiteral("loudspeaker_estimate")},
                            {QStringLiteral("study"), study},
                            {QStringLiteral("gpu"), simulate::gpuAllowed()}});
  } catch (const std::exception& e) {
    qInfo().noquote() << QStringLiteral("Loudspeaker estimate of %1 refused: %2").arg(study, logname::text(modelText(e)));
    showStatus(errorText(e), NoticeLevel::Warning);
    return;
  }
  const QString text = simulate::loudspeakerEstimateText(estimate);
  qInfo().noquote() << QStringLiteral("Loudspeaker estimate of %1: %2 frequencies")
                           .arg(study)
                           .arg(estimate.value(QStringLiteral("frequencies")).toArray().size());
  said << text << tr("A solve that is stopped goes on from there.");
  showStatus(said.join(QLatin1Char(' ')), NoticeLevel::Information);
}

// A body or a face of a driver may be of a component within it, which has no
// driver data of its own. As the model does, the outermost component on the way
// down that has them is taken; the picked one's own when none has.
QString MainWindow::driverComponentOf(const SelectionItem& item) {
  if (item.kind == SelectKind::Component) {
    return item.owner;
  }
  const QStringList path = item.occurrence.split(QLatin1Char('/'), Qt::SkipEmptyParts);
  if (path.size() > 1) {
    QStringList known;
    try {
      const QJsonObject all = queryObject({{QStringLiteral("query"), QStringLiteral("driver_data")}});
      for (const QJsonValue& value : all.value(QStringLiteral("components")).toArray()) {
        known << str(value.toObject(), "component");
      }
    } catch (const std::exception& e) {
      qInfo().noquote() << QStringLiteral("Drivers not listed: %1").arg(logname::text(modelText(e)));
    }
    for (qsizetype deep = 1; deep <= path.size(); ++deep) {
      const QString component = m_snapshot.occurrenceComponent(path.first(deep).join(QLatin1Char('/')));
      if (!component.isEmpty() && known.contains(component)) {
        return component;
      }
    }
  }
  return m_snapshot.occurrenceComponent(item.occurrence);
}

void MainWindow::openDriverData(const SelectionItem& item) {
  openLoudspeakerPanel(QStringLiteral("simulate.driver_data"), {item});
}

void MainWindow::openLoudspeakerPanel(const QString& id, const Selection& items) {
  // Once the panel or the menu it was asked from is done with its event.
  TestSync::singleShot(0, this, [this, id, items] {
    const auto start = [this, id, items] {
      startCommand(id, items, nullptr);
      if (!m_session || m_session->def().id != id) {
        qInfo().noquote() << QStringLiteral("%1 not opened from a loudspeaker panel").arg(id);
      }
    };
    // One panel is open at a time: Drivers or Results, which it was asked
    // from, closes and loses nothing. Any other command stays open.
    const QString from = m_session ? m_session->def().id : QString();
    if (from == QLatin1String("simulate.loudspeaker_drivers") ||
        from == QLatin1String("simulate.loudspeaker_results")) {
      cancelCommands();
      if (m_session) {
        // It closes when the job it waits for is done.
        whenIdle(this, start);
        return;
      }
    }
    start();
  });
}

// ---------------------------------------------------------------------------
// Drivers

CommandDef MainWindow::loudspeakerDriversCommand() {
  CommandDef def;
  def.id = QStringLiteral("simulate.loudspeaker_drivers");
  def.name = tr("Drivers");
  def.icon = QStringLiteral("simulate-drivers");
  def.tooltip = tr("Shows the study's drivers and opens the data of any of them");
  def.keywords = {QStringLiteral("loudspeaker"), QStringLiteral("driver"), QStringLiteral("woofer"),
                  QStringLiteral("tweeter"), QStringLiteral("passive radiator")};
  // Driver Data has its own OK and undo step.
  def.closeOnly = true;
  const auto open = [this](const QJsonObject& driver) {
    openDriverData(SelectionItem{SelectKind::Component, str(driver, "component"), QString(), QString(),
                                 str(driver, "occurrence")});
  };
  def.inputs = {
      noteInput(QStringLiteral("drivers"),
                [](const CommandState& state) {
                  InputNote note;
                  const QJsonObject box = state.object(kBox);
                  const QJsonArray drivers = box.value(QStringLiteral("drivers")).toArray();
                  note.table = simulate::loudspeakerDrivers(box);
                  if (drivers.isEmpty()) {
                    note.text = tr("No driver is among the study's bodies. A driver is a component with driver data: "
                                   "pick it below.");
                  }
                  for (const QJsonValue& driver : drivers) {
                    note.actions << tr("Driver Data of %1…").arg(str(driver.toObject(), "name"));
                  }
                  note.notice = simulate::loudspeakerProblem(box);
                  note.noticeLevel = NoticeLevel::Warning;
                  note.places = simulate::loudspeakerProblemPlaces(box);
                  return note;
                },
                [open](int action, const CommandState& state, const CommandContext&) {
                  open(state.object(kBox).value(QStringLiteral("drivers")).toArray().at(action).toObject());
                }),
      selectionInput(QStringLiteral("component"), tr("Another Component"),
                     SelectKind::Component | SelectKind::Body | SelectKind::Face, 0, 1)
          .withOnPick([this](const SelectionItem& item, CommandState&, const CommandContext&) {
            openDriverData(item);
          })
          .withTooltip(tr("Click a component to make it a driver or a passive radiator, or a driver to change it")),
  };
  const auto fill = [this](CommandState& state, const CommandContext&) {
    const QString study = simulationStudy();
    const QJsonObject box = flowQuery("loudspeaker_box", study);
    state.setObject(kBox, box);
    qInfo().noquote() << QStringLiteral("Loudspeaker drivers of %1: %2")
                             .arg(study)
                             .arg(box.value(QStringLiteral("drivers")).toArray().size());
  };
  def.init = fill;
  def.modelChanged = fill;
  def.build = [](const CommandState&, const CommandContext&) -> Built { return Built::of(QJsonObject()); };
  def.accept = [](const CommandState&, const CommandContext&) { return true; };
  return def;
}

// ---------------------------------------------------------------------------
// Box

CommandDef MainWindow::loudspeakerBoxCommand() {
  CommandDef def;
  def.id = QStringLiteral("simulate.loudspeaker_box");
  def.name = tr("Box");
  def.icon = QStringLiteral("simulate-speaker-box");
  def.tooltip = tr("Sets the box's ports, damping material and losses, and shows its air");
  def.keywords = {QStringLiteral("loudspeaker"), QStringLiteral("enclosure"), QStringLiteral("port"),
                  QStringLiteral("vent"),        QStringLiteral("tuning"),    QStringLiteral("volume"),
                  QStringLiteral("damping"),     QStringLiteral("leak")};
  const auto lengths = [](const CommandState& row) {
    QVector<QPair<QString, QString>> choices = {{QString(), QStringLiteral("None")}};
    const QString own = row.choice(QStringLiteral("parameter"));
    bool there = own.isEmpty();
    for (const QJsonValue& value : row.whole().object(QStringLiteral("lengths")).value(QStringLiteral("names")).toArray()) {
      choices.append({value.toString(), value.toString()});
      there = there || value.toString() == own;
    }
    if (!there) {
      choices.append({own, own});
    }
    return choices;
  };
  const auto other = [](const CommandState& row) {
    return row.choice(QStringLiteral("material")) == QLatin1String("other");
  };
  const auto loss = [](const char* id, const QString& label, const char* usual, const QString& tooltip) {
    return valueInput(QString::fromLatin1(id), label, ValueKind::Unitless, QString::fromLatin1(usual))
        .withStepMinimum(0.0)
        .withTooltip(tooltip);
  };
  def.inputs = {
      listInput(kPorts, tr("Ports"),
                {textInput(QStringLiteral("name"), tr("Name")).withTooltip(tr("What the results call the port")),
                 selectionInput(QStringLiteral("mouth"), tr("Mouth"), SelectKind::Edge, 1, 0)
                     .withTooltip(tr("The edges around the port's outer opening, which the study closes")),
                 selectionInput(QStringLiteral("inner"), tr("Inner End"), SelectKind::Edge, 0, 0)
                     .withTooltip(tr("The edges around its inner end, for a port that bends; empty: found straight in")),
                 valueInput(QStringLiteral("length"), tr("Length"), ValueKind::Length, QString())
                     .withAuto([](const CommandState&, const CommandContext&) { return MainWindow::tr("as found"); })
                     .withTooltip(tr("The port's length along its middle; empty: the one found")),
                 choiceInput(QStringLiteral("parameter"), tr("Length Parameter"), {}, QString())
                     .withChoices(lengths)
                     .withTooltip(tr("The design's parameter that is the port's length: Tune To changes it"))},
                tr("Add Port"), tr("Port %1"), 0)
          .withTooltip(tr("The box's openings: pick each one's outer rim")),
      listInput(kDamping, tr("Damping Material"),
                {selectionInput(QStringLiteral("body"), tr("Body"), SelectKind::Body, 1, 1)
                     .withTooltip(tr("A body of the study that the sound goes through")),
                 choiceInput(QStringLiteral("material"), tr("Material"),
                             {{QStringLiteral("wool"), QStringLiteral("Wool")},
                              {QStringLiteral("foam"), QStringLiteral("Foam")},
                              {QStringLiteral("felt"), QStringLiteral("Felt")},
                              {QStringLiteral("other"), QStringLiteral("Other Material")}},
                             QStringLiteral("wool"))
                     .withTooltip(tr("What it is made of: loose wool, open-celled foam or felt")),
                 valueInput(QStringLiteral("flow_resistivity"), tr("Flow Resistivity (N·s/m⁴)"), ValueKind::Unitless,
                            QStringLiteral("5000"))
                     .withVisible(other)
                     .withStepMinimum(0.0, true)
                     .withTooltip(tr("How strongly the material resists air that flows through it"))},
                tr("Add Damping Material"), tr("Damping Material %1"), 0)
          .withTooltip(tr("The bodies that fill or line the box")),
      loss("absorption", tr("Q by Absorption"), "100",
           tr("The Q of what the walls and the air take; a smaller one loses more, 0: nothing"))
          .withHeading(tr("Losses")),
      loss("leak", tr("Q by Leaks"), "10", tr("The Q of small leaks; a smaller one loses more, 0: nothing")),
      loss("port", tr("Q by the Port"), "100", tr("The Q of the friction in the port; a smaller one loses more, 0: nothing")),
      noteInput(QStringLiteral("losses_note"),
                [](const CommandState&) {
                  InputNote note;
                  note.text = tr("The losses are usual starting values, not this box's. Once the box is built, change them "
                                 "until its impedance is as measured.");
                  return note;
                },
                nullptr),
      noteInput(QStringLiteral("found"),
                [this](const CommandState&) {
                  InputNote note;
                  const QJsonObject& box = m_loudspeakerBox;
                  note.table = simulate::loudspeakerAir(box, simulate::unitsFor(lengthUnit()));
                  const QString problem = simulate::loudspeakerProblem(box);
                  if (!problem.isEmpty()) {
                    note.notice = problem;
                    note.noticeLevel = NoticeLevel::Warning;
                    note.places = simulate::loudspeakerProblemPlaces(box);
                    return note;
                  }
                  QStringList notes;
                  for (const QJsonValue& value :
                       box.value(QStringLiteral("air")).toObject().value(QStringLiteral("notes")).toArray()) {
                    notes << modelMessage(value.toString());
                  }
                  note.text = notes.join(QLatin1Char('\n'));
                  return note;
                },
                nullptr)
          .withHeading(tr("The box as found")),
      noteInput(QStringLiteral("suggested"),
                [this](const CommandState& state) {
                  InputNote note;
                  note.table = simulate::loudspeakerSuggested(m_loudspeakerBox, state.choice(QStringLiteral("driver")),
                                                              simulate::unitsFor(lengthUnit()));
                  if (note.table.isEmpty()) {
                    note.text = tr("No usual box suits the driver's values, or they are not known yet.");
                  }
                  return note;
                },
                nullptr)
          .withHeading(tr("Usual boxes for the driver")),
      choiceInput(QStringLiteral("driver"), tr("Driver"), {}, QString())
          .withChoices([this](const CommandState&) {
            QVector<QPair<QString, QString>> choices;
            for (const QJsonValue& value : m_loudspeakerBox.value(QStringLiteral("suggested")).toArray()) {
              const QString name = str(value.toObject(), "driver");
              choices.append({name, name});
            }
            return choices;
          })
          .withVisible([this](const CommandState&) {
            return m_loudspeakerBox.value(QStringLiteral("suggested")).toArray().size() > 1;
          })
          .withTooltip(tr("The driver whose usual boxes are shown beside this design")),
  };
  // The study's values with those of the panel; null and `why` when a row is
  // not whole.
  const auto valuesOf = [](const CommandState& state, QString* why, QString* input) {
    const auto refuse = [why, input](const QString& text, const QString& at) {
      *why = text;
      *input = at;
      return QJsonObject();
    };
    QJsonObject values = state.object(QStringLiteral("values"));
    QJsonArray ports;
    for (int i = 0; i < state.rows(kPorts); ++i) {
      const CommandState row = state.row(kPorts, i);
      const Selection& mouth = row.items(QStringLiteral("mouth"));
      const Selection& inner = row.items(QStringLiteral("inner"));
      const QString name = row.text(QStringLiteral("name")).trimmed();
      if (mouth.isEmpty()) {
        return refuse(MainWindow::tr("Pick the edges around the mouth of Port %1.").arg(i + 1), rowKey(kPorts, i, "mouth"));
      }
      if (!ofOneBody(mouth) || (!inner.isEmpty() && !ofOneBody(inner))) {
        return refuse(MainWindow::tr("Port %1: the edges of a rim are of one body.").arg(i + 1),
                      rowKey(kPorts, i, "mouth"));
      }
      QJsonObject port{{QStringLiteral("name"), name.isEmpty() ? QStringLiteral("Port %1").arg(i + 1) : name},
                       {QStringLiteral("mouth"), rimOf(mouth)}};
      if (!inner.isEmpty()) {
        port.insert(QStringLiteral("inner"), rimOf(inner));
      }
      if (isTyped(row, QStringLiteral("length"))) {
        port.insert(QStringLiteral("length"), row.value(QStringLiteral("length")));
      }
      if (!row.choice(QStringLiteral("parameter")).isEmpty()) {
        port.insert(QStringLiteral("parameter"), row.choice(QStringLiteral("parameter")));
      }
      ports.append(port);
    }
    QJsonArray damping;
    for (int i = 0; i < state.rows(kDamping); ++i) {
      const CommandState row = state.row(kDamping, i);
      const Selection& body = row.items(QStringLiteral("body"));
      if (body.isEmpty()) {
        return refuse(MainWindow::tr("Pick the body of Damping Material %1.").arg(i + 1), rowKey(kDamping, i, "body"));
      }
      QJsonObject material{{QStringLiteral("type"), row.choice(QStringLiteral("material"))}};
      if (row.choice(QStringLiteral("material")) == QLatin1String("other")) {
        material.insert(QStringLiteral("flow_resistivity"), row.value(QStringLiteral("flow_resistivity")));
      }
      damping.append(QJsonObject{{QStringLiteral("body"), QJsonObject{{QStringLiteral("body"), body.first().owner},
                                                                      {QStringLiteral("occurrence"), body.first().occurrence}}},
                                 {QStringLiteral("material"), material}});
    }
    for (const char* id : {"absorption", "leak", "port"}) {
      if (!(state.value(QString::fromLatin1(id)) >= 0.0)) {
        return refuse(MainWindow::tr("A loss is 0 or more."), QString::fromLatin1(id));
      }
    }
    values.insert(kPorts, ports);
    values.insert(kDamping, damping);
    values.insert(QStringLiteral("losses"),
                  QJsonObject{{QStringLiteral("absorption"), state.value(QStringLiteral("absorption"))},
                              {QStringLiteral("leak"), state.value(QStringLiteral("leak"))},
                              {QStringLiteral("port"), state.value(QStringLiteral("port"))}});
    return values;
  };
  def.init = [this](CommandState& state, const CommandContext& context) {
    const QString study = simulationStudy();
    const QJsonObject box = flowQuery("loudspeaker_box", study);
    const QJsonObject values = box.value(QStringLiteral("values")).toObject();
    m_loudspeakerBox = box;
    state.setObject(QStringLiteral("values"), values);
    QJsonArray names;
    for (const QJsonValue& value : context.queryArray(QStringLiteral("parameters"))) {
      const QJsonObject parameter = value.toObject();
      if (parameter.value(QStringLiteral("dependencies")).toArray().isEmpty() &&
          simulate::parameterKind(str(parameter, "unit")) == simulate::ParameterKind::Length) {
        names.append(str(parameter, "name"));
      }
    }
    state.setObject(QStringLiteral("lengths"), {{QStringLiteral("names"), names}});
    const QJsonArray ports = values.value(kPorts).toArray();
    state.setRows(kPorts, static_cast<int>(ports.size()));
    for (int i = 0; i < ports.size(); ++i) {
      const QJsonObject port = ports.at(i).toObject();
      state.setText(rowKey(kPorts, i, "name"), str(port, "name"));
      state.setItems(rowKey(kPorts, i, "mouth"), picksOf(port.value(QStringLiteral("mouth")).toObject()));
      state.setItems(rowKey(kPorts, i, "inner"), picksOf(port.value(QStringLiteral("inner")).toObject()));
      if (port.value(QStringLiteral("length")).isDouble()) {
        state.setText(rowKey(kPorts, i, "length"),
                      plainNumber(port.value(QStringLiteral("length")).toDouble()) + QStringLiteral(" mm"));
      }
      state.setChoice(rowKey(kPorts, i, "parameter"), str(port, "parameter"));
    }
    const QJsonArray damping = values.value(kDamping).toArray();
    state.setRows(kDamping, static_cast<int>(damping.size()));
    for (int i = 0; i < damping.size(); ++i) {
      const QJsonObject own = damping.at(i).toObject();
      const QJsonObject body = own.value(QStringLiteral("body")).toObject();
      const QJsonObject material = own.value(QStringLiteral("material")).toObject();
      state.setItems(rowKey(kDamping, i, "body"), {SelectionItem{SelectKind::Body, str(body, "body"), QString(), QString(),
                                                                 str(body, "occurrence")}});
      state.setChoice(rowKey(kDamping, i, "material"), str(material, "type"));
      if (material.value(QStringLiteral("flow_resistivity")).isDouble()) {
        state.setText(rowKey(kDamping, i, "flow_resistivity"),
                      plainNumber(material.value(QStringLiteral("flow_resistivity")).toDouble()));
      }
    }
    const QJsonObject losses = values.value(QStringLiteral("losses")).toObject();
    for (const char* id : {"absorption", "leak", "port"}) {
      state.setText(QString::fromLatin1(id), plainNumber(losses.value(QLatin1String(id)).toDouble()));
    }
    const QJsonArray suggested = box.value(QStringLiteral("suggested")).toArray();
    state.setChoice(QStringLiteral("driver"),
                    suggested.isEmpty() ? QString() : str(suggested.first().toObject(), "driver"));
    qInfo().noquote() << QStringLiteral("Loudspeaker box panel: %1, %2 ports, %3")
                             .arg(study)
                             .arg(ports.size())
                             .arg(box.value(QStringLiteral("found")).toBool() ? QStringLiteral("box found")
                                                                              : QStringLiteral("no box"));
  };
  def.build = [this, valuesOf](const CommandState& state, const CommandContext&) -> Built {
    QString why;
    QString input;
    const QJsonObject values = valuesOf(state, &why, &input);
    return why.isEmpty() ? Built::of({{QStringLiteral("study"), simulationStudy()}, {kLoudspeaker, values}})
                         : Built::asking(why, input);
  };
  // The air of what is picked, in the view and in the panel's tables: the
  // study keeps it at OK, also while the box still leaks.
  def.acceptPreview = [this](const QJsonObject& built) {
    if (built.isEmpty()) {
      showFlowSetting(simulate::ResultsMesh());
      m_loudspeakerWarning.clear();
      return QString();
    }
    const QString study = str(built, "study");
    const QJsonObject box = flowQuery("loudspeaker_box", study, {{kLoudspeaker, built.value(kLoudspeaker)}});
    m_loudspeakerBox = box;
    m_loudspeakerWarning = simulate::loudspeakerProblem(box);
    qInfo().noquote() << QStringLiteral("Loudspeaker box of %1: %2")
                             .arg(study, box.value(QStringLiteral("found")).toBool()
                                             ? QStringLiteral("%1 chamber(s)")
                                                   .arg(box.value(QStringLiteral("air"))
                                                            .toObject()
                                                            .value(QStringLiteral("chambers"))
                                                            .toArray()
                                                            .size())
                                             : QStringLiteral("no box, %1").arg(logname::text(m_loudspeakerWarning)));
    if (m_session && m_session->def().id == QLatin1String("simulate.loudspeaker_box")) {
      m_session->showInputsAgain();
    }
    showFlowSetting(loudspeakerBoxMesh(study, box, built.value(kLoudspeaker).toObject()));
    return QString();
  };
  def.acceptWarning = [this] { return m_loudspeakerWarning; };
  def.accept = [this, valuesOf](const CommandState& state, const CommandContext&) {
    QString why;
    QString input;
    const QJsonObject values = valuesOf(state, &why, &input);
    if (!why.isEmpty()) {
      showHint(why);
      return false;
    }
    return putLoudspeaker(simulationStudy(), values, "box");
  };
  return def;
}

simulate::ResultsMesh MainWindow::loudspeakerBoxMesh(const QString& study, const QJsonObject& box,
                                                     const QJsonObject& values) {
  const simulate::Units units = simulate::unitsFor(lengthUnit());
  if (box.value(QStringLiteral("found")).toBool()) {
    QJsonObject fields{{QStringLiteral("show"), QStringLiteral("chambers")}};
    if (!values.isEmpty()) {
      fields.insert(kLoudspeaker, values);
    }
    simulate::ResultsMesh mesh = simulate::loudspeakerPicture(flowQuery("loudspeaker_picture", study, fields), box, false,
                                                              units, simulate::ColorScale::BlueToViolet)
                                     .mesh;
    mesh.study = study;
    return mesh;
  }
  // Where it leaks.
  simulate::ResultsMesh mesh;
  const QJsonObject problem = box.value(QStringLiteral("problem")).toObject();
  const QJsonArray at = problem.value(QStringLiteral("at")).toArray();
  if (at.size() != 3) {
    return mesh;
  }
  mesh.study = study;
  mesh.quantity = QStringLiteral("leak");
  mesh.rigid = true;
  mesh.scene.title = tr("The box is not closed");
  simulate::FlowMark mark;
  mark.kind = simulate::FlowMark::Kind::Ring;
  mark.at = {at.at(0).toDouble(), at.at(1).toDouble(), at.at(2).toDouble()};
  const QJsonValue width = problem.value(QStringLiteral("width"));
  mark.caption = width.isDouble() ? tr("Opening of %1").arg(simulate::flowText(QString(), width.toDouble(),
                                                                                QStringLiteral("mm"), units, kLoudspeaker))
                                  : tr("Opening");
  mesh.scene.marks.push_back(mark);
  return mesh;
}

// ---------------------------------------------------------------------------
// Loudspeaker Settings

CommandDef MainWindow::loudspeakerSettingsCommand() {
  CommandDef def;
  def.id = QStringLiteral("simulate.loudspeaker_settings");
  def.name = tr("Loudspeaker Settings");
  def.icon = QStringLiteral("simulate-speaker-settings");
  def.tooltip = tr("Sets the voltage, where the loudspeaker plays, and what Solve works out");
  def.keywords = {QStringLiteral("loudspeaker"), QStringLiteral("voltage"),  QStringLiteral("distance"),
                  QStringLiteral("frequency"),   QStringLiteral("radiation"), QStringLiteral("walls"),
                  QStringLiteral("listener"),    QStringLiteral("floor")};
  const auto inside = [](const CommandState& state) { return state.checked(QStringLiteral("inside")); };
  const auto moving = [inside](const CommandState& state) {
    return inside(state) && state.checked(QStringLiteral("walls_move"));
  };
  const auto outside = [](const CommandState& state) { return state.checked(QStringLiteral("outside")); };
  const auto unit = [this](const CommandState&) {
    return simulate::flowUnit(QStringLiteral("°C"), simulate::unitsFor(lengthUnit()));
  };
  def.inputs = {
      valueInput(QStringLiteral("voltage"), tr("Voltage (V)"), ValueKind::Unitless, QStringLiteral("2.83"))
          .withStepMinimum(0.0, true)
          .withTooltip(tr("The amplifier's voltage; 2.83\u00a0V is 1\u00a0W into 8\u00a0Ω, as data sheets use")),
      valueInput(QStringLiteral("distance"), tr("Distance"), ValueKind::Length, QStringLiteral("1000 mm"))
          .withExactDefault()
          .withTooltip(tr("Where the level is given, from the first driver; 1\u00a0m is usual")),
      checkInput(QStringLiteral("in_wall"), tr("Box Response in a Large Wall"), true)
          .withTooltip(tr("As data sheets give it; off: in the open, where the bass is up to 6 dB weaker")),
      valueInput(QStringLiteral("temperature"), tr("Air Temperature (°C)"), ValueKind::Unitless, QStringLiteral("20"))
          .withLabel([unit](const CommandState& state) { return tr("Air Temperature (%1)").arg(unit(state).name); })
          .withKept(simulate::keptIn(unit))
          .withTooltip(tr("It sets the speed of sound")),
      choiceInput(QStringLiteral("listening"), tr("Listener"), {}, QStringLiteral("driver"))
          .withChoices(wayChoices(QStringLiteral("listening"),
                                  {QStringLiteral("driver"), QStringLiteral("Where the Driver Looks")}))
          .withTooltip(tr("The way from the box to the listener; choose it when all drivers go up or down")),
      checkInput(QStringLiteral("inside"), tr("Solve Air and Walls"), true)
          .withHeading(tr("Air and walls"))
          .withTooltip(tr("Works out the standing waves inside and how the panels move")),
      checkInput(QStringLiteral("walls_move"), tr("The Walls Move"), true)
          .withVisible(inside)
          .withTooltip(tr("Off: the walls are as if of stone, and only the air is solved")),
      valueInput(QStringLiteral("inside_highest"), tr("Up To (Hz)"), ValueKind::Unitless, QStringLiteral("1000"))
          .withVisible(inside)
          .withStepMinimum(0.0, true)
          .withTooltip(tr("From 50 to 5000\u00a0Hz; a higher one needs a finer mesh")),
      choiceInput(QStringLiteral("standing"), tr("Stands On"),
                  {{QStringLiteral("feet"), QStringLiteral("Feet")},
                   {QStringLiteral("floor"), QStringLiteral("Its Whole Bottom")},
                   {QStringLiteral("free"), QStringLiteral("Nothing")}},
                  QStringLiteral("feet"))
          .withVisible(moving)
          .withTooltip(tr("What holds the box: feet at its corners, its bottom, or nothing (hung softly)")),
      choiceInput(QStringLiteral("up"), tr("Upwards"), {}, QStringLiteral("z"))
          .withChoices(wayChoices(QStringLiteral("up"), {}))
          .withTooltip(tr("The way up in the design: where the box stands, and the vertical directivity")),
      checkInput(QStringLiteral("outside"), tr("Solve Radiation"), true)
          .withHeading(tr("Radiation"))
          .withTooltip(tr("Works out the sound around the box, with its edges and its directivity")),
      choiceInput(QStringLiteral("surroundings"), tr("Plays"),
                  {{QStringLiteral("open"), QStringLiteral("In the Open")},
                   {QStringLiteral("floor"), QStringLiteral("On a Large Floor")},
                   {QStringLiteral("wall"), QStringLiteral("Against a Large Wall")},
                   {QStringLiteral("floor_and_wall"), QStringLiteral("On a Floor and Against a Wall")}},
                  QStringLiteral("open"))
          .withVisible(outside)
          .withTooltip(tr("What reflects the sound around the box")),
      valueInput(QStringLiteral("lowest"), tr("From (Hz)"), ValueKind::Unitless, QStringLiteral("50"))
          .withVisible(outside)
          .withStepMinimum(0.0, true)
          .withTooltip(tr("The lowest frequency solved")),
      valueInput(QStringLiteral("highest"), tr("To (Hz)"), ValueKind::Unitless, QStringLiteral("5000"))
          .withVisible(outside)
          .withStepMinimum(0.0, true)
          .withTooltip(tr("Up to 20\u00a0000\u00a0Hz; the time grows fast: Check tells it before Solve")),
      choiceInput(QStringLiteral("per_octave"), tr("Per Octave"),
                  {{QStringLiteral("3"), QStringLiteral("3")},
                   {QStringLiteral("6"), QStringLiteral("6")},
                   {QStringLiteral("12"), QStringLiteral("12")},
                   {QStringLiteral("24"), QStringLiteral("24")}},
                  QStringLiteral("6"))
          .withChoices([](const CommandState& state) {
            QVector<QPair<QString, QString>> choices;
            QStringList counts = {QStringLiteral("3"), QStringLiteral("6"), QStringLiteral("12"), QStringLiteral("24")};
            if (!state.choice(QStringLiteral("per_octave")).isEmpty() &&
                !counts.contains(state.choice(QStringLiteral("per_octave")))) {
              counts << state.choice(QStringLiteral("per_octave"));
            }
            for (const QString& count : std::as_const(counts)) {
              choices.append({count, count});
            }
            return choices;
          })
          .withVisible(outside)
          .withTooltip(tr("How many frequencies between one and its double; solved ones stay when it grows")),
      valueInput(QStringLiteral("angle_step"), tr("Angle Step (°)"), ValueKind::Unitless, QStringLiteral("10"))
          .withVisible(outside)
          .withStepMinimum(2.0)
          .withTooltip(tr("Between the directions of the directivity, from 2 to 45°")),
      valueInput(QStringLiteral("around"), tr("Directivity At"), ValueKind::Length, QStringLiteral("2000 mm"))
          .withExactDefault()
          .withVisible(outside)
          .withTooltip(tr("How far from the box the directivity is worked out")),
      choiceInput(QStringLiteral("method"), tr("Method"),
                  {{QStringLiteral("auto"), QStringLiteral("By the Free Memory")},
                   {QStringLiteral("direct"), QStringLiteral("Direct")},
                   {QStringLiteral("iterative"), QStringLiteral("Iterative")}},
                  QStringLiteral("auto"))
          .withVisible(outside)
          .withTooltip(tr("Direct keeps the whole matrix in memory; Iterative needs little memory and more time")),
      noteInput(QStringLiteral("limits"),
                [](const CommandState& state) {
                  InputNote note;
                  note.text = limitLines(state.object(kBox)).join(QLatin1Char('\n'));
                  return note;
                },
                nullptr)
          .withHeading(tr("What the results do not know")),
  };
  def.init = [this, unit](CommandState& state, const CommandContext&) {
    const QString study = simulationStudy();
    const QJsonObject box = flowQuery("loudspeaker_box", study);
    const QJsonObject values = box.value(QStringLiteral("values")).toObject();
    state.setObject(kBox, box);
    state.setObject(QStringLiteral("values"), values);
    const auto put = [&state](const char* id, const QJsonObject& of, const char* key) {
      state.setText(QString::fromLatin1(id), plainNumber(of.value(QLatin1String(key)).toDouble()));
    };
    const auto length = [&state](const char* id, const QJsonObject& of, const char* key) {
      state.setText(QString::fromLatin1(id), plainNumber(of.value(QLatin1String(key)).toDouble()) + QStringLiteral(" mm"));
    };
    const QJsonObject walls = values.value(QStringLiteral("air_and_walls")).toObject();
    const QJsonObject radiation = values.value(QStringLiteral("radiation")).toObject();
    put("voltage", values, "voltage");
    length("distance", values, "distance");
    state.setChecked(QStringLiteral("in_wall"), values.value(QStringLiteral("in_wall")).toBool());
    state.setText(QStringLiteral("temperature"),
                  plainNumber(simulate::toShown(values.value(QStringLiteral("temperature")).toDouble(), unit(state))));
    const QJsonArray listening = values.value(QStringLiteral("listening")).toArray();
    state.setChoice(QStringLiteral("listening"), listening.isEmpty() ? QStringLiteral("driver") : keyOf(listening));
    state.setChecked(QStringLiteral("inside"), walls.value(QStringLiteral("solve")).toBool());
    state.setChecked(QStringLiteral("walls_move"), walls.value(QStringLiteral("walls_move")).toBool());
    put("inside_highest", walls, "highest");
    state.setChoice(QStringLiteral("standing"), str(walls, "standing"));
    state.setChoice(QStringLiteral("up"), keyOf(walls.value(QStringLiteral("up")).toArray()));
    state.setChecked(QStringLiteral("outside"), radiation.value(QStringLiteral("solve")).toBool());
    state.setChoice(QStringLiteral("surroundings"), str(values, "surroundings"));
    put("lowest", radiation, "lowest");
    put("highest", radiation, "highest");
    state.setChoice(QStringLiteral("per_octave"),
                    QString::number(radiation.value(QStringLiteral("per_octave")).toInt()));
    put("angle_step", radiation, "angle_step");
    length("around", radiation, "distance");
    state.setChoice(QStringLiteral("method"), str(radiation, "method"));
  };
  def.build = [](const CommandState& state, const CommandContext&) -> Built {
    const auto within = [&state](const char* id, double low, double high) {
      const double value = state.value(QString::fromLatin1(id));
      return value >= low && value <= high;
    };
    if (!(state.value(QStringLiteral("voltage")) > 0.0)) {
      return Built::failure(tr("The voltage must be above 0."), QStringLiteral("voltage"));
    }
    if (!(state.value(QStringLiteral("distance")) > 0.0)) {
      return Built::failure(tr("The distance must be above 0."), QStringLiteral("distance"));
    }
    if (state.checked(QStringLiteral("inside")) && !within("inside_highest", 50.0, 5000.0)) {
      return Built::failure(tr("Air and Walls is solved up to a frequency from 50 to 5000\u00a0Hz."),
                            QStringLiteral("inside_highest"));
    }
    if (state.checked(QStringLiteral("outside"))) {
      if (!within("highest", 20.0, 20000.0) || !(state.value(QStringLiteral("highest")) > state.value(QStringLiteral("lowest")))) {
        return Built::failure(tr("The radiation goes up from its lowest frequency to at most 20\u00a0000\u00a0Hz."),
                              QStringLiteral("highest"));
      }
      if (!within("angle_step", 2.0, 45.0)) {
        return Built::failure(tr("The angle step must be from 2 to 45°."), QStringLiteral("angle_step"));
      }
      if (!(state.value(QStringLiteral("around")) > 0.0)) {
        return Built::failure(tr("The distance must be above 0."), QStringLiteral("around"));
      }
    }
    return Built::of(QJsonObject());
  };
  def.accept = [this, unit](const CommandState& state, const CommandContext&) {
    QJsonObject values = state.object(QStringLiteral("values"));
    QJsonObject walls = values.value(QStringLiteral("air_and_walls")).toObject();
    QJsonObject radiation = values.value(QStringLiteral("radiation")).toObject();
    const auto number = [&state](const char* id) { return state.value(QString::fromLatin1(id)); };
    values.insert(QStringLiteral("voltage"), number("voltage"));
    values.insert(QStringLiteral("distance"), number("distance"));
    values.insert(QStringLiteral("in_wall"), state.checked(QStringLiteral("in_wall")));
    values.insert(QStringLiteral("temperature"), simulate::toModel(number("temperature"), unit(state)));
    const QString listening = state.choice(QStringLiteral("listening"));
    if (listening == QLatin1String("driver")) {
      values.remove(QStringLiteral("listening"));
    } else if (listening != QLatin1String("kept")) {
      values.insert(QStringLiteral("listening"), wayOf(listening));
    }
    walls.insert(QStringLiteral("solve"), state.checked(QStringLiteral("inside")));
    walls.insert(QStringLiteral("walls_move"), state.checked(QStringLiteral("walls_move")));
    walls.insert(QStringLiteral("standing"), state.choice(QStringLiteral("standing")));
    if (state.choice(QStringLiteral("up")) != QLatin1String("kept")) {
      walls.insert(QStringLiteral("up"), wayOf(state.choice(QStringLiteral("up"))));
    }
    // What is hidden keeps what the study has.
    if (state.checked(QStringLiteral("inside"))) {
      walls.insert(QStringLiteral("highest"), number("inside_highest"));
    }
    radiation.insert(QStringLiteral("solve"), state.checked(QStringLiteral("outside")));
    if (state.checked(QStringLiteral("outside"))) {
      radiation.insert(QStringLiteral("lowest"), number("lowest"));
      radiation.insert(QStringLiteral("highest"), number("highest"));
      radiation.insert(QStringLiteral("per_octave"), state.choice(QStringLiteral("per_octave")).toInt());
      radiation.insert(QStringLiteral("angle_step"), number("angle_step"));
      radiation.insert(QStringLiteral("distance"), number("around"));
      radiation.insert(QStringLiteral("method"), state.choice(QStringLiteral("method")));
      values.insert(QStringLiteral("surroundings"), state.choice(QStringLiteral("surroundings")));
    }
    values.insert(QStringLiteral("air_and_walls"), walls);
    values.insert(QStringLiteral("radiation"), radiation);
    return putLoudspeaker(simulationStudy(), values, "settings");
  };
  return def;
}

} // namespace mitcad
