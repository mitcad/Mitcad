// SPDX-License-Identifier: MIT
// In-app tutorials (mitcad#2012, docs/tutorials.md): the guide step shown
// in a design window (TutorialGuide), its target found as the UI names it
// (a command's visible button, an input of the open panel, a Browser row,
// the view), what it asks of the window (the open command and its inputs,
// the picks, whether a command is open), and Help › Leave Tutorial.
#include "../MainWindow.hpp"

#include <algorithm>
#include <cmath>
#include <stdexcept>
#include <utility>

#include <BRepAdaptor_Curve.hxx>
#include <BRepBndLib.hxx>
#include <BRep_Tool.hxx>
#include <Bnd_Box.hxx>
#include <Standard_Failure.hxx>
#include <TopExp_Explorer.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Edge.hxx>
#include <TopoDS_Shape.hxx>
#include <gp_Pnt.hxx>

#include <QAbstractButton>
#include <QAction>
#include <QMenu>
#include <QPointF>
#include <QRectF>
#include <QTreeWidget>
#include <QtLogging>

#include "../drawings/DrawingWorkspace.hpp"
#include "../framework/CommandRegistry.hpp"
#include "../framework/Ribbon.hpp"
#include "../framework/TestSync.hpp"
#include "../sketch/Sketch3dController.hpp"
#include "GuideStep.hpp"
#include "TutorialGuide.hpp"

namespace mitcad {
namespace {

// `widget`'s rectangle in `window`'s coordinates, across windows (a card of
// native glass is a window of its own).
QRect rectIn(const QWidget* widget, const QWidget* window, const QRect& local) {
  return QRect(window->mapFromGlobal(widget->mapToGlobal(local.topLeft())), local.size());
}

// The Browser row a step's Browser target names: by its name in full, else
// by the name's start, the first one in sight; null when none is in sight.
// The outline's row and the row whose Show eye the step holds back
// (mitcad#3802).
QTreeWidgetItem* guideBrowserRow(const QTreeWidget* tree, const QString& name) {
  QList<QTreeWidgetItem*> rows = tree->findItems(name, Qt::MatchExactly | Qt::MatchRecursive);
  if (rows.isEmpty()) {
    rows = tree->findItems(name, Qt::MatchStartsWith | Qt::MatchRecursive);
  }
  for (QTreeWidgetItem* row : rows) {
    const QRect rect = tree->visualItemRect(row);
    if (!rect.isEmpty() && tree->viewport()->rect().intersects(rect)) {
      return row;
    }
  }
  return nullptr;
}

// A pick's kind as a guide step names it ("sketch_curve").
QString guideKind(SelectKind kind) {
  QString name = SelectionItem::kindName(kind);
  name.replace(QLatin1Char(' '), QLatin1Char('_'));
  return name;
}

// The pick kind of a guide step's entity (mitcad#3254); None for a kind no
// entity has.
SelectKind guideEntityKind(const QString& kind) {
  static const SelectKind kinds[] = {SelectKind::SketchCurve, SelectKind::SketchPoint, SelectKind::Profile,
                                     SelectKind::Face,        SelectKind::Edge,        SelectKind::Vertex,
                                     SelectKind::Body};
  for (const SelectKind candidate : kinds) {
    if (guideKind(candidate) == kind) {
      return candidate;
    }
  }
  return SelectKind::None;
}

// A guide entity's shape is outlined from this many of its edges at most;
// a larger one (a whole body of many faces) by its bounding box.
constexpr int kGuideOutlineEdges = 400;
// Points along each edge whose places on the screen bound the outline.
constexpr int kGuideEdgeSamples = 16;
// An outline is at least this wide and high (a point's, a short edge's).
constexpr int kGuideOutlineMinimum = 16;

} // namespace

void MainWindow::registerTutorialCommands() {
  CommandDef tutorials;
  tutorials.id = QStringLiteral("help.tutorials");
  tutorials.name = tr("Tutorials…");
  tutorials.icon = QStringLiteral("tutorial");
  tutorials.tooltip = tr("Shows the tutorials on the Start page, where one starts in a design of its own");
  tutorials.kind = CommandDef::Kind::Action;
  tutorials.mode = CommandDef::Mode::Any;
  tutorials.keywords = {QStringLiteral("tutorial"), QStringLiteral("lesson"), QStringLiteral("learn"),
                        QStringLiteral("course"), QStringLiteral("guide"), QStringLiteral("help")};
  tutorials.run = [this] { showTutorials(); };
  m_registry->add(tutorials);

  CommandDef leave;
  leave.id = QString::fromLatin1(kLeaveTutorialCommand);
  leave.name = tr("Leave Tutorial");
  leave.icon = QStringLiteral("close");
  leave.tooltip = tr("Ends the tutorial and its step; all of MitCad's input is free again");
  leave.kind = CommandDef::Kind::Action;
  leave.mode = CommandDef::Mode::Any;
  leave.keywords = {QStringLiteral("tutorial"), QStringLiteral("guide"), QStringLiteral("lesson")};
  leave.duringCommands = true;
  leave.enabled = [this] {
    return (m_guide != nullptr && (m_guide->active() || m_guide->holding())) || tutorialOpen();
  };
  leave.run = [this] { leaveTutorial(); };
  m_registry->add(leave);
}

TutorialGuide* MainWindow::guide() {
  if (m_guide != nullptr) {
    return m_guide;
  }
  GuideHost host;
  host.window = this;
  host.viewer = m_viewer;
  host.targetRect = [this](const GuideStep& step) { return guideTargetRect(step); };
  host.openCommand = [this] { return m_session ? m_session->def().id : QString(); };
  host.inputText = [this](const QString& key) {
    if (!m_session) {
      return QString();
    }
    const QString text = m_session->state().text(key);
    return text.isEmpty() ? m_session->state().expression(key) : text;
  };
  host.pickedKinds = [this] {
    QStringList kinds;
    for (const SelectionItem& item : m_selection) {
      const QString kind = guideKind(item.kind);
      if (!kinds.contains(kind)) {
        kinds << kind;
      }
    }
    return kinds;
  };
  // Each pick as the entity it is (mitcad#3254): a step on an exact one
  // tells the sides of a rectangle apart, and an occurrence from another.
  host.pickedEntities = [this] {
    QList<GuideEntity> entities;
    for (const SelectionItem& item : m_selection) {
      entities << GuideEntity{guideKind(item.kind), item.owner, item.name, item.occurrence};
    }
    return entities;
  };
  host.findEntity = [this](const GuideEntity& entity, GuideEntity* resolved, QRect* place) {
    return findGuideEntity(entity, resolved, place);
  };
  // No drawing's tool on either (mitcad#3253): Escape ends that tool, not
  // the step.
  host.idle = [this] {
    return m_mode == Mode::Idle && !m_session && guideTool() == QLatin1String(kGuideSelectionTool);
  };
  host.mode = [this] {
    // DocumentSession::Mode's order.
    static const char* const modes[] = {"idle", "pick_plane", "sketch", "command"};
    return QString::fromLatin1(modes[static_cast<int>(m_mode)]);
  };
  host.leave = [this] { trigger(QString::fromLatin1(kLeaveTutorialCommand)); };
  // The toolbar's workspace and tab (mitcad#2370).
  host.workspaceListOpen = [this] { return m_ribbon != nullptr && m_ribbon->workspaceListOpen(); };
  host.workspace = [this] { return m_ribbon != nullptr ? m_ribbon->workspace() : QString(); };
  host.tab = [this] { return m_ribbon != nullptr ? m_ribbon->currentTab() : QString(); };
  host.navigationPress = [this](const QPoint& position, Qt::MouseButton button, Qt::KeyboardModifiers keys) {
    return m_viewer != nullptr && m_viewer->navigationPress(position, button, keys);
  };
  // A 2D sketch's drawing tool's value box (mitcad#2440): shown now, and
  // its text when the user typed it.
  host.toolField = [this](const QString& key, QString* typed) {
    if (m_mode != Mode::Sketch || m_sketch == nullptr || !m_sketch->isActive() || m_sketch->tool() == nullptr ||
        !m_sketch->hasField(key)) {
      return false;
    }
    *typed = m_sketch->typed(key) ? m_sketch->fieldText(key).trimmed() : QString();
    return true;
  };
  // A job computing the model holds back what completes a step (mitcad#2440).
  host.busy = [this] { return modelBusy(); };
  // The interactive tool on, and its changes (mitcad#3253).
  host.activeTool = [this] { return guideTool(); };
  host.syncTool = [this] { noteGuideTool(QStringLiteral("ended")); };
  // The Show eye of a selection step's Browser row (mitcad#3802).
  host.browserTargetEye = [this](const GuideStep& step, const QWidget* widget, const QPoint& global) {
    return guideBrowserEyeAt(step, widget, global);
  };
  // A panel's input scrolled out of the panel's page (mitcad#3801): the
  // page scrolled to show it; an input the panel does not show (yet) is
  // asked again at the next tick, and never scrolls anything.
  host.revealTarget = [this](const GuideStep& step) {
    if (step.target != GuideStep::Target::Input) {
      return true;
    }
    return m_session && m_session->revealInputInView(step.targetName);
  };
  // The panel's OK held by a step with holdCommit (mitcad#3862): the
  // panel's inputs for the page, whether a value typed is still being
  // taken, and the panel the callout keeps clear of beside its OK.
  host.panelState = [this] { return tutorialPanel(); };
  host.panelBusy = [this] { return m_session && m_session->scriptBusy(); };
  host.calloutClear = [this](const GuideStep& step, const QRect& target) {
    if (step.target != GuideStep::Target::PanelButton || target.isNull() || !m_session) {
      return QRect();
    }
    const QRect panel = m_session->panelShownRect();
    return panel.isNull() ? QRect() : QRect(mapFromGlobal(panel.topLeft()), panel.size());
  };
  m_guide = new TutorialGuide(std::move(host), this);
  // A drawing tool's clicks and Enter in a 2D sketch, checked by the step
  // (mitcad#2440): its point where it snapped, its value box's value.
  if (m_sketch != nullptr) {
    m_sketch->setGuideCheck([this](const sketch::Snap* snap) {
      if (m_guide == nullptr || !m_guide->active()) {
        return true;
      }
      if (snap == nullptr) {
        return m_guide->drawingInput(nullptr);
      }
      GuidePoint point;
      point.places = sketch::snapPlaces(m_sketch->model(), *snap);
      point.at = QPointF(snap->at.x, snap->at.y);
      return m_guide->drawingInput(&point);
    });
  }
  // The user's orbit, pan or zoom of the view (mitcad#2369): emitted while
  // the view paints, so queued.
  if (m_viewer != nullptr) {
    connect(m_viewer, &OcctViewer::viewNavigated, m_guide, &TutorialGuide::viewNavigated, Qt::QueuedConnection);
  }
  // Leave Tutorial's availability follows the step; a workspace step's
  // entry is outlined in the selector's list (mitcad#2370), which covers
  // the window's outline.
  connect(m_guide, &TutorialGuide::changed, this, [this] {
    updateActions();
    if (m_ribbon != nullptr) {
      const bool workspaceStep = m_guide->active() && m_guide->step().target == GuideStep::Target::Workspace;
      m_ribbon->setGuideWorkspace(workspaceStep ? m_guide->step().targetName : QString());
    }
  });
  // The datums' places for UI tests keep clear of the callout (mitcad#2311),
  // as of the cards over the view (OcctViewer::coveredChanged).
  connect(m_guide, &TutorialGuide::calloutMoved, this, [this] { logDatumPlaces(); }, Qt::QueuedConnection);
  return m_guide;
}

bool MainWindow::startGuideStep(const QJsonObject& json, QString* error) {
  GuideStep step = GuideStep::parse(json, error);
  if (step.id.isEmpty()) {
    return false;
  }
  for (const QString& id : step.commands() + step.allowed) {
    if (m_registry->find(id) == nullptr) {
      *error = QStringLiteral("MitCad has no command %1").arg(id);
      return false;
    }
  }
  // The toolbar's places (mitcad#2370): the selector and the workspaces
  // where the layout has a selector; workspaces and tabs by their names,
  // kept as the toolbar's keys ("DESIGN", "SOLID").
  const bool selectorStep = step.target == GuideStep::Target::WorkspaceSelector ||
                            step.target == GuideStep::Target::Workspace || step.done == GuideStep::Done::Opened ||
                            step.done == GuideStep::Done::Chosen;
  if (selectorStep && (m_ribbon == nullptr || m_ribbon->workspaceSelector() == nullptr)) {
    *error = QStringLiteral("The toolbar of this layout has no workspace selector");
    return false;
  }
  const auto workspaceKey = [error](QString* name) {
    const QString key = Ribbon::workspaceOfName(*name);
    if (key.isEmpty()) {
      QStringList names;
      for (const QString& workspace : Ribbon::workspaces()) {
        names << Ribbon::workspaceTitle(workspace);
      }
      *error = QStringLiteral("MitCad has no workspace %1; the workspaces are %2")
                   .arg(*name, names.join(QStringLiteral(", ")));
      return false;
    }
    *name = key;
    return true;
  };
  const auto tabKey = [error](QString* name) {
    const QString key = Ribbon::tabOfName(*name);
    if (key.isEmpty()) {
      QStringList names;
      for (const QString& tab : Ribbon::guideTabs()) {
        names << displayName(tab);
      }
      *error = QStringLiteral("MitCad has no tab %1; the tabs are %2").arg(*name, names.join(QStringLiteral(", ")));
      return false;
    }
    *name = key;
    return true;
  };
  if ((step.target == GuideStep::Target::Workspace && !workspaceKey(&step.targetName)) ||
      (step.done == GuideStep::Done::Chosen && !workspaceKey(&step.doneName)) ||
      (step.target == GuideStep::Target::Tab && !tabKey(&step.targetName)) ||
      (step.done == GuideStep::Done::Activated && !tabKey(&step.doneName))) {
    return false;
  }
  // A plane (mitcad#2440): an origin plane, any face, a construction plane
  // of the design by its name or uid, or a face by its reference
  // ("F2:top", which has a colon).
  if (const QString plane = step.plane(); !plane.isEmpty()) {
    bool known = guideOriginPlanes().contains(plane.toLower()) || plane.contains(QLatin1Char(':'));
    for (const DocumentSnapshot::Feature& feature : std::as_const(m_snapshot.features)) {
      if (feature.type == QLatin1String("construction_plane") &&
          (feature.uid == plane || feature.name.compare(plane, Qt::CaseInsensitive) == 0)) {
        known = true;
      }
    }
    if (!known) {
      *error = QStringLiteral("The design has no plane %1; a step's plane is XY, XZ, YZ, face, a construction "
                              "plane's name or a face's reference")
                   .arg(plane);
      return false;
    }
  }
  guide()->start(step);
  return true;
}

QStringList MainWindow::guidePlaneNames(const SelectionItem& item, QString* shown) const {
  QStringList names;
  if (item.kind == SelectKind::Plane) {
    names << item.owner;
    *shown = item.owner;
    if (const DocumentSnapshot::Feature* feature = m_snapshot.feature(item.owner); feature != nullptr) {
      names << feature->name;
      *shown = feature->name;
    }
    return names;
  }
  // A face (planar, or cylindrical or conical for a developed sketch).
  names << QStringLiteral("face") << item.name;
  *shown = item.name;
  return names;
}

bool MainWindow::guideAllowsPlane(const SelectionItem& item) {
  if (m_guide == nullptr || !m_guide->active()) {
    return true;
  }
  QString shown;
  const QStringList names = guidePlaneNames(item, &shown);
  return m_guide->planeAllowed(names, shown);
}

bool MainWindow::findGuideEntity(const GuideEntity& entity, GuideEntity* resolved, QRect* place) const {
  *place = QRect();
  const SelectKind kind = guideEntityKind(entity.kind);
  if (kind == SelectKind::None) {
    return false;
  }
  // The occurrence a component places it by (the root's for none): one the
  // design has.
  const QString component = m_snapshot.occurrenceComponent(entity.occurrence);
  if (component.isEmpty()) {
    return false;
  }
  // Its owner by its uid, else by its name as the Browser shows it (case
  // does not matter), in the occurrence's component first.
  QString owner;
  const bool ofSketch =
      kind == SelectKind::SketchCurve || kind == SelectKind::SketchPoint || kind == SelectKind::Profile;
  if (ofSketch) {
    const auto sketch = [kind](const DocumentSnapshot::Feature& feature) {
      // A profile is a planar sketch's; curves and points a 3D sketch's too.
      return kind == SelectKind::Profile ? feature.isSketch() : feature.isAnySketch();
    };
    if (const DocumentSnapshot::Feature* byUid = m_snapshot.feature(entity.owner);
        byUid != nullptr && sketch(*byUid)) {
      owner = byUid->uid;
    } else {
      // The first of that name in the timeline, one of the occurrence's
      // component before any other.
      bool ours = false;
      for (const DocumentSnapshot::Feature& feature : m_snapshot.features) {
        if (!sketch(feature) || feature.name.compare(entity.owner, Qt::CaseInsensitive) != 0) {
          continue;
        }
        if (owner.isEmpty() || (!ours && feature.component == component)) {
          owner = feature.uid;
          ours = feature.component == component;
        }
      }
    }
  } else if (m_snapshot.bodies.contains(entity.owner)) {
    owner = entity.owner;
  } else {
    for (auto it = m_snapshot.bodies.cbegin(); it != m_snapshot.bodies.cend(); ++it) {
      if (it->name.compare(entity.owner, Qt::CaseInsensitive) != 0) {
        continue;
      }
      // One of the occurrence's component, else the first by its uid (the
      // hash has no order of its own).
      const bool ours = it->component == component;
      const bool oursBefore = !owner.isEmpty() && m_snapshot.bodies.value(owner).component == component;
      if (owner.isEmpty() || (ours && !oursBefore) || (ours == oursBefore && it.key() < owner)) {
        owner = it.key();
      }
    }
  }
  if (owner.isEmpty()) {
    return false;
  }
  // Without an occurrence: where the design shows the owner, as a pick of
  // it has it (a new design's sketches and bodies are in a component the
  // root places, "in O1"; a sketch where sketch mode shows it); empty for
  // the root component's own.
  QString occurrence = entity.occurrence;
  if (occurrence.isEmpty()) {
    occurrence = ofSketch ? placingOccurrence(owner)
                          : m_snapshot.firstOccurrence(m_snapshot.bodies.value(owner).component);
  }
  const SelectionItem item{kind, owner, entity.name, QString(), occurrence};
  // Its shape, read again once the item or the design changed: the place
  // follows the camera each tick from the same shape.
  const qint64 revision = documentRevision();
  if (m_guideEntityShape.item != item || m_guideEntityShape.revision != revision || revision < 0) {
    m_guideEntityShape.item = item;
    m_guideEntityShape.revision = revision;
    // Null when the design has no such entity (as for a selection kept
    // across a change, keepSelected).
    m_guideEntityShape.shape = itemShape(item);
  }
  if (m_guideEntityShape.shape.IsNull()) {
    return false;
  }
  *resolved = GuideEntity{entity.kind, owner, entity.name, occurrence};
  if (const QRect shown = guideShapePlace(m_guideEntityShape.shape); !shown.isNull()) {
    *place = rectIn(m_viewer, this, shown);
  }
  return true;
}

QRect MainWindow::guideShapePlace(const TopoDS_Shape& shape) const {
  if (m_viewer == nullptr || !m_viewer->isVisible() || shape.IsNull()) {
    return QRect();
  }
  double left = 0;
  double top = 0;
  double right = 0;
  double bottom = 0;
  bool any = false;
  const auto add = [&](const gp_Pnt& point) {
    const QPointF at = m_viewer->toWidgetF(point);
    if (!std::isfinite(at.x()) || !std::isfinite(at.y())) {
      return;
    }
    left = any ? std::min(left, at.x()) : at.x();
    right = any ? std::max(right, at.x()) : at.x();
    top = any ? std::min(top, at.y()) : at.y();
    bottom = any ? std::max(bottom, at.y()) : at.y();
    any = true;
  };
  int edges = 0;
  for (TopExp_Explorer it(shape, TopAbs_EDGE); it.More(); it.Next()) {
    ++edges;
  }
  if (edges > kGuideOutlineEdges) {
    // A large shape: the corners of its box.
    Bnd_Box box;
    BRepBndLib::Add(shape, box);
    if (box.IsVoid()) {
      return QRect();
    }
    double x0 = 0;
    double y0 = 0;
    double z0 = 0;
    double x1 = 0;
    double y1 = 0;
    double z1 = 0;
    box.Get(x0, y0, z0, x1, y1, z1);
    for (const double x : {x0, x1}) {
      for (const double y : {y0, y1}) {
        for (const double z : {z0, z1}) {
          add(gp_Pnt(x, y, z));
        }
      }
    }
  } else {
    // Points along its edges (a line's place is that line, not the box
    // around it when the view looks along a diagonal) and its vertices (a
    // point's).
    for (TopExp_Explorer it(shape, TopAbs_EDGE); it.More(); it.Next()) {
      const TopoDS_Edge& edge = TopoDS::Edge(it.Current());
      if (BRep_Tool::Degenerated(edge)) {
        continue;
      }
      try {
        const BRepAdaptor_Curve curve(edge);
        const double first = curve.FirstParameter();
        const double last = curve.LastParameter();
        if (!std::isfinite(first) || !std::isfinite(last)) {
          continue;
        }
        for (int i = 0; i <= kGuideEdgeSamples; ++i) {
          add(curve.Value(first + (last - first) * i / kGuideEdgeSamples));
        }
      } catch (const Standard_Failure&) {
        continue; // an edge without a curve: its vertices below
      }
    }
    for (TopExp_Explorer it(shape, TopAbs_VERTEX); it.More(); it.Next()) {
      add(BRep_Tool::Pnt(TopoDS::Vertex(it.Current())));
    }
  }
  if (!any) {
    return QRect();
  }
  QRectF bounds(QPointF(left, top), QPointF(right, bottom));
  // A point, or a line seen end on: a small square around it.
  const double grow = kGuideOutlineMinimum / 2.0;
  if (bounds.width() < kGuideOutlineMinimum) {
    bounds.adjust(-grow + bounds.width() / 2, 0, grow - bounds.width() / 2, 0);
  }
  if (bounds.height() < kGuideOutlineMinimum) {
    bounds.adjust(0, -grow + bounds.height() / 2, 0, grow - bounds.height() / 2);
  }
  const QRect shown = bounds.toAlignedRect().intersected(m_viewer->rect());
  return shown.isEmpty() ? QRect() : shown;
}

QString MainWindow::guideTool() const {
  // A panel: the command's, also one opened over a sketch or over another
  // command (Measure).
  if (m_session) {
    return m_session->def().id;
  }
  // Create Sketch waiting for its plane.
  if (m_mode == Mode::PickPlane) {
    if (!m_sketchCurve.isEmpty()) {
      return m_sketchCurve; // a curve of the 3D Curves menus (mitcad#7918)
    }
    return m_sketchSpatial ? QStringLiteral("sketch.create_3d") : QStringLiteral("sketch.create");
  }
  if (m_mode == Mode::Sketch) {
    if (m_sketch3d != nullptr && m_sketch3d->isActive() && m_sketch3d->toolActive()) {
      return sketch::Sketch3dController::toolCommand(m_sketch3d->tool());
    }
    if (m_sketch != nullptr && m_sketch->isActive() && m_sketch->tool() != nullptr) {
      // The command that started it (markSketchTool), empty for one no
      // command started.
      return m_checkedSketchTool;
    }
  }
  if (m_mode == Mode::Idle && drawingOpen()) {
    if (const QString tool = m_drawingWorkspace->toolId(); !tool.isEmpty()) {
      return tool;
    }
  }
  return QString::fromLatin1(kGuideSelectionTool);
}

void MainWindow::noteGuideTool(const QString& outcome) {
  const QString now = guideTool();
  if (now == m_guideTool) {
    return;
  }
  const QString before = std::exchange(m_guideTool, now);
  qDebug().noquote() << QStringLiteral("Active tool: %1, after %2 (%3)")
                            .arg(now.isEmpty() ? QStringLiteral("an unnamed tool") : now,
                                 before.isEmpty() ? QStringLiteral("an unnamed tool") : before, outcome);
  if (m_guide != nullptr) {
    m_guide->toolChanged(before, now, outcome);
  }
}

void MainWindow::noteGuideToolLater() {
  TestSync::singleShot(0, this, [this] { noteGuideTool(QStringLiteral("ended")); });
}

void MainWindow::leaveTutorial() {
  if (m_guide != nullptr) {
    m_guide->end(QStringLiteral("leave"));
  }
  closeTutorialPane();
  qInfo().noquote() << QStringLiteral("Tutorial: left");
}

QRect MainWindow::guideTargetRect(const GuideStep& step) const {
  QWidget* host = const_cast<MainWindow*>(this);
  switch (step.target) {
  case GuideStep::Target::Command: {
    // Its button where one is shown: on the ribbon, a toolbar, a palette;
    // not a menu's item (a menu is a window of its own, over the outline).
    QAction* action = m_registry->action(step.targetName);
    if (action == nullptr) {
      return QRect();
    }
    for (QObject* object : action->associatedObjects()) {
      // A button that shows it (the ribbon's, a toolbar's, a palette's):
      // not a menu, nor a window that carries the action for its shortcut.
      auto* widget = qobject_cast<QAbstractButton*>(object);
      if (widget == nullptr || !widget->isVisible() || widget->width() <= 0) {
        continue;
      }
      return rectIn(widget, host, widget->rect());
    }
    return QRect();
  }
  case GuideStep::Target::Input: {
    // The input's own control as the panel's page shows it (mitcad#3801):
    // the part in view of one half scrolled away, none while it is
    // scrolled out of the page's view, hidden or not in the panel. Not
    // what lies under its place: scrolled below the page, the place was on
    // the timeline, which the outline and the callout then pointed at.
    if (!m_session) {
      return QRect();
    }
    const QRect shown = m_session->inputShownRect(step.targetName);
    if (shown.isNull()) {
      return QRect();
    }
    return QRect(host->mapFromGlobal(shown.topLeft()), shown.size());
  }
  case GuideStep::Target::PanelButton: {
    // The open panel's OK (mitcad#3862) where the layout shown has it: a
    // Floating card's, a Docked panel's; none without a panel.
    if (!m_session) {
      return QRect();
    }
    const QRect shown = m_session->okShownRect();
    if (shown.isNull()) {
      return QRect();
    }
    return QRect(host->mapFromGlobal(shown.topLeft()), shown.size());
  }
  case GuideStep::Target::Browser: {
    auto* tree = host->findChild<QTreeWidget*>(QStringLiteral("modelBrowserTree"));
    if (tree == nullptr || !tree->isVisible()) {
      return QRect();
    }
    QTreeWidgetItem* row = guideBrowserRow(tree, step.targetName);
    return row != nullptr ? rectIn(tree->viewport(), host, tree->visualItemRect(row)) : QRect();
  }
  case GuideStep::Target::View:
  case GuideStep::Target::Plane: // where the plane is picked (mitcad#2440)
    return m_viewer != nullptr && m_viewer->isVisible() ? rectIn(m_viewer, host, m_viewer->rect()) : QRect();
  case GuideStep::Target::Entity:
    // An exact entity (mitcad#3254): TutorialGuide asks findGuideEntity at
    // its ticks, while no job computes the model.
    return QRect();
  case GuideStep::Target::Field: {
    // A drawing tool's value box over the view while the tool shows it
    // (mitcad#2440; SketchController::setFields names it).
    if (m_viewer == nullptr) {
      return QRect();
    }
    const auto* field = m_viewer->findChild<QWidget*>(QStringLiteral("sketchField_") + step.targetName);
    return field != nullptr && field->isVisible() ? rectIn(field, host, field->rect()) : QRect();
  }
  case GuideStep::Target::WorkspaceSelector:
  case GuideStep::Target::Workspace:
  case GuideStep::Target::Tab: {
    // The toolbar's places (mitcad#2370), in the layout shown: the toolbar
    // panel's (Floating and Docked on Windows and Linux) or the macOS
    // Docked toolbar's.
    if (m_ribbon == nullptr) {
      return QRect();
    }
    QWidget* selector = m_ribbon->workspaceSelector();
    const auto selectorRect = [host, selector] {
      return selector != nullptr && selector->isVisible() ? rectIn(selector, host, selector->rect()) : QRect();
    };
    if (step.target == GuideStep::Target::WorkspaceSelector) {
      return selectorRect();
    }
    if (step.target == GuideStep::Target::Workspace) {
      // Its entry while the selector's list is open (the list outlines it
      // too: it covers the window's outline), else the selector that opens
      // the list.
      if (QWidget* entry = m_ribbon->workspaceEntry(step.targetName); entry != nullptr && entry->isVisible()) {
        return rectIn(entry, host, entry->rect());
      }
      return selectorRect();
    }
    const QRect tab = m_ribbon->tabGlobalRect(step.targetName);
    if (!tab.isNull()) {
      return QRect(host->mapFromGlobal(tab.topLeft()), tab.size());
    }
    // A tab of another workspace: the selector that shows it.
    const QString of = Ribbon::workspaceOfTab(step.targetName);
    if (!of.isEmpty() && of != m_ribbon->workspace()) {
      return selectorRect();
    }
    return QRect();
  }
  case GuideStep::Target::Timeline: {
    // The timeline's dock (Docked) or card (Floating) while it is shown.
    for (QWidget* timeline : host->findChildren<QWidget*>(QStringLiteral("timelineDock"))) {
      if (timeline->isVisible() && !timeline->rect().isEmpty()) {
        return rectIn(timeline, host, timeline->rect());
      }
    }
    return QRect();
  }
  }
  return QRect();
}

bool MainWindow::guideBrowserEyeAt(const GuideStep& step, const QWidget* widget, const QPoint& global) const {
  if (step.target != GuideStep::Target::Browser || widget == nullptr) {
    return false;
  }
  const auto* tree = findChild<QTreeWidget*>(QStringLiteral("modelBrowserTree"));
  if (tree == nullptr || !tree->isVisible() || widget != tree->viewport()) {
    return false;
  }
  QTreeWidgetItem* row = guideBrowserRow(tree, step.targetName);
  if (row == nullptr) {
    return false;
  }
  // The panel the tree is in asks its own row parts (BrowserTree::partsOf).
  for (const QObject* up = tree->parent(); up != nullptr; up = up->parent()) {
    if (const auto* panel = qobject_cast<const BrowserPanel*>(up)) {
      return panel->eyeAt(row, tree->viewport()->mapFromGlobal(global));
    }
  }
  return false;
}

QJsonObject MainWindow::mcpGuide(const QJsonObject& arguments) {
  const QString action = arguments.value(QStringLiteral("action")).toString(QStringLiteral("state"));
  if (action == QLatin1String("start")) {
    QString error;
    if (!startGuideStep(arguments.value(QStringLiteral("step")).toObject(), &error)) {
      throw std::runtime_error(error.toStdString());
    }
    qInfo().noquote() << QStringLiteral("MCP: guide step %1 started").arg(guide()->step().id);
  } else if (action == QLatin1String("end")) {
    guide()->end(QStringLiteral("ended"));
  } else if (action == QLatin1String("release")) {
    // As a page's release_hold (mitcad#3862): the panel's OK held by a step
    // with holdCommit, or the input held after a step with hold.
    guide()->releaseCommit(QStringLiteral("released"));
    guide()->releaseHold(QStringLiteral("released"));
  }
  QJsonObject state = guide()->state();
  state.insert(QStringLiteral("document"), m_mcpDocumentId);
  return state;
}

} // namespace mitcad
