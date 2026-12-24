// SPDX-License-Identifier: MIT
// The Design sketch editor on the drawing sheet (mitcad#5845,
// DrawingSketchEditor.hpp): the sheet as the editor's sketch view, the
// editor's own host for the sheet, and the clicks, hovers and keys the
// controller leaves to the view.
#include "DrawingSketchEditor.hpp"

#include <algorithm>
#include <cmath>
#include <exception>
#include <utility>

#include <QDebug>
#include <QEvent>
#include <QJsonArray>
#include <QKeyEvent>
#include <QMouseEvent>
#include <QPainter>
#include <QWidget>

#include "../framework/Theme.hpp"
#include "../sketch/SketchController.hpp"
#include "../view/SketchDashes.hpp"
#include "DrawingSheetView.hpp"

namespace mitcad::drawings {

namespace {

// The selection item of a sketch entity: its kind, and a curve's type for
// the inputs that take only lines (SelectionItem::geometry).
SelectionItem entityItem(const sketch::SketchModel& model, const QString& owner, const QString& id) {
  SelectionItem item;
  item.owner = owner;
  item.name = id;
  if (model.point(id) != nullptr) {
    item.kind = SelectKind::SketchPoint;
  } else if (const sketch::CurveData* curve = model.curve(id)) {
    item.kind = SelectKind::SketchCurve;
    item.geometry = curve->type;
  }
  return item;
}

} // namespace

// --- The layer ---------------------------------------------------------------

// The sketch overlay's layer on the sheet: painted by the sheet's paint
// while shown (SheetSketchView::paint).
class SheetSketchLayer final : public SketchViewLayer {
public:
  SheetSketchLayer(SheetSketchView& view, std::function<void(QPainter&)> paint)
      : m_view(&view), m_paint(std::move(paint)) {
    view.m_layers.push_back(this);
  }
  ~SheetSketchLayer() override {
    if (m_view != nullptr) {
      std::vector<SheetSketchLayer*>& layers = m_view->m_layers;
      layers.erase(std::remove(layers.begin(), layers.end(), this), layers.end());
    }
  }
  SheetSketchLayer(const SheetSketchLayer&) = delete;
  SheetSketchLayer& operator=(const SheetSketchLayer&) = delete;

  void setShown(bool shown) override {
    if (shown != m_shown) {
      m_shown = shown;
      update();
    }
  }
  bool isShown() const override { return m_shown; }
  void update() override {
    if (m_view != nullptr) {
      m_view->viewWidget().update();
    }
  }
  void paint(QPainter& painter) {
    if (m_shown && m_paint) {
      m_paint(painter);
    }
  }

private:
  QPointer<SheetSketchView> m_view;
  std::function<void(QPainter&)> m_paint;
  bool m_shown = false;
};

// --- The sheet as the sketch view ---------------------------------------------

SheetSketchView::SheetSketchView(DrawingSheetView& sheet, QObject* parent)
    : QObject(parent), m_sheet(sheet), m_projectedWidth(savedProjectedLineWidth()),
      m_constrainedLook(savedConstrainedCurveLook()) {
  // After the drawing's own hooks: the controller's (installed after this
  // one) is asked first, then this, then the drawing's.
  sheet.installEventFilter(this);
}

// Its event filter goes with it (Qt removes a destroyed filter).
SheetSketchView::~SheetSketchView() = default;

QWidget& SheetSketchView::viewWidget() { return m_sheet; }

const QWidget& SheetSketchView::viewWidget() const { return m_sheet; }

void SheetSketchView::setMap(const SketchSheetMap& map) {
  if (map == m_map) {
    return;
  }
  m_map = map;
  ++m_cameraChanges;
  m_sheet.update();
  emit m_signals.viewChanged();
}

void SheetSketchView::logMap() {
  const QString line = m_map.describe();
  if (line != m_loggedMap) {
    m_loggedMap = line;
    qDebug().noquote() << QStringLiteral("Drawing sketch editor map: %1").arg(line);
  }
}

std::unique_ptr<SketchViewLayer> SheetSketchView::addSketchLayer(const QString& /*name*/,
                                                                 std::function<void(QPainter&)> paint,
                                                                 QObject* /*owner*/) {
  return std::make_unique<SheetSketchLayer>(*this, std::move(paint));
}

QString SheetSketchView::transformKey() const {
  const QPointF origin = m_sheet.toWidget(QPointF(0.0, 0.0));
  return QStringLiteral("%1 %2 %3 %4x%5")
      .arg(m_sheet.zoom(), 0, 'g', 12)
      .arg(origin.x(), 0, 'g', 12)
      .arg(origin.y(), 0, 'g', 12)
      .arg(m_sheet.width())
      .arg(m_sheet.height());
}

void SheetSketchView::paint(QPainter& painter) {
  // A pan or a zoom of the sheet moved what the editor placed (its value
  // fields, the places it logs): told as the 3D view tells a new frame.
  const QString key = transformKey();
  if (key != m_paintedKey) {
    m_paintedKey = key;
    ++m_cameraChanges;
    emit m_signals.viewChanged();
  }
  const std::vector<SheetSketchLayer*> layers = m_layers;
  for (SheetSketchLayer* layer : layers) {
    painter.save();
    painter.resetTransform();
    painter.setRenderHint(QPainter::Antialiasing, true);
    painter.setFont(m_sheet.font());
    painter.setPen(m_sheet.palette().color(QPalette::WindowText));
    painter.setBrush(Qt::NoBrush);
    layer->paint(painter);
    painter.restore();
  }
}

QPointF SheetSketchView::inPlane(const gp_Pnt& point) const {
  const gp_XYZ d = point.XYZ() - m_plane.Location().XYZ();
  return {d.Dot(m_plane.XDirection().XYZ()), d.Dot(m_plane.YDirection().XYZ())};
}

gp_Pnt SheetSketchView::onPlane(const QPointF& sketch) const {
  return gp_Pnt(m_plane.Location().XYZ() + m_plane.XDirection().XYZ() * sketch.x() +
                m_plane.YDirection().XYZ() * sketch.y());
}

double SheetSketchView::pixelsPerMillimetre() const { return m_sheet.zoom() * m_map.scale; }

QPointF SheetSketchView::toWidgetF(const gp_Pnt& point) const {
  return m_sheet.toWidget(m_map.toSheet(inPlane(point)));
}

std::optional<std::pair<gp_Pnt, gp_Dir>> SheetSketchView::pointerRay(const QPointF& position) const {
  const QPointF sketch = m_map.toSketch(m_sheet.toSheet(position));
  const gp_Dir normal = m_plane.Direction();
  // From in front of the plane, looking at it square on.
  const gp_Pnt from = onPlane(sketch).Translated(gp_Vec(normal) * 1000.0);
  return std::make_pair(from, normal.Reversed());
}

std::optional<std::pair<gp_Pnt, gp_XYZ>> SheetSketchView::sketchRayF(const QPointF& position) const {
  const auto ray = pointerRay(position);
  if (!ray) {
    return std::nullopt;
  }
  return std::make_pair(ray->first, ray->second.XYZ());
}

std::optional<gp_Pnt2d> SheetSketchView::sketchPlanePoint(const QPointF& position) const {
  const QPointF sketch = m_map.toSketch(m_sheet.toSheet(position));
  return gp_Pnt2d(sketch.x(), sketch.y());
}

QString SheetSketchView::sketchCameraKey() const {
  return QStringLiteral("sheet %1 | %2").arg(transformKey(), m_map.describe());
}

QSizeF SheetSketchView::visibleSize() const {
  const double perMillimetre = pixelsPerMillimetre();
  if (!(perMillimetre > 0.0)) {
    return {};
  }
  return {m_sheet.width() / perMillimetre, m_sheet.height() / perMillimetre};
}

void SheetSketchView::shiftView(const gp_Vec& move) {
  // What lies at a point moved by `move` stays where it was on the screen:
  // the sheet shown moves the other way by as much.
  const QPointF along = m_map.alongSheet(QPointF(move.Dot(gp_Vec(m_plane.XDirection())),
                                                 move.Dot(gp_Vec(m_plane.YDirection()))));
  if (!(std::isfinite(along.x()) && std::isfinite(along.y())) || along.isNull()) {
    return;
  }
  m_sheet.panSheetBy(-along);
  emit m_signals.viewChanged();
}

void SheetSketchView::setSketchInput(bool enabled, const QString& toolIcon, bool construction) {
  m_input = enabled;
  m_toolIcon = enabled ? toolIcon : QString();
  m_construction = enabled && construction;
  m_sheet.update();
}

void SheetSketchView::clickItem(const SelectionItem& item, const QPointF& /*position*/,
                                Qt::KeyboardModifiers modifiers) {
  if (m_clickItem) {
    m_clickItem(item, modifiers);
  }
}

QRectF SheetSketchView::uncoveredArea() const { return QRectF(m_sheet.rect()); }

QColor SheetSketchView::sketchHaloColor() const { return viewColor(ColorRole::SketchHalo, backgroundDark()); }

double SheetSketchView::sketchDashPeriod() const {
  // As many sketch millimetres as the 3D view's dash period's pixels.
  const double perMillimetre = pixelsPerMillimetre();
  return perMillimetre > 0.0 ? kSketchDashPeriodPixels / perMillimetre : 0.0;
}

bool SheetSketchView::eventFilter(QObject* watched, QEvent* event) {
  if (watched == &m_sheet && m_hook && m_hook(event)) {
    return true;
  }
  return QObject::eventFilter(watched, event);
}

// --- The sheet's sketch host -------------------------------------------------

// The editor's host on the sheet: the selection of the sketch's items is
// its own (the window's selection is the 3D view's); the model, the
// messages and the commands are the main window's.
class SheetSketchHost final : public SketchHost {
public:
  explicit SheetSketchHost(SketchHost& window) : m_window(window) {}
  void setController(sketch::SketchController* controller) { m_controller = controller; }
  void clear() { m_selection.clear(); }

  // CommandContext
  QJsonValue query(const QJsonObject& query) const override { return m_window.query(query); }
  std::shared_ptr<geometry::Shape> bodyShape(const QString& uid) const override { return m_window.bodyShape(uid); }
  TopoDS_Shape itemShape(const SelectionItem& item) const override { return m_window.itemShape(item); }
  TopoDS_Shape analysisShape(const QJsonObject& request) const override { return m_window.analysisShape(request); }
  QString lengthUnit() const override { return m_window.lengthUnit(); }
  LengthFormat lengthFormat() const override { return m_window.lengthFormat(); }
  QJsonObject documentUnits() const override { return m_window.documentUnits(); }

  // CommandHost
  OcctViewer& viewer() override { return m_window.viewer(); }
  QJsonObject modelCommand(const QJsonObject& command) override { return m_window.modelCommand(command); }
  QJsonObject modelPreview(const QByteArray& command, const QString& name) override {
    return m_window.modelPreview(command, name);
  }
  void clearModelPreview() override { m_window.clearModelPreview(); }
  std::shared_ptr<geometry::Shape> previewBodyShape(const std::string& uid) const override {
    return m_window.previewBodyShape(uid);
  }
  std::shared_ptr<geometry::Shape> previewToolShape() const override { return m_window.previewToolShape(); }
  bool modelBusy() const override { return m_window.modelBusy(); }
  QString modelJobName() const override { return m_window.modelJobName(); }
  void whenIdle(QObject* context, std::function<void()> call) override { m_window.whenIdle(context, std::move(call)); }
  bool runCommand(const QJsonObject& command, QJsonObject* result = nullptr) override {
    return m_window.runCommand(command, result);
  }
  bool lastCancelled() const override { return m_window.lastCancelled(); }
  QString lastError() const override { return m_window.lastError(); }
  bool runCommands(const QJsonArray& commands, const QString& label) override {
    return m_window.runCommands(commands, label);
  }
  // The window's refresh draws the sheet again and reads the open drawing
  // sketch again (MainWindow::followSheetSketch).
  void refreshScene() override { m_window.refreshScene(); }
  // The sheet has no pick filter of the 3D view's.
  void inputActivated(SelectFilter /*filter*/) override {}
  void showHint(const QString& message) override { m_window.showHint(message); }
  QStringList bodyUids() const override { return m_window.bodyUids(); }
  std::vector<BodyDisplay> modelBodies() const override { return m_window.modelBodies(); }
  void showSection(const QJsonValue& plane) override { m_window.showSection(plane); }
  QJsonValue section() const override { return m_window.section(); }
  void editInstead(const QString& uid, const QString& input) override { m_window.editInstead(uid, input); }

  // SketchHost
  const Selection& selection() const override { return m_selection; }
  void setSelection(const Selection& items) override {
    m_selection = items;
    selectionChanged();
  }
  void pick(const Selection& items, Qt::KeyboardModifiers modifiers) override {
    if (!(modifiers & (Qt::ControlModifier | Qt::ShiftModifier))) {
      m_selection = items;
    } else {
      // Ctrl or Shift adds an item, or takes it out when it is selected.
      for (const SelectionItem& item : items) {
        if (m_selection.contains(item)) {
          m_selection.removeAll(item);
        } else {
          m_selection.append(item);
        }
      }
    }
    selectionChanged();
  }
  void showError(const QString& message) override { m_window.showError(message); }
  void showStatus(const QString& message, NoticeLevel level) override { m_window.showStatus(message, level); }
  void showNotice(const QString& message, NoticeLevel level) override { m_window.showNotice(message, level); }
  void showSourceError(const QString& message, const QString& source) override {
    m_window.showSourceError(message, source);
  }
  void closeMessageSource(const QString& source) override { m_window.closeMessageSource(source); }
  void showSourceAction(const QString& message, NoticeLevel level, const QString& source, const QString& action,
                        const QString& tooltip, std::function<void()> run) override {
    m_window.showSourceAction(message, level, source, action, tooltip, std::move(run));
  }
  void trigger(const QString& id) override { m_window.trigger(id); }
  bool modelReadableNow() override { return m_window.modelReadableNow(); }
  // As the window's: a press on the sheet waits only while a job holds the
  // model (mitcad#6114).
  bool modelHeld() const override { return m_window.modelHeld(); }
  bool queryInBackground(const QJsonObject& query, const BackgroundRead& read, QObject* context,
                         const BackgroundDone& done) override {
    return m_window.queryInBackground(query, read, context, done);
  }

private:
  void selectionChanged() {
    QStringList names;
    for (const SelectionItem& item : std::as_const(m_selection)) {
      names << item.name;
    }
    qDebug().noquote() << QStringLiteral("Drawing sketch editor selection: %1")
                              .arg(names.isEmpty() ? QStringLiteral("nothing") : names.join(QStringLiteral(", ")));
    if (m_controller != nullptr && m_controller->isActive()) {
      m_controller->refreshView();
    }
  }

  SketchHost& m_window;
  sketch::SketchController* m_controller = nullptr;
  Selection m_selection;
};

// --- The editor --------------------------------------------------------------

DrawingSketchEditor::DrawingSketchEditor(DrawingSheetView& sheet, SketchHost& window, CommandRegistry& registry)
    : QObject(&sheet), m_sheet(sheet), m_window(window), m_host(std::make_unique<SheetSketchHost>(window)) {
  // The view first: the controller's event filter, installed after the
  // view's, is asked before it.
  m_view = new SheetSketchView(sheet, this);
  m_controller = new sketch::SketchController(*m_host, *m_view, registry, this);
  m_host->setController(m_controller);
  m_view->setEventHook([this](QEvent* event) { return sheetEvent(event); });
  m_view->setClickItem([this](const SelectionItem& item, Qt::KeyboardModifiers modifiers) {
    m_host->pick({item}, modifiers);
  });
}

DrawingSketchEditor::~DrawingSketchEditor() {
  // The controller goes first: it reads its host as it ends.
  if (m_controller != nullptr && m_controller->isActive()) {
    m_controller->leave();
  }
  delete m_controller;
  m_controller = nullptr;
  m_host->setController(nullptr);
}

bool DrawingSketchEditor::isActive() const { return m_controller != nullptr && m_controller->isActive(); }

void DrawingSketchEditor::open(const QString& drawing, int view, int sketch) {
  if (isActive()) {
    close();
  }
  m_address = QJsonObject{{QStringLiteral("drawing"), drawing},
                          {QStringLiteral("view"), view},
                          {QStringLiteral("sketch"), sketch}};
  m_host->clear();
  m_hovered.clear();
  m_pressed = false;
  readMap();
  // Its items' owner in the selection: the drawing, the view and the sketch.
  m_controller->enterDrawing(m_address, QStringLiteral("%1/view%2/sketch%3").arg(drawing).arg(view).arg(sketch));
  m_view->logMap();
  qDebug().noquote() << QStringLiteral("Drawing sketch editor: opened %1 (view %2, %3)")
                            .arg(m_controller->model().name)
                            .arg(view)
                            .arg(m_view->map().describe());
  m_sheet.setFocus(Qt::OtherFocusReason);
  m_sheet.update();
}

void DrawingSketchEditor::close() {
  if (!isActive()) {
    return;
  }
  // What a tool has pending is not committed.
  m_controller->resetTool();
  m_controller->leave();
  m_host->clear();
  m_address = QJsonObject();
  m_hovered.clear();
  m_pressed = false;
  qDebug().noquote() << QStringLiteral("Drawing sketch editor: closed");
  m_sheet.update();
}

void DrawingSketchEditor::readMap() {
  if (m_address.isEmpty()) {
    return;
  }
  QJsonObject query = m_address;
  query.insert(QStringLiteral("query"), QStringLiteral("drawing_sketch"));
  try {
    const QJsonObject answer = m_window.queryObject(query);
    m_view->setMap(SketchSheetMap::fromJson(answer.value(QStringLiteral("map")).toObject()));
  } catch (const std::exception& e) {
    // Gone (its view deleted): the window closes the edit.
    qDebug().noquote() << QStringLiteral("Drawing sketch editor map not read: %1").arg(QString::fromUtf8(e.what()));
  }
}

void DrawingSketchEditor::reload() {
  if (!isActive()) {
    return;
  }
  readMap();
  m_view->logMap();
  m_controller->reload();
  m_sheet.update();
}

void DrawingSketchEditor::paint(QPainter& painter) {
  if (isActive()) {
    m_view->paint(painter);
  }
}

SelectionItem DrawingSketchEditor::itemAt(const QPointF& position) const {
  const QString entity = m_controller->entityAt(position);
  if (entity.isEmpty()) {
    return SelectionItem();
  }
  return entityItem(m_controller->model(), m_controller->uid(), entity);
}

void DrawingSketchEditor::hoverAt(const QPointF& position) {
  const SelectionItem item = itemAt(position);
  if (item.name == m_hovered) {
    return;
  }
  m_hovered = item.name;
  // As the 3D view tells what a click would pick (SketchViewSignals::hovered).
  emit m_view->viewSignals().hovered(item);
}

void DrawingSketchEditor::clickAt(const QPointF& position, Qt::KeyboardModifiers modifiers) {
  const SelectionItem item = itemAt(position);
  qDebug().noquote() << QStringLiteral("Drawing sketch editor picked %1")
                            .arg(item.isValid() ? item.name : QStringLiteral("nothing"));
  if (item.isValid()) {
    m_host->pick({item}, modifiers);
  } else if (!(modifiers & (Qt::ControlModifier | Qt::ShiftModifier)) && !m_host->selection().isEmpty()) {
    m_host->setSelection({});
  }
}

bool DrawingSketchEditor::sheetEvent(QEvent* event) {
  if (!isActive()) {
    return false;
  }
  switch (event->type()) {
  case QEvent::MouseMove: {
    const auto* e = static_cast<QMouseEvent*>(event);
    // The middle and right buttons stay the sheet's (pan, its menu).
    if ((e->buttons() & (Qt::MiddleButton | Qt::RightButton)) != 0) {
      return false;
    }
    if (m_pressed) {
      const QPointF moved = e->position() - m_pressAt;
      if (std::hypot(moved.x(), moved.y()) > sketch::kClickPixels) {
        m_pressMoved = true;
      }
      return true;
    }
    hoverAt(e->position());
    // The sheet's own hover (its views, its annotations) waits.
    return true;
  }
  case QEvent::MouseButtonPress: {
    const auto* e = static_cast<QMouseEvent*>(event);
    if (e->button() != Qt::LeftButton) {
      return false;
    }
    m_pressed = true;
    m_pressMoved = false;
    m_pressAt = e->position();
    m_sheet.setFocus(Qt::MouseFocusReason);
    return true;
  }
  case QEvent::MouseButtonRelease: {
    const auto* e = static_cast<QMouseEvent*>(event);
    if (e->button() != Qt::LeftButton) {
      return false;
    }
    const bool click = m_pressed && !m_pressMoved;
    m_pressed = false;
    if (click) {
      clickAt(e->position(), e->modifiers());
    }
    return true;
  }
  case QEvent::MouseButtonDblClick:
    return static_cast<QMouseEvent*>(event)->button() == Qt::LeftButton;
  case QEvent::ShortcutOverride:
  case QEvent::KeyPress: {
    auto* e = static_cast<QKeyEvent*>(event);
    const int key = e->key();
    const bool plain = e->modifiers() == Qt::NoModifier || e->modifiers() == Qt::KeypadModifier;
    const bool ours = plain && (key == Qt::Key_Escape || key == Qt::Key_Delete || key == Qt::Key_Backspace ||
                                key == Qt::Key_Return || key == Qt::Key_Enter);
    if (!ours) {
      return false;
    }
    if (event->type() == QEvent::ShortcutOverride) {
      // The key comes to the sheet as a key press, not to a shortcut.
      e->accept();
      return true;
    }
    if (key == Qt::Key_Escape) {
      // The tool ends, then the selection clears.
      if (m_controller->tool() != nullptr) {
        m_controller->cancel();
      } else if (!m_host->selection().isEmpty()) {
        m_host->setSelection({});
      }
    } else if (key == Qt::Key_Delete || key == Qt::Key_Backspace) {
      if (!m_host->selection().isEmpty()) {
        m_controller->deleteSelection();
      }
    } else {
      m_controller->confirm();
    }
    m_sheet.update();
    return true;
  }
  default:
    return false;
  }
}

} // namespace mitcad::drawings
