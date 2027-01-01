// SPDX-License-Identifier: MIT
// Light bulbs in every mode (mitcad#295; kept analyses and image references
// too since mitcad#1263) and Create Sketch's plane pick
// (mitcad#474: its banner and the picks it refuses; mitcad#844: the origin
// planes behind the model) in the main window, and View › Show's kinds of
// the whole design (mitcad#1287).
#include "MainWindow.hpp"

#include <utility>

#include <QAction>
#include <QMenu>
#include <QtLogging>

#include "OcctViewer.hpp"
#include "browser/BrowserController.hpp"
#include "browser/TimelineWidget.hpp"
#include "drawings/DrawingSketchEditor.hpp"
#include "framework/CommandPanel.hpp"
#include "framework/CommandRegistry.hpp"
#include "framework/MenuSort.hpp"
#include "framework/Ribbon.hpp"
#include "mcp/LogNames.hpp"
#include "sketch/Sketch3dController.hpp"
#include "sketch/SketchController.hpp"
#include "sketch/SketchSurface.hpp"
#include "view/ModeBanner.hpp"

namespace mitcad {
namespace {

// Whether the commands show or hide a kept analysis (mitcad#1263).
bool showsOrHidesAnalysis(const QJsonArray& commands) {
  for (const QJsonValue& command : commands) {
    if (command.toObject().value(QStringLiteral("cmd")).toString() == QStringLiteral("set_analysis_visible")) {
      return true;
    }
  }
  return false;
}

} // namespace

// The browser's light bulbs while Create Sketch asks for a plane, while
// sketching and during commands: a command's session runs them outside its
// undo range; the plane pick goes on over the bodies shown now.
bool MainWindow::runVisibilityCommands(const QJsonArray& commands, const QString& label) {
  if (commands.isEmpty()) {
    return true;
  }
  if (m_mode == Mode::Command && m_session) {
    // An inspection's panel shows its own section or print analysis until
    // it closes (followAnalyses): a kept analysis's light bulb waits for it,
    // as before mitcad#1263.
    if (m_session->def().inspect && showsOrHidesAnalysis(commands)) {
      const QString reason = changeBlockedReason();
      showStatus(reason, NoticeLevel::Error);
      qDebug().noquote() << QStringLiteral("Visibility during %1 refused: %2")
                                .arg(m_session->def().name, logname::text(reason));
      return false;
    }
    if (m_overSession) {
      // Measure over a command (mitcad#2769): the command set aside keeps
      // the change outside its undo range, as its own light bulbs; Measure's
      // picks and highlights follow what is shown.
      if (!m_overSession->runVisibility(commands, label)) {
        return false;
      }
      m_session->followVisibility();
      return true;
    }
    return m_session->runVisibility(commands, label);
  }
  const bool done =
      commands.size() == 1 ? runModelCommand(commands.first().toObject()) : runModelCommands(commands, label);
  if (m_mode == Mode::PickPlane) {
    // refreshScene kept the pick's filter (updateIdleView) and its hint.
    logSketchPicks();
  }
  return done;
}

bool MainWindow::isolateFromCommand(const Selection& items) {
  // As the Browser's Isolate (mitcad#5423): during the command outside its
  // undo range, logged "Isolated … (during <command>)".
  return m_controller != nullptr && m_controller->isolateItems(items);
}

// The Browser's eye swipe (mitcad#5167): outside a command's panel each
// row's light bulb is an undo step of its own while the swipe goes on (the
// view shows it at once); at the swipe's end they become one step, on Esc
// they are taken back. A command's panel keeps light bulbs outside its undo
// range (CommandSession::runVisibility): -1, the swipe runs them at its end.
int MainWindow::visibilityMark() const {
  if (m_mode == Mode::Command && m_session) {
    return -1;
  }
  return undoDepth();
}

bool MainWindow::joinVisibilitySteps(int mark, const QString& label) {
  if (mark < 0) {
    return false;
  }
  const UndoSteps steps = undoSteps(mark);
  if (steps.steps() == 0) {
    return false;
  }
  steps.merge(label);
  updateActions();
  return true;
}

void MainWindow::takeBackVisibilitySteps(int mark) {
  if (mark < 0) {
    return;
  }
  // Taken back as if never made (mitcad#5186): the steps are dropped, not
  // kept for Redo, which then offers none of the swipe's rows; the redo
  // steps there before stay (the press's own step cleared them, as any
  // new step does, unless it made none).
  if (undoSteps(mark).rollBack() > 0) {
    refreshScene();
  }
  updateActions();
}

QString MainWindow::activeCommandName() const {
  switch (m_mode) {
  case Mode::Command:
    return m_session ? m_session->def().name : QString();
  case Mode::PickPlane:
    return QStringLiteral("Create Sketch");
  case Mode::Sketch:
    return editingSketchName(); // either kind (mitcad#1524)
  default:
    return QString();
  }
}

void MainWindow::logSketchPicks() {
  if (!qEnvironmentVariableIsSet("MITCAD_LOG_PICKS")) {
    return;
  }
  // Not while the view cannot try the faces (a navigation not ended, such
  // as a fit made at once in a window that is not exposed, Windows session
  // 0): an empty list then hid the faces for good.
  // The retry after the navigation's end or the next frame logs them.
  m_sketchPicksDeferred = !m_viewer->pickPointsReady();
  if (m_sketchPicksDeferred) {
    return;
  }
  // Where a click picks each face the policy lets the sketch lie on, and
  // where it hits each face that cannot take the sketch (mitcad#474: not
  // planar, or left out by the policy), as "Pick refused face ...".
  qDebug().noquote() << "Pick places:";
  const auto logPlace = [this](const SelectionItem& item, const QPoint& at, const QString& prefix) {
    const QPoint point = m_viewer->mapTo(window(), at);
    qDebug().noquote() << QStringLiteral("Pick %1%2 %3/%4%5 at %6,%7")
                              .arg(prefix, SelectionItem::kindName(item.kind), item.owner, item.name,
                                   item.occurrence.isEmpty() ? QString() : QStringLiteral(" in ") + item.occurrence)
                              .arg(point.x())
                              .arg(point.y());
  };
  // Both lists from one pair of searches (mitcad#5772): the faces taken
  // were searched a second time before the refused ones' own two.
  std::vector<std::pair<SelectionItem, QPoint>> taken;
  const std::vector<std::pair<SelectionItem, QPoint>> refused =
      m_viewer->refusedPickPoints(SelectKind::Face, {}, &taken);
  for (const auto& [item, at] : taken) {
    logPlace(item, at, QString());
  }
  for (const auto& [item, at] : refused) {
    logPlace(item, at, QStringLiteral("refused "));
  }
}

QString MainWindow::pickPlaneText() const {
  // The curve chosen in the 3D Curves menus names itself (mitcad#7918).
  if (const QString curve = sketchCurveName(); !curve.isEmpty()) {
    return tr("%1: pick a plane or a planar face for its 3D sketch. Esc cancels.").arg(curve);
  }
  // The kind chosen names itself (mitcad#1524).
  // A 2D sketch also on a cylindrical or conical face (mitcad#1768).
  return m_sketchSpatial
             ? tr("Create 3D Sketch: pick a plane or a planar face. Esc cancels.")
             : tr("Create Sketch: pick a plane, a planar face or a cylindrical or conical face. Esc cancels.");
}

QString MainWindow::modeBannerText() const {
  if (m_mode == Mode::PickPlane) {
    return pickPlaneText(); // Create Sketch's plane
  }
  // While a 3D sketch is edited, that it is one (mitcad#1524).
  if (m_mode == Mode::Sketch && m_sketch3d != nullptr && m_sketch3d->isActive()) {
    return tr("3D Sketch %1: Finish Sketch returns to the model.").arg(editingSketchName());
  }
  // While a block is edited in place, which one, also while a command runs
  // in the sketch (mitcad#6569).
  if (m_sketch != nullptr) {
    if (const QString block = m_sketch->blockInPlaceText(); !block.isEmpty()) {
      return block;
    }
  }
  return annotationPickText(); // mitcad#702
}

void MainWindow::updateBlockEdit() {
  if (m_ribbon != nullptr) {
    m_ribbon->setDuring(QStringLiteral("block"), m_sketch != nullptr && !m_sketch->blockInPlaceText().isEmpty());
  }
  if (m_modeBanner != nullptr) {
    m_modeBanner->setText(modeBannerText());
  }
}

void MainWindow::updateModeBanner() {
  updateBlockEdit();
  // Create Sketch's kind, on the command card while it waits for the plane
  // (mitcad#1524).
  showSketchKindRow(m_mode == Mode::PickPlane);
  // The plane a click would take marked under the pointer while the pick
  // lasts, and not taken through a face the pick refuses (mitcad#3231);
  // the mark goes with the pick: the sketch started, Esc, a command.
  m_viewer->setPlanePickCue(m_mode == Mode::PickPlane);
  // The origin planes over the bodies while the pick lasts (mitcad#4299,
  // GitHub mitcad/Mitcad#1376): a plane inside the model shows and is
  // clicked where it is drawn; drawn as before once the pick ends.
  m_viewer->setOriginPlanesOver(m_mode == Mode::PickPlane);
  // The planes startSketch put behind the model for the pick (mitcad#844)
  // go back with it: the sketch started, Esc, another document. A command's
  // session sets them for its own inputs (CommandSession::activate).
  if (m_mode != Mode::PickPlane && m_mode != Mode::Command && !m_session) {
    m_viewer->setPlanesBehind(false);
    m_viewer->setPlanesByDepth(false);
  }
  // Files that waited for the command or the sketch, and a Move that
  // waited for an inspection, go on once it closed (mitcad#2281).
  followArrivals();
}

void MainWindow::refusePlanePick(const SelectionItem& item) {
  QString reason;
  if (item.kind == SelectKind::Plane ||
      (item.kind == SelectKind::Face && item.geometry == QStringLiteral("plane")) ||
      (!m_sketchSpatial && sketch::isDevelopedFace(item))) {
    reason = sketchSupportRefusal(item); // the design policy's (mitcad#220)
  } else if (item.kind == SelectKind::Face) {
    // What the face is instead of a plane, from its surface's type.
    const QString& surface = item.geometry;
    const QString kind = surface == QStringLiteral("cylinder") ? tr("a cylindrical surface")
                         : surface == QStringLiteral("cone")   ? tr("a conical surface")
                         : surface == QStringLiteral("sphere") ? tr("a spherical surface")
                         : surface == QStringLiteral("torus")  ? tr("a toroidal surface")
                         : surface == QStringLiteral("mesh")   ? tr("a mesh's triangles")
                                                               : tr("a free-form surface, such as a thread's");
    // In words (mitcad#1741): the face's name is for the log below. A 2D
    // sketch lies on a cylindrical or conical face too (mitcad#1768); a 3D
    // sketch on planes only.
    const bool developed = surface == QStringLiteral("cylinder") || surface == QStringLiteral("cone");
    if (m_sketchSpatial || developed) {
      reason = tr("The face is not planar (%1); pick a planar face or a plane, or make one with Construct.")
                   .arg(kind);
    } else {
      reason = tr("The face is neither planar nor cylindrical or conical (%1); pick a plane or a planar, "
                  "cylindrical or conical face, or make a plane with Construct.")
                   .arg(kind);
    }
  }
  if (reason.isEmpty()) {
    return;
  }
  showError(tr("Create Sketch: %1").arg(reason));
  qInfo().noquote() << QStringLiteral("Create Sketch: refused pick %1: %2")
                           .arg(item.logDescription(), logname::text(reason));
}

// The sketches a command shows for its time (mitcad#546,
// view/CommandSketches.hpp): an edited feature's (the `timeline` query's
// `sketches`, the same before and after its roll-back), else those of the
// profiles, curves and points a new command starts with (`items`). A view
// state: showSketches, showProfiles and the parameter labels show them as
// if their light bulbs were on; nothing goes to the model.
void MainWindow::beginCommandSketches(const QString& editUid, const Selection& items,
                                      const QString& command, const QString& chosen) {
  QStringList edited;
  QString label = command;
  if (!editUid.isEmpty()) {
    const DocumentSnapshot::Feature* feature = m_snapshot.feature(editUid);
    if (feature != nullptr) {
      edited = feature->sketches;
    }
    label = QStringLiteral("the edit of %1").arg(feature != nullptr ? feature->name : editUid);
  }
  const QStringList used = CommandSketches::usedBy(edited, editUid.isEmpty() ? items : Selection(), chosen);
  const QStringList shown = m_commandSketches.begin(
      used, [this](const QString& sketch) { return m_snapshot.isDrawn(sketch); }, label);
  m_commandSketchesDrawn = false; // drawn by the next refresh (mitcad#5397)
  for (const QString& sketch : shown) {
    const DocumentSnapshot::Feature* feature = m_snapshot.feature(sketch);
    qDebug().noquote() << QStringLiteral("Sketch %1 shown for %2")
                              .arg(feature != nullptr ? feature->name : sketch, label);
  }
}

void MainWindow::endCommandSketches(CommandSketches ended) {
  const QString label = ended.label();
  for (const CommandSketches::Ended& sketch :
       ended.end([this](const QString& uid) { return m_snapshot.isDrawn(uid); })) {
    const DocumentSnapshot::Feature* feature = m_snapshot.feature(sketch.sketch);
    if (feature == nullptr) {
      continue; // no longer in the design (an undo during the command)
    }
    qDebug().noquote() << (sketch.staysShown
                               ? QStringLiteral("Sketch %1 stays shown after %2 (its light bulb)")
                               : QStringLiteral("Sketch %1 hidden again after %2"))
                              .arg(feature->name, label);
  }
}

void MainWindow::showStartingSketches(const CommandSession& session) {
  if (!m_commandInSketch && !session.isEditing()) {
    // A new command (or an analysis' edit): the sketches of the profiles,
    // curves and points it starts with, a hidden sketch's free region taken
    // as the newest profile among them. Picks in the view come from shown
    // sketches only; what a pick adds later shows nothing more.
    // An input that shows its sketch (mitcad#5378: Extrude's Sketch) adds
    // it: with Manual Profile Selection on, Profiles are empty.
    Selection items;
    for (const InputDef& input : session.def().inputs) {
      if (input.type == InputDef::Type::Selection && !input.showsSketch) {
        items += session.state().items(input.id);
      }
    }
    beginCommandSketches(QString(), items, session.def().name, commandSketchOf(session));
  }
  if (!m_commandInSketch) {
    // The sketch input's sketch now (an edit's, as loaded), which a change
    // of it is compared with (mitcad#5378).
    m_commandSketches.noteSketch(commandSketchOf(session));
  }
  // Also when no roll-back refreshed the scene (a new command, a feature
  // after the marker): before the panel's first input logs its picks. Not
  // again after an edit's roll-back, whose refresh drew them with the same
  // sketches and the model as it is now (mitcad#5397: on a dense design
  // its profiles and the sketch read again took 1.2 s of the edit's start).
  if (!m_commandSketches.used().isEmpty() && !(session.isEditing() && m_commandSketchesDrawn)) {
    showProfiles();
    showSketches();
  } else if (!m_commandSketches.used().isEmpty()) {
    qDebug().noquote() << QStringLiteral("Sketches for %1 drawn by its roll-back").arg(m_commandSketches.label());
  }
}

QString MainWindow::commandSketchOf(const CommandSession& session, bool* has) {
  for (const InputDef& input : session.def().inputs) {
    if (input.type == InputDef::Type::Selection && input.showsSketch) {
      if (has != nullptr) {
        *has = true;
      }
      const Selection& held = session.state().items(input.id);
      return held.isEmpty() ? QString() : held.first().owner;
    }
  }
  if (has != nullptr) {
    *has = false;
  }
  return QString();
}

// Extrude's Sketch drives the sketches shown for the command (mitcad#5378):
// the sketch it held, shown only for the command, hides again and the new
// one shows, so that the view's picks (a window over the part) come from
// the Sketch's sketch, not from one lying on it that the command started
// with.
void MainWindow::picksChanged(const CommandSession& session) {
  if (m_commandOnSheet && sheetSketchOpen()) {
    // The panel's picks as the sheet draws them (mitcad#6318).
    m_sheetSketch->controller().refreshView();
    return;
  }
  bool has = false;
  const QString sketch = commandSketchOf(session, &has);
  if (!has || m_commandInSketch || session.done() || m_session.data() != &session) {
    return;
  }
  // The sketches of the other inputs' picks keep theirs.
  QStringList kept;
  for (const InputDef& input : session.def().inputs) {
    if (input.type != InputDef::Type::Selection || input.showsSketch) {
      continue;
    }
    for (const SelectionItem& item : session.state().items(input.id)) {
      if ((item.kind == SelectKind::Profile || item.kind == SelectKind::SketchCurve ||
           item.kind == SelectKind::SketchPoint || item.kind == SelectKind::Sketch) &&
          !kept.contains(item.owner)) {
        kept << item.owner;
      }
    }
  }
  const CommandSketches::Followed followed =
      m_commandSketches.follow(sketch, kept, [this](const QString& uid) { return m_snapshot.isDrawn(uid); });
  if (!followed.changed) {
    return;
  }
  const QString label = m_commandSketches.label().isEmpty() ? session.def().name : m_commandSketches.label();
  const auto nameOf = [this](const QString& uid) {
    const DocumentSnapshot::Feature* feature = m_snapshot.feature(uid);
    return feature != nullptr ? feature->name : uid;
  };
  for (const QString& hidden : followed.hidden) {
    qDebug().noquote() << QStringLiteral("Sketch %1 hidden again: the Sketch of %2 is %3")
                              .arg(nameOf(hidden), label,
                                   sketch.isEmpty() ? QStringLiteral("none") : nameOf(sketch));
  }
  for (const QString& shown : followed.shown) {
    qDebug().noquote() << QStringLiteral("Sketch %1 shown for %2").arg(nameOf(shown), label);
  }
  if (!followed.hidden.isEmpty() || !followed.shown.isEmpty()) {
    showProfiles();
    showSketches();
  }
}

// View › Show (mitcad#1287): the origins, the construction geometry and the
// sketches of the whole design, every component's (linked ones too), turned
// off and on as display state the design keeps (the model's set_view_show).
// The light bulbs stay as they are: showDatums and sketchShown leave the
// hidden kinds out, and the browser greys their rows. Like a light bulb it
// works in every mode, outside a command's undo range.
void MainWindow::registerViewShowCommands() {
  const auto add = [this](const char* id, const char* kind, const QString& name, const char* icon,
                          const QString& tooltip, const QStringList& keywords) {
    CommandDef def;
    def.id = QString::fromLatin1(id);
    def.name = name;
    def.icon = QString::fromLatin1(icon);
    def.tooltip = tooltip;
    def.kind = CommandDef::Kind::Action;
    def.mode = CommandDef::Mode::Any;
    def.duringCommands = true;
    def.keywords = keywords;
    def.keywords << QStringLiteral("view") << QStringLiteral("show") << QStringLiteral("hide")
                 << QStringLiteral("display");
    const QString key = QString::fromLatin1(kind);
    def.run = [this, key] { toggleViewShow(key); };
    // Its action, made later by createActions, is made checkable where the
    // View menu takes it (ViewController::createMenus).
    m_registry->add(def);
  };
  add("view.show_origins", "origins", tr("Origins"), "origin",
      tr("Shows or hides the design's origin and the joint origins in every component"),
      {QStringLiteral("origin"), QStringLiteral("joint origin"), QStringLiteral("axes")});
  add("view.show_construction", "construction", tr("Construction"), "construction",
      tr("Shows or hides the construction planes, axes, points and curves everywhere"),
      {QStringLiteral("construction"), QStringLiteral("plane"), QStringLiteral("axis"), QStringLiteral("point"),
       QStringLiteral("datum")});
  add("view.show_sketches", "sketches", tr("Sketches"), "sketch",
      tr("Shows or hides the planar and 3D sketches of every component"),
      {QStringLiteral("sketch"), QStringLiteral("sketches")});
  // The finer kinds (mitcad#5530, GitHub mitcad/Mitcad#1759): Construction
  // and Sketches above turn their kinds on and off together.
  add("view.show_planes", "planes", tr("Planes"), "construction",
      tr("Shows or hides the construction planes of every component"),
      {QStringLiteral("plane"), QStringLiteral("planes"), QStringLiteral("datum")});
  add("view.show_axes", "axes", tr("Axes"), "construction-axis",
      tr("Shows or hides the construction axes and coordinate systems of every component"),
      {QStringLiteral("axis"), QStringLiteral("axes"), QStringLiteral("coordinate system"), QStringLiteral("datum")});
  add("view.show_points", "points", tr("Points"), "construction-point",
      tr("Shows or hides the construction points of every component"),
      {QStringLiteral("point"), QStringLiteral("points"), QStringLiteral("datum")});
  add("view.show_curves", "curves", tr("Curves"), "curve-through-points",
      tr("Shows or hides the intersection curves and other curve features everywhere"),
      {QStringLiteral("curve"), QStringLiteral("curves"), QStringLiteral("intersection"), QStringLiteral("helix")});
  add("view.show_planar_sketches", "planar_sketches", tr("Planar Sketches"), "sketch",
      tr("Shows or hides the planar sketches of every component"),
      {QStringLiteral("sketch"), QStringLiteral("planar"), QStringLiteral("2D")});
  add("view.show_sketches_3d", "sketches_3d", tr("3D Sketches"), "sketch-3d",
      tr("Shows or hides the 3D sketches of every component"),
      {QStringLiteral("sketch"), QStringLiteral("3D sketch"), QStringLiteral("spatial")});
  add("view.show_surface_bodies", "surface_bodies", tr("Surface Bodies"), "surface-body",
      tr("Shows or hides the surface bodies of every component; the solids stay"),
      {QStringLiteral("surface"), QStringLiteral("sheet"), QStringLiteral("body"), QStringLiteral("bodies")});
  add("view.show_mesh_bodies", "mesh_bodies", tr("Mesh Bodies"), "mesh-body",
      tr("Shows or hides the mesh bodies of every component"),
      {QStringLiteral("mesh"), QStringLiteral("STL"), QStringLiteral("body"), QStringLiteral("bodies")});
  add("view.show_joints", "joints", tr("Joints"), "joint",
      tr("Shows or hides the frames of the joints of every component"),
      {QStringLiteral("joint"), QStringLiteral("joints"), QStringLiteral("frame")});
  add("view.show_annotations", "annotations", tr("Model Annotations"), "annotations",
      tr("Shows or hides the design's annotations"),
      {QStringLiteral("annotation"), QStringLiteral("annotations"), QStringLiteral("dimension")});
  // Every sketch's light bulb in the design at once (mitcad#1931, GitHub
  // mitcad/Mitcad#355), one undo step; also in the Browser's menus of the
  // root and of components (BrowserController::setAllSketches).
  const auto all = [this](const char* id, bool show, const QString& name, const QString& tooltip) {
    CommandDef def;
    def.id = QString::fromLatin1(id);
    def.name = name;
    def.icon = show ? QStringLiteral("eye") : QStringLiteral("eye-off");
    def.tooltip = tooltip;
    def.kind = CommandDef::Kind::Action;
    def.mode = CommandDef::Mode::Any;
    def.duringCommands = true;
    def.keywords = {QStringLiteral("sketch"), QStringLiteral("sketches"), QStringLiteral("light bulb"),
                    QStringLiteral("eye"), QStringLiteral("visibility"), QStringLiteral("show"),
                    QStringLiteral("hide"), QStringLiteral("all")};
    def.run = [this, show] {
      if (m_controller != nullptr) {
        m_controller->setAllSketches(QString(), show);
      }
    };
    m_registry->add(def);
  };
  all("view.show_all_sketches", true, tr("Show All Sketches"),
      tr("Turns on the light bulb of every sketch in the design"));
  all("view.hide_all_sketches", false, tr("Hide All Sketches"),
      tr("Turns off the light bulb of every sketch in the design"));
  // Every body and component, however deep (mitcad#7392, GitHub
  // mitcad/Mitcad#1999), one undo step; also in the Browser's menus of the
  // root and of components (BrowserController::showAllNested). No default
  // key: Keyboard Shortcuts binds it.
  CommandDef nested;
  nested.id = QStringLiteral("view.show_all_including_nested");
  nested.name = tr("Show All, Including Nested");
  nested.icon = QStringLiteral("eye");
  nested.tooltip = tr("Shows every hidden body and component, also those inside components");
  nested.kind = CommandDef::Kind::Action;
  nested.mode = CommandDef::Mode::Any;
  nested.duringCommands = true;
  nested.keywords = {QStringLiteral("body"),       QStringLiteral("component"), QStringLiteral("nested"),
                     QStringLiteral("light bulb"), QStringLiteral("eye"),       QStringLiteral("visibility"),
                     QStringLiteral("show"),       QStringLiteral("hidden"),    QStringLiteral("unhide"),
                     QStringLiteral("all")};
  nested.run = [this] {
    if (m_controller != nullptr) {
      m_controller->showAllNested(QString());
    }
  };
  m_registry->add(nested);
  // Hide/Show of the selection by a key (mitcad#2356, GitHub
  // mitcad/Mitcad#612): the light bulbs of the bodies, components, sketches,
  // construction geometry and joint origins selected in the view or the
  // Browser, one undo step (BrowserController::toggleItemsVisibility); V in
  // the 3D view, as Keyboard Shortcuts sets it. The Browser row's Hide/Show
  // and the view's Hide submenu run the same.
  CommandDef toggle;
  toggle.id = QStringLiteral("view.toggle_visibility");
  toggle.name = tr("Hide/Show");
  toggle.icon = QStringLiteral("eye-off");
  toggle.tooltip = tr("Hides or shows what is selected, as its eye in the Browser does");
  toggle.kind = CommandDef::Kind::Action;
  toggle.mode = CommandDef::Mode::Model;
  toggle.shortcut = QKeySequence(Qt::Key_V);
  toggle.keywords = {QStringLiteral("hide"),       QStringLiteral("show"),   QStringLiteral("visibility"),
                     QStringLiteral("light bulb"), QStringLiteral("eye"),    QStringLiteral("toggle"),
                     QStringLiteral("body"),       QStringLiteral("component"),
                     QStringLiteral("joint origin"), QStringLiteral("joint"),  QStringLiteral("image"),
                     QStringLiteral("section"),    QStringLiteral("study")};
  toggle.run = [this] {
    if (m_controller == nullptr) {
      return;
    }
    if (!m_controller->toggleItemsVisibility(m_selection)) {
      const QString message = visibilityUnavailable();
      showStatus(message, NoticeLevel::Information);
      qDebug().noquote() << QStringLiteral("Hide/Show: nothing to hide or show in %1 item(s)").arg(m_selection.size());
    }
  };
  m_registry->add(toggle);
  // Transparent of the selection by a key (mitcad#7412): the bodies and
  // components selected in the view or the Browser, as the context menus'
  // Transparent changes them (BrowserController::toggleTransparent), one
  // undo step. Ctrl+T (Cmd+T) gives way to a key the user gave another
  // command.
  CommandDef transparent;
  transparent.id = QStringLiteral("view.toggle_transparent");
  transparent.name = tr("Transparent");
  transparent.icon = QStringLiteral("eye-half");
  transparent.tooltip = tr("Makes the selected bodies and components transparent, or opaque again");
  transparent.kind = CommandDef::Kind::Action;
  transparent.mode = CommandDef::Mode::Model;
  transparent.shortcut = QKeySequence(Qt::CTRL | Qt::Key_T);
  transparent.defaultKeyYields = true;
  transparent.keywords = {QStringLiteral("transparent"), QStringLiteral("opaque"), QStringLiteral("see-through"),
                          QStringLiteral("see inside"),  QStringLiteral("toggle"), QStringLiteral("body"),
                          QStringLiteral("component")};
  transparent.run = [this] {
    if (m_controller == nullptr) {
      return;
    }
    if (!m_controller->toggleTransparent(m_selection)) {
      showStatus(tr("Select a body or component to make it transparent or opaque"), NoticeLevel::Information);
      qDebug().noquote()
          << QStringLiteral("Transparent by command: no body or component in %1 item(s)").arg(m_selection.size());
    }
  };
  m_registry->add(transparent);
  // Isolate and Unisolate by keys of the user's own (mitcad#2482, GitHub
  // mitcad/Mitcad#613): the Browser row menu's entries as commands, with no
  // default key; Keyboard Shortcuts binds them (BrowserController::
  // isolateItems, unisolate). Isolate acts on the bodies and components
  // selected in the view or the Browser.
  CommandDef isolate;
  isolate.id = QStringLiteral("view.isolate");
  isolate.name = tr("Isolate");
  isolate.icon = QStringLiteral("isolate");
  isolate.tooltip = tr("Shows only the selected bodies and components until Unisolate");
  isolate.kind = CommandDef::Kind::Action;
  isolate.mode = CommandDef::Mode::Model;
  isolate.keywords = {QStringLiteral("isolate"), QStringLiteral("only"), QStringLiteral("focus"),
                      QStringLiteral("hide"),    QStringLiteral("others"), QStringLiteral("body"),
                      QStringLiteral("component"), QStringLiteral("assembly")};
  isolate.run = [this] {
    if (m_controller == nullptr) {
      return;
    }
    if (!m_controller->isolateItems(m_selection)) {
      showStatus(tr("Select a body or a component to isolate it."), NoticeLevel::Information);
      qDebug().noquote() << QStringLiteral("Isolate: nothing to isolate in %1 item(s)").arg(m_selection.size());
    }
  };
  m_registry->add(isolate);
  CommandDef unisolate;
  unisolate.id = QStringLiteral("view.unisolate");
  unisolate.name = tr("Unisolate");
  unisolate.icon = QStringLiteral("eye");
  unisolate.tooltip = tr("Shows everything again as its own visibility says");
  unisolate.kind = CommandDef::Kind::Action;
  unisolate.mode = CommandDef::Mode::Model;
  unisolate.keywords = {QStringLiteral("unisolate"), QStringLiteral("isolate"), QStringLiteral("show"),
                        QStringLiteral("all"), QStringLiteral("restore")};
  unisolate.run = [this] {
    if (m_controller == nullptr) {
      return;
    }
    if (!m_controller->unisolate()) {
      showStatus(tr("Nothing is isolated."), NoticeLevel::Information);
      qDebug().noquote() << "Unisolate: nothing is isolated";
    }
  };
  m_registry->add(unisolate);
  // Invert Visibility (mitcad#3857, GitHub mitcad/Mitcad#1292): the hidden
  // bodies and components of the active component shown and the shown ones
  // hidden, and the next use puts them back as they were
  // (BrowserController::invertVisibility). No default key: Keyboard
  // Shortcuts binds it; V stays Hide/Show.
  CommandDef invert;
  invert.id = QStringLiteral("view.invert_visibility");
  invert.name = tr("Invert Visibility");
  invert.icon = QStringLiteral("eye");
  invert.tooltip = tr("Swaps shown and hidden bodies and components; use it again to restore them");
  invert.kind = CommandDef::Kind::Action;
  invert.mode = CommandDef::Mode::Model;
  invert.keywords = {QStringLiteral("invert"), QStringLiteral("reverse"), QStringLiteral("swap"),
                     QStringLiteral("hidden"), QStringLiteral("hide"),    QStringLiteral("show"),
                     QStringLiteral("visibility"), QStringLiteral("body"), QStringLiteral("component")};
  invert.run = [this] {
    if (m_controller == nullptr) {
      return;
    }
    switch (m_controller->invertVisibility()) {
    case BrowserController::Inversion::Nothing:
      showStatus(tr("The active component has no bodies or components to show or hide."),
                 NoticeLevel::Information);
      qDebug().noquote() << "Invert Visibility: nothing to invert";
      break;
    case BrowserController::Inversion::Inverted:
      showStatus(tr("Hidden items shown. Use Invert Visibility again to restore the previous visibility."),
                 NoticeLevel::Hint);
      break;
    case BrowserController::Inversion::Restored:
    case BrowserController::Inversion::Refused:
      break;
    }
  };
  m_registry->add(invert);
}

// Why Hide/Show has nothing to do for the selection (mitcad#8158).
QString MainWindow::visibilityUnavailable() const {
  const auto step = [](const DocumentSnapshot::Feature& feature) {
    return tr("%1 is a step in the history and is not drawn by itself: hide or show its bodies").arg(feature.name);
  };
  for (const SelectionItem& item : m_selection) {
    const DocumentSnapshot::Feature* feature = m_snapshot.feature(item.owner);
    if (item.kind == SelectKind::Feature && feature != nullptr) {
      return step(*feature);
    }
    if (kConstructionGeometry.testFlag(item.kind) && feature == nullptr) {
      return tr("The origin's planes, axes and point are shown together: select Origin in the Browser");
    }
  }
  // A step without faces now (suppressed, rolled back) is no item of the
  // selection (pickItems): the timeline still has it selected.
  if (m_selection.isEmpty() && m_controller != nullptr) {
    for (const QString& uid : m_controller->timeline()->selectedFeatures()) {
      if (const DocumentSnapshot::Feature* feature = m_snapshot.feature(uid)) {
        return step(*feature);
      }
    }
  }
  return tr("Select something with an eye in the Browser, such as a body, a sketch or a joint, to hide or show it");
}

void MainWindow::toggleViewShow(const QString& kind) {
  // A finer kind (mitcad#5530) by its own key; Construction and Sketches
  // checked while every kind of them is shown, so that a partly hidden
  // group is shown whole.
  bool shown = !m_snapshot.hiddenKinds.contains(kind);
  const bool origins = kind == QStringLiteral("origins");
  if (origins) {
    // Checked while the design's origin is drawn: also its Origin folder's
    // light bulb on (mitcad#1642). Turned on, it shows the origin, the
    // light bulb with it in one undo step; checked with the light bulb off
    // it drew nothing, and the first toggle hid what was not seen.
    shown = originsShown();
  } else if (kind == QStringLiteral("construction")) {
    shown = m_snapshot.showConstruction;
  } else if (kind == QStringLiteral("sketches")) {
    shown = m_snapshot.showSketches;
  }
  QJsonArray commands;
  if (!origins || shown || !m_snapshot.showOrigins) {
    commands.append(QJsonObject{{QStringLiteral("cmd"), QStringLiteral("set_view_show")}, {kind, !shown}});
  }
  if (origins && !shown && !m_snapshot.originShown) {
    commands.append(QJsonObject{{QStringLiteral("cmd"), QStringLiteral("set_origin_visible")},
                                {QStringLiteral("visible"), true}});
  }
  if (runVisibilityCommands(commands, tr("Show All Origins"))) {
    qDebug().noquote() << QStringLiteral("View show %1: %2")
                              .arg(kind, shown ? QStringLiteral("hidden") : QStringLiteral("shown"));
  }
  // The check marks as the design has them, also after a refusal.
  syncViewShowChecks();
}

void MainWindow::syncViewShowChecks() {
  const auto kind = [this](const char* key) { return !m_snapshot.hiddenKinds.contains(QString::fromLatin1(key)); };
  const std::pair<const char*, bool> checks[] = {{"view.show_origins", originsShown()},
                                                 {"view.show_construction", m_snapshot.showConstruction},
                                                 {"view.show_sketches", m_snapshot.showSketches},
                                                 // The finer kinds (mitcad#5530).
                                                 {"view.show_planes", kind("planes")},
                                                 {"view.show_axes", kind("axes")},
                                                 {"view.show_points", kind("points")},
                                                 {"view.show_curves", kind("curves")},
                                                 {"view.show_planar_sketches", kind("planar_sketches")},
                                                 {"view.show_sketches_3d", kind("sketches_3d")},
                                                 {"view.show_surface_bodies", kind("surface_bodies")},
                                                 {"view.show_mesh_bodies", kind("mesh_bodies")},
                                                 {"view.show_joints", kind("joints")},
                                                 {"view.show_annotations", kind("annotations")}};
  for (const auto& [id, on] : checks) {
    if (QAction* action = m_registry->action(QString::fromLatin1(id))) {
      action->setCheckable(true);
      action->setChecked(on);
    }
  }
  // For UI tests: View › Show's entries with their check marks, as the
  // menu has them, when they change.
  if (const auto* menu = findChild<QMenu*>(QStringLiteral("viewShowMenu"))) {
    QStringList entries;
    for (const QAction* entry : configuredMenuActions(menu)) {
      if (entry->isSeparator()) {
        continue; // between the groups of kinds (mitcad#5530)
      }
      entries << QStringLiteral("%1 %2").arg(entry->text().remove(QLatin1Char('&')),
                                             entry->isChecked() ? QStringLiteral("on") : QStringLiteral("off"));
    }
    const QString line = QStringLiteral("View Show menu: %1").arg(entries.join(QStringLiteral(" | ")));
    if (line != m_loggedViewShow) {
      m_loggedViewShow = line;
      qDebug().noquote() << line;
    }
  }
}

// Hide/Show Bodies and Fade Bodies while a 2D sketch is edited
// (mitcad#3236, GitHub mitcad/Mitcad#970): display state of the edit, no
// model command and no undo step; displayBodies leaves the bodies out or
// fades them.
void MainWindow::sketchBodyLookChanged() {
  showBodies();
  // A sketch command's panel (Offset, Project) takes its picks and its
  // highlights from what is shown now, and draws its preview again over it.
  if (m_mode == Mode::Command && m_session) {
    m_session->followVisibility();
  }
  if (m_overSession) {
    m_overSession->followVisibility();
  }
  syncSketchBodyActions();
}

void MainWindow::syncSketchBodyActions() {
  using BodyLook = sketch::SketchController::BodyLook;
  const BodyLook look = m_sketch->isActive() ? m_sketch->bodyLook() : BodyLook::Usual;
  if (QAction* toggle = m_registry->action(QStringLiteral("sketch.toggle_bodies"))) {
    toggle->setText(look == BodyLook::Hidden ? tr("Show Bodies") : tr("Hide Bodies"));
    // Its key also passes a sketch command panel's value field that the
    // panel gave the keyboard by itself, until it is typed into (Offset's
    // distance once its curves are picked).
    toggle->setProperty(kPassesUntouchedFields, true);
  }
  if (QAction* fade = m_registry->action(QStringLiteral("sketch.fade_bodies"))) {
    fade->setCheckable(true);
    fade->setChecked(look == BodyLook::Faded);
  }
}

bool MainWindow::sketchShown(const QString& sketch) const {
  // View › Show too (mitcad#1287), with the kinds hidden in the occurrence
  // where the sketch is drawn and above it (mitcad#5530).
  const DocumentSnapshot::Feature* feature = m_snapshot.feature(sketch);
  const bool drawn = m_snapshot.isShown(sketch) &&
                     (feature == nullptr ? !m_snapshot.kindHidden(sketch)
                                         : !m_snapshot.kindHidden(*feature, placingOccurrence(sketch)));
  // Not for a command either while its component is placed nowhere
  // (mitcad#8216): there is no place to draw it at.
  return m_commandSketches.shows(sketch, drawn) && m_snapshot.isPlaced(sketch);
}

} // namespace mitcad
