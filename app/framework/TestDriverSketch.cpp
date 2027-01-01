// SPDX-License-Identifier: MIT
// Test steps for sketches: clicks and drags at sketch millimetres (and at a drawing sheet's),
// the sketch pointer, highlights and point markers, dimensions and texts,
// the profiles.
// Split from TestDriver.cpp (mitcad#2173), so that a UI test depends on the
// step areas it uses; the steps are described in TestDriver.hpp.
#include "TestDriver.hpp"
#include "TestDriverSupport.hpp"
#include "Diagnostics.hpp"

#include <algorithm>
#include <array>
#include <cmath>
#include <cstdlib>
#include <limits>
#include <memory>
#include <optional>
#include <unordered_set>
#include <utility>
#include <vector>

#include <BRep_Tool.hxx>
#include <NCollection_IndexedMap.hxx>
#include <Poly_Polygon3D.hxx>
#include <TopExp.hxx>
#include <TopExp_Explorer.hxx>
#include <TopLoc_Location.hxx>
#include <TopTools_ShapeMapHasher.hxx>
#include <TopoDS.hxx>
#include <TopoDS_TShape.hxx>
#include <gp_Pnt.hxx>

#include <QAbstractButton>
#include <QAbstractItemView>
#include <QAction>
#include <QAbstractScrollArea>
#include <QApplication>
#include <QClipboard>
#include <QColor>
#include <QComboBox>
#include <QContextMenuEvent>
#include <QDir>
#include <QDockWidget>
#include <QEnterEvent>
#include <QEvent>
#include <QFile>
#include <QFileInfo>
#include <QFormLayout>
#include <QHash>
#include <QHelpEvent>
#include <QHeaderView>
#include <QIcon>
#include <QImage>
#include <QJsonDocument>
#include <QKeyEvent>
#include <QKeySequence>
#include <QLabel>
#include <QLayout>
#include <QLineEdit>
#include <QPlainTextEdit>
#include <QMenu>
#include <QMenuBar>
#include <QMessageBox>
#include <QMouseEvent>
#include <QNativeGestureEvent>
#include <QOpenGLWidget>
#include <QPainter>
#include <QPixmap>
#include <QPointingDevice>
#include <QRegion>
#include <QRegularExpression>
#include <QScreen>
#include <QScrollArea>
#include <QSettings>
#include <QShortcut>
#include <QStyleHints>
#include <QThread>
#include <QTimer>
#include <QToolBar>
#include <QToolButton>
#include <QToolTip>
#include <QTreeWidget>
#include <QTreeWidgetItemIterator>
#include <QTextDocument>
#include <QWheelEvent>
#include <QWidget>
#include <QWindow>
#include <QtGlobal>
#include <QtLogging>

#include "../platform/MacChrome.hpp"
#include "../platform/MacTestApplication.hpp"
#include "../platform/NativeTestInput.hpp"
#include "../OcctViewer.hpp"
#include "../DocumentFrame.hpp"
#include "../MainWindow.hpp"
#include "../WindowManager.hpp"
#include "../update/UpdateController.hpp"
#include "../view/SpaceMouseController.hpp"
#include "../view/ViewController.hpp"
#include "../view/ViewEdges.hpp"
#include "../view/ViewToolTip.hpp"
#include "../sketch/SketchController.hpp"
#include "../sketch/FieldClearance.hpp"
#include "../sketch/SketchOverlay.hpp"
#include "../sketch/SketchTool.hpp"
#include "../browser/TimelineWidget.hpp"
#include "GlassCard.hpp"
#include "Ribbon.hpp"
#include "TestSync.hpp"
#include "HangWatchdog.hpp"
#include "SessionLog.hpp"
#include "Dialogs.hpp"
#include "DisplayMeshes.hpp"
#include "Icons.hpp"
#include "ComputeProgress.hpp"
#include "Theme.hpp"
#include "TreeItemDelegate.hpp"
#include "mitcad/geometry/geometry.hpp"
#include "mitcad/io/mesh.hpp"

namespace mitcad {

using namespace testdriver;

namespace {

// The curves and points a drawing tool's preview draws for its next click,
// which its value fields keep off (mitcad#4283).
sketch::PreviewInk drawnInk(const sketch::SketchController& controller, const sketch::ToolPreview& preview) {
  sketch::PreviewInk ink;
  for (const auto& path : preview.paths) {
    if (path.style != sketch::ToolPreview::Style::Draw && path.style != sketch::ToolPreview::Style::Construction) {
      continue;
    }
    const QPolygonF drawn = controller.screenPath(path.points, path.closed);
    for (int i = 1; i < drawn.size(); ++i) {
      ink.segments.emplace_back(drawn.at(i - 1), drawn.at(i));
    }
  }
  for (const sketch::V2& p : preview.points) {
    const QPointF s = controller.toScreen(p);
    ink.points.emplace_back(s.x() - 3.0, s.y() - 3.0, 6.0, 6.0);
  }
  return ink;
}

const TestDriver::StepSpec kStepSpecs[] = {
    {"sketch-click", 2, 4, TestDriver::kInputOfMain},
    {"sketch-dblclick", 2, 4, TestDriver::kInputOfMain},
    {"sketch-move", 2, 3, TestDriver::kInputOfMain},
    {"drawing-sheet-click", 2, 4, TestDriver::kInputOfMain}, // mitcad#1841
    {"drawing-sheet-pointer", 3, 4, TestDriver::kInputOfMain},
    {"drawing-sheet-hold", 2, 2, TestDriver::kInputOfMain}, // mitcad#3175
    {"drawing-sheet-move", 2, 3, TestDriver::kInputOfMain}, // mitcad#4184
    {"drawing-sheet-dblclick", 2, 4, TestDriver::kInputOfMain}, // mitcad#4744
    {"expect-sketch-field-dimension", 3, 3, TestDriver::kIdle},
    {"expect-sketch-dimension-clear", 1, 1, TestDriver::kIdle},
    {"expect-sketch-dimensions-apart", 1, 1, TestDriver::kIdle},
    {"expect-sketch-text", 2, 2, TestDriver::kIdle},
    {"sketch-click-text", 1, 2, TestDriver::kInputOfMain},
    // A click on the middle of a curve of the edited sketch (mitcad#2163).
    {"sketch-click-curve", 1, 2, TestDriver::kInputOfMain},
    {"sketch-drag", 4, 4, TestDriver::kInputOfMain},
    {"sketch-pointer", 3, 4, TestDriver::kInputOfMain},
    {"expect-profiles", 1, 1, TestDriver::kIdle},
    {"expect-sketch-highlights-on-curves", 1, 1, TestDriver::kIdle},
    {"expect-sketch-point-markers", 2, 2, TestDriver::kIdle},
    {"expect-sketch-dimension-reach", 2, 2, TestDriver::kIdle}, // mitcad#2809
    {"expect-sketch-layouts", 1, 1, TestDriver::kIdle}, // mitcad#6625
    // A drag and the wheel at drawing sheet points (mitcad#3390).
    {"drawing-sheet-drag", 4, 6, TestDriver::kInputOfMain},
    {"drawing-sheet-wheel", 3, 4, TestDriver::kInputOfMain},
    // A drawing sheet point's context menu and its entry (mitcad#3651).
    {"drawing-sheet-context-menu", 3, 3, TestDriver::kInputOfMain},
    // The hover reveal's symbols and values each seen and picked on its
    // own (mitcad#3707).
    {"expect-sketch-reveal-clear", 1, 1, TestDriver::kIdle},
    // sketch-click without waiting for the model (mitcad#3826): a click
    // while a read off the UI thread runs.
    {"sketch-click-now", 2, 4, TestDriver::kPlain},
    // A click on a sketch segment where the shown tooltip covers it
    // (mitcad#4105).
    {"sketch-click-under-tooltip", 5, 5, TestDriver::kInputOfMain},
    // The pointer at view pixels off a sketch point, and where a drawing
    // tool's value field lies against its preview (mitcad#4283).
    {"sketch-pixels", 5, 5, TestDriver::kInputOfMain},
    {"expect-sketch-field-place", 2, 2, TestDriver::kIdle},
    // drawing-sheet-click without waiting for the model (mitcad#5262): a
    // click while the job preparing a tool's picks runs.
    {"drawing-sheet-click-now", 2, 4, TestDriver::kPlain},
    // The constraint symbol a drawing tool's preview shows (mitcad#5470).
    {"expect-sketch-tool-glyph", 1, 1, TestDriver::kIdle},
    // Ink along drawing sheet points in a picture of the sheet (mitcad#4734).
    {"expect-sheet-ink", 5, -1, TestDriver::kIdle},
    // The same in the Model tab's drawing area, at points of the model
    // space (mitcad#4737).
    {"expect-drafting-ink", 5, -1, TestDriver::kIdle},
    // A click, a drag and a move at points of the Model tab's drawing area
    // (mitcad#4739).
    {"drafting-click", 2, 4, TestDriver::kInputOfMain},
    {"drafting-drag", 4, 6, TestDriver::kInputOfMain},
    {"drafting-move", 2, 3, TestDriver::kInputOfMain},
    // A color along points of a sheet or of the Model tab's drawing area
    // (mitcad#5227: the ink and the backgrounds following the color drawn).
    {"expect-sheet-color", 5, -1, TestDriver::kIdle},
    {"expect-drafting-color", 5, -1, TestDriver::kIdle},
    // A drag pressed at view pixels off a sketch point (mitcad#5778): a
    // press a few pixels along a curve from its end, whatever the zoom.
    {"sketch-drag-pixels", 6, 6, TestDriver::kInputOfMain},
    // The button's release or Esc inside the event loop of a job's wait
    // (mitcad#6161).
    {"input-on-job", 2, 4, TestDriver::kPlain},
    // A key pressed as a job ends, before what waits for it (mitcad#7012).
    {"key-after-job", 2, 2, TestDriver::kPlain},
    // The pointer beside a side card over the view, and a value field or the
    // value editor kept off the cards and the view's edges (mitcad#6950).
    {"sketch-beside", 4, 4, TestDriver::kInputOfMain},
    {"expect-sketch-value-clear", 2, 2, TestDriver::kIdle},
    // A drawing tool's value field against Point Alignment's marks and
    // guides on show (mitcad#7600).
    {"expect-sketch-field-cues", 4, 4, TestDriver::kIdle},
    // A click in the middle of a 3D view tooltip shown at a logged place or
    // a model point (mitcad#4105).
    {"click-under-tooltip", 1, 1, TestDriver::kInputOfMain},
};

// The window Qt shows a tooltip in (a QTipLabel): the visible top-level
// widget of the tooltip type; none when no tip is shown (mitcad#4105).
QWidget* shownTooltipWindow() {
  const QList<QWidget*> windows = QApplication::topLevelWidgets();
  for (QWidget* window : windows) {
    if (window->isVisible() && window->windowType() == Qt::ToolTip && window->inherits("QTipLabel")) {
      return window;
    }
  }
  return nullptr;
}

// How long a tooltip may take to show once the pointer rests: where the
// system animates its tooltips (Windows' default) Qt shows the tooltip's
// window only after its picture, up to 150 ms later (mitcad#6350).
constexpr double kTooltipShowSeconds = 6;

} // namespace

const TestDriver::StepArea TestDriver::kSketchSteps{
    kStepSpecs, std::size(kStepSpecs), &TestDriver::runSketchStep};

// The sketch's places are logged once the view rests (SketchController::
// logView): after a wheel's zoom glide (mitcad#3367) and the navigation's
// quiet time, which outlast a step or two. A click worked out from the
// places logged before the zoom lands where the sketch was (mitcad#3510).
// At most as long as a logged place waits for the sync (kSettleLimitMs): a
// view that keeps turning (Turntable) reads what is logged then.
bool TestDriver::sketchPlacesSettled(const QElapsedTimer& since) const {
  if (since.elapsed() >= kSettleLimitMs) {
    // The step's slow line says so (mitcad#5740).
    noteStep(QStringLiteral(" (the sketch's places not settled in %1 s: reached its limit)")
                 .arg(kSettleLimitMs / 1000));
    return true;
  }
  auto* window = qobject_cast<MainWindow*>(m_main.data());
  if (window == nullptr) {
    return true;
  }
  const auto* controller = window->findChild<sketch::SketchController*>();
  return controller == nullptr || !controller->viewPlacesPending();
}

void TestDriver::runSketchStep(const QString& name, const QStringList& a, int line) {
  QWidget* mainWindow = m_main.data();
  // A regular expression argument.
  const auto regex = [&](const QString& pattern, QRegularExpression& re) {
    re = QRegularExpression(pattern);
    if (!re.isValid()) {
      fail(line, QStringLiteral("bad regular expression '%1': %2").arg(pattern, re.errorString()));
      return false;
    }
    return true;
  };
  if (name == QLatin1String("expect-sketch-highlights-on-curves")) {
    // expect-sketch-highlights-on-curves <curves>: at least that many
    // highlighted sketch curves, each highlight's polyline on the shown
    // curve's within a pixel of the view as it is now and twice the view's
    // line deviation (mitcad#1633).
    double curves = 0;
    if (!toNumber(a.at(0), curves)) {
      fail(line, QStringLiteral("expect-sketch-highlights-on-curves <curves>"));
      return;
    }
    whenReady([this, curves] {
      auto* window = qobject_cast<MainWindow*>(m_main.data());
      if (!window || window->modelBusy()) return false;
      const OcctViewer::SketchHighlightFit fit = window->viewer().sketchHighlightFit();
      const QString counts = QStringLiteral("%1 sketch curve highlights, at most %2 mm and %3 px off their curves")
                                 .arg(fit.curves)
                                 .arg(fit.millimetres, 0, 'g', 3)
                                 .arg(fit.pixels, 0, 'f', 2);
      m_waitDetail = counts;
      if (fit.curves < qRound(curves) || fit.pixels > 1.0 || fit.millimetres > 2.0 * kViewEdgeDeviation + 1e-6) {
        return false;
      }
      qInfo().noquote() << QStringLiteral("TestDriver: %1").arg(counts);
      return true;
    }, 6, QStringLiteral("a sketch curve's highlight lies off the curve"));
  } else if (name == QLatin1String("expect-sketch-point-markers")) {
    // expect-sketch-point-markers <sketch uid> drawn|hidden: the view shows
    // points of that sketch, every one with its marker (drawn) or every one
    // on a curve without (hidden, Show points off; mitcad#1764), also
    // outside sketch mode. Centres keep their markers and lone points are
    // crosses with Show points off (mitcad#3669): drawn wants no cross,
    // hidden takes both. Logged as "TestDriver: sketch F1 point markers:
    // <n> drawn, <m> hidden (centres <c>, crosses <k>)".
    const QString sketch = a.at(0);
    const bool drawn = a.at(1) == QLatin1String("drawn");
    if (!drawn && a.at(1) != QLatin1String("hidden")) {
      fail(line, QStringLiteral("expect-sketch-point-markers <sketch uid> drawn|hidden"));
      return;
    }
    whenReady([this, sketch, drawn] {
      auto* window = qobject_cast<MainWindow*>(m_main.data());
      if (!window || window->modelBusy()) return false;
      const OcctViewer::SketchPointMarkers markers = window->viewer().sketchPointMarkers(sketch);
      const QString counts = QStringLiteral("sketch %1 point markers: %2")
                                 .arg(sketch, OcctViewer::sketchPointMarkerCounts(markers));
      m_waitDetail = counts;
      if ((drawn ? markers.drawn : markers.hidden) == 0 || (drawn ? markers.hidden : markers.drawn) != 0 ||
          (drawn && markers.crossed != 0)) {
        return false;
      }
      qInfo().noquote() << QStringLiteral("TestDriver: %1").arg(counts);
      return true;
    }, 6, QStringLiteral("the sketch's points are not all %1").arg(a.at(1)));
  } else if (name == QLatin1String("expect-sketch-dimension-clear")) {
    auto* controller = mainWindow->findChild<sketch::SketchController*>();
    if (!controller || !controller->isActive() || !controller->showDimensions() || !controller->showConstraints()) {
      fail(line, QStringLiteral("dimension readability requires an active sketch with dimensions and constraints shown")); return;
    }
    QRegularExpression expression;
    if (!regex(a.at(0), expression)) return;
    const auto& overlay = controller->overlay();
    const auto glyphs = overlay.constraintGlyphBounds();
    if (glyphs.empty()) { fail(line, QStringLiteral("no constraint glyphs are drawn")); return; }
    int matched = 0;
    for (const auto& dimension : controller->model().dimensions) {
      const QString text = overlay.dimensionText(dimension);
      if (!expression.match(text).hasMatch()) continue;
      ++matched;
      const QRectF bounds = overlay.dimensionTextRect(dimension.id);
      if (bounds.isEmpty() || !QRectF(viewer()->rect()).contains(bounds)) {
        fail(line, QStringLiteral("dimension %1 (%2) is not visible inside the viewport").arg(dimension.id, text)); return;
      }
      for (const QRectF& glyph : glyphs) {
        if (glyph.intersects(bounds.adjusted(-2, -2, 2, 2))) {
          fail(line, QStringLiteral("dimension %1 (%2) is covered by a constraint glyph").arg(dimension.id, text)); return;
        }
      }
      const auto hit = overlay.hitTest(bounds.center());
      if (hit.kind != sketch::SketchOverlay::Hit::Kind::Dimension || hit.id != dimension.id) {
        fail(line, QStringLiteral("dimension %1 lost its ordinary pick target").arg(dimension.id)); return;
      }
    }
    if (matched == 0) { fail(line, QStringLiteral("no dimension text matches '%1'").arg(a.at(0))); return; }
    for (const QRectF& glyph : glyphs) {
      const auto kind = overlay.hitTest(glyph.center()).kind;
      if (kind != sketch::SketchOverlay::Hit::Kind::Constraint && kind != sketch::SketchOverlay::Hit::Kind::Fixed) {
        fail(line, QStringLiteral("a drawn constraint glyph lost its ordinary pick target")); return;
      }
    }
    qInfo() << "Sketch dimension readability:" << matched << "matching labels clear of" << glyphs.size()
            << "constraint glyphs; ordinary pick targets retained";
  } else if (name == QLatin1String("expect-sketch-reveal-clear")) {
    // mitcad#3707: every symbol and value the hover reveals for the curve
    // or point named lies in the view, under no other symbol or value
    // drawn, and a click at its middle picks it.
    auto* controller = mainWindow->findChild<sketch::SketchController*>();
    if (!controller || !controller->isActive() || controller->revealedEntity() != a.at(0)) {
      fail(line, QStringLiteral("the hover does not reveal %1").arg(a.at(0))); return;
    }
    const auto& overlay = controller->overlay();
    const auto drawn = overlay.drawnAnnotations();
    const QRectF view(viewer()->rect());
    int revealed = 0;
    for (std::size_t i = 0; i < drawn.size(); ++i) {
      if (!drawn[i].revealed) continue;
      ++revealed;
      const QString id = drawn[i].hit.id;
      if (!view.contains(drawn[i].rect)) {
        fail(line, QStringLiteral("revealed %1 is not wholly in the view").arg(id)); return;
      }
      for (std::size_t j = 0; j < drawn.size(); ++j) {
        if (j != i && drawn[j].rect.intersects(drawn[i].rect)) {
          fail(line, QStringLiteral("revealed %1 is covered by %2").arg(id, drawn[j].hit.id)); return;
        }
      }
      const auto hit = overlay.hitTest(drawn[i].rect.center());
      if (hit.kind != drawn[i].hit.kind || hit.id != id) {
        fail(line, QStringLiteral("a click on revealed %1 picks %2").arg(id, hit.valid() ? hit.id : QStringLiteral("nothing")));
        return;
      }
    }
    if (revealed == 0) { fail(line, QStringLiteral("nothing revealed for %1 is drawn").arg(a.at(0))); return; }
    qInfo().noquote() << QStringLiteral("Sketch reveal clear: %1 symbol(s) and value(s) of %2 seen and picked on their own")
                             .arg(revealed)
                             .arg(a.at(0));
  } else if (name == QLatin1String("expect-sketch-text")) {
    // expect-sketch-text <text regex> <lines> (mitcad#2029): the edited
    // sketch's text whose text (its lines joined by \n) matches was laid
    // out in that many lines (or fewest-most), and a text wrapped in a
    // frame lies within the frame's width (its outlines along the frame's
    // x side, 0.05 mm allowed for the letters' ink). Logged as
    // "TestDriver: text t3: 2 lines, from 0.31 to 38.20 in a frame 40.00
    // wide".
    QRegularExpression re;
    if (!regex(a.at(0), re)) return;
    // The lines: a count, or a range "2-3" where a font's widths decide.
    const QStringList range = a.at(1).split(QLatin1Char('-'));
    bool counted = false;
    bool high = true;
    const int fewest = range.value(0).toInt(&counted);
    const int most = range.size() == 2 ? range.at(1).toInt(&high) : fewest;
    if (range.size() > 2 || !counted || !high || most < fewest) {
      fail(line, QStringLiteral("expect-sketch-text <text regex> <lines, or fewest-most>"));
      return;
    }
    whenReady([this, re, fewest, most] {
      auto* window = qobject_cast<MainWindow*>(m_main.data());
      if (!window || window->modelBusy()) return false;
      auto* controller = window->findChild<sketch::SketchController*>();
      if (!controller || !controller->isActive()) return false;
      const sketch::SketchModel& model = controller->model();
      for (const sketch::TextData& text : model.texts) {
        if (!re.match(text.text).hasMatch()) continue;
        QString found = QStringLiteral("text %1: %2 lines").arg(text.id).arg(text.lines);
        bool inside = true;
        if (text.wrap && text.frame.size() >= 2) {
          const sketch::PointData* o = model.point(text.frame.at(0));
          const sketch::PointData* x = model.point(text.frame.at(1));
          if (!o || !x) return false;
          const double width = sketch::dist(o->at, x->at);
          if (!(width > 0.0)) return false;
          const sketch::V2 u{(x->at.x - o->at.x) / width, (x->at.y - o->at.y) / width};
          double lo = std::numeric_limits<double>::infinity();
          double hi = -std::numeric_limits<double>::infinity();
          for (const sketch::Curve2& curve : text.outline) {
            for (const sketch::V2& p : curve.sample(0.05)) {
              const double along = (p.x - o->at.x) * u.x + (p.y - o->at.y) * u.y;
              lo = std::min(lo, along);
              hi = std::max(hi, along);
            }
          }
          found += QStringLiteral(", from %1 to %2 in a frame %3 wide")
                       .arg(lo, 0, 'f', 2).arg(hi, 0, 'f', 2).arg(width, 0, 'f', 2);
          inside = lo <= hi && lo >= -0.05 && hi <= width + 0.05;
        }
        m_waitDetail = found;
        if (text.lines < fewest || text.lines > most || !inside) return false;
        qInfo().noquote() << QStringLiteral("TestDriver: %1").arg(found);
        return true;
      }
      m_waitDetail = QStringLiteral("no text of the sketch matches");
      return false;
    }, 6, QStringLiteral("no text matching %1 in %2 lines within its frame").arg(a.at(0), a.at(1)));
  } else if (name == QLatin1String("sketch-click-curve")) {
    // sketch-click-curve <curve id> [right|mods] (mitcad#2163): a click on
    // the middle of the edited sketch's curve of that id.
    Qt::MouseButton button = Qt::LeftButton;
    Qt::KeyboardModifiers modifiers;
    QString error;
    if (!parseMouseOptions(a, 1, button, modifiers, error)) {
      fail(line, error);
      return;
    }
    const QString id = a.at(0);
    const auto at = std::make_shared<QPoint>();
    const auto settle = std::make_shared<QElapsedTimer>();
    settle->start();
    whenReady(
        [this, id, at, settle] {
          auto* window = qobject_cast<MainWindow*>(m_main.data());
          if (!window || window->modelBusy() || !sketchPlacesSettled(*settle)) return false;
          auto* controller = window->findChild<sketch::SketchController*>();
          if (!controller || !controller->isActive()) return false;
          const sketch::CurveData* curve = controller->model().curve(id);
          if (curve == nullptr) return false;
          const sketch::V2 p = curve->curve.middle();
          return sketchPoint(p.x, p.y, *at);
        },
        6, QStringLiteral("no curve %1 in the edited sketch").arg(id),
        [this, at, button, modifiers] { queueClick(*at, button, modifiers, 1); }, mainWindow);
  } else if (name == QLatin1String("sketch-click-text")) {
    // sketch-click-text <text regex> [right|mods] (mitcad#2029): a click on
    // the outline of the edited sketch's text whose text matches (the middle
    // of its first letter's first piece), which picks the text wherever its
    // lines were laid out; `right` opens its context menu (mitcad#2163).
    QRegularExpression re;
    if (!regex(a.at(0), re)) return;
    Qt::MouseButton button = Qt::LeftButton;
    Qt::KeyboardModifiers modifiers;
    QString error;
    if (!parseMouseOptions(a, 1, button, modifiers, error)) {
      fail(line, error);
      return;
    }
    const auto at = std::make_shared<QPoint>();
    const auto settle = std::make_shared<QElapsedTimer>();
    settle->start();
    whenReady(
        [this, re, at, settle] {
          auto* window = qobject_cast<MainWindow*>(m_main.data());
          if (!window || window->modelBusy() || !sketchPlacesSettled(*settle)) return false;
          auto* controller = window->findChild<sketch::SketchController*>();
          if (!controller || !controller->isActive()) return false;
          for (const sketch::TextData& text : controller->model().texts) {
            if (re.match(text.text).hasMatch() && !text.outline.empty()) {
              const sketch::V2 p = text.outline.front().middle();
              return sketchPoint(p.x, p.y, *at);
            }
          }
          return false;
        },
        6, QStringLiteral("no outline of a text matching %1").arg(a.at(0)),
        [this, at, button, modifiers] { queueClick(*at, button, modifiers, 1); }, mainWindow);
  } else if (name == QLatin1String("expect-sketch-dimension-reach")) {
    // expect-sketch-dimension-reach <dimension id> moved|placed
    // (mitcad#2809): the edited sketch's dimension draws its value in the
    // view, and a click on the value's middle picks that dimension; `moved`:
    // its placed value (`text`) lies out of the view and the value is drawn
    // elsewhere (on its arc), `placed`: it is drawn where it was placed.
    // Logged as "TestDriver: dimension k8 value moved at 120,340 (window);
    // its placed value at -3.67, 77.37 mm".
    const QString id = a.at(0);
    const bool moved = a.at(1) == QLatin1String("moved");
    if (!moved && a.at(1) != QLatin1String("placed")) {
      fail(line, QStringLiteral("expect-sketch-dimension-reach <dimension id> moved|placed"));
      return;
    }
    whenReady([this, id, moved] {
      auto* window = qobject_cast<MainWindow*>(m_main.data());
      if (!window || window->modelBusy()) return false;
      auto* controller = window->findChild<sketch::SketchController*>();
      if (!controller || !controller->isActive() || !controller->showDimensions()) {
        m_waitDetail = QStringLiteral("no edited sketch with its dimensions shown");
        return false;
      }
      const sketch::DimensionData* dimension = controller->model().dimension(id);
      if (dimension == nullptr || !dimension->text) {
        m_waitDetail = QStringLiteral("no dimension %1 with a placed value").arg(id);
        return false;
      }
      const auto& overlay = controller->overlay();
      const QRectF view(viewer()->rect());
      const QPointF drawn = overlay.dimensionTextRect(id).center();
      const QPointF placed = controller->toScreen(*dimension->text);
      const bool atPlaced = QLineF(drawn, placed).length() < 0.5;
      const auto hit = overlay.hitTest(drawn);
      const bool picked = hit.kind == sketch::SketchOverlay::Hit::Kind::Dimension && hit.id == id;
      m_waitDetail = QStringLiteral("dimension %1 value drawn at %2,%3, placed at %4,%5 (view pixels), %6")
                         .arg(id)
                         .arg(drawn.x(), 0, 'f', 1)
                         .arg(drawn.y(), 0, 'f', 1)
                         .arg(placed.x(), 0, 'f', 1)
                         .arg(placed.y(), 0, 'f', 1)
                         .arg(picked ? QStringLiteral("picked there") : QStringLiteral("not picked there"));
      if (!view.contains(drawn) || !picked || (moved ? view.contains(placed) || atPlaced : !atPlaced)) {
        return false;
      }
      const QPoint offset = viewer()->mapTo(viewer()->window(), QPoint(0, 0));
      qInfo().noquote() << QStringLiteral("TestDriver: dimension %1 value %2 at %3,%4 (window); its placed value at %5, %6 mm")
                               .arg(id, moved ? QStringLiteral("moved") : QStringLiteral("placed"))
                               .arg(qRound(drawn.x() + offset.x()))
                               .arg(qRound(drawn.y() + offset.y()))
                               .arg(dimension->text->x, 0, 'f', 2)
                               .arg(dimension->text->y, 0, 'f', 2);
      return true;
    }, 6, QStringLiteral("dimension %1's value is not %2 in the view").arg(id, a.at(1)));
  } else if (name == QLatin1String("expect-sketch-layouts")) {
    // mitcad#6625: how often the overlay laid out its dimensions and symbols
    // since the last such step, and that the kept ones are where they would
    // be laid out now.
    const QString expected = a.at(0);
    if (expected != QLatin1String("same") && expected != QLatin1String("new") && expected != QLatin1String("any")) {
      fail(line, QStringLiteral("expect-sketch-layouts same|new|any"));
      return;
    }
    whenReady([this, expected] {
      auto* window = qobject_cast<MainWindow*>(m_main.data());
      if (!window || window->modelBusy()) return false;
      auto* controller = window->findChild<sketch::SketchController*>();
      if (!controller || !controller->isActive() || controller->viewPlacesPending()) {
        m_waitDetail = QStringLiteral("no edited sketch in a view at rest");
        return false;
      }
      const auto& overlay = controller->overlay();
      const sketch::OverlayLayoutCounts counts = overlay.layoutCounts();
      const int dimensions = counts.dimensions - m_sketchLayoutsSeen.first;
      const int symbols = counts.symbols - m_sketchLayoutsSeen.second;
      m_waitDetail = QStringLiteral("%1 layout(s) of the dimensions, %2 of the symbols").arg(dimensions).arg(symbols);
      if ((expected == QLatin1String("same") && (dimensions != 0 || symbols != 0)) ||
          (expected == QLatin1String("new") && dimensions == 0)) {
        return false;
      }
      const QString difference = overlay.layoutDifference();
      if (!difference.isEmpty()) {
        m_waitDetail += QStringLiteral("; kept at an old place: ") + difference;
        return false;
      }
      const sketch::OverlayLayoutCounts now = overlay.layoutCounts();
      m_sketchLayoutsSeen = {now.dimensions, now.symbols};
      qInfo().noquote() << QStringLiteral("TestDriver: sketch layouts %1: %2").arg(expected, m_waitDetail);
      return true;
    }, 6, QStringLiteral("the sketch's layouts are not %1").arg(expected));
  } else if (name == QLatin1String("expect-sketch-dimensions-apart")) {
    // The values of the dimensions whose text matches, as drawn, overlap
    // none of the others (mitcad#1673).
    auto* controller = mainWindow->findChild<sketch::SketchController*>();
    if (!controller || !controller->isActive() || !controller->showDimensions()) {
      fail(line, QStringLiteral("dimension values apart requires an active sketch with dimensions shown")); return;
    }
    QRegularExpression expression;
    if (!regex(a.at(0), expression)) return;
    const auto& overlay = controller->overlay();
    std::vector<std::pair<QString, QRectF>> drawn;
    for (const auto& dimension : controller->model().dimensions) {
      const QString text = overlay.dimensionText(dimension);
      if (!expression.match(text).hasMatch()) continue;
      const QRectF bounds = overlay.dimensionTextRect(dimension.id);
      if (bounds.isEmpty()) {
        fail(line, QStringLiteral("dimension %1 (%2) has no value drawn").arg(dimension.id, text)); return;
      }
      for (const auto& earlier : drawn) {
        if (earlier.second.intersects(bounds)) {
          fail(line, QStringLiteral("dimension %1's value (%2) overlaps %3's").arg(dimension.id, text, earlier.first));
          return;
        }
      }
      drawn.emplace_back(dimension.id, bounds);
    }
    if (drawn.size() < 2) {
      fail(line, QStringLiteral("fewer than two dimension texts match '%1'").arg(a.at(0))); return;
    }
    qInfo().noquote() << QStringLiteral("Sketch dimension values apart: %1 values at a pixel size of %2 mm")
                             .arg(static_cast<int>(drawn.size()))
                             .arg(controller->pixel(), 0, 'g', 4);
  } else if (name == QLatin1String("expect-sketch-field-dimension")) {
    auto* controller = mainWindow->findChild<sketch::SketchController*>();
    double expected = 0;
    if (!controller || !controller->tool() || !toNumber(a.at(2), expected)) {
      fail(line, QStringLiteral("expected an active sketch drawing tool and a numeric dimension")); return;
    }
    sketch::ToolPreview preview;
    controller->tool()->paint(preview);
    const auto found = std::find_if(preview.fieldDimensions.begin(), preview.fieldDimensions.end(),
                                    [&a](const auto& value) { return value.field == a.at(0); });
    if (found == preview.fieldDimensions.end() || found->dimension.type != a.at(1)) {
      fail(line, QStringLiteral("field %1 has no %2 dimension preview").arg(a.at(0), a.at(1))); return;
    }
    const auto& value = *found;
    auto measured = sketch::measure(value.dimension, value.model);
    if (value.dimension.type == QStringLiteral("arc_length")) {
      const auto* arc = value.model.curve(QStringLiteral("preview"));
      measured = arc ? std::optional<double>(value.dimension.previewSweep.value_or(
                           sketch::sweep(arc->curve.start, arc->curve.end))) : std::nullopt;
    }
    if (!measured || std::abs(*measured - expected) > 1e-6) {
      fail(line, QStringLiteral("field %1 dimension measures %2, expected %3")
                     .arg(a.at(0)).arg(measured.value_or(-1)).arg(expected)); return;
    }
    const QRectF field = controller->fieldRect(value.field);
    // Drawn through the field, or at its value's place when the field moved
    // off it (mitcad#4283).
    const QPointF valueAt = controller->fieldValuePlace(value.field).value_or(field.center());
    const auto at = controller->sketchAtF(valueAt);
    if (field.isEmpty() || !at || !QRectF(viewer()->rect()).contains(field)) {
      fail(line, QStringLiteral("field %1 lies outside the view").arg(value.field)); return;
    }
    auto dimension = value.dimension;
    dimension.text = *at;
    const sketch::Projection projection{[controller](const sketch::V2& p) { return controller->toScreen(p); },
                                         controller->pixel(), controller->faceBend()};
    const auto shape = sketch::dimensionShape(dimension, value.model, projection, QString());
    if (!shape.valid || shape.arrows.empty() || (shape.lines.empty() && shape.arcs.empty()) ||
        QLineF(shape.textAt, valueAt).length() > 1.0) {
      fail(line, QStringLiteral("field %1 is missing its dimension graphics: valid=%2 arrows=%3 lines=%4 arcs=%5 text-field delta=%6 px")
                     .arg(value.field).arg(shape.valid).arg(shape.arrows.size()).arg(shape.lines.size())
                     .arg(shape.arcs.size()).arg(QLineF(shape.textAt, valueAt).length(), 0, 'g', 12)); return;
    }
    for (auto* other : viewer()->findChildren<QLineEdit*>()) {
      if (other->isVisible() && other->objectName().startsWith(QStringLiteral("sketchField_")) &&
          other->objectName() != QStringLiteral("sketchField_") + value.field &&
          field.intersects(QRectF(other->geometry()))) {
        fail(line, QStringLiteral("field %1 overlaps %2").arg(value.field, other->objectName())); return;
      }
    }
    for (auto* label : viewer()->findChildren<QLabel*>()) {
      if (!label->isVisible() || !label->objectName().startsWith(QStringLiteral("sketchFieldLabel_"))) {
        continue;
      }
      if (!QRectF(viewer()->rect()).contains(QRectF(label->geometry()))) {
        fail(line, QStringLiteral("field label %1 lies outside the view").arg(label->objectName())); return;
      }
      for (auto* edit : viewer()->findChildren<QLineEdit*>()) {
        if (edit->isVisible() && edit->objectName().startsWith(QStringLiteral("sketchField_")) &&
            QRectF(label->geometry()).intersects(QRectF(edit->geometry()))) {
          fail(line, QStringLiteral("field label %1 covers %2").arg(label->objectName(), edit->objectName())); return;
        }
      }
    }
  } else if (name == QLatin1String("expect-sketch-field-place")) {
    // Where a drawing tool's value field lies against the tool's preview
    // (mitcad#4283): `leader`: placed on its value it would cross the
    // preview's curves or points, and it is clear of them, off the pointer,
    // with a leader to its value; `on-value`: clear of them, off the
    // pointer, on its value, without a leader; `off-pointer`: placed on its
    // value it would cover the pointer, and it does not.
    auto* controller = mainWindow->findChild<sketch::SketchController*>();
    const QString id = a.at(0);
    const QString mode = a.at(1);
    if (!controller || !controller->tool() ||
        (mode != QLatin1String("leader") && mode != QLatin1String("on-value") && mode != QLatin1String("off-pointer"))) {
      fail(line, QStringLiteral("expect-sketch-field-place <field> leader|on-value|off-pointer, with a drawing tool"));
      return;
    }
    sketch::ToolPreview preview;
    controller->tool()->paint(preview);
    const auto found = std::find_if(preview.fieldDimensions.begin(), preview.fieldDimensions.end(),
                                    [&id](const auto& value) { return value.field == id; });
    const QRectF field = controller->fieldRect(id);
    if (found == preview.fieldDimensions.end() || field.isEmpty()) {
      fail(line, QStringLiteral("field %1 is not shown with a dimension preview").arg(id)); return;
    }
    const sketch::Projection projection{[controller](const sketch::V2& p) { return controller->toScreen(p); },
                                         controller->pixel(), controller->faceBend()};
    const auto shape = sketch::dimensionShape(found->dimension, found->model, projection, QString());
    if (!shape.valid) {
      fail(line, QStringLiteral("field %1's dimension cannot be drawn").arg(id)); return;
    }
    // The field as the tool places it, on its value.
    const QRectF onValue(shape.textAt - QPointF(field.width() / 2.0, field.height() / 2.0), field.size());
    const sketch::PreviewInk ink = drawnInk(*controller, preview);
    const QPointF pointer = controller->cursor();
    // As the fields keep off the pointer (mitcad#671): 12 px around them.
    const auto covers = [&pointer](const QRectF& rect) { return rect.adjusted(-12, -12, 12, 12).contains(pointer); };
    const std::optional<QPointF> valuePlace = controller->fieldValuePlace(id);
    const QString where = QStringLiteral("field at %1,%2 %3x%4, its value at %5,%6, the pointer at %7,%8, %9 mm a pixel")
                              .arg(field.x()).arg(field.y()).arg(field.width()).arg(field.height())
                              .arg(shape.textAt.x(), 0, 'f', 1).arg(shape.textAt.y(), 0, 'f', 1)
                              .arg(pointer.x(), 0, 'f', 1).arg(pointer.y(), 0, 'f', 1)
                              .arg(controller->pixel(), 0, 'g', 4);
    if (!QRectF(viewer()->rect()).contains(field)) {
      fail(line, QStringLiteral("field %1 lies outside the view: %2").arg(id, where)); return;
    }
    if (mode == QLatin1String("off-pointer")) {
      if (!covers(onValue)) {
        fail(line, QStringLiteral("field %1 on its value would not cover the pointer: %2").arg(id, where)); return;
      }
      if (covers(field)) {
        fail(line, QStringLiteral("field %1 covers the pointer: %2").arg(id, where)); return;
      }
    } else {
      if (sketch::crossesInk(field, ink)) {
        fail(line, QStringLiteral("field %1 crosses the preview: %2").arg(id, where)); return;
      }
      if (covers(field)) {
        fail(line, QStringLiteral("field %1 covers the pointer: %2").arg(id, where)); return;
      }
      if (mode == QLatin1String("leader")) {
        if (!sketch::crossesInk(onValue, ink)) {
          fail(line, QStringLiteral("field %1 on its value would not cross the preview: %2").arg(id, where)); return;
        }
        if (!valuePlace || !sketch::fieldLeader(field, *valuePlace) || QLineF(*valuePlace, shape.textAt).length() > 1.5) {
          fail(line, QStringLiteral("field %1 has no leader to its value: %2").arg(id, where)); return;
        }
      } else if (valuePlace || !field.contains(shape.textAt)) {
        fail(line, QStringLiteral("field %1 is off its value: %2").arg(id, where)); return;
      }
    }
    qInfo().noquote() << QStringLiteral("Sketch field %1 placed %2: %3").arg(id, mode, where);
  } else if (name == QLatin1String("sketch-pixels")) {
    // A click or a move with no button held at view pixels off a sketch
    // point (mm): dx to the right, dy down (mitcad#4283), so that a test
    // draws geometry of a size in the view whatever the zoom.
    const QString phase = a.at(0);
    double c[4] = {0, 0, 0, 0};
    bool numbers = true;
    for (int i = 0; i < 4; ++i) {
      numbers = numbers && toNumber(a.at(i + 1), c[i]);
    }
    if ((phase != QLatin1String("click") && phase != QLatin1String("move")) || !numbers) {
      fail(line, QStringLiteral("sketch-pixels click|move <x> <y> <dx> <dy>")); return;
    }
    const bool move = phase == QLatin1String("move");
    const double x = c[0];
    const double y = c[1];
    const QPoint offset(qRound(c[2]), qRound(c[3]));
    const auto at = std::make_shared<QPoint>();
    const auto settle = std::make_shared<QElapsedTimer>();
    settle->start();
    whenReady(
        [this, x, y, at, settle] { return sketchPlacesSettled(*settle) && sketchPoint(x, y, *at); }, 6,
        QStringLiteral("the app logged no sketch view"),
        [this, move, at, offset] {
          const QPoint to = *at + offset;
          if (move) {
            sendMouse(QEvent::MouseMove, to, Qt::NoButton, Qt::NoButton, Qt::NoModifier);
          } else {
            queueClick(to, Qt::LeftButton, Qt::NoModifier, 1);
          }
        },
        mainWindow);
  } else if (name == QLatin1String("sketch-beside")) {
    // Off the inner edge of the tallest card at that side of the view, the
    // view's own edge without one, at the card's (or the view's) middle.
    auto* controller = mainWindow->findChild<sketch::SketchController*>();
    const QString phase = a.at(0);
    const bool move = phase == QLatin1String("move");
    const bool twice = phase == QLatin1String("dblclick");
    const bool left = a.at(1) == QLatin1String("left");
    double dx = 0;
    double dy = 0;
    if (!controller || (!move && !twice && phase != QLatin1String("click")) ||
        (!left && a.at(1) != QLatin1String("right")) || !toNumber(a.at(2), dx) || !toNumber(a.at(3), dy)) {
      fail(line, QStringLiteral("sketch-beside click|dblclick|move left|right <dx> <dy>, in a sketch")); return;
    }
    const auto settle = std::make_shared<QElapsedTimer>();
    settle->start();
    whenReady(
        [this, settle] { return sketchPlacesSettled(*settle); }, 6, QStringLiteral("the sketch's view did not rest"),
        [this, controller = QPointer<sketch::SketchController>(controller), move, twice, left, dx, dy, line] {
          if (!controller) {
            fail(line, QStringLiteral("sketch-beside: the sketch is gone")); return;
          }
          const QWidget& view = controller->viewer().viewWidget();
          const std::vector<QRect> cards = controller->viewer().coveredRects();
          constexpr int kSideReach = 24; // the cards' margin, doubled (OcctViewer::freeArea)
          QRect beside;
          for (const QRect& card : cards) {
            const bool atSide = left ? card.left() <= kSideReach && card.center().x() < view.width() / 2
                                     : card.right() >= view.width() - kSideReach && card.center().x() > view.width() / 2;
            if (atSide && card.width() < 0.6 * view.width() && card.height() > beside.height()) {
              beside = card;
            }
          }
          const int edge = beside.isEmpty() ? (left ? 0 : view.width()) : (left ? beside.right() + 1 : beside.left());
          const int middle = beside.isEmpty() ? view.height() / 2 : beside.center().y();
          const QPoint at(edge + qRound(dx), middle + qRound(dy));
          if (!view.rect().contains(at) ||
              std::any_of(cards.begin(), cards.end(), [&at](const QRect& card) { return card.contains(at); })) {
            fail(line, QStringLiteral("sketch-beside: %1,%2 is under a card or outside the view")
                           .arg(at.x())
                           .arg(at.y()));
            return;
          }
          const QPoint to = view.mapTo(view.window(), at);
          if (move) {
            sendMouse(QEvent::MouseMove, to, Qt::NoButton, Qt::NoButton, Qt::NoModifier);
          } else {
            queueClick(to, Qt::LeftButton, Qt::NoModifier, twice ? 2 : 1);
          }
        },
        mainWindow);
  } else if (name == QLatin1String("expect-sketch-value-clear")) {
    // The field (with its label) or the value editor whole in the view, off
    // every card over it and below the cards at its top, its whole text
    // showing; `kept-off`: where it was asked to lie it would not be.
    auto* controller = mainWindow->findChild<sketch::SketchController*>();
    const QString id = a.at(0);
    const QString mode = a.at(1);
    if (!controller || (mode != QLatin1String("kept-off") && mode != QLatin1String("clear"))) {
      fail(line, QStringLiteral("expect-sketch-value-clear <field>|editor kept-off|clear, in a sketch")); return;
    }
    const sketch::SketchController::ValueBox box = controller->valueBox(id);
    if (box.field.isEmpty()) {
      fail(line, QStringLiteral("value box %1 is not shown").arg(id)); return;
    }
    const SketchView& view = controller->viewer();
    const QRectF whole(controller->viewer().viewWidget().rect());
    const std::vector<QRect> cards = view.coveredRects();
    // What hides a part of `rect`; empty when nothing does.
    const auto hiddenBy = [&](const QRectF& rect) {
      for (const QRect& card : cards) {
        if (!card.isEmpty() && QRectF(card).intersects(rect)) {
          return card.center().x() < whole.width() / 2.0 ? QStringLiteral("a card at the left")
                                                         : QStringLiteral("a card at the right");
        }
      }
      if (!whole.contains(rect)) {
        return QStringLiteral("the view's edge");
      }
      return rect.top() < view.topCardsBottom() ? QStringLiteral("the cards at the top") : QString();
    };
    const auto text = [](const QRectF& rect) {
      return QStringLiteral("%1,%2 %3x%4").arg(rect.x()).arg(rect.y()).arg(rect.width()).arg(rect.height());
    };
    const QString where =
        QStringLiteral("box at %1, asked at %2, view %3").arg(text(box.field), text(box.asked), text(whole));
    if (const QString by = hiddenBy(box.field); !by.isEmpty()) {
      fail(line, QStringLiteral("value box %1 is hidden by %2: %3").arg(id, by, where)); return;
    }
    if (!box.label.isEmpty()) {
      if (const QString by = hiddenBy(box.label); !by.isEmpty()) {
        fail(line, QStringLiteral("the label of value box %1 is hidden by %2: %3").arg(id, by, text(box.label))); return;
      }
    }
    if (!box.wholeText) {
      fail(line, QStringLiteral("value box %1 does not show its whole text: %2").arg(id, where)); return;
    }
    const QString asked = hiddenBy(box.asked);
    if (mode == QLatin1String("kept-off") && asked.isEmpty()) {
      fail(line, QStringLiteral("nothing would hide value box %1 where it was asked: %2").arg(id, where)); return;
    }
    qInfo().noquote() << QStringLiteral("Sketch value box %1 %2: %3")
                             .arg(id, asked.isEmpty() ? QStringLiteral("clear") : QStringLiteral("kept off ") + asked,
                                  where);
  } else if (name == QLatin1String("expect-sketch-field-cues")) {
    // The field against Point Alignment's marks and guides on show, as many
    // of each as given: `moved`: on its value it would cross one, `clear`:
    // wherever its value is; either way it is off them, the preview and the
    // pointer, over its value or joined to it by a leader. `released`: no
    // cue shows, and it lies where the preview alone puts it.
    auto* controller = mainWindow->findChild<sketch::SketchController*>();
    const QString id = a.at(0);
    const QString mode = a.at(1);
    bool marksGiven = false;
    bool guidesGiven = false;
    const int marks = a.at(2).toInt(&marksGiven);
    const int guides = a.at(3).toInt(&guidesGiven);
    if (!controller || !controller->tool() || !marksGiven || !guidesGiven ||
        (mode != QLatin1String("moved") && mode != QLatin1String("clear") && mode != QLatin1String("released"))) {
      fail(line, QStringLiteral("expect-sketch-field-cues <field> moved|clear|released <marks> <guides>, with a "
                                "drawing tool"));
      return;
    }
    whenReady(
        [this, controller = QPointer<sketch::SketchController>(controller), id, mode, marks, guides] {
          if (!controller || !controller->tool()) {
            m_waitDetail = QStringLiteral("no drawing tool runs");
            return false;
          }
          sketch::ToolPreview preview;
          controller->tool()->paint(preview);
          const auto found = std::find_if(preview.fieldDimensions.begin(), preview.fieldDimensions.end(),
                                          [&id](const auto& value) { return value.field == id; });
          const QRectF field = controller->fieldRect(id);
          if (found == preview.fieldDimensions.end() || field.isEmpty()) {
            m_waitDetail = QStringLiteral("it is not shown with a dimension preview");
            return false;
          }
          const sketch::Projection projection{[controller](const sketch::V2& p) { return controller->toScreen(p); },
                                              controller->pixel(), controller->faceBend()};
          const auto shape = sketch::dimensionShape(found->dimension, found->model, projection, QString());
          if (!shape.valid) {
            m_waitDetail = QStringLiteral("its dimension cannot be drawn");
            return false;
          }
          const QRectF onValue(shape.textAt - QPointF(field.width() / 2.0, field.height() / 2.0), field.size());
          const sketch::PreviewInk ink = drawnInk(*controller, preview);
          const sketch::AlignmentCues cues = controller->alignmentCues();
          const sketch::PreviewInk cueInk = sketch::cueInk(cues);
          const QPointF pointer = controller->cursor();
          const int marksShown = static_cast<int>(cues.sources.size());
          const int guidesShown = static_cast<int>(cues.guides.size());
          const QString where =
              QStringLiteral("field at %1,%2 %3x%4, its value at %5,%6, the pointer at %7,%8, %9 mark(s), %10 guide(s)")
                  .arg(field.x()).arg(field.y()).arg(field.width()).arg(field.height())
                  .arg(shape.textAt.x(), 0, 'f', 1).arg(shape.textAt.y(), 0, 'f', 1)
                  .arg(pointer.x(), 0, 'f', 1).arg(pointer.y(), 0, 'f', 1)
                  .arg(marksShown).arg(guidesShown);
          const auto no = [this, &where](const QString& what) {
            m_waitDetail = what + QStringLiteral(": ") + where;
            return false;
          };
          if (marksShown != marks || guidesShown != guides) {
            return no(QStringLiteral("other cues show"));
          }
          if (mode == QLatin1String("released")) {
            const auto& curves = found->model.curves;
            if (curves.empty() || curves.front().curve.type != sketch::Curve2::Type::Line) {
              return no(QStringLiteral("released takes a length"));
            }
            const QPointF outward = shape.textAt - controller->toScreen(curves.front().curve.middle());
            const QRectF alone = sketch::clearOfInk(onValue, outward, ink, sketch::kFieldInkPadding,
                                                    sketch::kFieldInkMoveLimit * field.height());
            if (QLineF(alone.center(), field.center()).length() > 3.0) {
              return no(QStringLiteral("it is not where the preview alone puts it"));
            }
          } else {
            if (sketch::crossesInk(field, cueInk)) {
              return no(QStringLiteral("it covers a mark or a guide"));
            }
            if (sketch::crossesInk(field, ink)) {
              return no(QStringLiteral("it crosses the preview"));
            }
            if (field.adjusted(-12, -12, 12, 12).contains(pointer)) {
              return no(QStringLiteral("it covers the pointer"));
            }
            if (mode == QLatin1String("moved") && !sketch::crossesInk(onValue, cueInk)) {
              return no(QStringLiteral("on its value it would cover no mark and no guide"));
            }
            const std::optional<QPointF> valuePlace = controller->fieldValuePlace(id);
            if (!valuePlace && !field.adjusted(-1.5, -1.5, 1.5, 1.5).contains(shape.textAt)) {
              return no(QStringLiteral("it is off its value without a leader"));
            }
          }
          qInfo().noquote() << QStringLiteral("Sketch field %1 cues %2: %3").arg(id, mode, where);
          return true;
        },
        6, QStringLiteral("field %1 is not %2 against the alignment cues").arg(id, mode));
  } else if (name == QLatin1String("sketch-drag-pixels")) {
    // sketch-drag-pixels <x> <y> <dx> <dy> <x2> <y2> (mitcad#5778): a left
    // drag pressed at view pixels off the sketch point (x, y) (mm; dx to
    // the right, dy down, as sketch-pixels) and released at the sketch
    // point (x2, y2), with the moves between that sketch-drag gives: a
    // press within or beyond the pick distance along a curve from its end,
    // whatever the zoom.
    double c[6] = {0, 0, 0, 0, 0, 0};
    for (int i = 0; i < 6; ++i) {
      if (!toNumber(a.at(i), c[i])) {
        fail(line, QStringLiteral("sketch-drag-pixels <x> <y> <dx> <dy> <x2> <y2>"));
        return;
      }
    }
    const double x1 = c[0];
    const double y1 = c[1];
    const QPoint offset(qRound(c[2]), qRound(c[3]));
    const double x2 = c[4];
    const double y2 = c[5];
    const auto from = std::make_shared<QPoint>();
    const auto to = std::make_shared<QPoint>();
    const auto settle = std::make_shared<QElapsedTimer>();
    settle->start();
    whenReady(
        [this, x1, y1, x2, y2, from, to, settle] {
          return sketchPlacesSettled(*settle) && sketchPoint(x1, y1, *from) && sketchPoint(x2, y2, *to);
        },
        6, QStringLiteral("the app logged no sketch view"),
        [this, from, to, offset] { queueDrag(*from + offset, *to, Qt::LeftButton, Qt::NoModifier); }, mainWindow);
  } else if (name == QLatin1String("expect-profiles")) {
    double count = 0;
    if (!toNumber(a.at(0), count) || count < 0 || count != std::floor(count)) {
      fail(line, QStringLiteral("expect-profiles <nonnegative-count>")); return;
    }
    whenReady([this, count] {
      auto* view = qobject_cast<OcctViewer*>(viewer());
      return view && view->profileCount() == static_cast<std::size_t>(count);
    }, 6, QStringLiteral("expected %1 displayed profiles").arg(count));
  } else if (name == QLatin1String("drawing-sheet-hold")) {
    // A left press held still at a drawing sheet's point (mm) until the
    // sheet's pick list opens, then let go there (mitcad#3175), as
    // hold-logged holds one at a logged place.
    double x = 0;
    double y = 0;
    if (!toNumber(a.at(0), x) || !toNumber(a.at(1), y)) {
      fail(line, QStringLiteral("drawing-sheet-hold <x> <y>")); return;
    }
    const auto at = std::make_shared<QPoint>();
    whenReady([this, x, y, at] { return drawingSheetPoint(x, y, *at); }, 6,
              QStringLiteral("the app logged no drawing sheet view"),
              [this, at] {
      sendMouse(QEvent::MouseMove, *at, Qt::NoButton, Qt::NoButton, Qt::NoModifier);
      const int since = lineCount();
      const auto held = std::make_shared<QElapsedTimer>();
      queue([this, at, held] {
        held->start();
        sendMouse(QEvent::MouseButtonPress, *at, Qt::LeftButton, Qt::LeftButton, Qt::NoModifier);
      });
      queueHoldRelease(*at, since, 3000, held);
    }, mainWindow);
  } else if (name == QLatin1String("sketch-pointer") || name == QLatin1String("drawing-sheet-pointer")) {
    const bool sheet = name == QLatin1String("drawing-sheet-pointer");
    const QString phase = a.at(0);
    double x = 0;
    double y = 0;
    // Modifiers held on this event only (mitcad#1538: Shift during a
    // point's drag turns its snapping off).
    Qt::KeyboardModifiers held = Qt::NoModifier;
    if ((phase != QLatin1String("press") && phase != QLatin1String("move") && phase != QLatin1String("release")) ||
        !toNumber(a.at(1), x) || !toNumber(a.at(2), y) || (a.size() > 3 && !parseModifiers(a.at(3), held))) {
      fail(line, QStringLiteral("%1 press|move|release <x> <y> [mods]").arg(name)); return;
    }
    const auto at = std::make_shared<QPoint>();
    // A press at the sketch's places as the view rests, as sketch-click
    // (mitcad#3510); the drag's moves and its release go on from there.
    const bool settles = !sheet && phase == QLatin1String("press");
    const auto settle = std::make_shared<QElapsedTimer>();
    settle->start();
    whenReady(
        [this, sheet, x, y, at, settles, settle] {
          if (sheet) {
            return drawingSheetPoint(x, y, *at);
          }
          return (!settles || sketchPlacesSettled(*settle)) && sketchPoint(x, y, *at);
        },
        6, sheet ? QStringLiteral("the app logged no drawing sheet view") : QStringLiteral("the app logged no sketch view"),
        [this, phase, at, held] {
      if (phase == QLatin1String("press")) {
        sendMouse(QEvent::MouseMove, *at, Qt::NoButton, Qt::NoButton, held);
        sendMouse(QEvent::MouseButtonPress, *at, Qt::LeftButton, Qt::LeftButton, held);
      } else if (phase == QLatin1String("move")) {
        sendMouse(QEvent::MouseMove, *at, Qt::NoButton, Qt::LeftButton, held);
      } else {
        sendMouse(QEvent::MouseButtonRelease, *at, Qt::LeftButton, Qt::NoButton, held);
      }
    }, mainWindow);
  } else if (name == QLatin1String("input-on-job")) {
    auto* window = qobject_cast<MainWindow*>(mainWindow);
    const bool release = a.at(1) == QLatin1String("release");
    double x = 0;
    double y = 0;
    QPoint at;
    if (!window || !m_jobInputLabel.isEmpty() || (!release && a.at(1) != QLatin1String("escape")) ||
        a.size() != (release ? 4 : 2) ||
        (release && (!toNumber(a.at(2), x) || !toNumber(a.at(3), y) || !sketchPoint(x, y, at)))) {
      fail(line, QStringLiteral("input-on-job <label> release <x> <y>|escape requires a document, no armed input "
                                "and for a release a sketch view"));
      return;
    }
    m_jobInputLabel = a.at(0);
    m_jobInputLine = line;
    m_jobInputConnection = connect(
        &window->documentSession(), &DocumentSession::jobStarted, this,
        [this, guard = QPointer<MainWindow>(window), release, at, line](const QString& started, const QString&) {
          if (started != m_jobInputLabel) return;
          QObject::disconnect(m_jobInputConnection);
          const QString label = std::exchange(m_jobInputLabel, QString());
          // A timer due at once: the first turn of the wait's event loop,
          // which the job outlasts (MITCAD_TEST_JOB_SLEEP_MS).
          QTimer::singleShot(0, this, [this, guard, release, at, line, label] {
            if (!guard || !guard->modelBusy()) {
              fail(line, QStringLiteral("the armed input came after the job '%1'").arg(label));
              return;
            }
            qInfo().noquote() << QStringLiteral("Test input during %1 (busy): %2")
                                     .arg(label, release ? QStringLiteral("release") : QStringLiteral("Esc"));
            if (release) {
              sendMouse(QEvent::MouseButtonRelease, at, Qt::LeftButton, Qt::NoButton, Qt::NoModifier);
            } else {
              KeyPress press;
              press.key = Qt::Key_Escape;
              sendKey(press);
            }
          });
        });
  } else if (name == QLatin1String("key-after-job")) {
    auto* window = qobject_cast<MainWindow*>(mainWindow);
    KeyPress press;
    QString error;
    if (!window || !m_jobInputLabel.isEmpty()) {
      fail(line, QStringLiteral("key-after-job <label> <key> requires a document and no armed input"));
      return;
    }
    if (!parseKeySpec(a.at(1), press.key, press.modifiers, press.text, error)) {
      fail(line, error);
      return;
    }
    m_jobInputLabel = a.at(0);
    m_jobInputLine = line;
    m_jobInputConnection = connect(
        &window->documentSession(), &DocumentSession::jobFinished, this,
        [this, press, spec = a.at(1)](const QString& finished, bool, const QString&) {
          if (finished != m_jobInputLabel) return;
          QObject::disconnect(m_jobInputConnection);
          m_jobInputLabel.clear();
          // Posted while the job ends: before the calls that wait for the
          // idle model, which are posted after this signal.
          QTimer::singleShot(0, this, [this, press, spec, finished] {
            qInfo().noquote() << QStringLiteral("Test key as %1 ended: %2").arg(finished, spec);
            sendKey(press);
          });
        });
  } else if (name == QLatin1String("sketch-click") || name == QLatin1String("sketch-dblclick") ||
             name == QLatin1String("sketch-click-now") || name == QLatin1String("sketch-drag") ||
             name == QLatin1String("sketch-move") || name == QLatin1String("drawing-sheet-click") ||
             name == QLatin1String("drawing-sheet-move") || name == QLatin1String("drawing-sheet-dblclick") ||
             name == QLatin1String("drawing-sheet-click-now")) {
    // drawing-sheet-click: a click at a drawing sheet's point (mm), as
    // sketch-click at a sketch's (mitcad#1841); drawing-sheet-move: a move
    // there with no button held, as sketch-move (mitcad#4184: Alt while a
    // sheet tool follows the pointer); drawing-sheet-click-now: the click
    // without waiting for the model (mitcad#5262).
    // drawing-sheet-dblclick: a double-click there (mitcad#4744: Edit Text
    // on a drafting text).
    const bool sheet = name == QLatin1String("drawing-sheet-click") || name == QLatin1String("drawing-sheet-move") ||
                       name == QLatin1String("drawing-sheet-click-now") || name == QLatin1String("drawing-sheet-dblclick");
    const bool drag = name == QLatin1String("sketch-drag");
    const bool move = name == QLatin1String("sketch-move") || name == QLatin1String("drawing-sheet-move");
    const int clicks =
        name == QLatin1String("sketch-dblclick") || name == QLatin1String("drawing-sheet-dblclick") ? 2 : 1;
    double c[4] = {0, 0, 0, 0};
    const int count = drag ? 4 : 2;
    for (int i = 0; i < count; ++i) {
      if (!toNumber(a.at(i), c[i])) {
        fail(line, QStringLiteral("'%1' is not a sketch coordinate").arg(a.at(i)));
        return;
      }
    }
    Qt::MouseButton button = Qt::LeftButton;
    Qt::KeyboardModifiers modifiers;
    QString error;
    if (!drag && !parseMouseOptions(a, 2, button, modifiers, error)) {
      fail(line, error);
      return;
    }
    const auto from = std::make_shared<QPoint>();
    const auto to = std::make_shared<QPoint>();
    const double x1 = c[0];
    const double y1 = c[1];
    const double x2 = c[2];
    const double y2 = c[3];
    // The sketch's places as the view rests (mitcad#3510).
    const auto settle = std::make_shared<QElapsedTimer>();
    settle->start();
    whenReady(
        [this, sheet, drag, x1, y1, x2, y2, from, to, settle] {
          if (sheet) {
            return drawingSheetPoint(x1, y1, *from);
          }
          return sketchPlacesSettled(*settle) && sketchPoint(x1, y1, *from) && (!drag || sketchPoint(x2, y2, *to));
        },
        6, sheet ? QStringLiteral("the app logged no drawing sheet view") : QStringLiteral("the app logged no sketch view"),
        [this, sheet, x1, y1, drag, move, clicks, from, to, button, modifiers] {
          if (drag) {
            queueDrag(*from, *to, Qt::LeftButton, Qt::NoModifier);
          } else if (move) {
            // Modifiers on this move only (mitcad#4101: Alt while a tool
            // places a point).
            sendMouse(QEvent::MouseMove, *from, Qt::NoButton, Qt::NoButton, modifiers);
          } else if (sheet) {
            queueSheetClick(x1, y1, *from, button, modifiers, clicks);
          } else {
            queueClick(*from, button, modifiers, clicks);
          }
        },
        mainWindow);
  } else if (name == QLatin1String("drawing-sheet-drag")) {
    // A drag between two drawing sheet points (mm), with the moves between
    // that `drag` gives (MITCAD_TEST_DRAG_STEPS), by any button: the
    // middle button's pans the sheet (mitcad#3390).
    double c[4] = {0, 0, 0, 0};
    for (int i = 0; i < 4; ++i) {
      if (!toNumber(a.at(i), c[i])) {
        fail(line, QStringLiteral("'%1' is not a sheet coordinate").arg(a.at(i)));
        return;
      }
    }
    Qt::MouseButton button = Qt::LeftButton;
    Qt::KeyboardModifiers modifiers;
    QString error;
    if (!parseMouseOptions(a, 4, button, modifiers, error)) {
      fail(line, error);
      return;
    }
    const auto from = std::make_shared<QPoint>();
    const auto to = std::make_shared<QPoint>();
    const double x1 = c[0];
    const double y1 = c[1];
    const double x2 = c[2];
    const double y2 = c[3];
    whenReady([this, x1, y1, x2, y2, from, to] {
      return drawingSheetPoint(x1, y1, *from) && drawingSheetPoint(x2, y2, *to);
    }, 6, QStringLiteral("the app logged no drawing sheet view"), [this, from, to, button, modifiers] {
      queueDrag(*from, *to, button, modifiers);
    }, mainWindow);
  } else if (name == QLatin1String("drawing-sheet-wheel")) {
    // <count> wheel events of <notches> at a drawing sheet point (mm), one
    // per tick (mitcad#3390), as wheel-burst gives them over the 3D view.
    double x = 0;
    double y = 0;
    double notches = 0;
    double count = 1;
    if (!toNumber(a.at(0), x) || !toNumber(a.at(1), y) || !toNumber(a.at(2), notches) ||
        (a.size() > 3 && (!toNumber(a.at(3), count) || count < 1))) {
      fail(line, QStringLiteral("drawing-sheet-wheel <x> <y> <notches> [count]"));
      return;
    }
    const auto at = std::make_shared<QPoint>();
    whenReady([this, x, y, at] { return drawingSheetPoint(x, y, *at); }, 6,
              QStringLiteral("the app logged no drawing sheet view"), [this, at, notches, count] {
      const QPoint point = *at;
      queue([this, point] { sendMouse(QEvent::MouseMove, point, Qt::NoButton, Qt::NoButton, Qt::NoModifier); });
      for (int i = 0; i < qRound(count); ++i) {
        queue([this, point, notches] { sendWheel(point, qRound(notches), Qt::NoModifier); });
      }
    }, mainWindow);
  } else if (name == QLatin1String("drawing-sheet-context-menu")) {
    // A real context-menu event at a drawing sheet point (mm), then its
    // entry chosen or the menu cancelled, as context-menu-logged does at a
    // logged place: the blank sheet's menu (Paste where it was opened) has
    // no logged place (mitcad#3651). A posted right click opens no menu.
    if (mac::test::active()) {
      fail(line, QStringLiteral("drawing-sheet-context-menu requires the Qt frontend"));
      return;
    }
    double x = 0;
    double y = 0;
    if (!toNumber(a.at(0), x) || !toNumber(a.at(1), y)) {
      fail(line, QStringLiteral("drawing-sheet-context-menu <x> <y> cancel|item takes sheet millimetres"));
      return;
    }
    const auto at = std::make_shared<QPoint>();
    const auto receiver = std::make_shared<QPointer<QWidget>>();
    whenReady([this, x, y, at, receiver] {
      QWidget* top = topWindow();
      if (TestSync::settling() || top == nullptr || !drawingSheetPoint(x, y, *at)) return false;
      QWidget* window = cardAt(*at);
      if (window == nullptr) window = top;
      const QPoint global = top->mapToGlobal(*at);
      *receiver = window->childAt(window->mapFromGlobal(global));
      return *receiver && (*receiver)->isVisible() && (*receiver)->isEnabled() &&
          (*receiver)->visibleRegion().contains((*receiver)->mapFromGlobal(global));
    }, 6, QStringLiteral("no visible drawing sheet at the context-menu point"),
    [this, at, receiver, choice = a.at(2), line] {
      queue([this, at, receiver, line] {
        if (!*receiver || topWindow() == nullptr) {
          fail(line, QStringLiteral("the context-menu target was destroyed"));
          return;
        }
        const QPoint global = topWindow()->mapToGlobal(*at);
        sendMouse(QEvent::MouseMove, *at, Qt::NoButton, Qt::NoButton, Qt::NoModifier);
        QContextMenuEvent event(QContextMenuEvent::Mouse, (*receiver)->mapFromGlobal(global), global);
        QCoreApplication::sendEvent(receiver->data(), &event);
      });
      // The menu's nested loop runs the next queued step, as for
      // context-menu-logged.
      queue([this, choice, line] {
        const bool cancel = choice == QStringLiteral("cancel");
        run(Step{line, {}, cancel ? QStringLiteral("key") : QStringLiteral("popup"),
                 {cancel ? QStringLiteral("Escape") : choice}});
      });
    }, mainWindow);

    // --- Commands, menus and buttons
  } else if (name == QLatin1String("sketch-click-under-tooltip")) {
    // sketch-click-under-tooltip <regex> <x1> <y1> <x2> <y2>: the pointer
    // rests on the place the last line matching <regex> logs ("Dimension
    // k1 text at x,y") until its tooltip shows, then clicks once on the
    // sketch segment from (x1, y1) to (x2, y2) (mm) where that tooltip
    // covers it (mitcad#4105: a click on geometry under a 3D view's tip).
    // The rest, the move onto the segment and the press follow at once, as
    // a quick click does, before Qt hides a tip the move leaves; the press
    // and the release go where the platform's pointer sends them: to the
    // tooltip's window when that window takes the pointer, else to the
    // view. Logs "TestDriver: press under the tooltip at x,y goes to the
    // view" (or "... to the tooltip").
    QRegularExpression rest(a.at(0));
    if (!rest.isValid()) {
      fail(line, QStringLiteral("bad regular expression '%1': %2").arg(a.at(0), rest.errorString()));
      return;
    }
    double c[4] = {0, 0, 0, 0};
    for (int i = 0; i < 4; ++i) {
      if (!toNumber(a.at(i + 1), c[i])) {
        fail(line, QStringLiteral("'%1' is not a sketch coordinate").arg(a.at(i + 1)));
        return;
      }
    }
    const auto hover = std::make_shared<QPoint>();
    whenReady([this, rest, c, hover] {
      QPoint origin;
      if (!sketchPoint(c[0], c[1], origin)) {
        m_waitDetail = QStringLiteral("no sketch view logged");
        return false;
      }
      return loggedPoint(rest, 0, *hover);
    }, 6, QStringLiteral("no place logged for '%1'").arg(a.at(0)), [this, c, hover, line] {
      const auto at = std::make_shared<QPoint>();
      const auto pressedTip = std::make_shared<QPointer<QWidget>>();
      const auto tipTookPress = std::make_shared<bool>(false);
      queue([this, c, hover, at, pressedTip, tipTookPress, line] {
        QPoint from;
        QPoint to;
        if (!sketchPoint(c[0], c[1], from) || !sketchPoint(c[2], c[3], to)) {
          fail(line, QStringLiteral("no sketch view logged"));
          return;
        }
        // The pointer comes from the segment's far end (off the item, a tip
        // there closes) and rests on the item: its tooltip shows afresh.
        sendMouse(QEvent::MouseMove, to, Qt::NoButton, Qt::NoButton, Qt::NoModifier);
        sendMouse(QEvent::MouseMove, *hover, Qt::NoButton, Qt::NoButton, Qt::NoModifier);
        const auto clickUnder = [this, from, to, at, pressedTip, tipTookPress, line] {
          QWidget* top = topWindow();
          QWidget* shown = shownTooltipWindow();
          if (top == nullptr || shown == nullptr) {
            fail(line, QStringLiteral("no window"));
            return;
          }
          // The tip in window pixels, a little inside its border.
          const QRect covered = QRect(top->mapFromGlobal(shown->pos()), shown->size()).adjusted(3, 3, -3, -3);
          qInfo().noquote() << QStringLiteral("TestDriver: tooltip at %1,%2 %3x%4")
                                   .arg(covered.x() - 3)
                                   .arg(covered.y() - 3)
                                   .arg(shown->width())
                                   .arg(shown->height());
          // The part of the segment the tip covers, in steps of a pixel: its
          // middle.
          const QPointF a0(from);
          const QPointF a1(to);
          const double length = std::hypot(a1.x() - a0.x(), a1.y() - a0.y());
          const int steps = std::max(1, static_cast<int>(std::ceil(length)));
          int first = -1;
          int last = -1;
          for (int i = 0; i <= steps; ++i) {
            const QPointF p = a0 + (a1 - a0) * (static_cast<double>(i) / steps);
            if (covered.contains(p.toPoint())) {
              if (first < 0) {
                first = i;
              }
              last = i;
            }
          }
          if (first < 0) {
            fail(line, QStringLiteral("the segment from %1,%2 to %3,%4 misses the tooltip at %5,%6 %7x%8")
                           .arg(from.x())
                           .arg(from.y())
                           .arg(to.x())
                           .arg(to.y())
                           .arg(covered.x())
                           .arg(covered.y())
                           .arg(covered.width())
                           .arg(covered.height()));
            return;
          }
          *at = (a0 + (a1 - a0) * ((first + last) / 2.0 / steps)).toPoint();
          // At once onto the segment, and pressed there.
          sendMouse(QEvent::MouseMove, *at, Qt::NoButton, Qt::NoButton, Qt::NoModifier);
          if (pressUnderTooltip(*at, line, *pressedTip, *tipTookPress)) {
            queue([this, at, pressedTip, tipTookPress] { releaseUnderTooltip(*at, *pressedTip, *tipTookPress); });
          }
        };
        whenReady([] { return shownTooltipWindow() != nullptr; }, kTooltipShowSeconds,
                  QStringLiteral("no tooltip shows where the pointer rests at %1,%2").arg(hover->x()).arg(hover->y()),
                  clickUnder);
      });
    }, mainWindow);
  } else if (name == QLatin1String("click-under-tooltip")) {
    // click-under-tooltip <place>: the pointer rests on <place> until the
    // 3D view's tooltip there shows, then clicks once in the middle of the
    // tooltip, at once after the move there (mitcad#4105: a click on
    // geometry under a tip of a shown dimension, a measurement readout's
    // row, a comment pin or the Center of Mass marker). <place> is a
    // regular expression of a logged place ("Comment pin C1 at x,y", in
    // the window) or a model point "x,y,z" (mm) in the view. The rest is a
    // move there and the tooltip request Qt sends after the hover delay
    // (tooltip-logged), the press and the release go where the platform
    // sends them (pressUnderTooltip). What the click picked is the
    // script's to wait for.
    const QString place = a.at(0);
    static const QRegularExpression pointForm(
        QStringLiteral("^\\s*(-?[0-9.]+)\\s*,\\s*(-?[0-9.]+)\\s*,\\s*(-?[0-9.]+)\\s*$"));
    const QRegularExpressionMatch pointMatch = pointForm.match(place);
    QRegularExpression rest;
    std::optional<gp_Pnt> modelPoint;
    if (pointMatch.hasMatch()) {
      modelPoint = gp_Pnt(pointMatch.captured(1).toDouble(), pointMatch.captured(2).toDouble(),
                          pointMatch.captured(3).toDouble());
    } else {
      rest = QRegularExpression(place);
      if (!rest.isValid()) {
        fail(line, QStringLiteral("bad regular expression '%1': %2").arg(place, rest.errorString()));
        return;
      }
    }
    const auto hover = std::make_shared<QPoint>();
    whenReady([this, rest, modelPoint, hover] {
      if (!modelPoint) {
        return loggedPoint(rest, 0, *hover);
      }
      auto* view = qobject_cast<OcctViewer*>(viewer());
      QWidget* top = topWindow();
      if (view == nullptr || top == nullptr) {
        m_waitDetail = QStringLiteral("no 3D view");
        return false;
      }
      view->settleCamera();
      const QPointF inView = view->toWidgetF(*modelPoint);
      if (!QRectF(view->rect()).contains(inView)) {
        m_waitDetail = QStringLiteral("the point is outside the view");
        return false;
      }
      *hover = view->mapTo(top, inView.toPoint());
      return true;
    }, 6, QStringLiteral("no place found for '%1'").arg(place), [this, hover, line] {
      const auto at = std::make_shared<QPoint>();
      const auto pressedTip = std::make_shared<QPointer<QWidget>>();
      const auto tipTookPress = std::make_shared<bool>(false);
      queue([this, hover, at, pressedTip, tipTookPress, line] {
        QWidget* design = topWindow();
        if (design == nullptr) {
          fail(line, QStringLiteral("no window"));
          return;
        }
        // The rest: the move, then the tooltip request after the delay.
        sendMouse(QEvent::MouseMove, *hover, Qt::NoButton, Qt::NoButton, Qt::NoModifier);
        if (QWidget* receiver = m_pointerTarget.data(); receiver != nullptr) {
          const QPoint global = design->mapToGlobal(*hover);
          QHelpEvent help(QEvent::ToolTip, receiver->mapFromGlobal(global), global);
          QCoreApplication::sendEvent(receiver, &help);
        }
        const auto clickUnder = [this, at, pressedTip, tipTookPress, line] {
          QWidget* top = topWindow();
          QWidget* shown = shownTooltipWindow();
          if (top == nullptr || shown == nullptr) {
            fail(line, QStringLiteral("no window"));
            return;
          }
          const QRect covered(top->mapFromGlobal(shown->pos()), shown->size());
          qInfo().noquote() << QStringLiteral("TestDriver: tooltip at %1,%2 %3x%4")
                                   .arg(covered.x())
                                   .arg(covered.y())
                                   .arg(covered.width())
                                   .arg(covered.height());
          // The tip's middle: whatever the view shows there is under it.
          *at = covered.center();
          sendMouse(QEvent::MouseMove, *at, Qt::NoButton, Qt::NoButton, Qt::NoModifier);
          if (pressUnderTooltip(*at, line, *pressedTip, *tipTookPress)) {
            queue([this, at, pressedTip, tipTookPress] { releaseUnderTooltip(*at, *pressedTip, *tipTookPress); });
          }
        };
        whenReady([] { return shownTooltipWindow() != nullptr; }, kTooltipShowSeconds,
                  QStringLiteral("no tooltip shows where the pointer rests at %1,%2").arg(hover->x()).arg(hover->y()),
                  clickUnder);
      });
    }, mainWindow);
  } else if (name == QLatin1String("expect-sketch-tool-glyph")) {
    // expect-sketch-tool-glyph <constraint>|none: the constraint symbol the
    // active drawing tool's preview shows at the cursor (horizontal,
    // vertical, ...), or none (mitcad#5470).
    auto* controller = mainWindow->findChild<sketch::SketchController*>();
    if (!controller || !controller->tool()) {
      fail(line, QStringLiteral("expected an active sketch drawing tool")); return;
    }
    sketch::ToolPreview preview;
    controller->tool()->paint(preview);
    const QString shown = preview.glyph.isEmpty() ? QStringLiteral("none") : preview.glyph;
    if (shown != a.at(0)) {
      fail(line, QStringLiteral("the tool's preview shows %1, expected %2").arg(shown, a.at(0))); return;
    }
    qInfo().noquote() << QStringLiteral("Sketch tool glyph: %1").arg(shown);
  } else if (name == QLatin1String("expect-sheet-ink") || name == QLatin1String("expect-drafting-ink") ||
             name == QLatin1String("expect-sheet-color") || name == QLatin1String("expect-drafting-color")) {
    // expect-drafting-ink (mitcad#4737): the same in a picture
    // screenshot-widget draftingCanvas saved, at points of the model space
    // (its units), placed through the drawing area's logged place
    // ("Drafting view origin <x>,<y> scale <pixels per unit>", in the
    // window).
    // expect-sheet-color and expect-drafting-color <png> <#rrggbb> <least>
    // <most> <x,y> <x,y>... (mitcad#5227): the same with a color in the
    // place of the ink: a step counts where a pixel within 2 logical pixels
    // is within 48 of <#rrggbb> in each of red, green and blue (white ink
    // on a dark background, the background chosen beside a line); in the
    // drawing area also two neighbouring pixels, less the background once
    // (a line between two pixel rows, mitcad#5347).
    const bool drafting =
        name == QLatin1String("expect-drafting-ink") || name == QLatin1String("expect-drafting-color");
    const bool colored = name == QLatin1String("expect-sheet-color") || name == QLatin1String("expect-drafting-color");
    // A copy of the step's words, its color taken out below.
    QStringList words = a;
    QColor wanted;
    if (colored) {
      wanted = QColor(words.at(1));
      if (!wanted.isValid()) {
        fail(line, QStringLiteral("%1 <png> <#rrggbb> <least %> <most %> <x,y> <x,y>..., not '%2'")
                       .arg(name, words.join(QLatin1Char(' '))));
        return;
      }
      // The rest as expect-sheet-ink's.
      words.removeAt(1);
    }
    // expect-sheet-ink <png> <least> <most> <x,y> <x,y>... (mitcad#4734):
    // the share (%) of the pixel steps along the polyline through those
    // drawing sheet points (mm) where the picture screenshot-widget
    // drawingSheet saved shows ink, a pixel within 2 logical pixels darker
    // than the white paper (grey below 160), is from <least> to <most>. A
    // sheet point goes into the picture through the sheet's logged place
    // (in the window) and where screenshot-widget cut the window's picture.
    double least = 0.0;
    double most = 0.0;
    if (!toNumber(words.at(1), least) || !toNumber(words.at(2), most) || least < 0.0 || most > 100.0 || least > most) {
      fail(line, QStringLiteral("expect-sheet-ink <png> <least %> <most %> <x,y> <x,y>..., not '%1'")
                     .arg(words.join(QLatin1Char(' '))));
      return;
    }
    const QImage picture(words.at(0));
    QWidget* sheet =
        namedWidget(mainWindow, drafting ? QStringLiteral("draftingCanvas") : QStringLiteral("drawingSheet"));
    QWidget* top = mainWindow != nullptr ? mainWindow->window() : nullptr;
    if (picture.isNull() || sheet == nullptr || !sheet->isVisible() || top == nullptr) {
      fail(line, QStringLiteral("%1 needs the picture %2 and the drawing's %3 shown")
                     .arg(name, words.at(0), drafting ? QStringLiteral("model space") : QStringLiteral("sheet")));
      return;
    }
    static const QRegularExpression draftingPlace(
        QStringLiteral("^Drafting view origin ([-0-9.eE+]+),([-0-9.eE+]+) scale ([-0-9.eE+]+)"));
    QRegularExpressionMatch placed;
    if (drafting && findLastLine(draftingPlace, 0, nullptr, &placed) < 0) {
      fail(line, QStringLiteral("the Model tab's drawing area has logged no place"));
      return;
    }
    // As saveScreenshot cuts it: the widget's area in the window, in the
    // picture's device pixels.
    const QRect area =
        QRect(top->mapFromGlobal(sheet->mapToGlobal(QPoint(0, 0))), sheet->size()).intersected(top->rect());
    if (area.isEmpty()) {
      fail(line, QStringLiteral("the drawing's sheet is not in its window"));
      return;
    }
    const double scale = static_cast<double>(picture.width()) / area.width();
    std::vector<QPointF> path;
    for (qsizetype i = 3; i < words.size(); ++i) {
      const QStringList xy = words.at(i).split(QLatin1Char(','));
      double x = 0.0;
      double y = 0.0;
      if (xy.size() != 2 || !toNumber(xy.at(0).trimmed(), x) || !toNumber(xy.at(1).trimmed(), y)) {
        fail(line, QStringLiteral("'%1' is not a sheet point x,y (mm)").arg(words.at(i)));
        return;
      }
      QPoint at;
      if (drafting) {
        const double pixels = placed.captured(3).toDouble();
        at = QPoint(qRound(placed.captured(1).toDouble() + x * pixels),
                    qRound(placed.captured(2).toDouble() - y * pixels));
      } else if (!drawingSheetPoint(x, y, at)) {
        fail(line, QStringLiteral("the drawing's sheet has logged no place"));
        return;
      }
      path.push_back(QPointF(at - area.topLeft()) * scale);
    }
    const int reach = std::max(1, qRound(2.0 * scale));
    // Ink is what stands out from the background: darker than white
    // paper (grey below 160), or in the Model tab's drawing area on a dark
    // background (the dark theme's, or one chosen) lighter than it by as
    // much (mitcad#5347: the look runs in both themes). The background is
    // read at the picture's top corners, where nothing is drawn.
    int darkBackground = -1; // its grey when dark
    if (drafting && !colored && picture.width() > 2 && picture.height() > 2) {
      const int corners = (qGray(picture.pixel(1, 1)) + qGray(picture.pixel(picture.width() - 2, 1))) / 2;
      darkBackground = corners < 128 ? corners : -1;
    }
    // A thin line that falls between two pixel rows (or columns) is drawn
    // half into each, blended with the background: in the Model tab's
    // drawing area the two together, less the background once, show its
    // color (mitcad#5347: where it falls changes with the layout).
    const bool blended = drafting && colored && picture.width() > 2 && picture.height() > 2;
    const QRgb background = blended ? picture.pixel(1, 1) : QRgb(0);
    const auto shows = [colored, wanted, darkBackground](int red, int green, int blue) {
      if (colored) {
        return std::abs(red - wanted.red()) <= 48 && std::abs(green - wanted.green()) <= 48 &&
               std::abs(blue - wanted.blue()) <= 48;
      }
      const int grey = qGray(red, green, blue);
      return darkBackground >= 0 ? grey > darkBackground + 95 : grey < 160;
    };
    const auto inked = [&picture, reach, blended, background, &shows](int cx, int cy) {
      for (int dy = -reach; dy <= reach; ++dy) {
        for (int dx = -reach; dx <= reach; ++dx) {
          const QPoint q(cx + dx, cy + dy);
          if (!picture.rect().contains(q)) {
            continue;
          }
          const QRgb pixel = picture.pixel(q);
          if (shows(qRed(pixel), qGreen(pixel), qBlue(pixel))) {
            return true;
          }
          if (!blended) {
            continue;
          }
          for (const QPoint next : {QPoint(q.x(), q.y() + 1), QPoint(q.x() + 1, q.y())}) {
            if (!picture.rect().contains(next)) {
              continue;
            }
            const QRgb other = picture.pixel(next);
            if (shows(qRed(pixel) + qRed(other) - qRed(background), qGreen(pixel) + qGreen(other) - qGreen(background),
                      qBlue(pixel) + qBlue(other) - qBlue(background))) {
              return true;
            }
          }
        }
      }
      return false;
    };
    // A step a pixel long along each segment.
    int steps = 0;
    int ink = 0;
    int outside = 0;
    for (std::size_t i = 1; i < path.size(); ++i) {
      const QPointF from = path[i - 1];
      const QPointF to = path[i];
      const int count =
          std::max(1, static_cast<int>(std::ceil(std::hypot(to.x() - from.x(), to.y() - from.y()))));
      for (int k = (i == 1) ? 0 : 1; k <= count; ++k) {
        const QPointF p = from + (to - from) * (static_cast<double>(k) / count);
        const int cx = qRound(p.x());
        const int cy = qRound(p.y());
        if (!picture.rect().contains(cx, cy)) {
          ++outside;
          continue;
        }
        ++steps;
        if (inked(cx, cy)) {
          ++ink;
        }
      }
    }
    const double share = steps > 0 ? 100.0 * ink / steps : 0.0;
    const QString along = words.mid(3).join(QLatin1Char(' '));
    qDebug().noquote() << QStringLiteral("TestDriver: %1 %2 %3: %4 of %5 steps, %6 %, %7 off the picture, along %8")
                              .arg(drafting ? QStringLiteral("drafting") : QStringLiteral("sheet"))
                              .arg(colored ? wanted.name() : QStringLiteral("ink"))
                              .arg(QFileInfo(words.at(0)).fileName())
                              .arg(ink)
                              .arg(steps)
                              .arg(share, 0, 'f', 1)
                              .arg(outside)
                              .arg(along);
    if (steps == 0 || outside > 0) {
      fail(line, QStringLiteral("%1 of the steps along %2 are off the picture").arg(outside).arg(along));
    } else if (share < least || share > most) {
      fail(line, QStringLiteral("%1 % of the steps along %2 show %3, not %4 to %5 %")
                     .arg(share, 0, 'f', 1)
                     .arg(along)
                     .arg(colored ? wanted.name() : QStringLiteral("ink"))
                     .arg(least)
                     .arg(most));
    }
  } else if (name == QLatin1String("drafting-click") || name == QLatin1String("drafting-drag") ||
             name == QLatin1String("drafting-move")) {
    // drafting-click <x> <y> [button] [modifiers], drafting-drag <x1> <y1>
    // <x2> <y2> [button] [modifiers] and drafting-move <x> <y> [modifiers]
    // (mitcad#4739): a click, a drag (with the moves between, as
    // drawing-sheet-drag) and a move with no button held at points of the
    // Model tab's drawing area (the space's units), placed through its
    // logged place ("Drafting view origin <x>,<y> scale <pixels per unit>",
    // in the window).
    const bool drag = name == QLatin1String("drafting-drag");
    const bool move = name == QLatin1String("drafting-move");
    const int count = drag ? 4 : 2;
    double c[4] = {0, 0, 0, 0};
    for (int i = 0; i < count; ++i) {
      if (!toNumber(a.at(i), c[i])) {
        fail(line, QStringLiteral("'%1' is not a point of the model space").arg(a.at(i)));
        return;
      }
    }
    Qt::MouseButton button = Qt::LeftButton;
    Qt::KeyboardModifiers modifiers;
    QString error;
    if (!parseMouseOptions(a, count, button, modifiers, error)) {
      fail(line, error);
      return;
    }
    const auto from = std::make_shared<QPoint>();
    const auto to = std::make_shared<QPoint>();
    const double x1 = c[0];
    const double y1 = c[1];
    const double x2 = c[2];
    const double y2 = c[3];
    whenReady(
        [this, drag, x1, y1, x2, y2, from, to] {
          static const QRegularExpression origin(
              QStringLiteral("^Drafting view origin ([-0-9.eE+]+),([-0-9.eE+]+) scale ([-0-9.eE+]+)"));
          QRegularExpressionMatch placed;
          if (findLastLine(origin, 0, nullptr, &placed) < 0) {
            return false;
          }
          const double ox = placed.captured(1).toDouble();
          const double oy = placed.captured(2).toDouble();
          const double pixels = placed.captured(3).toDouble();
          *from = QPoint(qRound(ox + x1 * pixels), qRound(oy - y1 * pixels));
          if (drag) {
            *to = QPoint(qRound(ox + x2 * pixels), qRound(oy - y2 * pixels));
          }
          return true;
        },
        6, QStringLiteral("the Model tab's drawing area has logged no place"),
        [this, drag, move, from, to, button, modifiers] {
          if (drag) {
            queueDrag(*from, *to, button, modifiers);
          } else if (move) {
            sendMouse(QEvent::MouseMove, *from, Qt::NoButton, Qt::NoButton, modifiers);
          } else {
            queueClick(*from, button, modifiers, 1);
          }
        },
        mainWindow);
  }
}

bool TestDriver::pressUnderTooltip(const QPoint& at, int line, QPointer<QWidget>& pressedTip, bool& tipTookPress) {
  QWidget* top = topWindow();
  if (top == nullptr) {
    fail(line, QStringLiteral("no window"));
    return false;
  }
  const QPoint global = top->mapToGlobal(at);
  const ToolTipPress press = pressOverShownToolTip(global, top);
  const QString place = QStringLiteral("%1,%2").arg(at.x()).arg(at.y());
  switch (press.goes) {
  case ToolTipPress::Goes::NoTip:
    qInfo().noquote() << QStringLiteral("TestDriver: press under the tooltip at %1: no tooltip there").arg(place);
    sendMouse(QEvent::MouseButtonPress, at, Qt::LeftButton, Qt::LeftButton, Qt::NoModifier);
    return true;
  case ToolTipPress::Goes::Through:
    qInfo().noquote() << QStringLiteral("TestDriver: press under the tooltip at %1 goes to the view (%2)")
                             .arg(place, press.how);
    sendMouse(QEvent::MouseButtonPress, at, Qt::LeftButton, Qt::LeftButton, Qt::NoModifier);
    return true;
  case ToolTipPress::Goes::Elsewhere:
    fail(line, QStringLiteral("a press under the tooltip at %1 goes to another window (%2)").arg(place, press.how));
    return false;
  case ToolTipPress::Goes::ToTip:
    break;
  }
  // The tip's window takes the press, as the platform gives it the
  // pointer, and the release after it.
  qInfo().noquote() << QStringLiteral("TestDriver: press under the tooltip at %1 goes to the tooltip (%2)")
                           .arg(place, press.how);
  QWidget* tip = shownTooltipWindow();
  if (tip == nullptr) {
    return true;
  }
  pressedTip = tip;
  tipTookPress = true;
  const QPointF local(tip->mapFromGlobal(global));
  QMouseEvent event(QEvent::MouseButtonPress, local, local, QPointF(global), Qt::LeftButton, Qt::LeftButton,
                    Qt::NoModifier, QPointingDevice::primaryPointingDevice());
  QCoreApplication::sendEvent(tip, &event);
  return true;
}

void TestDriver::releaseUnderTooltip(const QPoint& at, const QPointer<QWidget>& pressedTip, bool tipTookPress) {
  QWidget* top = topWindow();
  if (!tipTookPress) {
    sendMouse(QEvent::MouseButtonRelease, at, Qt::LeftButton, Qt::NoButton, Qt::NoModifier);
  } else if (QWidget* tip = pressedTip.data(); tip != nullptr && top != nullptr) {
    // The release goes where the press went: to the tip, if Qt has not
    // deleted it since.
    const QPoint global = top->mapToGlobal(at);
    const QPointF local(tip->mapFromGlobal(global));
    QMouseEvent release(QEvent::MouseButtonRelease, local, local, QPointF(global), Qt::LeftButton, Qt::NoButton,
                        Qt::NoModifier, QPointingDevice::primaryPointingDevice());
    QCoreApplication::sendEvent(tip, &release);
  }
  // Qt closes a tip on any press: none is left over the view.
  qInfo().noquote() << (shownTooltipWindow() == nullptr ? QStringLiteral("TestDriver: no tooltip after the click")
                                                        : QStringLiteral("TestDriver: a tooltip still shows after the click"));
}

} // namespace mitcad
