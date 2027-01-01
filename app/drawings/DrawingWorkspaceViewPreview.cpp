// SPDX-License-Identifier: MIT
// A new view's preview while it is placed (mitcad#5931, app/COMMANDS.md
// "Previews of views being placed"; DrawingWorkspace.hpp,
// viewPreviewMoved): the command a click at the pointer would run asked of
// the model's `drawing_view_preview` once for each key, from the projection
// cache first, then in a job of its own once the pointer has rested a
// moment; the answers kept for the tool and moved with the pointer by the
// sheet (ViewPlacingPreview.hpp).
#include "DrawingWorkspace.hpp"

#include <cmath>
#include <exception>
#include <optional>

#include <QDebug>
#include <QJsonDocument>
#include <QJsonObject>

#include "../browser/DocumentHost.hpp"
#include "../mcp/LogNames.hpp"
#include "DrawingSheetView.hpp"

namespace mitcad::drawings {

namespace {

// How long the pointer rests before a preview the projection cache does not
// hold is asked of the model in a job.
constexpr int kViewPreviewRestMs = 250;
// How many answers a tool keeps (a projected view's sides, a few scales).
constexpr int kViewPreviewsKept = 16;

bool previewsViews(const QString& tool) {
  return tool == QStringLiteral("drawing.base_view") || tool == QStringLiteral("drawing.flat_pattern_view") ||
         tool == QStringLiteral("drawing.projected_view") || tool == QStringLiteral("drawing.auxiliary_view") ||
         tool == QStringLiteral("drawing.section_view") || tool == QStringLiteral("drawing.detail_view");
}

// The job's name (DocumentHost::queryInJob).
QString viewPreviewJob() { return QStringLiteral("drawing view preview"); }

QString compact(const QJsonObject& object) {
  return QString::fromUtf8(QJsonDocument(object).toJson(QJsonDocument::Compact));
}

} // namespace

QJsonObject DrawingWorkspace::viewPreviewCommand(ToolPicks picks) const {
  if (m_tool == nullptr || m_tool->command == nullptr || !previewsViews(m_tool->id)) {
    return {};
  }
  const QHash<QString, QString> options = toolOptions();
  // Along the 3D view's Current View or a named view: its camera, as the
  // click takes it (picked); none, nothing to preview.
  if (m_tool->id == QStringLiteral("drawing.base_view")) {
    const QString direction = optionValue(*m_tool, options, QStringLiteral("direction"));
    if (direction == QStringLiteral("current")) {
      picks.camera = m_camera ? m_camera() : QJsonObject();
    } else if (const QString name = namedViewOf(direction); !name.isEmpty()) {
      picks.camera = namedViewCamera(namedViews(), name);
    }
  }
  QJsonObject command = toolCommand(*m_tool, picks, options);
  // Only a view added (Section View's Local Section edits its view).
  if (command.value(QStringLiteral("cmd")).toString() != QStringLiteral("add_drawing_view") ||
      !command.contains(QStringLiteral("at"))) {
    return {};
  }
  return command;
}

QString DrawingWorkspace::viewPreviewKey(const QJsonObject& command, const ToolPicks& picks) const {
  QJsonObject key = command;
  key.remove(QStringLiteral("at"));
  key.remove(QStringLiteral("on_grid"));
  QString variant;
  const QPointF at = picks.points.isEmpty() ? QPointF() : picks.points.last();
  const QString type = command.value(QStringLiteral("type")).toString();
  if (type == QStringLiteral("projected")) {
    // Its side of its parent comes from where it is placed.
    if (const std::optional<QPointF> middle = m_sheetView->viewMiddle(picks.view)) {
      variant = projectedSideTowards(*middle, at);
    }
  } else if (type == QStringLiteral("auxiliary")) {
    // It looks from the side of its edge where it is placed.
    const QLineF edge = m_sheetView->auxiliaryEdge();
    variant = QString::number(sideOfEdge(edge.p1(), edge.p2(), at));
  }
  // Its lines as fine as the zoom's step shows them.
  const double ppm = m_sheetView->pixelsPerMillimetre();
  const long step = ppm > 0.0 ? std::lround(std::log2(ppm)) : 0;
  return QStringLiteral("%1|%2|%3").arg(compact(key), variant).arg(step);
}

void DrawingWorkspace::viewPreviewMoved() {
  if (m_tool == nullptr || !previewsViews(m_tool->id) || !isOpen() || m_modelShown) {
    return;
  }
  if (!m_viewPreviewsOn) {
    // Off: the sheet's quick boxes only, nothing asked.
    m_sheetView->setViewPlacingPreview(std::nullopt);
    return;
  }
  const std::optional<ToolPicks> picks = m_sheetView->placingViewPicks();
  if (!picks) {
    return; // nothing a click would place; the preview comes back with it
  }
  const QJsonObject command = viewPreviewCommand(*picks);
  if (command.isEmpty()) {
    m_sheetView->setViewPlacingPreview(std::nullopt);
    return;
  }
  const QString key = viewPreviewKey(command, *picks);
  if (key == m_viewPreviewWanted) {
    // The same view: the sheet moves it. Picks reset meanwhile (Esc, the
    // line drawn again) dropped the sheet's copy.
    if (!m_sheetView->hasViewPlacingPreview()) {
      const auto it = m_viewPreviews.constFind(key);
      if (it != m_viewPreviews.cend() && it->preview) {
        m_sheetView->setViewPlacingPreview(it->preview);
      }
    }
    return;
  }
  m_viewPreviewWanted = key;
  QJsonObject query{{QStringLiteral("query"), QStringLiteral("drawing_view_preview")},
                    {QStringLiteral("command"), command}};
  QJsonObject asked = command;
  // Its place on the grid as the click's (the sheet leaves the grid out
  // while Shift or Alt is held).
  if (m_snapGrid) {
    asked.insert(QStringLiteral("on_grid"), true);
  }
  query.insert(QStringLiteral("command"), asked);
  const double ppm = m_sheetView->pixelsPerMillimetre();
  if (ppm > 0.0) {
    query.insert(QStringLiteral("pixel"), 1.0 / ppm);
  }
  m_viewPreviewQuery = query;
  const auto it = m_viewPreviews.constFind(key);
  if (it != m_viewPreviews.cend()) {
    m_sheetView->setViewPlacingPreview(it->preview);
    return;
  }
  // The quick box meanwhile.
  m_sheetView->setViewPlacingPreview(std::nullopt);
  // From the projection cache at once, unless a job computes the model
  // (a read now would make it give way).
  if (!m_host.modelBusy()) {
    QJsonObject cached = query;
    cached.insert(QStringLiteral("cached"), true);
    QJsonObject answer;
    QString error;
    try {
      answer = readModel().queryObject(cached);
    } catch (const std::exception& e) {
      error = QString::fromUtf8(e.what());
    }
    if (!error.isEmpty() || !answer.value(QStringLiteral("uncached")).toBool()) {
      viewPreviewDone(m_viewPreviewGeneration, key, answer, error, QStringLiteral("from the cache"));
      return;
    }
  }
  qDebug().noquote() << QStringLiteral("Drawing view preview waits for a job");
  m_viewPreviewTimer->start(kViewPreviewRestMs);
}

void DrawingWorkspace::startViewPreviewJob(int generation) {
  if (generation != m_viewPreviewGeneration || !isOpen() || m_viewPreviewWanted.isEmpty() ||
      m_viewPreviews.contains(m_viewPreviewWanted)) {
    return;
  }
  if (m_viewPreviewRunning) {
    // The job running is another view's, which the pointer has left, or a
    // tool's before: stopped, it asks for what is wanted when it ends
    // (mitcad#8169).
    if (m_viewPreviewRunningKey != m_viewPreviewWanted) {
      stopViewPreviewJob();
    }
    return;
  }
  if (m_host.modelBusy()) {
    m_host.whenIdle(this, [this, generation] { startViewPreviewJob(generation); });
    return;
  }
  const QString key = m_viewPreviewWanted;
  m_viewPreviewRunning = true;
  m_viewPreviewRunningKey = key;
  m_viewPreviewClock.start();
  const bool started = m_host.queryInJob(
      viewPreviewJob(), m_viewPreviewQuery, this,
      [this, generation, key](const QJsonObject& answer, bool cancelled, const QString& error) {
        m_viewPreviewRunning = false;
        m_viewPreviewRunningKey.clear();
        if (cancelled) {
          qDebug().noquote() << QStringLiteral("Drawing view preview stopped after %1 ms")
                                    .arg(m_viewPreviewClock.elapsed());
        } else {
          viewPreviewDone(generation, key, answer, error,
                          QStringLiteral("in %1 ms in a job").arg(m_viewPreviewClock.elapsed()));
        }
        // What is wanted now and has no answer, asked once the pointer rests:
        // the same view where the job gave way to the window's work, or
        // another, also of a tool chosen since. Nothing after Esc or with the
        // drawing closed (dropViewPreviews).
        if (isOpen() && !m_viewPreviewWanted.isEmpty() && !m_viewPreviews.contains(m_viewPreviewWanted)) {
          m_viewPreviewTimer->start(kViewPreviewRestMs);
        }
      });
  if (started) {
    return;
  }
  // A host without jobs: asked here.
  m_viewPreviewRunning = false;
  m_viewPreviewRunningKey.clear();
  QJsonObject answer;
  QString error;
  try {
    answer = readModel().queryObject(m_viewPreviewQuery);
  } catch (const std::exception& e) {
    error = QString::fromUtf8(e.what());
  }
  viewPreviewDone(generation, key, answer, error, QStringLiteral("in %1 ms").arg(m_viewPreviewClock.elapsed()));
}

void DrawingWorkspace::viewPreviewDone(int generation, const QString& key, const QJsonObject& answer,
                                       const QString& error, const QString& from) {
  if (generation != m_viewPreviewGeneration || !isOpen()) {
    return; // of a model or a tool before
  }
  ViewPreviewEntry entry;
  if (!error.isEmpty()) {
    entry.error = error;
  } else {
    entry.preview = ViewPlacingPreview::fromAnswer(answer);
    if (!entry.preview) {
      entry.error = QStringLiteral("no place in the answer");
    }
  }
  if (m_viewPreviews.size() >= kViewPreviewsKept) {
    m_viewPreviews.clear();
  }
  m_viewPreviews.insert(key, entry);
  if (key != m_viewPreviewWanted) {
    return; // kept for when it is wanted again
  }
  if (entry.preview) {
    int projected = 0;
    for (const QJsonValue& note : answer.value(QStringLiteral("projections")).toArray()) {
      if (!note.toObject().value(QStringLiteral("cached")).toBool()) {
        ++projected;
      }
    }
    qDebug().noquote() << QStringLiteral("Drawing view preview: %1, %2, %3 projected")
                              .arg(entry.preview->describe(), from)
                              .arg(projected);
  } else {
    qDebug().noquote() << QStringLiteral("Drawing view preview not shown: %1").arg(logname::text(entry.error));
  }
  m_sheetView->setViewPlacingPreview(entry.preview);
}

void DrawingWorkspace::stopViewPreviewJob() {
  if (m_viewPreviewRunning) {
    m_host.stopQueryInJob(viewPreviewJob(), this);
  }
}

void DrawingWorkspace::dropViewPreviews() {
  // The projection too, not its answer alone (mitcad#8169).
  stopViewPreviewJob();
  ++m_viewPreviewGeneration;
  m_viewPreviews.clear();
  m_viewPreviewWanted.clear();
  m_viewPreviewQuery = QJsonObject();
  if (m_viewPreviewTimer != nullptr) {
    m_viewPreviewTimer->stop();
  }
  if (m_sheetView != nullptr) {
    m_sheetView->setViewPlacingPreview(std::nullopt);
  }
}

} // namespace mitcad::drawings
