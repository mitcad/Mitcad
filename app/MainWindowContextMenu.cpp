// SPDX-License-Identifier: MIT
// The view's context menu outside sketches and commands (mitcad#494;
// app/COMMANDS.md, "The view's context menu"): the commands that fit the
// selection in submenus by kind (Solid, BUILD, Construct), in each first
// those the selection alone completes and the others under More; Delete
// for whole things (a BUILD member, its spacing set, a body, a component,
// the feature that made a face) and Hide (mitcad#347).
#include "MainWindow.hpp"

#include <algorithm>
#include <exception>
#include <functional>
#include <memory>
#include <optional>
#include <utility>
#include <vector>

#include <QAction>
#include <QJsonArray>
#include <QJsonObject>
#include <QJsonValue>
#include <QMenu>
#include <QPair>
#include <QtLogging>

#include "browser/Bindings.hpp"
#include "browser/BrowserController.hpp"
#include "browser/ConvertToFeatures.hpp"
#include "browser/DependenciesDialog.hpp"
#include "browser/SelectionSets.hpp"
#include "build/BuildModel.hpp"
#include "commands/HoleChoices.hpp"
#include "files/LinkedSource.hpp"
#include "framework/CommandRegistry.hpp"
#include "framework/Icons.hpp"
#include "framework/KindSubmenu.hpp"
#include "framework/MenuSort.hpp"
#include "framework/Ribbon.hpp"
#include "framework/Unfinished.hpp"
#include "framework/CommandLayout.hpp"
#include "mitcad/geometry/import.hpp"
#include "mitcad/geometry/shape.hpp"
#include "sketch/Sketch3dController.hpp"
#include "sketch/SketchSurface.hpp"
// A sketch's origin chosen on its plane (mitcad#3204).
#include "sketch/SketchOrigin.hpp"
// A lone line's or dimension's menu (mitcad#5781).
#include "mcp/LogNames.hpp"
#include "sketch/SketchController.hpp"
#include "sketch/SketchModel.hpp"

namespace mitcad {
namespace {

// The submenus, in the menu's order; Inspect's commands (Measure) are
// entries of the menu itself. The Make tab's (mitcad#1049: Send to Slicer,
// Print Analysis, the annotations) a submenu of their own.
enum class Kind { Solid, Build, Construct, Inspect, Make };

Kind kindOf(const CommandDef& def) {
  // By its home in the default layout (mitcad#1951): what kind of command
  // it is does not change when the user moves it.
  const LayoutPlace home = defaultHome(def.id);
  if (home.tab == QStringLiteral("BUILD")) {
    return Kind::Build;
  }
  if (Ribbon::workspaceOfTab(home.tab) == QLatin1String("MAKE")) { // 3D Print, Laser, Saw, CNC
    return Kind::Make;
  }
  if (home.group == QStringLiteral("CONSTRUCT")) {
    return Kind::Construct;
  }
  if (home.group == QStringLiteral("INSPECT")) {
    return Kind::Inspect;
  }
  return Kind::Solid;
}

bool onBody(const SelectionItem& item) {
  return item.kind == SelectKind::Face || item.kind == SelectKind::Edge || item.kind == SelectKind::Vertex ||
         item.kind == SelectKind::Body;
}

// What Property Sets shows for a picked item (mitcad#496): a body (also of
// a face, edge or vertex) with its occurrence, or a component with its
// occurrence; nothing for other items.
PropertyTarget propertyTarget(const SelectionItem& item) {
  if (onBody(item)) {
    return {item.owner, item.occurrence, QString()};
  }
  if (item.kind == SelectKind::Component) {
    return {QString(), item.occurrence, item.occurrence.isEmpty() ? item.owner : QString()};
  }
  return {};
}

// A plane to sketch on: a datum plane or a planar face.
bool isSketchPlane(const SelectionItem& item) {
  return item.kind == SelectKind::Plane ||
         (item.kind == SelectKind::Face && item.geometry == QStringLiteral("plane"));
}

// What the menu's Look At looks at for an item (mitcad#1212): a datum
// plane, a planar face, a sketch or its profile, or the sketch of a
// sketch curve or point; nothing for any other face, an edge or the rest.
std::optional<SelectionItem> lookAtTarget(const SelectionItem& item) {
  if (isSketchPlane(item) || item.kind == SelectKind::Sketch || item.kind == SelectKind::Profile) {
    return item;
  }
  if (item.kind == SelectKind::SketchCurve || item.kind == SelectKind::SketchPoint) {
    SelectionItem sketch = item;
    sketch.kind = SelectKind::Sketch;
    sketch.name.clear();
    sketch.geometry.clear();
    sketch.at.reset();
    return sketch;
  }
  return std::nullopt;
}

// A submenu whose entries are logged as "Context menu <title>: A | B".
class Submenu {
public:
  Submenu(const QString& title, QMenu* parent) : m_menu(new QMenu(title, parent)) {}
  QMenu* menu() const { return m_menu; }
  bool isEmpty() const { return m_entries.isEmpty(); }
  void add(QAction* action) {
    m_menu->addAction(action);
    m_entries << action->text().remove(QLatin1Char('&'));
  }
  void addCall(const QString& text, std::function<void()> call) {
    QAction* action = m_menu->addAction(text);
    QObject::connect(action, &QAction::triggered, m_menu, std::move(call));
    m_entries << text;
  }
  void log(const QString& name) const {
    qDebug().noquote() << QStringLiteral("Context menu %1: %2").arg(name, m_entries.join(QStringLiteral(" | ")));
  }

private:
  QMenu* m_menu;
  QStringList m_entries;
};

} // namespace

QString MainWindow::editableFeatureOf(const SelectionItem& item, QString* name) const {
  const QString feature = item.creatingFeature();
  if (feature.isEmpty()) {
    return QString();
  }
  // A Form opens in Edit Form, which edits no definition (mitcad#1757).
  const DocumentSnapshot::Feature* made = m_snapshot.feature(feature);
  if (made != nullptr && made->type == QStringLiteral("form")) {
    if (name != nullptr) {
      *name = made->name;
    }
    return feature;
  }
  return editorOf(feature, name) != nullptr ? feature : QString();
}

bool MainWindow::isPrintBedFace(const SelectionItem& face, const QStringList& bedFaces,
                                const std::shared_ptr<geometry::Shape>& shape) {
  if (bedFaces.contains(face.name)) {
    return true;
  }
  if (!shape) {
    return false;
  }
  const std::vector<int> picked = shape->find_faces(face.name.toStdString());
  for (const QString& name : bedFaces) {
    for (const int index : shape->find_faces(name.toStdString())) {
      if (std::find(picked.begin(), picked.end(), index) != picked.end()) {
        return true;
      }
    }
  }
  return false;
}

void MainWindow::addSimulationResultEntries(QMenu& menu, QStringList& entries) {
  if (m_mode != Mode::Idle || m_session || (m_simulationShown.empty() && !simulateWorkspaceShown())) {
    return;
  }
  // The commands themselves, so that their names and check marks are the
  // same here as in the RESULTS group (mitcad#8158).
  bool first = true;
  for (const char* id : {"simulate.hide_results", "simulate.mesh_edges", "simulate.supports_loads"}) {
    QAction* action = m_registry->action(QString::fromLatin1(id));
    if (action == nullptr || !action->isEnabled()) {
      continue;
    }
    if (first) {
      menu.addSeparator();
      first = false;
    }
    menu.addAction(action);
    const QString name = action->text().remove(QLatin1Char('&'));
    entries << name;
    if (action->isChecked()) {
      qDebug().noquote() << "Context menu checked:" << name;
    }
  }
}

std::shared_ptr<void> MainWindow::shareReads(const QString& what) {
  if (m_queryMemo != nullptr) {
    return nullptr; // a caller's answers are used as they are
  }
  struct Shared {
    MainWindow* window = nullptr;
    QString what;
    QHash<QString, QJsonValue> answers;
    ReadCount count;
    QElapsedTimer clock;
    ~Shared() {
      window->m_queryMemo = nullptr;
      window->m_readCount = nullptr;
      // What the same questions cost when each reads the model, and how often
      // the whole tree of occurrences was wanted (mitcad#8052): a step that
      // walks it for each ancestor again shows here, not in the queries.
      const QString tree = QStringLiteral("{\"query\":\"components\"}");
      int asked = 0;
      double anew = 0.0;
      for (auto it = count.asked.cbegin(); it != count.asked.cend(); ++it) {
        asked += it.value();
        anew += it.value() * (static_cast<double>(count.nanoseconds.value(it.key())) / 1e6);
      }
      qDebug().noquote() << QStringLiteral("Model reads of the %1: %2 in %3 ms; asked %4 times, %5 ms with each read "
                                           "anew; components %6 times, %7 ms each")
                                .arg(what)
                                .arg(answers.size())
                                .arg(clock.elapsed())
                                .arg(asked)
                                .arg(anew, 0, 'f', 1)
                                .arg(count.asked.value(tree))
                                .arg(static_cast<double>(count.nanoseconds.value(tree)) / 1e6, 0, 'f', 2);
    }
  };
  const auto shared = std::make_shared<Shared>();
  shared->window = this;
  shared->what = what;
  shared->clock.start();
  m_queryMemo = &shared->answers;
  m_readCount = &shared->count;
  return shared;
}

void MainWindow::fillModelContextMenu(QMenu& menu, QStringList& entries, const SelectionItem& picked) {
  const auto add = [&menu, &entries](QAction* action) {
    if (menu.actions().contains(action)) {
      return; // offered already
    }
    menu.addAction(action);
    entries << action->text().remove(QLatin1Char('&'));
  };
  const auto addCall = [&menu, &add](const QString& icon, const QString& text, std::function<void()> call) {
    QAction* action = new QAction(themeIcon(icon), text, &menu);
    connect(action, &QAction::triggered, &menu, std::move(call));
    add(action);
  };
  // The system's key of the entry added last beside it (mitcad#6585); the
  // window takes the key itself (clipboardKey). Logged as "Context menu
  // keys: Copy Ctrl+C", for the UI tests.
  const auto keyOfLast = [&menu](QKeySequence::StandardKey key) {
    QAction* action = menu.actions().constLast();
    action->setShortcut(QKeySequence(key));
    action->setShortcutContext(Qt::WidgetShortcut);
    action->setShortcutVisibleInContextMenu(true);
    qDebug().noquote() << QStringLiteral("Context menu keys: %1 %2")
                              .arg(action->text(), action->shortcut().toString(QKeySequence::PortableText));
  };
  const auto addSubmenu = [&menu, &entries](const Submenu& submenu) {
    menu.addMenu(submenu.menu());
    entries << submenu.menu()->title();
  };

  if (const CommandDef* last = m_registry->find(m_lastCommand); last && isAvailable(*last)) {
    const QString id = last->id;
    addCall(last->icon, tr("Repeat %1").arg(last->name), [this, id] { repeatCommand(id); });
    // First also in a sorted menu (mitcad#3260).
    pinMenuEntry(menu.actions().constLast());
    menu.addSeparator();
  }
  // Isolate and Unisolate (mitcad#3097, GitHub mitcad/Mitcad#965): the
  // commands view.isolate and view.unisolate with their own labels and
  // icons, run on the menu's selection (BrowserController::isolateItems,
  // unisolate); Isolate when the selection has a body or an occurrence to
  // isolate (the body of a face, edge or vertex, in the occurrence picked),
  // Unisolate while something is isolated, also over empty space.
  // Isolate Component (mitcad#3400) right after Isolate: the occurrence the
  // picked faces, edges, vertices or bodies lie in, as its Browser row's
  // Isolate (BrowserController::componentIsolationTarget, its full path),
  // offered when they all lie in one placed occurrence; not for the root's
  // geometry.
  // Their tooltips (mitcad#3603, GitHub mitcad/Mitcad#1212) tell the two
  // apart before either runs: on body geometry alone Isolate keeps the
  // selected bodies and Isolate Component the picked placement; beside a
  // component or other items Isolate's own description. Shown in the
  // sorted copy too (it shares the actions and copies the menu's tooltip
  // visibility); "Context menu tip Isolate: …" logged as an entry becomes
  // the active one.
  const auto withTip = [&menu](const QString& tip) {
    QAction* action = menu.actions().constLast();
    action->setToolTip(tip);
    menu.setToolTipsVisible(true);
    const QString label = action->text();
    connect(action, &QAction::hovered, &menu, [label, tip] {
      qDebug().noquote() << QStringLiteral("Context menu tip %1: %2").arg(label, tip);
    });
  };
  const auto addIsolation = [this, &addCall, &withTip](const Selection& items) {
    if (m_controller == nullptr) {
      return;
    }
    if (const CommandDef* def = m_registry->find(QStringLiteral("view.isolate"));
        def != nullptr && !items.isEmpty() && m_controller->offersIsolate(items)) {
      addCall(def->icon, def->name, [this, items] { m_controller->isolateItems(items); });
      withTip(std::all_of(items.begin(), items.end(), onBody) ? tr("Shows only the selected bodies") : def->tooltip);
      if (const SelectionItem component = m_controller->componentIsolationTarget(items); component.isValid()) {
        addCall(def->icon, tr("Isolate Component"),
                [this, component] { m_controller->isolateItems(Selection{component}); });
        withTip(tr("Shows the picked component placement, including its visible bodies and nested components"));
      }
    }
    if (const CommandDef* def = m_registry->find(QStringLiteral("view.unisolate"));
        def != nullptr && !m_isolation.isEmpty()) {
      addCall(def->icon, def->name, [this] { m_controller->unisolate(); });
    }
  };
  if (m_selection.isEmpty()) {
    addIsolation(Selection());
    // Paste (mitcad#4094) over empty space: what was copied, bodies of this
    // design or another, into the active component, as its Browser row's
    // Paste.
    if (m_controller != nullptr && !windowReadOnly() && m_controller->offersPaste()) {
      addCall(QStringLiteral("paste"), tr("Paste"), [this] { m_controller->pasteHere(); });
      keyOfLast(QKeySequence::Paste);
    }
    add(m_registry->action(QStringLiteral("edit.undo")));
    return;
  }
  const Selection selection = m_selection;
  const SelectionItem& first = selection.first();

  // The BUILD parts the items belong to: the BUILD submenu is only theirs.
  QVector<build::BuildPart> parts;
  bool allParts = true;
  build::PartFinder finder(model());
  for (const SelectionItem& item : selection) {
    const std::optional<build::BuildPart> part = onBody(item) ? finder.partOf(item) : std::nullopt;
    allParts = allParts && part.has_value();
    if (part && std::none_of(parts.begin(), parts.end(),
                             [&part](const build::BuildPart& other) { return other.component == part->component; })) {
      parts.append(*part);
    }
  }
  const bool surfaces = std::all_of(selection.begin(), selection.end(), [this](const SelectionItem& item) {
    const std::shared_ptr<geometry::Shape> shape = onBody(item) ? bodyShape(item.owner) : nullptr;
    return shape && geometry::body_kind(shape->occt()) == geometry::BodyKind::Sheet;
  });

  // The feature commands whose first selection input takes everything
  // selected, by kind, in the registry's (the ribbon's) order.
  QVector<QPair<const CommandDef*, bool>> fitting[5];
  // Those the menu offers at its top level (mitcad#735: Move/Copy).
  QVector<const CommandDef*> atTop;
  for (const auto& def : m_registry->commands()) {
    // Hidden in the UI (mitcad#4451): never offered.
    if (def->hiddenInUi) {
      continue;
    }
    if (def->kind == CommandDef::Kind::Feature && def->offeredAtTop && isAvailable(*def) &&
        def->offeredAtTop(selection)) {
      atTop.append(def.get());
      continue;
    }
    // An action that says which items it takes (Flatten Board and Bend
    // Again on a bent board): the selection alone completes it.
    if (def->kind == CommandDef::Kind::Action && def->offeredFor) {
      if (isAvailable(*def) && def->offeredFor(selection)) {
        fitting[static_cast<int>(kindOf(*def))].append({def.get(), true});
      }
      continue;
    }
    const InputDef* input = def->primarySelection();
    // Taken by the first selection input, or spread over the inputs
    // (mitcad#2111: a face with a point).
    const bool fits = input != nullptr &&
                       (std::all_of(selection.begin(), selection.end(),
                                    [input](const SelectionItem& s) { return input->takes(s); }) ||
                        (def->takesSpread && def->takesSpread(selection)));
    if (def->kind != CommandDef::Kind::Feature || !fits || !isAvailable(*def) ||
        (def->surfaceBodiesOnly && !surfaces) || (def->offeredFor && !def->offeredFor(selection))) {
      continue;
    }
    const Kind kind = kindOf(*def);
    if (kind == Kind::Build && !allParts) {
      continue;
    }
    fitting[static_cast<int>(kind)].append(
        {def.get(), def->completedBy(selection, defaultHome(def->id).group == QStringLiteral("CREATE"))});
  }
  // `key` names the submenu in the log, "Context menu Solid: A | More" and
  // "Context menu Solid More: B | C"; one command alone is an entry of the
  // menu itself (mitcad#7264).
  const auto addKind = [this, &menu, &entries, &fitting](Kind kind, const QString& title, const QString& key) {
    QList<QAction*> first;
    QList<QAction*> further;
    for (const QPair<const CommandDef*, bool>& command : fitting[static_cast<int>(kind)]) {
      (command.second ? first : further) << m_registry->action(command.first->id);
    }
    const QString entry = addKindSubmenu(menu, title, key, tr("More"), first, further);
    if (!entry.isEmpty()) {
      entries << entry;
    }
  };
  addKind(Kind::Solid, tr("Solid"), QStringLiteral("Solid"));
  addKind(Kind::Build, tr("Build"), QStringLiteral("Build"));
  addKind(Kind::Construct, tr("Construct"), QStringLiteral("Construct"));
  addKind(Kind::Make, tr("Make"), QStringLiteral("Make"));
  menu.addSeparator();
  // A placed BUILD part to its library design's own features (mitcad#1815).
  if (parts.size() == 1 && allParts) {
    const QString component = parts.first().component;
    const QString name = parts.first().name;
    addCall(QStringLiteral("convert-mesh"), convertToFeaturesText(),
            [this, component, name] { convertToFeatures(*this, this, component, name); });
  }

  // Also on a cylindrical or conical face, in its developed coordinates
  // (mitcad#1768).
  if (selection.size() == 1 && (isSketchPlane(first) || mitcad::sketch::isDevelopedFace(first))) {
    add(m_registry->action(QStringLiteral("sketch.create")));
    // Its origin at a planar face's center (mitcad#3204).
    if (first.kind == SelectKind::Face && isSketchPlane(first)) {
      add(m_registry->action(QStringLiteral("sketch.create_at_face_center")));
    }
  }
  // A plane or planar face with a point beside it: the sketch's origin
  // there (mitcad#3204, MainWindow::startSketch).
  if (mitcad::sketch::supportAndOrigin(selection, isSketchPlane)) {
    add(m_registry->action(QStringLiteral("sketch.create")));
  }
  const QString feature = first.creatingFeature();
  QString name;
  // A Form opens in Edit Form, which edits no definition (mitcad#1757); a
  // double-click on the item opens the same edit (mitcad#4143,
  // featureDoubleClicked).
  if (selection.size() == 1 && !editableFeatureOf(first, &name).isEmpty()) {
    addCall(QStringLiteral("edit"), tr("Edit %1").arg(name), [this, feature] { editFeature(feature); });
  }
  // The sketch of the feature that made a face or a body (mitcad#5089), as
  // Shift+double-click opens it: Edit Sketch, or with several sketches a
  // submenu Edit Sketch of their names. A sketch's own items keep their
  // Edit Sketch below (sketchesOfItem offers nothing for them).
  if (selection.size() == 1) {
    const QStringList sketches = sketchesOfItem(first);
    if (sketches.size() == 1) {
      const QString sketch = sketches.front();
      addCall(QStringLiteral("sketch"), tr("Edit Sketch"), [this, sketch] { editFeature(sketch); });
    } else if (sketches.size() > 1) {
      Submenu submenu(tr("Edit Sketch"), &menu);
      submenu.menu()->setIcon(themeIcon(QStringLiteral("sketch")));
      for (const QString& sketch : sketches) {
        submenu.addCall(sketchNameOf(sketch), [this, sketch] { editFeature(sketch); });
      }
      addSubmenu(submenu);
      submenu.log(QStringLiteral("Edit Sketch"));
    }
  }
  // A hole placed by a sketch's points (mitcad#4777): that sketch, whose
  // points move, add and take away its holes.
  if (const DocumentSnapshot::Feature* made = m_snapshot.feature(feature);
      selection.size() == 1 && made != nullptr && made->type == QStringLiteral("hole")) {
    QString positions;
    try {
      positions = cmd::holePositionsSketch(
          queryObject({{QStringLiteral("query"), QStringLiteral("feature")}, {QStringLiteral("uid"), feature}})
              .value(QStringLiteral("def"))
              .toObject());
    } catch (const std::exception&) {
      positions.clear();
    }
    if (!positions.isEmpty()) {
      addCall(QStringLiteral("sketch"), tr("Edit Hole Positions"), [this, positions] { editSketch(positions); });
    }
  }
  // An imported Form body's kept cage as an editable Form (mitcad#1757).
  if (selection.size() == 1 && first.occurrence.isEmpty() &&
      (first.kind == SelectKind::Face || first.kind == SelectKind::Body) && hasKeptCage(first.owner)) {
    const QString body = first.owner;
    addCall(QStringLiteral("form"), tr("Open Cage as Form"), [this, body] { openKeptCage(body); });
  }
  // Move/Copy for bodies and components (mitcad#735), started with the
  // selection as its own action is.
  for (const CommandDef* command : atTop) {
    add(m_registry->action(command->id));
  }
  const QString sketch = sketchOf(first);
  if (selection.size() == 1 && !sketch.isEmpty()) {
    addCall(QStringLiteral("sketch"), tr("Edit Sketch"), [this, sketch] { editSketch(sketch); });
    // Another plane or face, an offset and a rotation on it (mitcad#787).
    addCall(QStringLiteral("offset-plane"), tr("Redefine Sketch Plane"), [this, sketch] {
      startCommand(QStringLiteral("sketch.redefine_plane"),
                   {SelectionItem{SelectKind::Sketch, sketch, QString(), QString()}}, nullptr);
    });
    addCall(QStringLiteral("export"), tr("Export DXF…"), [this, sketch] { exportSketch(sketch); });
  }
  // A planar face's outline for cutting (mitcad#1049): the Make tab's
  // Export Face as DXF…, here too, its panel opening with the face for its
  // Outline (mitcad#5281); a cylindrical or conical face's laid flat at its
  // own size (mitcad#4131), an oblique cone's too (mitcad#4205): the faces
  // the command's Face input takes.
  if (selection.size() == 1 && exportsAsDxf(first)) {
    add(m_registry->action(QStringLiteral("make.export_face_dxf")));
  }
  // Look At the right-clicked plane, planar face (also of an occurrence, a
  // linked or an imported model) or sketch, the menu's target, near Measure
  // (mitcad#1212); or the one item selected when the click was on none.
  if (const std::optional<SelectionItem> target = lookAtTarget(picked.isValid() ? picked : first);
      target && (picked.isValid() || selection.size() == 1)) {
    const SelectionItem item = *target;
    addCall(QStringLiteral("look-at"), tr("Look At"), [this, item] { lookAt(item); });
  }
  // INSPECT's commands that take the selection (mitcad#5601): Measure and
  // Add Comment, those a person reaches for most, are entries of the menu
  // itself; the analyses (Draft Analysis, Zebra, Check Geometry, …) go into
  // Inspect ▸, in the registry's order, so that the menu on a body fits in
  // one column on a 1080 px screen (docs/ui-conventions.md, "Context
  // menus"). One analysis alone stays an entry of the menu itself.
  {
    QStringList before; // Measure, and one analysis alone
    QStringList analyses;
    QStringList after; // Add Comment
    for (const QPair<const CommandDef*, bool>& command : fitting[static_cast<int>(Kind::Inspect)]) {
      const QString& id = command.first->id;
      (id == QStringLiteral("comment.add")       ? after
       : id == QStringLiteral("inspect.measure") ? before
                                                 : analyses)
          << id;
    }
    // Dependencies… (mitcad#5752) of the one item right-clicked: with the
    // analyses in Inspect ▸, alone an entry of the menu itself.
    QAction* dependencies = nullptr;
    if (m_controller != nullptr && (picked.isValid() || selection.size() == 1)) {
      const QJsonObject of = dependencyTarget(picked.isValid() ? picked : first);
      if (!of.isEmpty()) {
        dependencies = new QAction(themeIcon(QStringLiteral("link")), tr("Dependencies…"), &menu);
        connect(dependencies, &QAction::triggered, &menu, [this, of] { m_controller->showDependencies(of); });
      }
    }
    if (analyses.size() + (dependencies != nullptr ? 1 : 0) < 2) {
      before << analyses;
      analyses.clear();
    }
    for (const QString& id : std::as_const(before)) {
      add(m_registry->action(id));
    }
    if (dependencies != nullptr && analyses.isEmpty()) {
      add(dependencies);
    }
    if (!analyses.isEmpty()) {
      Submenu submenu(tr("Inspect"), &menu);
      for (const QString& id : std::as_const(analyses)) {
        submenu.add(m_registry->action(id));
      }
      if (dependencies != nullptr) {
        submenu.add(dependencies);
      }
      addSubmenu(submenu);
      submenu.log(QStringLiteral("Inspect"));
    }
    for (const QString& id : std::as_const(after)) {
      add(m_registry->action(id));
    }
  }
  // Appearances of the bodies selected or picked on (mitcad#46): Appearance…
  // starts the Appearance tool with them (mitcad#1059).
  if (const Selection targets = appearanceTargets(); !targets.isEmpty()) {
    // The bodies' material (mitcad#640): a face stands for its body.
    QStringList bodies;
    // An fx mark on an entry while a target follows an expression
    // (mitcad#861): a face's own appearance, a body's appearance or
    // material. The tools' fx shows and edits it (mitcad#1059).
    bool appearanceBound = false;
    bool materialBound = false;
    for (const SelectionItem& target : targets) {
      if (!bodies.contains(target.owner)) {
        bodies << target.owner;
      }
      const DocumentSnapshot::Body bodyState = m_snapshot.bodies.value(target.owner);
      appearanceBound = appearanceBound || (target.kind == SelectKind::Face
                                                ? bodyState.faceAppearanceExprs.contains(target.name)
                                                : !bodyState.appearanceExpr.isEmpty());
      materialBound = materialBound || !bodyState.materialExpr.isEmpty();
    }
    QStringList bound;
    // Appearance ▸ (mitcad#4924): the design's, the recent and the
    // library's appearances, picked at once (a face's own for a face);
    // More… starts the Appearance tool with the targets.
    menu.addMenu(m_controller->appearanceMenu(&menu, targets, appearanceBound));
    entries << tr("Appearance");
    if (appearanceBound) {
      bound << tr("Appearance");
    }
    // Material ▸ (mitcad#1046): the design's materials, the library ones
    // assigned last, More… (the Material tool, mitcad#1059).
    menu.addMenu(m_controller->materialMenu(&menu, bodies, QString(), materialBound));
    entries << tr("Material");
    if (materialBound) {
      bound << tr("Material");
    }
    if (!bound.isEmpty()) {
      qDebug().noquote() << QStringLiteral("Context menu fx: %1").arg(bound.join(QStringLiteral(" | ")));
    }
    // Shown while a condition holds (mitcad#809).
    if (bodies.size() == 1) {
      const QString body = bodies.first();
      addCall(QStringLiteral("eye"), tr("Show When…"), [this, body] { m_controller->showBodyWhen(body); });
    }
  } else if (selection.size() == 1 && first.kind == SelectKind::Component) {
    // A component's default material (mitcad#640), in Material ▸
    // (mitcad#1046).
    menu.addMenu(m_controller->materialMenu(&menu, {}, first.owner));
    entries << tr("Material");
  }
  // The properties of the first item's body, occurrence and component
  // (mitcad#496).
  if (const PropertyTarget target = propertyTarget(first); !target.isEmpty()) {
    addCall(QStringLiteral("property-sets"), tr("Property Sets…"),
            [this, target] { m_controller->openPropertySets(target); });
  }
  // The face that lies on the print bed (mitcad#731): a planar face of a
  // solid sets it, the body's own clears it. While the menu is open, the
  // body's bed face elsewhere shows in the bed's colour. A surface body is
  // not printed: a face it keeps (it became a surface body, or a file
  // stored one) is only cleared, from any of its faces (mitcad#737).
  if (selection.size() == 1 && first.kind == SelectKind::Face && !windowReadOnly() &&
      (!surfaces || !m_snapshot.bodies.value(first.owner).printBedFace.isEmpty())) {
    const DocumentSnapshot::Body body = m_snapshot.bodies.value(first.owner);
    const QString uid = first.owner;
    const auto setBedFace = [this, uid](const QString& face) {
      const QJsonObject command{{QStringLiteral("cmd"), QStringLiteral("set_print_bed_face")},
                                {QStringLiteral("uid"), uid},
                                {QStringLiteral("face"), face.isEmpty() ? QJsonValue() : QJsonValue(face)}};
      if (runModelCommand(command)) {
        qInfo().noquote() << QStringLiteral("Print bed face of %1: %2")
                                 .arg(bodyName(uid), face.isEmpty() ? QStringLiteral("none") : face);
      }
    };
    // A stored face that is gone or not planar, or a surface body's, is
    // cleared from any face of the body; on a solid a planar face can still
    // take its place.
    const bool broken = !body.printBedFace.isEmpty() && (surfaces || !body.printBedError.isEmpty());
    const bool onBed = !broken && isPrintBedFace(first, body.printBedFaces, bodyShape(uid));
    if (!surfaces && !onBed && first.geometry == QStringLiteral("plane")) {
      const QString face = first.name;
      addCall(QStringLiteral("print-bed-face"), tr("Set as Print Bed Face"), [setBedFace, face] { setBedFace(face); });
    }
    if (onBed || broken) {
      addCall(QStringLiteral("print-bed-face"), tr("Clear Print Bed Face"), [setBedFace] { setBedFace(QString()); });
    }
    if (!surfaces && !onBed && body.printBedError.isEmpty() && !body.printBedFaces.isEmpty()) {
      m_printBedShown = SelectionItem{SelectKind::Face, uid, body.printBedFaces.first(), QStringLiteral("plane"),
                                      first.occurrence};
      // Only the highlights change; the card stays as the selection made
      // it (mitcad#981: nothing of it computed twice per right click).
      if (m_mode == Mode::Idle) {
        updateIdleHighlights();
      } else {
        updateIdleView();
      }
      qDebug().noquote() << QStringLiteral("Print bed face shown: %1/%2").arg(uid, m_printBedShown.name);
    }
  }
  // A filament change at a construction or origin plane, or at a flat face
  // of a printed body (mitcad#1643): Send to Slicer opens, then Filament
  // Change on a change with the plane or face picked (mitcad#1800).
  if (selection.size() == 1 && !windowReadOnly() &&
      (first.kind == SelectKind::Plane ||
       (first.kind == SelectKind::Face && first.geometry == QStringLiteral("plane") && !surfaces))) {
    const SelectionItem item = first;
    addCall(QStringLiteral("filament-change"), tr("Filament Change Here…"), [this, item] { filamentChangeHere(item); });
  }
  // Why a planar face of a surface body offers no print bed face
  // (mitcad#1182: a body a feature left open).
  if (selection.size() == 1 && first.kind == SelectKind::Face && surfaces &&
      first.geometry == QStringLiteral("plane") && m_snapshot.bodies.value(first.owner).printBedFace.isEmpty()) {
    const QString hint =
        tr("%1 is a surface body, not a closed solid: it is not printed and has no print bed face")
            .arg(bodyName(first.owner));
    showHint(hint);
    // (Hints are not logged; this one is, for the UI tests.)
    qInfo().noquote() << QStringLiteral("Print bed face hint: %1").arg(logname::text(hint));
  }

  // Delete: whole things, each shown when the selection has it, each one
  // undo step. A BUILD part goes as a member (with what it added), never
  // by the features that make it.
  const QStringList bodies = BrowserController::hideableBodies(selection);
  const QStringList occurrences = BrowserController::hideableOccurrences(selection);
  // A submenu of one entry is that entry in the menu itself, as Delete's and
  // Hide's entries say in full what they do (mitcad#7262).
  const auto addFolded = [&add, &addSubmenu](const Submenu& submenu, const QString& key) {
    const QList<QAction*> actions = submenu.menu()->actions();
    if (actions.size() == 1) {
      add(actions.constFirst());
      return;
    }
    addSubmenu(submenu);
    submenu.log(key);
  };
  if (!windowReadOnly()) {
    Submenu remove(tr("Delete"), &menu);
    if (!parts.isEmpty()) {
      QStringList members;
      QStringList sets;
      for (const build::BuildPart& part : parts) {
        members << part.component;
        const QString lead = part.set.isEmpty() && !part.spacing.isEmpty() ? part.component : part.set;
        if (!lead.isEmpty() && !sets.contains(lead)) {
          sets << lead;
        }
      }
      remove.addCall(members.size() == 1 ? tr("Delete Member")
                                         : tr("Delete %n Members", nullptr, static_cast<int>(members.size())),
                     [this, members] { deleteBuildParts(members, false); });
      if (!sets.isEmpty()) {
        remove.addCall(sets.size() == 1 ? tr("Delete Spacing Set")
                                        : tr("Delete %n Spacing Sets", nullptr, static_cast<int>(sets.size())),
                       [this, sets] { deleteBuildParts(sets, true); });
      }
    }
    if (!bodies.isEmpty()) {
      remove.addCall(bodies.size() == 1 ? tr("Delete Body")
                                        : tr("Delete %n Bodies", nullptr, static_cast<int>(bodies.size())),
                     [this, selection] { m_controller->deleteBodies(selection); });
    }
    if (!occurrences.isEmpty()) {
      remove.addCall(occurrences.size() == 1 ? tr("Delete Component")
                                             : tr("Delete %n Components", nullptr,
                                                  static_cast<int>(occurrences.size())),
                     [this, selection] { m_controller->deleteOccurrences(selection); });
    }
    // The feature that made the items, when one did and it is in the
    // timeline (a face, an edge, a body; mitcad#28's feature).
    QStringList features;
    for (const SelectionItem& item : selection) {
      const QString uid = item.kind == SelectKind::Feature ? item.owner : item.creatingFeature();
      if (m_snapshot.feature(uid) != nullptr && !features.contains(uid)) {
        features << uid;
      }
    }
    if (parts.isEmpty() && !features.isEmpty()) {
      remove.addCall(features.size() == 1 ? tr("Delete Feature")
                                          : tr("Delete %n Features", nullptr, static_cast<int>(features.size())),
                     [this, features] { m_controller->deleteFeatures(features); });
    }
    if (!remove.isEmpty()) {
      addFolded(remove, QStringLiteral("Delete"));
    }
  }
  // Hide Body and Hide Component: the bodies of the faces, edges, vertices
  // and bodies selected, and the occurrences that place them (mitcad#347).
  // Hide Joint Origin (a library component's mount frame, mitcad#7679), as
  // its row's eye, and all the origins of its component, as the Browser's
  // In the View ▸ Hide Origins.
  const QStringList jointOrigins =
      m_controller != nullptr ? m_controller->hideableJointOrigins(selection) : QStringList();
  if (!bodies.isEmpty() || !jointOrigins.isEmpty()) {
    Submenu hide(tr("Hide"), &menu);
    if (!bodies.isEmpty()) {
      hide.addCall(bodies.size() == 1 ? tr("Hide Body")
                                      : tr("Hide %n Bodies", nullptr, static_cast<int>(bodies.size())),
                   [this, selection] { m_controller->hideBodies(selection); });
    }
    if (!bodies.isEmpty() && !occurrences.isEmpty()) {
      hide.addCall(occurrences.size() == 1 ? tr("Hide Component")
                                           : tr("Hide %n Components", nullptr, static_cast<int>(occurrences.size())),
                   [this, selection] { m_controller->hideOccurrences(selection); });
    }
    if (!jointOrigins.isEmpty()) {
      hide.addCall(jointOrigins.size() == 1 ? tr("Hide Joint Origin")
                                            : tr("Hide %n Joint Origins", nullptr,
                                                 static_cast<int>(jointOrigins.size())),
                   [this, selection] { m_controller->hideJointOrigins(selection); });
      if (const QString component = m_controller->originsComponent(selection); !component.isEmpty()) {
        // An ampersand of the name is no mnemonic.
        QString name = m_snapshot.componentName(component);
        name.replace(QLatin1Char('&'), QStringLiteral("&&"));
        hide.addCall(tr("Hide Origins of %1").arg(name),
                     [this, component] { m_controller->setOriginsShown(component, false); });
      }
    }
    addFolded(hide, QStringLiteral("Hide"));
  }
  // Transparent (mitcad#1093): the bodies of the faces, edges, vertices and
  // bodies selected and the components selected, checked while all of
  // them are transparent.
  if (BrowserController::offersTransparent(selection)) {
    const bool all = m_controller->allTransparent(selection);
    QAction* action = new QAction(tr("Transparent"), &menu);
    action->setCheckable(true);
    action->setChecked(all);
    connect(action, &QAction::triggered, &menu,
            [this, selection, all] { m_controller->setTransparent(selection, !all); });
    add(action);
    if (all) {
      qDebug().noquote() << "Context menu checked: Transparent";
    }
  }
  // Keep Screen Size (mitcad#4634): the right-clicked construction plane or
  // axis (or the one selected) drawn at a size on the screen whatever the
  // zoom, checked while it is, as on its Browser row.
  if (const SelectionItem& datum = picked.isValid() ? picked : first;
      (picked.isValid() || selection.size() == 1) &&
      (datum.kind == SelectKind::Plane || datum.kind == SelectKind::Axis) &&
      m_controller->offersScreenSize(datum.owner)) {
    const QString uid = datum.owner;
    const bool on = m_controller->datumScreenSized(uid);
    QAction* action = new QAction(tr("Keep Screen Size"), &menu);
    action->setCheckable(true);
    action->setChecked(on);
    connect(action, &QAction::triggered, &menu, [this, uid, on] { m_controller->setDatumScreenSize(uid, !on); });
    add(action);
    if (on) {
      qDebug().noquote() << "Context menu checked: Keep Screen Size";
    }
    // Reset Size and Position (mitcad#8084), as on its Browser row.
    const QString blocked = m_controller->datumResetBlocked(uid);
    QAction* reset = new QAction(tr("Reset Size and Position"), &menu);
    connect(reset, &QAction::triggered, &menu, [this, uid] { m_controller->resetDatumDrawing(uid); });
    if (!blocked.isEmpty()) {
      reset->setEnabled(false);
      reset->setToolTip(blocked);
      menu.setToolTipsVisible(true);
    }
    add(reset);
  }
  // Selectable (mitcad#3292): the rows' Selectable (mitcad#3244) for the
  // selected bodies (in the occurrence they were picked in) and components,
  // checked while the view picks all of them. Unchecked, the view's picking
  // passes them by (the Browser still selects them, and its row's entry or
  // this one, on a selection made there, picks them again).
  if (BrowserController::offersSelectable(selection)) {
    const bool all = m_controller->allSelectable(selection);
    QAction* action = new QAction(tr("Selectable"), &menu);
    action->setCheckable(true);
    action->setChecked(all);
    connect(action, &QAction::triggered, &menu,
            [this, selection, all] { m_controller->setSelectable(selection, !all); });
    add(action);
    if (all) {
      qDebug().noquote() << "Context menu checked: Selectable";
    }
  }
  addIsolation(selection);
  // Show Surrounding Bodies (mitcad#3114): the toggle of the body occurrence
  // right-clicked, none over empty space.
  addSurroundingToggle(menu, entries, picked);
  // Create Selection Set (mitcad#2192): when every item selected is one a
  // set takes (bodies, components, sketches, construction geometry,
  // joints, features; not faces, edges or vertices).
  if (!windowReadOnly()) {
    const QJsonArray setMembers = m_controller->selectionSetMembers(selection);
    if (!setMembers.isEmpty() && !setMembersOf(selection).isEmpty()) {
      addCall(QStringLiteral("selection-set"), tr("Create Selection Set"),
              [this, setMembers] { m_controller->createSelectionSet(setMembers); });
    }
  }
  // Copy (mitcad#4094): the selected bodies and components, placed as they
  // are, for a Paste in this design or another open one.
  if (m_controller != nullptr && BrowserController::offersCopy(selection)) {
    addCall(QStringLiteral("copy"), tr("Copy"), [this, selection] { m_controller->copyItems(selection); });
    keyOfLast(QKeySequence::Copy);
  }
  // A feature selected as its faces (mitcad#28) has no row of its own.
  if (selection.size() == 1 && first.kind != SelectKind::Feature && (onBody(first) || !feature.isEmpty())) {
    addCall(QStringLiteral("browser"), tr("Find in Browser"), [this, first] { m_controller->findInBrowser(first); });
  }
  // A linked design's occurrence, or a body of it (mitcad#1416): opened in
  // a tab of its own, its file read again now, or every linked design's.
  if (const QString component = selectedComponent(m_snapshot, selection); !component.isEmpty()) {
    // Open Linked Design, as its command decides it (mitcad#6574): also for
    // a component inside a design linked with its components, below.
    const QString design = linkedDesignToOpen(m_snapshot, component,
                                              [this](const QString& link) { return linkWithoutAccess(link); });
    if (!design.isEmpty()) {
      addCall(QStringLiteral("open"), tr("Open Linked Design"), [this, component] { openLinkedDesign(component); });
    }
    for (const DocumentSnapshot::Component& c : std::as_const(m_snapshot.components)) {
      if (c.uid == component && c.linked && !c.library) {
        // A MitCad Cloud file the user cannot read: as saved (mitcad#1957).
        if (linkWithoutAccess(c.link)) {
          break;
        }
        if (!windowReadOnly()) {
          // Its design edited inside this one (mitcad#2321).
          addCall(QStringLiteral("edit"), tr("Edit in Place"), [this, component] { editInPlace(component); });
          addCall(QStringLiteral("update"), tr("Update Link"), [this, component] { updateLink(component); });
          addCall(QStringLiteral("update"), tr("Update All Links"), [this] { updateLink(QString()); });
          // Its file is not there (mitcad#7826), as on its Browser row.
          if (!c.missingLinkFile.isEmpty()) {
            addCall(QStringLiteral("open"), tr("Locate Missing File…"),
                    [this, component] { locateMissingFile(component); });
          }
          // Linked parts of the design (mitcad#2130, mitcad#2252).
          addCall(QStringLiteral("choose-linked-parts"), tr("Choose Linked Parts…"),
                  [this, component] { chooseLinkedParts(component); });
          // A circuit board linked from its file (mitcad#2847): the
          // options it is read with, as on its Browser row.
          if (c.board) {
            const QString boardName = c.name;
            addCall(QStringLiteral("parameters"), tr("Board Options…"),
                    [this, component, boardName] { editBoardOptions(component, boardName); });
          }
          // Its options and, linked with its components, its configuration
          // row (mitcad#810, mitcad#2695), as on its Browser row.
          const QString componentName = c.name;
          // The occurrence picked (mitcad#2691: the scope's Only this
          // occurrence).
          const QString occurrence = first.occurrence;
          if (editsPiping(occurrence)) { // mitcad#7161
            addCall(QStringLiteral("edit"), tr("Edit Piping…"), [this, occurrence] { editPiping(occurrence); });
          }
          addCall(QStringLiteral("parameters"), tr("Edit Options…"), [this, component, componentName, occurrence] {
            if (m_controller != nullptr) {
              m_controller->editOptions(component, componentName, occurrence);
            }
          });
        }
        break;
      }
    }
    // A component inside a design linked with its components, or a body of
    // it (mitcad#3894): the linked design that owns it opened in a tab of
    // its own (above), or edited here with this component active
    // (mitcad#3657).
    const QString owner = linkedSourceOwner(m_snapshot, component);
    if (!owner.isEmpty() && owner != component) {
      const LinkedSourceCommands commands = linkedSourceCommands(
          m_snapshot, owner, windowReadOnly(), [this](const QString& link) { return linkWithoutAccess(link); });
      if (commands.editInPlace) {
        addCall(QStringLiteral("edit"), tr("Edit in Place"), [this, component] { editInPlace(component); });
      }
    }
  }
  // Locate Missing File… (mitcad#2658): the empty component of a file an
  // .iam import did not find, selected (it has no bodies to pick in the
  // view, but the selection may come from the Browser).
  if (selection.size() == 1 && first.kind == SelectKind::Component && !windowReadOnly()) {
    const QString component = first.owner;
    for (const DocumentSnapshot::Component& c : std::as_const(m_snapshot.components)) {
      if (c.uid == component && !c.missingFile.isEmpty()) {
        addCall(QStringLiteral("open"), tr("Locate Missing File…"),
                [this, component] { locateMissingFile(component); });
        break;
      }
    }
  }
  // Replace Component (mitcad#2640): the component picked in the view.
  if (selection.size() == 1 && first.kind == SelectKind::Component && !first.occurrence.isEmpty() &&
      !windowReadOnly()) {
    const QString path = first.occurrence;
    addCall(QStringLiteral("component"), tr("Replace Component…"),
            [this, path] { m_controller->openReplaceComponent(path); });
    // What it is in a loudspeaker (mitcad#7998), as on its Browser row.
    if (!unfinished::commandHidden(QStringLiteral("simulate.driver_data"))) {
      addCall(QStringLiteral("simulate-driver-data"), tr("Driver Data…"), [this, first] { openDriverData(first); });
    }
  }
  // A component Mount Component mounted (mitcad#7328), picked itself or by
  // its bodies' geometry: its mount taken out of those it was made with, or
  // taken apart into features, as on its Browser row.
  if (m_controller != nullptr && !windowReadOnly()) {
    const QString mounted = selection.size() == 1 && first.kind == SelectKind::Component
                                ? first.owner
                                : m_controller->componentIsolationTarget(selection).owner;
    if (!mounted.isEmpty() && m_controller->isMounted(mounted)) {
      if (m_controller->isMountedInSet(mounted)) {
        addCall(QStringLiteral("build-mount"), BrowserController::takeMountOutText(),
                [this, mounted] { m_controller->takeMountOut(mounted); });
      }
      addCall(QStringLiteral("build-mount"), BrowserController::separateMountsText(),
              [this, mounted] { m_controller->separateMounts(mounted, false); });
      withTip(BrowserController::separateMountsTip());
    }
  }
  // Save as Holder… (TL6b): one body (or a face, edge or vertex of it, as
  // a right click in the view picks), modelled as a tool holder sits in
  // the spindle, into the user's CAM library; before Export… and Save as
  // Mesh…, as in the browser's menu.
  if (selection.size() == 1 && onBody(first) && !first.owner.isEmpty()) {
    const QString body = first.owner;
    addCall(QStringLiteral("save-holder"), tr("Save as Holder…"), [this, body] { saveBodyAsHolder(body); });
  }
  // Save as Fixture… (FX2): the bodies and components selected, what holds
  // the stock, into the user's fixture library.
  if (!selection.isEmpty() && std::all_of(selection.begin(), selection.end(), [](const SelectionItem& item) {
        return onBody(item) ? !item.owner.isEmpty() : item.kind == SelectKind::Component && !item.occurrence.isEmpty();
      })) {
    addCall(QStringLiteral("save-fixture"), tr("Save as Fixture…"), [this, selection] { saveAsFixture(selection); });
  }
  // Save As Mesh (mitcad#734): the bodies of the bodies, faces, edges,
  // vertices and components selected to mesh files; disabled with the
  // reason when none is a solid or mesh body.
  if (std::all_of(selection.begin(), selection.end(),
                  [](const SelectionItem& item) { return onBody(item) || item.kind == SelectKind::Component; })) {
    // Export… (mitcad#2298) before it, for the same selection: File ›
    // Export's dialog with their bodies as its selected bodies.
    const QString exportReason = exportBlocked(selection);
    QAction* exportAction = new QAction(themeIcon(QStringLiteral("export")), tr("Export…"), &menu);
    connect(exportAction, &QAction::triggered, &menu, [this, selection] { exportItems(selection); });
    if (!exportReason.isEmpty()) {
      exportAction->setEnabled(false);
      exportAction->setToolTip(exportReason);
      menu.setToolTipsVisible(true);
      qDebug().noquote() << QStringLiteral("Export disabled: %1").arg(exportReason);
    }
    add(exportAction);
    const QString meshBlocked = saveAsMeshBlocked(selection);
    QAction* meshAction = new QAction(themeIcon(QStringLiteral("save-mesh")), tr("Save as Mesh…"), &menu);
    connect(meshAction, &QAction::triggered, &menu, [this, selection] { saveAsMesh(selection); });
    if (!meshBlocked.isEmpty()) {
      meshAction->setEnabled(false);
      meshAction->setToolTip(meshBlocked);
      menu.setToolTipsVisible(true);
      qDebug().noquote() << QStringLiteral("Save As Mesh disabled: %1").arg(meshBlocked);
    }
    add(meshAction);
  }
  menu.addSeparator();
  addCall(QString(), tr("Clear Selection"), [this] { clearSelection(); });
  add(m_registry->action(QStringLiteral("edit.undo")));
  // A design edited in place (mitcad#2321).
  if (m_inPlaceHolder) {
    add(m_registry->action(QStringLiteral("assemble.finish_edit_in_place")));
  }
  // Projections of assemblies linked to their files (mitcad#3496).
  if (m_inPlaceHolder || hasAssemblyProjections()) {
    add(m_registry->action(QStringLiteral("assemble.update_assembly_projections")));
  }
}

void MainWindow::deleteBuildParts(const QStringList& components, bool sets) {
  if (components.isEmpty()) {
    return;
  }
  if (!canChangeModel()) {
    const QString readOnly = readOnlyReason();
    showStatus(readOnly.isEmpty() ? changeBlockedReason() : readOnly, NoticeLevel::Error);
    return;
  }
  // In one delete_set, as the Build tab's Delete and the Browser do
  // (mitcad#7845): a member by where it is, a set as its operation; the
  // copies of a mount are a set of their first mount too.
  QJsonArray gone;
  QStringList names;
  const QVector<build::BuildPart> parts = build::buildParts(model());
  for (const QString& component : components) {
    gone.append(sets ? QStringLiteral("spacing:") + component : m_snapshot.firstOccurrence(component));
    const auto part = std::find_if(parts.begin(), parts.end(),
                                   [&component](const build::BuildPart& p) { return p.component == component; });
    names << (part != parts.end() ? part->shownName() : component);
  }
  const QJsonObject command{{QStringLiteral("cmd"), QStringLiteral("delete_set")},
                            {sets ? QStringLiteral("operations") : QStringLiteral("components"), gone}};
  if (runModelCommands(QJsonArray{command}, sets ? tr("Delete Spacing Sets") : tr("Delete Members"))) {
    qDebug().noquote() << QStringLiteral("Deleted %1 %2")
                              .arg(sets ? QStringLiteral("spacing set of") : QStringLiteral("member"),
                                   names.join(QStringLiteral(", ")));
  }
}

// ---------------------------------------------------------------------------
// Repeat in a sketch (mitcad#2659, GitHub mitcad/Mitcad#719)

void MainWindow::rememberStartedCommand(const CommandDef& def, bool fresh) {
  if (def.mode != CommandDef::Mode::Sketch) {
    // The model's Repeat and Enter (mitcad#1620); a new panel only, not an
    // edit of a feature, which the user did not start as a command
    // (mitcad#4632).
    if (fresh) {
      m_lastCommand = def.id;
    }
    return;
  }
  // A sketch panel (Mirror, Offset, a pattern) is the sketch's last command
  // when it starts anew from the SKETCH tab; the edit panels (Edit Text,
  // Edit Pattern) have no place there and only edit what is picked.
  if (fresh && defaultHome(def.id).tab == QStringLiteral("SKETCH")) {
    rememberSketchCommand(def.id);
  }
}

void MainWindow::rememberSketchCommand(const QString& id) {
  if (m_lastSketchCommand == id) {
    return;
  }
  m_lastSketchCommand = id;
  qDebug().noquote() << QStringLiteral("Sketch last command: %1").arg(id);
}

const CommandDef* MainWindow::repeatableSketchCommand() const {
  if (m_mode != Mode::Sketch || m_session || m_lastSketchCommand.isEmpty()) {
    return nullptr;
  }
  // A 3D sketch's tool that runs keeps the menu without Repeat: Repeat
  // follows the tool, as in a 2D sketch, whose right-click is the tool's Esc.
  if (m_sketch3d != nullptr && m_sketch3d->isActive() && m_sketch3d->tool() != sketch::Sketch3dTool::None) {
    return nullptr;
  }
  // Its availability now: a 2D tool in a 3D sketch is not (mitcad#1524),
  // nor is one that needs what the sketch does not have.
  const CommandDef* last = m_registry->find(m_lastSketchCommand);
  return last != nullptr && isAvailable(*last) ? last : nullptr;
}

void MainWindow::addSketchRepeat(QMenu& menu, QStringList& entries, const SelectionItem& focus) {
  const CommandDef* last = repeatableSketchCommand();
  if (last == nullptr) {
    return;
  }
  // A lone line's or dimension's menu (mitcad#5781): Repeat Sketch
  // Dimension or Repeat Offset on a line, not Repeat Line.
  if (focus.isValid() && !sketchFocusTakes(last->id, focus)) {
    qDebug().noquote() << QStringLiteral("Repeat %1 left out: it does not apply to %2 alone")
                              .arg(last->name, focus.name);
    return;
  }
  const QString id = last->id;
  const QString name = last->name;
  auto* action = new QAction(themeIcon(last->icon), tr("Repeat %1").arg(name), &menu);
  // The command's own path (trigger): its availability, the sketch and the
  // selection as they are then.
  connect(action, &QAction::triggered, &menu, [this, id, name] {
    qDebug().noquote() << QStringLiteral("Repeat %1 (sketch)").arg(name);
    repeatCommand(id);
  });
  menu.addAction(action);
  pinMenuEntry(action); // first also in a sorted menu (mitcad#3260)
  entries << action->text().remove(QLatin1Char('&'));
  menu.addSeparator();
}

// ---------------------------------------------------------------------------
// A lone line's or dimension's menu in a sketch (mitcad#5781, GitHub
// mitcad/Mitcad#1812 and #1815)

SelectionItem MainWindow::sketchMenuFocus(const SelectionItem& item, const QPoint& globalPosition) const {
  if (m_session || m_mode != Mode::Sketch || !m_sketch->isActive() ||
      (m_sketch3d != nullptr && m_sketch3d->isActive()) || m_selection.size() != 1) {
    return SelectionItem();
  }
  const SelectionItem& only = m_selection.first();
  if (only.owner != m_sketch->uid()) {
    return SelectionItem();
  }
  // A dimension's value or a constraint's symbol takes the right click from
  // the geometry under it (SketchController::viewerEvent selects it): the
  // menu is the dimension's while that value alone is selected; a
  // constraint's symbol keeps the general menu.
  const QPointF at = m_viewer->mapFromGlobal(globalPosition);
  if (const SelectionItem annotation = m_sketch->annotationItemAt(at); annotation.isValid()) {
    const bool dimension = annotation.kind == SelectKind::SketchDimension &&
                           only.kind == SelectKind::SketchDimension && only.name == annotation.name &&
                           m_sketch->model().dimension(only.name) != nullptr;
    return dimension ? only : SelectionItem();
  }
  // A line hit right there, not an axis. Empty space keeps the general
  // menu, whatever stays selected; so do other curves and points.
  if (!item.isValid() || item.kind != SelectKind::SketchCurve || only.kind != SelectKind::SketchCurve ||
      item.owner != only.owner || item.name != only.name || sketch::isAxisSelection(only)) {
    return SelectionItem();
  }
  const sketch::CurveData* curve = m_sketch->model().curve(only.name);
  return curve != nullptr && curve->isLine() ? only : SelectionItem();
}

bool MainWindow::sketchFocusTakes(const QString& id, const SelectionItem& focus) const {
  if (!focus.isValid()) {
    return false;
  }
  // The item's own actions by name: a line's edits and the tools that take
  // it (Sketch Dimension measures it, Trim cuts it); a dimension's Delete.
  // Its other entries (Edit Dimension, Make Driven, Activate) are the
  // menu's own calls, not commands.
  static const QStringList lineActions = {
      QStringLiteral("sketch.delete"),          QStringLiteral("sketch.construction"),
      QStringLiteral("sketch.constraint.fix"),  QStringLiteral("sketch.cut"),
      QStringLiteral("sketch.copy"),            QStringLiteral("sketch.dimension"),
      QStringLiteral("sketch.trim"),
  };
  const bool own = focus.kind == SelectKind::SketchCurve ? lineActions.contains(id)
                                                         : id == QLatin1String("sketch.delete");
  if (own) {
    return true;
  }
  const CommandDef* def = m_registry->find(id);
  return def != nullptr && commandTakesAlone(*def, focus);
}

bool MainWindow::commandTakesAlone(const CommandDef& def, const SelectionItem& item) const {
  const InputDef* input = def.primarySelection();
  // Hidden in the UI (mitcad#4451): never offered. One item must be enough
  // for the first input; its later inputs are picked after.
  if (def.kind != CommandDef::Kind::Feature || input == nullptr || def.hiddenInUi || input->min > 1 ||
      !input->takes(item) || !isAvailable(def)) {
    return false;
  }
  // As the command starts: its pick rule in the inputs' start state, as the
  // panel's first pick would be (Extrude takes a sketch curve only where it
  // bounds no area).
  return input->takesIn(item, def.initialState());
}

} // namespace mitcad
