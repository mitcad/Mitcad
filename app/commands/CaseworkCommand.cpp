// SPDX-License-Identifier: MIT
// Casework (mitcad#2604, step 3; reference/build.md and app/COMMANDS.md,
// "Casework"): the Build tab's command, in the Place group beside Panel,
// that makes a cabinet, a box or a drawer of wooden panels joined by Wood
// Joints. A model command: OK sends the model's add_casework with the
// fields of the chosen Type, and the model makes the panels, their joints
// and the casework's parameters in one undo step. A size left empty (an
// Auto field) is left out, so that the model's default applies.
#include <algorithm>
#include <cmath>
#include <exception>

#include <QCoreApplication>
#include <QJsonArray>
#include <QJsonObject>
#include <QStringList>
#include <QtLogging>

#include "CommandFactories.hpp"
#include "CommandSupport.hpp"

namespace mitcad::cmd {
namespace {

const QString kType = QStringLiteral("type");
const QString kCabinet = QStringLiteral("cabinet");
const QString kBox = QStringLiteral("box");
const QString kDrawer = QStringLiteral("drawer");

const Choices kTypes = {{kCabinet, QStringLiteral("Cabinet")},
                        {kBox, QStringLiteral("Box")},
                        {kDrawer, QStringLiteral("Drawer")}};

// The woods and wood-based panels of the material library (reference/build.md,
// set_body_material); none leaves the panels' material as it is.
const QString kNoMaterial = QStringLiteral("none");

const Choices kMaterials = {{kNoMaterial, QStringLiteral("None")},
                            {QStringLiteral("plywood_birch"), QStringLiteral("Birch Plywood")},
                            {QStringLiteral("wood_birch"), QStringLiteral("Birch")},
                            {QStringLiteral("wood_oak"), QStringLiteral("Oak")},
                            {QStringLiteral("wood_pine"), QStringLiteral("Pine")},
                            {QStringLiteral("mdf_raw"), QStringLiteral("MDF")}};

const Choices kShelfJoints = {{QStringLiteral("dado"), QStringLiteral("Dado")},
                              {QStringLiteral("pins"), QStringLiteral("Shelf Pins")}};

const Choices kBacks = {{QStringLiteral("rabbet"), QStringLiteral("In a Rabbet")},
                        {QStringLiteral("none"), QStringLiteral("None")}};

const Choices kDoors = {{QStringLiteral("0"), QStringLiteral("None")},
                        {QStringLiteral("1"), QStringLiteral("One")},
                        {QStringLiteral("2"), QStringLiteral("Two")}};

const Choices kCorners = {{QStringLiteral("box_joint"), QStringLiteral("Box Joint")},
                          {QStringLiteral("dovetail_through"), QStringLiteral("Through Dovetail")},
                          {QStringLiteral("dovetail_half_blind"), QStringLiteral("Half-Blind Dovetail")},
                          {QStringLiteral("rabbet"), QStringLiteral("Rabbet")},
                          {QStringLiteral("butt"), QStringLiteral("Butt")}};

const Choices kBottoms = {{QStringLiteral("groove"), QStringLiteral("In a Groove")},
                          {QStringLiteral("rabbet"), QStringLiteral("In a Rabbet")}};

const Choices kLids = {{QStringLiteral("none"), QStringLiteral("None")},
                       {QStringLiteral("lift_off"), QStringLiteral("Lift-Off")},
                       {QStringLiteral("hinged"), QStringLiteral("Hinged")},
                       {QStringLiteral("sliding"), QStringLiteral("Sliding")}};

// The labels the lists above add, in the panel's context (lupdate reads
// them here; the panel translates every choice label in "Choice").
[[maybe_unused]] const char* const kChoiceLabels[] = {
    QT_TRANSLATE_NOOP("Choice", "Cabinet"),     QT_TRANSLATE_NOOP("Choice", "Box"),
    QT_TRANSLATE_NOOP("Choice", "Drawer"),      QT_TRANSLATE_NOOP("Choice", "None"),
    QT_TRANSLATE_NOOP("Choice", "Birch Plywood"), QT_TRANSLATE_NOOP("Choice", "Birch"),
    QT_TRANSLATE_NOOP("Choice", "Oak"),         QT_TRANSLATE_NOOP("Choice", "Pine"),
    QT_TRANSLATE_NOOP("Choice", "MDF"),         QT_TRANSLATE_NOOP("Choice", "Dado"),
    QT_TRANSLATE_NOOP("Choice", "Shelf Pins"),  QT_TRANSLATE_NOOP("Choice", "In a Rabbet"),
    QT_TRANSLATE_NOOP("Choice", "One"),         QT_TRANSLATE_NOOP("Choice", "Two"),
    QT_TRANSLATE_NOOP("Choice", "Box Joint"),   QT_TRANSLATE_NOOP("Choice", "Through Dovetail"),
    QT_TRANSLATE_NOOP("Choice", "Half-Blind Dovetail"), QT_TRANSLATE_NOOP("Choice", "Rabbet"),
    QT_TRANSLATE_NOOP("Choice", "Butt"),        QT_TRANSLATE_NOOP("Choice", "In a Groove"),
    QT_TRANSLATE_NOOP("Choice", "Lift-Off"),    QT_TRANSLATE_NOOP("Choice", "Hinged"),
    QT_TRANSLATE_NOOP("Choice", "Sliding")};

// Hinges and drawer slides from the component libraries on this computer
// (mitcad#2604, step 3; the `installed_libraries` query): each row of a
// part whose id or name says hinge (slide), as add_casework's `hinges`
// (`slides`) take it, `insert_component`'s `library`. Kept in the state's
// object kHardware: {"hinges": [{value, label, library}], "slides": [...]}.
const QString kHardware = QStringLiteral("hardware_parts");
const QString kNone = QStringLiteral("none");

QJsonObject hardwareParts(const CommandContext& context) {
  QJsonArray hinges;
  QJsonArray slides;
  // The libraries' parts of a word, every one with its rows.
  const auto found = [&context](const QString& word) -> QJsonArray {
    try {
      return context
          .queryObject({{QStringLiteral("query"), QStringLiteral("installed_libraries")},
                        {QStringLiteral("search"), word},
                        {QStringLiteral("detail"), true},
                        {QStringLiteral("limit"), 100000}})
          .value(QStringLiteral("libraries"))
          .toArray();
    } catch (const std::exception&) {
      // No libraries here: no hardware to offer.
      return {};
    }
  };
  // A part of both words is a hinge, listed once.
  const auto add = [&hinges, &slides](const QJsonValue& value, bool wantHinges) {
    const QJsonObject library = value.toObject();
    if (library.value(QStringLiteral("needs_mitcad")).isObject()) {
      return; // for a newer MitCad (mitcad#7272): nothing of it is placed
    }
    for (const QJsonValue& entry : library.value(QStringLiteral("components")).toArray()) {
      const QJsonObject part = entry.toObject();
      const QString id = part.value(QStringLiteral("id")).toString();
      const QString name = part.value(QStringLiteral("name")).toString();
      const QString words = (id + QLatin1Char(' ') + name).toLower();
      const bool hinge = words.contains(QStringLiteral("hinge"));
      const bool slide = words.contains(QStringLiteral("slide"));
      if (wantHinges ? !hinge : (hinge || !slide)) {
        continue;
      }
      QStringList rows;
      for (const QJsonValue& row : part.value(QStringLiteral("rows")).toArray()) {
        rows << (row.isObject() ? row.toObject().value(QStringLiteral("name")).toString() : row.toString());
      }
      if (rows.isEmpty()) {
        rows << QString();
      }
      for (const QString& row : rows) {
        QJsonObject reference{{QStringLiteral("id"), library.value(QStringLiteral("id"))},
                              {QStringLiteral("url"), library.value(QStringLiteral("url"))},
                              {QStringLiteral("rev"), library.value(QStringLiteral("rev"))},
                              {QStringLiteral("component"), id}};
        if (!row.isEmpty()) {
          reference.insert(QStringLiteral("config"), row);
        }
        QJsonArray& list = hinge ? hinges : slides;
        list.append(QJsonObject{{QStringLiteral("value"), QStringLiteral("%1/%2/%3").arg(
                                                              library.value(QStringLiteral("id")).toString(), id, row)},
                                {QStringLiteral("label"), row.isEmpty() ? name : QStringLiteral("%1, %2").arg(name, row)},
                                {QStringLiteral("library"), reference}});
      }
    }
  };
  for (const QJsonValue& value : found(QStringLiteral("hinge"))) {
    add(value, true);
  }
  for (const QJsonValue& value : found(QStringLiteral("slide"))) {
    add(value, false);
  }
  return {{QStringLiteral("hinges"), hinges}, {QStringLiteral("slides"), slides}};
}

// The choices of Hinges (`key` "hinges") or Drawer Slides ("slides"):
// None, then the parts found.
Choices hardwareChoices(const CommandState& state, const QString& key) {
  // None in the interface language (the panel shows this list as it is,
  // mitcad#3938), the parts under their names.
  Choices choices{{kNone, QCoreApplication::translate("Choice", "None")}};
  for (const QJsonValue& value : state.object(kHardware).value(key).toArray()) {
    const QJsonObject part = value.toObject();
    choices.append({part.value(QStringLiteral("value")).toString(), part.value(QStringLiteral("label")).toString()});
  }
  return choices;
}

// The library part chosen in Hinges or Drawer Slides; empty for None.
QJsonObject chosenHardware(const CommandState& state, const QString& input, const QString& key) {
  const QString chosen = state.choice(input);
  for (const QJsonValue& value : state.object(kHardware).value(key).toArray()) {
    if (value.toObject().value(QStringLiteral("value")).toString() == chosen) {
      return value.toObject().value(QStringLiteral("library")).toObject();
    }
  }
  return {};
}

bool isType(const CommandState& state, const QString& type) { return state.choice(kType) == type; }

bool isCabinet(const CommandState& state) { return isType(state, kCabinet); }

bool isBox(const CommandState& state) { return isType(state, kBox); }

bool isDrawer(const CommandState& state) { return isType(state, kDrawer); }

bool boxOrDrawer(const CommandState& state) { return !isCabinet(state); }

// A cabinet with drawers in its opening (mitcad#2604, step 3): no shelves
// and no doors then.
bool withDrawers(const CommandState& state) {
  const double drawers = state.value(QStringLiteral("drawers"));
  return isCabinet(state) && std::isfinite(drawers) && drawers > 0.5;
}

bool shelvesShown(const CommandState& state) { return isCabinet(state) && !withDrawers(state); }

// The panels' thickness when Thickness is empty, as the model takes it.
QString defaultThickness(const CommandState& state) {
  if (isBox(state)) {
    return QStringLiteral("10 mm");
  }
  return isDrawer(state) ? QStringLiteral("12 mm") : QStringLiteral("18 mm");
}

// Whether an Auto value field is left empty: the model's default then.
bool leftEmpty(const CommandState& state, const QString& key) {
  return state.text(key).trimmed().isEmpty() || !std::isfinite(state.value(key));
}

// A value as the command sends it: its expression, so that one naming the
// design's parameters stays linked to them; its number when it has none.
QJsonValue valueOf(const CommandState& state, const QString& key) {
  const QString expression = state.expression(key);
  return expression.isEmpty() ? QJsonValue(state.value(key)) : QJsonValue(expression);
}

} // namespace

CommandDef caseworkCommand(const CommandContext& context) {
  CommandDef def;
  def.id = QStringLiteral("build.casework");
  def.name = QObject::tr("Casework");
  def.icon = QStringLiteral("casework");
  def.tooltip = QObject::tr("A cabinet, a box or a drawer of wooden panels joined by wood joints");
  def.keywords = {QStringLiteral("cabinet"),   QStringLiteral("bookshelf"), QStringLiteral("shelf"),
                  QStringLiteral("box"),       QStringLiteral("drawer"),    QStringLiteral("carcass"),
                  QStringLiteral("woodwork"),  QStringLiteral("furniture"), QStringLiteral("dado"),
                  QStringLiteral("system 32"), QStringLiteral("sliding lid")};
  def.modelCommand = true;
  const auto noBack = [](const CommandState& s) { return s.choice(QStringLiteral("back")) == QStringLiteral("none"); };
  const auto withDoors = [](const CommandState& s) { return s.choice(QStringLiteral("doors")) != QStringLiteral("0"); };
  const auto withLid = [](const CommandState& s) { return s.choice(QStringLiteral("lid")) != QStringLiteral("none"); };
  def.inputs = {
      choiceInput(kType, QObject::tr("Type"), kTypes, kCabinet)
          .withTooltip(QObject::tr("What the panels make: a cabinet with shelves, a box, or a drawer with its front")),
      valueInput(QStringLiteral("width"), QObject::tr("Width"), ValueKind::Length, QStringLiteral("800 mm"))
          .withStepMinimum(0.0, true)
          .withTooltip(QObject::tr("Outside, from side to side")),
      valueInput(QStringLiteral("depth"), QObject::tr("Depth"), ValueKind::Length, QStringLiteral("300 mm"))
          .withStepMinimum(0.0, true)
          .withTooltip(QObject::tr("Outside, from the front to the back")),
      valueInput(QStringLiteral("height"), QObject::tr("Height"), ValueKind::Length, QStringLiteral("1200 mm"))
          .withStepMinimum(0.0, true)
          .withTooltip(QObject::tr("Outside")),
      valueInput(QStringLiteral("thickness"), QObject::tr("Thickness"), ValueKind::Length, QString())
          .withStepMinimum(0.0, true)
          .withTooltip(QObject::tr("The panels' thickness; empty: the type's"))
          .withAuto([](const CommandState& s, const CommandContext&) { return defaultThickness(s); }),
      valueInput(QStringLiteral("joint_depth"), QObject::tr("Joint Depth"), ValueKind::Length, QString())
          .withStepMinimum(0.0, true)
          .withTooltip(QObject::tr("How deep the dados, rabbets and grooves are; empty: a third of the thickness"))
          .withAuto([](const CommandState&, const CommandContext&) { return QString(); }),
      choiceInput(QStringLiteral("material"), QObject::tr("Material"), kMaterials, QStringLiteral("plywood_birch"))
          .withTooltip(QObject::tr("The panels' material; None: they keep the material they have")),
      // A cabinet's.
      valueInput(QStringLiteral("drawers"), QObject::tr("Drawers"), ValueKind::Unitless, QStringLiteral("0"))
          .withStepMinimum(0)
          .withTooltip(QObject::tr("Drawers stacked in the opening, instead of shelves and doors"))
          .withVisible(isCabinet),
      valueInput(QStringLiteral("shelves"), QObject::tr("Shelves"), ValueKind::Unitless, QStringLiteral("2"))
          .withStepMinimum(0)
          .withTooltip(QObject::tr("Spaced evenly between the bottom and the top"))
          .withVisible(shelvesShown),
      choiceInput(QStringLiteral("shelf_joint"), QObject::tr("Shelf Joint"), kShelfJoints, QStringLiteral("dado"))
          .withTooltip(QObject::tr("Fixed shelves in dados, or loose ones on pins in rows of holes"))
          .withVisible(shelvesShown),
      choiceInput(QStringLiteral("back"), QObject::tr("Back"), kBacks, QStringLiteral("rabbet"))
          .withTooltip(QObject::tr("A back panel set in rabbets at the sides' back edges, or none"))
          .withVisible(isCabinet),
      valueInput(QStringLiteral("back_thickness"), QObject::tr("Back Thickness"), ValueKind::Length,
                 QStringLiteral("6 mm"))
          .withStepMinimum(0.0, true)
          .withTooltip(QObject::tr("The back panel's thickness, from the front to the back"))
          .withVisible([noBack](const CommandState& s) { return isCabinet(s) && !noBack(s); }),
      choiceInput(QStringLiteral("doors"), QObject::tr("Doors"), kDoors, QStringLiteral("0"))
          .withTooltip(QObject::tr("Door panels over the front, as thick as the panels"))
          .withVisible(shelvesShown),
      valueInput(QStringLiteral("door_gap"), QObject::tr("Door Gap"), ValueKind::Length, QStringLiteral("2 mm"))
          .withStepMinimum(0.0)
          .withTooltip(QObject::tr("Round each door or drawer front"))
          .withVisible([withDoors](const CommandState& s) {
            return withDrawers(s) || (isCabinet(s) && withDoors(s));
          }),
      // A box's and a drawer's.
      choiceInput(QStringLiteral("corner"), QObject::tr("Corner Joint"), kCorners, QStringLiteral("box_joint"))
          .withTooltip(QObject::tr("How the front and the back meet the sides"))
          .withVisible(boxOrDrawer),
      choiceInput(QStringLiteral("bottom"), QObject::tr("Bottom"), kBottoms, QStringLiteral("groove"))
          .withTooltip(QObject::tr("The bottom held all round: in a groove above the walls' lower edge, or in a "
                                   "rabbet flush with it"))
          .withVisible(boxOrDrawer),
      valueInput(QStringLiteral("bottom_thickness"), QObject::tr("Bottom Thickness"), ValueKind::Length,
                 QStringLiteral("6 mm"))
          .withStepMinimum(0.0, true)
          .withTooltip(QObject::tr("The bottom panel's thickness, apart from the walls'; its groove or rabbet fits it"))
          .withVisible(boxOrDrawer),
      // A box's.
      choiceInput(QStringLiteral("lid"), QObject::tr("Lid"), kLids, QStringLiteral("none"))
          .withTooltip(QObject::tr("A lid on the top, lifted off or hinged, or sliding in grooves out of the front"))
          .withVisible(isBox),
      valueInput(QStringLiteral("lid_thickness"), QObject::tr("Lid Thickness"), ValueKind::Length, QString())
          .withStepMinimum(0.0, true)
          .withTooltip(QObject::tr("Empty: 6 mm for a sliding lid, else the panels' thickness"))
          .withAuto([](const CommandState&, const CommandContext&) { return QString(); })
          .withVisible([withLid](const CommandState& s) { return isBox(s) && withLid(s); }),
      // A drawer's.
      valueInput(QStringLiteral("front_overlay"), QObject::tr("Front Overlay"), ValueKind::Length,
                 QStringLiteral("10 mm"))
          .withStepMinimum(0.0)
          .withTooltip(QObject::tr("How far the front reaches past the box on each side"))
          .withVisible(isDrawer),
      valueInput(QStringLiteral("slide_clearance"), QObject::tr("Slide Clearance"), ValueKind::Length,
                 QStringLiteral("12.7 mm"))
          .withStepMinimum(0.0)
          .withTooltip(QObject::tr("The room for a drawer slide on each side"))
          .withVisible([](const CommandState& s) { return isDrawer(s) || withDrawers(s); }),
      // Hinges and slides from the libraries (mitcad#2604, step 3).
      choiceInput(QStringLiteral("hinges"), QObject::tr("Hinges"), {}, kNone)
          .withChoices([](const CommandState& s) { return hardwareChoices(s, QStringLiteral("hinges")); })
          .withTooltip(QObject::tr("A hinge from your component libraries, placed on each door's back"))
          .withVisible([withDoors](const CommandState& s) { return shelvesShown(s) && withDoors(s); }),
      choiceInput(QStringLiteral("slides"), QObject::tr("Drawer Slides"), {}, kNone)
          .withChoices([](const CommandState& s) { return hardwareChoices(s, QStringLiteral("slides")); })
          .withTooltip(QObject::tr("A drawer slide from your component libraries, placed on each side of each "
                                   "drawer"))
          .withVisible([](const CommandState& s) { return isDrawer(s) || withDrawers(s); }),
      checkInput(QStringLiteral("component"), QObject::tr("As a Component"), true)
          .withTooltip(QObject::tr("In a component of its own; off: in the active component")),
  };
  def.build = [noBack, withDoors, withLid](const CommandState& state, const CommandContext&) {
    const QString type = state.choice(kType);
    QJsonObject command{{QStringLiteral("cmd"), QStringLiteral("add_casework")},
                        {QStringLiteral("type"), type},
                        {QStringLiteral("component"), state.checked(QStringLiteral("component"))}};
    for (const char* key : {"width", "depth", "height"}) {
      command.insert(QString::fromLatin1(key), valueOf(state, QString::fromLatin1(key)));
    }
    const auto optional = [&state, &command](const char* key) {
      const QString id = QString::fromLatin1(key);
      if (!leftEmpty(state, id)) {
        command.insert(id, valueOf(state, id));
      }
    };
    optional("thickness");
    optional("joint_depth");
    const QString material = state.choice(QStringLiteral("material"));
    if (!material.isEmpty() && material != kNoMaterial) {
      command.insert(QStringLiteral("material"), material);
    }
    if (type == kCabinet) {
      const double drawers = state.value(QStringLiteral("drawers"));
      if (!std::isfinite(drawers) || drawers < 0.0 || std::abs(drawers - std::round(drawers)) > 1e-9) {
        return Built::failure(QObject::tr("Drawers must be a whole number, 0 or more."), QStringLiteral("drawers"));
      }
      command.insert(QStringLiteral("back"), state.choice(QStringLiteral("back")));
      if (!noBack(state)) {
        command.insert(QStringLiteral("back_thickness"), valueOf(state, QStringLiteral("back_thickness")));
      }
      if (withDrawers(state)) {
        // Drawers fill the opening: no shelves, no doors.
        command.insert(QStringLiteral("drawers"), static_cast<qint64>(std::llround(std::min(drawers, 1e6))));
        command.insert(QStringLiteral("door_gap"), valueOf(state, QStringLiteral("door_gap")));
        command.insert(QStringLiteral("slide_clearance"), valueOf(state, QStringLiteral("slide_clearance")));
        if (const QJsonObject slides = chosenHardware(state, QStringLiteral("slides"), QStringLiteral("slides"));
            !slides.isEmpty()) {
          command.insert(QStringLiteral("slides"), slides);
        }
      } else {
        const double shelves = state.value(QStringLiteral("shelves"));
        if (!std::isfinite(shelves) || shelves < 0.0 || std::abs(shelves - std::round(shelves)) > 1e-9) {
          return Built::failure(QObject::tr("Shelves must be a whole number, 0 or more."), QStringLiteral("shelves"));
        }
        command.insert(QStringLiteral("shelves"), static_cast<qint64>(std::llround(std::min(shelves, 1e6))));
        command.insert(QStringLiteral("shelf_joint"), state.choice(QStringLiteral("shelf_joint")));
        command.insert(QStringLiteral("doors"), state.choice(QStringLiteral("doors")).toInt());
        if (withDoors(state)) {
          command.insert(QStringLiteral("door_gap"), valueOf(state, QStringLiteral("door_gap")));
          const QJsonObject hinges = chosenHardware(state, QStringLiteral("hinges"), QStringLiteral("hinges"));
          if (!hinges.isEmpty()) {
            command.insert(QStringLiteral("hinges"), hinges);
          }
        }
      }
    } else {
      command.insert(QStringLiteral("corner"), state.choice(QStringLiteral("corner")));
      command.insert(QStringLiteral("bottom"), state.choice(QStringLiteral("bottom")));
      command.insert(QStringLiteral("bottom_thickness"), valueOf(state, QStringLiteral("bottom_thickness")));
      if (type == kBox) {
        command.insert(QStringLiteral("lid"), state.choice(QStringLiteral("lid")));
        if (withLid(state)) {
          optional("lid_thickness");
        }
      } else {
        command.insert(QStringLiteral("front_overlay"), valueOf(state, QStringLiteral("front_overlay")));
        command.insert(QStringLiteral("slide_clearance"), valueOf(state, QStringLiteral("slide_clearance")));
        if (const QJsonObject slides = chosenHardware(state, QStringLiteral("slides"), QStringLiteral("slides"));
            !slides.isEmpty()) {
          command.insert(QStringLiteral("slides"), slides);
        }
      }
    }
    return Built::of({{QStringLiteral("commands"), QJsonArray{command}}, {QStringLiteral("label"), QStringLiteral("Casework")}});
  };
  def.describe = [](const CommandState& state, const CommandContext&) {
    return QStringLiteral("Casework %1, %2 x %3 x %4")
        .arg(state.choice(kType), state.text(QStringLiteral("width")), state.text(QStringLiteral("depth")),
             state.text(QStringLiteral("height")));
  };
  // Offered for every design: it makes its own panels.
  (void)context;
  // The hinges and slides the libraries here have, read once when it
  // starts (mitcad#2604, step 3).
  def.init = [](CommandState& state, const CommandContext& model) {
    state.setObject(kHardware, hardwareParts(model));
    qInfo().noquote() << QStringLiteral("Casework hardware: %1 hinge(s), %2 slide(s) in the libraries")
                             .arg(state.object(kHardware).value(QStringLiteral("hinges")).toArray().size())
                             .arg(state.object(kHardware).value(QStringLiteral("slides")).toArray().size());
  };
  return def;
}

} // namespace mitcad::cmd
