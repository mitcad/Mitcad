// SPDX-License-Identifier: MIT
// Mount Component (mitcad#4345; app/COMMANDS.md, "Mount Component";
// commands.md, "Mount Component"): any component of the design (a
// bracket, a motor, a plate, one inserted from the web) put on a profile's
// side by its mount face and its mount holes. A component without its
// mount setup gets it from two picks first (its flat face and one or more
// of its holes: `build_mount_setup`); then a click on a profile's side
// places it (`build_mount`) at its offset from End A, End B or the middle,
// turned and flipped as chosen, the profile's holes drilled, tapped or
// left to slot nuts, rivet nuts set in a tube's wall (mitcad#4373: offered
// when no slot lies under the holes), and screws put in them when asked.
// The preview names
// each hole and its screw (`build_mount_preview`); Mount places one and
// the panel stays for the next, Shift+click on the side mounts at once.
#include "BuildMountCommand.hpp"

#include <cmath>
#include <exception>
#include <optional>
#include <vector>

#include <QCoreApplication>
#include <QJsonArray>
#include <QJsonObject>
#include <QJsonValue>
#include <QObject>
#include <QStringList>
#include <QtLogging>

#include <gp_Pnt.hxx>

#include "../browser/DocumentHost.hpp"
#include "../build/BuildModel.hpp"
#include "../framework/Json.hpp"
#include "../framework/ModelMessages.hpp"
#include "../framework/ModelShapes.hpp"
#include "CommandSupport.hpp"

namespace mitcad {
namespace {

const QString kComponent = QStringLiteral("component");
const QString kFace = QStringLiteral("mount_face");
const QString kHoles = QStringLiteral("mount_holes");
const QString kSide = QStringLiteral("side");
const QString kFrom = QStringLiteral("from");
const QString kOffset = QStringLiteral("offset");
const QString kAcross = QStringLiteral("across");
const QString kRotate = QStringLiteral("rotate");
const QString kFlip = QStringLiteral("flip");
const QString kHole = QStringLiteral("hole");
const QString kDepth = QStringLiteral("depth");
const QString kDistance = QStringLiteral("distance");
const QString kScrews = QStringLiteral("screws");
const QString kScrew = QStringLiteral("screw");
const QString kWasher = QStringLiteral("washer");
const QString kNut = QStringLiteral("nut");
const QString kLength = QStringLiteral("length");
// Whether the picked component has its mount setup (no input of its own):
// then its setup picks are hidden and the next click goes to the side.
const QString kHasSetup = QStringLiteral("component_has_setup");
// Where the component comes from (mitcad#4374).
const QString kSource = QStringLiteral("source");
const QString kSourceDesign = QStringLiteral("design");
const cmd::Choices kSources = {{QStringLiteral("design"), QStringLiteral("In the design")},
                               {QStringLiteral("library"), QStringLiteral("From Library…")},
                               {QStringLiteral("web"), QStringLiteral("From Web…")}};
// Rivet nut holes (mitcad#4373): the kind, its head and material, and
// whether a slot lies under a hole of the picked side (then the kind is
// not offered: a rivet nut needs a wall).
const QString kRivetNut = QStringLiteral("rivet_nut");
const QString kRivetHead = QStringLiteral("rivet_head");
const QString kRivetMaterial = QStringLiteral("rivet_material");
const QString kSideHasSlot = QStringLiteral("side_has_slot");

const cmd::Choices kFroms = {{QStringLiteral("a"), QStringLiteral("End A")},
                             {QStringLiteral("b"), QStringLiteral("End B")},
                             {QStringLiteral("middle"), QStringLiteral("Middle")}};
const cmd::Choices kTurns = {{QStringLiteral("0"), QStringLiteral("0°")},
                             {QStringLiteral("90"), QStringLiteral("90°")},
                             {QStringLiteral("180"), QStringLiteral("180°")},
                             {QStringLiteral("270"), QStringLiteral("270°")}};
// What the profile gets at each hole (an extensible list): Auto is a slot
// nut where the hole lies over a slot, else a drilled hole.
const cmd::Choices kHoleKinds = {{QStringLiteral("auto"), QStringLiteral("Auto")},
                                 {QStringLiteral("none"), QStringLiteral("None")},
                                 {QStringLiteral("drill"), QStringLiteral("Drill")},
                                 {QStringLiteral("tapped"), QStringLiteral("Tapped")},
                                 {QStringLiteral("slot_nut"), QStringLiteral("Slot nut")}};
const cmd::Choices kDepths = {{QStringLiteral("first_wall"), QStringLiteral("First wall")},
                              {QStringLiteral("through"), QStringLiteral("Through profile")},
                              {QStringLiteral("distance"), QStringLiteral("Distance")}};
const cmd::Choices kRivetHeads = {{QStringLiteral("flat"), QStringLiteral("Flat head")},
                                  {QStringLiteral("reduced"), QStringLiteral("Reduced head")}};
const cmd::Choices kRivetMaterials = {{QStringLiteral("steel"), QStringLiteral("Steel")},
                                      {QStringLiteral("aluminum"), QStringLiteral("Aluminum")}};
const cmd::Choices kScrewKinds = {{QStringLiteral("iso4762"), QStringLiteral("Socket head ISO 4762")},
                                  {QStringLiteral("iso4017"), QStringLiteral("Hexagon head ISO 4017")},
                                  {QStringLiteral("iso10642"), QStringLiteral("Countersunk ISO 10642")}};

// The labels the lists above add, in the panel's context (lupdate reads
// them here; the panel translates every choice label in "Choice").
[[maybe_unused]] const char* const kChoiceLabels[] = {
    QT_TRANSLATE_NOOP("Choice", "End A"),
    QT_TRANSLATE_NOOP("Choice", "End B"),
    QT_TRANSLATE_NOOP("Choice", "Middle"),
    QT_TRANSLATE_NOOP("Choice", "Auto"),
    QT_TRANSLATE_NOOP("Choice", "None"),
    QT_TRANSLATE_NOOP("Choice", "Drill"),
    QT_TRANSLATE_NOOP("Choice", "Tapped"),
    QT_TRANSLATE_NOOP("Choice", "Slot nut"),
    QT_TRANSLATE_NOOP("Choice", "First wall"),
    QT_TRANSLATE_NOOP("Choice", "Through profile"),
    QT_TRANSLATE_NOOP("Choice", "Distance"),
    QT_TRANSLATE_NOOP("Choice", "Socket head ISO 4762"),
    QT_TRANSLATE_NOOP("Choice", "Hexagon head ISO 4017"),
    QT_TRANSLATE_NOOP("Choice", "Countersunk ISO 10642"),
    QT_TRANSLATE_NOOP("Choice", "Rivet nut"),
    QT_TRANSLATE_NOOP("Choice", "Flat head"),
    QT_TRANSLATE_NOOP("Choice", "Reduced head"),
    QT_TRANSLATE_NOOP("Choice", "Steel"),
    QT_TRANSLATE_NOOP("Choice", "Aluminum"),
    QT_TRANSLATE_NOOP("Choice", "In the design"),
    QT_TRANSLATE_NOOP("Choice", "From Library…"),
    QT_TRANSLATE_NOOP("Choice", "From Web…")};

// The Profile Hole kinds in a state: the list above, and Rivet nut unless
// a slot lies under a hole of the picked side. The panel shows a list that
// follows the state as given, so its labels are translated here.
cmd::Choices holeKinds(const CommandState& state) {
  cmd::Choices out;
  for (const auto& choice : kHoleKinds) {
    out.append({choice.first, QCoreApplication::translate("Choice", choice.second.toUtf8().constData())});
  }
  if (!state.checked(kSideHasSlot)) {
    out.append({kRivetNut, QCoreApplication::translate("Choice", "Rivet nut")});
  }
  return out;
}

bool rivetNuts(const CommandState& state) {
  return state.choice(kHole) == kRivetNut;
}

// The component a pick is on: the one placed in the BUILD host the pick's
// path starts with (a STEP assembly's body picks its whole import).
QString componentOfItem(const SelectionItem& item, const CommandContext& model) {
  const std::optional<QString> path = build::pathFromHost(item, model);
  if (!path || path->isEmpty()) {
    return QString();
  }
  const QString first = path->section(QLatin1Char('/'), 0, 0);
  return build::componentAt(build::rootPath(first, model), model);
}

// Whether the picked component has its mount setup: then its setup picks
// hide and the next click goes to the side.
void noteSetup(const SelectionItem& item, CommandState& state, const CommandContext& model) {
  bool setup = false;
  const QString component = componentOfItem(item, model);
  if (!component.isEmpty()) {
    try {
      setup = model
                  .queryObject(QJsonObject{{QStringLiteral("query"), QStringLiteral("build_mount_holes")},
                                           {kComponent, component}})
                  .value(QStringLiteral("setup"))
                  .toBool();
    } catch (const std::exception&) {
      setup = false;
    }
  }
  state.setChecked(kHasSetup, setup);
  qDebug().noquote() << QStringLiteral("Mount Component: %1 %2")
                            .arg(component, setup ? QStringLiteral("has its mount setup")
                                                  : QStringLiteral("needs its mount setup"));
}

// The component to mount: the Component pick's, else the mount face's.
QString mountedComponent(const CommandState& state, const CommandContext& model) {
  for (const QString& key : {kComponent, kFace}) {
    const Selection items = state.items(key);
    if (!items.isEmpty()) {
      const QString component = componentOfItem(items.first(), model);
      if (!component.isEmpty()) {
        return component;
      }
    }
  }
  return QString();
}

// Whether the component has its mount setup, as the build_mounts query
// and the preview tell it: the model refuses the preview in words without.
bool needsSetup(const CommandState& state) {
  return !state.items(kFace).isEmpty() || !state.items(kHoles).isEmpty();
}

// The panel's fields as build_mount's (without the component and at).
QJsonObject mountFields(const CommandState& state) {
  QJsonObject fields;
  if (cmd::nonZero(state, kAcross)) {
    fields.insert(kAcross, state.expression(kAcross));
  }
  const QString turn = state.choice(kRotate);
  if (!turn.isEmpty() && turn != QStringLiteral("0")) {
    fields.insert(kRotate, QStringLiteral("%1 deg").arg(turn));
  }
  if (state.checked(kFlip)) {
    fields.insert(kFlip, true);
  }
  QJsonObject hole{{kDepth, state.choice(kDepth)}};
  if (state.choice(kHole) != QStringLiteral("auto")) {
    hole.insert(QStringLiteral("kind"), state.choice(kHole));
  }
  if (state.choice(kDepth) == QStringLiteral("distance")) {
    hole.insert(kDistance, state.value(kDistance));
  }
  if (rivetNuts(state)) {
    // Its size from the component's holes; through the first wall.
    hole.insert(kRivetNut, QJsonObject{{QStringLiteral("head"), state.choice(kRivetHead)},
                                       {QStringLiteral("material"), state.choice(kRivetMaterial)}});
  }
  fields.insert(kHole, hole);
  if (state.checked(kScrews)) {
    QJsonObject hardware{{kScrew, state.choice(kScrew)},
                         {kWasher, state.checked(kWasher)},
                         {kNut, state.checked(kNut)}};
    if (cmd::nonZero(state, kLength)) {
      hardware.insert(kLength, state.value(kLength));
    }
    fields.insert(QStringLiteral("hardware"), hardware);
  }
  return fields;
}

// build_mount's (or build_mount_preview's) whole request; none, with the
// reason, while a pick is missing.
std::optional<QJsonObject> mountRequest(const CommandState& state, const CommandContext& model, QString& problem) {
  const QString component = mountedComponent(state, model);
  if (component.isEmpty()) {
    problem = QObject::tr("Click the component to mount.");
    return std::nullopt;
  }
  if (state.items(kSide).isEmpty()) {
    problem = QObject::tr("Click a side of a profile to mount it on.");
    return std::nullopt;
  }
  std::optional<QJsonObject> at = build::atOf(kSide, state, model, problem);
  if (!at) {
    return std::nullopt;
  }
  at->insert(QStringLiteral("offset"), state.expression(kOffset));
  at->insert(QStringLiteral("from"), state.choice(kFrom));
  QJsonObject request = mountFields(state);
  request.insert(kComponent, component);
  request.insert(QStringLiteral("at"), *at);
  return request;
}

// Whether a slot lies under a hole of the component on the picked side, as
// the model's preview finds it (each hole's `over_slot`, with no hole cut
// and no hardware); false while a pick is missing or the preview fails
// (the model then says what is wrong when the mount is previewed).
bool slotUnderHoles(const CommandState& state, const CommandContext& model) {
  QString problem;
  std::optional<QJsonObject> request = mountRequest(state, model, problem);
  if (!request) {
    return false;
  }
  request->insert(kHole, QJsonObject{{QStringLiteral("kind"), QStringLiteral("none")}});
  request->remove(QStringLiteral("hardware"));
  request->insert(QStringLiteral("query"), QStringLiteral("build_mount_preview"));
  QJsonObject answer;
  try {
    answer = model.queryObject(*request);
  } catch (const std::exception&) {
    return false;
  }
  for (const QJsonValue& value : answer.value(QStringLiteral("holes")).toArray()) {
    if (value.toObject().value(QStringLiteral("over_slot")).toBool()) {
      return true;
    }
  }
  return false;
}

// The setup's request: the face and the holes picked on the component.
QJsonObject setupRequest(const CommandState& state, const QString& component) {
  QJsonArray holes;
  for (const SelectionItem& item : state.items(kHoles)) {
    holes.append(item.reference());
  }
  const Selection face = state.items(kFace);
  return QJsonObject{{QStringLiteral("cmd"), QStringLiteral("build_mount_setup")},
                     {kComponent, component},
                     {QStringLiteral("face"), face.isEmpty() ? QJsonValue() : face.first().reference()},
                     {QStringLiteral("holes"), holes}};
}

// The holes of the mount face (all of them, or those of the first picked
// hole's diameter) marked, for the setup.
std::vector<PreviewMarker> setupMarkers(const CommandState& state, const CommandContext& model, int& count) {
  std::vector<PreviewMarker> markers;
  count = 0;
  const QString component = mountedComponent(state, model);
  const Selection face = state.items(kFace);
  if (component.isEmpty() || face.isEmpty()) {
    return markers;
  }
  QJsonObject query{{QStringLiteral("query"), QStringLiteral("build_mount_holes")},
                    {kComponent, component},
                    {QStringLiteral("face"), face.first().reference()}};
  const Selection holes = state.items(kHoles);
  if (!holes.isEmpty()) {
    query.insert(QStringLiteral("like"), holes.first().reference());
  }
  QJsonObject answer;
  try {
    answer = model.queryObject(query);
  } catch (const std::exception&) {
    return markers;
  }
  for (const QJsonValue& value : answer.value(QStringLiteral("holes")).toArray()) {
    const QJsonObject hole = value.toObject();
    if (const std::optional<gp_Pnt> point = pointFrom(hole.value(QStringLiteral("world")))) {
      markers.push_back({QStringLiteral("Ø%1").arg(cmd::number(std::round(hole.value(QStringLiteral("diameter")).toDouble() * 100.0) / 100.0)),
                         *point});
      ++count;
    }
  }
  return markers;
}

std::vector<PreviewMarker> markersOfReport(const QJsonObject& report) {
  std::vector<PreviewMarker> markers;
  for (const QJsonValue& value : report.value(QStringLiteral("markers")).toArray()) {
    const QJsonObject marker = value.toObject();
    if (const std::optional<gp_Pnt> point = pointFrom(marker.value(QStringLiteral("point")))) {
      markers.push_back({str(marker, "label"), *point});
    }
  }
  return markers;
}

QJsonArray markersJson(const std::vector<PreviewMarker>& markers) {
  QJsonArray out;
  for (const PreviewMarker& marker : markers) {
    out.append(QJsonObject{{QStringLiteral("label"), marker.label}, {QStringLiteral("point"), build::pointJson(marker.point)}});
  }
  return out;
}

// A hole of the preview in words: "Hole 1: tapped M5, screw 16 mm".
QString holeText(const QJsonObject& hole, int k) {
  const QString kind = str(hole, "kind");
  QString what;
  if (kind == QStringLiteral("drill")) {
    what = QObject::tr("drilled Ø%1 mm").arg(cmd::number(std::round(hole.value(QStringLiteral("drill")).toDouble() * 100.0) / 100.0));
  } else if (kind == QStringLiteral("tapped")) {
    what = QObject::tr("tapped %1").arg(str(hole, "thread"));
  } else if (kind == QStringLiteral("slot_nut")) {
    what = QObject::tr("a slot nut, no hole");
  } else if (kind == kRivetNut) {
    const QJsonObject nut = hole.value(kRivetNut).toObject();
    what = QObject::tr("a rivet nut %1 for a %2 mm wall (grip %3 mm) in a Ø%4 mm hole")
               .arg(str(nut, "size"))
               .arg(cmd::number(std::round(nut.value(QStringLiteral("wall")).toDouble() * 100.0) / 100.0))
               .arg(str(nut, "grip"))
               .arg(cmd::number(std::round(hole.value(QStringLiteral("drill")).toDouble() * 100.0) / 100.0));
  } else {
    what = QObject::tr("no hole");
  }
  QString line = QObject::tr("Hole %1: %2").arg(k).arg(what);
  if (hole.value(QStringLiteral("screw_length")).isDouble()) {
    line += QObject::tr(", screw %1 mm").arg(cmd::number(hole.value(QStringLiteral("screw_length")).toDouble()));
  }
  return line;
}

} // namespace

CommandDef buildMountCommand(DocumentHost& host, const CommandContext& context) {
  CommandDef def;
  def.id = QStringLiteral("build.mount");
  def.name = QObject::tr("Mount Component");
  def.icon = QStringLiteral("build-mount");
  // Hidden in the UI until mitcad#4374 makes it usable (mitcad#4451, owner
  // 12.12.2026; shown again only when the owner says so): it runs by its id
  // (the UI test driver, live MCP's ui_command). To show it again, remove
  // this line and put `{"command": "build.mount", "button": true}` back
  // after build.connector in default.json's Build CONNECT group (out of
  // `unplaced`), and the user guide's "Mount Component" section back.
  def.hiddenInUi = true;
  def.tooltip = QObject::tr("Puts any component on a profile and cuts its holes into the profile");
  def.keywords = {QStringLiteral("mount"),   QStringLiteral("bracket"), QStringLiteral("motor"),
                  QStringLiteral("plate"),   QStringLiteral("holes"),   QStringLiteral("screws"),
                  QStringLiteral("profile"), QStringLiteral("build")};
  def.inputs = {
      // Where the component comes from (mitcad#4374): the design, a library
      // part inserted as a copy, or a download of Component from Web; the
      // inserted one is then the Component, set up in this panel.
      choiceInput(kSource, QObject::tr("Source"), kSources, kSourceDesign)
          .withOnChange([&host](CommandState& state, const CommandContext& model) {
            const QString source = state.choice(kSource);
            if (source == kSourceDesign) {
              return;
            }
            state.setChoice(kSource, kSourceDesign);
            if (source == QStringLiteral("web")) {
              host.openComponentWebForMount();
              return;
            }
            const QString path = host.insertLibraryCopyForMount();
            if (path.isEmpty()) {
              return;
            }
            SelectionItem item;
            item.kind = SelectKind::Component;
            item.occurrence = path;
            item.owner = build::componentAt(path, model);
            state.setItems(kComponent, Selection{item});
            noteSetup(item, state, model);
          })
          .withTooltip(QObject::tr("In the design: click it; From Library… and From Web… bring one in first")),
      selectionInput(kComponent, QObject::tr("Component"), SelectKind::Body | SelectKind::Face | SelectKind::Component,
                     0, 1)
          .withOnPick([](const SelectionItem& item, CommandState& state,
                         const CommandContext& model) { noteSetup(item, state, model); },
                      false) // not kept: once full, the next click goes to the profile's side
          .withTooltip(QObject::tr("Click the component to mount: a bracket, a motor, a plate")),
      selectionInput(kFace, QObject::tr("Mount Face"), SelectKind::Face, 0, 1)
          .withVisible([](const CommandState& state) { return !state.checked(kHasSetup); })
          .withTooltip(QObject::tr("Its flat face that lies on the profile; only when it has no mount setup yet")),
      selectionInput(kHoles, QObject::tr("Mount Holes"), SelectKind::Edge | SelectKind::Face, 0, 64)
          .withVisible([](const CommandState& state) { return !state.checked(kHasSetup); })
          .withTooltip(QObject::tr("Its holes on that face: a rim or a hole's wall; the holes of its size are marked")),
      selectionInput(kSide, QObject::tr("Profile Side"), SelectKind::Face, 0, 1)
          .withOnPick([](const SelectionItem& item, CommandState& state, const CommandContext& model) {
            build::recordPick(kSide, item, state, model);
            // Rivet nut is offered where no slot lies under the holes.
            const bool slot = slotUnderHoles(state, model);
            state.setChecked(kSideHasSlot, slot);
            if (slot && rivetNuts(state)) {
              state.setChoice(kHole, QStringLiteral("auto"));
            }
            qDebug().noquote() << QStringLiteral("Mount Component: %1 under the holes")
                                      .arg(slot ? QStringLiteral("a slot") : QStringLiteral("no slot"));
          })
          .withShiftClickApplies()
          .withTooltip(QObject::tr("Click a side of a profile; Shift+click mounts at once")),
      choiceInput(kFrom, QObject::tr("From"), kFroms, QStringLiteral("a")),
      valueInput(kOffset, QObject::tr("Offset"), ValueKind::Length, QStringLiteral("0 mm"))
          .withTooltip(QObject::tr("Along the profile, to the component's near side from End A or End B")),
      valueInput(kAcross, QObject::tr("Across"), ValueKind::Length, QStringLiteral("0 mm"))
          .withTooltip(QObject::tr("Across the side from its middle")),
      choiceInput(kRotate, QObject::tr("Rotate"), kTurns, QStringLiteral("0")),
      checkInput(kFlip, QObject::tr("Flip"))
          .withTooltip(QObject::tr("End for end along the profile")),
      choiceInput(kHole, QObject::tr("Profile Hole"), kHoleKinds, QStringLiteral("auto"))
          .withChoices(holeKinds)
          .withTooltip(QObject::tr("Auto: a slot nut where the hole is over a slot, else a drilled hole; "
                                   "Rivet nut: in a tube's wall")),
      choiceInput(kRivetHead, QObject::tr("Head"), kRivetHeads, QStringLiteral("flat"))
          .withVisible(rivetNuts)
          .withTooltip(QObject::tr("The rivet nut's head: a flat collar or a thin reduced one")),
      choiceInput(kRivetMaterial, QObject::tr("Material"), kRivetMaterials, QStringLiteral("steel"))
          .withVisible(rivetNuts),
      choiceInput(kDepth, QObject::tr("Depth"), kDepths, QStringLiteral("first_wall"))
          .withVisible([](const CommandState& state) { return !rivetNuts(state); }),
      valueInput(kDistance, QObject::tr("Distance"), ValueKind::Length, QStringLiteral("10 mm"))
          .withVisible([](const CommandState& state) { return !rivetNuts(state); }),
      checkInput(kScrews, QObject::tr("Screws"))
          .withTooltip(QObject::tr("Library screws in the holes, their length chosen for the component and hole")),
      choiceInput(kScrew, QObject::tr("Screw"), kScrewKinds, QStringLiteral("iso4762")),
      checkInput(kWasher, QObject::tr("Washer"), true),
      checkInput(kNut, QObject::tr("Nut"))
          .withTooltip(QObject::tr("A nut behind a drilled hole")),
      valueInput(kLength, QObject::tr("Screw Length"), ValueKind::Length, QStringLiteral("0 mm"))
          .withTooltip(QObject::tr("0: the next standard length up from what the screw needs")),
  };
  def.enabled = [&context] { return build::hasBuildParts(context); };
  def.okLabel = QObject::tr("Mount");
  // Mount places one and the panel stays for the next; Close ends it.
  def.repeats = true;
  def.previewMarkers = markersOfReport;
  def.inspect = [](const CommandState& state, const CommandContext& model) {
    Inspection result;
    int found = 0;
    const std::vector<PreviewMarker> setup = setupMarkers(state, model, found);
    if (needsSetup(state)) {
      result.report = {{QStringLiteral("markers"), markersJson(setup)}};
      if (state.items(kHoles).isEmpty()) {
        result.viewHint = QObject::tr("Click one of its holes on that face: all holes of its size are marked");
        result.error = QObject::tr("Pick the component's mount holes.");
        result.asks = true;
        result.log = QStringLiteral("setup: face, %1 hole(s) on it").arg(found);
        return result;
      }
    }
    QString problem;
    const std::optional<QJsonObject> request = mountRequest(state, model, problem);
    if (!request) {
      result.viewHint = problem;
      result.error = problem;
      result.asks = true;
      result.log = QStringLiteral("waiting: %1").arg(problem);
      return result;
    }
    if (needsSetup(state)) {
      // The setup is made by Mount, before the mount: the holes marked.
      result.text = QObject::tr("%n mount hole(s) picked: Mount sets the component up and mounts it.", "",
                                static_cast<int>(state.items(kHoles).size()));
      result.log = QStringLiteral("setup with %1 hole(s); mount on %2")
                       .arg(state.items(kHoles).size())
                       .arg(str(request->value(QStringLiteral("at")).toObject(), "occurrence"));
      return result;
    }
    QJsonObject query = *request;
    query.insert(QStringLiteral("query"), QStringLiteral("build_mount_preview"));
    QJsonObject answer;
    try {
      answer = model.queryObject(query);
    } catch (const std::exception& error) {
      result.error = errorText(error);
      result.log = QStringLiteral("not previewed: %1").arg(modelText(error));
      return result;
    }
    QStringList lines;
    QStringList logged;
    std::vector<PreviewMarker> markers;
    int k = 0;
    for (const QJsonValue& value : answer.value(QStringLiteral("holes")).toArray()) {
      const QJsonObject hole = value.toObject();
      ++k;
      lines << holeText(hole, k);
      logged << QStringLiteral("%1 %2%3").arg(str(hole, "kind"), str(hole, "size"),
                                              hole.value(QStringLiteral("screw_length")).isDouble()
                                                  ? QStringLiteral(" x%1").arg(hole.value(QStringLiteral("screw_length")).toDouble())
                                                  : QString());
      const QJsonObject at = hole.value(QStringLiteral("at")).toObject();
      if (const std::optional<gp_Pnt> point = pointFrom(at.value(QStringLiteral("origin")))) {
        markers.push_back({QString::number(k), *point});
      }
    }
    for (const QJsonValue& warning : answer.value(QStringLiteral("warnings")).toArray()) {
      lines << warning.toString().toHtmlEscaped();
    }
    result.report = {{QStringLiteral("markers"), markersJson(markers)}};
    result.text = lines.join(QStringLiteral("<br>"));
    result.log = QStringLiteral("mount %1 on %2 %3 from %4 %5: %6")
                     .arg(str(answer, "name"), str(answer, "side"), state.expression(kOffset), state.choice(kFrom))
                     .arg(answer.value(QStringLiteral("offset")).toDouble())
                     .arg(logged.join(QStringLiteral(", ")));
    return result;
  };
  def.apply = [&host](CommandState& state, const CommandContext& model) {
    QString problem;
    const std::optional<QJsonObject> request = mountRequest(state, model, problem);
    if (!request) {
      host.showStatus(problem, NoticeLevel::Error);
      return false;
    }
    const QString component = str(*request, "component");
    if (needsSetup(state)) {
      if (state.items(kFace).isEmpty() || state.items(kHoles).isEmpty()) {
        host.showStatus(QObject::tr("Pick the component's mount face and its mount holes."), NoticeLevel::Error);
        return false;
      }
      QJsonObject setup;
      if (!host.runModelCommand(setupRequest(state, component), &setup)) {
        return false;
      }
      qInfo().noquote() << QStringLiteral("Mount Component: set up %1 with %2 hole(s)")
                               .arg(component)
                               .arg(setup.value(QStringLiteral("holes")).toArray().size());
      state.setItems(kFace, Selection());
      state.setItems(kHoles, Selection());
    }
    QJsonObject command = *request;
    command.insert(QStringLiteral("cmd"), QStringLiteral("build_mount"));
    QJsonObject answer;
    if (!host.runModelCommand(command, &answer)) {
      return false;
    }
    qInfo().noquote() << QStringLiteral("Mount Component: %1 mounted, %2 hole(s), %3 hardware")
                             .arg(str(answer, "component"))
                             .arg(answer.value(QStringLiteral("holes")).toArray().size())
                             .arg(answer.value(QStringLiteral("hardware")).toArray().size());
    // The next component starts afresh.
    state.setItems(kComponent, Selection());
    state.setItems(kSide, Selection());
    return true;
  };
  return def;
}

namespace {

// The Replace Component waiting for its replacement's mount setup.
PendingMountReplace& pendingReplace() {
  static PendingMountReplace pending;
  return pending;
}

QJsonObject checkpointCommand(const QString& name, const QString& token) {
  return QJsonObject{{QStringLiteral("cmd"), name}, {QStringLiteral("token"), token}};
}

// Takes the pending replace's preview back: the old component stays.
void takeBackPending(DocumentHost& host) {
  PendingMountReplace& pending = pendingReplace();
  if (pending.token.isEmpty()) {
    return;
  }
  host.runModelCommand(checkpointCommand(QStringLiteral("restore_command"), pending.token));
  host.runModelCommand(checkpointCommand(QStringLiteral("discard_command"), pending.token));
  qInfo().noquote() << QStringLiteral("Mount Setup: the replacement by %1 taken back").arg(pending.name);
  pending = PendingMountReplace();
}

} // namespace

void setPendingMountReplace(const PendingMountReplace& pending) {
  pendingReplace() = pending;
}

CommandDef buildMountSetupCommand(DocumentHost& host, const CommandContext& context) {
  (void)context;
  CommandDef def;
  def.id = QStringLiteral("build.mount_setup");
  def.name = QObject::tr("Mount Setup");
  def.icon = QStringLiteral("build-mount");
  // Hidden in the UI with Mount Component (mitcad#4451; shown again only when
  // the owner says so): remove this line together with build.mount's.
  def.hiddenInUi = true;
  def.tooltip = QObject::tr("Picks the face and holes a replacement is mounted by, then replaces");
  def.keywords = {QStringLiteral("mount"), QStringLiteral("setup"), QStringLiteral("replace"),
                  QStringLiteral("holes")};
  def.inputs = {
      selectionInput(kFace, QObject::tr("Mount Face"), SelectKind::Face, 1, 1)
          .withTooltip(QObject::tr("The replacement's flat face that lies on the profile")),
      selectionInput(kHoles, QObject::tr("Mount Holes"), SelectKind::Edge | SelectKind::Face, 1, 64)
          .withTooltip(QObject::tr("Its holes on that face: a rim or a hole's wall; the holes of its size are marked")),
  };
  def.enabled = [] { return !pendingReplace().token.isEmpty(); };
  def.okLabel = QObject::tr("Replace");
  def.previewMarkers = markersOfReport;
  def.inspect = [](const CommandState& state, const CommandContext& model) {
    Inspection result;
    const PendingMountReplace& pending = pendingReplace();
    const Selection face = state.items(kFace);
    if (face.isEmpty()) {
      result.viewHint = QObject::tr("Click the face of %1 that lies on the profile").arg(pending.name);
      result.error = QObject::tr("Pick the replacement's mount face.");
      result.asks = true;
      result.log = QStringLiteral("waiting: the face of %1").arg(pending.component);
      return result;
    }
    // The holes of the face marked, after one pick those of its size.
    QJsonObject query{{QStringLiteral("query"), QStringLiteral("build_mount_holes")},
                      {kComponent, pending.component},
                      {QStringLiteral("face"), face.first().reference()}};
    const Selection holes = state.items(kHoles);
    if (!holes.isEmpty()) {
      query.insert(QStringLiteral("like"), holes.first().reference());
    }
    std::vector<PreviewMarker> markers;
    try {
      const QJsonObject answer = model.queryObject(query);
      for (const QJsonValue& value : answer.value(QStringLiteral("holes")).toArray()) {
        const QJsonObject hole = value.toObject();
        if (const std::optional<gp_Pnt> point = pointFrom(hole.value(QStringLiteral("world")))) {
          markers.push_back({QStringLiteral("Ø%1").arg(cmd::number(
                                 std::round(hole.value(QStringLiteral("diameter")).toDouble() * 100.0) / 100.0)),
                             *point});
        }
      }
    } catch (const std::exception& error) {
      result.error = errorText(error);
      result.log = QStringLiteral("refused: %1").arg(modelText(error));
      return result;
    }
    result.report = {{QStringLiteral("markers"), markersJson(markers)}};
    if (holes.isEmpty()) {
      result.viewHint = QObject::tr("Click one of its holes on that face: all holes of its size are marked");
      result.error = QObject::tr("Pick the replacement's mount holes.");
      result.asks = true;
      result.log = QStringLiteral("setup: face, %1 hole(s) on it").arg(markers.size());
      return result;
    }
    result.text = QObject::tr("%n mount hole(s) picked: Replace sets %1 up and cuts its holes again.", "",
                              static_cast<int>(holes.size()))
                      .arg(pending.name);
    result.log = QStringLiteral("setup of %1 with %2 hole(s)").arg(pending.component).arg(holes.size());
    return result;
  };
  def.apply = [&host](CommandState& state, const CommandContext& model) {
    (void)model;
    PendingMountReplace& pending = pendingReplace();
    if (pending.token.isEmpty()) {
      host.showStatus(QObject::tr("No replacement is waiting for its mount setup."), NoticeLevel::Error);
      return false;
    }
    const Selection face = state.items(kFace);
    const Selection holes = state.items(kHoles);
    if (face.isEmpty() || holes.isEmpty()) {
      host.showStatus(QObject::tr("Pick the replacement's mount face and its mount holes."), NoticeLevel::Error);
      return false;
    }
    QJsonArray picked;
    for (const SelectionItem& item : holes) {
      picked.append(item.reference());
    }
    QJsonObject replace = pending.command;
    replace.insert(QStringLiteral("mount_setup"),
                   QJsonObject{{QStringLiteral("face"), face.first().reference()}, {QStringLiteral("holes"), picked}});
    // Back to before the preview, then replaced again with the setup: one
    // undo step. The replacement's bodies come in with the same uids.
    host.runModelCommand(checkpointCommand(QStringLiteral("restore_command"), pending.token));
    QJsonObject answer;
    if (!host.runModelCommand(replace, &answer)) {
      const QString error = host.lastError();
      // The preview again, for other picks.
      host.runModelCommand(pending.command);
      host.showStatus(mitcad::modelMessage(error), NoticeLevel::Error);
      qInfo().noquote() << QStringLiteral("Mount Setup: refused: %1").arg(error);
      return false;
    }
    host.runModelCommand(checkpointCommand(QStringLiteral("discard_command"), pending.token));
    qInfo().noquote() << QStringLiteral("Mount Setup: %1 set up with %2 hole(s) and replaced")
                             .arg(pending.name)
                             .arg(holes.size());
    pending = PendingMountReplace();
    return true;
  };
  // Cancel (or a panel discarded) keeps the old component.
  def.ended = [&host](bool committed) {
    if (!committed) {
      takeBackPending(host);
    }
  };
  return def;
}

} // namespace mitcad
