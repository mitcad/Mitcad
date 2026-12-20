// SPDX-License-Identifier: MIT
// View › Show's kinds in one subassembly and Display States in the Browser
// (mitcad#5530, GitHub mitcad/Mitcad#1759; app/COMMANDS.md "Show in
// Subassembly and Display States"):
//
// - Show in Subassembly ▸ of a component row's menu: View › Show's kinds,
//   checkable, hidden and shown in that occurrence and everything below it
//   (the model's set_view_show with `occurrence`, one undo step, no light
//   bulb changed); the root's Show in Whole Design ▸ is View › Show itself.
// - The root's Display States folder: Save Display State keeps the display
//   with the light bulbs in the design (add_display_state), a row's
//   double-click or Apply brings it back in one undo step
//   (apply_display_state), Update with Current Display saves it again; a
//   named view's Display State ▸ ties one to the view's camera.
#include <QAction>
#include <QJsonArray>
#include <QJsonObject>
#include <QJsonValue>
#include <QMenu>
#include <QtLogging>

#include "../framework/Icons.hpp"
#include "BrowserController.hpp"
#include "DocumentHost.hpp"

namespace mitcad {

namespace {

struct ViewKindEntry {
  const char* key;
  const char* name;
  const char* icon;
};

// View › Show's kinds in its order; nullptr keys are separators.
const ViewKindEntry kViewKinds[] = {
    {"origins", QT_TRANSLATE_NOOP("mitcad::BrowserController", "Origins"), "origin"},
    {"construction", QT_TRANSLATE_NOOP("mitcad::BrowserController", "Construction"), "construction"},
    {"sketches", QT_TRANSLATE_NOOP("mitcad::BrowserController", "Sketches"), "sketch"},
    {nullptr, nullptr, nullptr},
    {"planes", QT_TRANSLATE_NOOP("mitcad::BrowserController", "Planes"), "construction"},
    {"axes", QT_TRANSLATE_NOOP("mitcad::BrowserController", "Axes"), "construction-axis"},
    {"points", QT_TRANSLATE_NOOP("mitcad::BrowserController", "Points"), "construction-point"},
    {"curves", QT_TRANSLATE_NOOP("mitcad::BrowserController", "Curves"), "curve-through-points"},
    {nullptr, nullptr, nullptr},
    {"planar_sketches", QT_TRANSLATE_NOOP("mitcad::BrowserController", "Planar Sketches"), "sketch"},
    {"sketches_3d", QT_TRANSLATE_NOOP("mitcad::BrowserController", "3D Sketches"), "sketch-3d"},
    {nullptr, nullptr, nullptr},
    {"surface_bodies", QT_TRANSLATE_NOOP("mitcad::BrowserController", "Surface Bodies"), "surface-body"},
    {"mesh_bodies", QT_TRANSLATE_NOOP("mitcad::BrowserController", "Mesh Bodies"), "mesh-body"},
    {nullptr, nullptr, nullptr},
    {"joints", QT_TRANSLATE_NOOP("mitcad::BrowserController", "Joints"), "joint"},
    {"annotations", QT_TRANSLATE_NOOP("mitcad::BrowserController", "Model Annotations"), "annotations"},
};

QJsonObject command(const char* name, QJsonObject fields = {}) {
  fields.insert(QStringLiteral("cmd"), QString::fromLatin1(name));
  return fields;
}

} // namespace

QMenu* BrowserController::viewKindsMenu(QWidget* owner, const QString& occurrence) {
  const bool design = occurrence.isEmpty();
  auto* submenu = new QMenu(design ? tr("Show in Whole Design") : tr("Show in Subassembly"), owner);
  submenu->menuAction()->setIcon(themeIcon(QStringLiteral("eye")));
  submenu->setToolTipsVisible(true);
  QStringList logged;
  for (const ViewKindEntry& entry : kViewKinds) {
    if (entry.key == nullptr) {
      submenu->addSeparator();
      continue;
    }
    const QString key = QString::fromLatin1(entry.key);
    // The design's annotations are the whole design's only.
    if (!design && key == QStringLiteral("annotations")) {
      continue;
    }
    // Checked while every kind of it is shown here.
    bool shown = true;
    for (const QString& kind : DocumentSnapshot::viewKinds(key)) {
      shown = shown && m_snapshot.kindShownAt(kind, occurrence);
    }
    QAction* action = submenu->addAction(themeIcon(QString::fromLatin1(entry.icon)), tr(entry.name));
    action->setCheckable(true);
    action->setChecked(shown);
    // Hidden in the whole design or in a subassembly above: shown here, it
    // would bring nothing back.
    if (!design && !shown && m_snapshot.kindHiddenAbove(key, occurrence)) {
      action->setEnabled(false);
      action->setToolTip(tr("Hidden in the whole design or in a subassembly above; show it there"));
    }
    logged << QStringLiteral("%1 %2").arg(tr(entry.name), shown ? QStringLiteral("on") : QStringLiteral("off"));
    connect(action, &QAction::triggered, submenu, [this, key, occurrence, shown] {
      if (!canChange(true)) {
        return;
      }
      QJsonObject show = command("set_view_show", {{key, !shown}});
      if (!occurrence.isEmpty()) {
        show.insert(QStringLiteral("occurrence"), occurrence);
      }
      if (m_host.runModelCommand(show)) {
        qDebug().noquote() << QStringLiteral("Show in %1: %2 %3")
                                  .arg(occurrence.isEmpty() ? QStringLiteral("Root") : occurrence, key,
                                       shown ? QStringLiteral("hidden") : QStringLiteral("shown"));
      }
    });
  }
  // For UI tests: the entries with their check marks.
  qDebug().noquote() << QStringLiteral("Show in %1 menu: %2")
                            .arg(design ? QStringLiteral("Root") : occurrence, logged.join(QStringLiteral(" | ")));
  return submenu;
}

void BrowserController::saveDisplayState(const QString& name, bool replace) {
  if (!canChange()) {
    return;
  }
  QJsonObject result;
  if (m_host.runModelCommand(command("add_display_state", {{QStringLiteral("name"), name},
                                                           {QStringLiteral("replace"), replace}}),
                             &result)) {
    qDebug().noquote() << QStringLiteral("Display state saved: %1")
                              .arg(result.value(QStringLiteral("name")).toString(name));
  }
}

void BrowserController::applyDisplayState(const QString& name) {
  if (!canChange()) {
    return;
  }
  if (m_host.runModelCommand(command("apply_display_state", {{QStringLiteral("name"), name}}))) {
    qDebug().noquote() << QStringLiteral("Display state applied: %1").arg(name);
  }
}

QMenu* BrowserController::namedViewStateMenu(QWidget* owner, const QString& view) {
  auto* submenu = new QMenu(tr("Display State"), owner);
  submenu->menuAction()->setIcon(themeIcon(QStringLiteral("eye-half")));
  QJsonObject camera;
  for (const QJsonValue& value : std::as_const(m_snapshot.namedViews)) {
    if (value.toObject().value(QStringLiteral("name")).toString() == view) {
      camera = value.toObject();
    }
  }
  const QString tied = camera.value(QStringLiteral("display_state")).toString();
  // The view saved again with its camera as it is and the state chosen, or
  // none: one undo step (Change Named View).
  const auto tie = [this, camera, view](const QString& state) {
    if (camera.isEmpty() || !canChange()) {
      return;
    }
    QJsonObject saved = camera;
    saved.insert(QStringLiteral("cmd"), QStringLiteral("add_named_view"));
    saved.insert(QStringLiteral("replace"), true);
    saved.remove(QStringLiteral("display_state"));
    if (!state.isEmpty()) {
      saved.insert(QStringLiteral("display_state"), state);
    }
    if (m_host.runModelCommand(saved)) {
      qDebug().noquote() << QStringLiteral("Named view %1 display state: %2")
                                .arg(view, state.isEmpty() ? QStringLiteral("none") : state);
    }
  };
  QAction* none = submenu->addAction(tr("None"));
  none->setCheckable(true);
  none->setChecked(tied.isEmpty());
  connect(none, &QAction::triggered, submenu, [tie] { tie(QString()); });
  for (const QJsonValue& value : std::as_const(m_snapshot.displayStates)) {
    const QString name = value.toObject().value(QStringLiteral("name")).toString();
    QAction* state = submenu->addAction(name);
    state->setCheckable(true);
    state->setChecked(name == tied);
    connect(state, &QAction::triggered, submenu, [tie, name] { tie(name); });
  }
  return submenu;
}

} // namespace mitcad
