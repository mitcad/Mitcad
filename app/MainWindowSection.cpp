// SPDX-License-Identifier: MIT
// Section Analysis off the UI thread (mitcad#438): the clips of the bodies
// shown, their meshes for the view and the panel's area and length worked
// out by the section worker (framework/SectionWorker.hpp) from what the
// model prepared while the document was idle; the view shows them when they
// are ready, and the panel's numbers come after the view's update. A
// feature preview's bodies are clipped the same way (mitcad#943,
// framework/SectionPreview.hpp).
//
// Never on the UI thread while Section Analysis shows its section
// (mitcad#3086): a body the kept clips lack is shown as they have it (an
// older plane's clip) or whole until its round lands (catchUpSection), a
// round's caps, their area and hatch are worked out with its clips, and a
// model job runs beside the rounds instead of stopping them.
//
// While a drag of the panel's handle moves the plane (mitcad#3662), a newer
// plane does not stop the View round that runs: that round lands and is
// shown as the drag's frame, and the newest plane is cut next, so the cut
// keeps up with the handle at the rounds' own pace; the measurement waits
// until the view has caught up.
//
// On a large assembly (mitcad#4530) the view never meshes a round's clips
// on the UI thread: a round marks its new clips as meshed for display
// (markMeshedForView) once its meshing has run to its end. When the drag
// ends, a round of a plane it passed gives way to the plane dragged to
// (MainWindow::showSection) and its result is never drawn. The drag ends
// when the handle is let go (endSectionDrag, mitcad#5028), before the
// panel's answer for the plane dragged to: a round landing in between is
// not drawn either. One of the plane the section still has then may be of a
// passed plane too (mitcad#7137): it is held until that answer, drawn when
// the answer leaves the plane as it is or fails, and dropped when it moves
// the plane.
//
// A cut that is late has a stand-in (mitcad#8164, showSectionStandIn): the
// bodies drawn, clipped by the graphics card at the section's plane, without
// caps, until the round lands. It follows every newer plane at once, so the
// passed planes' rounds of the drag it follows are not drawn.
#include "MainWindow.hpp"

#include <algorithm>
#include <chrono>
#include <optional>
#include <thread>
#include <unordered_set>
#include <utility>
#include <vector>

#include <QCoreApplication>
#include <QDebug>
#include <QElapsedTimer>
#include <QHash>
#include <QJsonArray>
#include <QLabel>
#include <QPointer>
#include <QStringList>
#include <QThread>
#include <QTimer>
#include <QtLogging>

#include <Message_ProgressIndicator.hxx>
#include <Message_ProgressScope.hxx>
#include <OSD_Parallel.hxx>
#include <Standard_Failure.hxx>
#include <TopAbs_ShapeEnum.hxx>
#include <TopExp_Explorer.hxx>
#include <TopoDS_Shape.hxx>
#include <gp_Dir.hxx>
#include <gp_Pln.hxx>
#include <gp_Pnt.hxx>
#include <gp_Vec.hxx>

#include "browser/BrowserController.hpp"
#include "browser/BrowserPanel.hpp"
#include "framework/Command.hpp"
#include "framework/CommandSession.hpp"
#include "framework/Diagnostics.hpp"
#include "framework/Json.hpp"
#include "framework/MessageBand.hpp"
#include "framework/NoticeLevel.hpp"
#include "framework/SectionPreview.hpp"
#include "framework/SectionWorker.hpp"
#include "mcp/LogNames.hpp"
#include "mitcad/geometry/cancel.hpp"
#include "mitcad/geometry/guard.hpp"
#include "mitcad/io/mesh.hpp"
#include "view/ViewTessellation.hpp"

namespace mitcad {
namespace {

// MITCAD_TEST_SECTION_DELAY_MS: how long each view round waits before it
// clips (in steps that watch its stop), so that UI tests can change the
// plane or cancel while one runs.
int testSectionDelay() {
  static const int delay = qEnvironmentVariableIntValue("MITCAD_TEST_SECTION_DELAY_MS");
  return delay;
}

// How long the view waits for a cut before it shows a stand-in for it
// (mitcad#8164), in ms: with the panel's own delay before a plane comes,
// something moves within a quarter of a second. Longer while a handle is
// dragged, whose planes come at once and whose frames are worth waiting for
// when they are quick. MITCAD_TEST_SECTION_STAND_IN_MS sets both, for UI
// tests that hold the rounds back to look at the frames of a drag.
qint64 sectionStandInDelay(bool dragged) {
  static const int forced = [] {
    bool set = false;
    const int ms = qEnvironmentVariableIntValue("MITCAD_TEST_SECTION_STAND_IN_MS", &set);
    return set ? ms : -1;
  }();
  return forced >= 0 ? forced : dragged ? 200 : 80;
}

// Whether all that the section at `plane` keeps is kept at `before` too: the
// same normal, no farther along it.
bool planeKeepsWithin(const QJsonValue& plane, const QJsonValue& before) {
  gp_Pnt at;
  gp_Pnt from;
  gp_Dir normal;
  gp_Dir old;
  return cutPlaneOf(plane, at, normal) && cutPlaneOf(before, from, old) &&
         (normal.XYZ() - old.XYZ()).Modulus() < 1.0e-12 && gp_Vec(from, at).Dot(gp_Vec(old)) <= 1.0e-9;
}

// A round's stop as OCCT's user break (asked from BRepMesh's threads).
class StopBreak : public Message_ProgressIndicator {
public:
  explicit StopBreak(const geometry::CancelSource& stop) : m_stop(stop) {}
  bool UserBreak() override { return m_stop.cancel_requested(); }
  void Show(const Message_ProgressScope&, const bool) override {}

private:
  const geometry::CancelSource& m_stop;
};

// Where the work ran, for the log: the round's own thread, not the UI's.
QString threadOfWork() {
  const bool ui = QThread::currentThread() == QCoreApplication::instance()->thread();
  return ui ? QStringLiteral("on the UI thread")
            : QStringLiteral("off the UI thread (%1)").arg(QThread::currentThread()->objectName());
}

QString textOf(const rust::String& text) {
  return QString::fromUtf8(text.data(), static_cast<qsizetype>(text.size()));
}

// When a round's stages ended (mitcad#3408), in ms since the plane changed
// (a view round) or the measurement was asked for; -1 when not timed (a
// feature preview's round, or a round that only catches up).
struct LatencyMarks {
  QElapsedTimer since;
  qint64 waited = -1;   // its preparation began on the UI thread
  qint64 prepared = -1; // posted to the section worker
  qint64 started = -1;  // its work began on the worker
  qint64 worked = -1;   // its work ended
  qint64 mark() const { return since.isValid() ? since.elapsed() : -1; }
};

// Its work's end, however it ends.
struct WorkEnd {
  LatencyMarks* marks;
  ~WorkEnd() { marks->worked = marks->mark(); }
};

QString planeText(const QJsonValue& plane) {
  return QString::fromUtf8(compactJson(QJsonObject{{QStringLiteral("plane"), plane}}));
}

// "Section latency at {plane}: view shown in 640 ms (...)": the time from
// the plane's change to the view's update, by stage (mitcad#3408).
QString viewLatency(const QJsonValue& plane, const LatencyMarks& m, qint64 landed, qint64 shown) {
  return QStringLiteral("Section latency at %1: view shown in %2 ms (waited %3 ms, UI preparation %4 ms, "
                        "worker queue %5 ms, clips, meshes and caps %6 ms, back to the UI thread %7 ms, "
                        "redraw %8 ms)")
      .arg(planeText(plane))
      .arg(shown)
      .arg(m.waited)
      .arg(m.prepared - m.waited)
      .arg(m.started - m.prepared)
      .arg(m.worked - m.started)
      .arg(landed - m.worked)
      .arg(shown - landed);
}

// "Section latency at {plane}: drag frame shown in 90 ms (..., redraw 9 ms),
// 70 ms after the last frame": the same for a plane a drag of the panel's
// handle has moved on from by the time it is shown (mitcad#3662), with the
// time since the drag's frame before it (none for its first).
QString dragFrameLatency(const QJsonValue& plane, const LatencyMarks& m, qint64 landed, qint64 shown,
                         qint64 apart) {
  QString line = viewLatency(plane, m, landed, shown);
  line.replace(QStringLiteral(": view shown in "), QStringLiteral(": drag frame shown in "));
  if (apart >= 0) {
    line += QStringLiteral(", %1 ms after the last frame").arg(apart);
  }
  return line;
}

// "Section latency at {plane}: measurement answered in 900 ms (...)": the
// time from the panel's request to its numbers, by stage (mitcad#3408).
QString measureLatency(const QJsonValue& plane, const LatencyMarks& m, qint64 answered) {
  return QStringLiteral("Section latency at %1: measurement answered in %2 ms (waited %3 ms, UI preparation "
                        "%4 ms, worker queue %5 ms, measuring %6 ms, back to the UI thread %7 ms)")
      .arg(planeText(plane))
      .arg(answered)
      .arg(m.waited)
      .arg(m.prepared - m.waited)
      .arg(m.started - m.prepared)
      .arg(m.worked - m.started)
      .arg(answered - m.worked);
}

// What a measurement round computes.
struct MeasureRound {
  std::optional<rust::Box<PreparedQuery>> prepared;
  QByteArray answer;
  QString error;
  LatencyMarks latency;
};

} // namespace

// What a view round computes: for each body it clips, its key and shape as
// the view had them, and what the round left of it (or its error). A View
// round also works out each body's caps with its clip (mitcad#3086,
// `withCaps`), at the placement the view draws it at.
struct MainWindow::SectionRound {
  QStringList keys;
  QStringList uids;
  std::vector<std::shared_ptr<geometry::Shape>> sources;
  std::optional<rust::Box<PreparedClips>> prepared;
  std::vector<std::shared_ptr<geometry::Shape>> clipped;
  QStringList errors;
  bool withCaps = false;
  std::vector<TopLoc_Location> placements;
  // The section's one hatch spacing (mitcad#5023), from every body shown,
  // also those the kept clips have already: the same for every body's caps.
  double hatchSpacing = 0.0;
  std::vector<std::shared_ptr<const SectionCaps>> caps;
  LatencyMarks latency; // a View round's for its plane's change (mitcad#3408)
};

namespace {

// The view round's work, on the worker's thread: the prepared clips (each
// body the plane cuts on a copy of its own), then the new shapes meshed as
// the view meshes them, all together, so that the view finds them meshed.
// What it makes shares no sub-shape with the bodies the view draws. Logged
// as "<what> at <plane> off the UI thread ...": "Section clips" for the
// bodies at the marker, "Section preview clips" for a feature preview's
// (mitcad#943).
template <class Round>
void clipForView(Round& round, const QJsonValue& plane, const geometry::CancelSource& stop, const QString& what) {
  round.latency.started = round.latency.mark();
  const WorkEnd end{&round.latency};
  for (int waited = 0; waited < testSectionDelay() && !stop.cancel_requested(); waited += 10) {
    std::this_thread::sleep_for(std::chrono::milliseconds(10));
  }
  if (stop.cancel_requested() || !round.prepared) {
    return;
  }
  QElapsedTimer clock;
  clock.start();
  ScopedTiming timing("section clips");
  const rust::Box<ClippedBodies> results = (*round.prepared)->run();
  // The shapes the clips cut, for the caps (mitcad#3086): the detached
  // copies only, which no other thread writes into (a body the plane
  // passes is the body itself, left whole or removed: no caps).
  std::vector<std::shared_ptr<geometry::Shape>> inputs(round.sources.size());
  if (round.withCaps) {
    for (std::size_t i = 0; i < inputs.size(); ++i) {
      if ((*round.prepared)->detached(i)) {
        inputs[i] = (*round.prepared)->input(i);
      }
    }
  }
  round.prepared.reset();
  std::vector<TopoDS_Shape> fresh;
  std::vector<std::shared_ptr<geometry::Shape>> freshShapes;
  std::unordered_set<const geometry::Shape*> seen;
  std::size_t news = 0;  // bodies with a new shape
  std::size_t empty = 0; // new shapes without a face
  for (std::size_t i = 0; i < round.sources.size(); ++i) {
    const QString uid = round.uids.value(static_cast<qsizetype>(i));
    std::shared_ptr<geometry::Shape> shape = i < results->count() ? results->shape(i) : nullptr;
    QString error = shape ? QString() : textOf(results->error(i));
    // A body the test hook names fails as a clip OCCT cannot make would
    // (mitcad#1230).
    if (const QString forced = testClipFailure(uid, shape, round.sources[i]); !forced.isEmpty()) {
      shape = nullptr;
      error = forced;
    }
    logClipAttempts(uid, shape);
    round.clipped.push_back(shape);
    round.errors << error;
    if (shape && round.sources[i] && !shape->occt().IsSame(round.sources[i]->occt())) {
      ++news;
      // Placements cut alike share their clip (mitcad#8164): meshed once.
      // One taken away whole has nothing to mesh.
      if (seen.insert(shape.get()).second) {
        freshShapes.push_back(shape);
        if (TopExp_Explorer(shape->occt(), TopAbs_FACE).More()) {
          fresh.push_back(shape->occt());
        } else {
          ++empty;
        }
      }
    }
  }
  timing.setDetail(QStringLiteral("%1 bodies, %2 new").arg(round.sources.size()).arg(news));
  timing.finish();
  if (stop.cancel_requested()) {
    return;
  }
  std::size_t meshed = 0;
  bool complete = false;
  const occ::handle<StopBreak> progress = new StopBreak(stop);
  try {
    meshed = io::mesh_all_in_place(fresh, viewMeshOptions(), progress->Start());
    complete = !stop.cancel_requested();
  } catch (const Standard_Failure&) {
    // The view meshes those left without a triangulation when it draws them.
  } catch (const std::exception&) {
  }
  // Meshed for the view to the end, as a job's bodies are (mitcad#4530):
  // the view draws the clips from these meshes and never runs the mesher
  // over them again on the UI thread, also not over a face the mesher
  // failed on or gave up on here.
  markMeshedForView(freshShapes, complete);
  qDebug().noquote() << QStringLiteral("%1 at %2 %3: %4 bodies, %5 new, %6 meshed in %7 ms")
                            .arg(what, QString::fromUtf8(compactJson(QJsonObject{{QStringLiteral("plane"), plane}})),
                                 threadOfWork())
                            .arg(round.sources.size())
                            .arg(news)
                            .arg(static_cast<qulonglong>(meshed + empty))
                            .arg(clock.elapsed());
  // The caps of each body cut, their area and hatch (mitcad#3086), from the
  // new shapes as they are now meshed: the view only draws them.
  gp_Pnt origin;
  gp_Dir normal;
  if (!round.withCaps || stop.cancel_requested() || !cutPlaneOf(plane, origin, normal)) {
    return;
  }
  QElapsedTimer capsClock;
  capsClock.start();
  const gp_Ax3 axes(origin, normal);
  round.caps.assign(round.sources.size(), nullptr);
  // Each body's caps on a core of its own (mitcad#3408), as its clip: each
  // task reads only its body's clip and kept copy, and writes its own slot.
  // A crash inside OCCT is the body's error (geometry::run_operation): no
  // caps, which the view then works out as it draws them.
  const std::size_t count = std::min({round.sources.size(), round.clipped.size(), round.placements.size()});
  OSD_Parallel::For(
      0, static_cast<int>(count),
      [&round, &inputs, &stop, &axes](int at) {
        const auto i = static_cast<std::size_t>(at);
        if (stop.cancel_requested() || !round.clipped[i] || !inputs[i]) {
          return;
        }
        try {
          geometry::run_operation("section caps", [&] {
            round.caps[i] = sectionCapsOf(round.clipped[i]->occt(), inputs[i]->occt(), round.placements[i], axes,
                                          round.hatchSpacing);
          });
        } catch (const Standard_Failure&) {
        } catch (const std::exception&) {
        } catch (...) {
        }
      },
      count < 2);
  if (stop.cancel_requested()) {
    return;
  }
  int capped = 0;
  for (const std::shared_ptr<const SectionCaps>& caps : round.caps) {
    capped += caps && !caps->faces.empty() ? 1 : 0;
  }
  qDebug().noquote() << QStringLiteral("Section round caps at %1 %2: %3 bodies with caps in %4 ms")
                            .arg(QString::fromUtf8(compactJson(QJsonObject{{QStringLiteral("plane"), plane}})),
                                 threadOfWork())
                            .arg(capped)
                            .arg(capsClock.elapsed());
}

// A preview round's clips into its cut, on the UI thread once it is done
// (mitcad#943): a body whose clip failed, or every body when the round
// failed, is drawn whole with its warning (mitcad#392).
template <class Round>
void fillPreviewSection(const Round& round, const QJsonValue& plane, const QString& error, PreviewSection& cut) {
  const bool clipped = error.isEmpty() && round.clipped.size() == round.sources.size();
  for (std::size_t i = 0; i < round.sources.size(); ++i) {
    const qsizetype at = static_cast<qsizetype>(i);
    const std::shared_ptr<geometry::Shape> shape = clipped ? round.clipped[i] : nullptr;
    cut.left.insert(round.keys.value(at), shape);
    if (!shape) {
      const QString why = clipped ? round.errors.value(at) : error.isEmpty() ? QStringLiteral("no clips") : error;
      qWarning().noquote() << QStringLiteral("Section: %1 shown whole: %2")
                                  .arg(round.uids.value(at), logname::text(why));
    }
  }
  cut.ready = true;
  qDebug().noquote() << QStringLiteral("Section preview ready at %1: %2 bodies from the section worker")
                            .arg(QString::fromUtf8(compactJson(QJsonObject{{QStringLiteral("plane"), plane}})))
                            .arg(round.sources.size());
}

} // namespace

std::shared_ptr<PreviewSection> MainWindow::sectionPreview(const std::vector<PreviewClipTarget>& targets,
                                                           QObject* context, std::function<void()> ready) {
  const QJsonValue plane = cutPlane();
  if (plane.isNull() || targets.empty() || m_sectionWorker == nullptr) {
    return nullptr; // whole
  }
  if (modelBusy()) {
    qWarning().noquote() << QStringLiteral("Section: the preview not clipped: the model computes");
    return nullptr;
  }
  auto cut = std::make_shared<PreviewSection>();
  cut->plane = plane;
  auto round = std::make_shared<SectionRound>();
  QJsonArray bodies;
  for (const PreviewClipTarget& target : targets) {
    // The shape the clip cuts, kept for the caps: the model's preview of
    // the body, or the body at the marker that the preview places anew.
    const std::shared_ptr<geometry::Shape> uncut =
        target.preview ? idleDocument().preview_body_shape(target.uid) : idleDocument().body_shape(target.uid);
    if (!uncut) {
      continue;
    }
    const QString uid = QString::fromStdString(target.uid);
    cut->keys.insert(target.key);
    cut->uncut.insert(target.key, uncut);
    round->keys << target.key;
    round->uids << uid;
    round->sources.push_back(uncut);
    bodies.append(previewClipTarget(uid, target.preview, target.placement));
  }
  if (round->sources.empty()) {
    cut->ready = true;
    return cut;
  }
  try {
    round->prepared.emplace(idleDocument().prepare_clips(
        rustStr(compactJson({{QStringLiteral("plane"), plane}, {QStringLiteral("bodies"), bodies}}))));
  } catch (const std::exception& e) {
    // Drawn whole, as a clip that failed.
    fillPreviewSection(*round, plane, errorText(e), *cut);
    return cut;
  }
  const QPointer<QObject> owner(context);
  m_sectionWorker->start(
      SectionWorker::Kind::Preview, QStringLiteral("preview"),
      [round, plane](const geometry::CancelSource& stop) {
        clipForView(*round, plane, stop, QStringLiteral("Section preview clips"));
      },
      [round, plane, cut, owner, ready = std::move(ready)](const QString& error) {
        fillPreviewSection(*round, plane, error, *cut);
        if (owner && ready) {
          ready();
        }
      });
  return cut;
}

bool MainWindow::startSectionRound() {
  if (m_sectionWorker == nullptr || m_section.isNull() || modelBusy() || cutPlane() != m_section) {
    return false; // whole, or cut at the sketch's plane (Hide Above Sketch): as before
  }
  // Timed from the plane's change until the view shows it (mitcad#3408);
  // a round that only catches up (a body changed or shown) is not.
  auto round = std::make_shared<SectionRound>();
  round->latency.since = m_sectionState.planeChanged;
  round->latency.waited = round->latency.mark();
  SectionTargets cut;
  std::vector<BodyDisplay> bodies;
  try {
    bodies = displayBodies(&cut);
  } catch (const std::exception&) {
    return false;
  }
  // The bodies the clips kept for this plane do not have.
  const bool samePlane = m_sectionState.plane == cut.plane;
  round->withCaps = true;
  round->hatchSpacing = sectionHatchSpacingOf(bodies);
  QJsonArray targets;
  for (std::size_t i = 0; i < cut.which.size(); ++i) {
    const BodyDisplay& body = bodies[cut.which[i]];
    const QString key = cut.keys.value(static_cast<qsizetype>(i));
    if (samePlane) {
      const auto found = m_sectionState.clips.constFind(key);
      if (found != m_sectionState.clips.cend() && found->source == body.shape) {
        continue;
      }
    }
    round->keys << key;
    round->uids << QString::fromStdString(body.uid);
    round->sources.push_back(body.shape);
    round->placements.push_back(body.placement);
    targets.append(cut.targets.at(static_cast<qsizetype>(i)));
  }
  if (round->sources.empty()) {
    return false; // the kept clips show it at once
  }
  try {
    round->prepared.emplace(idleDocument().prepare_clips(
        rustStr(compactJson({{QStringLiteral("plane"), cut.plane}, {QStringLiteral("bodies"), targets}}))));
  } catch (const std::exception& e) {
    // Not clipped on the UI thread either (mitcad#3086): the bodies are
    // shown whole with the error, as clips that failed.
    qWarning().noquote() << QStringLiteral("Section: not clipped off the UI thread: %1")
                                .arg(logname::text(errorText(e)));
    keepFailedClips(*round, cut.plane, errorText(e));
    showBodies();
    return false;
  }
  const QJsonValue plane = cut.plane;
  round->latency.prepared = round->latency.mark();
  m_sectionState.roundPlane = plane; // mitcad#3662
  const SectionWorker::Stopped stopped = m_sectionWorker->start(
      SectionWorker::Kind::View, QStringLiteral("view"),
      [round, plane](const geometry::CancelSource& stop) {
        clipForView(*round, plane, stop, QStringLiteral("Section clips"));
      },
      [this, round, plane](const QString& error) { showSectionRound(round, plane, error); });
  // A measurement of this plane that the round stopped or replaced is
  // posted again behind it (mitcad#3408); one of an older plane waits for
  // the panel's newer request, which replaces it.
  std::optional<SectionMeasurement>& waiting = m_sectionState.measurement;
  if (stopped.measure && waiting && waiting->posted) {
    waiting->posted = false;
  }
  if (waiting && !waiting->posted && waiting->query.value(QStringLiteral("plane")) == plane) {
    measureIfWaiting();
  }
  return true;
}

void MainWindow::keepFailedClips(const SectionRound& round, const QJsonValue& plane, const QString& error) {
  SectionState& kept = m_sectionState;
  if (kept.plane != plane) {
    kept.clips.clear();
    kept.plane = plane;
    kept.fromRounds = true;
  }
  for (std::size_t i = 0; i < round.sources.size(); ++i) {
    kept.clips.insert(round.keys.value(static_cast<qsizetype>(i)),
                      SectionClip{round.sources[i], nullptr, error, nullptr});
  }
}

bool MainWindow::holdSectionFrame(const QJsonValue& plane, std::function<void()> show) {
  SectionState& state = m_sectionState;
  if (m_section.isNull() || cutPlane() != m_section || m_sectionWorker == nullptr) {
    return false; // shown another way since
  }
  // Not once the drag has ended (mitcad#4530): the frame would be replaced
  // by the final plane's round at once, and drawing it held the UI thread
  // with the bodies' clips, caps and hatch of three planes in memory (the
  // shown frame's, this one's and the final round's). Its result goes now;
  // the view keeps the frame it shows until the final plane's round lands.
  // The drag ends when the handle is let go (endSectionDrag, mitcad#5028),
  // not when the panel's answer for the plane dragged to comes: a round
  // landing in between is not drawn either. A model job that runs then
  // holds the final plane's round back until the model is idle, not this
  // frame.
  if (plane != m_section) {
    if (state.following) {
      return false; // the drag's frame
    }
    qDebug().noquote() << QStringLiteral("Section round view at %1 not drawn: the drag ended at a newer plane")
                              .arg(planeText(plane));
    if (state.plane != m_section && !m_sectionWorker->busyWith(SectionWorker::Kind::View)) {
      if (modelBusy()) {
        m_documentSession->whenIdle(this, [this] { cutDraggedToPlane(); });
      } else if (!startSectionRound()) {
        showBodies(); // nothing to clip at the section's plane
      }
    }
    return true;
  }
  // The section's plane, before the panel's answer for the plane the handle
  // was let go at (mitcad#7137): whether the drag passed this one too, only
  // that answer tells. The view keeps what it shows until then.
  if (!state.dragEnded) {
    return false;
  }
  qDebug().noquote() << QStringLiteral("Section round view at %1 waits for the panel's answer: the drag ended")
                            .arg(planeText(plane));
  state.held = HeldSectionFrame{plane, std::move(show)};
  return true;
}

void MainWindow::settleHeldSectionFrame(const QJsonValue& answered) {
  const std::optional<HeldSectionFrame> held = std::exchange(m_sectionState.held, std::nullopt);
  if (!held) {
    return;
  }
  if (answered == held->plane && answered == m_section) {
    held->show();
  } else if (!answered.isNull()) {
    qDebug().noquote() << QStringLiteral("Section round view at %1 not drawn: the drag ended at a newer plane")
                              .arg(planeText(held->plane));
  }
}

void MainWindow::drawSectionFrame(const QJsonValue& plane, const std::function<void()>& draw) {
  // A model job that does not stop the round (mitcad#3086) may still run:
  // the bodies are shown from the kept clips once it is done. A body it
  // changed has another shape than the clip's and gets a round of its own.
  // The handle may be let go meanwhile (mitcad#7137): asked again then.
  const auto again = [this, plane, draw] { drawSectionFrame(plane, draw); };
  if (modelBusy()) {
    m_documentSession->whenIdle(this, again);
    return;
  }
  if (!holdSectionFrame(plane, again)) {
    draw();
  }
}

bool MainWindow::sectionLate() const {
  return m_sectionWorker != nullptr && !m_section.isNull() && cutPlane() == m_section &&
         m_sectionState.plane != m_section &&
         (m_sectionWorker->busyWith(SectionWorker::Kind::View) || m_sectionState.held);
}

void MainWindow::followSectionStandIn() {
  SectionState& state = m_sectionState;
  if (!state.standIn) {
    awaitSectionStandIn();
    return;
  }
  if (sectionLate()) {
    moveSectionStandIn();
    return;
  }
  if (state.plane != m_section) {
    return; // no round now: whoever starts one or shows the bodies goes on
  }
  // Back at the plane of the kept clips: they show it at once.
  if (modelBusy()) {
    m_documentSession->whenIdle(this, [this] { followSectionStandIn(); });
    return;
  }
  state.standIn = false;
  state.standInWhole = false;
  showBodies();
}

void MainWindow::awaitSectionStandIn() {
  SectionState& state = m_sectionState;
  if (state.standIn || state.standInAsked || !sectionLate()) {
    return;
  }
  const qint64 left = sectionStandInDelay(state.following) - (state.late.isValid() ? state.late.elapsed() : 0);
  if (left <= 0) {
    moveSectionStandIn();
    return;
  }
  state.standInAsked = true;
  QTimer::singleShot(static_cast<int>(left), this, [this] {
    m_sectionState.standInAsked = false;
    awaitSectionStandIn();
  });
}

void MainWindow::moveSectionStandIn() {
  // Not where the view shows the bodies in other places than the section
  // cuts them.
  if (explodeDisplayed() || !m_motionPose.isEmpty()) {
    return;
  }
  SectionState& state = m_sectionState;
  const bool overClips = state.fromRounds && !state.clips.isEmpty() && !state.standInWhole;
  if (overClips && !planeKeepsWithin(m_section, state.plane)) {
    if (modelBusy()) {
      return; // the bodies cannot be shown now: the last cut stays
    }
    state.standIn = true;
    state.standInWhole = true;
    showBodies(); // whole (useClips), then clipped by showSectionStandIn
    return;
  }
  state.standIn = true;
  showSectionStandIn();
}

void MainWindow::showSectionStandIn() {
  SectionState& state = m_sectionState;
  if (!state.standIn) {
    return;
  }
  gp_Pnt origin;
  gp_Dir normal;
  if (!sectionLate() || !cutPlaneOf(m_section, origin, normal)) {
    state.standIn = false;
    state.standInWhole = false;
    m_viewer->setSectionStandIn(std::nullopt);
    return;
  }
  // The section keeps what lies against its normal.
  m_viewer->setSectionStandIn(gp_Pln(origin, normal.Reversed()));
  // For the UI tests: since the plane changed, and what is clipped.
  qDebug().noquote() << QStringLiteral("Section stand-in at %1: shown in %2 ms, over %3")
                            .arg(planeText(m_section))
                            .arg(state.planeChanged.isValid() ? state.planeChanged.elapsed() : state.late.elapsed())
                            .arg(state.standInWhole || !state.fromRounds || state.clips.isEmpty()
                                     ? QStringLiteral("the bodies whole")
                                     : QStringLiteral("the last cut"));
}

void MainWindow::showSectionRound(const std::shared_ptr<const SectionRound>& landed, const QJsonValue& plane,
                                  const QString& error) {
  if (m_section.isNull() || cutPlane() != m_section) {
    return; // shown another way since (whole, or the sketch's plane)
  }
  // A plane a drag of the panel's handle has moved on from (mitcad#3662):
  // its round was left to land so that the drag shows a completed frame;
  // the newest plane is cut next. Never shown over the clips of the plane
  // the section has now (a drag back to the plane last shown): the view
  // shows them already.
  const bool passed = plane != m_section;
  if (passed && m_sectionState.plane == m_section) {
    catchUpSection();
    measureIfWaiting();
    return;
  }
  // Nor over the stand-in that follows the drag (mitcad#8164): it shows the
  // newest plane already, and each frame of an older one between would jump
  // back. The newest plane's round lands where the handle rests.
  if (passed && m_sectionState.standIn && m_sectionState.following) {
    qDebug().noquote() << QStringLiteral("Section round view at %1 not drawn: the stand-in follows the drag")
                              .arg(planeText(plane));
    cutDraggedToPlane();
    return;
  }
  // Nor once the drag has ended, or before the panel's answer for the plane
  // it ended at.
  if (holdSectionFrame(plane, [this, landed, plane, error] { showSectionRound(landed, plane, error); })) {
    return;
  }
  const SectionRound& round = *landed;
  const qint64 landedAt = round.latency.mark();
  if (!error.isEmpty() || round.clipped.size() != round.sources.size()) {
    const QString why = error.isEmpty() ? QStringLiteral("no clips") : error;
    qWarning().noquote() << QStringLiteral("Section: not clipped off the UI thread: %1").arg(logname::text(why));
    // Shown whole with the error, as clips that failed: not clipped on the
    // UI thread instead (mitcad#3086).
    keepFailedClips(round, plane, why);
  } else {
    SectionState& kept = m_sectionState;
    if (kept.plane != plane) {
      kept.clips.clear();
      kept.plane = plane;
      kept.fromRounds = true;
    }
    for (std::size_t i = 0; i < round.sources.size(); ++i) {
      const qsizetype at = static_cast<qsizetype>(i);
      kept.clips.insert(round.keys.value(at),
                        SectionClip{round.sources[i], round.clipped[i], round.errors.value(at),
                                    i < round.caps.size() ? round.caps[i] : nullptr});
      if (!round.clipped[i]) {
        // Shown whole; a crash inside OCCT is its error (mitcad#392).
        qWarning().noquote() << QStringLiteral("Section: %1 shown whole: %2")
                                    .arg(round.uids.value(at), round.errors.value(at));
      }
    }
    qDebug().noquote() << QStringLiteral("Section view ready at %1: %2 bodies from the section worker")
                              .arg(QString::fromUtf8(compactJson(QJsonObject{{QStringLiteral("plane"), plane}})))
                              .arg(round.sources.size());
  }
  // The time from the plane's change to the view's update, by stage
  // (mitcad#3408), once per change of the plane; a drag's frame of a plane
  // it has moved on from with the time since its frame before
  // (mitcad#3662).
  const LatencyMarks marks = round.latency;
  const auto shown = [this, marks, landedAt, plane, passed] {
    if (m_sectionState.following || passed) {
      const qint64 apart = m_sectionState.lastFrame.isValid() ? m_sectionState.lastFrame.elapsed() : -1;
      m_sectionState.lastFrame.start();
      if (passed && marks.since.isValid()) {
        qDebug().noquote() << dragFrameLatency(plane, marks, landedAt, marks.mark(), apart);
        return;
      }
    }
    if (marks.since.isValid() && m_sectionState.planeChanged.isValid() && marks.since == m_sectionState.planeChanged &&
        plane == m_section) {
      m_sectionState.planeChanged.invalidate();
      qDebug().noquote() << viewLatency(plane, marks, landedAt, marks.mark());
    }
  };
  // From the kept clips, then the measurement. After a plane a drag has
  // moved on from, the newest plane's round first (mitcad#3662): the worker
  // clips it while this frame is drawn; one that cannot start (nothing to
  // clip) leaves it to the bodies shown.
  const auto draw = [this, shown, passed, plane] {
    if (passed && m_sectionWorker != nullptr && !m_sectionWorker->busyWith(SectionWorker::Kind::View)) {
      startSectionRound();
    }
    // The faces the view had to mesh itself, on the UI thread, while it drew
    // the round's bodies and caps: none, as the round meshed them
    // (mitcad#4530; for the UI tests and a session's log).
    const std::size_t meshedBefore = io::presentation_faces_meshed();
    m_sectionState.standIn = false; // the cut itself now (mitcad#8164)
    m_sectionState.standInWhole = false;
    showBodies();
    qDebug().noquote() << QStringLiteral("Section round view drawn at %1: %2 faces meshed on the UI thread")
                              .arg(planeText(plane))
                              .arg(static_cast<qulonglong>(io::presentation_faces_meshed() - meshedBefore));
    shown();
    if (sectionLate()) {
      m_sectionState.late.start(); // from this frame on
      awaitSectionStandIn();
    }
  };
  drawSectionFrame(plane, draw);
}

void MainWindow::cutDraggedToPlane() {
  // Once the model is idle after a drag's passed round was not drawn
  // (mitcad#5028): the plane the section has now, unless a round of it runs
  // or waits already (the panel's answer for the plane dragged to started
  // one) or has landed and waits for that answer (mitcad#7137), the panel
  // closed, or the view shows that plane's clips.
  if (m_sectionWorker == nullptr || m_section.isNull() || cutPlane() != m_section ||
      m_sectionWorker->busyWith(SectionWorker::Kind::View) || m_sectionState.held ||
      m_sectionState.plane == m_section) {
    return;
  }
  if (modelBusy()) {
    m_documentSession->whenIdle(this, [this] { cutDraggedToPlane(); });
    return;
  }
  if (!startSectionRound()) {
    showBodies();
  }
}

void MainWindow::endSectionDrag() {
  // The handle let go (mitcad#5028): from here a round of a plane the drag
  // passed is not drawn (holdSectionFrame), and the panel's answer for the
  // plane dragged to, which comes after its own round of the model, is
  // shown as where the drag ended (showSection). Also when the drag was
  // over before its first answer (mitcad#7137): the round that runs is then
  // of the plane it began at.
  m_sectionState.following = false;
  m_sectionState.dragEnded = !m_section.isNull();
}

void MainWindow::keepDraggedSection() {
  // No plane came for where the handle was let go (mitcad#7137): the section
  // ends at the plane it has, from the round held for the answer, the one
  // that still runs, or one of its own.
  m_sectionState.following = false;
  m_sectionState.dragEnded = false;
  if (m_sectionState.held) {
    settleHeldSectionFrame(m_section);
  } else {
    cutDraggedToPlane();
  }
}

void MainWindow::catchUpSection() {
  SectionState& state = m_sectionState;
  if (state.scheduled || !state.pending || m_sectionWorker == nullptr || m_section.isNull() ||
      cutPlane() != m_section) {
    return; // asked for already, or nothing missing
  }
  if (m_sectionWorker->busyWith(SectionWorker::Kind::View) || state.held) {
    return; // the round that runs, waits or is held shows the bodies when it is drawn, and asks again
  }
  if (modelBusy()) {
    state.scheduled = true;
    m_documentSession->whenIdle(this, [this] {
      m_sectionState.scheduled = false;
      catchUpSection();
    });
    return;
  }
  if (startSectionRound() && sectionLate()) {
    state.late.start(); // a section shown again, or opened with the design
    followSectionStandIn();
  }
}

QString MainWindow::shownSectionName() const {
  if (cutPlane() != m_section) {
    return tr("Above Sketch"); // the palette's box, cleared: the sketch's plane
  }
  if (m_session && m_session->def().inspect) {
    // The Section Analysis panel's own section: the analysis it edits.
    const QString edited = m_session->analysisName();
    return edited.isEmpty() ? m_session->def().name : edited;
  }
  const QString kept = m_snapshot.shownAnalysis().value(QStringLiteral("name")).toString();
  return kept.isEmpty() ? tr("Section Analysis") : kept;
}

void MainWindow::reportSectionClips() {
  const QJsonValue plane = cutPlane();
  const SectionOutcome& outcome = m_sectionState.outcome;
  // What displayBodies found at the plane shown now; an older plane's is
  // not this section's.
  const bool current = !plane.isNull() && outcome.plane == plane;
  QString key;
  QString warning;
  QStringList history; // each body's error, for the message history
  QStringList errors;  // the same, for the analysis row's tooltip
  if (current && !outcome.failed.isEmpty()) {
    const QString section = shownSectionName();
    QStringList names;
    for (qsizetype i = 0; i < outcome.failed.size(); ++i) {
      const QString uid = outcome.failed.at(i);
      const QString name = m_snapshot.bodies.value(uid).name.isEmpty() ? uid : m_snapshot.bodies.value(uid).name;
      names << name;
      history << tr("%1: %2 shown whole: %3").arg(section, name, outcome.errors.value(i));
      errors << tr("%1: %2").arg(name, outcome.errors.value(i));
    }
    // At the sketch's plane the bodies are cut because Above Sketch is
    // cleared: the warning says so (mitcad#6421).
    const bool atSketch = plane != m_section;
    if (names.size() == 1) {
      warning = atSketch ? tr("%1 could not be cut at the sketch plane with Above Sketch cleared; "
                              "it is shown whole.")
                               .arg(names.first())
                         : tr("%1 could not cut %2; it is shown whole.").arg(section, names.first());
    } else {
      // The count and the first few names.
      constexpr qsizetype kNamed = 3;
      QString listed = names.mid(0, kNamed).join(QStringLiteral(", "));
      if (names.size() > kNamed) {
        listed += QStringLiteral(", …");
      }
      if (atSketch) {
        warning = tr("%1 bodies (%2) could not be cut at the sketch plane with Above Sketch cleared; "
                     "they are shown whole.")
                      .arg(names.size())
                      .arg(listed);
      } else {
        warning =
            tr("%1 could not cut %2 bodies (%3); they are shown whole.").arg(section).arg(names.size()).arg(listed);
      }
    }
    key = QStringList{section, outcome.failed.join(QLatin1Char(',')), outcome.errors.join(QLatin1Char('\n'))}.join(
        QLatin1Char('\n'));
  }

  // The kept analysis' row in the Analysis folder: the warning with each
  // body's error, or that its plane cuts no shown body. Not while a panel
  // shows its own section or the sketch's plane cuts the bodies.
  QHash<QString, BrowserPanel::AnalysisNote> notes;
  const QString kept = m_snapshot.shownAnalysis().value(QStringLiteral("name")).toString();
  const bool keptShown = current && !kept.isEmpty() && sectionShown() && plane == m_section &&
                         !(m_session && m_session->def().inspect);
  if (keptShown && !warning.isEmpty()) {
    notes.insert(kept, {true, warning + QLatin1Char('\n') + errors.join(QLatin1Char('\n'))});
  } else if (keptShown && outcome.cut == 0 && outcome.kept + outcome.removed > 0) {
    // A sliver cut is a cut: only a plane past every body is told.
    notes.insert(kept, {false, tr("The plane does not cut any shown body.")});
  }
  if (m_controller != nullptr && m_controller->browser() != nullptr) {
    m_controller->browser()->setAnalysisNotes(notes);
  }

  // The warning, once per section and set of failed bodies: not again for
  // every redraw.
  if (key == m_sectionReport.key) {
    return;
  }
  const QString previous = m_sectionReport.text;
  m_sectionReport = SectionReport{key, warning};
  if (!previous.isEmpty()) {
    // Hidden, or it cuts them again: the warning goes from the band and
    // the status line; the history keeps it.
    if (m_messages != nullptr) {
      m_messages->withdraw(previous);
    }
    if (m_statusLabel != nullptr && m_statusLabel->text() == previous) {
      showStatus(QString(), NoticeLevel::Hint);
    }
    qDebug().noquote() << QStringLiteral("Section clip warning cleared: %1").arg(previous);
  }
  if (warning.isEmpty()) {
    return;
  }
  qDebug().noquote() << QStringLiteral("Section clip warning: %1").arg(logname::text(warning));
  if (m_messages != nullptr) {
    // The errors in the history first; the warning then shows in full.
    for (const QString& line : history) {
      m_messages->post(line, NoticeLevel::Information);
    }
  }
  showStatus(warning, NoticeLevel::Warning);
}

void MainWindow::measureLater(const QJsonObject& query, QObject* context, Measured done) {
  SectionState& state = m_sectionState;
  SectionMeasurement measurement;
  measurement.id = ++state.measurements;
  measurement.query = query;
  measurement.context = context;
  measurement.done = std::move(done);
  measurement.asked.start(); // for its latency line (mitcad#3408)
  // One posted for an older request is stopped by this one's round.
  state.measurement = std::move(measurement);
  measureIfWaiting();
}

void MainWindow::measureIfWaiting() {
  std::optional<SectionMeasurement>& waiting = m_sectionState.measurement;
  if (!waiting || waiting->posted || m_sectionWorker == nullptr) {
    return;
  }
  if (!waiting->context || m_section.isNull()) {
    waiting.reset(); // its panel is gone, or the section it measures
    return;
  }
  if (m_sectionState.dragEnded) {
    return; // the panel's answer for the plane let go at asks for its own (mitcad#7137)
  }
  // Behind the View round that runs or waits (mitcad#3408): the worker
  // measures as soon as the clips are made, while the view draws them, and
  // the numbers still come after the view's update. Without one, clips
  // still missing wait for the round that brings them (catchUpSection),
  // and the view's update asks again (showBodies).
  if (!m_sectionWorker->busyWith(SectionWorker::Kind::View) && m_sectionState.pending) {
    return;
  }
  // Not behind the View round of a plane a drag has moved on from, nor
  // behind any while the drag goes on (mitcad#3662): a measurement there
  // would hold back the newest plane's round on the worker. Asked again
  // when the view has caught up (showBodies).
  if (m_sectionWorker->busyWith(SectionWorker::Kind::View) &&
      (m_sectionState.following || m_sectionState.roundPlane != m_section)) {
    return;
  }
  if (modelBusy()) {
    m_documentSession->whenIdle(this, [this] { measureIfWaiting(); });
    return;
  }
  auto round = std::make_shared<MeasureRound>();
  round->latency.since = waiting->asked;
  round->latency.waited = round->latency.mark();
  try {
    round->prepared.emplace(idleDocument().prepare_query(rustStr(compactJson(waiting->query))));
  } catch (const std::exception& e) {
    const SectionMeasurement failed = std::move(*waiting);
    waiting.reset();
    if (failed.context) {
      failed.done(QJsonObject(), errorText(e));
    }
    return;
  }
  waiting->posted = true;
  waiting->revision = documentRevision();
  const quint64 id = waiting->id;
  const QJsonValue plane = waiting->query.value(QStringLiteral("plane"));
  round->latency.prepared = round->latency.mark();
  m_sectionWorker->start(
      SectionWorker::Kind::Measure, QStringLiteral("measure"),
      [round](const geometry::CancelSource&) {
        round->latency.started = round->latency.mark();
        const WorkEnd end{&round->latency};
        try {
          const rust::String answer = (*round->prepared)->run();
          round->answer = QByteArray(answer.data(), static_cast<qsizetype>(answer.size()));
        } catch (const std::exception& e) {
          round->error = errorText(e);
        }
        round->prepared.reset();
        qDebug().noquote() << QStringLiteral("Section measured %1").arg(threadOfWork());
      },
      [this, round, id, plane](const QString& error) {
        // A model job does not stop the round (mitcad#3086): its answer is
        // given once the job is done, or measured again when the job
        // changed the design.
        const auto answer = [this, round, id, plane, error] {
          std::optional<SectionMeasurement>& current = m_sectionState.measurement;
          if (!current || current->id != id) {
            return; // a newer request
          }
          if (current->revision != documentRevision()) {
            current->posted = false;
            measureIfWaiting();
            return;
          }
          const SectionMeasurement measured = std::move(*current);
          current.reset();
          if (!measured.context) {
            return;
          }
          const QString failure = error.isEmpty() ? round->error : error;
          // The time from the panel's request to its numbers (mitcad#3408).
          qDebug().noquote() << measureLatency(plane, round->latency, round->latency.mark());
          measured.done(failure.isEmpty() ? QJsonDocument::fromJson(round->answer).object() : QJsonObject(),
                        failure);
        };
        if (modelBusy()) {
          m_documentSession->whenIdle(this, answer);
          return;
        }
        answer();
      });
}

} // namespace mitcad
