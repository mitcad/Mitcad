// SPDX-License-Identifier: MIT
// The context menus' Appearance ▸ submenu (mitcad#4924, GitHub
// mitcad/Mitcad#1674; app/COMMANDS-3.md "Appearance › in the context
// menus"): the design's appearances, the ones given last, the library's by
// class (Metal ▸, General Plastic ▸, ... as the Appearance tool's picker
// heads them) and More… (the Appearance tool), for the view's menu of
// bodies and faces and the Browser's menu of body rows. A pick assigns at
// once, without the tool's panel, in one undo step: a body's appearance, or
// a face's own. Clear Face Appearances (mitcad#5475) takes the faces' own
// away, so that they show the body's again.
#include <exception>
#include <functional>
#include <utility>

#include <QAction>
#include <QHash>
#include <QIcon>
#include <QJsonArray>
#include <QJsonObject>
#include <QJsonValue>
#include <QMenu>
#include <QVariant>
#include <QVector>
#include <QtLogging>

#include "../framework/Appearances.hpp"
#include "../framework/Icons.hpp"
#include "../framework/MenuFill.hpp"
#include "../framework/Theme.hpp"
#include "../mcp/LogNames.hpp"
#include "../print/AppearancePicker.hpp"
#include "../print/MaterialMenuChoices.hpp"
#include "Bindings.hpp"
#include "BrowserController.hpp"
#include "DocumentHost.hpp"

namespace mitcad {
namespace {

// The swatches' size in the menus (logical pixels).
constexpr int kMenuSwatch = 16;

// A label for a menu entry: & doubled.
QString appearanceMenuLabel(QString text) {
  text.replace(QLatin1Char('&'), QStringLiteral("&&"));
  return text;
}

// A body's row of the `bodies` query.
QJsonObject bodyRowOf(const QJsonArray& rows, const QString& uid) {
  for (const QJsonValue& value : rows) {
    if (value.toObject().value(QStringLiteral("uid")).toString() == uid) {
      return value.toObject();
    }
  }
  return QJsonObject();
}

// A design material's row of the `materials` query by its id.
QJsonObject materialRowOf(const QJsonArray& rows, const QString& id) {
  for (const QJsonValue& value : rows) {
    if (!id.isEmpty() && value.toObject().value(QStringLiteral("id")).toString() == id) {
      return value.toObject();
    }
  }
  return QJsonObject();
}

} // namespace

QMenu* BrowserController::appearanceMenu(QWidget* owner, const Selection& targets, bool bound) {
  auto* submenu = new QMenu(tr("Appearance"), owner);
  // While a target's appearance follows an expression (mitcad#861): the fx
  // mark as on Material ▸.
  submenu->menuAction()->setIcon(bound ? boundIcon(themeIcon(QStringLiteral("appearance")))
                                       : themeIcon(QStringLiteral("appearance")));
  if (bound) {
    submenu->menuAction()->setText(tr("Appearance") + QStringLiteral("\tfx"));
  }
  // More… is there from the start (the Appearance tool with the targets,
  // as Appearance… started it before); the appearances are read when the
  // submenu opens.
  QAction* more = new QAction(tr("More…"), submenu);
  connect(more, &QAction::triggered, submenu, [this, targets] { openAppearances(targets); });
  submenu->addAction(more);
  // Filled once, as it opens, or right after while a job computes the
  // model (mitcad#5273): its reads must not wait inside Qt's opening of the
  // submenu.
  MenuReads reads;
  DocumentHost& host = m_host;
  reads.now = [&host] { return host.modelReadsWithoutWaiting(); };
  reads.held = [&host] { return host.modelBusy(); };
  reads.whenIdle = [&host](QObject* context, std::function<void()> call) { host.whenIdle(context, std::move(call)); };
  fillMenuWhenShown(submenu, QStringLiteral("Appearance"), reads,
                    [this, submenu, more, targets] { fillAppearanceMenu(submenu, more, targets); });
  return submenu;
}

void BrowserController::fillAppearanceMenu(QMenu* submenu, QAction* more, const Selection& targets) {
  QVector<Appearance> appearances;
  QJsonArray bodyRows;
  QJsonArray designMaterials;
  try {
    appearances = appearancesOf(m_host.model().queryArray(QStringLiteral("appearances")));
    bodyRows = m_host.model().queryArray(QStringLiteral("bodies"));
    designMaterials = m_host.model().queryArray(QStringLiteral("materials"));
  } catch (const std::exception&) {
    // Without them: More… only.
  }
  // What each target shows: a face its own, else its body's own, else the
  // material's (a component's default one with that component's).
  QHash<QString, QString> materialLooks;
  const auto materialLook = [this, &materialLooks, &designMaterials](const QString& body) {
    if (const auto known = materialLooks.constFind(body); known != materialLooks.cend()) {
      return known.value();
    }
    QString look;
    try {
      const QJsonObject made = m_host.model().queryObject(
          {{QStringLiteral("query"), QStringLiteral("body_material")}, {QStringLiteral("body"), body}});
      const QJsonObject material = materialRowOf(designMaterials, made.value(QStringLiteral("id")).toString());
      const QString component = made.value(QStringLiteral("component")).toString();
      if (made.value(QStringLiteral("source")).toString() == QStringLiteral("component") && !component.isEmpty()) {
        look = material.value(QStringLiteral("component_appearances")).toObject().value(component).toString();
      }
      if (look.isEmpty()) {
        look = material.value(QStringLiteral("appearance")).toString();
      }
      if (look.isEmpty()) {
        look = made.value(QStringLiteral("appearance")).toString();
      }
    } catch (const std::exception&) {
      // Made of nothing known: no look of its material.
    }
    materialLooks.insert(body, look);
    return look;
  };
  QStringList perTarget;
  for (const SelectionItem& target : targets) {
    const QString face = target.kind == SelectKind::Face ? target.name : QString();
    perTarget << targetAppearance(bodyRowOf(bodyRows, target.owner), face, materialLook(target.owner));
  }
  // The one every target shows is checked; targets that differ check none.
  const QString checked = commonMaterial(perTarget);
  QStringList used = usedAppearances(bodyRows, designMaterials);
  for (const QString& id : std::as_const(perTarget)) {
    if (!id.isEmpty() && !used.contains(id)) {
      used << id;
    }
  }
  QVector<AppearanceChoice> known;
  for (const Appearance& appearance : std::as_const(appearances)) {
    known.append(AppearanceChoice{appearance.id, appearance.library});
  }
  const AppearanceMenuRows rows = appearanceMenuRows(known, used, recentAppearances());

  QStringList entries;
  QString checkedName;
  // An appearance's entry in `into` before `before` (null: at its end), its
  // swatch shown in every style (also where menus hide icons by default).
  const auto entryFor = [this, submenu, targets, checked](const Appearance& appearance, QMenu* into,
                                                          QAction* before) {
    auto* pick = new QAction(appearanceIcon(appearance, kMenuSwatch), appearanceMenuLabel(appearance.name), into);
    pick->setIconVisibleInMenu(true);
    if (appearance.id == checked) {
      pick->setCheckable(true);
      pick->setChecked(true);
    }
    const QString id = appearance.id;
    connect(pick, &QAction::triggered, submenu, [this, targets, id] { assignAppearanceFromMenu(targets, id); });
    into->insertAction(before, pick);
    return pick;
  };
  const auto addRow = [&](const QString& id) {
    if (const Appearance* appearance = mitcad::findAppearance(appearances, id)) {
      entryFor(*appearance, submenu, more);
      entries << appearance->name;
      if (appearance->id == checked) {
        checkedName = appearance->name;
      }
    }
  };
  for (const QString& id : rows.design) {
    addRow(id);
  }
  if (!rows.recent.isEmpty()) {
    if (!entries.isEmpty()) {
      submenu->insertSeparator(more);
    }
    for (const QString& id : rows.recent) {
      addRow(id);
    }
  }
  // The library's by class, as the Appearance tool's picker heads them
  // (appearanceSections: Metal, General Plastic, FDM Plastic, Resin, Wood,
  // Other), each a submenu filled when it opens.
  const QVector<AppearanceSection> sections = appearanceSections(appearances, QString(), tr("This design"));
  bool separated = false;
  for (const AppearanceSection& section : std::as_const(sections)) {
    if (section.key == designSectionKey() || section.appearances.isEmpty()) {
      continue;
    }
    if (!separated && !entries.isEmpty()) {
      submenu->insertSeparator(more);
    }
    separated = true;
    QVector<Appearance> listed;
    for (const Appearance* appearance : section.appearances) {
      listed.append(*appearance);
    }
    auto* group = new QMenu(appearanceMenuLabel(section.title), submenu);
    const QString title = section.title;
    connect(group, &QMenu::aboutToShow, group, [group, listed, title, checked, entryFor] {
      if (!group->actions().isEmpty()) {
        return;
      }
      QStringList names;
      QString checkedHere;
      for (const Appearance& appearance : listed) {
        entryFor(appearance, group, nullptr);
        names << appearance.name;
        if (appearance.id == checked) {
          checkedHere = appearance.name;
        }
      }
      qDebug().noquote() << QStringLiteral("Context menu Appearance %1: %2")
                                .arg(title, names.join(QStringLiteral(" | ")));
      qDebug().noquote() << QStringLiteral("Context menu Appearance %1 checked: %2")
                                .arg(title, checkedHere.isEmpty() ? QStringLiteral("none") : checkedHere);
    });
    submenu->insertMenu(more, group);
    entries << title;
  }
  if (!entries.isEmpty()) {
    submenu->insertSeparator(more);
  }
  // Clear Face Appearances (mitcad#5475): above More…, while a target has
  // faces with appearances of their own, which show over the body's.
  QVector<AppearanceTarget> clearTargets;
  for (const SelectionItem& target : targets) {
    clearTargets.append(
        AppearanceTarget{target.owner, target.kind == SelectKind::Face ? target.name : QString()});
  }
  const FaceAppearanceClearing clearing = faceAppearanceClearing(bodyRows, clearTargets);
  if (!clearing.isEmpty()) {
    auto* clear = new QAction(tr("Clear Face Appearances"), submenu);
    connect(clear, &QAction::triggered, submenu, [this, clearing] { clearFaceAppearancesFromMenu(clearing); });
    submenu->insertAction(more, clear);
    entries << clear->text();
  }
  entries << more->text();
  qDebug().noquote() << QStringLiteral("Context menu Appearance: %1").arg(entries.join(QStringLiteral(" | ")));
  qDebug().noquote() << QStringLiteral("Context menu Appearance checked: %1")
                            .arg(checkedName.isEmpty() ? QStringLiteral("none") : checkedName);
  if (!rows.recent.isEmpty()) {
    QStringList recent;
    for (const QString& id : rows.recent) {
      if (const Appearance* appearance = mitcad::findAppearance(appearances, id)) {
        recent << appearance->name;
      }
    }
    qDebug().noquote() << QStringLiteral("Context menu Appearance recent: %1").arg(recent.join(QStringLiteral(" | ")));
  }
}

void BrowserController::assignAppearanceFromMenu(const Selection& targets, const QString& id) {
  if (targets.isEmpty() || id.isEmpty() || !canChange()) {
    return;
  }
  // As the Appearance tool's OK sends them: a body's appearance per body,
  // and the faces' own per body of theirs.
  QStringList bodies;
  QStringList owners;
  QHash<QString, QJsonArray> faceNames;
  int faces = 0;
  for (const SelectionItem& item : targets) {
    if (item.owner.isEmpty()) {
      continue;
    }
    if (item.kind == SelectKind::Face) {
      if (!owners.contains(item.owner)) {
        owners << item.owner;
      }
      faceNames[item.owner].append(item.name);
      ++faces;
    } else if (!bodies.contains(item.owner)) {
      bodies << item.owner;
    }
  }
  QJsonArray commands;
  for (const QString& uid : std::as_const(bodies)) {
    commands.append(QJsonObject{{QStringLiteral("cmd"), QStringLiteral("set_body_appearance")},
                                {QStringLiteral("uid"), uid},
                                {QStringLiteral("appearance"), id}});
  }
  for (const QString& owner : std::as_const(owners)) {
    commands.append(QJsonObject{{QStringLiteral("cmd"), QStringLiteral("set_face_appearance")},
                                {QStringLiteral("uid"), owner},
                                {QStringLiteral("faces"), faceNames.value(owner)},
                                {QStringLiteral("appearance"), id}});
  }
  if (commands.isEmpty()) {
    return;
  }
  // One undo step: the model's own name for one (Set Appearance of Body1),
  // the tool's for several (Appearance).
  const bool done = commands.size() == 1 ? m_host.runModelCommand(commands.first().toObject())
                                         : m_host.runModelCommands(commands, tr("Appearance"));
  if (!done) {
    qDebug().noquote() << QStringLiteral("Appearance from menu refused: %1").arg(logname::text(m_host.lastError()));
    return;
  }
  m_host.commandInputsChanged();
  // Offered again under the recent ones, as one the tool gave.
  rememberRecentAppearance(id);
  QString name = id;
  try {
    const QVector<Appearance> known = appearancesOf(m_host.model().queryArray(QStringLiteral("appearances")));
    if (const Appearance* found = mitcad::findAppearance(known, id)) {
      name = found->name;
    }
  } catch (const std::exception&) {
    // Named by its id.
  }
  QString line = QStringLiteral("Appearance assigned from menu: %1 to %2 bodies").arg(name).arg(bodies.size());
  if (faces > 0) {
    line += QStringLiteral(", %1 faces").arg(faces);
  }
  qDebug().noquote() << line;
}

void BrowserController::clearFaceAppearancesFromMenu(const FaceAppearanceClearing& clearing) {
  if (clearing.isEmpty()) {
    return;
  }
  // Refused as a pick is while the model cannot change: the status bar
  // says why.
  if (!canChange()) {
    qDebug().noquote() << QStringLiteral("Clear face appearances from menu refused: %1")
                              .arg(logname::text(changeRefusal()));
    return;
  }
  // A body target's faces all at once, a face target's own by the names
  // they were picked by.
  QJsonArray commands;
  for (const QString& uid : clearing.bodies) {
    commands.append(QJsonObject{{QStringLiteral("cmd"), QStringLiteral("clear_face_appearances")},
                                {QStringLiteral("uid"), uid}});
  }
  for (const FaceAppearanceNames& faces : clearing.faces) {
    commands.append(QJsonObject{{QStringLiteral("cmd"), QStringLiteral("set_face_appearance")},
                                {QStringLiteral("uid"), faces.body},
                                {QStringLiteral("faces"), QJsonArray::fromStringList(faces.faces)},
                                {QStringLiteral("appearance"), QJsonValue()}});
  }
  // One undo step: the model's own name for one (Clear Face Appearances of
  // Body1, Clear Appearance of Face of Body1), Clear Face Appearances for
  // several.
  const bool done = commands.size() == 1 ? m_host.runModelCommand(commands.first().toObject())
                                         : m_host.runModelCommands(commands, tr("Clear Face Appearances"));
  if (!done) {
    qDebug().noquote() << QStringLiteral("Clear face appearances from menu refused: %1")
                              .arg(logname::text(m_host.lastError()));
    return;
  }
  m_host.commandInputsChanged();
  QString line = QStringLiteral("Clear face appearances from menu: %1 bodies").arg(clearing.bodies.size());
  if (clearing.pickedFaces > 0) {
    line += QStringLiteral(", %1 faces").arg(clearing.pickedFaces);
  }
  qDebug().noquote() << line;
}

} // namespace mitcad
