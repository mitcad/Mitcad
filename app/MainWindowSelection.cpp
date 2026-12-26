// SPDX-License-Identifier: MIT
// Sketch selection filters (mitcad#217; framework/SelectionScope.hpp):
//   - While a sketch is edited, what a click and a window select is the
//     sketch's three-state filter, per category: the sketch's ordinary,
//     construction and projected geometry, its dimensions, its constraints,
//     its profiles, body edges in sight and behind faces, faces, vertices,
//     bodies, components and planes, axes and points. Other sketches'
//     geometry is never selectable. Every sketch edit starts with the
//     defaults; the SOLID tab's filters are separate and stay as they were.
//   - The SKETCH tab's Selection Filter control shows the rows; a click on
//     a row cycles it (empty, square, cross), Reset to Defaults restores
//     them.
//   - Shift with a click widens it to the empty rows (the view's scope, and
//     sketch mode's dimensions and constraints); Ctrl adds and removes; a
//     window collects every kind the filter lets a window take.
//   - Project has its own context of source rows while it runs, which the
//     control shows; the sketch's come back as they were on OK and Cancel.
#include "MainWindow.hpp"

#include <utility>

#include <QAction>
#include <QCoreApplication>
#include <QMenu>
#include <QSignalBlocker>
#include <QToolButton>
#include <QWidgetAction>
#include <QtLogging>

#include "framework/CommandRegistry.hpp"
#include "framework/Icons.hpp"
#include "framework/Ribbon.hpp"
#include "framework/RibbonLabels.hpp"
#include "framework/SelectionFilterPanel.hpp"
#include "framework/TestSync.hpp"
#include "sketch/Sketch3dController.hpp"
#include "sketch/SketchController.hpp"
#include "view/SelectionLook.hpp"

namespace mitcad {

void MainWindow::setUpSelectionScope() {
  // What the hover and the next click take changes with Shift (UI tests).
  connect(m_viewer, &OcctViewer::shiftChanged, this, [this](bool held) {
    if (activeSelectionScope() != nullptr) {
      qDebug().noquote() << (held ? QStringLiteral("Selection filter widened (Shift)")
                                  : QStringLiteral("Selection filter as set"));
    }
  });
  // For UI tests: what a click would take under the pointer.
  if (qEnvironmentVariableIsSet("MITCAD_LOG_PICKS")) {
    connect(
        m_viewer, &OcctViewer::hovered, this,
        [this](const SelectionItem& item) {
          if (activeSelectionScope() == nullptr) {
            // With no command: what the idle selection's click would take
            // (mitcad#1955: a surface body's free edge, not the face beside
            // it).
            if (m_mode == Mode::Idle) {
              qDebug().noquote() << QStringLiteral("Idle hover: %1")
                                        .arg(item.isValid() ? item.logDescription() : QStringLiteral("nothing"));
            }
            // Create Sketch's plane pick (mitcad#3231): the plane or face a
            // click would take, nothing behind a face it refuses.
            if (m_mode == Mode::PickPlane) {
              qDebug().noquote() << QStringLiteral("Create Sketch hover: %1")
                                        .arg(item.isValid() ? item.logDescription() : QStringLiteral("nothing"));
            }
            return;
          }
          qDebug().noquote() << QStringLiteral("Sketch hover: %1")
                                    .arg(item.isValid() ? item.logDescription() : QStringLiteral("nothing"));
        },
        Qt::QueuedConnection);
  }
  // The datums' pick places move with the camera: logged again once it
  // rests (a place logged before the view was laid out is 0,0, mitcad#318).
  if (qEnvironmentVariableIsSet("MITCAD_LOG_PICKS")) {
    connect(m_viewer, &OcctViewer::cameraRested, this, [this] { logDatumPlaces(); });
  }
  // Where a click hits the bodies' edges once the camera rests: only on
  // request, every edge is tried in the view (tools/ui-sketch-select-test.sh).
  if (qEnvironmentVariableIsSet("MITCAD_LOG_EDGE_PLACES")) {
    connect(m_viewer, &OcctViewer::cameraRested, this, [this] {
      if (m_mode == Mode::Sketch && m_sketch->tool() == nullptr) {
        logSketchPickPlaces();
      }
    });
  }
}

QAction* MainWindow::createSketchFilterAction() {
  auto* menu = new QMenu(tr("Selection Filter"), this);
  m_selectionFilterPanel = new SelectionFilterPanel([this] { return activeSelectionScope(); },
                                                    [this](const QString& what) { selectionScopeChanged(what); },
                                                    this);
  if (m_nativeUi) {
    m_selectionFilterPanel->setParent(this);
    m_selectionFilterPanel->hide();
    for (int i = 0; i < kFilterRowCount; ++i) {
      menu->addAction(m_selectionFilterPanel->rowAction(static_cast<FilterRow>(i)));
    }
    menu->addSeparator();
    menu->addAction(m_selectionFilterPanel->resetAction());
  } else {
    auto* holder = new QWidgetAction(menu);
    holder->setDefaultWidget(m_selectionFilterPanel);
    menu->addAction(holder);
  }
  m_sketchFilterAction = new QAction(themeIcon(QStringLiteral("filter")), tr("Selection Filter"), this);
  m_sketchFilterAction->setObjectName(QStringLiteral("sketchSelectionFilter"));
  m_sketchFilterAction->setMenu(menu);
  m_sketchFilterAction->setToolTip(tr("What a click and a window select in the sketch"));
  // Under its icon in the Select group (mitcad#5039), as the model's filter
  // (mitcad#5574: the short form, whole under the icon).
  m_sketchFilterAction->setProperty(kRibbonActionShortLabel, QCoreApplication::translate("RibbonLabel", "Filter"));
  return m_sketchFilterAction;
}

const SelectionScope* MainWindow::commandScope() const {
  return m_commandScope ? &*m_commandScope : nullptr;
}

QString MainWindow::editedSketch() const {
  return editingSketchUid(); // a planar or a 3D sketch (mitcad#1524)
}

// What the edited sketch has (mitcad#6690): sketch mode's model, which each
// refresh reads again, so that a command's session tells what its applied
// preview made.
QSet<QString> MainWindow::editedSketchItems() const {
  QSet<QString> ids;
  const auto add = [&ids](const auto& items) {
    for (const auto& item : items) {
      ids.insert(item.id);
    }
  };
  if (m_sketch3d != nullptr && m_sketch3d->isActive()) {
    const sketch::Sketch3dModel& model = m_sketch3d->model();
    add(model.points);
    add(model.curves);
    add(model.items);
    for (const QString& id : model.textIds) {
      ids.insert(id);
    }
  } else if (m_sketch != nullptr && m_sketch->isActive()) {
    const sketch::SketchModel& model = m_sketch->model();
    add(model.points);
    add(model.curves);
    add(model.dimensions);
    add(model.constraints);
    add(model.texts);
  }
  return ids;
}

bool MainWindow::editedSketchHas(const QString& id) const {
  if (m_sketch3d != nullptr && m_sketch3d->isActive()) {
    const sketch::Sketch3dModel& model = m_sketch3d->model();
    return model.point(id) != nullptr || model.curve(id) != nullptr || model.item(id) != nullptr ||
           model.textIds.contains(id);
  }
  if (m_sketch == nullptr || !m_sketch->isActive()) {
    return false;
  }
  const sketch::SketchModel& model = m_sketch->model();
  return model.point(id) != nullptr || model.curve(id) != nullptr || model.dimension(id) != nullptr ||
         model.constraint(id) != nullptr || model.text(id) != nullptr;
}

// Also of a command set aside while Measure runs over it (mitcad#2769): its
// preview stays applied.
bool MainWindow::sketchItemPreviewed(const QString& id) const {
  const QString edited = editingSketchUid();
  return (m_session != nullptr && m_session->previewMade(edited, id)) ||
         (!m_overSession.isNull() && m_overSession->previewMade(edited, id));
}

SelectionScope* MainWindow::activeSelectionScope() {
  if (m_commandScope) {
    return &*m_commandScope;
  }
  return m_sketch != nullptr && m_sketch->isActive() ? &m_sketchScope : nullptr;
}

FilterRow MainWindow::sketchRowOf(const SelectionItem& item) const {
  const sketch::SketchModel& model = m_sketch->model();
  // The sketch's axes and origin, which a click selects with no tool
  // running (mitcad#899), as construction geometry.
  if (sketch::isAxisSelection(item)) {
    return FilterRow::ConstructionGeometry;
  }
  if (item.kind == SelectKind::SketchPoint) {
    if (const sketch::PointData* point = model.point(item.name)) {
      return point->reference      ? FilterRow::ProjectedGeometry
             : point->construction ? FilterRow::ConstructionGeometry
                                   : FilterRow::SketchGeometry;
    }
  } else if (const sketch::CurveData* curve = model.curve(item.name)) {
    return curve->reference      ? FilterRow::ProjectedGeometry
           : curve->construction ? FilterRow::ConstructionGeometry
                                 : FilterRow::SketchGeometry;
  }
  return FilterRow::SketchGeometry; // a text, or what the model no longer has
}

void MainWindow::applySketchScope(bool drawing) {
  if (drawing) {
    m_viewer->setPickFilter(SelectFilter());
    return;
  }
  const QString uid = m_sketch->uid();
  m_viewer->setPickScope(m_sketchScope.kinds(false), m_sketchScope.kinds(true),
                         [this, uid](const SelectionItem& item, const PickCase& how) {
                           return scopeAccepts(m_sketchScope, item, how, uid,
                                               [this](const SelectionItem& own) { return sketchRowOf(own); });
                         });
}

bool MainWindow::sketchClickable(const SelectionItem& item, bool expanded) const {
  if (m_mode != Mode::Sketch) {
    return true;
  }
  PickCase how;
  how.expanded = expanded;
  return scopeAccepts(m_sketchScope, item, how, m_sketch->uid(),
                      [this](const SelectionItem& own) { return sketchRowOf(own); });
}

// The sketch's axes as picks of a command's input in the sketch
// (InputDef::sketchAxes, mitcad#876: Mirror's line).
bool MainWindow::sketchAxesPickable() const {
  return m_session && m_commandInSketch && m_session->activeTakesSketchAxes();
}

QStringList MainWindow::sketchAxisPicks() const {
  QStringList axes;
  if (!m_session || !m_commandInSketch) {
    return axes;
  }
  for (const InputDef& input : m_session->def().inputs) {
    if (input.type != InputDef::Type::Selection || !input.sketchAxes) {
      continue;
    }
    for (const SelectionItem& item : m_session->state().items(input.id)) {
      if (item.owner == commandSketch()->uid() && !commandSketch()->model().axisOf(item.name).isEmpty()) {
        axes << item.name;
      }
    }
  }
  return axes;
}

// A command's input that takes the edited sketch's dimensions (mitcad#3525:
// Rectangular Pattern's Size Dimension): the sketch picks them by their
// values while the panel runs.
bool MainWindow::sketchDimensionsPickable() const {
  return m_session && m_commandInSketch && m_session->activeTakes(SelectKind::SketchDimension);
}

// A command's inputs that pick points with the sketch's snaps
// (InputDef::sketchSnaps, mitcad#1563: Move/Copy's Point to Point).
bool MainWindow::sketchSnapsPickable() const {
  return m_session && m_commandInSketch && m_session->activeTakesSketchSnaps();
}

QStringList MainWindow::sketchSnapPicks() const {
  QStringList picks;
  if (!m_session || !m_commandInSketch) {
    return picks;
  }
  // The edited sketch's, a 3D one's (mitcad#6144) and the sheet's
  // (mitcad#6318) too.
  const bool spatial = m_sketch3d != nullptr && m_sketch3d->isActive();
  const QString edited = spatial ? m_sketch3d->uid() : commandSketch()->uid();
  for (const InputDef& input : m_session->def().inputs) {
    if (input.type != InputDef::Type::Selection || !input.sketchSnaps ||
        (input.visible && !input.visible(m_session->state()))) {
      continue;
    }
    for (const SelectionItem& item : m_session->state().items(input.id)) {
      if (item.owner == edited) {
        picks << item.name;
      }
    }
  }
  return picks;
}

// The running command's handle in the sketch (CommandDef::sketchHandle,
// mitcad#1563: Move/Copy's arrow pair).
std::optional<SketchHandle> MainWindow::sketchHandle() const {
  if (!m_session || !m_commandInSketch) {
    return std::nullopt;
  }
  return m_session->sketchHandle();
}

void MainWindow::dragSketchHandle(const SketchHandle& handle, double x, double y) {
  if (!m_session || !m_commandInSketch) {
    return;
  }
  if (!handle.x.isEmpty()) {
    m_session->handleDragged(handle.x, x);
  }
  if (!handle.y.isEmpty() && m_session) {
    m_session->handleDragged(handle.y, y);
  }
}

// The running command's own use of the pointer in the sketch
// (CommandDef::sketchPointer, mitcad#2674: Trace Image). Finish (a
// double-click that ends a magnetic path, a click on its start) presses
// OK once the event is over.
bool MainWindow::sketchPointerTaken() const {
  return m_session && m_commandInSketch && m_session->takesSketchPointer();
}

SketchPointerAnswer MainWindow::sketchPointerEvent(const SketchPointerEvent& event) {
  if (!sketchPointerTaken()) {
    return SketchPointerAnswer::Ignored;
  }
  const SketchPointerAnswer answer = m_session->sketchPointerEvent(event);
  if (answer == SketchPointerAnswer::Finish) {
    qDebug().noquote() << QStringLiteral("Sketch pointer of %1: OK").arg(m_session->def().name);
    TestSync::singleShot(0, this, [this] {
      if (m_session && m_commandInSketch) {
        confirm();
      }
    });
  }
  return answer;
}

std::vector<SketchGuide> MainWindow::sketchGuides() const {
  if (!m_session || !m_commandInSketch) {
    return {};
  }
  return m_session->sketchGuides();
}

Selection MainWindow::sketchWindowItems(const Selection& items) const {
  Selection taken = items;
  // Dimensions and constraints each by their own row (GitHub #388): a
  // window takes only the kinds whose row is a cross.
  const bool dimensions = m_sketchScope.state(FilterRow::Dimensions) == FilterState::Window;
  const bool constraints = m_sketchScope.state(FilterRow::Constraints) == FilterState::Window;
  if (dimensions || constraints) {
    for (const SelectionItem& item :
         m_sketch->annotationsIn(m_viewer->lastWindow(), m_viewer->lastWindowCrossing())) {
      const bool wanted = item.kind == SelectKind::SketchDimension ? dimensions : constraints;
      if (wanted && !taken.contains(item)) {
        taken.append(item);
      }
    }
  }
  return taken;
}

void MainWindow::beginCommandScope(const CommandDef& def) {
  m_commandScope.reset();
  // The sheet has no selection filter (mitcad#6318).
  if (!m_commandInSketch || m_commandOnSheet) {
    return;
  }
  m_commandScope = commandSelectionScope(def.id);
  if (m_commandScope) {
    selectionScopeChanged(QStringLiteral("defaults"));
  }
}

void MainWindow::endCommandScope() {
  if (!m_commandScope) {
    return;
  }
  // The view's test refers to the context: it goes first.
  m_viewer->setPickFilter(SelectFilter());
  m_commandScope.reset();
  if (m_sketch->isActive()) {
    // The sketch's rows as they were before the command.
    selectionScopeChanged(QStringLiteral("restored"));
  } else if (m_selectionFilterPanel != nullptr) {
    m_selectionFilterPanel->refresh();
  }
}

void MainWindow::selectionScopeChanged(const QString& what) {
  if (m_selectionFilterPanel != nullptr) {
    m_selectionFilterPanel->refresh();
  }
  const SelectionScope* scope = activeSelectionScope();
  if (scope == nullptr) {
    return;
  }
  qDebug().noquote() << QStringLiteral("Selection filter %1 %2: %3").arg(scope->name(), what, scope->describe());
  if (m_commandScope) {
    if (m_session) {
      m_session->scopeChanged();
    }
  } else if (m_mode == Mode::Sketch) {
    updateIdleView();
  }
  if (what == QStringLiteral("defaults") && !m_commandScope) {
    // Where the control is, for UI tests (once the SKETCH tab is laid out).
    TestSync::singleShot(300, this, [this] {
      if (m_ribbon == nullptr || m_sketchFilterAction == nullptr) {
        return;
      }
      for (const QToolButton* button : m_ribbon->findChildren<QToolButton*>()) {
        if (button->defaultAction() == m_sketchFilterAction && button->isVisible()) {
          const QPoint at = button->mapTo(window(), button->rect().center());
          qDebug().noquote() << QStringLiteral("Selection filter button at %1,%2").arg(at.x()).arg(at.y());
        }
      }
    });
  }
}

void MainWindow::logSketchPickPlaces() {
  qDebug().noquote() << "Sketch pick places:";
  for (const OcctViewer::EdgePlace& place : m_viewer->edgePlaces()) {
    const QPoint at = m_viewer->mapTo(window(), place.at);
    qDebug().noquote() << QStringLiteral("Sketch pick edge %1/%2 %3 at %4,%5")
                              .arg(place.item.owner, place.item.name,
                                   place.sight == EdgeSight::Occluded ? QStringLiteral("occluded")
                                                                      : QStringLiteral("visible"))
                              .arg(at.x())
                              .arg(at.y());
  }
}

void MainWindow::applySelectionLook() {
  // The widths and OCCT's own selection; the highlights shown drawn again.
  m_viewer->setSelectionLook(savedSelectionLook());
  // The selection and the hover outside a command in their new colours
  // (Preferences › Display › Hover color, mitcad#3270; a command's
  // highlights and its inputs' hover keep the command's colours, and the
  // hover's colour comes back when it ends, updateIdleView).
  if (m_mode != Mode::Command) {
    m_viewer->setHoverColor(hoverColor());
    updateIdleHighlights();
  }
  // Sketch mode's selection, painted over the view.
  if (m_sketch != nullptr && m_sketch->isActive()) {
    m_sketch->refreshView();
  }
}

// ---------------------------------------------------------------------------
// Quick selection filters (mitcad#3857, GitHub mitcad/Mitcad#1292): the
// SOLID tab's Selection Filters menu has Unrestricted (every row on) and
// Only (one row alone) above its rows; these commands do the same for keys
// of the user's own (Tools › Keyboard Shortcuts) and the command search.
// With every row on a click on a body still picks its face (the face's
// pick priority is above the whole body's), so Unrestricted keeps faces
// first. A command's panel keeps its own pick filter.

void MainWindow::registerSelectionFilterCommands() {
  const auto add = [this](const char* id, const QString& name, const QString& tooltip, int only) {
    CommandDef def;
    def.id = QString::fromLatin1(id);
    def.name = name;
    def.icon = QStringLiteral("filter");
    def.tooltip = tooltip;
    def.kind = CommandDef::Kind::Action;
    def.mode = CommandDef::Mode::Model;
    def.keywords = {QStringLiteral("selection filter"), QStringLiteral("filter"), QStringLiteral("select"),
                    QStringLiteral("only"), QStringLiteral("pick")};
    def.run = [this, only] { chooseIdleFilter(only); };
    m_registry->add(def);
  };
  add("view.selection_filter_unrestricted", tr("Unrestricted Selection"),
      tr("Lets a click select every kind; a face before the body it lies on"), 0);
  add("view.selection_filter_only_bodies", tr("Select Only Bodies"), tr("Lets a click select only bodies"),
      SelectFilter(SelectKind::Body).toInt());
  add("view.selection_filter_only_faces", tr("Select Only Faces"), tr("Lets a click select only faces"),
      SelectFilter(SelectKind::Face).toInt());
  add("view.selection_filter_only_edges", tr("Select Only Edges"), tr("Lets a click select only edges"),
      SelectFilter(SelectKind::Edge).toInt());
  add("view.selection_filter_only_vertices", tr("Select Only Vertices"), tr("Lets a click select only vertices"),
      SelectFilter(SelectKind::Vertex).toInt());
  add("view.selection_filter_only_profiles", tr("Select Only Profiles"), tr("Lets a click select only profiles"),
      SelectFilter(SelectKind::Profile).toInt());
  add("view.selection_filter_only_sketch_curves", tr("Select Only Sketch Curves"),
      tr("Lets a click select only sketch curves"), SelectFilter(SelectKind::SketchCurve).toInt());
  add("view.selection_filter_only_sketch_points", tr("Select Only Sketch Points"),
      tr("Lets a click select only sketch points"), SelectFilter(SelectKind::SketchPoint).toInt());
  add("view.selection_filter_only_construction", tr("Select Only Construction Geometry"),
      tr("Lets a click select only construction planes, axes and points"), kConstructionGeometry.toInt());
  // Select Parent and Select Child beside them (mitcad#5212,
  // MainWindowSelectionStep.cpp).
  registerSelectionStepCommands();
}

void MainWindow::chooseIdleFilter(int only) {
  if (m_filterActions.isEmpty() || (only != 0 && !m_filterActions.contains(only))) {
    return;
  }
  bool changed = false;
  for (const int key : std::as_const(m_filterOrder)) {
    QAction* filter = m_filterActions.value(key);
    const bool on = only == 0 || key == only;
    if (filter->isChecked() != on) {
      // One change for them all: no line and no view update per row.
      const QSignalBlocker blocker(filter);
      filter->setChecked(on);
      changed = true;
    }
  }
  qDebug().noquote() << (only == 0 ? QStringLiteral("Selection filters: unrestricted")
                                   : QStringLiteral("Selection filters: only %1")
                                         .arg(m_filterActions.value(only)->text().remove(QLatin1Char('&'))));
  syncFilterChoices();
  if (changed) {
    updateIdleView();
  }
}

void MainWindow::syncFilterChoices() {
  int on = 0;
  int single = 0;
  for (auto it = m_filterActions.cbegin(); it != m_filterActions.cend(); ++it) {
    if (it.value()->isChecked()) {
      ++on;
      single = it.key();
    }
  }
  if (m_filterUnrestricted != nullptr) {
    m_filterUnrestricted->setChecked(!m_filterActions.isEmpty() && on == m_filterActions.size());
  }
  for (auto it = m_filterOnlyActions.cbegin(); it != m_filterOnlyActions.cend(); ++it) {
    it.value()->setChecked(on == 1 && it.key() == single);
  }
}

} // namespace mitcad
