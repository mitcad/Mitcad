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
#include "../mcp/LogNames.hpp"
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
  // The sheet composes no frames of its own: painted is shown (mitcad#8159).
  emit m_signals.framePresented();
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

QPointF SheetSketchView::stepOnWidget(const gp_Vec& step) const {
  const QPointF along = m_map.alongSheet(
      QPointF(step.Dot(gp_Vec(m_plane.XDirection())), step.Dot(gp_Vec(m_plane.YDirection()))));
  return m_sheet.toWidget(along) - m_sheet.toWidget(QPointF(0.0, 0.0));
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
  // The map with all its digits, not as the log rounds it (describe).
  return QStringLiteral("sheet %1 | %2 %3 %4 %5 %6 %7")
      .arg(transformKey())
      .arg(m_map.scale, 0, 'g', 12)
      .arg(m_map.turn, 0, 'g', 12)
      .arg(m_map.anchor.x(), 0, 'g', 12)
      .arg(m_map.anchor.y(), 0, 'g', 12)
      .arg(m_map.place.x(), 0, 'g', 12)
      .arg(m_map.place.y(), 0, 'g', 12);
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
  // While a command's panel runs over the sketch (mitcad#6318): what the
  // panel holds, which the overlay draws as selected.
  const Selection& selection() const override {
    if (commandRuns() && m_commandPicks) {
      Selection held = m_commandPicks();
      // What a row of the panel shows (Check Sketch's Show).
      for (const SelectionItem& item : m_selection) {
        if (!held.contains(item)) {
          held.append(item);
        }
      }
      // The list is replaced only when the picks changed: a caller's
      // begin() and end() come from two calls, and must be of one list.
      if (held != m_held) {
        m_held = std::move(held);
      }
      return m_held;
    }
    return m_selection;
  }
  void setCommandPicks(std::function<Selection()> picks) { m_commandPicks = std::move(picks); }
  // The panel's use of the sketch, as the window has it for sketch mode.
  bool sketchAxesPickable() const override { return m_window.sketchAxesPickable(); }
  QStringList sketchAxisPicks() const override { return m_window.sketchAxisPicks(); }
  bool sketchSnapsPickable() const override { return m_window.sketchSnapsPickable(); }
  QStringList sketchSnapPicks() const override { return m_window.sketchSnapPicks(); }
  bool sketchDimensionsPickable() const override { return m_window.sketchDimensionsPickable(); }
  std::optional<SketchHandle> sketchHandle() const override { return m_window.sketchHandle(); }
  void dragSketchHandle(const SketchHandle& handle, double x, double y) override {
    m_window.dragSketchHandle(handle, x, y);
  }
  bool sketchPointerTaken() const override { return m_window.sketchPointerTaken(); }
  SketchPointerAnswer sketchPointerEvent(const SketchPointerEvent& event) override {
    return m_window.sketchPointerEvent(event);
  }
  std::vector<SketchGuide> sketchGuides() const override { return m_window.sketchGuides(); }
  void deliverPendingPicks() override { m_window.deliverPendingPicks(); }
  void setSelection(const Selection& items) override {
    m_selection = items;
    selectionChanged();
  }
  void pick(const Selection& items, Qt::KeyboardModifiers modifiers) override {
    if (commandRuns()) {
      m_window.pick(items, modifiers); // the panel's (mitcad#6318)
      return;
    }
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
  bool commandRuns() const { return m_controller != nullptr && m_controller->paused(); }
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
  std::function<Selection()> m_commandPicks;
  mutable Selection m_held; // what selection() last answered for a panel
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
  m_host->setCommandPicks([this] { return m_calls.picks ? m_calls.picks() : Selection(); });
  // The edge under the pointer is asked of the model once it rests, as the
  // drawing's own tools ask theirs.
  constexpr int kEdgeHoverMs = 40;
  m_edgeTimer.setSingleShot(true);
  m_edgeTimer.setInterval(kEdgeHoverMs);
  connect(&m_edgeTimer, &QTimer::timeout, this, [this] { markCommandEdge(); });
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
  endCommand();
  // What a tool has pending is not committed.
  m_controller->resetTool();
  m_controller->leave();
  m_host->clear();
  m_address = QJsonObject();
  m_hovered.clear();
  m_pressed = false;
  m_view->setInputTaken(false);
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
    m_modelSpace = answer.value(QStringLiteral("model_space")).toBool();
  } catch (const std::exception& e) {
    // Gone (its view deleted): the window closes the edit.
    qDebug().noquote() << QStringLiteral("Drawing sketch editor map not read: %1")
                              .arg(logname::text(QString::fromUtf8(e.what())));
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

Selection DrawingSketchEditor::selection() const { return m_host->selection(); }

bool DrawingSketchEditor::commandRuns() const { return isActive() && m_controller->paused(); }

void DrawingSketchEditor::beginCommand() {
  if (!isActive()) {
    return;
  }
  m_controller->stopTool();
  m_host->clear();
  m_pressed = false;
  hoverNothing();
  m_controller->setPaused(true);
}

void DrawingSketchEditor::endCommand() {
  if (!commandRuns()) {
    return;
  }
  m_pressed = false;
  hoverNothing();
  m_host->clear();
  m_controller->setPaused(false);
}

void DrawingSketchEditor::giveWay(bool toTool) {
  if (!isActive() || m_view->inputTaken() == toTool) {
    return;
  }
  m_pressed = false;
  if (toTool) {
    m_controller->stopTool();
    if (!m_host->selection().isEmpty()) {
      m_host->setSelection({});
    }
    hoverNothing();
  }
  m_view->setInputTaken(toTool);
  qDebug().noquote() << (toTool ? QStringLiteral("Drawing sketch editor: a tool of the drawing's has the sheet")
                                : QStringLiteral("Drawing sketch editor: has the sheet again"));
  m_sheet.update();
}

void DrawingSketchEditor::markPlaces(const QJsonArray& places) {
  QJsonArray marks;
  for (const QJsonValue& value : places) {
    const QJsonArray at = value.toObject().value(QStringLiteral("at")).toArray();
    if (at.size() < 2) {
      continue;
    }
    const QPointF point(at.at(0).toDouble(), at.at(1).toDouble());
    if (m_view->map().leavesOut(point)) {
      continue;
    }
    const QPointF sheet = m_view->map().toSheet(point);
    marks.append(QJsonObject{{QStringLiteral("point"), QJsonArray{sheet.x(), sheet.y()}}});
  }
  m_sheet.setHoverMarks(marks);
}

void DrawingSketchEditor::hoverNothing() {
  m_edgeTimer.stop();
  m_sheet.setHoverMarks(QJsonArray());
  if (!m_hovered.isEmpty()) {
    m_hovered.clear();
    emit m_view->viewSignals().hovered(SelectionItem());
  }
}

SelectionItem DrawingSketchEditor::commandItemAt(const QPointF& position) const {
  if (!m_calls.takes) {
    return SelectionItem();
  }
  // A point the input does not take (no corner, for Sketch Fillet) leaves
  // the click to the curve there, as the 3D view's pick filter does.
  for (const unsigned filter : {unsigned(sketch::PickAll), unsigned(sketch::PickCurves), unsigned(sketch::PickPoints)}) {
    const QString entity = m_controller->entityAt(position, filter);
    if (entity.isEmpty()) {
      continue;
    }
    const SelectionItem item = entityItem(m_controller->model(), m_controller->uid(), entity);
    if (item.isValid() && m_calls.takes(item)) {
      return item;
    }
  }
  return SelectionItem();
}

QJsonObject DrawingSketchEditor::commandEdgeAt(const QPointF& position) const {
  if (!m_calls.takesKind || !m_calls.takesKind(SelectKind::Edge)) {
    return {};
  }
  const QPointF at = m_sheet.toSheet(position);
  QJsonObject query{{QStringLiteral("drawing"), m_address.value(QStringLiteral("drawing"))},
                    {QStringLiteral("view"), m_address.value(QStringLiteral("view"))},
                    {QStringLiteral("at"), QJsonArray{at.x(), at.y()}}};
  if (m_modelSpace) {
    query.insert(QStringLiteral("query"), QStringLiteral("drafting_viewport_curve"));
  } else {
    query.insert(QStringLiteral("query"), QStringLiteral("drawing_pick"));
    query.insert(QStringLiteral("sheet"), m_calls.sheet ? m_calls.sheet() : 0);
    query.insert(QStringLiteral("want"), QStringLiteral("edge"));
  }
  try {
    const QJsonObject answer = m_window.queryObject(query);
    const QString found = m_modelSpace ? QStringLiteral("drafted") : QStringLiteral("pick");
    return answer.value(found).isObject() ? answer : QJsonObject();
  } catch (const std::exception& e) {
    qDebug().noquote() << QStringLiteral("Drawing sketch editor edge not read: %1")
                              .arg(logname::text(QString::fromUtf8(e.what())));
    return {};
  }
}

void DrawingSketchEditor::markCommandEdge() {
  // Not while a job holds the model: the next move asks again.
  if (!commandRuns() || !m_window.modelReadableNow()) {
    return;
  }
  m_sheet.setHoverMarks(commandEdgeAt(m_edgeAt).value(QStringLiteral("items")).toArray());
}

void DrawingSketchEditor::commandClickAt(const QPointF& position, Qt::KeyboardModifiers modifiers) {
  if (m_window.modelBusy()) {
    // A preview computes: the click's pick after it, as the 3D view's.
    m_window.whenIdle(this, [this, position, modifiers] {
      if (commandRuns()) {
        commandClickAt(position, modifiers);
      }
    });
    return;
  }
  SelectionItem item = commandItemAt(position);
  QString picked = item.name;
  if (!item.isValid()) {
    const QJsonObject answer = commandEdgeAt(position);
    const QJsonObject pick = answer.value(QStringLiteral("pick")).toObject();
    const QJsonObject drafted = answer.value(QStringLiteral("drafted")).toObject();
    if (!drafted.isEmpty()) {
      const QString seen = answer.value(QStringLiteral("seen")).toString();
      item = draftedCurveItem(drafted, seen);
      picked = QStringLiteral("a drafted ") + seen;
    } else if (!pick.isEmpty()) {
      item.kind = SelectKind::Edge;
      item.owner = pick.value(QStringLiteral("body")).toString();
      item.name = pick.value(QStringLiteral("edge")).toString();
      item.geometry = answer.value(QStringLiteral("seen")).toString();
      item.occurrence = pick.value(QStringLiteral("occurrence")).toString();
      picked = QStringLiteral("an edge of the view");
    }
  }
  qDebug().noquote() << QStringLiteral("Drawing sketch editor command pick: %1")
                            .arg(item.isValid() ? picked : QStringLiteral("nothing"));
  if (item.isValid()) {
    m_host->pick({item}, modifiers);
  }
}

void DrawingSketchEditor::hoverAt(const QPointF& position) {
  const SelectionItem item = commandRuns() ? commandItemAt(position) : itemAt(position);
  if (commandRuns() && m_calls.takesKind && m_calls.takesKind(SelectKind::Edge)) {
    if (item.isValid()) {
      m_edgeTimer.stop();
      m_sheet.setHoverMarks(QJsonArray());
    } else {
      m_edgeAt = position;
      m_edgeTimer.start();
    }
  }
  if (item.name == m_hovered) {
    return;
  }
  m_hovered = item.name;
  // As the 3D view tells what a click would pick (SketchViewSignals::hovered).
  emit m_view->viewSignals().hovered(item);
}

void DrawingSketchEditor::clickAt(const QPointF& position, Qt::KeyboardModifiers modifiers) {
  if (commandRuns()) {
    commandClickAt(position, modifiers);
    return;
  }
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
  // While a tool of the drawing's own is on, the sheet has its clicks and
  // its Esc (mitcad#6816).
  if (!isActive() || m_view->inputTaken()) {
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
    if (commandRuns()) {
      // The panel's (mitcad#6318); Delete deletes nothing under it.
      const bool escape = key == Qt::Key_Escape;
      const std::function<void()> call =
          escape ? m_calls.cancel : key == Qt::Key_Return || key == Qt::Key_Enter ? m_calls.ok : nullptr;
      if (call) {
        call();
      }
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
