// SPDX-License-Identifier: MIT
// A Flex item's edit session (mitcad#1713; app/COMMANDS.md, "Flex editing";
// flex/FlexEditController.hpp; owner 14.11.2026): Edit Flex in the context
// menu, a double-click on the item in the view, or a double-click on its
// Timeline or Browser row opens the Flex panel on the item and, beside it,
// the item's handles in the view (nodes, "+", insert points, the twist
// ring), both changing one preview; OK keeps everything as one undo step,
// Esc or Cancel takes the whole session back, Undo takes its last change
// back. A single click only selects the item, as any body. Esc and Delete go
// to the handles first (MainWindow::cancel, keyPressEvent).
// featureDoubleClicked: the double-click in the view, for a Flex item and
// for any other feature's item (mitcad#4143, app/COMMANDS.md "Double-click
// in the view edits the feature"); editFeatureAtClick keeps the click's
// place for the edit it opens (mitcad#4637: Fillet's and Chamfer's handles
// on the edge nearest it). With Shift (mitcad#5089, app/COMMANDS.md
// "Shift+double-click in the view opens the sketch") a face or a body opens
// the sketch of the feature that made it instead (openSketchOfItem).
#include "MainWindow.hpp"

#include <cmath>

#include <QAction>
#include <QApplication>
#include <QJsonArray>
#include <QMenu>

#include <Graphic3d_Camera.hxx>

#include "commands/BuildMountCommand.hpp"
#include "commands/Commands.hpp"
#include "flex/FlexEditController.hpp"
#include "framework/CommandSession.hpp"
#include "framework/Dialogs.hpp"
#include "framework/Icons.hpp"
#include "framework/TestSync.hpp"

namespace mitcad {

namespace {

const QString kFlexCommand = QStringLiteral("solid.flex");

} // namespace

void MainWindow::setUpFlexEdit() {
  m_flexEdit = new flex::FlexEditController(*this, *m_viewer, this);
  flex::FlexEditController::Hooks hooks;
  hooks.placement = [this](const QString& uid) { return placementOf(placingOccurrence(uid)).Transformation(); };
  hooks.occurrence = [this](const QString& uid) { return placingOccurrence(uid); };
  hooks.paintPlaces = [this](const QString& source, const QJsonArray& places) {
    hoverNoticePlaces(source, places, {});
  };
  hooks.component = [this](const QString& uid) {
    const DocumentSnapshot::Feature* entry = m_snapshot.feature(uid);
    return entry != nullptr ? entry->component : QString();
  };
  hooks.refuseEdit = [this] { return refuseReadOnly(QStringLiteral("editing a Flex item")); };
  hooks.restoreView = [this] {
    if (m_mode == Mode::Idle) {
      updateIdleView();
    }
  };
  // The edit session's nodes, and the handles' changes into its panel.
  hooks.sessionDefinition = [this]() -> QJsonObject {
    return m_session && m_session->def().id == kFlexCommand ? flexSessionDefinition(m_session->state())
                                                            : QJsonObject();
  };
  hooks.sessionApply = [this](const QJsonArray& nodes, const QString& what) {
    if (!m_session || m_session->def().id != kFlexCommand) {
      return false;
    }
    return m_session->changeInputs(
        [nodes](CommandState& state, const CommandContext& model) { return setFlexSessionNodes(state, model, nodes); },
        QStringLiteral("Flex handles: %1").arg(what));
  };
  m_flexEdit->setHooks(std::move(hooks));
}

QString MainWindow::flexItemOf(const SelectionItem& item) const {
  QString feature;
  switch (item.kind) {
  case SelectKind::Feature:
    feature = item.owner;
    break;
  case SelectKind::Body:
  case SelectKind::Face:
  case SelectKind::Edge:
  case SelectKind::Vertex:
    feature = item.owner.section(QLatin1Char('.'), 0, 0);
    break;
  default:
    return QString();
  }
  const DocumentSnapshot::Feature* entry = m_snapshot.feature(feature);
  if (entry == nullptr || entry->type != QStringLiteral("flex") || entry->suppressed ||
      entry->index >= m_snapshot.marker) {
    return QString();
  }
  return feature;
}

QString MainWindow::selectedFlexItem() const {
  // The feature each selected item belongs to: a Timeline or Browser row
  // is the feature itself; a body, or a face, an edge or a vertex of one,
  // the feature that made the body (F7 of F7.b0).
  QString uid;
  if (m_selection.isEmpty() && m_timelineSelection.size() == 1) {
    // A Timeline cell selected that gave the selection nothing of its own.
    const DocumentSnapshot::Feature* entry = m_snapshot.feature(m_timelineSelection.front());
    if (entry != nullptr && entry->type == QStringLiteral("flex") && !entry->suppressed &&
        entry->index < m_snapshot.marker) {
      return entry->uid;
    }
  }
  for (const SelectionItem& item : m_selection) {
    const QString feature = flexItemOf(item);
    if (feature.isEmpty()) {
      return QString(); // something else is selected too
    }
    if (!uid.isEmpty() && uid != feature) {
      return QString(); // two items: neither's
    }
    uid = feature;
  }
  return uid;
}

bool MainWindow::featureDoubleClicked(const Selection& items, Qt::KeyboardModifiers modifiers, quint64 click) {
  // (A click comes in two reports with one number: the second is no click.)
  if (click != 0 && click == m_editClickNumber) {
    return false;
  }
  // The feature the clicked item was made by: a Flex item's (its body, a
  // face, an edge or a vertex of it), else the one the context menu's
  // Edit <feature> would open (SelectionItem::creatingFeature: a face's,
  // a body's, a construction item's; an edge, a vertex or a sketch curve
  // names none, mitcad#4143). Only read here; whether it has an editor is
  // asked on the second click (a model query, not one for every click).
  QString uid;
  bool flex = false;
  // An edge or a vertex names no feature: its body (with its occurrence)
  // tells the two clicks apart, for the mount route only (mitcad#4533: a
  // double-click on any item of a mounted component edits its mount).
  bool byBody = false;
  // Shift+double-click on a face or a body (mitcad#5089): the sketch of the
  // feature that made it, not the feature's edit. Its clicks are told apart
  // from plain ones (another key), so a plain click and a Shift+click on
  // one item are no double click of either.
  bool sketchRoute = false;
  if (items.size() == 1 && modifiers == Qt::NoModifier) {
    uid = flexItemOf(items.front());
    flex = !uid.isEmpty();
    if (!flex) {
      uid = items.front().creatingFeature();
    }
    if (uid.isEmpty() && !items.front().owner.isEmpty()) {
      uid = QStringLiteral("body:%1|%2").arg(items.front().occurrence, items.front().owner);
      byBody = true;
    }
  } else if (items.size() == 1 && modifiers == Qt::ShiftModifier &&
             (items.front().kind == SelectKind::Face || items.front().kind == SelectKind::Body) &&
             !items.front().creatingFeature().isEmpty()) {
    uid = QStringLiteral("sketch:") + items.front().creatingFeature();
    sketchRoute = true;
  }
  // The second click of a double click as the system classed the mouse
  // events, by their own times (OcctViewer::clickWasDoubleClick), not by
  // when the picks are handled here: the first click's selection may take
  // longer than the double-click interval under load (mitcad#2189: half a
  // second for its card), and the second click's pick then came too late
  // by the clock and took the selection away instead. A double-tap that
  // the system classes as a double click is one too.
  const bool second = !uid.isEmpty() && uid == m_editClickUid && m_viewer->clickWasDoubleClick();
  m_editClickNumber = click;
  if (!second) {
    m_editClickUid = uid;
    return false;
  }
  m_editClickUid.clear();
  if (sketchRoute) {
    // A feature that uses no sketch (a fillet, a chamfer, a Flex item, an
    // imported body) opens nothing: the second click selects as a
    // Shift+click does.
    const QString feature = items.front().creatingFeature();
    const QStringList sketches = sketchesOfItem(items.front());
    if (sketches.isEmpty()) {
      qDebug().noquote() << QStringLiteral("Shift+double-click on an item of %1: no sketch to open").arg(feature);
      return false;
    }
    openSketchOfItem(feature, sketches);
    return true;
  }
  if (flex) {
    qDebug().noquote() << QStringLiteral("Flex: double-click on %1 opens its edit session").arg(uid);
    editFeatureAtClick(uid);
    return true;
  }
  // An item of a placed pipe or fitting: Piping with its choices
  // (mitcad#7161).
  if (const QString placed = items.front().occurrence; editsPiping(placed)) {
    qDebug().noquote() << QStringLiteral("Double-click on a piping component opens its edit (%1)").arg(placed);
    editPiping(placed);
    return true;
  }
  // An item of a mounted component, or of a screw its mount added: Mount
  // Component with that mount (mitcad#4533), by the mount's joint.
  const QString mount = mountFeatureOfItem(items.front(), model());
  if (!mount.isEmpty() && editorOf(mount) != nullptr) {
    qDebug().noquote() << QStringLiteral("Double-click on a mounted component opens the edit of its mount (%1)").arg(mount);
    editFeatureAtClick(mount);
    return true;
  }
  if (byBody) {
    qDebug().noquote() << QStringLiteral("Double-click on an edge or vertex: no edit to open");
    return false;
  }
  // As the context menu's Edit <feature> (editableFeatureOf): a feature
  // with no editor is not opened, and the second click selects as any
  // click does.
  QString name;
  if (editableFeatureOf(items.front(), &name).isEmpty()) {
    qDebug().noquote() << QStringLiteral("Double-click on an item of %1: no edit to open").arg(uid);
    return false;
  }
  qDebug().noquote() << QStringLiteral("Double-click on an item of %1 opens Edit %2").arg(uid, name);
  editFeatureAtClick(uid);
  return true;
}

QStringList MainWindow::sketchesOfItem(const SelectionItem& item) const {
  // A sketch's own items (a profile, a curve, a point, the sketch) have
  // their own Edit Sketch (sketchOf); an edge or a vertex names no feature
  // (mitcad#4143).
  if (item.kind != SelectKind::Face && item.kind != SelectKind::Body) {
    return {};
  }
  const QString feature = item.creatingFeature();
  const DocumentSnapshot::Feature* made = feature.isEmpty() ? nullptr : m_snapshot.feature(feature);
  if (made == nullptr) {
    return {};
  }
  QStringList sketches;
  for (const QString& sketch : made->sketches) {
    if (!sketches.contains(sketch) && m_snapshot.feature(sketch) != nullptr) {
      sketches << sketch;
    }
  }
  return sketches;
}

QString MainWindow::sketchNameOf(const QString& sketch) const {
  const DocumentSnapshot::Feature* entry = m_snapshot.feature(sketch);
  return entry != nullptr && !entry->name.isEmpty() ? entry->name : tr("Sketch");
}

void MainWindow::openSketchOfItem(const QString& feature, const QStringList& sketches) {
  if (sketches.isEmpty()) {
    return;
  }
  // One sketch opens at once, as the context menu's Edit Sketch; editFeature
  // keeps its rules for a linked design's sketch (mitcad#1416) and opens a
  // planar or a 3D sketch in sketch mode (editSketch).
  if (sketches.size() == 1) {
    qDebug().noquote() << QStringLiteral("Shift+double-click on an item of %1 opens sketch %2").arg(feature, sketches.front());
    editFeature(sketches.front());
    return;
  }
  // Several (a sweep's profile and path, a loft's sections): their names in
  // a menu at the pointer, as the Browser's sketch list shows them; choosing
  // one opens it. Shown once the click is handled.
  QStringList names;
  for (const QString& sketch : sketches) {
    names << QStringLiteral("%1 (%2)").arg(sketch, sketchNameOf(sketch));
  }
  qDebug().noquote() << QStringLiteral("Shift+double-click on an item of %1 offers sketches %2")
                            .arg(feature, names.join(QStringLiteral(" | ")));
  const QPoint at = m_viewer->mapToGlobal(m_viewer->clickPosition().toPoint());
  TestSync::singleShot(0, this, [this, feature, sketches, at] {
    QMenu menu(this);
    for (const QString& sketch : sketches) {
      QAction* action = menu.addAction(themeIcon(QStringLiteral("sketch")), sketchNameOf(sketch));
      action->setData(sketch);
    }
    QAction* chosen = execMenu(&menu, at);
    if (chosen == nullptr || menuReleased(&menu)) {
      qDebug().noquote() << QStringLiteral("Shift+double-click on an item of %1: no sketch chosen").arg(feature);
      return;
    }
    const QString sketch = chosen->data().toString();
    // The design may have changed while the menu was open.
    if (m_mode != Mode::Idle || m_snapshot.feature(sketch) == nullptr) {
      return;
    }
    qDebug().noquote() << QStringLiteral("Shift+double-click on an item of %1 opens sketch %2").arg(feature, sketch);
    editFeature(sketch);
  });
}

// The double-click that opened an edit (mitcad#4637): where it was, in the
// view's logical pixels, and the view as it showed the design then (a copy
// of its camera and its size), so a point is measured from the click as
// the person saw it, whatever the view does during the edit.
struct MainWindow::EditClick {
  QPointF position;
  occ::handle<Graphic3d_Camera> camera;
  double width = 0.0;
  double height = 0.0;
};

void MainWindow::editFeatureAtClick(const QString& uid) {
  std::shared_ptr<EditClick> click;
  const occ::handle<Graphic3d_Camera>& camera = m_viewer->viewCamera();
  if (!camera.IsNull() && m_viewer->width() > 0 && m_viewer->height() > 0) {
    click = std::make_shared<EditClick>();
    click->position = m_viewer->clickPosition();
    click->camera = new Graphic3d_Camera(camera);
    click->width = m_viewer->width();
    click->height = m_viewer->height();
  }
  // Read while editFeature starts the session (its first handles), then
  // for that session only: a later edit or command started any other way
  // has no click.
  m_editClick = click;
  m_editClickSession = nullptr;
  m_editClickStarting = true;
  editFeature(uid);
  m_editClickStarting = false;
  m_editClickSession = m_session.data();
  if (m_editClickSession.isNull()) {
    m_editClick.reset();
  }
}

std::optional<double> MainWindow::editClickDistance(const gp_Pnt& point) const {
  if (!m_editClick) {
    return std::nullopt;
  }
  if (!m_editClickStarting && (m_editClickSession.isNull() || m_editClickSession.data() != m_session.data())) {
    return std::nullopt;
  }
  // As OcctViewer::toWidgetF, with the camera of the click.
  const gp_Pnt ndc = m_editClick->camera->Project(point);
  const double x = (ndc.X() + 1.0) * 0.5 * m_editClick->width;
  const double y = (1.0 - ndc.Y()) * 0.5 * m_editClick->height;
  const double distance = std::hypot(x - m_editClick->position.x(), y - m_editClick->position.y());
  if (!std::isfinite(distance)) {
    return std::nullopt;
  }
  return distance;
}

void MainWindow::updateFlexEdit() {
  if (m_flexEdit == nullptr) {
    return;
  }
  // Only in the item's edit session (owner 14.11.2026): a selected item
  // shows no handles.
  const bool session = m_mode == Mode::Command && m_session && m_session->def().id == kFlexCommand &&
                       !m_session->editUid().isEmpty() && isFlexEditSession(m_session->state());
  if (!session) {
    m_flexEdit->hide();
  } else {
    m_flexEdit->show(m_session->editUid(), true);
  }
}

void MainWindow::flexSessionPreviewShown() {
  if (m_flexEdit == nullptr) {
    return;
  }
  if (!m_flexEdit->isActive()) {
    updateFlexEdit(); // the session's first preview: its handles come
    return;
  }
  if (m_flexEdit->inSession()) {
    m_flexEdit->reload();
  }
}

} // namespace mitcad
