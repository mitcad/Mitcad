// SPDX-License-Identifier: MIT
// A model space viewport edited on the sheet (mitcad#5584, app/COMMANDS.md
// "2D drafting: the model space on a sheet"): its panel's Scale (the list
// Plot to Sheet offers, Fit fitting the model's extents into its frame),
// its frame's eight resize handles while it is selected alone (the window
// grows or shrinks about the model, the scale kept: `frame`), its frame
// moved as a view is (`place`), and a double-click inside it entering the
// view: the wheel zooms and a left drag pans the model in its frame
// (`zoom`, `pan`), drawn at once and sent when the wheel rests and the drag
// ends, the frame highlighted, until Esc or a click outside it. Each change
// is one undo step of `drafting_edit_viewport`; Display Locked's refusal is
// said in the status bar. Its panel's Show Frame (mitcad#5813) hides the
// frame's outline on the sheet, in prints and in files (`show_frame`); a
// hidden frame is drawn here while its view is selected or under the
// pointer, its handles as ever. A double-click inside an entered view, or
// its panel's Edit on the Model Tab, opens the Model tab showing the
// view's window (mitcad#5814).
#include "DrawingWorkspace.hpp"

#include <algorithm>
#include <cmath>
#include <functional>
#include <optional>
#include <utility>

#include <QCheckBox>
#include <QComboBox>
#include <QCursor>
#include <QDebug>
#include <QEvent>
#include <QFormLayout>
#include <QJsonArray>
#include <QJsonDocument>
#include <QJsonObject>
#include <QJsonValue>
#include <QLabel>
#include <QLocale>
#include <QMouseEvent>
#include <QPainter>
#include <QPen>
#include <QPolygonF>
#include <QPushButton>
#include <QTimer>
#include <QTransform>
#include <QWheelEvent>

#include "../browser/DocumentHost.hpp"
#include "../framework/Theme.hpp"
#include "../view/SelectionLook.hpp"
#include "DraftCommandLine.hpp"
#include "DraftingCanvas.hpp"
#include "DrawingSheetView.hpp"
#include "ViewName.hpp"
#include "ViewportPlacing.hpp"

namespace mitcad::drawings {

namespace {

// The sheet's events, before the sheet's own: true when taken.
class ViewportHook : public QObject {
public:
  ViewportHook(QObject* watched, std::function<bool(QEvent*)> take) : QObject(watched), take_(std::move(take)) {
    watched->installEventFilter(this);
  }

protected:
  bool eventFilter(QObject* watched, QEvent* event) override {
    if (take_(event)) {
      return true;
    }
    return QObject::eventFilter(watched, event);
  }

private:
  std::function<bool(QEvent*)> take_;
};

QPointF viewportPointOf(const QJsonValue& value) {
  const QJsonArray xy = value.toArray();
  return QPointF(xy.at(0).toDouble(), xy.at(1).toDouble());
}

QString viewportNumber(double value) {
  double rounded = std::round(value * 1.0e6) / 1.0e6;
  if (std::abs(rounded) < 5.0e-7) {
    rounded = 0.0;
  }
  return QString::number(rounded, 'g', 12);
}

QString viewportRectText(const QRectF& r) {
  return QStringLiteral("%1,%2 to %3,%4")
      .arg(viewportNumber(r.left()), viewportNumber(r.top()), viewportNumber(r.right()), viewportNumber(r.bottom()));
}

QPolygonF viewportCorners(const QRectF& r, const std::function<QPointF(const QPointF&)>& toWidget) {
  return QPolygonF{toWidget(r.topLeft()), toWidget(r.topRight()), toWidget(r.bottomRight()),
                   toWidget(r.bottomLeft())};
}

Qt::CursorShape handleCursor(FrameHandle handle) {
  switch (handle) {
  case FrameHandle::Left:
  case FrameHandle::Right:
    return Qt::SizeHorCursor;
  case FrameHandle::Bottom:
  case FrameHandle::Top:
    return Qt::SizeVerCursor;
  // The sheet's y is up: its bottom left is the widget's bottom left.
  case FrameHandle::BottomLeft:
  case FrameHandle::TopRight:
    return Qt::SizeBDiagCursor;
  case FrameHandle::BottomRight:
  case FrameHandle::TopLeft:
    return Qt::SizeFDiagCursor;
  case FrameHandle::None:
    break;
  }
  return Qt::ArrowCursor;
}

// Handles within this many pixels of the pointer, as the sheet's grips.
constexpr double kHandleReachPixels = 6.0;
// A frame dragged is never narrower than this many pixels.
constexpr double kLeastFramePixels = 8.0;

} // namespace

void DrawingWorkspace::setUpPlotToSheet() {
  // The wheel's zoom inside a view sent once it rests: one undo step for a
  // turn of the wheel, not one for each notch.
  m_insideZoomTimer = new QTimer(this);
  m_insideZoomTimer->setSingleShot(true);
  m_insideZoomTimer->setInterval(350);
  connect(m_insideZoomTimer, &QTimer::timeout, this, [this] { sendInsideViewport(); });
  new ViewportHook(m_sheetView, [this](QEvent* event) { return viewportEvent(event); });
}

std::optional<DrawingWorkspace::ModelSpaceViewport> DrawingWorkspace::modelSpaceViewport(int id) const {
  if (id == 0 || m_sheetView == nullptr) {
    return std::nullopt;
  }
  ModelSpaceViewport out;
  out.id = id;
  // As the sheet draws it: its tiles' last answer.
  const auto tiles = m_viewportTiles.constFind(id);
  if (tiles != m_viewportTiles.cend()) {
    const QJsonObject viewport = tiles->viewport();
    // A detail of one (mitcad#6960) is no viewport of its own: moved,
    // resized and scaled as a detail view is.
    if (viewport.contains(QStringLiteral("circle"))) {
      return std::nullopt;
    }
    const std::optional<QRectF> window = rectOfCorners(viewport.value(QStringLiteral("window")));
    const double scale = viewport.value(QStringLiteral("scale")).toDouble();
    if (window && scale > 0.0) {
      out.mmPerUnit = millimetresPerUnit(tiles->units());
      out.placement = ViewportPlacement{*window, scale / out.mmPerUnit,
                                        viewportPointOf(viewport.value(QStringLiteral("place"))),
                                        viewport.value(QStringLiteral("rotation")).toDouble()};
      out.frame = viewportFrame(out.placement, out.mmPerUnit);
      return out;
    }
  }
  // Before its tiles came: the view's own fields.
  const SheetView* view = m_sheetView->view(id);
  if (view == nullptr) {
    return std::nullopt;
  }
  const QJsonObject subject = view->json.value(QStringLiteral("subject")).toObject();
  if (subject.value(QStringLiteral("type")).toString() != QLatin1String("model_space")) {
    return std::nullopt;
  }
  const std::optional<QRectF> window = rectOfCorners(subject.value(QStringLiteral("window")));
  const double scale = subject.value(QStringLiteral("scale")).toDouble();
  if (!window || !(scale > 0.0)) {
    return std::nullopt;
  }
  out.placement = ViewportPlacement{*window, scale, viewportPointOf(view->json.value(QStringLiteral("place"))),
                                    view->json.value(QStringLiteral("rotation")).toDouble()};
  out.frame = view->box.isEmpty() ? viewportFrame(out.placement, out.mmPerUnit) : view->box;
  return out;
}

int DrawingWorkspace::modelSpaceViewportAt(const QPointF& sheet) const {
  int found = 0;
  double least = 0.0;
  for (auto it = m_viewportTiles.cbegin(); it != m_viewportTiles.cend(); ++it) {
    const std::optional<ModelSpaceViewport> viewport = modelSpaceViewport(it.key());
    if (!viewport || !viewport->frame.contains(sheet)) {
      continue;
    }
    // The smallest of those under the pointer: one inside another.
    const double area = viewport->frame.width() * viewport->frame.height();
    if (found == 0 || area < least) {
      found = it.key();
      least = area;
    }
  }
  return found;
}

bool DrawingWorkspace::frameHidden(int id) const {
  if (id == 0 || m_sheetView == nullptr) {
    return false;
  }
  const SheetView* view = m_sheetView->view(id);
  if (view == nullptr) {
    return false;
  }
  const QJsonObject subject = view->json.value(QStringLiteral("subject")).toObject();
  return subject.value(QStringLiteral("type")).toString() == QLatin1String("model_space") &&
         subject.value(QStringLiteral("hide_frame")).toBool();
}

bool DrawingWorkspace::editViewport(int id, const QJsonObject& fields, QRectF* answered) {
  QJsonObject command{{QStringLiteral("cmd"), QStringLiteral("drafting_edit_viewport")},
                      {QStringLiteral("drawing"), m_drawing},
                      {QStringLiteral("sheet"), m_sheet},
                      {QStringLiteral("view"), id}};
  for (auto it = fields.begin(); it != fields.end(); ++it) {
    command.insert(it.key(), it.value());
  }
  QJsonObject result;
  // Refused (Display Locked, a frame of no size): said in the status bar
  // in words by run().
  if (!run(command, &result)) {
    m_sheetView->update();
    return false;
  }
  const QRectF window = rectOfCorners(result.value(QStringLiteral("window"))).value_or(QRectF());
  const QRectF frame = rectOfCorners(result.value(QStringLiteral("frame"))).value_or(QRectF());
  qDebug().noquote() << QStringLiteral("Drawing model space view %1 edited: scale %2, window %3, frame %4")
                            .arg(id)
                            .arg(viewportScaleText(result.value(QStringLiteral("scale")).toDouble()),
                                 viewportRectText(window), viewportRectText(frame));
  if (answered != nullptr) {
    *answered = window;
  }
  return true;
}

void DrawingWorkspace::fillModelSpaceViewPanel(int id, const QJsonObject& json) {
  // By its own number (mitcad#6105), which its id is not.
  m_panelTitle->setText(viewName(json, id));
  // The name the Drawings card gives its row too (mitcad#5591).
  qDebug().noquote() << QStringLiteral("Drawing model space view %1 panel title: %2").arg(id).arg(m_panelTitle->text());
  const SheetView* view = m_sheetView->view(id);
  if (view != nullptr && !view->error.isEmpty()) {
    auto* why = new QLabel(view->error);
    why->setWordWrap(true);
    setErrorStyleSheet(why);
    m_form->addRow(why);
  }
  if (json.value(QStringLiteral("hidden")).toBool()) {
    addHiddenRow(tr("Hidden: it and its annotations are not on the sheet."), id, 0);
  }
  const std::optional<ModelSpaceViewport> viewport = modelSpaceViewport(id);
  // The scale: the list Plot to Sheet offers; Fit fits the model's extents
  // into the frame; any ratio typed.
  // The sheet's (mitcad#6965), which the view then follows: not for the view
  // whose scale that is.
  const bool atSheet = json.value(QStringLiteral("sheet_scale")).toBool();
  const QString current = atSheet    ? QStringLiteral("sheet")
                          : viewport ? viewportScaleText(viewport->placement.scale)
                                     : QString();
  auto* scale = new QComboBox;
  for (const auto& [value, label] :
       viewportScaleChoices(tr("Fit to the Frame"),
                            sheetScaleLabel(json.value(QStringLiteral("sheet_scale_text")).toString()))) {
    scale->addItem(label, value);
  }
  int index = scale->findData(current);
  if (index < 0 && !current.isEmpty()) {
    scale->addItem(current, current);
    index = scale->count() - 1;
  }
  scale->setCurrentIndex(std::max(0, index));
  scale->setObjectName(QStringLiteral("drawingViewportScale"));
  scale->setToolTip(tr("The scale the model is shown at in the frame; the frame grows or shrinks with it"));
  watchScale(scale, [this, id](const QString& chosen) {
    afterEvent([this, id, chosen] {
      const std::optional<ModelSpaceViewport> shown = modelSpaceViewport(id);
      if (!isOpen() || !shown) {
        return;
      }
      qDebug().noquote() << QStringLiteral("Drawing model space view %1 scale chosen: %2").arg(id).arg(chosen);
      if (chosen == QStringLiteral("sheet")) {
        editViewport(id, QJsonObject{{QStringLiteral("scale"), chosen}});
        return;
      }
      bool fit = false;
      const std::optional<double> ratio = viewportScaleOf(chosen, &fit);
      if (!ratio) {
        return;
      }
      if (!fit) {
        editViewport(id, QJsonObject{{QStringLiteral("scale"), *ratio}});
        return;
      }
      // Fit: the model's extents in the frame as it is, about its middle.
      const std::optional<QRectF> extents = modelSpaceExtents();
      if (!extents) {
        setStatus(tr("The drawing's model space has nothing to fit into the frame."), true);
        return;
      }
      // A turned view's window lies across its frame (mitcad#6837): fitted
      // into the frame turned back.
      QRectF room = shown->frame;
      if (viewportSidesSwapped(shown->placement.rotation)) {
        room.setSize(room.size().transposed());
        room.moveCenter(shown->frame.center());
      }
      const ViewportPlacement fitted = fittedViewport(*extents, room, shown->mmPerUnit);
      if (!(fitted.scale > 0.0)) {
        return;
      }
      editViewport(id, QJsonObject{{QStringLiteral("window"), rectCornersJson(*extents)},
                                   {QStringLiteral("scale"), fitted.scale},
                                   {QStringLiteral("place"), QJsonArray{fitted.place.x(), fitted.place.y()}}});
    });
  });
  addFittedRow(tr("Scale"), scale);
  if (viewport) {
    auto* frame = new QLabel(tr("%1 × %2 mm")
                                 .arg(QLocale().toString(viewport->frame.width(), 'f', 1),
                                      QLocale().toString(viewport->frame.height(), 'f', 1)));
    frame->setObjectName(QStringLiteral("drawingViewportFrame"));
    m_form->addRow(tr("Frame"), frame);
  }
  const QJsonObject subject = json.value(QStringLiteral("subject")).toObject();
  // Show Frame (mitcad#5813): off, the frame's outline is not on the sheet,
  // in prints or in files; it shows while the view is selected or under the
  // pointer, its handles as ever. A switch carries its own label, on a row
  // of its own (docs/ui-conventions.md, mitcad#5885): a click on its text
  // toggles it.
  auto* showFrame = new QCheckBox(tr("Show Frame"));
  showFrame->setObjectName(QStringLiteral("drawingViewportShowFrame"));
  showFrame->setChecked(!subject.value(QStringLiteral("hide_frame")).toBool());
  showFrame->setToolTip(tr("Draw the view's frame on the sheet, in prints and in exported files"));
  connect(showFrame, &QCheckBox::toggled, this, [this, id](bool on) {
    afterEvent([this, id, on] {
      if (!isOpen()) {
        return;
      }
      qDebug().noquote() << QStringLiteral("Drawing model space view %1 Show Frame: %2")
                                .arg(id)
                                .arg(on ? QStringLiteral("on") : QStringLiteral("off"));
      editViewport(id, QJsonObject{{QStringLiteral("show_frame"), on}});
    });
  });
  m_form->addRow(showFrame);
  // Display Locked (its VIEWPORT's Properties row): what stays. The view's
  // tiles' last answer says it (`drafting_view`'s `viewport`, mitcad#5826);
  // the sheet asks again after every edit, before the panel is rebuilt.
  const auto tiles = m_viewportTiles.constFind(id);
  if (tiles != m_viewportTiles.cend() && tiles->viewport().value(QStringLiteral("locked")).toBool()) {
    // At the sheet's scale it still changes with that (mitcad#6965).
    auto* locked = new QLabel(atSheet ? tr("Display Locked: the model in it stays as it is; its scale is the sheet's.")
                                      : tr("Display Locked: its scale and the model in it stay as they are."));
    locked->setObjectName(QStringLiteral("drawingViewportLocked"));
    locked->setWordWrap(true);
    m_form->addRow(locked);
    qDebug().noquote() << QStringLiteral("Drawing model space view %1 panel note: Display Locked").arg(id);
  }
  auto* how = new QLabel(tr("Drag its handles to resize the frame; double-click inside it to pan and zoom the model, "
                            "and double-click again to edit it on the Model tab."));
  how->setWordWrap(true);
  m_form->addRow(how);
  qDebug().noquote() << QStringLiteral("Drawing model space view %1 panel: scale %2%3")
                            .arg(id)
                            .arg(scale->currentText(),
                                 viewport ? QStringLiteral(", frame %1").arg(viewportRectText(viewport->frame))
                                          : QString());
  // Its layers with their VP Freeze (mitcad#4743).
  addDraftLayersSection(id);
  // The drafting it shows, edited where it is drawn (mitcad#5814); Display
  // Locked keeps the view as it is, not the Model tab from showing it.
  auto* modelTab = new QPushButton(tr("Edit on the Model Tab"));
  modelTab->setObjectName(QStringLiteral("drawingViewportModelTab"));
  modelTab->setToolTip(tr("Shows the area this view shows on the Model tab, to edit the drafting there"));
  // After the click's signal: the Model tab builds the panel again.
  connect(modelTab, &QPushButton::clicked, this, [this, id] {
    afterEvent([this, id] { showViewportOnModelTab(id, QStringLiteral("Edit on the Model Tab")); });
  });
  m_form->addRow(QString(), modelTab);
  auto* remove = new QPushButton(tr("Delete View"));
  remove->setObjectName(QStringLiteral("drawingViewDelete"));
  connect(remove, &QPushButton::clicked, this,
          [this, id] { afterEvent([this, id] { deleteView(id); }); });
  m_form->addRow(QString(), remove);
}

bool DrawingWorkspace::viewportEvent(QEvent* event) {
  if (!isOpen() || m_modelShown || m_cutSheet || m_blockEditor.has_value()) {
    return false;
  }
  // Nothing of it while a tool, a drafting command or Plot to Sheet's
  // Model Space View takes the sheet's clicks.
  const bool busy = m_plot.active || m_tool != nullptr || !m_draftLine->runningCommand().isEmpty();
  switch (event->type()) {
  case QEvent::MouseButtonDblClick: {
    const auto* mouse = static_cast<QMouseEvent*>(event);
    if (mouse->button() != Qt::LeftButton || busy) {
      return false;
    }
    const int id = modelSpaceViewportAt(m_sheetView->toSheet(mouse->position()));
    if (id == 0) {
      return false;
    }
    // Inside an entered view (its frame: a press outside it left it) a
    // double-click opens the Model tab at the view it is on, the smallest
    // as when entering (mitcad#5814).
    if (m_insideViewport != 0) {
      showViewportOnModelTab(id, QStringLiteral("a double-click inside"));
      return true;
    }
    enterViewport(id);
    return true;
  }
  case QEvent::MouseButtonPress: {
    const auto* mouse = static_cast<QMouseEvent*>(event);
    const QPointF at = m_sheetView->toSheet(mouse->position());
    if (m_insideViewport != 0) {
      const std::optional<ModelSpaceViewport> viewport = modelSpaceViewport(m_insideViewport);
      if (!viewport || !viewport->frame.contains(at)) {
        // A click outside ends it and does what it does.
        endInsideViewport(QStringLiteral("a click outside"));
        return false;
      }
      if (mouse->button() == Qt::LeftButton) {
        m_insidePanFrom = at;
        m_insidePanBy = QPointF();
        return true;
      }
      // The middle button pans the sheet as ever.
      return false;
    }
    if (mouse->button() != Qt::LeftButton || busy || m_sheetView->selectionSize() > 1) {
      return false;
    }
    const int selected = m_sheetView->selectedView();
    const std::optional<ModelSpaceViewport> viewport = modelSpaceViewport(selected);
    if (!viewport) {
      return false;
    }
    const double mmPerPixel = 1.0 / std::max(m_sheetView->pixelsPerMillimetre(), 1.0e-9);
    const FrameHandle handle = frameHandleAt(viewport->frame, at, kHandleReachPixels * mmPerPixel);
    if (handle == FrameHandle::None) {
      return false;
    }
    m_frameDragView = selected;
    m_frameDragHandle = handle;
    m_frameDragged = viewport->frame;
    qDebug().noquote() << QStringLiteral("Drawing model space view %1 resize from the %2 handle")
                              .arg(selected)
                              .arg(frameHandleName(handle));
    return true;
  }
  case QEvent::MouseMove: {
    const auto* mouse = static_cast<QMouseEvent*>(event);
    const QPointF at = m_sheetView->toSheet(mouse->position());
    if (m_insideViewport != 0 && m_insidePanFrom) {
      m_insidePanBy = at - *m_insidePanFrom;
      m_sheetView->update();
      return true;
    }
    const double mmPerPixel = 1.0 / std::max(m_sheetView->pixelsPerMillimetre(), 1.0e-9);
    if (m_frameDragView != 0) {
      const std::optional<ModelSpaceViewport> viewport = modelSpaceViewport(m_frameDragView);
      if (viewport) {
        m_frameDragged = draggedFrame(viewport->frame, m_frameDragHandle, at, kLeastFramePixels * mmPerPixel);
        m_sheetView->update();
      }
      return true;
    }
    // The model space view under the pointer: a frame hidden shows while
    // it is there (mitcad#5813).
    const int hovered = busy || m_insideViewport != 0 ? 0 : modelSpaceViewportAt(at);
    if (hovered != m_frameHoverView) {
      const bool left = m_frameHoverView != 0 && frameHidden(m_frameHoverView);
      const bool entered = hovered != 0 && frameHidden(hovered);
      if (left) {
        qDebug().noquote()
            << QStringLiteral("Drawing model space view %1 hidden frame: the pointer left").arg(m_frameHoverView);
      }
      if (entered) {
        qDebug().noquote() << QStringLiteral("Drawing model space view %1 hidden frame: under the pointer").arg(hovered);
      }
      m_frameHoverView = hovered;
      if (left || entered) {
        m_sheetView->update();
      }
    }
    // Over a handle of the selected view's frame: its resize cursor.
    FrameHandle over = FrameHandle::None;
    if (!busy && m_insideViewport == 0 && m_sheetView->selectionSize() <= 1) {
      if (const std::optional<ModelSpaceViewport> viewport = modelSpaceViewport(m_sheetView->selectedView())) {
        over = frameHandleAt(viewport->frame, at, kHandleReachPixels * mmPerPixel);
      }
    }
    if (over != FrameHandle::None) {
      m_sheetView->setCursor(handleCursor(over));
      m_frameCursor = true;
    } else if (m_frameCursor) {
      m_sheetView->unsetCursor();
      m_frameCursor = false;
    }
    return false;
  }
  case QEvent::MouseButtonRelease: {
    const auto* mouse = static_cast<QMouseEvent*>(event);
    if (mouse->button() != Qt::LeftButton) {
      return false;
    }
    const QPointF at = m_sheetView->toSheet(mouse->position());
    if (m_insideViewport != 0 && m_insidePanFrom) {
      m_insidePanBy = at - *m_insidePanFrom;
      m_insidePanFrom.reset();
      sendInsideViewport();
      return true;
    }
    if (m_frameDragView != 0) {
      const int id = m_frameDragView;
      const QRectF frame = m_frameDragged;
      const std::optional<ModelSpaceViewport> viewport = modelSpaceViewport(id);
      m_frameDragView = 0;
      m_frameDragHandle = FrameHandle::None;
      if (viewport && frame != viewport->frame) {
        qDebug().noquote() << QStringLiteral("Drawing model space view %1 frame dragged to %2")
                                  .arg(id)
                                  .arg(viewportRectText(frame));
        editViewport(id, QJsonObject{{QStringLiteral("frame"), rectCornersJson(frame)}});
      }
      m_sheetView->update();
      return true;
    }
    return false;
  }
  case QEvent::Leave: {
    // The pointer gone: a hidden frame it showed goes too (mitcad#5813).
    if (m_frameHoverView != 0) {
      const bool repaint = frameHidden(m_frameHoverView);
      m_frameHoverView = 0;
      if (repaint) {
        m_sheetView->update();
      }
    }
    return false;
  }
  case QEvent::Wheel: {
    if (m_insideViewport == 0) {
      return false;
    }
    const auto* wheel = static_cast<QWheelEvent*>(event);
    const std::optional<ModelSpaceViewport> viewport = modelSpaceViewport(m_insideViewport);
    if (!viewport || !viewport->frame.contains(m_sheetView->toSheet(wheel->position()))) {
      // Outside its frame the wheel zooms the sheet as ever.
      return false;
    }
    const int delta = wheel->angleDelta().y();
    if (delta != 0) {
      // A notch away from the user shows the model larger, as the sheet's
      // own wheel does.
      m_insideZoom *= std::pow(1.2, static_cast<double>(delta) / 120.0);
      m_sheetView->update();
      m_insideZoomTimer->start();
    }
    return true;
  }
  default:
    break;
  }
  return false;
}

void DrawingWorkspace::enterViewport(int id) {
  m_insideViewport = id;
  m_insidePanFrom.reset();
  m_insidePanBy = QPointF();
  m_insideZoom = 1.0;
  if (m_sheetView->selectedView() != id) {
    selectNow(id, 0);
  }
  m_sheetView->setHint(tr("Inside the view: the wheel zooms, a drag pans the model, a double-click edits it on the "
                          "Model tab (Esc or a click outside ends)"));
  qDebug().noquote() << QStringLiteral("Drawing model space view %1 entered").arg(id);
  m_sheetView->update();
}

void DrawingWorkspace::endInsideViewport(const QString& why) {
  if (m_insideViewport == 0) {
    return;
  }
  // What the wheel or a drag did and was not sent yet goes first.
  m_insidePanFrom.reset();
  if (m_insideZoomTimer->isActive() || !m_insidePanBy.isNull()) {
    sendInsideViewport();
  }
  qDebug().noquote() << QStringLiteral("Drawing model space view %1 left: %2").arg(m_insideViewport).arg(why);
  m_insideViewport = 0;
  m_insideZoom = 1.0;
  m_insidePanBy = QPointF();
  showHint();
  m_sheetView->update();
}

std::optional<QRectF> DrawingWorkspace::sendInsideViewport() {
  const int id = m_insideViewport;
  m_insideZoomTimer->stop();
  const double zoom = m_insideZoom;
  const QPointF dragged = m_insidePanBy;
  m_insideZoom = 1.0;
  m_insidePanBy = QPointF();
  const std::optional<ModelSpaceViewport> viewport = modelSpaceViewport(id);
  if (id == 0 || !viewport) {
    m_sheetView->update();
    return std::nullopt;
  }
  QJsonObject fields;
  if (std::abs(zoom - 1.0) > 1.0e-9) {
    fields.insert(QStringLiteral("zoom"), zoom);
  }
  // The model followed the pointer on the sheet: the window moves the
  // other way, in model units at the scale shown (the zoom sent with it
  // comes first).
  const double k = viewport->placement.scale * viewport->mmPerUnit * zoom;
  if (!dragged.isNull() && k > 0.0) {
    const QPointF by = viewportPan(dragged, viewport->placement.rotation, k);
    fields.insert(QStringLiteral("pan"), QJsonArray{by.x(), by.y()});
  }
  if (fields.isEmpty()) {
    m_sheetView->update();
    return std::nullopt;
  }
  qDebug().noquote() << QStringLiteral("Drawing model space view %1 inside: %2")
                            .arg(id)
                            .arg(QString::fromUtf8(QJsonDocument(fields).toJson(QJsonDocument::Compact)));
  QRectF window;
  const bool taken = editViewport(id, fields, &window);
  m_sheetView->update();
  if (!taken || window.isNull()) {
    return std::nullopt;
  }
  return window;
}

void DrawingWorkspace::showViewportOnModelTab(int id, const QString& how) {
  if (!isOpen() || m_draftCanvas == nullptr) {
    return;
  }
  const std::optional<ModelSpaceViewport> viewport = modelSpaceViewport(id);
  if (!viewport) {
    return;
  }
  QRectF window = viewport->placement.window.normalized();
  if (m_insideViewport != 0) {
    // What the wheel or a drag did inside and was not sent yet goes first,
    // one undo step as when the view is left; the window shown is then the
    // one the edit answered, the sheet's tiles not asked again yet.
    const int inside = m_insideViewport;
    m_insidePanFrom.reset();
    if (m_insideZoomTimer->isActive() || !m_insidePanBy.isNull()) {
      const std::optional<QRectF> sent = sendInsideViewport();
      if (sent && inside == id) {
        window = sent->normalized();
      }
    }
    endInsideViewport(how);
  }
  if (!(window.width() > 0.0) || !(window.height() > 0.0)) {
    return;
  }
  qDebug().noquote() << QStringLiteral("Drawing model space view %1 on the Model tab: %2, window %3")
                            .arg(id)
                            .arg(how, viewportRectText(window));
  // The drafting as it is on the Model tab: a view's VP Freeze is the
  // view's alone. The sheet's tab goes back, the view showing the change.
  showModelSpace(true);
  m_draftCanvas->showWindow(window);
}

QTransform DrawingWorkspace::insideShown(int id) const {
  if (id == 0 || id != m_insideViewport || (m_insideZoom == 1.0 && m_insidePanBy.isNull())) {
    return QTransform();
  }
  const std::optional<ModelSpaceViewport> viewport = modelSpaceViewport(id);
  if (!viewport) {
    return QTransform();
  }
  // The zoom about the window's middle (its place on the sheet), then the
  // drag.
  const QPointF c = viewport->placement.place;
  return QTransform::fromTranslate(-c.x(), -c.y()) * QTransform::fromScale(m_insideZoom, m_insideZoom) *
         QTransform::fromTranslate(c.x() + m_insidePanBy.x(), c.y() + m_insidePanBy.y());
}

void DrawingWorkspace::paintViewportEditing(QPainter& painter,
                                            const std::function<QPointF(const QPointF&)>& toWidget) const {
  if (!isOpen() || m_modelShown) {
    return;
  }
  const QColor color = selectionColor();
  painter.save();
  painter.setRenderHint(QPainter::Antialiasing, true);
  painter.setBrush(Qt::NoBrush);
  // Inside a view: its frame highlighted.
  if (m_insideViewport != 0) {
    if (const std::optional<ModelSpaceViewport> viewport = modelSpaceViewport(m_insideViewport)) {
      QPen pen(color, 2.5);
      pen.setCosmetic(true);
      painter.setPen(pen);
      painter.drawPolygon(viewportCorners(viewport->frame, toWidget));
    }
    painter.restore();
    return;
  }
  // The selected model space view's handles, and its frame as dragged.
  const int selected = m_sheetView->selectedView();
  // A frame hidden (mitcad#5813, Show Frame off) shows while its view is
  // selected (in the selection color) or under the pointer (the hover's),
  // as the sheet would draw it: a thin line on the screen only.
  if (!m_plot.active) {
    const auto hiddenFrame = [&](int id, const QColor& look) {
      if (id == 0 || !frameHidden(id)) {
        return;
      }
      if (const std::optional<ModelSpaceViewport> shown = modelSpaceViewport(id)) {
        QPen pen(look, 1.0);
        pen.setCosmetic(true);
        painter.setPen(pen);
        painter.drawPolygon(viewportCorners(shown->frame, toWidget));
      }
    };
    hiddenFrame(selected, color);
    if (m_frameHoverView != selected) {
      hiddenFrame(m_frameHoverView, hoverColor());
    }
  }
  std::optional<ModelSpaceViewport> viewport;
  if (!m_plot.active && m_sheetView->selectionSize() <= 1) {
    viewport = modelSpaceViewport(selected);
  }
  if (!viewport) {
    painter.restore();
    return;
  }
  QRectF frame = viewport->frame;
  if (m_frameDragView == selected) {
    frame = m_frameDragged;
    QPen dashed(color, 1.0, Qt::DashLine);
    dashed.setCosmetic(true);
    painter.setPen(dashed);
    painter.drawPolygon(viewportCorners(frame, toWidget));
  }
  QPen outline(color, 1.0);
  outline.setCosmetic(true);
  painter.setPen(outline);
  painter.setBrush(Qt::white);
  constexpr double half = 3.5;
  for (const FrameHandle handle : {FrameHandle::Left, FrameHandle::Right, FrameHandle::Bottom, FrameHandle::Top,
                                   FrameHandle::BottomLeft, FrameHandle::BottomRight, FrameHandle::TopLeft,
                                   FrameHandle::TopRight}) {
    const QPointF c = toWidget(frameHandlePoint(frame, handle));
    painter.drawRect(QRectF(c.x() - half, c.y() - half, 2.0 * half, 2.0 * half));
  }
  painter.restore();
}

} // namespace mitcad::drawings
