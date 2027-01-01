// SPDX-License-Identifier: MIT
// The context menus' Material ▸ submenu (mitcad#1046; app/COMMANDS.md,
// "Material ▸ in the context menus"): the design's materials, the library
// materials assigned last, My library's (mitcad#8222) and MitCad's by
// class, and More… (the Material tool, mitcad#1059), for
// the view's and the Browser's menus of bodies and components. A pick
// assigns at once, without the tool's panel. A material that offers two or
// more appearances is a submenu of them (mitcad#1055): Material ▸ PLA
// Basic ▸ Black, picked by hovering, assigns the material and that
// appearance.
#include <exception>
#include <functional>
#include <utility>

#include <QAction>
#include <QColor>
#include <QHash>
#include <QIcon>
#include <QJsonArray>
#include <QJsonObject>
#include <QJsonValue>
#include <QMenu>
#include <QMessageBox>
#include <QPair>
#include <QPushButton>
#include <QTimer>
#include <QVariant>
#include <QVector>
#include <QtLogging>

#include "../framework/Appearances.hpp"
#include "../framework/Command.hpp"
#include "../framework/Dialogs.hpp"
#include "../framework/Theme.hpp"
#include "../framework/Icons.hpp"
#include "../framework/MenuFill.hpp"
#include "../mcp/LogNames.hpp"
#include "../print/MaterialMenuChoices.hpp"
#include "../print/MaterialTargets.hpp"
#include "../print/MaterialsDialog.hpp"
#include "../print/PrintLibrary.hpp"
#include "Bindings.hpp"
#include "BrowserController.hpp"
#include "DocumentHost.hpp"
#include "../framework/InputTurn.hpp"

namespace mitcad {
namespace {

// A menu whose picks run after it has closed (queueMaterialPicks).
const char* kQueued = "materialMenuQueued";

// A design's built-in material (steel, PLA, ...): always there, the
// design's only while its bodies or components use it.
bool isBuiltIn(const LibraryItem& item) {
  return item.place == QStringLiteral("mitcad") && item.library.isEmpty();
}

// The appearances a material offers (mitcad#1055), its default first: the
// design's copy's (the `materials` query), else the library row's.
QStringList offeredAppearances(const LibraryItem& item, const QJsonArray& designMaterials) {
  QJsonObject fields = item.row;
  const QString designId = item.designId();
  for (const QJsonValue& value : designMaterials) {
    if (!designId.isEmpty() && value.toObject().value(QStringLiteral("id")).toString() == designId) {
      fields = value.toObject();
    }
  }
  QStringList list;
  for (const QJsonValue& value : fields.value(QStringLiteral("appearances")).toArray()) {
    if (!value.toString().isEmpty() && !list.contains(value.toString())) {
      list << value.toString();
    }
  }
  return list;
}

// A label for a menu entry: & doubled.
QString menuLabel(QString text) {
  text.replace(QLatin1Char('&'), QStringLiteral("&&"));
  return text;
}

// How Material ▸'s reads meet the model's jobs (fillMenuWhenShown).
MenuReads modelReads(DocumentHost& host) {
  MenuReads reads;
  reads.now = [&host] { return host.modelReadsWithoutWaiting(); };
  reads.held = [&host] { return host.modelBusy(); };
  reads.whenIdle = [&host](QObject* context, std::function<void()> call) { host.whenIdle(context, std::move(call)); };
  return reads;
}

} // namespace

QMenu* BrowserController::materialMenu(QWidget* owner, const QStringList& bodies, const QString& component,
                                       bool bound, const ComponentsMaterial& several) {
  auto* submenu = new QMenu(tr("Material"), owner);
  // While a target's material follows an expression (mitcad#861): the fx
  // mark as on Appearance….
  submenu->menuAction()->setIcon(bound ? boundIcon(themeIcon(QStringLiteral("material")))
                                       : themeIcon(QStringLiteral("material")));
  if (bound) {
    submenu->menuAction()->setText(tr("Material") + QStringLiteral("\tfx"));
  }
  // More… is there from the start; the materials are read when the
  // submenu opens (the library folders are read then, not on every right
  // click, mitcad#981).
  QAction* more = new QAction(tr("More…"), submenu);
  // A component's More… (mitcad#3365): the Material tool with the bodies
  // it owns picked, read when it is chosen; one of no bodies of its own
  // sets its default as before.
  connect(more, &QAction::triggered, submenu, [this, submenu, bodies, component] {
    runMaterialPick(submenu, [this, bodies, component] {
      if (component.isEmpty()) {
        openMaterial(bodies);
        return;
      }
      const QStringList owned = materialTargetsOf({}, component).uids();
      if (owned.isEmpty()) {
        openMaterial({}, component);
      } else {
        openMaterial(owned);
      }
    });
  });
  submenu->addAction(more);
  // The component's default material, which its unassigned and new bodies
  // and its child components take (mitcad#640), set on purpose
  // (mitcad#3365): the Material tool with the component picked.
  if (!component.isEmpty()) {
    QAction* defaults = new QAction(tr("Default Material…"), submenu);
    connect(defaults, &QAction::triggered, submenu, [this, submenu, component] {
      runMaterialPick(submenu, [this, component] { openMaterial({}, component); });
    });
    submenu->addAction(defaults);
  }
  // Filled once, as it opens, or right after while a job computes the
  // model (mitcad#5273): its reads must not wait inside Qt's opening of the
  // submenu.
  fillMenuWhenShown(submenu, QStringLiteral("Material"), modelReads(m_host),
                    [this, submenu, more, bodies, component, several] {
                      fillMaterialMenu(submenu, more, bodies, component, several);
                    });
  return submenu;
}

void BrowserController::queueMaterialPicks(QMenu* menu) {
  if (menu != nullptr) {
    menu->setProperty(kQueued, true);
  }
}

void BrowserController::runMaterialPick(const QMenu* menu, const std::function<void()>& pick) {
  // A menu deleted as it hides (the selection card's, mitcad#4398): the
  // pick's question runs an event loop of its own, which may delete the
  // menu, its actions and this slot's captures under it. The pick runs
  // from the main loop instead, with copies of what it needs.
  if (menu != nullptr && menu->property(kQueued).toBool()) {
    afterEventWhenReadable(m_host, this, pick);
    return;
  }
  pick();
}

MaterialTargets BrowserController::materialTargetsOf(const QStringList& bodies, const QString& component) {
  QJsonObject query{{QStringLiteral("query"), QStringLiteral("material_targets")}};
  if (!component.isEmpty()) {
    query.insert(QStringLiteral("component"), component);
  } else {
    query.insert(QStringLiteral("bodies"), QJsonArray::fromStringList(bodies));
  }
  try {
    return readMaterialTargets(m_host.model().queryObject(query));
  } catch (const std::exception&) {
    // Not known: as before, no source edits and no question.
    return MaterialTargets();
  }
}

void BrowserController::fillSourceMaterialMenu(QMenu* submenu, const MaterialTargets& targets) {
  // A linked design's materials under the Assembly policy (mitcad#3365):
  // what its source gives, shown checked and not picked here; a change is
  // made in the source, by Edit in Place or Open Linked Design.
  for (QAction* action : submenu->actions()) {
    action->setVisible(false);
  }
  QStringList entries;
  const QStringList given = sourceMaterialNames(targets);
  for (const QString& name : given) {
    QAction* shown = new QAction(menuLabel(name), submenu);
    shown->setCheckable(true);
    shown->setChecked(given.size() == 1);
    shown->setEnabled(false);
    submenu->addAction(shown);
    entries << name;
  }
  // Materials set here that override the source's: the bodies keep them,
  // so the effective material differs from the source's.
  QStringList overriding;
  int overridden = 0;
  for (const MaterialTargetBody& body : targets.bodies) {
    if (body.overridden) {
      ++overridden;
      const QString name = body.material.isEmpty() ? tr("No material") : body.materialName;
      if (!overriding.contains(name)) {
        overriding << name;
      }
    }
  }
  if (overridden > 0) {
    const QString names = overriding.join(QStringLiteral(", "));
    const QString note = overridden == 1 ? tr("Set here instead: %1 (1 body)").arg(names)
                                         : tr("Set here instead: %1 (%2 bodies)").arg(names).arg(overridden);
    QAction* kept = new QAction(menuLabel(note), submenu);
    kept->setEnabled(false);
    submenu->addAction(kept);
    entries << note;
  }
  submenu->addSeparator();
  addSourceActions(submenu, targets.sourceComponent(), entries);
  qDebug().noquote() << QStringLiteral("Context menu Material: from the linked design: %1")
                            .arg(entries.join(QStringLiteral(" | ")));
}

void BrowserController::addSourceActions(QMenu* submenu, const QString& component, QStringList& entries) {
  // The link this design has: a component inside a design linked with its
  // components has none of its own (mitcad#7209).
  const QString owner = linkedSourceOwner(m_snapshot, component);
  QString path;
  for (const DocumentSnapshot::Component& c : std::as_const(m_snapshot.components)) {
    if (c.uid == owner) {
      path = c.link;
    }
  }
  if (m_host.linkWithoutAccess(path)) {
    // A MitCad Cloud file the user cannot read (mitcad#1957): as saved.
    QAction* closed = new QAction(tr("Set in the linked design, which cannot be opened here"), submenu);
    closed->setEnabled(false);
    submenu->addAction(closed);
    entries << closed->text();
  } else {
    QAction* inPlace = new QAction(themeIcon(QStringLiteral("edit")), tr("Edit in Place"), submenu);
    connect(inPlace, &QAction::triggered, submenu, [this, submenu, component] {
      runMaterialPick(submenu, [this, component] {
        if (canChange()) {
          qDebug().noquote() << QStringLiteral("Material sent to the source: Edit in Place of %1").arg(component);
          m_host.editInPlace(component);
        }
      });
    });
    submenu->addAction(inPlace);
    QAction* open = new QAction(themeIcon(QStringLiteral("open")), tr("Open Linked Design"), submenu);
    connect(open, &QAction::triggered, submenu, [this, submenu, component] {
      runMaterialPick(submenu, [this, component] {
        qDebug().noquote() << QStringLiteral("Material sent to the source: Open Linked Design of %1").arg(component);
        m_host.openLinkedDesign(component);
      });
    });
    submenu->addAction(open);
    entries << inPlace->text() << open->text();
  }
}

void BrowserController::addLinkedLeftOut(QMenu* submenu, const QStringList& linked, QStringList& entries) {
  const auto count = static_cast<int>(linked.size());
  const QString note = count == 1
                           ? tr("1 linked component: its material is set in its linked design")
                           : tr("%1 linked components: their materials are set in their linked designs").arg(count);
  QAction* shown = new QAction(menuLabel(note), submenu);
  shown->setEnabled(false);
  submenu->addAction(shown);
  entries << note;
  // One linked component: where its material is changed, as its own
  // Material ▸ offers it; several: each one's own Material ▸.
  if (count == 1) {
    addSourceActions(submenu, linked.first(), entries);
  }
}

void BrowserController::fillMaterialMenu(QMenu* submenu, QAction* more, const QStringList& givenBodies,
                                         const QString& component, const ComponentsMaterial& several) {
  // Several components chosen together (mitcad#4398): the linked ones left
  // out are named after the entries, set in their linked designs.
  if (!several.linked.isEmpty()) {
    QStringList linkedEntries;
    if (givenBodies.isEmpty()) {
      // Only linked ones (or no bodies of the local ones): nothing to
      // pick here.
      for (QAction* action : submenu->actions()) {
        action->setVisible(false);
      }
    } else {
      submenu->addSeparator();
    }
    addLinkedLeftOut(submenu, several.linked, linkedEntries);
    QStringList names;
    for (const QString& uid : several.linked) {
      names << m_snapshot.componentName(uid);
    }
    qDebug().noquote() << QStringLiteral("Context menu Material: linked left out: %1: %2")
                              .arg(names.join(QStringLiteral(", ")), linkedEntries.join(QStringLiteral(" | ")));
    if (givenBodies.isEmpty()) {
      return;
    }
  }
  // What a pick changes (mitcad#3365): a component's own bodies, or the
  // bodies picked; a linked design's go to its source under the Assembly
  // policy.
  const MaterialTargets targets = materialTargetsOf(givenBodies, component);
  if (targets.routesToSource()) {
    fillSourceMaterialMenu(submenu, targets);
    return;
  }
  // A component with bodies of its own stands for them: the check mark is
  // their shared material, a pick assigns them. One without: its default.
  const QStringList bodies = !component.isEmpty() && !targets.bodies.isEmpty() ? targets.uids() : givenBodies;
  const bool onDefault = !component.isEmpty() && targets.bodies.isEmpty();
  const QVector<LibraryItem> items =
      queryLibraryItems(m_host.model(), QStringLiteral("material"), m_host.projectFolder());
  // What each target is made of: a component its own default material, a
  // body the material it is made of (its own, else its component's).
  // The design's materials and the appearances (mitcad#1055): what each
  // offers and their names and swatches.
  QJsonArray designMaterials;
  QJsonArray bodyRows;
  QVector<Appearance> appearances;
  try {
    designMaterials = m_host.model().queryArray(QStringLiteral("materials"));
    appearances = appearancesOf(m_host.model().queryArray(QStringLiteral("appearances")));
    if (!bodies.isEmpty()) {
      bodyRows = m_host.model().queryArray(QStringLiteral("bodies"));
    }
  } catch (const std::exception&) {
    // Without them: no appearance submenus.
  }
  // The design material's default appearance by id.
  const auto defaultLook = [&designMaterials](const QString& id) {
    for (const QJsonValue& value : std::as_const(designMaterials)) {
      if (value.toObject().value(QStringLiteral("id")).toString() == id) {
        return value.toObject().value(QStringLiteral("appearance")).toString();
      }
    }
    return QString();
  };
  QStringList perTarget;
  QStringList perTargetLook; // the appearance each target has (mitcad#1055)
  if (onDefault) {
    QString own;
    QString look;
    for (const LibraryItem& item : items) {
      for (const QJsonValue& uid : item.row.value(QStringLiteral("components")).toArray()) {
        if (uid.toString() == component) {
          own = item.key();
        }
      }
    }
    for (const QJsonValue& value : std::as_const(designMaterials)) {
      const QJsonObject material = value.toObject();
      if (material.value(QStringLiteral("components")).toArray().contains(component)) {
        look = material.value(QStringLiteral("component_appearances")).toObject().value(component).toString();
        if (look.isEmpty()) {
          look = material.value(QStringLiteral("appearance")).toString();
        }
      }
    }
    perTarget << own;
    perTargetLook << look;
  } else {
    for (const QString& body : bodies) {
      QString id;
      try {
        id = m_host.model()
                 .queryObject({{QStringLiteral("query"), QStringLiteral("body_material")},
                               {QStringLiteral("body"), body}})
                 .value(QStringLiteral("id"))
                 .toString();
      } catch (const std::exception&) {
        // Made of nothing known: nothing checked.
      }
      const LibraryItem* found = findDesignCopy(items, id);
      perTarget << (found != nullptr ? found->key() : QString());
      QString look;
      for (const QJsonValue& value : std::as_const(bodyRows)) {
        if (value.toObject().value(QStringLiteral("uid")).toString() == body) {
          look = value.toObject().value(QStringLiteral("appearance")).toString();
        }
      }
      perTargetLook << (look.isEmpty() ? defaultLook(id) : look);
    }
  }
  QVector<MaterialChoice> choices;
  for (const LibraryItem& item : items) {
    MaterialChoice choice;
    choice.key = item.key();
    choice.inDesign = !item.designId().isEmpty() && (!isBuiltIn(item) || usedByDesign(item));
    // MitCad's library (the built-ins and the base library), not hidden by
    // the user: offered by group (mitcad#4924).
    choice.group = item.group;
    choice.grouped = item.place == QStringLiteral("mitcad") && !item.hidden;
    choice.mine = item.place == QStringLiteral("user");
    choices.append(choice);
  }
  const MaterialMenuRows rows = materialMenuRows(choices, perTarget, recentMaterials());
  const QString checked = commonMaterial(perTarget);
  // The appearance all targets share, when they share the material too.
  QString checkedLook = perTargetLook.value(0);
  for (const QString& look : std::as_const(perTargetLook)) {
    if (look != checkedLook) {
      checkedLook.clear();
    }
  }

  QStringList entries;
  // Each entry's action with its material's name: the log's checked entry
  // is read from the actions as shown (mitcad#1149).
  QVector<QPair<QAction*, QString>> entryActions;
  // An entry in `into` before `before` (Material ▸ itself before More…, or
  // a library group's submenu, mitcad#4924, at its end), its name added to
  // `names`; `path` the submenus it stands in, for the log ("Metals ").
  const auto addEntryTo = [this, submenu, &bodies, &component, &several, &entryActions, &checked, &checkedLook,
                           &designMaterials, &appearances](const LibraryItem& item, QMenu* into, QAction* before,
                                                           QStringList& names, const QString& path) {
    // Without a color of its own: a body's default look (the view's role).
    const QIcon icon =
        swatchIcon(item.displayColor.isValid() ? item.displayColor : viewColor(ColorRole::Body, false));
    const QStringList offered = offeredAppearances(item, designMaterials);
    const bool isChecked = item.key() == checked;
    // As the language shows a built-in material (mitcad#1689).
    const QString shown = item.shownName();
    names << shown;
    if (offered.size() >= 2) {
      // Its appearances (mitcad#1055): Material ▸ PLA Basic ▸ Black, the
      // targets' checked; filled and logged when it opens.
      auto* looks = new QMenu(menuLabel(shown), submenu);
      looks->menuAction()->setIcon(icon);
      looks->menuAction()->setIconVisibleInMenu(true);
      // The targets' material is checked as a plain entry is
      // (mitcad#1149), with its appearance checked inside.
      if (isChecked) {
        looks->menuAction()->setCheckable(true);
        looks->menuAction()->setChecked(true);
      }
      entryActions.append({looks->menuAction(), shown});
      const QString checkedHere = isChecked ? checkedLook : QString();
      // A library's item names and colours the appearances it carries,
      // which the design may not have yet (mitcad#1067).
      QVector<Appearance> known = appearances;
      known += appearancesOf(item.row.value(QStringLiteral("carried_appearances")).toArray());
      connect(looks, &QMenu::aboutToShow, looks,
              [this, submenu, looks, item, offered, checkedHere, bodies, component, several, known, path] {
                if (!looks->actions().isEmpty()) {
                  return;
                }
                QStringList names;
                QString checkedLookName;
                for (const QString& id : offered) {
                  const Appearance* found = mitcad::findAppearance(known, id);
                  const QString name = found != nullptr ? found->name : id;
                  auto* pick = new QAction(
                      swatchIcon(found != nullptr ? found->displayColor : viewColor(ColorRole::Body, false)),
                      menuLabel(name), looks);
                  pick->setIconVisibleInMenu(true);
                  if (id == checkedHere) {
                    pick->setCheckable(true);
                    pick->setChecked(true);
                    checkedLookName = name;
                  }
                  connect(pick, &QAction::triggered, looks, [this, submenu, item, bodies, component, id, several] {
                    runMaterialPick(submenu, [this, item, bodies, component, id, several] {
                      assignMaterialFromMenu(item, bodies, component, id, several);
                    });
                  });
                  looks->addAction(pick);
                  names << name;
                }
                const QString logged = path + item.shownName();
                qDebug().noquote() << QStringLiteral("Context menu Material %1: %2")
                                          .arg(logged, names.join(QStringLiteral(" | ")));
                qDebug().noquote() << QStringLiteral("Context menu Material %1 checked: %2")
                                          .arg(logged, checkedLookName.isEmpty() ? QStringLiteral("none")
                                                                                 : checkedLookName);
              });
      into->insertMenu(before, looks);
      return;
    }
    QAction* action = new QAction(icon, menuLabel(shown), submenu);
    // The swatch is the material's look, shown in every style (also where
    // menus hide icons by default).
    action->setIconVisibleInMenu(true);
    if (isChecked) {
      action->setCheckable(true);
      action->setChecked(true);
    }
    entryActions.append({action, shown});
    connect(action, &QAction::triggered, submenu,
            [this, submenu, item, bodies, component, several] {
              runMaterialPick(submenu, [this, item, bodies, component, several] {
                assignMaterialFromMenu(item, bodies, component, QString(), several);
              });
            });
    into->insertAction(before, action);
  };
  const auto addEntry = [&addEntryTo, submenu, more, &entries](const LibraryItem& item) {
    addEntryTo(item, submenu, more, entries, QString());
  };
  for (const int index : rows.design) {
    addEntry(items[index]);
  }
  if (!rows.recent.isEmpty()) {
    if (!entries.isEmpty()) {
      submenu->insertSeparator(more);
    }
    for (const int index : rows.recent) {
      addEntry(items[index]);
    }
  }
  // A submenu of each group's materials in `into`, before `before`, the
  // groups' titles added to `names`.
  const auto addGroups = [&addEntryTo, &items, submenu](const QVector<MaterialGroupRows>& groups, QMenu* into,
                                                        QAction* before, QStringList& names, const QString& path) {
    for (const MaterialGroupRows& group : groups) {
      const QString title = materialGroupTitle(group.group);
      auto* groupMenu = new QMenu(menuLabel(title), submenu);
      QStringList materials;
      for (const int index : group.items) {
        addEntryTo(items[index], groupMenu, nullptr, materials, path + title + QLatin1Char(' '));
      }
      into->insertMenu(before, groupMenu);
      names << title;
      qDebug().noquote() << QStringLiteral("Context menu Material %1: %2")
                                .arg(path + title, materials.join(QStringLiteral(" | ")));
    }
  };
  // My library's materials (mitcad#8222), all of them, by group as MitCad's
  // below: My Library ▸ Metals ▸ Shop Brass.
  const QVector<MaterialGroupRows> mine = myLibraryGroups(choices, materialGroups());
  if (!mine.isEmpty()) {
    if (!entries.isEmpty()) {
      submenu->insertSeparator(more);
    }
    const QString title = tr("My Library");
    auto* library = new QMenu(menuLabel(title), submenu);
    QStringList names;
    addGroups(mine, library, nullptr, names, title + QLatin1Char(' '));
    submenu->insertMenu(more, library);
    entries << title;
    qDebug().noquote() << QStringLiteral("Context menu Material %1: %2")
                              .arg(title, names.join(QStringLiteral(" | ")));
  }
  // MitCad's library materials by group (mitcad#4924): Metals ▸, General
  // Plastics ▸, ... as the Materials window groups them, those the design
  // has left out, so that a first material is picked without the Material
  // tool. A material of two or more appearances keeps its submenu of them.
  const QVector<MaterialGroupRows> groups = materialLibraryGroups(choices, rows, materialGroups());
  if (!groups.isEmpty()) {
    if (!entries.isEmpty()) {
      submenu->insertSeparator(more);
    }
    addGroups(groups, submenu, more, entries, QString());
  }
  if (!entries.isEmpty()) {
    submenu->insertSeparator(more);
  }
  entries << more->text();
  // A component's Default Material…, after More… (mitcad#3365).
  if (!component.isEmpty()) {
    entries << tr("Default Material…");
  }
  // A material of two or more appearances is a submenu of its own
  // (mitcad#1055), logged as "Context menu Material <name>: ..." when it
  // opens.
  qDebug().noquote() << QStringLiteral("Context menu Material: %1").arg(entries.join(QStringLiteral(" | ")));
  // The entry the menu shows checked, a plain one or a material's submenu
  // (mitcad#1149).
  QString checkedName;
  for (const auto& [action, name] : std::as_const(entryActions)) {
    if (action->isCheckable() && action->isChecked()) {
      checkedName = name;
    }
  }
  qDebug().noquote() << QStringLiteral("Context menu Material checked: %1")
                            .arg(checkedName.isEmpty() ? QStringLiteral("none") : checkedName);
  if (!rows.recent.isEmpty()) {
    QStringList recent;
    for (const int index : rows.recent) {
      recent << items[index].shownName();
    }
    qDebug().noquote() << QStringLiteral("Context menu Material recent: %1").arg(recent.join(QStringLiteral(" | ")));
  }
}

void BrowserController::assignMaterialFromMenu(const LibraryItem& item, const QStringList& givenBodies,
                                               const QString& component, const QString& appearance,
                                               const ComponentsMaterial& several) {
  if ((givenBodies.isEmpty() && component.isEmpty()) || !canChange()) {
    return;
  }
  QStringList bodies = givenBodies;
  const QString project = m_host.projectFolder();
  // "PLA Basic" or "PLA Basic, Black" (mitcad#1055).
  QString picked = item.name;
  if (!appearance.isEmpty()) {
    QString lookName = appearance;
    try {
      QVector<Appearance> known = appearancesOf(m_host.model().queryArray(QStringLiteral("appearances")));
      known += appearancesOf(item.row.value(QStringLiteral("carried_appearances")).toArray());
      if (const Appearance* found = mitcad::findAppearance(known, appearance)) {
        lookName = found->name;
      }
    } catch (const std::exception&) {
      // Named by its id.
    }
    picked += QStringLiteral(", ") + lookName;
  }
  // A component with bodies of its own (mitcad#3365): the pick assigns
  // them, each once however often the component is placed, hidden ones
  // too, not its child components'. Mixed materials or a binding: the
  // user sees what is there and what the pick replaces, and assigns all,
  // chooses the bodies in the Material tool, or cancels, before anything
  // is written.
  // Several components chosen together (mitcad#4398): their bodies, the
  // linked ones' left out by the menu, asked about once for all of them.
  const bool severalPick = component.isEmpty() && !several.components.isEmpty();
  const MaterialTargets targets = !component.isEmpty() ? materialTargetsOf({}, component)
                                  : severalPick        ? materialTargetsOf(bodies, {})
                                                       : MaterialTargets();
  if (targets.routesToSource()) {
    return; // the menu sends such a change to the source
  }
  // The question before a pick that replaces mixed materials or a
  // binding: Assign to All, Choose Bodies… (the Material tool with every
  // body picked and the material chosen: the user takes bodies out and
  // confirms, or cancels) or Cancel. False: nothing more to do here.
  const auto askedToAssign = [this, &item, &targets](const QString& who, const QString& question,
                                                     const QString& details) {
    qDebug().noquote() << QStringLiteral("Material for %1 asks: %2")
                              .arg(who, currentMaterialLines(targets).join(QStringLiteral(", ")));
    QMessageBox box(QMessageBox::Question, tr("Material"), question, QMessageBox::Cancel, m_window);
    box.setInformativeText(details);
    QPushButton* all = box.addButton(tr("Assign to &All"), QMessageBox::AcceptRole);
    QPushButton* choose = box.addButton(tr("&Choose Bodies…"), QMessageBox::ActionRole);
    box.setDefaultButton(all);
    prepareModal(&box);
    execDialog(&box);
    if (box.clickedButton() == choose) {
      presetMaterialToolChoice(item.key());
      qDebug().noquote() << QStringLiteral("Material for %1: choose bodies").arg(who);
      openMaterial(targets.uids());
      return false;
    }
    if (box.clickedButton() != all) {
      qDebug().noquote() << QStringLiteral("Material for %1 cancelled").arg(who);
      return false;
    }
    return true;
  };
  if (severalPick) {
    if (targets.valid) {
      bodies = targets.uids();
    }
    if (bodies.isEmpty()) {
      return;
    }
    if (targets.asksFirst()) {
      QHash<QString, QString> names;
      for (const MaterialTargetBody& body : targets.bodies) {
        names.insert(body.component, m_snapshot.componentName(body.component));
      }
      const bool one = several.components.size() == 1;
      const QString who = one ? QStringLiteral("component %1").arg(m_snapshot.componentName(several.components.first()))
                              : QStringLiteral("%1 components").arg(several.components.size());
      const QString details = targetBodiesLine(targets, names) + QLatin1Char('\n') +
                              askAssignDetails(targets, item.designId(), item.shownName());
      if (!askedToAssign(who, one ? askAssignText(targets) : askAssignTextForComponents(targets), details)) {
        return;
      }
    }
  } else if (!component.isEmpty() && !targets.bodies.isEmpty()) {
    bodies = targets.uids();
    if (targets.asksFirst() &&
        !askedToAssign(QStringLiteral("component %1").arg(m_snapshot.componentName(component)),
                       askAssignText(targets), askAssignDetails(targets, item.designId(), item.shownName()))) {
      return;
    }
  } else if (!component.isEmpty()) {
    // The component's default material, as Assign gives it (a library's
    // item copied in by the same undo step), with the appearance picked.
    QJsonObject command{{QStringLiteral("cmd"), QStringLiteral("set_component_material")},
                        {QStringLiteral("component"), component}};
    nameItem(command, item, project, QStringLiteral("material"));
    if (!appearance.isEmpty()) {
      command.insert(QStringLiteral("appearance_id"), appearance);
    }
    if (m_host.runModelCommand(command)) {
      m_host.commandInputsChanged();
      rememberRecentMaterial(item.place, item.key());
      qDebug().noquote() << QStringLiteral("Material assigned from menu: %1 to component %2")
                                .arg(picked, m_snapshot.componentName(component));
    }
    return;
  }
  if (!appearance.isEmpty()) {
    // The material and the appearance picked: no question about an
    // appearance set by hand, the user chose this one.
    QJsonObject named;
    nameItem(named, item, project, QStringLiteral("material"));
    const QJsonArray commands = materialLookCommands(bodies, named, appearance);
    const bool done = commands.size() == 1 ? m_host.runModelCommand(commands.first().toObject())
                                           : m_host.runModelCommands(commands, tr("Material"));
    if (!done) {
      qDebug().noquote() << QStringLiteral("Material from menu refused: %1").arg(logname::text(m_host.lastError()));
      return;
    }
    m_host.commandInputsChanged();
    rememberRecentMaterial(item.place, item.key());
    qDebug().noquote() << QStringLiteral("Material assigned from menu: %1 to %2 bodies").arg(picked).arg(bodies.size());
    return;
  }
  QJsonArray bodyRows;
  QJsonArray designMaterials;
  try {
    bodyRows = m_host.model().queryArray(QStringLiteral("bodies"));
    designMaterials = m_host.model().queryArray(QStringLiteral("materials"));
  } catch (const std::exception&) {
    // No appearance set by hand is known: none is asked about.
  }
  const QStringList offered = materialAppearances(designFields(item, designMaterials, QJsonObject()));
  const BodyMaterialCommands assignment = bodyMaterialCommands(m_window, &item, offered, bodyRows, bodies, project);
  if (assignment.cancelled || assignment.commands.isEmpty()) {
    return;
  }
  const QJsonArray& commands = assignment.commands;
  // One undo step, named as Assign's: Set Material of Body1, or Material.
  const bool done = commands.size() == 1 ? m_host.runModelCommand(commands.first().toObject())
                                         : m_host.runModelCommands(commands, tr("Material"));
  if (!done) {
    qDebug().noquote() << QStringLiteral("Material from menu refused: %1").arg(logname::text(m_host.lastError()));
    return;
  }
  m_host.commandInputsChanged();
  rememberRecentMaterial(item.place, item.key());
  qDebug().noquote() << QStringLiteral("Material assigned from menu: %1 to %2 bodies").arg(item.name).arg(bodies.size());
}

} // namespace mitcad
