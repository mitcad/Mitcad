// SPDX-License-Identifier: MIT
// Forms (mitcad#1757; reference/sweeps-surfaces.md "Form: subdivision surfaces from a
// control cage", app/COMMANDS.md "Form"):
//
// - Form (the SOLID tab's CREATE menu, a section of its own): a new Form
//   from a box, a cylinder, a sphere, a plane or a planar face, with its
//   sizes, divisions, a symmetry plane and its operation (New Body, Join,
//   Cut, Intersect with its Objects, New Component). Its preview is `form.create`
//   applied and taken back (CommandDef::sketchCommand, previewAsNew), OK
//   keeps it as one undo step.
// - Edit Form (no button: a Form's double-click in the timeline or the
//   Browser, Edit Feature; MainWindow::editForm): the cage drawn over the
//   view (view/FormCageOverlay.hpp), its faces, edges or vertices picked
//   there, and one edit at a time chosen in the panel, previewed as the
//   edited cage and its limit surface's outline (`form.*` with `preview`,
//   the lines over the view) and applied by Apply (Enter) as one undo step
//   (CommandDef::apply, repeats): Transform (the default, mitcad#5529:
//   Free Move's arrows and rings and plane squares at once, and a square
//   scale knob on each axis, mitcad#8224; scaled, turned and moved as one
//   edit, `form.transform`, applied when a handle is let go), Move, Rotate and Scale with their
//   handles, Extrude Faces, Slide Edge (mitcad#7440: an edge or a loop
//   along the cage's edges beside it, `form.slide`), Insert Edge Loop,
//   Delete Edge Loop, Crease
//   (sharp or semi-sharp), Uncrease, Delete Faces, Symmetry (about X, Y,
//   Z or a picked plane), Fill Hole and Bridge (mitcad#1941; also the
//   view's context menu and the command search while the panel is open:
//   MainWindowForm.cpp); a vertex dragged in the view is put there at
//   once, one undo step too (mitcad#1810). Close keeps the edits; Undo Last
//   Edit and Undo All Edits take this panel's edits back. Display Box
//   (mitcad#5525) leaves the Form's body out and shades the cage's faces,
//   the preview the cage alone; Smooth draws as before. Tab over the view
//   steps it (mitcad#7440).
#include <algorithm>
#include <cmath>
#include <cstddef>
#include <exception>
#include <functional>
#include <initializer_list>
#include <limits>
#include <memory>
#include <optional>
#include <utility>
#include <vector>

#include <QCoreApplication>
#include <QHash>
#include <QJsonArray>
#include <QJsonDocument>
#include <QJsonObject>
#include <QKeySequence>
#include <QObject>
#include <QSettings>
#include <QString>
#include <QVector>
#include <QtLogging>

#include <gp_Dir.hxx>
#include <gp_Pnt.hxx>
#include <gp_Trsf.hxx>
#include <gp_Vec.hxx>
#include <gp_XYZ.hxx>

#include "../browser/DocumentHost.hpp"
#include "../framework/CommandRegistry.hpp"
#include "../framework/KeyNames.hpp"
#include "../mcp/LogNames.hpp"
#include "CommandFactories.hpp"
#include "CommandSupport.hpp"
#include "Commands.hpp"
#include "FormCage.hpp"
#include "MoveDragMotion.hpp"

namespace mitcad {
namespace cmd {
namespace {

// --- Form (a new one)

const QString kStart = QStringLiteral("start");
const QString kFace = QStringLiteral("face");

bool startsFrom(const CommandState& state, std::initializer_list<const char*> kinds) {
  const QString start = state.choice(kStart);
  for (const char* kind : kinds) {
    if (start == QLatin1String(kind)) {
      return true;
    }
  }
  return false;
}

// A size the primitive needs: positive, else why not.
bool positiveSize(const CommandState& state, const QString& key, const QString& label, Built& error) {
  const double value = state.value(key);
  if (!std::isfinite(value) || value <= 0.0) {
    error = Built::failure(QObject::tr("%1 must be more than zero.").arg(label), key);
    return false;
  }
  return true;
}

// A count of divisions: a whole number from `least`.
std::optional<int> divisions(const CommandState& state, const QString& key, int least) {
  const double value = state.value(key);
  if (!std::isfinite(value) || value < least || std::abs(value - std::round(value)) > 1e-9 || value > 64) {
    return std::nullopt;
  }
  return static_cast<int>(std::lround(value));
}

QJsonArray centerJson(const CommandState& state) {
  QJsonArray center;
  for (const char* key : {"center_x", "center_y", "center_z"}) {
    const double value = state.value(QString::fromLatin1(key));
    center.append(std::isfinite(value) ? value : 0.0);
  }
  return center;
}

// For agents and UI tests: the bodies a Form joined, cut or intersected
// (its Objects; every body when none were picked), as the model has them
// now (mitcad#1810).
void logOperationBodies(const CommandState& state, const CommandContext& context, const QString& operation) {
  const QJsonArray participants = bodyUids(state.items(QStringLiteral("objects")));
  QJsonArray bodies;
  try {
    bodies = context.query({{QStringLiteral("query"), QStringLiteral("bodies")}, {QStringLiteral("properties"), true}})
                 .toArray();
  } catch (const std::exception&) {
    return;
  }
  for (const QJsonValue& value : bodies) {
    const QJsonObject body = value.toObject();
    const QString uid = body.value(QStringLiteral("uid")).toString();
    if (!participants.isEmpty() && !participants.contains(QJsonValue(uid))) {
      continue;
    }
    qDebug().noquote() << QStringLiteral("Form %1: body %2 %3, volume %4 mm3, %5 faces")
                              .arg(operation, uid, body.value(QStringLiteral("kind")).toString())
                              .arg(body.value(QStringLiteral("volume")).toDouble(), 0, 'f', 3)
                              .arg(body.value(QStringLiteral("faces")).toInt());
  }
}

} // namespace

CommandDef formCommand(const CommandContext& context) {
  Q_UNUSED(context);
  CommandDef def;
  def.id = QStringLiteral("solid.form");
  def.name = QObject::tr("Form");
  def.icon = QStringLiteral("form");
  def.tooltip = QObject::tr("A smooth body shaped by a control cage that you edit");
  def.keywords = {QStringLiteral("subdivision"), QStringLiteral("cage"), QStringLiteral("organic"),
                  QStringLiteral("smooth"), QStringLiteral("freeform"), QStringLiteral("sculpt")};
  // form.create applied for the preview and taken back; OK keeps it.
  def.sketchCommand = true;
  def.previewAsNew = true;
  def.makesFeature = QStringLiteral("form"); // named in the panel (mitcad#6699)
  const auto boxOrPlane = [](const CommandState& state) { return startsFrom(state, {"box", "plane"}); };
  const auto rounded = [](const CommandState& state) { return startsFrom(state, {"cylinder", "sphere"}); };
  const auto tall = [](const CommandState& state) { return startsFrom(state, {"box", "cylinder"}); };
  const auto onFace = [](const CommandState& state) { return startsFrom(state, {"face"}); };
  const auto placed = [](const CommandState& state) { return !startsFrom(state, {"face"}); };
  def.inputs = {
      choiceInput(kStart, QObject::tr("Start From"),
                  {{QStringLiteral("box"), QStringLiteral("Box")},
                   {QStringLiteral("cylinder"), QStringLiteral("Cylinder")},
                   {QStringLiteral("sphere"), QStringLiteral("Sphere")},
                   {QStringLiteral("plane"), QStringLiteral("Plane")},
                   {QStringLiteral("face"), QStringLiteral("Face")}},
                  QStringLiteral("box"))
          .withTooltip(QObject::tr("The cage the Form starts from")),
      selectionInput(kFace, QObject::tr("Face"), SelectKind::Face, 1, 1)
          .withAccepts([](const SelectionItem& item) { return isPlanar(item); })
          .withoutMeshes()
          .withVisible(onFace)
          .withTooltip(QObject::tr("A planar face: its outline is the cage")),
      valueInput(QStringLiteral("thickness"), QObject::tr("Thickness"), ValueKind::Length, QStringLiteral("0 mm"))
          .withVisible(onFace)
          .withTooltip(QObject::tr("0 makes a surface on the face; more makes a solid standing on it")),
      valueInput(QStringLiteral("length"), QObject::tr("Length"), ValueKind::Length, QStringLiteral("40 mm"))
          .withStepMinimum(0.0, true)
          .withTooltip(QObject::tr("The cage's size along X"))
          .withVisible(boxOrPlane),
      valueInput(QStringLiteral("width"), QObject::tr("Width"), ValueKind::Length, QStringLiteral("40 mm"))
          .withStepMinimum(0.0, true)
          .withTooltip(QObject::tr("The cage's size along Y"))
          .withVisible(boxOrPlane),
      valueInput(QStringLiteral("height"), QObject::tr("Height"), ValueKind::Length, QStringLiteral("40 mm"))
          .withStepMinimum(0.0, true)
          .withTooltip(QObject::tr("The cage's size along Z, a cylinder's axis"))
          .withVisible(tall),
      valueInput(QStringLiteral("diameter"), QObject::tr("Diameter"), ValueKind::Length, QStringLiteral("40 mm"))
          .withStepMinimum(0.0, true)
          .withTooltip(QObject::tr("The cylinder's or sphere's diameter"))
          .withVisible(rounded),
      valueInput(QStringLiteral("divisions"), QObject::tr("Divisions"), ValueKind::Unitless, QStringLiteral("2"))
          .withStepMinimum(1.0)
          .withVisible(placed)
          .withTooltip(QObject::tr("How many cage faces along each side; a cylinder's rows")),
      valueInput(QStringLiteral("around"), QObject::tr("Around"), ValueKind::Unitless, QStringLiteral("8"))
          .withStepMinimum(3.0)
          .withVisible([](const CommandState& state) { return startsFrom(state, {"cylinder"}); })
          .withTooltip(QObject::tr("How many cage faces round the cylinder")),
      valueInput(QStringLiteral("center_x"), QObject::tr("Center X"), ValueKind::Length, QStringLiteral("0 mm"))
          .withTooltip(QObject::tr("Where the cage's center is along X from the origin"))
          .withVisible(placed),
      valueInput(QStringLiteral("center_y"), QObject::tr("Center Y"), ValueKind::Length, QStringLiteral("0 mm"))
          .withTooltip(QObject::tr("Where the cage's center is along Y from the origin"))
          .withVisible(placed),
      valueInput(QStringLiteral("center_z"), QObject::tr("Center Z"), ValueKind::Length, QStringLiteral("0 mm"))
          .withTooltip(QObject::tr("Where the cage's center is along Z from the origin"))
          .withVisible(placed),
      choiceInput(QStringLiteral("symmetry"), QObject::tr("Symmetry"),
                  {{QStringLiteral("none"), QStringLiteral("None")},
                   {QStringLiteral("x"), QStringLiteral("X")},
                   {QStringLiteral("y"), QStringLiteral("Y")},
                   {QStringLiteral("z"), QStringLiteral("Z")}},
                  QStringLiteral("none"))
          .withVisible(placed)
          .withTooltip(QObject::tr("A mirror plane through the center: an edit on one side is mirrored on the other")),
  };
  // New Body, Join, Cut, Intersect (with the Objects they work on) and New
  // Component, as the other body features (mitcad#1810).
  def.inputs += operationInputs();

  def.build = [](const CommandState& state, const CommandContext&) -> Built {
    Built error;
    QJsonObject primitive;
    const QString start = state.choice(kStart);
    const std::optional<int> parts = divisions(state, QStringLiteral("divisions"), 1);
    if (start != QStringLiteral("face") && !parts) {
      return Built::failure(QObject::tr("Divisions must be a whole number from 1 to 64."), QStringLiteral("divisions"));
    }
    if (start == QStringLiteral("box")) {
      if (!positiveSize(state, QStringLiteral("length"), QObject::tr("Length"), error) ||
          !positiveSize(state, QStringLiteral("width"), QObject::tr("Width"), error) ||
          !positiveSize(state, QStringLiteral("height"), QObject::tr("Height"), error)) {
        return error;
      }
      primitive = {{QStringLiteral("type"), QStringLiteral("box")},
                   {QStringLiteral("size"), QJsonArray{state.value(QStringLiteral("length")),
                                                       state.value(QStringLiteral("width")),
                                                       state.value(QStringLiteral("height"))}},
                   {QStringLiteral("segments"), QJsonArray{*parts, *parts, *parts}}};
    } else if (start == QStringLiteral("cylinder")) {
      const std::optional<int> around = divisions(state, QStringLiteral("around"), 3);
      if (!around) {
        return Built::failure(QObject::tr("Around must be a whole number from 3 to 64."), QStringLiteral("around"));
      }
      if (!positiveSize(state, QStringLiteral("diameter"), QObject::tr("Diameter"), error) ||
          !positiveSize(state, QStringLiteral("height"), QObject::tr("Height"), error)) {
        return error;
      }
      primitive = {{QStringLiteral("type"), QStringLiteral("cylinder")},
                   {QStringLiteral("diameter"), state.value(QStringLiteral("diameter"))},
                   {QStringLiteral("height"), state.value(QStringLiteral("height"))},
                   {QStringLiteral("segments"), *around},
                   {QStringLiteral("rows"), *parts}};
    } else if (start == QStringLiteral("sphere")) {
      if (!positiveSize(state, QStringLiteral("diameter"), QObject::tr("Diameter"), error)) {
        return error;
      }
      primitive = {{QStringLiteral("type"), QStringLiteral("sphere")},
                   {QStringLiteral("diameter"), state.value(QStringLiteral("diameter"))},
                   {QStringLiteral("segments"), *parts}};
    } else if (start == QStringLiteral("plane")) {
      if (!positiveSize(state, QStringLiteral("length"), QObject::tr("Length"), error) ||
          !positiveSize(state, QStringLiteral("width"), QObject::tr("Width"), error)) {
        return error;
      }
      primitive = {{QStringLiteral("type"), QStringLiteral("plane")},
                   {QStringLiteral("size"), QJsonArray{state.value(QStringLiteral("length")),
                                                       state.value(QStringLiteral("width"))}},
                   {QStringLiteral("segments"), QJsonArray{*parts, *parts}}};
    } else {
      const Selection& faces = state.items(kFace);
      if (faces.isEmpty()) {
        return Built::failure(QObject::tr("Pick a planar face."), kFace);
      }
      const SelectionItem& face = faces.first();
      if (!face.occurrence.isEmpty()) {
        // form.create links no occurrence: the face's own component only.
        return Built::failure(QObject::tr("Pick a face of the active component's own bodies."), kFace);
      }
      primitive = {{QStringLiteral("type"), QStringLiteral("face")},
                   {QStringLiteral("body"), face.owner},
                   {QStringLiteral("face"), face.name}};
      const double thickness = state.value(QStringLiteral("thickness"));
      if (std::isfinite(thickness) && thickness > 0.0) {
        primitive.insert(QStringLiteral("thickness"), thickness);
      } else if (!std::isfinite(thickness) || thickness < 0.0) {
        return Built::failure(QObject::tr("Thickness must be zero or more."), QStringLiteral("thickness"));
      }
    }
    QJsonObject command{{QStringLiteral("cmd"), QStringLiteral("form.create")},
                        {QStringLiteral("primitive"), primitive}};
    addOperation(command, state); // `operation`, and `participants` for Join, Cut, Intersect
    if (start != QStringLiteral("face")) {
      command.insert(QStringLiteral("center"), centerJson(state));
      const QString symmetry = state.choice(QStringLiteral("symmetry"));
      if (symmetry == QStringLiteral("x") || symmetry == QStringLiteral("y") || symmetry == QStringLiteral("z")) {
        command.insert(QStringLiteral("symmetry"), symmetry);
      }
    }
    return Built::of(command);
  };
  def.describe = [](const CommandState& state, const CommandContext& context) {
    const QString operation = state.choice(QStringLiteral("operation"));
    if (operation == QStringLiteral("join") || operation == QStringLiteral("cut") ||
        operation == QStringLiteral("intersect")) {
      logOperationBodies(state, context, operation);
    }
    return QStringLiteral("Added Form from a %1").arg(state.choice(kStart));
  };
  return def;
}

namespace {

// --- Edit Form

const QString kForm = QStringLiteral("form");     // hidden: the Form's uid
const QString kPicked = QStringLiteral("picked"); // hidden: the picks (forms::pickedText)
const QString kCage = QStringLiteral("cage");     // the form_cage answer (state object)
const QString kAction = QStringLiteral("action");
const QString kPick = QStringLiteral("pick");
const QString kAxis = QStringLiteral("axis");
const QString kPlane = QStringLiteral("plane");
const QString kDrag = QStringLiteral("drag");               // hidden: a vertex dragged (forms::dragText)
const QString kCreaseType = QStringLiteral("crease_type");  // Sharp or Semi-Sharp
const QString kSharpness = QStringLiteral("sharpness");
const QString kMirror = QStringLiteral("mirror");           // a picked plane or planar face
const QString kMirrorPlane = QStringLiteral("mirror_plane"); // it resolved (state object)
const QString kQuads = QStringLiteral("quads");             // Fill Hole: a grid of quads (mitcad#1941)
const QString kLoops = QStringLiteral("loops");             // Bridge: whole openings
const QString kSegments = QStringLiteral("segments");       // Bridge: rows across
const QString kDisplay = QStringLiteral("display");         // Box or Smooth (mitcad#5525)
const QString kBox = QStringLiteral("box");
const QString kSmooth = QStringLiteral("smooth");
// Where the Display chosen last is kept for the next Edit Form: a view
// setting of the user's, not of the design.
const QString kDisplayKey = QStringLiteral("formEdit/display");

bool boxDisplay(const CommandState& state) { return state.choice(kDisplay) == kBox; }

QString savedDisplay() {
  const QString saved = QSettings().value(kDisplayKey, kSmooth).toString();
  return saved == kBox ? kBox : kSmooth;
}

// The view told the Display (the body left out or drawn, the cage's look).
void showDisplay(const FormEditHooks& hooks, const CommandState& state) {
  if (hooks.display) {
    hooks.display(boxDisplay(state));
  }
}

forms::Action actionIn(const CommandState& state) {
  return forms::actionOf(state.choice(kAction)).value_or(forms::Action::Transform);
}

// The kind a click picks now: the edit's only one, else the Select choice's.
forms::Kind kindIn(const CommandState& state) {
  const forms::Action action = actionIn(state);
  if (const std::optional<forms::Kind> only = forms::onlyKind(action)) {
    return *only;
  }
  const forms::Kind chosen = forms::kindOf(state.choice(kPick));
  if (forms::takesKind(action, chosen)) {
    return chosen;
  }
  return action == forms::Action::Crease || action == forms::Action::Uncrease ? forms::Kind::Edges
                                                                             : forms::Kind::Faces;
}

forms::Picked pickedIn(const CommandState& state) { return forms::pickedOf(state.text(kPicked)); }

forms::Cage cageIn(const CommandState& state) { return forms::cageOf(state.object(kCage)); }

double valueOr(const CommandState& state, const QString& key, double fallback) {
  const double value = state.value(key);
  return std::isfinite(value) ? value : fallback;
}

forms::Edit editIn(const CommandState& state) {
  forms::Edit edit;
  edit.action = actionIn(state);
  edit.move = {valueOr(state, QStringLiteral("move_x"), 0.0), valueOr(state, QStringLiteral("move_y"), 0.0),
               valueOr(state, QStringLiteral("move_z"), 0.0)};
  if (edit.action == forms::Action::Transform) {
    // Its own distances and angles (mitcad#5529), named as Free Move's:
    // a value that is no number yet sends nothing (editCommand).
    edit.move = {state.value(QStringLiteral("tx")), state.value(QStringLiteral("ty")),
                 state.value(QStringLiteral("tz"))};
    edit.turn = {state.value(QStringLiteral("rx")), state.value(QStringLiteral("ry")),
                 state.value(QStringLiteral("rz"))};
    edit.scale = {state.value(QStringLiteral("sx")), state.value(QStringLiteral("sy")),
                  state.value(QStringLiteral("sz"))};
  }
  const QString axis = state.choice(kAxis);
  edit.axis = axis == QStringLiteral("x") ? 0 : axis == QStringLiteral("y") ? 1 : 2;
  edit.angle = valueOr(state, QStringLiteral("angle"), 0.0);
  edit.factor = valueOr(state, QStringLiteral("factor"), 1.0);
  edit.distance = valueOr(state, QStringLiteral("distance"), 0.0);
  edit.at = valueOr(state, QStringLiteral("at"), 0.5);
  edit.slide = valueOr(state, QStringLiteral("slide"), 0.0);
  if (edit.action == forms::Action::Crease && state.choice(kCreaseType) == QStringLiteral("semi")) {
    edit.sharpness = state.value(kSharpness); // NaN: refused in words
  }
  edit.quads = state.checked(kQuads);
  edit.loops = state.checked(kLoops);
  edit.segments = state.value(kSegments); // NaN: refused in words
  edit.plane = state.choice(kPlane);
  const QJsonObject mirror = state.object(kMirrorPlane);
  if (edit.plane == QStringLiteral("picked") && !mirror.isEmpty()) {
    const QJsonArray origin = mirror.value(QStringLiteral("origin")).toArray();
    const QJsonArray normal = mirror.value(QStringLiteral("normal")).toArray();
    if (origin.size() == 3 && normal.size() == 3) {
      edit.planePicked = true;
      for (int k = 0; k < 3; ++k) {
        edit.planeOrigin[static_cast<std::size_t>(k)] = origin.at(k).toDouble();
        edit.planeNormal[static_cast<std::size_t>(k)] = normal.at(k).toDouble();
      }
    }
  }
  return edit;
}

// The picked mirror plane (a plane or a planar face, mitcad#1810) in the
// Form's component's coordinates: the model's `section_plane` gives it in
// the design's, `placement` (the component's first occurrence; none: the
// root's) takes it back. An empty object when there is none or it cannot
// be found.
QJsonObject mirrorPlaneOf(const CommandState& state, const CommandContext& context,
                          const std::optional<gp_Trsf>& placement) {
  const Selection& items = state.items(kMirror);
  if (items.isEmpty()) {
    return {};
  }
  const SelectionItem& item = items.first();
  QJsonObject request{{QStringLiteral("query"), QStringLiteral("section_plane")},
                      {QStringLiteral("plane"), item.reference()}};
  if (!item.occurrence.isEmpty()) {
    request.insert(QStringLiteral("occurrence"), item.occurrence);
  }
  QJsonObject answer;
  try {
    answer = context.queryObject(request);
  } catch (const std::exception& failure) {
    qDebug().noquote() << QStringLiteral("Form edit mirror plane %1 not found: %2")
                              .arg(item.logDescription(), logname::text(QString::fromUtf8(failure.what())));
    return {};
  }
  const QJsonArray o = answer.value(QStringLiteral("origin")).toArray();
  const QJsonArray n = answer.value(QStringLiteral("normal")).toArray();
  if (o.size() != 3 || n.size() != 3) {
    return {};
  }
  gp_Pnt origin(o.at(0).toDouble(), o.at(1).toDouble(), o.at(2).toDouble());
  gp_Vec normal(n.at(0).toDouble(), n.at(1).toDouble(), n.at(2).toDouble());
  if (normal.Magnitude() < 1e-12) {
    return {};
  }
  if (placement) {
    const gp_Trsf back = placement->Inverted();
    origin.Transform(back);
    normal.Transform(back);
  }
  normal.Normalize();
  const QJsonObject plane{{QStringLiteral("origin"), QJsonArray{origin.X(), origin.Y(), origin.Z()}},
                          {QStringLiteral("normal"), QJsonArray{normal.X(), normal.Y(), normal.Z()}}};
  qDebug().noquote() << QStringLiteral("Form edit mirror plane %1: %2")
                            .arg(item.logDescription(),
                                 QString::fromUtf8(QJsonDocument(plane).toJson(QJsonDocument::Compact)));
  return plane;
}

gp_Pnt pnt(const forms::Point& p) { return gp_Pnt(p[0], p[1], p[2]); }

// The values the edits start from again after one was applied.
void resetValues(CommandState& state) {
  const std::vector<std::pair<QString, QString>> starts{
      {QStringLiteral("move_x"), QStringLiteral("0 mm")}, {QStringLiteral("move_y"), QStringLiteral("0 mm")},
      {QStringLiteral("move_z"), QStringLiteral("0 mm")}, {QStringLiteral("angle"), QStringLiteral("0 deg")},
      {QStringLiteral("factor"), QStringLiteral("1")}, {QStringLiteral("slide"), QStringLiteral("0")},
      // Transform's (mitcad#5529).
      {QStringLiteral("tx"), QStringLiteral("0 mm")}, {QStringLiteral("ty"), QStringLiteral("0 mm")},
      {QStringLiteral("tz"), QStringLiteral("0 mm")}, {QStringLiteral("rx"), QStringLiteral("0 deg")},
      {QStringLiteral("ry"), QStringLiteral("0 deg")}, {QStringLiteral("rz"), QStringLiteral("0 deg")},
      {QStringLiteral("sx"), QStringLiteral("1")}, {QStringLiteral("sy"), QStringLiteral("1")},
      {QStringLiteral("sz"), QStringLiteral("1")}};
  for (const auto& [key, text] : starts) {
    state.setText(key, text);
    state.setExpression(key, text);
    state.setValue(key, std::numeric_limits<double>::quiet_NaN()); // evaluated again
  }
}

// What the edits of this panel share: how many it applied (Undo Last Edit
// and Undo All Edits take them back), and the last preview's lines.
struct Shared {
  int edits = 0;
  QByteArray previewKey;
  std::vector<std::vector<gp_Pnt>> previewLines;
  QString previewError; // why the model refused it; empty when it did not
};

// The preview of the panel's edit asked of the model, on the UI thread
// alone: its lines or its refusal in `shared`. False without an edit to
// preview.
bool askPreview(Shared& shared, const FormEditHooks& hooks, const CommandState& state) {
  const QJsonObject command = forms::editCommand(state.text(kForm), editIn(state), pickedIn(state), true);
  if (command.isEmpty() || !hooks.preview) {
    return false;
  }
  // Asked again with every handle update: the model only when the edit,
  // the cage or the Display changed. Display Box (mitcad#5525): the
  // edited cage alone, without the new surface's outline.
  const bool box = boxDisplay(state);
  const QByteArray key = QJsonDocument(command).toJson(QJsonDocument::Compact) +
                         QJsonDocument(state.object(kCage)).toJson(QJsonDocument::Compact) +
                         (box ? QByteArrayLiteral(" box") : QByteArrayLiteral(" smooth"));
  if (key == shared.previewKey) {
    return true;
  }
  shared.previewKey = key;
  shared.previewLines.clear();
  try {
    const QJsonObject answer = hooks.preview(command);
    forms::Lines lines = forms::cageLines(forms::cageOf(answer.value(QStringLiteral("cage")).toObject()));
    if (!box) {
      const forms::Lines outline = forms::limitOutline(answer.value(QStringLiteral("limit")).toObject());
      lines.insert(lines.end(), outline.begin(), outline.end());
    }
    for (const std::vector<forms::Point>& line : lines) {
      std::vector<gp_Pnt> points;
      for (const forms::Point& p : line) {
        points.push_back(pnt(p));
      }
      shared.previewLines.push_back(std::move(points));
    }
    shared.previewError.clear();
    qDebug().noquote() << QStringLiteral("Form edit preview: %1 lines%2")
                              .arg(shared.previewLines.size())
                              .arg(box ? QStringLiteral(" (cage only)") : QString());
  } catch (const std::exception& failure) {
    const QString error = errorText(failure);
    if (error != shared.previewError) {
      shared.previewError = error;
      qDebug().noquote() << QStringLiteral("Form edit preview refused: %1").arg(logname::text(error));
    }
  }
  return true;
}

// The edit has its picks, but a value is out of range (Slide Edge's, or a
// scale of Transform's, mitcad#8224): an error, where a pick still missing is
// a hint (mitcad#7574).
bool valueRefused(const forms::Edit& edit, const forms::Picked& picked) {
  const bool given = edit.action == forms::Action::Slide ? !picked.edges.isEmpty()
                                                         : edit.action == forms::Action::Transform && !picked.isEmpty();
  return given && !forms::editRefusal(edit, picked).isEmpty();
}

// The cage, the picks and what a click picks to the view.
void publish(const FormEditHooks& hooks, const CommandState& state) {
  if (!hooks.show) {
    return;
  }
  const forms::Action action = actionIn(state);
  hooks.show(state.object(kCage), state.text(kPicked), forms::kindKey(kindIn(state)),
             action != forms::Action::Symmetry, forms::takesOneEdge(action));
}

// The cage read again (after an edit, an undo): the picks it no longer has
// go.
void readCage(CommandState& state, const CommandContext& context) {
  const QString form = state.text(kForm);
  QJsonObject cage;
  try {
    cage = context.queryObject({{QStringLiteral("query"), QStringLiteral("form_cage")}, {QStringLiteral("uid"), form}});
  } catch (const std::exception& failure) {
    qWarning().noquote() << QStringLiteral("Form edit: the cage of %1 was not read: %2")
                                .arg(form, logname::text(QString::fromUtf8(failure.what())));
  }
  state.setObject(kCage, cage);
  const forms::Cage read = forms::cageOf(cage);
  state.setText(kPicked, forms::pickedText(forms::keptIn(pickedIn(state), read)));
  qDebug().noquote() << QStringLiteral("Form edit %1: cage of %2 vertices, %3 edges, %4 faces%5%6")
                            .arg(read.name)
                            .arg(read.vertices.size())
                            .arg(read.edges.size())
                            .arg(read.faces.size())
                            .arg(read.closed ? QStringLiteral(", closed") : QStringLiteral(", open"))
                            .arg(read.symmetric ? QStringLiteral(", symmetric") : QString());
  // For agents and UI tests (mitcad#5529): where the picked vertices are
  // now, their middle and the size of their box along X, Y and Z.
  const QVector<qint64> moved = forms::movedVertices(read, pickedIn(state));
  if (!moved.isEmpty()) {
    forms::Point low{};
    forms::Point high{};
    bool first = true;
    for (const qint64 id : moved) {
      const forms::Vertex* vertex = read.vertex(id);
      if (vertex == nullptr) {
        continue;
      }
      for (std::size_t k = 0; k < 3; ++k) {
        low[k] = first ? vertex->at[k] : std::min(low[k], vertex->at[k]);
        high[k] = first ? vertex->at[k] : std::max(high[k], vertex->at[k]);
      }
      first = false;
    }
    const std::optional<forms::Point> middle = forms::centerOf(read, pickedIn(state));
    if (!first && middle) {
      const auto number = [](double value) {
        return QString::number(std::abs(value) < 5e-4 ? 0.0 : value, 'f', 3); // no "-0.000"
      };
      qDebug().noquote() << QStringLiteral("Form edit %1: picked vertices about %2, %3, %4, box %5 x %6 x %7 mm")
                                .arg(read.name, number((*middle)[0]), number((*middle)[1]), number((*middle)[2]),
                                     number(high[0] - low[0]), number(high[1] - low[1]), number(high[2] - low[2]));
    }
  }
}

// For agents and UI tests: the Form's body after an edit, whether it is a
// solid, and on a symmetric cage whether the two halves are equal (the
// body's box even about a plane square to an axis).
void logBody(const CommandState& state, const CommandContext& context) {
  const QString form = state.text(kForm);
  const forms::Cage cage = cageIn(state);
  QJsonArray bodies;
  try {
    bodies = context.query({{QStringLiteral("query"), QStringLiteral("bodies")}, {QStringLiteral("properties"), true}})
                 .toArray();
  } catch (const std::exception&) {
    return;
  }
  bool any = false;
  for (const QJsonValue& value : bodies) {
    const QJsonObject body = value.toObject();
    const QString uid = body.value(QStringLiteral("uid")).toString();
    if (!uid.startsWith(form + QLatin1Char('.'))) {
      continue;
    }
    any = true;
    const QJsonObject box = body.value(QStringLiteral("bbox")).toObject();
    const QJsonArray low = box.value(QStringLiteral("min")).toArray();
    const QJsonArray high = box.value(QStringLiteral("max")).toArray();
    QString halves;
    if (cage.symmetric && low.size() == 3 && high.size() == 3) {
      for (int k = 0; k < 3; ++k) {
        if (std::abs(std::abs(cage.symmetryNormal[static_cast<std::size_t>(k)]) - 1.0) > 1e-9) {
          continue;
        }
        const double middle = (low.at(k).toDouble() + high.at(k).toDouble()) / 2.0;
        const bool equal = std::abs(middle - cage.symmetryOrigin[static_cast<std::size_t>(k)]) <= 1e-6;
        halves = equal ? QStringLiteral("; halves equal about the symmetry plane")
                       : QStringLiteral("; halves not equal about the symmetry plane");
      }
    }
    qDebug().noquote() << QStringLiteral("Form edit %1: body %2 %3, volume %4 mm3, %5 faces%6")
                              .arg(cage.name, uid, body.value(QStringLiteral("kind")).toString())
                              .arg(body.value(QStringLiteral("volume")).toDouble(), 0, 'f', 3)
                              .arg(body.value(QStringLiteral("faces")).toInt())
                              .arg(halves);
  }
  if (!any) {
    qDebug().noquote() << QStringLiteral("Form edit %1: no body").arg(cage.name);
  }
}

// An arrow at the picks' middle (in the Form's component's coordinates;
// handlesSeenAt places them).
std::optional<Manipulator> pickArrow(const CommandState& state, const gp_Dir& direction) {
  const forms::Cage cage = cageIn(state);
  const std::optional<forms::Point> middle = forms::centerOf(cage, pickedIn(state));
  if (!middle) {
    return std::nullopt;
  }
  Manipulator handle = arrow(pnt(*middle), direction);
  handle.valueBox = true;
  handle.boxAtZero = false;
  handle.scale = forms::sizeOf(cage, pickedIn(state));
  return handle;
}

std::function<std::optional<Manipulator>(const CommandState&, const CommandContext&)> moveHandle(int axis) {
  return [axis](const CommandState& state, const CommandContext&) -> std::optional<Manipulator> {
    std::optional<Manipulator> handle =
        pickArrow(state, gp_Dir(axis == 0 ? 1 : 0, axis == 1 ? 1 : 0, axis == 2 ? 1 : 0));
    if (handle) {
      handle->color = axis == 0 ? ColorRole::AxisX : axis == 1 ? ColorRole::AxisY : ColorRole::AxisZ;
    }
    return handle;
  };
}

// --- Transform (mitcad#5529): Free Move's handles on the picks
//
// Three arrows, three rings and three plane squares, all at the picks'
// middle moved by the X, Y and Z Distances, in the axes of the Form's
// component (handlesSeenAt places them), as Free Move's (MoveCommands.cpp,
// freeHandle): the axis colors, large, each arrow starting from that
// middle without its own distance so that it and the squares go along
// with what moves, the rings about the moved middle (their drags read
// into the three angles, freeRingDragged). The values' keys are Free
// Move's (tx, ty, tz, rx, ry, rz), so that MoveDragMotion's helpers read
// them alike.

ColorRole axisColor(int axis) {
  return axis == 0 ? ColorRole::AxisX : axis == 1 ? ColorRole::AxisY : ColorRole::AxisZ;
}

// The picks' middle before the edit; none without picks.
std::optional<gp_Pnt> pickMiddle(const CommandState& state) {
  const std::optional<forms::Point> middle = forms::centerOf(cageIn(state), pickedIn(state));
  if (!middle) {
    return std::nullopt;
  }
  return pnt(*middle);
}

std::function<std::optional<Manipulator>(const CommandState&, const CommandContext&)> transformHandle(int axis,
                                                                                                    bool turn) {
  return [axis, turn](const CommandState& state, const CommandContext&) -> std::optional<Manipulator> {
    const std::optional<gp_Pnt> middle = pickMiddle(state);
    if (!middle) {
      return std::nullopt;
    }
    const std::optional<gp_Pnt> at = turn ? freeMovedMiddle(state, *middle) : freeArrowOrigin(state, *middle, axis);
    if (!at) {
      return std::nullopt; // a distance that is no number yet
    }
    const gp_Dir direction = moveAxisOf(gp_Trsf(), axis);
    Manipulator handle = turn ? ring(*at, direction) : arrow(*at, direction);
    handle.color = axisColor(axis);
    handle.large = true;
    if (!turn) {
      handle.scale = forms::sizeOf(cageIn(state), pickedIn(state));
    }
    return handle;
  };
}

// The square between the axis `axis` and the next one (XY on X Distance,
// YZ on Y Distance, ZX on Z Distance), in the color of the third axis,
// square to its plane: a drag moves the picks in the plane, its own
// distance and the next one's at once (Manipulator::Kind::Plane).
std::function<std::vector<Manipulator>(const CommandState&, const CommandContext&)> transformPlane(int axis) {
  return [axis](const CommandState& state, const CommandContext&) -> std::vector<Manipulator> {
    static const char* const keys[] = {"tx", "ty", "tz"};
    const int next = (axis + 1) % 3;
    const std::optional<gp_Pnt> middle = pickMiddle(state);
    if (!middle) {
      return {};
    }
    gp_XYZ moved(state.value(QStringLiteral("tx")), state.value(QStringLiteral("ty")),
                 state.value(QStringLiteral("tz")));
    if (!std::isfinite(moved.X()) || !std::isfinite(moved.Y()) || !std::isfinite(moved.Z())) {
      return {};
    }
    // Its own two distances left out exactly: the start stays where it is
    // while they are dragged (ManipulatorOverlay::setHandles).
    moved.SetCoord(axis + 1, 0.0);
    moved.SetCoord(next + 1, 0.0);
    Manipulator handle;
    handle.kind = Manipulator::Kind::Plane;
    handle.origin = gp_Pnt(middle->XYZ() + moved);
    handle.direction = moveAxisOf(gp_Trsf(), axis);
    handle.reference = moveAxisOf(gp_Trsf(), next);
    handle.partner = QLatin1String(keys[next]);
    handle.partnerValue = state.value(handle.partner);
    handle.color = axisColor(3 - axis - next);
    handle.large = true;
    handle.scale = forms::sizeOf(cageIn(state), pickedIn(state));
    return {handle};
  };
}

// The square knob of X, Y or Z Scale (mitcad#8224): on its axis' negative
// side, clear of the move arrow, a size of the picks out from their moved
// middle at a factor of 1, further while that is too near the middle on the
// screen (Manipulator::clearOfOrigin). None along an axis on which the picks
// have no extent (a flat face across it, one vertex): scaling moves nothing
// there, and a handle is drawn only where a drag does something.
std::function<std::optional<Manipulator>(const CommandState&, const CommandContext&)> transformScale(int axis) {
  return [axis](const CommandState& state, const CommandContext&) -> std::optional<Manipulator> {
    const std::optional<gp_Pnt> middle = pickMiddle(state);
    const std::optional<gp_Pnt> at = middle ? freeMovedMiddle(state, *middle) : std::nullopt;
    if (!at) {
      return std::nullopt; // no picks, or a distance that is no number yet
    }
    const forms::Cage cage = cageIn(state);
    const forms::Picked picked = pickedIn(state);
    if (forms::extentOf(cage, picked)[static_cast<std::size_t>(axis)] < 1e-6) {
      return std::nullopt;
    }
    Manipulator handle = arrow(*at, moveAxisOf(gp_Trsf(), axis).Reversed());
    handle.color = axisColor(axis);
    handle.large = true;
    handle.square = true;
    handle.clearOfOrigin = true;
    handle.factor = forms::sizeOf(cage, picked);
    handle.minimum = 0.05;
    return handle;
  };
}

// The edit `command` run on the Form as one undo step of the panel's, the
// cage read again and the values set back; false when the model refused it.
bool applyEdit(DocumentHost& host, const FormEditHooks& hooks, Shared& shared, CommandState& state,
               const CommandContext& context, const QJsonObject& command) {
  const QString step = forms::stepName(actionIn(state));
  const QString name = cageIn(state).name;
  if (!host.runModelCommand(command)) {
    qDebug().noquote() << QStringLiteral("Form edit %1 in %2: refused").arg(step, name);
    return false;
  }
  ++shared.edits;
  qDebug().noquote() << QStringLiteral("Form edit %1 in %2: done: %3")
                            .arg(step, name,
                                 QString::fromUtf8(QJsonDocument(command).toJson(QJsonDocument::Compact)));
  readCage(state, context);
  logBody(state, context);
  resetValues(state);
  publish(hooks, state);
  return true;
}

// A handle of Transform let go (mitcad#8224): the edit with all its values
// is applied at once, as a vertex drag is. Nothing when they are back where
// they started; refused, the values stay for another drag or Apply.
void transformReleased(DocumentHost& host, const FormEditHooks& hooks, Shared& shared, CommandState& state,
                       const CommandContext& context) {
  const forms::Edit edit = editIn(state);
  const forms::Picked picked = pickedIn(state);
  if (const QString refusal = forms::editRefusal(edit, picked); !refusal.isEmpty()) {
    host.showStatus(refusal, valueRefused(edit, picked) ? NoticeLevel::Error : NoticeLevel::Hint);
    return;
  }
  const QJsonObject command = forms::editCommand(state.text(kForm), edit, picked, false);
  if (!command.isEmpty()) {
    applyEdit(host, hooks, shared, state, context, command);
  }
}

CommandDef formEditCommand(const CommandContext& window, DocumentHost& host, const FormEditHooks& hooks) {
  CommandDef def;
  def.id = QString::fromLatin1(kFormEditCommand);
  def.name = QObject::tr("Edit Form");
  def.icon = QStringLiteral("form");
  def.tooltip = QObject::tr("Changes a Form's control cage");
  def.keywords = {QStringLiteral("cage"), QStringLiteral("subdivision")};
  def.okLabel = QObject::tr("Apply");
  def.repeats = true; // each edit one undo step; Close keeps them
  def.enabled = [hooks] { return hooks.form && !hooks.form().isEmpty(); };
  const auto shared = std::make_shared<Shared>();
  const auto is = [](forms::Action action) {
    return [action](const CommandState& state) { return actionIn(state) == action; };
  };
  // Transform's handles apply the edit when they are let go (mitcad#8224).
  const auto released = [&host, hooks, shared](CommandState& state, const CommandContext& context) {
    transformReleased(host, hooks, *shared, state, context);
  };
  def.inputs = {
      textInput(kForm, QObject::tr("Form")).withVisible([](const CommandState&) { return false; }),
      textInput(kPicked, QObject::tr("Picked")).withVisible([](const CommandState&) { return false; })
          .withOnChange([hooks](CommandState& state, const CommandContext&) {
            qDebug().noquote() << QStringLiteral("Form edit picked: %1").arg(state.text(kPicked));
            publish(hooks, state);
          }),
      // A vertex dragged in the view (mitcad#1810; the main window sets it
      // when the drag ends): put there by `form.set_positions`, one undo
      // step that Undo Last Edit takes back as the panel's other edits.
      textInput(kDrag, QObject::tr("Drag")).withVisible([](const CommandState&) { return false; })
          .withOnChange([&host, hooks, shared](CommandState& state, const CommandContext& context) {
            const std::optional<forms::Drag> drag = forms::dragOf(state.text(kDrag));
            state.setText(kDrag, QString());
            if (!drag) {
              return;
            }
            const QJsonObject command = forms::dragCommand(state.text(kForm), *drag, false);
            const QString name = cageIn(state).name;
            if (host.runModelCommand(command)) {
              ++shared->edits;
              qDebug().noquote() << QStringLiteral("Form edit Drag in %1: done: %2")
                                        .arg(name, QString::fromUtf8(QJsonDocument(command).toJson(QJsonDocument::Compact)));
              readCage(state, context);
              logBody(state, context);
            } else {
              qDebug().noquote() << QStringLiteral("Form edit Drag in %1: refused").arg(name);
              readCage(state, context); // the cage drawn where it is
            }
            publish(hooks, state);
          }),
      choiceInput(kAction, QObject::tr("Edit"),
                  {{QStringLiteral("transform"), QStringLiteral("Transform")},
                   {QStringLiteral("move"), QStringLiteral("Move")},
                   {QStringLiteral("rotate"), QStringLiteral("Rotate")},
                   {QStringLiteral("scale"), QStringLiteral("Scale")},
                   {QStringLiteral("extrude"), QStringLiteral("Extrude Faces")},
                   {QStringLiteral("slide"), QStringLiteral("Slide Edge")},
                   {QStringLiteral("insert_loop"), QStringLiteral("Insert Edge Loop")},
                   {QStringLiteral("delete_loop"), QStringLiteral("Delete Edge Loop")},
                   {QStringLiteral("crease"), QStringLiteral("Crease")},
                   {QStringLiteral("uncrease"), QStringLiteral("Uncrease")},
                   {QStringLiteral("delete_faces"), QStringLiteral("Delete Faces")},
                   {QStringLiteral("symmetry"), QStringLiteral("Symmetry")},
                   {QStringLiteral("fill_hole"), QStringLiteral("Fill Hole")},
                   {QStringLiteral("bridge"), QStringLiteral("Bridge")}},
                  QStringLiteral("transform"))
          .withTooltip(QObject::tr("What Apply does to the picks"))
          .withOnChange([hooks](CommandState& state, const CommandContext&) {
            // The picks of a kind the edit does not take go.
            const forms::Kind kind = kindIn(state);
            state.setChoice(kPick, forms::kindKey(kind));
            forms::Picked picked = pickedIn(state);
            forms::Picked kept;
            if (kind == forms::Kind::Faces) {
              kept.faces = picked.faces;
            } else if (kind == forms::Kind::Edges) {
              kept.edges = picked.edges;
            } else {
              kept.vertices = picked.vertices;
            }
            if (actionIn(state) == forms::Action::Symmetry) {
              kept = forms::Picked();
            }
            state.setText(kPicked, forms::pickedText(kept));
            publish(hooks, state);
          }),
      choiceInput(kPick, QObject::tr("Select"),
                  {{QStringLiteral("faces"), QStringLiteral("Faces")},
                   {QStringLiteral("edges"), QStringLiteral("Edges")},
                   {QStringLiteral("vertices"), QStringLiteral("Vertices")}},
                  QStringLiteral("faces"))
          .withChoices([](const CommandState& state) {
            const forms::Action action = actionIn(state);
            // In the interface language: the panel shows a list made here
            // as it is (mitcad#3938).
            Choices options;
            if (forms::takesKind(action, forms::Kind::Faces)) {
              options.append({QStringLiteral("faces"), QCoreApplication::translate("Choice", "Faces")});
            }
            options.append({QStringLiteral("edges"), QCoreApplication::translate("Choice", "Edges")});
            options.append({QStringLiteral("vertices"), QCoreApplication::translate("Choice", "Vertices")});
            return options;
          })
          .withVisible([](const CommandState& state) {
            const forms::Action action = actionIn(state);
            return !forms::onlyKind(action) && action != forms::Action::Symmetry;
          })
          .withTooltip(QObject::tr("What a click on the cage or a box dragged over it picks; double-click an edge for its loop"))
          .withOnChange([hooks](CommandState& state, const CommandContext&) {
            state.setText(kPicked, forms::pickedText(forms::Picked()));
            publish(hooks, state);
          }),
      noteInput(
          QStringLiteral("picks"),
          [](const CommandState& state) {
            InputNote note;
            const forms::Picked picked = pickedIn(state);
            if (actionIn(state) == forms::Action::Symmetry) {
              return note;
            }
            if (picked.isEmpty()) {
              note.text = forms::editRefusal(editIn(state), picked);
              if (note.text.isEmpty()) {
                //: %1 a modifier's name: "Ctrl+click adds."
                note.text = QObject::tr("Click the cage in the view to pick; %1+click adds.")
                                .arg(nativeModifierText(Qt::ControlModifier));
              }
            } else {
              note.text = QObject::tr("Picked: %1").arg(forms::pickedWords(picked));
              note.actions = {QObject::tr("Clear")};
            }
            return note;
          },
          [&host](int, const CommandState&, const CommandContext&) {
            host.chooseInCommand(QString::fromLatin1(kFormEditCommand), kPicked, forms::pickedText(forms::Picked()));
          }),
      // Transform (mitcad#5529): scaled about the picks' middle (below,
      // mitcad#8224), turned about it, X then Y then Z, then moved, with Free
      // Move's arrows, rings and the plane squares between the arrows, as
      // one edit.
      valueInput(QStringLiteral("tx"), QObject::tr("X Distance"), ValueKind::Length, QStringLiteral("0 mm"))
          .withTooltip(QObject::tr("How far the picks move along X"))
          .withVisible(is(forms::Action::Transform))
          .withManipulator(transformHandle(0, false))
          .withManipulators(transformPlane(0))
          .withHandleReleased(released),
      valueInput(QStringLiteral("ty"), QObject::tr("Y Distance"), ValueKind::Length, QStringLiteral("0 mm"))
          .withTooltip(QObject::tr("How far the picks move along Y"))
          .withVisible(is(forms::Action::Transform))
          .withManipulator(transformHandle(1, false))
          .withManipulators(transformPlane(1))
          .withHandleReleased(released),
      valueInput(QStringLiteral("tz"), QObject::tr("Z Distance"), ValueKind::Length, QStringLiteral("0 mm"))
          .withTooltip(QObject::tr("How far the picks move along Z"))
          .withVisible(is(forms::Action::Transform))
          .withManipulator(transformHandle(2, false))
          .withManipulators(transformPlane(2))
          .withHandleReleased(released),
      valueInput(QStringLiteral("rx"), QObject::tr("X Angle"), ValueKind::Angle, QStringLiteral("0 deg"))
          .withTooltip(QObject::tr("How far the picks turn about X through their middle, before the Y and Z turns"))
          .withVisible(is(forms::Action::Transform))
          .withManipulator(transformHandle(0, true))
          .withHandleDrag([](int, const CommandState& atStart, CommandState& state, const CommandContext&) {
            freeRingDragged(0, atStart, state);
          })
          .withHandleReleased(released),
      valueInput(QStringLiteral("ry"), QObject::tr("Y Angle"), ValueKind::Angle, QStringLiteral("0 deg"))
          .withTooltip(QObject::tr("How far the picks turn about Y through their middle, after the X turn"))
          .withVisible(is(forms::Action::Transform))
          .withManipulator(transformHandle(1, true))
          .withHandleDrag([](int, const CommandState& atStart, CommandState& state, const CommandContext&) {
            freeRingDragged(1, atStart, state);
          })
          .withHandleReleased(released),
      valueInput(QStringLiteral("rz"), QObject::tr("Z Angle"), ValueKind::Angle, QStringLiteral("0 deg"))
          .withTooltip(QObject::tr("How far the picks turn about Z through their middle, after the X and Y turns"))
          .withVisible(is(forms::Action::Transform))
          .withManipulator(transformHandle(2, true))
          .withHandleDrag([](int, const CommandState& atStart, CommandState& state, const CommandContext&) {
            freeRingDragged(2, atStart, state);
          })
          .withHandleReleased(released),
      // Its scales (mitcad#8224), named as the solid Scale's Non Uniform
      // ones: along the axes about the picks' middle, before the turn.
      valueInput(QStringLiteral("sx"), QObject::tr("X Scale"), ValueKind::Unitless, QStringLiteral("1"))
          .withStepMinimum(0.0, true)
          .withTooltip(QObject::tr("How much the picks grow along X about their middle, before the turns; 1: no change"))
          .withVisible(is(forms::Action::Transform))
          .withManipulator(transformScale(0))
          .withHandleReleased(released),
      valueInput(QStringLiteral("sy"), QObject::tr("Y Scale"), ValueKind::Unitless, QStringLiteral("1"))
          .withStepMinimum(0.0, true)
          .withTooltip(QObject::tr("How much the picks grow along Y about their middle, before the turns; 1: no change"))
          .withVisible(is(forms::Action::Transform))
          .withManipulator(transformScale(1))
          .withHandleReleased(released),
      valueInput(QStringLiteral("sz"), QObject::tr("Z Scale"), ValueKind::Unitless, QStringLiteral("1"))
          .withStepMinimum(0.0, true)
          .withTooltip(QObject::tr("How much the picks grow along Z about their middle, before the turns; 1: no change"))
          .withVisible(is(forms::Action::Transform))
          .withManipulator(transformScale(2))
          .withHandleReleased(released),
      valueInput(QStringLiteral("move_x"), QObject::tr("X Distance"), ValueKind::Length, QStringLiteral("0 mm"))
          .withTooltip(QObject::tr("How far the picks move along X"))
          .withVisible(is(forms::Action::Move))
          .withManipulator(moveHandle(0)),
      valueInput(QStringLiteral("move_y"), QObject::tr("Y Distance"), ValueKind::Length, QStringLiteral("0 mm"))
          .withTooltip(QObject::tr("How far the picks move along Y"))
          .withVisible(is(forms::Action::Move))
          .withManipulator(moveHandle(1)),
      valueInput(QStringLiteral("move_z"), QObject::tr("Z Distance"), ValueKind::Length, QStringLiteral("0 mm"))
          .withTooltip(QObject::tr("How far the picks move along Z"))
          .withVisible(is(forms::Action::Move))
          .withManipulator(moveHandle(2)),
      choiceInput(kAxis, QObject::tr("Axis"),
                  {{QStringLiteral("x"), QStringLiteral("X")},
                   {QStringLiteral("y"), QStringLiteral("Y")},
                   {QStringLiteral("z"), QStringLiteral("Z")}},
                  QStringLiteral("z"))
          .withVisible(is(forms::Action::Rotate))
          .withTooltip(QObject::tr("The axis through the picks' middle they turn about")),
      valueInput(QStringLiteral("angle"), QObject::tr("Angle"), ValueKind::Angle, QStringLiteral("0 deg"))
          .withTooltip(QObject::tr("How far the picks turn about the axis"))
          .withVisible(is(forms::Action::Rotate))
          .withManipulator([](const CommandState& state, const CommandContext&) -> std::optional<Manipulator> {
            const forms::Cage cage = cageIn(state);
            const std::optional<forms::Point> middle = forms::centerOf(cage, pickedIn(state));
            if (!middle) {
              return std::nullopt;
            }
            const int axis = editIn(state).axis;
            const gp_Dir direction(axis == 0 ? 1 : 0, axis == 1 ? 1 : 0, axis == 2 ? 1 : 0);
            Manipulator handle = ring(pnt(*middle), direction);
            handle.reference = axis == 0 ? gp_Dir(0, 1, 0) : gp_Dir(1, 0, 0);
            handle.valueBox = true;
            handle.boxAtZero = false;
            return handle;
          }),
      valueInput(QStringLiteral("factor"), QObject::tr("Scale Factor"), ValueKind::Unitless, QStringLiteral("1"))
          .withStepMinimum(0.0, true)
          .withTooltip(QObject::tr("How much the picks grow about their middle; 1: no change"))
          .withVisible(is(forms::Action::Scale))
          .withManipulator([](const CommandState& state, const CommandContext&) -> std::optional<Manipulator> {
            std::optional<Manipulator> handle = pickArrow(state, gp_Dir(1, 0, 0));
            if (handle) {
              // The knob a size's distance out at a factor of 1.
              handle->factor = forms::sizeOf(cageIn(state), pickedIn(state));
              handle->minimum = 0.05;
              handle->scale = 0.0;
              handle->boxAtZero = true;
            }
            return handle;
          }),
      valueInput(QStringLiteral("distance"), QObject::tr("Distance"), ValueKind::Length, QStringLiteral("0 mm"))
          .withVisible(is(forms::Action::Extrude))
          .withTooltip(QObject::tr("Along the faces' normals; negative goes inwards"))
          .withManipulator([](const CommandState& state, const CommandContext&) -> std::optional<Manipulator> {
            const std::optional<forms::Point> normal = forms::normalOf(cageIn(state), pickedIn(state));
            if (!normal) {
              return std::nullopt;
            }
            return pickArrow(state, gp_Dir((*normal)[0], (*normal)[1], (*normal)[2]));
          }),
      // Slide Edge (mitcad#7440): the arrow at the first picked edge, as long
      // as the way to the next one at 1.
      valueInput(QStringLiteral("slide"), QObject::tr("Slide"), ValueKind::Unitless, QStringLiteral("0"))
          .withVisible(is(forms::Action::Slide))
          .withTooltip(QObject::tr("How far of the way to the next edge the picks go: up to 0.99, negative to the other side"))
          .withManipulator([](const CommandState& state, const CommandContext&) -> std::optional<Manipulator> {
            const std::optional<forms::SlideWay> way = forms::slideWay(cageIn(state), pickedIn(state));
            if (!way) {
              return std::nullopt;
            }
            Manipulator handle =
                arrow(pnt(way->from), gp_Dir(way->direction[0], way->direction[1], way->direction[2]));
            handle.factor = way->length;
            handle.minimum = -forms::kSlideMost;
            handle.maximum = forms::kSlideMost;
            handle.valueBox = true;
            handle.boxAtZero = false;
            return handle;
          }),
      valueInput(QStringLiteral("at"), QObject::tr("Position"), ValueKind::Unitless, QStringLiteral("0.5"))
          .withVisible(is(forms::Action::InsertLoop))
          .withTooltip(QObject::tr("Where the loop crosses the picked edge: 0 at one end, 1 at the other"))
          .withManipulator([](const CommandState& state, const CommandContext&) -> std::optional<Manipulator> {
            const forms::Cage cage = cageIn(state);
            const forms::Picked picked = pickedIn(state);
            if (picked.edges.size() != 1) {
              return std::nullopt;
            }
            const forms::Vertex* a = cage.vertex(picked.edges.first()[0]);
            const forms::Vertex* b = cage.vertex(picked.edges.first()[1]);
            if (a == nullptr || b == nullptr) {
              return std::nullopt;
            }
            const gp_Pnt from = pnt(a->at);
            const gp_Pnt to = pnt(b->at);
            const double length = from.Distance(to);
            if (length < 1e-9) {
              return std::nullopt;
            }
            Manipulator handle = arrow(from, gp_Dir(gp_Vec(from, to)));
            handle.factor = length;
            handle.minimum = 0.0;
            return handle;
          }),
      // Crease: sharp for good, or semi-sharp for a number of subdivision
      // steps, which rounds the edge a little (mitcad#1810).
      choiceInput(kCreaseType, QObject::tr("Type"),
                  {{QStringLiteral("sharp"), QStringLiteral("Sharp")},
                   {QStringLiteral("semi"), QStringLiteral("Semi-Sharp")}},
                  QStringLiteral("sharp"))
          .withVisible(is(forms::Action::Crease))
          .withTooltip(QObject::tr("Sharp keeps the edges sharp; Semi-Sharp rounds them a little")),
      valueInput(kSharpness, QObject::tr("Sharpness"), ValueKind::Unitless, QStringLiteral("2"))
          .withStepMinimum(0.0, true)
          .withVisible([](const CommandState& state) {
            return actionIn(state) == forms::Action::Crease && state.choice(kCreaseType) == QStringLiteral("semi");
          })
          .withTooltip(QObject::tr("How many subdivision steps the edges stay sharp; more is sharper")),
      // Fill Hole and Bridge (mitcad#1941): the opening a picked boundary
      // edge lies on filled; two openings or runs of open edges joined.
      checkInput(kQuads, QObject::tr("Quads"), false)
          .withVisible(is(forms::Action::FillHole))
          .withTooltip(QObject::tr("A grid of quads when the opening has an even number of edges; else one face")),
      checkInput(kLoops, QObject::tr("Whole Openings"), true)
          .withVisible(is(forms::Action::Bridge))
          .withTooltip(QObject::tr("An edge of each opening joins the whole openings; off, the picked edges are the sides")),
      valueInput(kSegments, QObject::tr("Segments"), ValueKind::Unitless, QStringLiteral("1"))
          .withStepMinimum(1.0)
          .withVisible(is(forms::Action::Bridge))
          .withTooltip(QObject::tr("Rows of faces across the bridge")),
      choiceInput(kPlane, QObject::tr("Plane"),
                  {{QStringLiteral("none"), QStringLiteral("None")},
                   {QStringLiteral("x"), QStringLiteral("X")},
                   {QStringLiteral("y"), QStringLiteral("Y")},
                   {QStringLiteral("z"), QStringLiteral("Z")},
                   {QStringLiteral("picked"), QStringLiteral("Picked Plane")}},
                  QStringLiteral("x"))
          .withVisible(is(forms::Action::Symmetry))
          .withTooltip(QObject::tr("A plane square to this axis through the cage's middle, or one you pick; None frees both")),
      // Symmetry about any plane (mitcad#1810): an origin or construction
      // plane, or a planar face; the half on the side its normal points to
      // is kept.
      selectionInput(kMirror, QObject::tr("Mirror Plane"), SelectKind::Plane | SelectKind::Face, 1, 1)
          .withAccepts([](const SelectionItem& item) { return item.kind != SelectKind::Face || isPlanar(item); })
          .withoutMeshes()
          .withVisible([](const CommandState& state) {
            return actionIn(state) == forms::Action::Symmetry && state.choice(kPlane) == QStringLiteral("picked");
          })
          .withTooltip(QObject::tr("The plane the cage is mirrored about: the half on the side it faces is kept"))
          .withOnChange([hooks](CommandState& state, const CommandContext& context) {
            state.setObject(kMirrorPlane,
                            mirrorPlaneOf(state, context, hooks.placement ? hooks.placement() : std::nullopt));
          }),
      // How the Form is drawn while the panel is open (mitcad#5525): Box,
      // the cage's faces shaded without the body under them and the
      // preview's cage alone; Smooth, the body with the cage's lines and
      // the preview's outline of the new surface. A view setting: it
      // changes nothing in the design, adds no undo step and is kept for
      // the next Edit Form (kDisplayKey, not the panel's Make Default).
      choiceInput(kDisplay, QObject::tr("Display"),
                  {{kBox, QStringLiteral("Box")}, {kSmooth, QStringLiteral("Smooth")}}, kSmooth)
          .withoutMakeDefault()
          //: %1 a key's name: "… shows the body (Tab)".
          .withTooltip(QObject::tr("Box shows the cage's faces without the smooth body; Smooth shows the body (%1)")
                           .arg(QKeySequence(Qt::Key_Tab).toString(QKeySequence::NativeText)))
          .withTabCycleInView({kBox, kSmooth})
          .withOnChange([hooks](CommandState& state, const CommandContext&) {
            QSettings().setValue(kDisplayKey, boxDisplay(state) ? kBox : kSmooth);
            showDisplay(hooks, state);
          }),
      noteInput(
          QStringLiteral("edits"),
          [shared](const CommandState&) {
            InputNote note;
            if (shared->edits > 0) {
              note.text = QObject::tr("%n edit(s) applied in this panel", nullptr, shared->edits);
              note.actions = {QObject::tr("Undo Last Edit"), QObject::tr("Undo All Edits")};
            }
            return note;
          },
          [shared, hooks, &host](int action, const CommandState&, const CommandContext&) {
            const int count = action == 0 ? 1 : shared->edits;
            for (int i = 0; i < count && shared->edits > 0; ++i) {
              if (!host.runModelCommand({{QStringLiteral("cmd"), QStringLiteral("undo")}})) {
                break;
              }
              --shared->edits;
            }
            qDebug().noquote() << QStringLiteral("Form edit undone: %1 edit(s) left").arg(shared->edits);
            // The cage changed under the inputs: a slide refused before may
            // do now, and the other way round (mitcad#7574).
            if (hooks.inspectAgain) {
              hooks.inspectAgain();
            }
          }),
  };

  def.init = [hooks, shared](CommandState& state, const CommandContext& context) {
    *shared = Shared();
    state.setText(kForm, hooks.form ? hooks.form() : QString());
    state.setText(kPicked, forms::pickedText(forms::Picked()));
    // The Display chosen in the last Edit Form (mitcad#5525).
    state.setChoice(kDisplay, savedDisplay());
    readCage(state, context);
    publish(hooks, state);
    showDisplay(hooks, state);
  };
  // An undo or another change of the model while the panel is open.
  def.modelChanged = [hooks](CommandState& state, const CommandContext& context) {
    readCage(state, context);
    publish(hooks, state);
  };
  def.handlesSeenAt = [hooks](const CommandState&, const CommandContext&) -> std::optional<gp_Trsf> {
    return hooks.placement ? hooks.placement() : std::nullopt;
  };

  // What Apply would do: the panel's line and the hint over the view, or the
  // error that keeps Apply off (mitcad#7574: a slide or a scale out of its
  // range, or a slide the model refuses for its picks). From the inputs alone, as it may
  // run on the model's worker; the model's preview is asked only where the
  // window itself inspects, on the UI thread.
  def.inspect = [&window, hooks, shared](const CommandState& state, const CommandContext& asking) {
    Inspection result;
    const forms::Edit edit = editIn(state);
    const forms::Picked picked = pickedIn(state);
    const QString refusal = forms::editRefusal(edit, picked);
    const QJsonObject command = forms::editCommand(state.text(kForm), edit, picked, false);
    if (valueRefused(edit, picked)) {
      result.error = refusal;
    } else if (!refusal.isEmpty()) {
      result.text = refusal;
      result.viewHint = refusal;
    } else if (edit.action == forms::Action::Slide && &asking == &window && askPreview(*shared, hooks, state) &&
               !shared->previewError.isEmpty()) {
      result.error = shared->previewError;
    } else if (command.isEmpty()) {
      result.text = edit.action == forms::Action::Transform
                        ? QObject::tr("Drag a handle: letting go makes the edit. Or type a value, then Apply.")
                        : QObject::tr("Drag a handle or type a value, then Apply.");
    } else {
      result.text = QObject::tr("Apply makes this edit; Close keeps the edits made.");
    }
    result.log = command.isEmpty() ? QStringLiteral("nothing to apply")
                                   : QString::fromUtf8(QJsonDocument(command).toJson(QJsonDocument::Compact));
    return result;
  };
  // The edited cage and its limit surface's outline, previewed by the
  // model (`preview`: nothing changes), as lines over the view.
  def.viewLines = [hooks, shared](const CommandState& state,
                                  const CommandContext&) -> std::vector<std::vector<gp_Pnt>> {
    if (!askPreview(*shared, hooks, state)) {
      return {};
    }
    return shared->previewLines;
  };
  def.apply = [&host, hooks, shared](CommandState& state, const CommandContext& context) {
    const forms::Edit edit = editIn(state);
    const forms::Picked picked = pickedIn(state);
    const QString refusal = forms::editRefusal(edit, picked);
    if (!refusal.isEmpty()) {
      host.showStatus(refusal, valueRefused(edit, picked) ? NoticeLevel::Error : NoticeLevel::Hint);
      return false;
    }
    const QJsonObject command = forms::editCommand(state.text(kForm), edit, picked, false);
    if (command.isEmpty()) {
      host.showStatus(QObject::tr("Nothing to apply: drag a handle or type a value first."), NoticeLevel::Hint);
      return false;
    }
    return applyEdit(host, hooks, *shared, state, context, command);
  };
  def.ended = [hooks](bool) {
    if (hooks.ended) {
      hooks.ended();
    }
  };
  def.describe = [shared](const CommandState& state, const CommandContext&) {
    return QStringLiteral("Form edits in %1: %2").arg(cageIn(state).name).arg(shared->edits);
  };
  return def;
}

} // namespace
} // namespace cmd

void registerFormEditCommand(CommandRegistry& registry, const CommandContext& context, DocumentHost& host,
                             FormEditHooks hooks) {
  registry.add(cmd::formEditCommand(context, host, hooks));
}

} // namespace mitcad
