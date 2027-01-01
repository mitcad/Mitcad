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
#include <optional>
#include <utility>

#include <QByteArray>
#include <QElapsedTimer>
#include <QJsonArray>
#include <QJsonObject>
#include <QJsonValue>
#include <QList>
#include <QStringList>
#include <QThread>
#include <QTimer>
#include <QtLogging>

#include <Bnd_Box.hxx>
#include <gp_Dir.hxx>
#include <gp_Pnt.hxx>

#include "../framework/DesignWindows.hpp"
#include "../framework/LengthUnits.hpp"
#include "../framework/ModelMessages.hpp"
#include "../framework/ModelWorker.hpp"
#include "../framework/Theme.hpp"
#include "../framework/UserText.hpp"
#include "../mcp/LogNames.hpp"
#include "CamMessages.hpp"
#include "CamPlayback.hpp"
#include "CamPlayerDock.hpp"
#include "CamProgramUnits.hpp"
#include "CamSimulateDialog.hpp"
#include "CamStock.hpp"
#include "CamStockWords.hpp"
#include "CamTable.hpp"
#include "CamToolSolid.hpp"
#include "CamToolpaths.hpp"

namespace mitcad {
namespace {

// The units a millimetre the stock's heights are asked in: a hundredth of a
// micrometre. To the micrometre, the surface's normals between nodes a few
// hundredths apart turned by a degree and more: grain on a shiny stock.
constexpr double kHeightUnits = 100000.0;

// A frame of the player that took this long to prepare (ms) goes into the
// log with where its time went; the player's timer gives one 33.
constexpr qint64 kSlowPlayerFrame = 25;

// The playback query of the setup, or of some of its operations (from the
// raw stock or from what the earlier ones leave), on the grid Stock Detail
// asks (S4c: `resolution` 0 leaves it to the tools).
QJsonObject playbackRequest(int setup, const QJsonArray& operations, bool raw,
                            const std::optional<QJsonArray>& after, double resolution, int maxNodes) {
  QJsonObject request{{QStringLiteral("query"), QStringLiteral("cam_playback")},
                      {QStringLiteral("setup"), setup},
                      {QStringLiteral("max_nodes"), maxNodes},
                      {QStringLiteral("per_mm"), kHeightUnits}};
  if (resolution > 0.0) {
    request.insert(QStringLiteral("resolution"), resolution);
  }
  if (!operations.isEmpty()) {
    request.insert(QStringLiteral("operations"), operations);
    request.insert(QStringLiteral("start"), raw ? QStringLiteral("raw") : QStringLiteral("earlier"));
    if (after) {
      request.insert(QStringLiteral("after"), *after);
    }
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
                         const cam::WorkFrame& frame, const QList<int>& operations, bool raw,
                         const std::optional<QJsonArray>& after) {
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
      firstFailure = QStringLiteral("%1: %2").arg(str(op, "name"), cam::camMessage(userText(error), lengthUnit()));
      failurePlaces = userPlaces(error);
    }
    if (cam::hasMoves(op)) {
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
  // once, both in one job that shows its progress and can be cancelled
  // (mitcad#6622: the timeline has every move of the program).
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
    QJsonObject request = playbackRequest(setup, chosen, raw, after, resolution, maxNodes);
    request.insert(QStringLiteral("at"), QJsonObject{{QStringLiteral("done"), 0}});
    // The first comparison with the part (S6) in the job too: the whole
    // stock is measured, which on a fine grid takes seconds. Against the
    // leftover the operations agree on, as the player asks it next.
    if (CamPlayerDock::stockColour() == CamPlayerDock::StockColour::Comparison) {
      QJsonObject compare;
      if (m_camPlayer != nullptr) {
        compare.insert(QStringLiteral("tolerance"), m_camPlayer->tolerance());
      }
      request.insert(QStringLiteral("compare"), compare);
    }
    const QByteArray timelineAsked = compactJson(asked);
    const QByteArray playbackAsked = compactJson(request);
    Document& document = *m_document;
    const QThread* const windowThread = thread();
    bool onWorker = false;
    const bool done = runJob(
        QStringLiteral("cam_playback"), tr("Simulating %1").arg(name),
        [&](ModelJob& job) {
          const AttachedJob attached(document, job);
          onWorker = QThread::currentThread() != windowThread;
          timeline = cam::PlayerTimeline::of(parseObject(document.query(rustStr(timelineAsked))));
          if (job.control().is_cancelled()) {
            throw ComputationCancelled();
          }
          first = parseObject(document.query(rustStr(playbackAsked)));
        },
        JobLog::WhenSlow);
    if (!done) {
      throw ComputationCancelled();
    }
    QStringList readNames;
    for (const cam::TimedOperation& op : timeline.operations) {
      readNames << op.name;
    }
    qInfo().noquote() << QStringLiteral("CAM moves read of %1 for Simulate: %2, %3")
                             .arg(name, readNames.join(QStringLiteral(", ")),
                                  onWorker ? QStringLiteral("in the job") : QStringLiteral("in the window's thread"));
  } catch (const ComputationCancelled&) {
    qInfo().noquote() << QStringLiteral("CAM player %1: cancelled").arg(name);
    showHint(tr("Simulate was canceled."));
    return;
  } catch (const std::exception& e) {
    showWarning(tr("Could not simulate %1: %2")
                    .arg(name, cam::camMessage(userText(QString::fromUtf8(e.what())), lengthUnit())));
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
  stock.after = after;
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
    qWarning().noquote() << QStringLiteral("CAM player %1: no tool bodies: %2")
                                .arg(name, logname::text(QString::fromUtf8(e.what())));
  }
  stock.turning = first.value(QStringLiteral("turning")).toBool();
  if (!stock.turning) {
    // The machine's table (FX1), when it has one.
    try {
      stock.table =
          query(QJsonObject{{QStringLiteral("query"), QStringLiteral("cam_table")}, {QStringLiteral("setup"), setup}})
              .toObject();
    } catch (const std::exception& e) {
      qWarning().noquote() << QStringLiteral("CAM player %1: no table: %2")
                                  .arg(name, logname::text(QString::fromUtf8(e.what())));
    }
    // What holds the stock (FX2).
    try {
      stock.fixtures = query(QJsonObject{{QStringLiteral("query"), QStringLiteral("cam_fixtures")},
                                         {QStringLiteral("setup"), setup}})
                           .toObject();
    } catch (const std::exception& e) {
      qWarning().noquote() << QStringLiteral("CAM player %1: no fixtures: %2")
                                  .arg(name, logname::text(QString::fromUtf8(e.what())));
    }
  }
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
    read = stock.grid.valid() && cam::applyRuns(first.value(QStringLiteral("heights")).toArray(), stock.heights, kHeightUnits);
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
  const QJsonObject compared = first.value(QStringLiteral("compare")).toObject();
  if (compared.contains(QStringLiteral("classes"))) {
    stock.classes.assign(stock.grid.nodes(), 0);
    if (!cam::applyClassRuns(compared.value(QStringLiteral("classes")).toArray(), stock.classes)) {
      stock.classes.clear();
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
    // What is left at the end; in words, cam::turnedText.
    const double left = first.value(QStringLiteral("left")).toDouble();
    const int gouges = static_cast<int>(first.value(QStringLiteral("gouges")).toArray().size());
    qInfo().noquote() << QStringLiteral("CAM turned stock: %1: left %2, %3 gouge(s), %4 rapid cut(s)")
                             .arg(name, cam::shortNumber(left))
                             .arg(gouges)
                             .arg(first.value(QStringLiteral("rapid_cuts")).toArray().size());
    stock.turnedLeft = left;
    stock.turnedGouged = gouges > 0;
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
    qInfo().noquote() << QStringLiteral("CAM stock rapid cut: %1").arg(logname::text(str(cut.toObject(), "message")));
  }
  // The problems on the timeline (simulation S5; a milling setup's): the
  // red marks on the player's slider, with the pieces cut free with nothing
  // holding them (mitcad#7308).
  const std::vector<cam::PlayerProblem> problems =
      cam::problemsOf(cam::withLoosePieces(first.value(QStringLiteral("problems")).toArray(),
                                           first.value(QStringLiteral("loose_pieces")).toArray()),
                      timeline);
  qInfo().noquote() << QStringLiteral("CAM problems: %1").arg(problems.size());
  for (const cam::PlayerProblem& p : problems) {
    qInfo().noquote() << QStringLiteral("CAM problem: %1 at move %2 (%3 s): %4")
                             .arg(p.kind)
                             .arg(p.index + 1)
                             .arg(p.time, 0, 'f', 1)
                             .arg(logname::text(p.message));
  }
  // Shown with their lengths in the design's unit (mitcad#6456).
  const QString designUnit = lengthUnit();
  stock.problems = problems;
  // A rack changer's own moves (mitcad#6620): checked, or which were not
  // and why.
  const QString unchecked = cam::toolChangesNotChecked(first);
  if (!unchecked.isEmpty()) {
    qInfo().noquote() << QStringLiteral("CAM tool changes not checked: %1").arg(logname::text(unchecked));
  }
  // What the player's all-clear says of them: that they are clear only when
  // every one of them was checked (mitcad#6865).
  stock.changerSaid = !unchecked.isEmpty() ? unchecked
                      : first.contains(QStringLiteral("spatial_checks_skipped"))
                          ? tr("The tool changer's moves are clear.")
                          : QString();
  if (!problems.empty()) {
    // The status line's message is logged as it is shown: ordinary spaces.
    QString found =
        tr("The simulation found %n problem(s), marked red on Simulate's time slider. The first: %1", "",
           static_cast<int>(problems.size()))
            .arg(withPlainSpaces(cam::camMessage(userText(problems.front().message), designUnit)));
    // Every piece cut free is named, not only the first problem.
    QStringList pieces;
    for (auto p = problems.begin() + 1; p != problems.end(); ++p) {
      if (p->kind == QStringLiteral("loose")) {
        pieces << p->message;
      }
    }
    if (!pieces.isEmpty()) {
      found += QLatin1Char(' ') + withPlainSpaces(cam::loosePiecesText(pieces, designUnit));
    }
    showWarning(unchecked.isEmpty() ? found : found + QLatin1Char(' ') + unchecked);
  } else if (!cuts.isEmpty()) {
    showWarning(tr("The simulation found a problem. %1")
                    .arg(cam::camMessage(userText(str(cuts.first().toObject(), "message")), designUnit)));
  } else if (!unchecked.isEmpty()) {
    showWarning(unchecked);
  }
  // The cross of a run this one replaces while the player is open: its
  // place was the other stock's (mitcad#6619).
  m_camMarkLines.clear();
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
    // In its Stock Material's colour and finish (S6-4).
    m_viewer->setCamStockLook(cam::stockLookOf(first.value(QStringLiteral("material"))));
    QElapsedTimer drawing;
    drawing.start();
    // Already compared: drawn in its classes at once, not plain and again.
    const std::vector<unsigned char>* classes = shown.classes.empty() ? nullptr : &shown.classes;
    m_viewer->setCamStockTiles(
        cam::stockTileMeshes(shown.grid, shown.heights, frame, shown.tiling, {}, nullptr, 0.01, 0.0, classes));
    m_camPlayerStock->colouring = classes != nullptr ? 2 : 0;
    qInfo().noquote() << QStringLiteral("CAM stock tiles: %1 of %2 cells a side, step %3 mm, drawn in %4 ms")
                             .arg(shown.tiling.count())
                             .arg(shown.tiling.size)
                             .arg(std::max(shown.grid.stepX, shown.grid.stepY), 0, 'f', 3)
                             .arg(drawing.elapsed());
  }
  if (m_camPlayer == nullptr) {
    m_camPlayer = new CamPlayerDock(this);
    m_camPlayerWaits = false; // one that waited went with the last dock
    addDockWidget(Qt::BottomDockWidgetArea, m_camPlayer);
    connect(m_camPlayer.data(), &CamPlayerDock::timeChanged, this, [this](double seconds) {
      if (!modelHeld()) {
        camPlayerAt(seconds);
        return;
      }
      // The playback's timer in a job's wait (mitcad#6114): the time shown
      // by then, once.
      if (!m_camPlayerWaits) {
        m_camPlayerWaits = true;
        whenIdle(m_camPlayer.data(), [this] {
          m_camPlayerWaits = false;
          camPlayerAt(m_camPlayer->time());
        });
      }
    });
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
      qInfo().noquote() << QStringLiteral("CAM player display: tool %1, holder %2, see-through %3, point %4, table %5, fixtures %6, color by feed %7")
                               .arg(d.tool ? QStringLiteral("on") : QStringLiteral("off"),
                                    d.holder ? QStringLiteral("on") : QStringLiteral("off"),
                                    d.seeThrough ? QStringLiteral("on") : QStringLiteral("off"),
                                    d.point ? QStringLiteral("on") : QStringLiteral("off"),
                                    d.table ? QStringLiteral("on") : QStringLiteral("off"),
                                    !d.fixtures            ? QStringLiteral("off")
                                    : d.fixturesSeeThrough ? QStringLiteral("see-through")
                                                           : QStringLiteral("on"),
                                    d.colorByFeed ? QStringLiteral("on") : QStringLiteral("off"));
      camPlayerAt(m_camPlayer->time());
      drawCamScene();
    });
    // Its feed scale in the view's new tone (mitcad#8014).
    connect(m_viewer, &OcctViewer::backgroundToneChanged, this, &MainWindow::drawCamScene, Qt::UniqueConnection);
    connect(m_camPlayer.data(), &CamPlayerDock::compareChanged, this, [this] {
      qInfo().noquote() << QStringLiteral("CAM player compare: leftover %1, tolerance %2")
                               .arg(cam::shortNumber(m_camPlayer->leftover()), cam::shortNumber(m_camPlayer->tolerance()));
      camPlayerAt(m_camPlayer->time());
    });
    // Stock to Model and the worst places (S6-3).
    connect(m_camPlayer.data(), &CamPlayerDock::frameWorst, this, [this](bool gouge) { camFrameWorst(gouge); });
    connect(m_camPlayer.data(), &CamPlayerDock::stockToModelToggled, this, [this](bool on) {
      if (m_camPlayerStock) {
        m_camPlayerStock->stockToModel.reset(); // the player's own words, until the next reading
      }
      qInfo().noquote() << QStringLiteral("CAM player stock to model: %1").arg(on ? QStringLiteral("on") : QStringLiteral("off"));
    });
    m_camStockToModelTimer = new QTimer(this);
    m_camStockToModelTimer->setSingleShot(true);
    m_camStockToModelTimer->setInterval(30);
    connect(m_camStockToModelTimer, &QTimer::timeout, this, [this] {
      if (modelHeld()) {
        m_camStockToModelTimer->start(); // after the job (mitcad#6114)
        return;
      }
      camStockToModel();
      camSectionReading();
    });
    // The section (I8).
    connect(m_camPlayer.data(), &CamPlayerDock::sectionChanged, this, [this] { camSection(); });
    connect(m_viewer, &OcctViewer::pointerMoved, this, [this](const QPointF& position) {
      if (m_camPlayer == nullptr || !m_camPlayerStock ||
          (!m_camPlayer->stockToModel() && !m_camPlayer->section().on)) {
        return;
      }
      m_camStockToModelAt = position;
      if (!m_camStockToModelTimer->isActive()) {
        m_camStockToModelTimer->start();
      }
    });
    connect(m_camPlayer.data(), &CamPlayerDock::closed, this, [this] {
      clearCamPlayer();
      qDebug().noquote() << QStringLiteral("CAM simulate closed");
      drawCamScene();
    });
  }
  m_camPlayer->show();
  m_camPlayer->raise();
  m_camPlayer->setLengthUnit(designUnit);
  // The leftover the comparison expects (S6): the operations' Stock to
  // Leave when they agree; set before the first place is drawn.
  const QJsonObject leftover = first.value(QStringLiteral("leftover")).toObject();
  m_camPlayer->setLeftover(leftover.value(QStringLiteral("value")).toDouble(),
                           leftover.value(QStringLiteral("agreed")).toBool());
  m_camPlayer->setTimeline(timeline, title);
  showCamPlayerProblems();
  // The section (I8): a milling setup's, within its stock's box, the plane
  // in its middle.
  if (!m_camPlayerStock->turning && m_camPlayerStock->grid.valid()) {
    const cam::StockGrid& g = m_camPlayerStock->grid;
    m_camPlayer->setSectionRange({g.originX, g.originY, g.bottom},
                                 {g.originX + g.stepX * (g.nx - 1), g.originY + g.stepY * (g.ny - 1), g.top});
  }
  m_camPlayer->showSection(!m_camPlayerStock->turning);
  camSection();
  if (QWidget* body = m_camPlayer->widget()) {
    body->setFocus(Qt::OtherFocusReason);
  }
}

void MainWindow::camPlayerAt(double seconds) {
  if (m_camPlayer == nullptr || !m_camPlayerStock) {
    return;
  }
  // Where a slow frame's time goes, for the log.
  QElapsedTimer clock;
  clock.start();
  m_viewer->noteModelMoves();
  qint64 asked = 0;
  qint64 meshed = 0;
  std::size_t tilesDrawn = 0;
  CamPlayerStock& stock = *m_camPlayerStock;
  const cam::PlayerTimeline& timeline = m_camPlayer->timeline();
  const cam::PlayerPlace place = timeline.at(seconds);
  // The readouts in the setup's Program Units, as the mill-turn window's.
  const QString programUnit = cam::programLengthUnit(
      str(m_snapshot.camSetup(stock.setup).value(QStringLiteral("post")).toObject(), "units"));
  QJsonObject request =
      playbackRequest(stock.setup, stock.operations, stock.raw, stock.after, stock.resolution, stock.maxNodes);
  request.insert(QStringLiteral("session"), static_cast<qint64>(stock.session));
  stock.done = place.done;
  stock.fraction = place.fraction;
  // The stock compared with the part at every place (S6, Stock Color
  // Comparison): a milling setup with a part.
  const CamPlayerDock::StockColour colour = CamPlayerDock::stockColour();
  const bool comparing = !stock.turning && !stock.part.empty() && colour == CamPlayerDock::StockColour::Comparison;
  m_camPlayer->showCompare(comparing);
  if (comparing) {
    request.insert(QStringLiteral("compare"), QJsonObject{{QStringLiteral("leftover"), m_camPlayer->leftover()},
                                                          {QStringLiteral("tolerance"), m_camPlayer->tolerance()}});
  }
  request.insert(QStringLiteral("at"),
                 QJsonObject{{QStringLiteral("done"), place.done}, {QStringLiteral("fraction"), place.fraction}});
  QJsonObject answer;
  try {
    answer = query(request).toObject();
  } catch (const std::exception& e) {
    qWarning().noquote() << QStringLiteral("CAM player %1: %2")
                                .arg(stock.name, logname::text(QString::fromUtf8(e.what())));
    m_camPlayer->stop();
    return;
  }
  asked = clock.elapsed();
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
      changed = cam::applyRuns(answer.value(QStringLiteral("heights")).toArray(), stock.heights, kHeightUnits);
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
    if (changed && !cam::applyRuns(runs, stock.heights, kHeightUnits)) {
      qWarning().noquote() << QStringLiteral("CAM player %1: the stock's changes do not fit the grid").arg(stock.name);
      m_camPlayer->stop();
      return;
    }
  }

  // The classes compared (S6): whole after a whole answer or another
  // leftover or tolerance, else only those changed.
  bool classesChanged = false;
  const QJsonObject compare = answer.value(QStringLiteral("compare")).toObject();
  if (comparing && compare.value(QStringLiteral("part")).toBool()) {
    bool read = true;
    if (compare.contains(QStringLiteral("classes"))) {
      stock.classes.assign(stock.grid.nodes(), 0);
      read = cam::applyClassRuns(compare.value(QStringLiteral("classes")).toArray(), stock.classes);
      classesChanged = true;
      allTiles = true;
    } else {
      const QJsonArray runs = compare.value(QStringLiteral("runs")).toArray();
      if (!unchanged(runs)) {
        const std::vector<int> touched = cam::changedTiles(runs, stock.tiling);
        dirtyTiles.insert(dirtyTiles.end(), touched.begin(), touched.end());
        std::sort(dirtyTiles.begin(), dirtyTiles.end());
        dirtyTiles.erase(std::unique(dirtyTiles.begin(), dirtyTiles.end()), dirtyTiles.end());
        read = cam::applyClassRuns(runs, stock.classes);
        classesChanged = true;
      }
    }
    if (!read) {
      // Out of step with the model: the next answer comes whole.
      qWarning().noquote() << QStringLiteral("CAM player %1: the compared classes do not fit the grid").arg(stock.name);
      stock.classes.clear();
      stock.session = 0;
    }
  } else {
    stock.classes.clear();
  }
  // The worst places, for Frame Worst Leftover and Gouge (S6-3).
  const auto worstOf = [&compare](const char* key) -> std::optional<std::pair<cam::Point3, double>> {
    const QJsonObject place = compare.value(QStringLiteral("report")).toObject().value(QLatin1String(key)).toObject();
    const QJsonArray model = place.value(QStringLiteral("model")).toArray();
    if (model.size() != 3) {
      return std::nullopt;
    }
    return std::pair{cam::Point3{model.at(0).toDouble(), model.at(1).toDouble(), model.at(2).toDouble()},
                     place.value(QStringLiteral("value")).toDouble()};
  };
  stock.worstLeft = comparing && !stock.classes.empty() ? worstOf("worst_left") : std::nullopt;
  stock.worstGouge = comparing && !stock.classes.empty() ? worstOf("worst_gouge") : std::nullopt;
  m_camPlayer->setWorst(stock.worstLeft.has_value(), stock.worstGouge.has_value());

  // The tip: the model's on a move and before one; between the
  // operations where the moves and the post take it.
  const cam::Point3 tip = cam::tipAt(timeline, place, pointOf(answer.value(QStringLiteral("tip"))));
  const int opIndex = place.operation;
  const cam::TimedOperation* op =
      opIndex >= 0 ? &timeline.operations.at(static_cast<std::size_t>(opIndex)) : nullptr;
  // The machine's table (FX1), shown or hidden by the Display menu.
  if (const bool table = m_camPlayer->display().table; table != stock.tableShown) {
    stock.tableShown = table;
    const cam::TableSolid solid = table ? cam::tableSolid(stock.table, stock.frame) : cam::TableSolid{};
    m_viewer->setCamTable(solid);
    if (!solid.empty()) {
      qInfo().noquote() << solid.log;
    }
  }
  // The fixtures (FX2): shown, see-through or hidden.
  const CamPlayerDock::Display shown = m_camPlayer->display();
  if (const int how = !shown.fixtures ? 0 : shown.fixturesSeeThrough ? 2 : 1; how != stock.fixturesShown) {
    stock.fixturesShown = how;
    const cam::TableSolid solid = how > 0 ? cam::fixturesSolid(stock.fixtures) : cam::TableSolid{};
    m_viewer->setCamFixtures(solid, how == 2);
    if (!solid.empty()) {
      qInfo().noquote() << solid.log;
    }
  }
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
      m_camPlayer->setRemaining(
          atEnd ? cam::turnedText(stock.turnedLeft, stock.turnedGouged, lengthUnit()) : QString(), {});
    }
    m_camPlayer->setReadout(cam::readout(timeline, place, tip, programUnit));
    qDebug().noquote() << cam::playerLog(timeline, place);
    drawCamScene();
    return;
  }
  // The stock: compared with the part (S6), or at the end shaded by the
  // material left over the part (Thickness), or plain.
  const bool shaded = colour == CamPlayerDock::StockColour::Thickness && place.done >= stock.moves &&
                      !stock.part.empty() && !stock.remaining.isEmpty();
  const int colouring = comparing && !stock.classes.empty() ? 2 : shaded ? 1 : 0;
  const bool recoloured = colouring != stock.colouring;
  if (changed || recoloured || classesChanged || !stock.described) {
    stock.described = true;
    stock.colouring = colouring;
    stock.shaded = shaded;
    const double tolerance = stock.remaining.value(QStringLiteral("tolerance")).toDouble(0.01);
    const double thickest = std::max({stock.remaining.value(QStringLiteral("max")).toDouble(),
                                      stock.remaining.value(QStringLiteral("beside")).toDouble(), 2.0 * tolerance});
    const std::vector<unsigned char>* classes = colouring == 2 ? &stock.classes : nullptr;
    if (allTiles || recoloured || colouring == 1) {
      m_viewer->setCamStockTiles(cam::stockTileMeshes(stock.grid, stock.heights, stock.frame, stock.tiling, {},
                                                      colouring == 1 ? &stock.part : nullptr, tolerance, thickest,
                                                      classes));
    } else if (!dirtyTiles.empty()) {
      std::vector<cam::StockMesh> meshes = cam::stockTileMeshes(
          stock.grid, stock.heights, stock.frame, stock.tiling, dirtyTiles, nullptr, tolerance, thickest, classes);
      meshed = clock.elapsed();
      tilesDrawn = dirtyTiles.size();
      m_viewer->updateCamStockTiles(numbered(dirtyTiles, std::move(meshes)));
    }
    const bool dark = m_viewer->backgroundDark();
    if (colouring == 2) {
      // The legend: the classes there can be.
      const QJsonObject area =
          compare.value(QStringLiteral("report")).toObject().value(QStringLiteral("area")).toObject();
      QList<std::pair<QColor, QString>> legend{
          {viewColor(ColorRole::CamCompareLeft, dark), tr("more than the leftover left")},
          {cam::stockLookColor(m_viewer->camStockLook(), dark), tr("within the leftover")}};
      if (compare.value(QStringLiteral("leftover")).toDouble() > compare.value(QStringLiteral("tolerance")).toDouble()) {
        legend.append({viewColor(ColorRole::CamCompareOver, dark), tr("less left than the leftover")});
      }
      legend.append({viewColor(ColorRole::CamCompareGouge, dark), tr("cut into the part")});
      if (area.value(QStringLiteral("not_judged")).toDouble() > 0.0) {
        legend.append({viewColor(ColorRole::CamCompareNotJudged, dark), tr("not judged (under an overhang)")});
      }
      stock.compare = compare;
      m_camPlayer->setComparison(cam::compareText(compare, lengthUnit()), legend);
      // In the log at the end of the program, once per leftover and
      // tolerance.
      if (place.done >= stock.moves) {
        const QString line = cam::compareLog(stock.name, compare);
        if (line != stock.compareLogged) {
          stock.compareLogged = line;
          qInfo().noquote() << line;
        }
      }
    } else if (colouring == 1) {
      if (!stock.remainingLogged) {
        stock.remainingLogged = true;
        qInfo().noquote() << cam::remainingLog(stock.name, stock.remaining);
      }
      const QList<QColor> legend{viewColor(ColorRole::CamStock, dark), viewColor(ColorRole::CamLeftThin, dark),
                                 viewColor(ColorRole::CamLeftThick, dark), viewColor(ColorRole::CamGouge, dark)};
      m_camPlayer->setRemaining(camRemainingText(stock.remaining), legend);
    } else {
      m_camPlayer->setRemaining(QString(), {});
    }
  }
  // The section follows the cut (I8).
  if (changed && stock.cutShown) {
    camSection();
  }
  m_camPlayer->setReadout(cam::readout(timeline, place, tip, programUnit));
  qDebug().noquote() << cam::playerLog(timeline, place);
  drawCamSceneTool();
  if (const qint64 took = clock.elapsed(); took >= kSlowPlayerFrame) {
    qDebug().noquote() << QStringLiteral("CAM player slow frame: %1 ms (the model %2, %3 tile(s) made by %4)")
                              .arg(took)
                              .arg(asked)
                              .arg(tilesDrawn)
                              .arg(meshed);
  }
}

void MainWindow::camStockToModel() {
  if (m_camPlayer == nullptr || !m_camPlayerStock || !m_camPlayer->stockToModel()) {
    return;
  }
  CamPlayerStock& stock = *m_camPlayerStock;
  const auto ray = m_viewer->pointerRay(m_camStockToModelAt);
  if (!ray || stock.turning) {
    return;
  }
  const cam::Point3 origin = stock.frame.toWork({ray->first.X(), ray->first.Y(), ray->first.Z()});
  const cam::Point3 direction = stock.frame.directionToWork({ray->second.X(), ray->second.Y(), ray->second.Z()});
  const std::optional<cam::Point3> hit = cam::stockHit(stock.grid, stock.heights, origin, direction);
  if (!hit) {
    stock.stockToModel.reset();
    m_camPlayer->setStockToModel(tr("point at the stock"));
    return;
  }
  // The same place as shown: the model's answer changes no node.
  QJsonObject request =
      playbackRequest(stock.setup, stock.operations, stock.raw, stock.after, stock.resolution, stock.maxNodes);
  request.insert(QStringLiteral("session"), static_cast<qint64>(stock.session));
  request.insert(QStringLiteral("at"),
                 QJsonObject{{QStringLiteral("done"), stock.done}, {QStringLiteral("fraction"), stock.fraction}});
  request.insert(QStringLiteral("compare"),
                 QJsonObject{{QStringLiteral("leftover"), m_camPlayer->leftover()},
                             {QStringLiteral("tolerance"), m_camPlayer->tolerance()},
                             {QStringLiteral("point"), QJsonArray{(*hit)[0], (*hit)[1], (*hit)[2]}}});
  QJsonObject answer;
  try {
    answer = query(request).toObject();
  } catch (const std::exception& e) {
    qWarning().noquote() << QStringLiteral("CAM stock to model: %1").arg(logname::text(QString::fromUtf8(e.what())));
    return;
  }
  if (answer.value(QStringLiteral("full")).toBool()) {
    // A new session: draw it whole first.
    camPlayerAt(m_camPlayer->time());
    return;
  }
  const QJsonObject reading =
      answer.value(QStringLiteral("compare")).toObject().value(QStringLiteral("stock_to_model")).toObject();
  const QJsonValue distance = reading.value(QStringLiteral("distance"));
  stock.stockToModel = reading;
  m_camPlayer->setStockToModel(cam::stockToModelText(reading, lengthUnit()));
  qDebug().noquote() << QStringLiteral("CAM stock to model: %1 at (%2, %3, %4)")
                            .arg(distance.isDouble() ? cam::shortNumber(distance.toDouble()) : QStringLiteral("none"),
                                 cam::shortNumber((*hit)[0]), cam::shortNumber((*hit)[1]), cam::shortNumber((*hit)[2]));
}

void MainWindow::camFrameWorst(bool gouge) {
  if (!m_camPlayerStock) {
    return;
  }
  const CamPlayerStock& stock = *m_camPlayerStock;
  const auto& worst = gouge ? stock.worstGouge : stock.worstLeft;
  if (!worst) {
    return;
  }
  const cam::Point3& p = worst->first;
  // Some millimetres round it, at least a few of the grid's steps.
  const double r = std::max(3.0, 4.0 * std::max(stock.grid.stepX, stock.grid.stepY));
  Bnd_Box box;
  box.Update(p[0] - r, p[1] - r, p[2] - r, p[0] + r, p[1] + r, p[2] + r);
  m_viewer->frameBox(box);
  // A cross at the place.
  const double m = 0.5 * r;
  m_camMarkLines.clear();
  for (int k = 0; k < 3; ++k) {
    cam::Point3 a = p;
    cam::Point3 b = p;
    a[static_cast<std::size_t>(k)] -= m;
    b[static_cast<std::size_t>(k)] += m;
    for (const cam::Point3& q : {a, b}) {
      for (const double v : q) {
        m_camMarkLines.push_back(static_cast<float>(v));
      }
    }
  }
  qInfo().noquote() << QStringLiteral("CAM player framed the worst %1: %2 at (%3, %4, %5)")
                           .arg(gouge ? QStringLiteral("gouge") : QStringLiteral("leftover"),
                                cam::shortNumber(worst->second), cam::shortNumber(p[0]), cam::shortNumber(p[1]),
                                cam::shortNumber(p[2]));
  drawCamScene();
}

void MainWindow::clearCamPlayer() {
  const bool shown = m_camPlayerStock.has_value();
  m_camPlayerStock.reset();
  // A lathe's turret and zones drawn with it.
  m_camMachineDrawn.reset();
  m_camMachineLines.clear();
  // The zones too (mitcad#4343: a lathe setup's stayed drawn after the
  // player closed).
  m_camZoneLines.clear();
  m_loggedCamZones.clear();
  m_loggedCamTurret.clear();
  m_camTool.reset();
  m_camMarkLines.clear();
  m_camCurrentOperation = 0;
  if (shown) {
    m_viewer->setCamStock(cam::StockMesh{});
    m_viewer->setCamStockLook(cam::StockLook{});
    m_viewer->setCamToolSolid(cam::ToolSolid{}, false);
    m_viewer->setCamTable(cam::TableSolid{});
    m_viewer->setCamFixtures(cam::TableSolid{}, false);
    m_viewer->setCamSection(std::nullopt, cam::SectionMesh{});
  }
}

void MainWindow::camSection() {
  if (m_camPlayer == nullptr || !m_camPlayerStock) {
    return;
  }
  CamPlayerStock& stock = *m_camPlayerStock;
  const CamPlayerDock::Section chosen = m_camPlayer->section();
  if (!chosen.on || stock.turning || !stock.grid.valid()) {
    if (stock.cutShown) {
      stock.cutShown = false;
      stock.cut = cam::StockSection{};
      stock.cutLogged.clear();
      m_viewer->setCamSection(std::nullopt, cam::SectionMesh{});
      qDebug().noquote() << QStringLiteral("CAM section: off");
    }
    return;
  }
  const auto axis = static_cast<cam::SectionAxis>(chosen.axis);
  stock.cut = cam::stockSection(stock.grid, stock.heights, stock.part, axis, chosen.at);
  // The side kept: the far one from the usual view (from the front right
  // above): Y's back, X's left, Z's below; Flip the other.
  const std::size_t k = static_cast<std::size_t>(chosen.axis);
  cam::Point3 normal{0.0, 0.0, 0.0};
  normal[k] = (axis == cam::SectionAxis::Y ? 1.0 : -1.0) * (chosen.flipped ? -1.0 : 1.0);
  cam::Point3 point{stock.grid.originX, stock.grid.originY, stock.grid.bottom};
  point[k] = chosen.at;
  const cam::Point3 p = stock.frame.toModel(point);
  const cam::Point3 n = stock.frame.directionToModel(normal);
  m_viewer->setCamSection(std::pair{p, n}, cam::sectionMesh(stock.cut, stock.frame));
  stock.cutShown = true;
  const QString line = cam::sectionLog(stock.cut, chosen.flipped);
  if (line != stock.cutLogged) {
    stock.cutLogged = line;
    qDebug().noquote() << line;
  }
}

void MainWindow::camSectionReading() {
  if (m_camPlayer == nullptr || !m_camPlayerStock || !m_camPlayer->section().on) {
    return;
  }
  CamPlayerStock& stock = *m_camPlayerStock;
  if (stock.cut.empty()) {
    m_camPlayer->setSectionReading(tr("the plane misses the stock"));
    return;
  }
  const auto ray = m_viewer->pointerRay(m_camStockToModelAt);
  if (!ray) {
    return;
  }
  const cam::Point3 origin = stock.frame.toWork({ray->first.X(), ray->first.Y(), ray->first.Z()});
  const cam::Point3 direction = stock.frame.directionToWork({ray->second.X(), ray->second.Y(), ray->second.Z()});
  const std::size_t k = static_cast<std::size_t>(stock.cut.axis);
  std::optional<cam::SectionReading> reading;
  cam::Point3 at{0.0, 0.0, 0.0};
  if (std::abs(direction[k]) > 1e-9) {
    const double t = (stock.cut.at - origin[k]) / direction[k];
    at = {origin[0] + direction[0] * t, origin[1] + direction[1] * t, origin[2] + direction[2] * t};
    reading = cam::sectionReading(stock.cut, at);
  }
  m_camPlayer->setSectionReading(reading ? cam::sectionReadingText(stock.cut, *reading, at, lengthUnit())
                                         : tr("point at the cut face"));
}

void MainWindow::followCamPlayerUnit() {
  if (m_camPlayer == nullptr || !m_camPlayerStock || m_camPlayer->lengthUnit() == m_snapshot.lengthUnit) {
    return;
  }
  m_camPlayer->setLengthUnit(m_snapshot.lengthUnit);
  camSectionReading();
  // The sentences (mitcad#6636). The colours and their legend stay: only
  // the words name a unit.
  const CamPlayerStock& stock = *m_camPlayerStock;
  QString words;
  if (stock.turning) {
    words = stock.shaded ? cam::turnedText(stock.turnedLeft, stock.turnedGouged, lengthUnit()) : QString();
  } else if (stock.colouring == 2) {
    words = cam::compareText(stock.compare, lengthUnit());
  } else if (stock.colouring == 1) {
    words = camRemainingText(stock.remaining);
  }
  m_camPlayer->setStockWords(words);
  if (stock.stockToModel && m_camPlayer->stockToModel()) {
    m_camPlayer->setStockToModel(cam::stockToModelText(*stock.stockToModel, lengthUnit()));
  }
  showCamPlayerProblems();
  qDebug().noquote() << QStringLiteral("CAM player words in %1: %2")
                            .arg(m_snapshot.lengthUnit, withPlainSpaces(words));
  for (const cam::PlayerProblem& p : m_camPlayer->problems()) {
    qDebug().noquote() << QStringLiteral("CAM player problem in %1: %2")
                              .arg(m_snapshot.lengthUnit, logname::text(withPlainSpaces(p.message)));
  }
}

void MainWindow::showCamPlayerProblems() {
  const CamPlayerStock& stock = *m_camPlayerStock;
  m_camPlayer->setProblems(cam::problemsInUnit(stock.problems, lengthUnit()), !stock.turning && !stock.part.empty(),
                           !stock.fixtures.value(QStringLiteral("fixtures")).toArray().isEmpty(), stock.changerSaid);
}

void MainWindow::dropCamSimulation() {
  // The run belongs to the design that goes: nothing of it is shown with
  // the next one, the same design read again from its file included.
  QStringList dropped;
  if (m_camPlayer != nullptr && (m_camPlayer->isVisible() || m_camPlayerStock || !m_camPlayer->timeline().empty())) {
    dropped << QStringLiteral("player");
  }
  // Also one hidden with the design's tab (mitcad#6691).
  const bool simulateOpen =
      m_camSimulate != nullptr && (m_camSimulate->isVisible() || hiddenWithDesign(m_camSimulate));
  if (simulateOpen) {
    dropped << QStringLiteral("Simulate window");
  }
  if (m_camStockToModelTimer != nullptr) {
    m_camStockToModelTimer->stop();
  }
  if (m_camPlayer != nullptr) {
    m_camPlayer->clear();
    m_camPlayer->hide();
    // A page that hid it (the Start page, Render, a drawing, another
    // design's tab) does not show it again.
    const QString name = m_camPlayer->objectName();
    for (QStringList* hidden :
         {&m_startHiddenDocks, &m_renderHiddenDocks, &m_drawingHiddenDocks, &m_pageHiddenDocks, &m_coveredDocks}) {
      hidden->removeAll(name);
    }
  }
  clearCamPlayer();
  // A mill-turn setup's window, closed as its Close button closes it (its
  // finished handler clears its stock and brings the uncut stock back).
  if (simulateOpen) {
    m_camSimulate->reject();
  }
  m_camTool.reset();
  m_camCurrentOperation = 0;
  clearCamStock();
  m_camPlayback.clear();
  m_camPlaybackOperations.clear();
  m_camSpindleNose.reset();
  const bool stockWasHidden = std::exchange(m_camStockHidden, false);
  if (!dropped.isEmpty()) {
    qInfo().noquote() << QStringLiteral("CAM simulate dropped with its design: %1").arg(dropped.join(QStringLiteral(", ")));
  }
  if (m_viewer == nullptr) {
    return; // the first design, before the view is made
  }
  if (stockWasHidden) {
    m_viewer->setCamUncutStock(cam::uncutStockOfSetups(m_snapshot.camSetups));
  }
  drawCamScene();
}

} // namespace mitcad
