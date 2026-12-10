// SPDX-License-Identifier: MIT
// Simulate in the player (docs/cam.md "Simulation playback", MainWindow.hpp
// playCam): the player dock over the setup's timeline, the stock at the
// player's time from the model's playback session (a milling setup's
// height map, a lathe setup's turned section), the tool where the time has
// it, a lathe's turret and zones, the readouts. A lathe setup with live
// tools or the sub-spindle keeps Simulate's window until mill-turn plays
// here (MainWindowCam.cpp, MainWindowCamStock.cpp).
//
// Messages a person sees say what is wrong in words; the log lines carry
// the numbers UI tests read.
#include "../MainWindow.hpp"
#include "../framework/Json.hpp"

#include <algorithm>
#include <cstddef>
#include <exception>
#include <utility>

#include <QElapsedTimer>
#include <QJsonArray>
#include <QJsonObject>
#include <QJsonValue>
#include <QList>
#include <QtLogging>

#include "../framework/ModelMessages.hpp"
#include "../framework/ModelWorker.hpp"
#include "../framework/Theme.hpp"
#include "../framework/UserText.hpp"
#include "CamPlayback.hpp"
#include "CamPlayerDock.hpp"
#include "CamSimulateDialog.hpp"
#include "CamStock.hpp"
#include "CamToolSolid.hpp"
#include "CamToolpaths.hpp"

namespace mitcad {
namespace {

// The playback query of the setup, or of some of its operations (from the
// raw stock or from what the earlier ones leave), on the grid Stock Detail
// asks (S4c: `resolution` 0 leaves it to the tools).
QJsonObject playbackRequest(int setup, const QJsonArray& operations, bool raw, double resolution, int maxNodes) {
  QJsonObject request{{QStringLiteral("query"), QStringLiteral("cam_playback")},
                      {QStringLiteral("setup"), setup},
                      {QStringLiteral("max_nodes"), maxNodes}};
  if (resolution > 0.0) {
    request.insert(QStringLiteral("resolution"), resolution);
  }
  if (!operations.isEmpty()) {
    request.insert(QStringLiteral("operations"), operations);
    request.insert(QStringLiteral("start"), raw ? QStringLiteral("raw") : QStringLiteral("earlier"));
  }
  return request;
}

// The tiles given, numbered, for updateCamStockTiles.
std::vector<std::pair<int, cam::StockMesh>> numbered(const std::vector<int>& tiles, std::vector<cam::StockMesh> meshes) {
  std::vector<std::pair<int, cam::StockMesh>> out;
  out.reserve(tiles.size());
  for (std::size_t k = 0; k < tiles.size() && k < meshes.size(); ++k) {
    out.emplace_back(tiles[k], std::move(meshes[k]));
  }
  return out;
}

// Runs of nothing changed: `0, -n` over the whole grid.
bool unchanged(const QJsonArray& runs) {
  return runs.size() == 2 && runs.at(0).toInteger() == 0 && runs.at(1).toInteger() < 0;
}

int idOf(const QJsonObject& object) { return object.value(QStringLiteral("id")).toInt(); }

cam::Point3 pointOf(const QJsonValue& value) {
  const QJsonArray a = value.toArray();
  return {a.at(0).toDouble(), a.at(1).toDouble(), a.at(2).toDouble()};
}

// A lathe setup's turned section as `turnedStockMesh` reads it.
QJsonObject sectionJson(const QJsonArray& z, const std::vector<float>& inner, const std::vector<float>& outer) {
  QJsonArray in;
  QJsonArray out;
  for (const float r : inner) {
    in.append(static_cast<double>(r));
  }
  for (const float r : outer) {
    out.append(static_cast<double>(r));
  }
  return {{QStringLiteral("z"), z}, {QStringLiteral("inner"), in}, {QStringLiteral("outer"), out}};
}

} // namespace

void MainWindow::playCam(int setup, const QJsonObject& setupJson, const QJsonObject& toolpaths,
                         const cam::WorkFrame& frame, const QList<int>& operations, bool raw) {
  const QString name = str(setupJson, "name");
  QJsonArray chosen;
  for (const int op : operations) {
    chosen.append(op);
  }
  if (m_camSimulate != nullptr && m_camSimulate->isVisible()) {
    m_camSimulate->close();
  }
  // What failed, as Simulate's window says it; the tools' diameters.
  QString firstFailure;
  QJsonArray failurePlaces;
  QHash<int, double> diameters;
  for (const QJsonValue& entry : toolpaths.value(QStringLiteral("operations")).toArray()) {
    const QJsonObject op = entry.toObject();
    // Only the operations chosen.
    if (!operations.isEmpty() && !operations.contains(idOf(op))) {
      continue;
    }
    const QString error = str(op, "error");
    if (!error.isEmpty() && firstFailure.isEmpty()) {
      firstFailure = QStringLiteral("%1: %2").arg(str(op, "name"), modelMessage(userText(error)));
      failurePlaces = userPlaces(error);
    }
    if (!op.value(QStringLiteral("toolpath")).toObject().value(QStringLiteral("moves")).toArray().isEmpty()) {
      diameters.insert(idOf(op), op.value(QStringLiteral("tool")).toObject().value(QStringLiteral("diameter")).toDouble(6.0));
    }
  }
  if (diameters.isEmpty() || !frame.valid) {
    if (firstFailure.isEmpty()) {
      showHint(tr("No toolpath to play back: Generate computes them."));
    } else {
      showPlacedStatus(tr("Could not simulate any toolpaths. %1").arg(firstFailure), NoticeLevel::Warning,
                       failurePlaces);
    }
    qInfo().noquote() << QStringLiteral("CAM simulate %1: no toolpaths").arg(name);
    return;
  }
  if (!firstFailure.isEmpty()) {
    showPlacedStatus(tr("Could not simulate every toolpath. %1").arg(firstFailure), NoticeLevel::Warning,
                     failurePlaces);
  }
  // The timeline, then the model's playback session: the whole program cut
  // once, in a job that shows its progress and can be cancelled.
  cam::PlayerTimeline timeline;
  QJsonObject first;
  const CamPlayerDock::StockDetail detail = CamPlayerDock::stockDetail();
  const double resolution = CamPlayerDock::stockResolution(detail);
  const int maxNodes = CamPlayerDock::stockNodes(detail);
  try {
    QJsonObject asked{{QStringLiteral("query"), QStringLiteral("cam_timeline")}, {QStringLiteral("setup"), setup}};
    if (!chosen.isEmpty()) {
      asked.insert(QStringLiteral("operations"), chosen);
    }
    timeline = cam::PlayerTimeline::of(query(asked).toObject());
    QJsonObject request = playbackRequest(setup, chosen, raw, resolution, maxNodes);
    request.insert(QStringLiteral("at"), QJsonObject{{QStringLiteral("done"), 0}});
    first = jobQuery(request, tr("Simulating %1").arg(name));
  } catch (const ComputationCancelled&) {
    qInfo().noquote() << QStringLiteral("CAM player %1: cancelled").arg(name);
    showHint(tr("Simulate was canceled."));
    return;
  } catch (const std::exception& e) {
    showWarning(tr("Could not simulate %1: %2").arg(name, modelMessage(userText(QString::fromUtf8(e.what())))));
    return;
  }
  const int moves = first.value(QStringLiteral("moves")).toInt();
  CamPlayerStock stock;
  stock.setup = setup;
  stock.name = name;
  stock.resolution = resolution;
  stock.maxNodes = maxNodes;
  stock.operations = chosen;
  stock.raw = raw;
  stock.grid = cam::StockGrid::of(first.value(QStringLiteral("grid")).toObject());
  stock.frame = frame;
  stock.session = static_cast<quint64>(first.value(QStringLiteral("session")).toInteger());
  stock.moves = moves;
  stock.diameters = std::move(diameters);
  // What the player draws of each operation's tool (S4a); without it the
  // tool is drawn as lines, as before.
  try {
    const QJsonObject bodies =
        query(QJsonObject{{QStringLiteral("query"), QStringLiteral("cam_tool_bodies")}, {QStringLiteral("setup"), setup}})
            .toObject();
    for (const QJsonValue& entry : bodies.value(QStringLiteral("operations")).toArray()) {
      const QJsonObject op = entry.toObject();
      stock.bodies.insert(idOf(op), op.value(QStringLiteral("body")).toObject());
    }
  } catch (const std::exception& e) {
    qWarning().noquote() << QStringLiteral("CAM player %1: no tool bodies: %2").arg(name, QString::fromUtf8(e.what()));
  }
  stock.turning = first.value(QStringLiteral("turning")).toBool();
  bool read = false;
  if (stock.turning) {
    // The turned section: its nodes along Z and their radii.
    stock.section = first.value(QStringLiteral("section")).toArray();
    const auto n = static_cast<std::size_t>(stock.section.size());
    stock.inner.assign(n, 0.0f);
    stock.outer.assign(n, 0.0f);
    const QJsonObject heights = first.value(QStringLiteral("heights")).toObject();
    read = n >= 2 && cam::applyRuns(heights.value(QStringLiteral("inner")).toArray(), stock.inner) &&
           cam::applyRuns(heights.value(QStringLiteral("outer")).toArray(), stock.outer);
  } else {
    stock.heights.assign(stock.grid.nodes(), 0.0f);
    read = stock.grid.valid() && cam::applyRuns(first.value(QStringLiteral("heights")).toArray(), stock.heights);
    stock.tiling = cam::StockTiling::of(stock.grid);
  }
  if (timeline.empty() || moves != static_cast<int>(timeline.moves.size()) || !read) {
    qWarning().noquote() << QStringLiteral("CAM player %1: the timeline and the stock do not fit (%2 and %3 moves)")
                                .arg(name)
                                .arg(timeline.moves.size())
                                .arg(moves);
    showWarning(tr("Could not simulate %1: its toolpaths changed while they were read.").arg(name));
    return;
  }
  const QJsonArray part = first.value(QStringLiteral("part")).toArray();
  if (!part.isEmpty()) {
    stock.part.assign(stock.grid.nodes(), 0.0f);
    if (!cam::applyRuns(part, stock.part)) {
      stock.part.clear();
    }
  }
  stock.remaining = first.value(QStringLiteral("remaining")).toObject();
  const QJsonObject keyframes = first.value(QStringLiteral("keyframes")).toObject();
  qInfo().noquote() << QStringLiteral("CAM player: %1, %2 operations, %3 moves, %4 s, %5 tool change(s)")
                           .arg(name)
                           .arg(timeline.operations.size())
                           .arg(moves)
                           .arg(QString::number(timeline.total, 'f', 1))
                           .arg(timeline.toolChanges);
  // Some operations alone: which, and what they start from.
  const QJsonObject selection = first.value(QStringLiteral("selection")).toObject();
  QString title = name;
  if (!selection.isEmpty()) {
    QStringList names;
    for (const cam::TimedOperation& op : timeline.operations) {
      names.append(op.name);
    }
    title = names.size() <= 3 ? QStringLiteral("%1: %2").arg(name, names.join(QStringLiteral(", ")))
                              : tr("%1: %n operation(s)", nullptr, static_cast<int>(names.size())).arg(name);
    const int earlier = static_cast<int>(selection.value(QStringLiteral("earlier")).toArray().size());
    qInfo().noquote() << QStringLiteral("CAM player selection: %1: %2; from %3, %4 earlier operation(s) cut first")
                             .arg(name, names.join(QStringLiteral(", ")), raw ? QStringLiteral("raw stock") : QStringLiteral("earlier"))
                             .arg(selection.value(QStringLiteral("earlier_cut")).toInt());
    if (earlier > 0) {
      showHint(raw ? tr("%n earlier operation(s) of %1 left out: they are not cut here.", nullptr, earlier).arg(name)
                   : tr("The stock as the %n earlier operation(s) of %1 left out leave it, as Post Process takes it.",
                        nullptr, earlier)
                         .arg(name));
    }
  }
  if (stock.turning) {
    qInfo().noquote() << QStringLiteral("CAM stock: %1, turned section of %2 nodes, %3 keyframes %4 moves apart")
                             .arg(name)
                             .arg(stock.section.size())
                             .arg(keyframes.value(QStringLiteral("count")).toInt())
                             .arg(keyframes.value(QStringLiteral("interval")).toInt());
    // What is left at the end, in the words of Simulate's window.
    const double left = first.value(QStringLiteral("left")).toDouble();
    const int gouges = static_cast<int>(first.value(QStringLiteral("gouges")).toArray().size());
    qInfo().noquote() << QStringLiteral("CAM turned stock: %1: left %2, %3 gouge(s), %4 rapid cut(s)")
                             .arg(name, cam::shortNumber(left))
                             .arg(gouges)
                             .arg(first.value(QStringLiteral("rapid_cuts")).toArray().size());
    const QString cut = gouges > 0 ? tr("The tools cut into the part.") : tr("No tool cuts into the part.");
    stock.turnedSummary = cam::shortNumber(left) == QStringLiteral("0")
                              ? tr("The turned part: no material left over it. %1").arg(cut)
                              : tr("The turned part: at most %1 mm of material left over it. %2")
                                    .arg(cam::shortNumber(left), cut);
  } else {
    qInfo().noquote() << QStringLiteral("CAM stock: %1, %2 x %3 nodes, %4 keyframes %5 moves apart")
                             .arg(name)
                             .arg(stock.grid.nx)
                             .arg(stock.grid.ny)
                             .arg(keyframes.value(QStringLiteral("count")).toInt())
                             .arg(keyframes.value(QStringLiteral("interval")).toInt());
  }
  // A rapid that cuts the stock is a fault of the program.
  const QJsonArray cuts = first.value(QStringLiteral("rapid_cuts")).toArray();
  for (const QJsonValue& cut : cuts) {
    qInfo().noquote() << QStringLiteral("CAM stock rapid cut: %1").arg(str(cut.toObject(), "message"));
  }
  // The problems on the timeline (simulation S5; a milling setup's): the
  // red marks on the player's slider.
  const std::vector<cam::PlayerProblem> problems =
      cam::problemsOf(first.value(QStringLiteral("problems")).toArray(), timeline);
  qInfo().noquote() << QStringLiteral("CAM problems: %1").arg(problems.size());
  for (const cam::PlayerProblem& p : problems) {
    qInfo().noquote() << QStringLiteral("CAM problem: %1 at move %2 (%3 s): %4")
                             .arg(p.kind)
                             .arg(p.index + 1)
                             .arg(p.time, 0, 'f', 1)
                             .arg(p.message);
  }
  if (!problems.empty()) {
    showWarning(tr("The simulation found %n problem(s), marked red on Simulate's time slider. The first: %1", "",
                   static_cast<int>(problems.size()))
                    .arg(modelMessage(userText(problems.front().message))));
  } else if (!cuts.isEmpty()) {
    showWarning(tr("The simulation found a problem. %1")
                    .arg(modelMessage(userText(str(cuts.first().toObject(), "message")))));
  }
  clearCamStock();
  m_camPlayerStock = std::move(stock);
  m_camPlaybackAxis = frame.z;
  if (m_camPlayerStock->turning) {
    // The turret's body and the zones round the tool, per operation
    // (mitcad#2412), as Simulate's window draws them.
    const QJsonArray zones = first.value(QStringLiteral("zones")).toArray();
    const QJsonArray turret = first.value(QStringLiteral("turret")).toArray();
    if (!zones.isEmpty() || !turret.isEmpty()) {
      m_camMachineDrawn = CamMachineDrawn{name, zones, turret, frame};
    }
    const cam::StockMesh turned = cam::turnedStockMesh(
        sectionJson(m_camPlayerStock->section, m_camPlayerStock->inner, m_camPlayerStock->outer), frame);
    qInfo().noquote() << QStringLiteral("CAM turned stock overlay: %1 vertices, %2 triangles")
                             .arg(turned.vertices())
                             .arg(turned.triangleCount());
    m_viewer->setCamStock(turned);
  } else {
    const CamPlayerStock& shown = *m_camPlayerStock;
    QElapsedTimer drawing;
    drawing.start();
    m_viewer->setCamStockTiles(cam::stockTileMeshes(shown.grid, shown.heights, frame, shown.tiling, {}));
    qInfo().noquote() << QStringLiteral("CAM stock tiles: %1 of %2 cells a side, step %3 mm, drawn in %4 ms")
                             .arg(shown.tiling.count())
                             .arg(shown.tiling.size)
                             .arg(std::max(shown.grid.stepX, shown.grid.stepY), 0, 'f', 3)
                             .arg(drawing.elapsed());
  }
  if (m_camPlayer == nullptr) {
    m_camPlayer = new CamPlayerDock(this);
    addDockWidget(Qt::BottomDockWidgetArea, m_camPlayer);
    connect(m_camPlayer.data(), &CamPlayerDock::timeChanged, this, [this](double seconds) { camPlayerAt(seconds); });
    connect(m_camPlayer.data(), &CamPlayerDock::stockDetailChanged, this, [this] {
      const CamPlayerDock::StockDetail detail = CamPlayerDock::stockDetail();
      qInfo().noquote() << QStringLiteral("CAM player stock detail: %1")
                               .arg(detail == CamPlayerDock::StockDetail::Coarse ? QStringLiteral("coarse")
                                    : detail == CamPlayerDock::StockDetail::Fine ? QStringLiteral("fine")
                                                                                 : QStringLiteral("normal"));
      showHint(tr("Simulate again to see the stock in the new detail."));
    });
    connect(m_camPlayer.data(), &CamPlayerDock::displayChanged, this, [this] {
      const CamPlayerDock::Display d = m_camPlayer->display();
      qInfo().noquote() << QStringLiteral("CAM player display: tool %1, holder %2, see-through %3, point %4")
                               .arg(d.tool ? QStringLiteral("on") : QStringLiteral("off"),
                                    d.holder ? QStringLiteral("on") : QStringLiteral("off"),
                                    d.seeThrough ? QStringLiteral("on") : QStringLiteral("off"),
                                    d.point ? QStringLiteral("on") : QStringLiteral("off"));
      camPlayerAt(m_camPlayer->time());
    });
    connect(m_camPlayer.data(), &CamPlayerDock::closed, this, [this] {
      clearCamPlayer();
      qDebug().noquote() << QStringLiteral("CAM simulate closed");
      drawCamScene();
    });
  }
  m_camPlayer->show();
  m_camPlayer->raise();
  m_camPlayer->setTimeline(timeline, title);
  m_camPlayer->setProblems(problems);
  if (QWidget* body = m_camPlayer->widget()) {
    body->setFocus(Qt::OtherFocusReason);
  }
}

void MainWindow::camPlayerAt(double seconds) {
  if (m_camPlayer == nullptr || !m_camPlayerStock) {
    return;
  }
  CamPlayerStock& stock = *m_camPlayerStock;
  const cam::PlayerTimeline& timeline = m_camPlayer->timeline();
  const cam::PlayerPlace place = timeline.at(seconds);
  QJsonObject request = playbackRequest(stock.setup, stock.operations, stock.raw, stock.resolution, stock.maxNodes);
  request.insert(QStringLiteral("session"), static_cast<qint64>(stock.session));
  request.insert(QStringLiteral("at"),
                 QJsonObject{{QStringLiteral("done"), place.done}, {QStringLiteral("fraction"), place.fraction}});
  QJsonObject answer;
  try {
    answer = query(request).toObject();
  } catch (const std::exception& e) {
    qWarning().noquote() << QStringLiteral("CAM player %1: %2").arg(stock.name, QString::fromUtf8(e.what()));
    m_camPlayer->stop();
    return;
  }
  bool changed = true;
  // The tiles to draw again (S4c): those the change touched; all of them
  // after a whole answer.
  bool allTiles = false;
  std::vector<int> dirtyTiles;
  if (answer.value(QStringLiteral("full")).toBool()) {
    allTiles = true;
    // A new session: the design changed since Simulate began.
    if (answer.value(QStringLiteral("moves")).toInt() != stock.moves) {
      m_camPlayer->stop();
      showHint(tr("The toolpaths changed: Simulate again to play them."));
      return;
    }
    stock.session = static_cast<quint64>(answer.value(QStringLiteral("session")).toInteger());
    if (stock.turning) {
      const QJsonObject heights = answer.value(QStringLiteral("heights")).toObject();
      changed = cam::applyRuns(heights.value(QStringLiteral("inner")).toArray(), stock.inner) &&
                cam::applyRuns(heights.value(QStringLiteral("outer")).toArray(), stock.outer);
    } else {
      changed = cam::applyRuns(answer.value(QStringLiteral("heights")).toArray(), stock.heights);
    }
  } else if (stock.turning) {
    const QJsonObject runs = answer.value(QStringLiteral("runs")).toObject();
    const QJsonArray inner = runs.value(QStringLiteral("inner")).toArray();
    const QJsonArray outer = runs.value(QStringLiteral("outer")).toArray();
    changed = !unchanged(inner) || !unchanged(outer);
    if (changed && !(cam::applyRuns(inner, stock.inner) && cam::applyRuns(outer, stock.outer))) {
      qWarning().noquote() << QStringLiteral("CAM player %1: the section's changes do not fit").arg(stock.name);
      m_camPlayer->stop();
      return;
    }
  } else {
    const QJsonArray runs = answer.value(QStringLiteral("runs")).toArray();
    changed = !unchanged(runs);
    if (changed) {
      dirtyTiles = cam::changedTiles(runs, stock.tiling);
    }
    if (changed && !cam::applyRuns(runs, stock.heights)) {
      qWarning().noquote() << QStringLiteral("CAM player %1: the stock's changes do not fit the grid").arg(stock.name);
      m_camPlayer->stop();
      return;
    }
  }

  // The tip: the model's on a move and before one; between the
  // operations where the moves and the post take it.
  const cam::Point3 tip = cam::tipAt(timeline, place, pointOf(answer.value(QStringLiteral("tip"))));
  const int opIndex = place.operation;
  const cam::TimedOperation* op =
      opIndex >= 0 ? &timeline.operations.at(static_cast<std::size_t>(opIndex)) : nullptr;
  if (op != nullptr) {
    const double diameter = stock.diameters.value(op->id, 6.0);
    const CamPlayerDock::Display display = m_camPlayer->display();
    cam::ToolpathScene::Tool tool;
    tool.tip = stock.frame.toModel(tip);
    tool.axis = m_camPlaybackAxis;
    tool.diameter = diameter;
    tool.length = std::max(10.0, diameter * 3.0);
    tool.point = display.point;
    // The tool as solids (S4a), built once per operation and Display
    // choice, then only moved; lines when its body has none.
    const QString key = display.tool ? QStringLiteral("%1 %2 %3").arg(op->id).arg(display.holder).arg(display.seeThrough)
                                     : QStringLiteral("hidden");
    if (key != stock.solidKey) {
      stock.solidKey = key;
      const cam::ToolSolid solid =
          display.tool ? cam::toolSolid(stock.bodies.value(op->id), display.holder) : cam::ToolSolid{};
      stock.solid = !solid.empty();
      m_viewer->setCamToolSolid(solid, display.seeThrough);
      if (display.tool) {
        qInfo().noquote() << solid.log(op->name);
      }
    }
    tool.lines = display.tool && !stock.solid;
    if (stock.solid) {
      m_viewer->setCamToolPlace(tool.tip, stock.frame.x, stock.frame.y, stock.frame.z);
    }
    m_camTool = tool;
    m_camCurrentOperation = op->id;
  }

  // The turret and the zones round the tool (a lathe's, mitcad#2412).
  if (m_camMachineDrawn && op != nullptr) {
    m_camMachineLines.clear();
    showCamMachineParts(op->id, op->name, tip);
  }
  // A lathe's turned section, and what is left at the end in words.
  if (stock.turning) {
    const bool atEnd = place.done >= stock.moves;
    if (changed) {
      m_viewer->setCamStock(cam::turnedStockMesh(sectionJson(stock.section, stock.inner, stock.outer), stock.frame));
    }
    if (atEnd != stock.shaded) {
      stock.shaded = atEnd;
      m_camPlayer->setRemaining(atEnd ? stock.turnedSummary : QString(), {});
    }
    m_camPlayer->setReadout(cam::readout(timeline, place, tip));
    qDebug().noquote() << cam::playerLog(timeline, place);
    drawCamScene();
    return;
  }
  // The stock, at the end shaded by the material left over the part.
  const bool shaded = place.done >= stock.moves && !stock.part.empty() && !stock.remaining.isEmpty();
  const bool reshaded = shaded != stock.shaded;
  if (changed || reshaded) {
    stock.shaded = shaded;
    const double tolerance = stock.remaining.value(QStringLiteral("tolerance")).toDouble(0.01);
    const double thickest = std::max({stock.remaining.value(QStringLiteral("max")).toDouble(),
                                      stock.remaining.value(QStringLiteral("beside")).toDouble(), 2.0 * tolerance});
    if (allTiles || shaded || reshaded) {
      m_viewer->setCamStockTiles(cam::stockTileMeshes(stock.grid, stock.heights, stock.frame, stock.tiling, {},
                                                      shaded ? &stock.part : nullptr, tolerance, thickest));
    } else if (!dirtyTiles.empty()) {
      m_viewer->updateCamStockTiles(
          numbered(dirtyTiles, cam::stockTileMeshes(stock.grid, stock.heights, stock.frame, stock.tiling, dirtyTiles)));
    }
    if (shaded && !stock.remainingLogged) {
      stock.remainingLogged = true;
      qInfo().noquote() << cam::remainingLog(stock.name, stock.remaining);
    }
    const bool dark = m_viewer->backgroundDark();
    const QList<QColor> legend{viewColor(ColorRole::CamStock, dark), viewColor(ColorRole::CamLeftThin, dark),
                               viewColor(ColorRole::CamLeftThick, dark), viewColor(ColorRole::CamGouge, dark)};
    m_camPlayer->setRemaining(shaded ? camRemainingText(stock.remaining) : QString(), legend);
  }
  m_camPlayer->setReadout(cam::readout(timeline, place, tip));
  qDebug().noquote() << cam::playerLog(timeline, place);
  drawCamScene();
}

void MainWindow::clearCamPlayer() {
  const bool shown = m_camPlayerStock.has_value();
  m_camPlayerStock.reset();
  // A lathe's turret and zones drawn with it.
  m_camMachineDrawn.reset();
  m_camMachineLines.clear();
  m_loggedCamZones.clear();
  m_loggedCamTurret.clear();
  m_camTool.reset();
  m_camCurrentOperation = 0;
  if (shown) {
    m_viewer->setCamStock(cam::StockMesh{});
    m_viewer->setCamToolSolid(cam::ToolSolid{}, false);
  }
}

} // namespace mitcad
