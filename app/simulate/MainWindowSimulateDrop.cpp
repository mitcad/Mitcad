// SPDX-License-Identifier: MIT
// Drop studies in the Simulate workspace (mitcad#7011,
// app/command-notes/drop.md; core/model-api/src/reference/simulation.md
// "Simulation: drop"):
//
// - Drop Test: the bodies' fall on a hard floor or a hard ball's knock, how hard,
//   what hits first or the way down, the friction, the time solved and mass
//   scaling;
// - how long a solve takes, told by Check and after Drop Test's OK before it is
//   started, and what is left of it while it runs;
// - Drop Test Results: the highest stress of the whole time on the bodies, or a
//   value at a moment, the numbers, the forces and decelerations over the
//   time, and the energies as the solve's own check;
// - the motion's player under the view (DropPlayerDock), while a drop
//   study's results are shown.
//
// The study is one of m_flowKinds, whose hooks (its picture, its Results
// panel, the progress and the end of a solve) are not only a flow study's; it
// is no flow study (simulate::isFlowKind). Its words, tables and charts are
// in DropResults.cpp.
#include "../MainWindow.hpp"
#include "../framework/Command.hpp"
#include "../framework/CommandRegistry.hpp"
#include "../framework/Json.hpp"
#include "../framework/ModelMessages.hpp"
#include "../framework/TestSync.hpp"
#include "../mcp/LogNames.hpp"
#include "AirflowResults.hpp"
#include "DropPlayerDock.hpp"
#include "DropResults.hpp"
#include "FlowStudyPanels.hpp"
#include "MeshingText.hpp"
#include "SimulationResults.hpp"
#include "KeptInUnit.hpp"
#include "SimulationUnits.hpp"

#include <algorithm>
#include <cmath>
#include <cstddef>
#include <map>
#include <memory>
#include <optional>
#include <utility>
#include <vector>

#include <QCoreApplication>
#include <QJsonArray>
#include <QJsonObject>
#include <QStringList>
#include <QtLogging>

namespace mitcad {
namespace {

using Choices = QVector<QPair<QString, QString>>;

const QString kDrop = QStringLiteral("drop");
const QString kResultsPanel = QStringLiteral("simulate.drop_results");
// Drop Test's inputs.
const QString kImpact = QStringLiteral("impact");
const QString kGiven = QStringLiteral("given");
const QString kHeight = QStringLiteral("height");
const QString kSpeed = QStringLiteral("speed");
const QString kMass = QStringLiteral("mass");
const QString kDiameter = QStringLiteral("diameter");
const QString kAt = QStringLiteral("at");
const QString kFlies = QStringLiteral("flies");
const QString kFloor = QStringLiteral("floor");
const QString kBy = QStringLiteral("by");
const QString kFirst = QStringLiteral("first");
const QString kDown = QStringLiteral("down");
const QString kFriction = QStringLiteral("friction");
const QString kTime = QStringLiteral("time");
const QString kFrames = QStringLiteral("frames");
const QString kScaling = QStringLiteral("mass_scaling");
const QString kStep = QStringLiteral("step");
const QString kCustom = QStringLiteral("custom");
// The components of a Custom direction: the way down's and the ball's.
const char* const kDownParts[] = {"down_x", "down_y", "down_z"};
const char* const kFliesParts[] = {"flies_x", "flies_y", "flies_z"};
// What the panel read: the study, and each number's text with its value, so
// that a number left alone keeps its value to the last digit.
const QString kStudy = QStringLiteral("study");
const QString kKept = QStringLiteral("kept");
// Drop Test Results' inputs and its answer.
const QString kQuantity = QStringLiteral("quantity");
const QString kColors = QStringLiteral("colors");
const QString kResults = QStringLiteral("results");

// What the bodies' colors show.
const QString kHighest = QStringLiteral("highest_stress");
const QString kPermanent = QStringLiteral("permanent_displacement");
const QString kStress = QStringLiteral("von_mises");
const QString kDisplacement = QStringLiteral("displacement");
const QString kPlastic = QStringLiteral("plastic_strain");

// The fastest impact and the most moments kept, as the model has them
// (simulation::drop::MAX_SPEED, impact::MAX_FRAMES).
constexpr double kFastest = 1000.0;
constexpr double kMostMoments = 400.0;
// The pictures of a motion kept once drawn (bytes): the second play is then
// quicker; past it each is asked for again.
constexpr std::size_t kPictureBytes = 256u * 1024u * 1024u;

// The choices' labels: those of a fixed list are given in English to the
// panels, which translate them in the "Choice" context, the others by
// choiceText. The directions' are MainWindowSimulateAirflow.cpp's.
[[maybe_unused]] const char* const kDropChoices[] = {
    QT_TRANSLATE_NOOP("Choice", "Fall"),
    QT_TRANSLATE_NOOP("Choice", "Knock"),
    QT_TRANSLATE_NOOP("Choice", "Height"),
    QT_TRANSLATE_NOOP("Choice", "Speed"),
    QT_TRANSLATE_NOOP("Choice", "What Hits First"),
    QT_TRANSLATE_NOOP("Choice", "Direction"),
    QT_TRANSLATE_NOOP("Choice", "Square into the Surface"),
    // What the view shows.
    QT_TRANSLATE_NOOP("Choice", "Highest stress of the whole time"),
    QT_TRANSLATE_NOOP("Choice", "Permanent deformation"),
    QT_TRANSLATE_NOOP("Choice", "Stress at the moment"),
    QT_TRANSLATE_NOOP("Choice", "Displacement at the moment"),
    QT_TRANSLATE_NOOP("Choice", "Plastic strain at the moment")};

QString choiceText(const char* label) { return QCoreApplication::translate("Choice", label); }

QString dropText(double value) { return QString::number(value, 'g', 12); }

bool isChosen(const CommandState& state, const QString& input, const char* option) {
  return state.choice(input) == QLatin1String(option);
}

bool isTyped(const CommandState& state, const QString& id) { return !state.text(id).trimmed().isEmpty(); }

// The six directions along the design's axes, after `first`, and Custom.
Choices directionChoices(const Choices& first = {}) {
  return first + Choices{{QStringLiteral("x"), QStringLiteral("+X")},
                         {QStringLiteral("-x"), QStringLiteral("−X")},
                         {QStringLiteral("y"), QStringLiteral("+Y")},
                         {QStringLiteral("-y"), QStringLiteral("−Y")},
                         {QStringLiteral("z"), QStringLiteral("+Z")},
                         {QStringLiteral("-z"), QStringLiteral("−Z")},
                         {kCustom, QStringLiteral("Custom")}};
}

// The face, edge or corner a pick names, as the study keeps it.
QJsonObject entityOf(const Selection& items) {
  if (items.isEmpty()) {
    return QJsonObject();
  }
  const SelectionItem& item = items.first();
  const char* list = item.kind == SelectKind::Face     ? "faces"
                     : item.kind == SelectKind::Edge   ? "edges"
                     : item.kind == SelectKind::Vertex ? "vertices"
                                                       : nullptr;
  return list == nullptr ? QJsonObject() : QJsonObject{{QLatin1String(list), QJsonArray{item.name}}};
}

// The pick of a kept one, on the study's first body: the name is the model's,
// the body only places the highlight.
Selection pickOf(const QJsonObject& entity, const QString& body) {
  Selection items;
  const std::pair<const char*, SelectKind> kinds[] = {
      {"faces", SelectKind::Face}, {"edges", SelectKind::Edge}, {"vertices", SelectKind::Vertex}};
  for (const auto& [key, kind] : kinds) {
    for (const QJsonValue& name : entity.value(QLatin1String(key)).toArray()) {
      items.append(SelectionItem{kind, body, name.toString(), QString()});
    }
  }
  return items;
}

QJsonObject dropOf(const QJsonObject& results) { return results.value(kDrop).toObject(); }

QJsonObject solvedDrop(const CommandState& state) { return dropOf(state.object(kResults)); }

bool bodyYields(const QJsonObject& drop) {
  const QJsonArray bodies = drop.value(QStringLiteral("bodies")).toArray();
  return std::any_of(bodies.begin(), bodies.end(), [](const QJsonValue& body) {
    return body.toObject().value(kPlastic).isObject();
  });
}

// Whether a quantity is one at a moment and not of the whole time.
bool atMoment(const QString& quantity) {
  return quantity == kStress || quantity == kDisplacement || quantity == kPlastic;
}

Choices dropQuantities(const QJsonObject& drop) {
  const bool yields = bodyYields(drop);
  Choices choices = {{kHighest, choiceText("Highest stress of the whole time")}};
  if (yields) {
    choices.append(qMakePair(kPermanent, choiceText("Permanent deformation")));
  }
  choices.append(qMakePair(kStress, choiceText("Stress at the moment")));
  choices.append(qMakePair(kDisplacement, choiceText("Displacement at the moment")));
  if (yields) {
    choices.append(qMakePair(kPlastic, choiceText("Plastic strain at the moment")));
  }
  return choices;
}

// A quantity among those there are; the highest stress for any other.
QString offeredQuantity(const QString& quantity, const QJsonObject& drop) {
  const Choices choices = dropQuantities(drop);
  const bool offered = std::any_of(choices.begin(), choices.end(),
                                   [&quantity](const auto& choice) { return choice.first == quantity; });
  return offered ? quantity : kHighest;
}

double peakOf(const QJsonObject& drop, const char* key) {
  return drop.value(QLatin1String(key)).toObject().value(QStringLiteral("value")).toDouble();
}

// The largest value of a quantity over the whole time, in the model's unit; 0
// for one whose picture has its own range.
double largestOf(const QString& quantity, const QJsonObject& drop) {
  if (quantity == kHighest || quantity == kStress) {
    return peakOf(drop, "highest_stress");
  }
  if (quantity == kDisplacement) {
    return peakOf(drop, "largest_displacement");
  }
  double most = 0.0;
  if (quantity == kPlastic) {
    for (const QJsonValue& body : drop.value(QStringLiteral("bodies")).toArray()) {
      most = std::max(most, peakOf(body.toObject(), "plastic_strain"));
    }
  }
  return most;
}

// The legend's title: at a moment with its time.
QString dropTitle(const QString& quantity, double time) {
  if (quantity == kPermanent) {
    return choiceText("Permanent deformation");
  }
  const QString moment = simulate::dropTimeText(time);
  if (quantity == kStress) {
    return MainWindow::tr("Von Mises stress at %1").arg(moment);
  }
  if (quantity == kDisplacement) {
    return MainWindow::tr("Displacement at %1").arg(moment);
  }
  if (quantity == kPlastic) {
    return MainWindow::tr("Plastic strain at %1").arg(moment);
  }
  return choiceText("Highest stress of the whole time");
}

std::size_t bytesOf(const simulate::ResultsMesh& mesh) {
  return (mesh.points.size() + mesh.values.size()) * sizeof(float) +
         (mesh.triangles.size() + mesh.creases.size() + mesh.edges.size() + mesh.elementEdges.size() +
          mesh.grid.size()) *
             sizeof(int);
}

} // namespace

// What the player and the pictures read of the shown drop study's results:
// asked once, dropped when the design changes, a solve ends or another study
// is shown.
struct MainWindow::DropMotion {
  QString study;
  QString unit; // the design's length unit the pictures are in
  QJsonObject drop;
  std::vector<double> times;
  QString quantity;
  QString colors;
  // The pictures drawn, by their moment; -1 for the whole time's.
  std::map<int, simulate::ResultsMesh> pictures;
  std::size_t held = 0;
};

void MainWindow::registerSimulateDropCommands() {
  simulate::FlowStudyKind kind;
  kind.kind = kDrop;
  kind.resultsCommand = kResultsPanel;
  kind.settingsCommand = QStringLiteral("simulate.drop");
  kind.show = [this](const QString& study, const QJsonObject& display) { return showDropResults(study, display); };
  kind.solving = [this](const QString& study, const QJsonObject& progress) { return dropSolving(study, progress); };
  kind.solved = [this](const QString& study, const QJsonObject& answer) {
    const QJsonObject drop = dropOf(answer);
    const QString verdict = simulate::dropVerdict(drop, simulate::unitsFor(lengthUnit()));
    if (verdict.isEmpty()) {
      return false;
    }
    qInfo().noquote() << QStringLiteral("Drop solved: %1: %2").arg(study, simulate::loggedText(verdict));
    //: %1 a study, %2 sentences of what happened.
    showStatus(tr("%1 solved. %2").arg(study, verdict),
               simulate::dropDamages(drop) ? NoticeLevel::Warning : NoticeLevel::Success);
    return true;
  };
  addFlowStudyKind(kind);
  m_registry->add(dropCommand());
  m_registry->add(dropResultsCommand());
}

QJsonObject MainWindow::dropValues(const QString& study) const {
  return m_snapshot.simulationStudy(study).value(kDrop).toObject();
}

// ---------------------------------------------------------------------------
// How long a solve takes

void MainWindow::tellDropEstimate(const QString& study, const QStringList& notes) {
  if (modelBusy()) {
    whenIdle(this, [this, study, notes] { tellDropEstimate(study, notes); });
    return;
  }
  const int asked = ++m_dropEstimateAsked;
  const QJsonObject definition = m_snapshot.simulationStudy(study);
  showStatus(tr("%1 is ready to solve. Estimating how long it takes…").arg(study), NoticeLevel::Progress);
  countSimulationElements(
      compactJson(QJsonObject{{QStringLiteral("study"), study}}),
      [this, study, notes, definition, asked](const QJsonObject& answer, const QString& refused) {
        // Asked anew since, or being solved: that says it.
        if (asked != m_dropEstimateAsked || m_simulationSolve != nullptr) {
          return;
        }
        const QJsonObject now = m_snapshot.simulationStudy(study);
        if (now != definition) {
          // Changed meanwhile: checked and counted as it is now.
          if (!now.isEmpty()) {
            runSimulationAction(QStringLiteral("check"), study);
          }
          return;
        }
        QStringList said{tr("%1 is ready to solve.").arg(study)};
        NoticeLevel level = notes.isEmpty() ? NoticeLevel::Success : NoticeLevel::Information;
        const QString takes = simulate::dropEstimateText(answer.value(QStringLiteral("solve")).toObject());
        if (!takes.isEmpty()) {
          said << takes;
        } else {
          said << (refused.isEmpty() ? tr("How long it takes is not known before its mesh is made.")
                                     : tr("How long it takes could not be estimated: %1").arg(refused));
          level = NoticeLevel::Information;
        }
        if (!answer.value(QStringLiteral("fits")).toBool(true)) {
          const QJsonObject memory = answer.value(QStringLiteral("memory")).toObject();
          //: %1 and %2 amounts of memory with their unit ("2.7 GB").
          said << tr("Solving it needs about %1 of memory, more than the %2 the solver may use. "
                     "A larger element size needs less.")
                      .arg(simulate::memoryText(memory.value(QStringLiteral("needed")).toDouble()),
                           simulate::memoryText(memory.value(QStringLiteral("limit")).toDouble()));
          level = NoticeLevel::Warning;
        }
        if (!notes.isEmpty()) {
          said << tr("Note: %1").arg(notes.join(QStringLiteral("; ")));
        }
        qInfo().noquote() << QStringLiteral("Drop estimate of %1: %2")
                                 .arg(study, takes.isEmpty() ? QStringLiteral("none") : simulate::loggedText(takes));
        showStatus(said.join(QLatin1Char(' ')), level);
      });
}

void MainWindow::beginDropSolve(const QString& study) {
  if (str(m_snapshot.simulationStudy(study), "kind") != kDrop) {
    return;
  }
  const int run = m_dropSolve.run + 1;
  m_dropSolve = DropSolve();
  m_dropSolve.run = run;
  m_dropSolve.study = study;
  m_dropSolve.automatic =
      !m_snapshot.simulationStudy(study).value(QStringLiteral("drop")).toObject().contains(QStringLiteral("time"));
  ++m_dropEstimateAsked; // a check's estimate says nothing more
  if (!m_simulationResultsOn) {
    m_simulationResultsOn = true;
    qInfo().noquote() << QStringLiteral("Simulation results switch: on by the drop's Solve");
  }
  // Counted beside the meshing: told before the solve itself starts.
  countSimulationElements(compactJson(QJsonObject{{QStringLiteral("study"), study}}),
                          [this, study, run](const QJsonObject& answer, const QString& refused) {
                            if (!refused.isEmpty()) {
                              qInfo().noquote()
                                  << QStringLiteral("Drop solve of %1 not estimated: %2")
                                         .arg(study, logname::text(refused));
                              return;
                            }
                            const QJsonObject solve = answer.value(QStringLiteral("solve")).toObject();
                            if (m_dropSolve.run != run || solve.isEmpty()) {
                              return;
                            }
                            m_dropSolve.seconds = solve.value(QStringLiteral("seconds")).toDouble();
                            const QString takes = simulate::loggedText(simulate::dropEstimateText(solve));
                            qInfo().noquote() << QStringLiteral("Drop solve of %1: %2").arg(study, takes);
                          });
}

bool MainWindow::dropSolving(const QString& study, const QJsonObject& progress) {
  const QString stage = str(progress, "stage");
  const bool meshing = stage == QLatin1String("mesh");
  if (m_dropSolve.study != study || (!meshing && stage != QLatin1String("solve"))) {
    return false;
  }
  if (stage != m_dropSolve.stage) {
    m_dropSolve.stage = stage;
    m_dropSolve.clock.start();
    qInfo().noquote() << QStringLiteral("Simulation solve %1 progress: %2").arg(study, stage);
  }
  if (meshing) {
    QString said = simulate::solveMeshingText(study, progress.value(QStringLiteral("meshing")).toObject());
    if (m_dropSolve.seconds >= 1.0) {
      const QString takes = simulate::durationText(m_dropSolve.seconds);
      if (m_dropSolve.automatic) {
        //: After the line of the meshing; %1 a time of the clock ("12 min").
        said += QLatin1Char(' ') + tr("Solving then takes up to about %1.").arg(takes);
      } else {
        //: After the line of the meshing; %1 a time of the clock ("12 min").
        said += QLatin1Char(' ') + tr("Solving then takes about %1.").arg(takes);
      }
    }
    showSimulationProgress(said, SimulationWork::Solve); // with Cancel beside it (mitcad#6426)
    return true;
  }
  showSimulationProgress(simulate::dropSolvingText(study, progress.value(QStringLiteral("fraction")).toDouble(),
                                                   static_cast<double>(m_dropSolve.clock.elapsed()) / 1000.0,
                                                   m_dropSolve.seconds, m_dropSolve.automatic),
                         SimulationWork::Solve);
  return true;
}

void MainWindow::forgetDropDisplay(const QString& study, const QJsonObject& result) {
  if (str(m_snapshot.simulationStudy(study), "kind") != kDrop) {
    return;
  }
  m_dropMotion.reset();
  if (result.value(QStringLiteral("from_cache")).toBool()) {
    return;
  }
  // New results start with their highest stress, at its moment.
  m_dropMoments.remove(study);
  m_dropPlayerClosed = false;
  const auto shown = m_simulationDisplays.find(study);
  if (shown != m_simulationDisplays.end()) {
    QJsonObject display = shown->value(QStringLiteral("flow")).toObject();
    display.remove(kQuantity);
    *shown = QJsonObject{{QStringLiteral("study"), study}, {QStringLiteral("flow"), display}};
  }
}

// ---------------------------------------------------------------------------
// The picture and the motion

bool MainWindow::readDropMotion(const QString& study) {
  if (m_dropMotion && m_dropMotion->study == study && m_dropMotion->unit == lengthUnit()) {
    return true;
  }
  m_dropMotion.reset();
  // Read from the results folder when the session has none (mitcad#5924).
  const QJsonObject answer =
      flowQuery("simulation_results", study, {{QStringLiteral("cache"), simulationCacheFolder()}});
  const QJsonObject drop = dropOf(answer);
  if (!answer.value(QStringLiteral("solved")).toBool() || drop.isEmpty()) {
    return false;
  }
  m_dropMotion = std::make_shared<DropMotion>();
  m_dropMotion->study = study;
  m_dropMotion->unit = lengthUnit();
  m_dropMotion->drop = drop;
  m_dropMotion->times = simulate::dropTimes(drop);
  return true;
}

int MainWindow::dropMomentOf(const QString& study) const {
  if (!m_dropMotion) {
    return 0;
  }
  const double highest =
      m_dropMotion->drop.value(kHighest).toObject().value(QStringLiteral("time")).toDouble();
  return simulate::nearestDropTime(m_dropMotion->times, m_dropMoments.value(study, highest));
}

simulate::ResultsMesh MainWindow::dropPicture(int moment) {
  DropMotion& motion = *m_dropMotion;
  const auto known = motion.pictures.find(moment);
  if (known != motion.pictures.end()) {
    return known->second;
  }
  QJsonObject fields{{kQuantity, motion.quantity}};
  if (motion.quantity == kHighest) {
    fields = QJsonObject{{kQuantity, kStress}, {QStringLiteral("load_case"), QStringLiteral("Highest stress")}};
  }
  fields.insert(QStringLiteral("elements"), true); // read under the pointer (mitcad#8205)
  double time = 0.0;
  if (moment >= 0 && static_cast<std::size_t>(moment) < motion.times.size()) {
    time = motion.times[static_cast<std::size_t>(moment)];
    fields.insert(kTime, time);
  }
  simulate::ResultsMesh mesh = simulate::ResultsMesh::of(flowQuery("simulation_field", motion.study, fields));
  if (mesh.empty()) {
    return mesh;
  }
  // The largest value's place is marked; that of the lowest says nothing.
  mesh.markers.erase(std::remove_if(mesh.markers.begin(), mesh.markers.end(),
                                    [](const simulate::ResultsMarker& marker) {
                                      return marker.kind != simulate::ResultsMarker::Kind::Highest &&
                                             marker.kind != simulate::ResultsMarker::Kind::HiddenHighest;
                                    }),
                     mesh.markers.end());
  mesh.title = dropTitle(motion.quantity, time);
  mesh.colorScale = simulate::colorScaleOf(motion.colors);
  // One range for the whole motion, from nothing to the largest value of the
  // whole time: a color means the same in each picture.
  const simulate::Units units = simulate::unitsFor(motion.unit);
  const simulate::QuantityUnit unit = mesh.unit == QLatin1String("MPa")  ? units.stress
                                      : mesh.unit == QLatin1String("mm") ? units.length
                                                                         : simulate::QuantityUnit{};
  simulate::showInUnits(mesh, units);
  const double most = largestOf(motion.quantity, motion.drop);
  if (most > 0.0) {
    mesh.fixedRange = true;
    mesh.rangeMin = 0.0;
    mesh.rangeMax = simulate::toShown(most, unit);
  }
  const std::size_t size = bytesOf(mesh);
  if (motion.held + size <= kPictureBytes) {
    motion.held += size;
    motion.pictures.emplace(moment, mesh);
  }
  return mesh;
}

QString MainWindow::showDropResults(const QString& study, const QJsonObject& display) {
  if (!readDropMotion(study)) {
    return tr("%1 has no results yet: solve it first.").arg(study);
  }
  DropMotion& motion = *m_dropMotion;
  const QString quantity = offeredQuantity(str(display, "quantity"), motion.drop);
  const QString colors = str(display, "colors");
  if (motion.quantity != quantity || motion.colors != colors) {
    motion.quantity = quantity;
    motion.colors = colors;
    motion.pictures.clear();
    motion.held = 0;
  }
  const int moment = dropMomentOf(study);
  simulate::ResultsMesh mesh = dropPicture(atMoment(quantity) ? moment : -1);
  if (mesh.empty()) {
    return tr("%1 has no results yet: solve it first.").arg(study);
  }
  // No label jumps about while the motion plays.
  const bool playing = m_dropPlayer != nullptr && m_dropPlayer->playing();
  mesh.showMarkers = !playing;
  m_simulationCurrent = mesh.current;
  m_dropDrawing = true;
  setSimulationShown(mesh);
  m_dropDrawing = false;
  showDropPlayer(moment);
  if (!playing) {
    qInfo().noquote()
        << QStringLiteral("Drop picture of %1: %2, %3").arg(study, quantity, simulate::loggedText(mesh.title));
  }
  return QString();
}

void MainWindow::goToDropMoment(int moment) {
  if (m_simulationShown.empty()) {
    return;
  }
  const QString study = m_simulationShown.study;
  // A job has the model: the moment the player stands at then is drawn as
  // soon as it is free, unless its picture is at hand.
  const bool drawn = m_dropMotion && m_dropMotion->study == study && atMoment(m_dropMotion->quantity) &&
                     m_dropMotion->pictures.count(moment) > 0;
  if (modelBusy() && !drawn) {
    if (!m_dropMomentWaits) {
      m_dropMomentWaits = true;
      whenIdle(this, [this] {
        m_dropMomentWaits = false;
        if (m_dropPlayer != nullptr && !m_dropPlayer->isHidden()) {
          goToDropMoment(m_dropPlayer->moment());
        }
      });
    }
    return;
  }
  if (!readDropMotion(study) || static_cast<std::size_t>(std::max(0, moment)) >= m_dropMotion->times.size()) {
    return;
  }
  m_dropMoments.insert(study, m_dropMotion->times[static_cast<std::size_t>(std::max(0, moment))]);
  QJsonObject shown = m_simulationDisplays.value(study);
  QJsonObject display = shown.value(QStringLiteral("flow")).toObject();
  if (!atMoment(offeredQuantity(str(display, "quantity"), m_dropMotion->drop))) {
    // The whole time's picture has no moment: the stress at it instead, in
    // the open panel too, whose preview then draws it.
    display.insert(kQuantity, kStress);
    shown = QJsonObject{{QStringLiteral("study"), study}, {QStringLiteral("flow"), display}};
    m_simulationDisplays.insert(study, shown);
    if (chooseInCommand(kResultsPanel, kQuantity, kStress)) {
      return;
    }
  }
  const QString why = showDropResults(study, display);
  if (!why.isEmpty()) {
    qInfo().noquote() << QStringLiteral("Drop picture of %1 not shown: %2").arg(study, logname::text(why));
  }
}

void MainWindow::showDropPlayer(int moment) {
  if (m_dropPlayerClosed || !m_dropMotion) {
    return;
  }
  if (m_dropPlayer == nullptr) {
    m_dropPlayer = new DropPlayerDock(this);
    addDockWidget(Qt::BottomDockWidgetArea, m_dropPlayer);
    m_dropPlayer->hide();
    connect(m_dropPlayer.data(), &DropPlayerDock::momentChanged, this, [this](int at) { goToDropMoment(at); });
    connect(m_dropPlayer.data(), &DropPlayerDock::playingChanged, this, [this](bool playing) {
      qInfo().noquote() << QStringLiteral("Drop motion: %1").arg(playing ? QStringLiteral("playing")
                                                                        : QStringLiteral("stopped"));
      if (!playing && !m_simulationShown.empty() && m_dropMotion &&
          m_dropMotion->study == m_simulationShown.study) {
        // The still picture with its label, once the last step is drawn.
        TestSync::singleShot(0, this, [this] {
          if (m_dropPlayer != nullptr && !m_dropPlayer->isHidden() && !m_dropPlayer->playing()) {
            goToDropMoment(m_dropPlayer->moment());
          }
        });
      }
    });
    connect(m_dropPlayer.data(), &DropPlayerDock::closed, this, [this] {
      m_dropPlayerClosed = true;
      qInfo().noquote() << QStringLiteral("Drop player: closed");
    });
  }
  const double end = m_dropMotion->drop.value(QStringLiteral("end")).toDouble();
  m_dropPlayer->setMoments(m_dropMotion->study, m_dropMotion->times, end, moment);
  if (m_dropPlayer->isHidden()) {
    m_dropPlayer->show();
    m_dropPlayer->raise();
    qInfo().noquote() << QStringLiteral("Drop player: %1, %2 moments to %3")
                             .arg(m_dropMotion->study)
                             .arg(m_dropMotion->times.size())
                             .arg(simulate::loggedText(simulate::dropTimeText(end)));
  }
}

void MainWindow::hideDropPlayer() {
  // Closed by hand it stays so while the study's results are shown.
  m_dropPlayerClosed = false;
  if (m_dropPlayer == nullptr || m_dropPlayer->isHidden()) {
    return;
  }
  m_dropPlayer->hide();
  // A page that hid it does not show it again.
  const QString name = m_dropPlayer->objectName();
  for (QStringList* hidden :
       {&m_startHiddenDocks, &m_renderHiddenDocks, &m_drawingHiddenDocks, &m_pageHiddenDocks, &m_coveredDocks}) {
    hidden->removeAll(name);
  }
  qInfo().noquote() << QStringLiteral("Drop player: hidden");
}

// ---------------------------------------------------------------------------
// Drop Test

CommandDef MainWindow::dropCommand() {
  CommandDef def;
  def.id = QStringLiteral("simulate.drop");
  def.name = tr("Drop Test");
  def.icon = QStringLiteral("simulate-drop");
  def.tooltip = tr("Sets how the bodies fall on a hard floor, or how a hard ball knocks them");
  def.keywords = {QStringLiteral("simulation"), QStringLiteral("drop"),   QStringLiteral("fall"),
                  QStringLiteral("impact"),     QStringLiteral("knock"),  QStringLiteral("crash"),
                  QStringLiteral("floor"),      QStringLiteral("ball"),   QStringLiteral("height"),
                  QStringLiteral("friction"),   QStringLiteral("explicit")};
  const auto falls = [](const CommandState& state) { return isChosen(state, kImpact, "fall"); };
  const auto knocks = [](const CommandState& state) { return isChosen(state, kImpact, "knock"); };
  const auto byHeight = [](const CommandState& state) { return isChosen(state, kGiven, "height"); };
  const auto hasFloor = [falls](const CommandState& state) { return falls(state) || state.checked(kFloor); };
  const auto picksFirst = [hasFloor](const CommandState& state) {
    return hasFloor(state) && isChosen(state, kBy, "first");
  };
  const auto byDirection = [hasFloor](const CommandState& state) {
    return hasFloor(state) && isChosen(state, kBy, "direction");
  };
  const auto scales = [](const CommandState& state) { return state.checked(kScaling); };
  // The speed of the impact, m/s; not a number while it is not given.
  const auto speedOf = [this, byHeight](const CommandState& state) {
    const double height = state.value(kHeight);
    return byHeight(state)
               ? (std::isfinite(height) ? simulate::impactSpeed(height) : height)
               : simulate::toModel(state.value(kSpeed), simulate::dropSpeedUnit(simulate::unitsFor(lengthUnit())));
  };
  // A usual start of an inch design (15 ft/s, a ball of 1 lb) in place of the
  // metric one; a made default comes ahead of both.
  const auto usualIn = [](const QString& inches) {
    return [inches](const QString& metric, const QString& unit) {
      return simulate::unitsFor(unit).imperial ? inches : metric;
    };
  };
  const auto component = [](const char* id, const QString& label, const QString& value,
                            std::function<bool(const CommandState&)> shown) {
    return valueInput(QString::fromLatin1(id), label, ValueKind::Unitless, value)
        .withVisible(std::move(shown))
        .withTooltip(tr("A component of the direction; its length does not matter"));
  };
  const auto customDown = [byDirection](const CommandState& state) {
    return byDirection(state) && state.choice(kDown) == kCustom;
  };
  const auto customFlies = [knocks](const CommandState& state) {
    return knocks(state) && state.choice(kFlies) == kCustom;
  };
  const SelectFilter surface = SelectKind::Face | SelectKind::Edge | SelectKind::Vertex;
  def.inputs = {
      choiceInput(kImpact, tr("Impact"),
                  {{QStringLiteral("fall"), QStringLiteral("Fall")},
                   {QStringLiteral("knock"), QStringLiteral("Knock")}},
                  QStringLiteral("fall"))
          .withTooltip(tr("Fall: the bodies land on a hard floor. Knock: a hard ball hits the bodies, which rest")),
      choiceInput(kGiven, tr("Given As"),
                  {{QStringLiteral("height"), QStringLiteral("Height")},
                   {QStringLiteral("speed"), QStringLiteral("Speed")}},
                  QStringLiteral("height"))
          .withTooltip(tr("How hard it hits: by the height it falls from, or by its speed at the impact")),
      valueInput(kHeight, tr("Height"), ValueKind::Length, QStringLiteral("1000 mm"))
          .withStepMinimum(0.0, true)
          .withVisible(byHeight)
          .withTooltip(tr("How far the bodies, or the ball, have fallen when they hit")),
      valueInput(kSpeed, tr("Speed (m/s)"), ValueKind::Unitless, QStringLiteral("5"))
          .withLabel([this](const CommandState&) {
            return tr("Speed (%1)").arg(simulate::dropSpeedUnit(simulate::unitsFor(lengthUnit())).name);
          })
          .withDefaultInUnit(usualIn(QStringLiteral("15")))
          .withKept(simulate::keptIn([this](const CommandState&) {
            return simulate::dropSpeedUnit(simulate::unitsFor(lengthUnit()));
          }))
          .withStepMinimum(0.0, true)
          .withVisible([byHeight](const CommandState& state) { return !byHeight(state); })
          .withTooltip(tr("The speed at the moment of the impact")),
      noteInput(QStringLiteral("hits"),
                [this, byHeight, speedOf](const CommandState& state) {
                  InputNote note;
                  const double speed = speedOf(state);
                  if (byHeight(state) && speed > 0.0) {
                    const simulate::QuantityUnit unit = simulate::dropSpeedUnit(simulate::unitsFor(lengthUnit()));
                    note.text = tr("Hits at %1.").arg(simulate::withUnit(
                        simulate::dropNumber(simulate::toShown(speed, unit)), unit.name));
                  }
                  return note;
                },
                nullptr),
      noteInput(QStringLiteral("held"),
                [falls](const CommandState& state) {
                  InputNote note;
                  if (falls(state) &&
                      !state.object(kStudy).value(QStringLiteral("supports")).toArray().isEmpty()) {
                    note.notice = tr("The study has supports: a body that is held does not fall. Take them off, or "
                                     "choose Knock.");
                    note.noticeLevel = NoticeLevel::Warning;
                  }
                  return note;
                },
                nullptr),
      valueInput(kMass, tr("Mass (kg)"), ValueKind::Unitless, QStringLiteral("0.5"))
          .withLabel([this](const CommandState&) {
            return tr("Mass (%1)").arg(simulate::unitsFor(lengthUnit()).mass.name);
          })
          .withDefaultInUnit(usualIn(QStringLiteral("1")))
          .withKept(simulate::keptIn([this] { return simulate::unitsFor(lengthUnit()); }, &simulate::Units::mass))
          .withStepMinimum(0.0, true)
          .withHeading(tr("Ball"))
          .withVisible(knocks)
          .withTooltip(tr("The mass of the ball that hits the bodies")),
      valueInput(kDiameter, tr("Diameter"), ValueKind::Length, QString())
          .withAuto([this](const CommandState& state, const CommandContext&) {
            const simulate::Units units = simulate::unitsFor(lengthUnit());
            const double mass = simulate::toModel(state.value(kMass), units.mass);
            if (!(mass > 0.0)) {
              return tr("steel");
            }
            //: The diameter of a steel ball, with its unit ("50 mm").
            return tr("steel: %1").arg(simulate::withUnit(
                simulate::dropNumber(simulate::toShown(simulate::steelBallDiameter(mass), units.length)),
                units.length.name));
          })
          .withVisible(knocks)
          .withTooltip(tr("The ball's diameter; empty: that of a steel ball of its mass")),
      selectionInput(kAt, tr("Hits"), surface, 0, 1)
          .withVisible(knocks)
          .withActiveWhenShown()
          .withTooltip(tr("The face, edge or corner the ball hits, in its middle")),
      choiceInput(kFlies, tr("Flies"),
                  directionChoices({{QStringLiteral("square"), QStringLiteral("Square into the Surface")}}),
                  QStringLiteral("square"))
          .withVisible(knocks)
          .withTooltip(tr("The way the ball flies")),
      component(kFliesParts[0], tr("Direction X"), QStringLiteral("0"), customFlies),
      component(kFliesParts[1], tr("Direction Y"), QStringLiteral("0"), customFlies),
      component(kFliesParts[2], tr("Direction Z"), QStringLiteral("-1"), customFlies),
      checkInput(kFloor, tr("Floor under the Bodies"))
          .withHeading(tr("Floor"))
          .withVisible(knocks)
          .withTooltip(tr("On: the bodies stand on a hard floor. Off: only the study's supports hold them")),
      choiceInput(kBy, tr("Way Down"),
                  {{QStringLiteral("first"), QStringLiteral("What Hits First")},
                   {QStringLiteral("direction"), QStringLiteral("Direction")}},
                  QStringLiteral("first"))
          .withVisible(hasFloor)
          .withTooltip(tr("How the bodies meet the floor: the face, edge or corner that hits first, or a direction")),
      selectionInput(kFirst, tr("Hits First"), surface, 0, 1)
          .withLabel([knocks](const CommandState& state) { return knocks(state) ? tr("Stands On") : tr("Hits First"); })
          .withVisible(picksFirst)
          .withActiveWhenShown()
          .withTooltip(tr("A face lands flat; over an edge or a corner the center of mass is straight above it")),
      choiceInput(kDown, tr("Direction"), directionChoices(), QStringLiteral("-z"))
          .withVisible(byDirection)
          .withTooltip(tr("Which way is down in the design")),
      component(kDownParts[0], tr("Direction X"), QStringLiteral("0"), customDown),
      component(kDownParts[1], tr("Direction Y"), QStringLiteral("0"), customDown),
      component(kDownParts[2], tr("Direction Z"), QStringLiteral("-1"), customDown),
      valueInput(kFriction, tr("Friction"), ValueKind::Unitless, QString())
          .withAuto([](const CommandState&, const CommandContext&) { return QStringLiteral("0.3"); })
          .withStepMinimum(0.0)
          .withTooltip(tr("The coefficient of friction on the floor and between bodies that have no contact")),
      valueInput(kTime, tr("Time (ms)"), ValueKind::Unitless, QString())
          .withAuto([](const CommandState&, const CommandContext&) { return tr("until it is over"); })
          .withStepMinimum(0.0, true)
          .withHeading(tr("Solving"))
          .withTooltip(tr("How long the impact is followed; empty: found from the size, the speed and the materials")),
      valueInput(kFrames, tr("Moments Kept"), ValueKind::Unitless, QString())
          .withAuto([](const CommandState&, const CommandContext&) { return QStringLiteral("40"); })
          .withStepMinimum(1.0)
          .withTooltip(tr("How many pictures the motion has, 1 to 400; empty: 40")),
      checkInput(kScaling, tr("Mass Scaling"))
          .withTooltip(tr("Makes the smallest elements heavier, so that the solve takes fewer steps")),
      valueInput(kStep, tr("Time Step (µs)"), ValueKind::Unitless, QStringLiteral("0.1"))
          .withStepMinimum(0.0, true)
          .withVisible(scales)
          .withTooltip(tr("Elements that need a shorter step than this get more mass")),
      noteInput(QStringLiteral("added"),
                [](const CommandState& state) {
                  InputNote note;
                  note.text = str(state.object(kStudy), "added");
                  return note;
                },
                nullptr)
          .withVisible(scales),
  };
  // The ball's pick is another mode's: what was selected before the command is
  // what hits first.
  for (InputDef& input : def.inputs) {
    if (input.id == kAt) {
      input.notPrimary = true;
    }
  }
  def.enabled = [this] { return str(m_snapshot.simulationStudy(simulationStudy()), "kind") == kDrop; };
  // The steel ball's diameter follows its mass.
  def.autoTextsFollowInputs = true;

  def.init = [this](CommandState& state, const CommandContext&) {
    const QString name = simulationStudy();
    const simulate::Units units = simulate::unitsFor(lengthUnit());
    QJsonObject study = m_snapshot.simulationStudy(name);
    const QJsonObject drop = study.value(kDrop).toObject();
    const QJsonObject ball = drop.value(QStringLiteral("ball")).toObject();
    QJsonObject kept;
    // A number as the panel shows it, with the value it stands for.
    const auto put = [&state, &kept](const QString& id, const QJsonValue& value, const QString& text) {
      if (value.isDouble()) {
        state.setText(id, text);
        kept.insert(id, QJsonObject{{QStringLiteral("text"), text}, {QStringLiteral("value"), value}});
      }
    };
    const auto shown = [](const QJsonValue& value, const simulate::QuantityUnit& unit) {
      return dropText(simulate::toShown(value.toDouble(), unit));
    };
    const auto length = [&units, &shown](const QJsonValue& value) {
      return QStringLiteral("%1 %2").arg(shown(value, units.length), units.length.name);
    };
    const auto direction = [&state, &put](const QString& choice, const char* const (&parts)[3], const QJsonArray& way) {
      if (way.size() != 3) {
        return;
      }
      const QString axis = simulate::windAxis(way);
      state.setChoice(choice, axis.isEmpty() ? kCustom : axis);
      if (axis.isEmpty()) {
        for (int k = 0; k < 3; ++k) {
          put(QString::fromLatin1(parts[k]), way.at(k), dropText(way.at(k).toDouble()));
        }
      }
    };
    const bool knock = !ball.isEmpty();
    state.setChoice(kImpact, knock ? QStringLiteral("knock") : QStringLiteral("fall"));
    const simulate::QuantityUnit speed = simulate::dropSpeedUnit(units);
    if (drop.value(kSpeed).isDouble()) {
      state.setChoice(kGiven, QStringLiteral("speed"));
    }
    put(kSpeed, drop.value(kSpeed), shown(drop.value(kSpeed), speed));
    put(kHeight, drop.value(kHeight), length(drop.value(kHeight)));
    const QJsonArray bodies = study.value(QStringLiteral("bodies")).toArray();
    const QString body = bodies.isEmpty() ? QString() : str(bodies.first().toObject(), "body");
    if (knock) {
      put(kMass, ball.value(kMass), shown(ball.value(kMass), units.mass));
      put(kDiameter, ball.value(kDiameter), length(ball.value(kDiameter)));
      state.setItems(kAt, pickOf(ball.value(kAt).toObject(), body));
      direction(kFlies, kFliesParts, ball.value(QStringLiteral("direction")).toArray());
    }
    const QJsonObject first = drop.value(kFirst).toObject();
    const QJsonArray down = drop.value(QStringLiteral("direction")).toArray();
    const Selection lands = pickOf(first, body);
    if (!lands.isEmpty()) {
      state.setItems(kFirst, lands);
    }
    // A new study asks for what hits first; one that has a fall and neither
    // falls along −Z, as the model takes it.
    const bool set = drop.contains(kHeight) || drop.contains(kSpeed);
    state.setChoice(kBy, lands.isEmpty() && (set || !down.isEmpty()) ? QStringLiteral("direction")
                                                                     : QStringLiteral("first"));
    direction(kDown, kDownParts, down);
    state.setChecked(kFloor, knock && (!lands.isEmpty() || !down.isEmpty()));
    put(kFriction, drop.value(kFriction), dropText(drop.value(kFriction).toDouble()));
    put(kTime, drop.value(kTime), dropText(1e3 * drop.value(kTime).toDouble()));
    put(kFrames, drop.value(kFrames), dropText(drop.value(kFrames).toDouble()));
    state.setChecked(kScaling, drop.value(kScaling).isDouble());
    put(kStep, drop.value(kScaling), dropText(1e6 * drop.value(kScaling).toDouble()));
    state.setObject(kKept, kept);
    // The mass the last solve added, told where it is turned on.
    if (drop.value(kScaling).isDouble()) {
      const QJsonObject answer =
          flowQuery("simulation_results", name, {{QStringLiteral("cache"), simulationCacheFolder()}});
      if (answer.value(QStringLiteral("current")).toBool()) {
        const QString added = simulate::dropAddedMass(dropOf(answer), units);
        study.insert(QStringLiteral("added"),
                     added.isEmpty() ? tr("The last solve added no mass: no element needed a shorter step.") : added);
      }
    }
    state.setObject(kStudy, study);
    qInfo().noquote() << QStringLiteral("Drop panel: %1 %2").arg(name, state.choice(kImpact));
  };

  // The value of a number of the panel in the model's unit: the study's own
  // where its text was left alone.
  const auto given = [](const CommandState& state, const QString& id, double value) {
    const QJsonObject kept = state.object(kKept).value(id).toObject();
    return !kept.isEmpty() && str(kept, "text") == state.text(id) ? kept.value(QStringLiteral("value")).toDouble()
                                                                  : value;
  };
  // A direction of the panel; empty when it has no length.
  const auto directionOf = [given](const CommandState& state, const QString& choice, const char* const (&parts)[3],
                                   const QJsonArray& before) {
    const QString axis = state.choice(choice);
    if (axis != kCustom) {
      return simulate::windAxis(before) == axis ? before : simulate::windVector(axis);
    }
    QJsonArray way;
    for (const char* part : parts) {
      const QString id = QString::fromLatin1(part);
      way.append(given(state, id, state.value(id)));
    }
    return simulate::windUnit(way) ? way : QJsonArray();
  };

  def.build = [this, knocks, byHeight, picksFirst, byDirection, scales, speedOf, directionOf](
                  const CommandState& state, const CommandContext&) -> Built {
    const double speed = speedOf(state);
    if (!(speed > 0.0)) {
      return byHeight(state) ? Built::failure(tr("The height must be above 0."), kHeight)
                             : Built::failure(tr("The speed must be above 0."), kSpeed);
    }
    if (speed > kFastest) {
      const simulate::QuantityUnit unit = simulate::dropSpeedUnit(simulate::unitsFor(lengthUnit()));
      return Built::failure(tr("The impact is faster than %1.")
                                .arg(simulate::withUnit(
                                    simulate::dropNumber(simulate::toShown(kFastest, unit)), unit.name)),
                            byHeight(state) ? kHeight : kSpeed);
    }
    const QJsonObject ball = state.object(kStudy).value(kDrop).toObject().value(QStringLiteral("ball")).toObject();
    if (knocks(state)) {
      if (!(state.value(kMass) > 0.0)) {
        return Built::failure(tr("The ball's mass must be above 0."), kMass);
      }
      if (isTyped(state, kDiameter) && !(state.value(kDiameter) > 0.0)) {
        return Built::failure(tr("The ball's diameter must be above 0, or left empty."), kDiameter);
      }
      // A ball a command aimed at a point needs no pick.
      if (state.items(kAt).isEmpty() && !ball.value(QStringLiteral("point")).isArray()) {
        return Built::asking(tr("Pick the face, edge or corner the ball hits."), kAt);
      }
      if (!isChosen(state, kFlies, "square") &&
          directionOf(state, kFlies, kFliesParts, QJsonArray()).isEmpty()) {
        return Built::failure(tr("The direction must not be zero."), QString::fromLatin1(kFliesParts[0]));
      }
    }
    if (picksFirst(state) && state.items(kFirst).isEmpty()) {
      return Built::asking(knocks(state) ? tr("Pick the face, edge or corner the bodies stand on.")
                                         : tr("Pick the face, edge or corner that hits first."),
                           kFirst);
    }
    if (byDirection(state) && directionOf(state, kDown, kDownParts, QJsonArray()).isEmpty()) {
      return Built::failure(tr("The direction must not be zero."), QString::fromLatin1(kDownParts[0]));
    }
    if (isTyped(state, kFriction) && !(state.value(kFriction) >= 0.0)) {
      return Built::failure(tr("The friction must be 0 or more."), kFriction);
    }
    if (isTyped(state, kTime) && !(state.value(kTime) > 0.0)) {
      return Built::failure(tr("The time must be above 0, or left empty."), kTime);
    }
    if (isTyped(state, kFrames)) {
      const double frames = state.value(kFrames);
      if (!(frames >= 1.0) || frames > kMostMoments || frames != std::floor(frames)) {
        return Built::failure(tr("Between 1 and 400 moments are kept."), kFrames);
      }
    }
    if (scales(state) && !(state.value(kStep) > 0.0)) {
      return Built::failure(tr("The time step must be above 0."), kStep);
    }
    return Built::of(QJsonObject());
  };

  def.accept = [this, falls, knocks, byHeight, picksFirst, byDirection, scales, given,
                directionOf](const CommandState& state, const CommandContext&) {
    const QString study = simulationStudy();
    const simulate::Units units = simulate::unitsFor(lengthUnit());
    const QJsonObject before = dropValues(study);
    // What the panel does not show stays: the bodies' own laws.
    QJsonObject drop = before;
    for (const QString& key : {kHeight, kSpeed, QStringLiteral("direction"), kFirst, kFriction, QStringLiteral("ball"),
                               kTime, kScaling, kFrames}) {
      drop.remove(key);
    }
    if (byHeight(state)) {
      drop.insert(kHeight, given(state, kHeight, state.value(kHeight)));
    } else {
      drop.insert(kSpeed,
                  given(state, kSpeed, simulate::toModel(state.value(kSpeed), simulate::dropSpeedUnit(units))));
    }
    if (knocks(state)) {
      const QJsonObject last = before.value(QStringLiteral("ball")).toObject();
      QJsonObject ball{{kMass, given(state, kMass, simulate::toModel(state.value(kMass), units.mass))}};
      if (isTyped(state, kDiameter)) {
        ball.insert(kDiameter, given(state, kDiameter, state.value(kDiameter)));
      }
      const QJsonObject at = entityOf(state.items(kAt));
      if (!at.isEmpty()) {
        ball.insert(kAt, at);
      }
      // A point a command gave belongs to the pick it came with.
      if (at == last.value(kAt).toObject() && last.contains(QStringLiteral("point"))) {
        ball.insert(QStringLiteral("point"), last.value(QStringLiteral("point")));
      }
      if (!isChosen(state, kFlies, "square")) {
        ball.insert(QStringLiteral("direction"),
                    directionOf(state, kFlies, kFliesParts, last.value(QStringLiteral("direction")).toArray()));
      }
      drop.insert(QStringLiteral("ball"), ball);
    }
    if (picksFirst(state)) {
      drop.insert(kFirst, entityOf(state.items(kFirst)));
    } else if (byDirection(state)) {
      const QJsonArray down = before.value(QStringLiteral("direction")).toArray();
      // A fall without a direction is along −Z already: left as it was, so
      // that its results stay those of it.
      const bool plain = falls(state) && !before.contains(QStringLiteral("ball")) && down.isEmpty() &&
                         before.value(kFirst).toObject().isEmpty() && isChosen(state, kDown, "-z") &&
                         (before.contains(kHeight) || before.contains(kSpeed));
      if (!plain) {
        drop.insert(QStringLiteral("direction"), directionOf(state, kDown, kDownParts, down));
      }
    }
    if (isTyped(state, kFriction)) {
      drop.insert(kFriction, given(state, kFriction, state.value(kFriction)));
    }
    if (isTyped(state, kTime)) {
      drop.insert(kTime, given(state, kTime, 1e-3 * state.value(kTime)));
    }
    if (isTyped(state, kFrames)) {
      drop.insert(kFrames, static_cast<qint64>(std::llround(state.value(kFrames))));
    }
    if (scales(state)) {
      drop.insert(kScaling, given(state, kStep, 1e-6 * state.value(kStep)));
    }
    if (!runModelCommand({{QStringLiteral("cmd"), QStringLiteral("edit_simulation_study")},
                          {QStringLiteral("name"), study},
                          {kDrop, drop}})) {
      qInfo().noquote() << QStringLiteral("Drop study %1 refused: %2").arg(study, logname::text(m_lastError));
      return false;
    }
    qInfo().noquote() << QStringLiteral("Drop values of %1: %2").arg(study, QString::fromUtf8(compactJson(drop)));
    // What it still lacks, or how long it takes to solve, once the panel has
    // closed.
    TestSync::singleShot(0, this, [this, study] {
      whenIdle(this, [this, study] {
        if (m_simulationSolve == nullptr && simulationStudy() == study) {
          runSimulationAction(QStringLiteral("check"), study);
        }
      });
    });
    return true;
  };
  return def;
}

// ---------------------------------------------------------------------------
// Drop Test Results

CommandDef MainWindow::dropResultsCommand() {
  CommandDef def;
  def.id = kResultsPanel;
  def.name = tr("Drop Test Results");
  def.icon = QStringLiteral("simulate-results");
  def.tooltip = tr("Shows where the impact stresses the bodies, and how hard it stops them");
  def.keywords = {QStringLiteral("simulation"),   QStringLiteral("drop"),   QStringLiteral("impact"),
                  QStringLiteral("results"),      QStringLiteral("stress"), QStringLiteral("force"),
                  QStringLiteral("deceleration"), QStringLiteral("energy"), QStringLiteral("motion"),
                  QStringLiteral("play")};
  const auto outOfDate = [](const CommandState& state) {
    const QJsonObject answer = state.object(kResults);
    return answer.value(QStringLiteral("solved")).toBool() && !answer.value(QStringLiteral("current")).toBool();
  };
  def.inputs = {
      choiceInput(kQuantity, tr("Quantity"), {}, kHighest)
          .withChoices([](const CommandState& state) { return dropQuantities(solvedDrop(state)); })
          .withTooltip(tr("What the bodies' colors show; the time under the view sets the moment")),
      simulationColorScaleInput(),
      noteInput(QStringLiteral("stale"),
                [this](const CommandState&) {
                  InputNote note;
                  const bool solving = m_simulationSolve && m_simulationSolveStudy == simulationStudy();
                  note.notice = solving ? tr("The design changed: solving it again.")
                                        : tr("The design changed since these results were solved.");
                  note.noticeLevel = solving ? NoticeLevel::Information : NoticeLevel::Warning;
                  if (!solving) {
                    note.actions = {tr("Solve")};
                  }
                  return note;
                },
                [this](int, const CommandState&, const CommandContext&) {
                  runSimulationAction(QStringLiteral("solve"), simulationStudy());
                })
          .withVisible(outOfDate),
      noteInput(QStringLiteral("verdict"),
                [this](const CommandState& state) {
                  InputNote note;
                  note.text = simulate::dropVerdict(solvedDrop(state), simulate::unitsFor(lengthUnit()));
                  return note;
                },
                nullptr),
      noteInput(QStringLiteral("warnings"),
                [](const CommandState& state) {
                  InputNote note;
                  QStringList lines;
                  for (const QJsonValue& warning :
                       state.object(kResults).value(QStringLiteral("warnings")).toArray()) {
                    lines << modelMessage(warning.toString());
                  }
                  note.notice = lines.join(QLatin1Char('\n'));
                  note.noticeLevel = NoticeLevel::Warning;
                  return note;
                },
                nullptr),
      noteInput(QStringLiteral("numbers"),
                [this](const CommandState& state) {
                  InputNote note;
                  note.table = simulate::dropNumbers(solvedDrop(state), simulate::unitsFor(lengthUnit()));
                  return note;
                },
                nullptr)
          .withHeading(tr("Largest values")),
      noteInput(QStringLiteral("bodies"),
                [this](const CommandState& state) {
                  InputNote note;
                  note.table = simulate::dropBodies(solvedDrop(state), simulate::unitsFor(lengthUnit()));
                  return note;
                },
                nullptr),
      noteInput(QStringLiteral("added"),
                [this](const CommandState& state) {
                  InputNote note;
                  note.text = simulate::dropAddedMass(solvedDrop(state), simulate::unitsFor(lengthUnit()));
                  return note;
                },
                nullptr),
      noteInput(QStringLiteral("forces"),
                [this](const CommandState& state) {
                  InputNote note;
                  note.chart = simulate::dropForceChart(solvedDrop(state), simulate::unitsFor(lengthUnit()));
                  return note;
                },
                nullptr)
          .withHeading(tr("Over the time")),
      noteInput(QStringLiteral("decelerations"),
                [](const CommandState& state) {
                  InputNote note;
                  note.chart = simulate::dropDecelerationChart(solvedDrop(state));
                  return note;
                },
                nullptr),
      noteInput(QStringLiteral("energies"),
                [this](const CommandState& state) {
                  InputNote note;
                  const QJsonObject drop = solvedDrop(state);
                  if (!drop.isEmpty()) {
                    note.text = tr("The solve's own check: no energy may go missing. It is good while less than "
                                   "5\u00a0% does.");
                  }
                  note.chart = simulate::dropEnergyChart(drop, simulate::unitsFor(lengthUnit()));
                  return note;
                },
                nullptr)
          .withHeading(tr("Energies"), [](const CommandState&) { return true; },
                       [](const CommandState& state, const CommandContext&) {
                         return simulate::dropEnergySummary(solvedDrop(state));
                       }),
      noteInput(QStringLiteral("energy_table"),
                [this](const CommandState& state) {
                  InputNote note;
                  note.table = simulate::dropEnergies(solvedDrop(state), simulate::unitsFor(lengthUnit()));
                  return note;
                },
                nullptr),
  };
  const auto fill = [this](CommandState& state, bool opening) {
    const QString study = simulationStudy();
    // Read from the results folder when the session has none (mitcad#5924).
    const QJsonObject answer =
        flowQuery("simulation_results", study, {{QStringLiteral("cache"), simulationCacheFolder()}});
    state.setObject(kResults, answer);
    const QJsonObject drop = dropOf(answer);
    const QJsonObject last = m_simulationDisplays.value(study).value(QStringLiteral("flow")).toObject();
    if (opening) {
      m_dropPlayerClosed = false;
      state.setChoice(kColors, simulate::colorScaleKey(simulate::colorScaleOf(str(last, "colors"))));
    }
    // What the study showed last; a new solve starts with its highest stress
    // (forgetDropDisplay).
    state.setChoice(kQuantity, offeredQuantity(opening || last.isEmpty() || !last.contains(kQuantity)
                                                   ? str(last, "quantity")
                                                   : state.choice(kQuantity),
                                               drop));
    const bool solved = answer.value(QStringLiteral("solved")).toBool();
    qInfo().noquote() << QStringLiteral("Simulation results panel: %1, %2")
                             .arg(study, !solved ? QStringLiteral("not solved")
                                         : answer.value(QStringLiteral("current")).toBool()
                                             ? QStringLiteral("solved")
                                             : QStringLiteral("out of date"));
    if (solved) {
      qInfo().noquote() << QStringLiteral("Drop verdict of %1: %2")
                               .arg(study, simulate::loggedText(
                                               simulate::dropVerdict(drop, simulate::unitsFor(lengthUnit()))));
    }
  };
  def.init = [fill](CommandState& state, const CommandContext&) { fill(state, true); };
  def.modelChanged = [fill](CommandState& state, const CommandContext&) { fill(state, false); };
  def.build = [this](const CommandState& state, const CommandContext&) -> Built {
    if (!state.object(kResults).value(QStringLiteral("solved")).toBool()) {
      return Built::failure(tr("%1 has no results yet: solve it first.").arg(simulationStudy()));
    }
    const QJsonObject display{{kQuantity, offeredQuantity(state.choice(kQuantity), solvedDrop(state))},
                              {kColors, state.choice(kColors)}};
    return Built::of(QJsonObject{{QStringLiteral("study"), simulationStudy()}, {QStringLiteral("flow"), display}});
  };
  def.acceptPreview = [this](const QJsonObject& field) {
    if (field.isEmpty()) {
      if (!m_simulationKept) {
        clearSimulationShown();
      }
      return QString();
    }
    m_simulationKept = false;
    const QString study = str(field, "study");
    // What the study's eye and its tab show again.
    m_simulationDisplays.insert(study, field);
    return showDropResults(study, field.value(QStringLiteral("flow")).toObject());
  };
  def.accept = [this](const CommandState&, const CommandContext&) {
    if (m_simulationShown.empty()) {
      return false;
    }
    m_simulationKept = true;
    if (!m_simulationResultsOn) {
      m_simulationResultsOn = true;
      qInfo().noquote() << QStringLiteral("Simulation results switch: on by Results");
    }
    qInfo().noquote() << QStringLiteral("Simulation results kept in the view: %1").arg(m_simulationShown.study);
    return true;
  };
  return def;
}

} // namespace mitcad
