// SPDX-License-Identifier: MIT
// The browser's hover (mitcad#1022; app/COMMANDS.md, "Browser"): the
// pointer over a body's, a component's or an occurrence's row highlights
// that body, or all the bodies of the occurrence and of those in it, in the
// view, over the scene, the parts other bodies hide shown through them. It
// identifies the parts of a large assembly from its rows. The selection,
// visibility and camera stay as they are; the highlight goes when the
// pointer leaves the row or the browser.
//
// A hover must stay cheap on a large assembly, so that moving the pointer
// down the rows quickly stays smooth: nothing is meshed and no presentation
// is computed. The view shows each body's presentation as it draws it now
// again through shadows of it (OcctViewer::setBrowserHover). Each change is
// logged, for the tests, with the time it took and the faces the view's
// presentations meshed meanwhile (none):
//   Browser hover highlight: Root/Component1:1 (12 bodies), 0.42 ms, 0 faces meshed
//   Browser hover highlight: none (0 bodies), 0.05 ms, 0 faces meshed
//
// A sketch's row (mitcad#4947), in the Sketches folder, under a feature
// using it or in an occurrence, draws the curves and points of that sketch,
// 2D or 3D, shown or hidden, in the hover colour and seen through the
// bodies, where the row's occurrence places it (else where the view shows
// the sketch), with the places its notices name (mitcad#1327): the notice
// hover's source "browser" with a place of kind "sketch". No profile is
// filled. Its construction curves are left out (mitcad#6768): solid in the
// hover colour they would read as its profile. That holds whatever "Hide
// construction geometry of finished sketches" says, but not while a
// command's input takes sketch curves, as one of them may be the one to
// pick. Points, texts, centre lines and projected curves stay
// (sketch::isLeftOutConstruction). A failed sketch, one rolled back past
// the marker and the one sketch mode edits are not drawn. Each sketch is
// read once per document state, for both looks; while a job computes the
// model the hover waits for it. The curves logged are the ones drawn.
// Logged for the UI tests, with whether the sketch was read from the model
// or the cache:
//   Browser hover sketch: Root/Sketches/Sketch3 (14 curves, 6 points, read, 0.42 ms)
//   Browser hover sketch: Root/Sketches/Sketch3 (14 curves, 6 points, cached, 0.08 ms)
//   Browser hover sketch: Root/Sketches/Sketch4 (not drawn)
//   Browser hover sketch: Root/Sketches/Sketch4 (drawn when the job ends)
//   Browser hover sketch: none
#include "MainWindow.hpp"

#include <cstddef>
#include <exception>

#include <BRep_Builder.hxx>
#include <TopoDS_Compound.hxx>

#include <QElapsedTimer>
#include <QJsonArray>
#include <QJsonObject>
#include <QtLogging>

#include "framework/ModelShapes.hpp"
#include "framework/TestSync.hpp"
#include "mitcad/io/mesh.hpp"
#include "sketch/FinishedConstruction.hpp"

namespace mitcad {

namespace {

// Runs `show`, which marks the bodies of `row` in the view and returns how
// many, and logs it.
template <typename Show>
void showHoverLogged(const QString& row, const Show& show) {
  QElapsedTimer clock;
  clock.start();
  const std::size_t meshedBefore = io::presentation_faces_meshed();
  const int bodies = show();
  const double milliseconds = static_cast<double>(clock.nsecsElapsed()) / 1.0e6;
  const std::size_t meshed = io::presentation_faces_meshed() - meshedBefore;
  qDebug().noquote() << QStringLiteral("Browser hover highlight: %1 (%2 bodies), %3 ms, %4 faces meshed")
                            .arg(row.isEmpty() ? QStringLiteral("none") : row)
                            .arg(bodies)
                            .arg(milliseconds, 0, 'f', 2)
                            .arg(static_cast<qulonglong>(meshed));
}

} // namespace

void MainWindow::previewBodies(const QString& row, const QString& body, const QString& occurrence) {
  if (row == m_browserHoverRow) {
    return;
  }
  m_browserHoverRow = row;
  showHoverLogged(row, [&] { return m_viewer->setBrowserHover(body, occurrence, !row.isEmpty()); });
}

// Several occurrences at once (mitcad#7328): the components a cell of the
// timeline stands for, logged by their paths:
//   Browser hover highlight: O2, O4, O6 (3 bodies), 0.31 ms, 0 faces meshed
void MainWindow::previewOccurrences(const QStringList& occurrences) {
  const QString row = occurrences.join(QStringLiteral(", "));
  if (row == m_browserHoverRow) {
    return;
  }
  m_browserHoverRow = row;
  showHoverLogged(row, [&] { return m_viewer->setBrowserHover(occurrences); });
}

void MainWindow::previewDatum(const BrowserNode& node) {
  m_browserHoveredDatum = node;
  refreshBrowserDatumHover();
  updatePlaneNormals(); // a construction plane's normal (mitcad#6564)
}

void MainWindow::refreshBrowserDatumHover() {
  const BrowserNode& node = m_browserHoveredDatum;
  DatumDisplay display;
  // Use the last geometry from showDatums. Hovering never queries the model,
  // even when a command has it busy or the datum is hidden.
  const auto cached = m_browserDatums.constFind(node.uid);
  if (cached != m_browserDatums.cend()) {
    const QJsonObject& datum = cached.value();
    const bool origin = node.type == BrowserNode::Type::OriginDatum;
    const SelectKind kind = datumKind(datum.value(QStringLiteral("type")).toString());
    display = DatumDisplay{node.uid, kind, origin ? originShape(datum) : drawnDatumShape(datum, datumDisplaySize(datum))};
    placeDatumDisplay(display, node.occurrence, origin);
    if (!origin && keepsScreenSize(datum)) {
      placeScreenDatum(display, datum, node.occurrence); // as drawn (mitcad#4634)
    }
  }
  const bool displayed = m_viewer->setBrowserDatumHover(display);
  const QString logged = displayed ? node.path : QStringLiteral("none");
  if (logged != m_loggedBrowserDatum) {
    m_loggedBrowserDatum = logged;
    qDebug().noquote() << QStringLiteral("Browser hover datum: %1").arg(logged);
  }
}

void MainWindow::previewBrowserSketch(const BrowserNode& node) {
  const BrowserNode row = node.type == BrowserNode::Type::Sketch && !node.uid.isEmpty() ? node : BrowserNode();
  m_browserSketchHover = row;
  const auto log = [this](const QString& line) {
    if (line == QStringLiteral("none") && m_loggedBrowserSketch == line) {
      return;
    }
    m_loggedBrowserSketch = line;
    qDebug().noquote() << QStringLiteral("Browser hover sketch: %1").arg(line);
  };
  const QString source = QStringLiteral("browser");
  if (row.uid.isEmpty()) {
    hoverNoticePlaces(source, QJsonArray(), {});
    log(QStringLiteral("none"));
    return;
  }
  const QString path = row.path.isEmpty() ? row.name : row.path;
  if (modelBusy()) {
    // The worker's document (mitcad#1600): an earlier row's places go now,
    // the sketch is read and drawn once the job has ended, unless the
    // pointer left the row by then.
    hoverNoticePlaces(source, QJsonArray(), {});
    log(QStringLiteral("%1 (drawn when the job ends)").arg(path));
    if (!m_browserSketchWaits) {
      m_browserSketchWaits = true;
      whenIdle(this, [this] {
        m_browserSketchWaits = false;
        const BrowserNode waited = m_browserSketchHover;
        if (!waited.uid.isEmpty()) {
          previewBrowserSketch(waited);
        }
      });
    }
    return;
  }
  QElapsedTimer clock;
  clock.start();
  QJsonArray places;
  if (const DocumentSnapshot::Feature* feature = m_snapshot.feature(row.uid)) {
    places = feature->places; // its notices' places (mitcad#1327)
  }
  bool read = false;
  const BrowserSketchShape* shape = browserSketchShape(row.uid, &read);
  int curves = 0;
  int points = 0;
  if (shape != nullptr) {
    curves = shape->curves;
    points = shape->points;
    QJsonObject place{{QStringLiteral("kind"), QStringLiteral("sketch")}, {QStringLiteral("sketch"), row.uid}};
    if (!row.occurrence.isEmpty()) {
      place.insert(QStringLiteral("occurrence"), row.occurrence);
    }
    places.append(place);
  }
  hoverNoticePlaces(source, places, {});
  const double milliseconds = static_cast<double>(clock.nsecsElapsed()) / 1.0e6;
  if (shape == nullptr) {
    log(QStringLiteral("%1 (not drawn)").arg(path));
    return;
  }
  log(QStringLiteral("%1 (%2 curves, %3 points, %4, %5 ms)")
          .arg(path)
          .arg(curves)
          .arg(points)
          .arg(read ? QStringLiteral("read") : QStringLiteral("cached"))
          .arg(milliseconds, 0, 'f', 2));
}

const MainWindow::BrowserSketchShape* MainWindow::browserSketchShape(const QString& uid, bool* read) const {
  if (read != nullptr) {
    *read = false;
  }
  // Sketch mode's own sketch is drawn by sketch mode, not again over it.
  if (uid.isEmpty() || uid == editingSketchUid()) {
    return nullptr;
  }
  const DocumentSnapshot::Feature* feature = m_snapshot.feature(uid);
  if (feature == nullptr || !feature->isAnySketch() || feature->index >= m_snapshot.marker ||
      !feature->succeeded() || feature->suppressed) {
    return nullptr;
  }
  auto known = m_browserSketchShapes.constFind(uid);
  if (known == m_browserSketchShapes.cend()) {
    if (modelBusy()) {
      return nullptr; // the document is the worker's now
    }
    // Every entity as the view draws it (either kind, mitcad#1524), read
    // from the model, so a hidden sketch has its shape too. One read makes
    // both looks, so that an input that starts or stops taking sketch
    // curves changes the look without asking the model (mitcad#6768).
    BrowserSketchShapes made;
    TopoDS_Compound ordinary;
    TopoDS_Compound all;
    BRep_Builder builder;
    builder.MakeCompound(ordinary);
    builder.MakeCompound(all);
    try {
      for (const SketchEntityDisplay& entity : sketchDisplay(uid)) {
        if (entity.shape.IsNull()) {
          continue;
        }
        const bool point = entity.geometry == QStringLiteral("point");
        builder.Add(all, entity.shape);
        ++(point ? made.all.points : made.all.curves);
        if (!sketch::isLeftOutConstruction(entity.construction, entity.geometry, entity.centerline,
                                           entity.reference)) {
          builder.Add(ordinary, entity.shape);
          ++(point ? made.ordinary.points : made.ordinary.curves);
        }
      }
    } catch (const std::exception&) {
      // A sketch the model could not answer for: drawn as far as read.
    }
    made.ordinary.shape = ordinary;
    made.all.shape = all;
    known = m_browserSketchShapes.insert(uid, made);
    if (read != nullptr) {
      *read = true;
    }
  }
  return m_inputTakesSketchCurves ? &known.value().all : &known.value().ordinary;
}

void MainWindow::redrawBrowserSketchHover() {
  if (m_browserSketchHover.uid.isEmpty()) {
    return;
  }
  // Once the command has set its input up; the pointer may have left the
  // row, or another notice's hover replaced it, by then.
  TestSync::singleShot(0, this, [this] {
    if (!m_browserSketchHover.uid.isEmpty() && m_noticeHoverSource == QStringLiteral("browser")) {
      const BrowserNode row = m_browserSketchHover;
      previewBrowserSketch(row);
    }
  });
}

TopoDS_Shape MainWindow::browserSketchPlaced(const QString& uid, const QString& occurrence) const {
  const BrowserSketchShape* shape = browserSketchShape(uid);
  if (shape == nullptr || shape->shape.IsNull()) {
    return TopoDS_Shape();
  }
  const QString placing = occurrence.isEmpty() ? placingOccurrence(uid) : occurrence;
  if (placing.isEmpty()) {
    return m_snapshot.isPlaced(uid) ? shape->shape : TopoDS_Shape();
  }
  if (!m_placements.contains(placing)) {
    return TopoDS_Shape(); // the occurrence is gone
  }
  return shape->shape.Moved(placementOf(placing));
}

} // namespace mitcad
