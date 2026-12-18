// SPDX-License-Identifier: MIT
// Wood Joint (mitcad#2604; reference/build.md and app/COMMANDS.md, "Wood Joint"):
// the Build tab's woodworking joint between two parts, in the Connect
// group, chosen by its Type. Every type but Mortise and Tenon and Dogbone
// adds a `wood_joint` feature; those two add the features of their own
// commands (Solid › Modify › Joinery), with those commands' inputs and
// definitions, and are edited there. Values left at 0 are left out, so
// that the model's defaults apply. The two parts may be timber members
// Build placed side by side, each in a component of its own (mitcad#2825):
// the feature goes into the component that holds both and names each
// part's occurrence path from it (CommandSupport's partsPlacement).
#include <limits>
#include <optional>

#include <QCoreApplication>
#include <QHash>
#include <QJsonArray>

#include "../build/BuildModel.hpp"
#include "../framework/LengthUnits.hpp"
#include "CommandFactories.hpp"
#include "CommandSupport.hpp"

namespace mitcad::cmd {
namespace {

const Choices kJointTypes = {{QStringLiteral("dado"), QStringLiteral("Dado")},
                             {QStringLiteral("rabbet"), QStringLiteral("Rabbet")},
                             {QStringLiteral("tongue_and_groove"), QStringLiteral("Tongue and Groove")},
                             {QStringLiteral("bridle"), QStringLiteral("Bridle")},
                             {QStringLiteral("box_joint"), QStringLiteral("Box Joint")},
                             {QStringLiteral("loose_tenon"), QStringLiteral("Loose Tenon")},
                             {QStringLiteral("dowel"), QStringLiteral("Dowel")},
                             {QStringLiteral("dovetail_through"), QStringLiteral("Through Dovetail")},
                             {QStringLiteral("dovetail_half_blind"), QStringLiteral("Half-Blind Dovetail")},
                             {QStringLiteral("dovetail_sliding"), QStringLiteral("Sliding Dovetail")},
                             {QStringLiteral("half_lap"), QStringLiteral("Half Lap")},
                             {QStringLiteral("cross_lap"), QStringLiteral("Cross Lap")},
                             {QStringLiteral("biscuit"), QStringLiteral("Biscuit")},
                             {QStringLiteral("miter_spline"), QStringLiteral("Miter Spline")},
                             {QStringLiteral("miter_key"), QStringLiteral("Miter Key")},
                             {QStringLiteral("pocket_hole"), QStringLiteral("Pocket Hole")},
                             {QStringLiteral("scarf"), QStringLiteral("Scarf")},
                             {QStringLiteral("mortise_tenon"), QStringLiteral("Mortise and Tenon")},
                             {QStringLiteral("dogbone"), QStringLiteral("Dogbone")}};

const QString kMortiseTenon = QStringLiteral("mortise_tenon");
const QString kDogbone = QStringLiteral("dogbone");

std::function<bool(const CommandState&)> jointTypeIn(const QStringList& types) {
  return [types](const CommandState& state) { return types.contains(state.choice(QStringLiteral("type"))); };
}

bool severalPieces(const CommandState& state) { return state.value(QStringLiteral("count")) > 1.0; }

// The wood joint types (all but Mortise and Tenon and Dogbone).
QStringList woodTypes() {
  QStringList types;
  for (const auto& choice : kJointTypes) {
    if (choice.first != kMortiseTenon && choice.first != kDogbone) {
      types << choice.first;
    }
  }
  return types;
}

// The wood joint types that space several pieces along the end face.
const QStringList kSpaced = {QStringLiteral("loose_tenon"), QStringLiteral("dowel"), QStringLiteral("biscuit"),
                             QStringLiteral("miter_key"), QStringLiteral("pocket_hole")};

// Which wood joint types use each of Mortise and Tenon's inputs, besides
// Mortise and Tenon itself; an input not listed is Mortise and Tenon's
// alone.
QStringList woodTypesOf(const QString& input) {
  if (input == QStringLiteral("face") || input == QStringLiteral("mortise_body")) {
    return woodTypes();
  }
  if (input == QStringLiteral("clearance")) {
    QStringList types = woodTypes();
    types.removeAll(QStringLiteral("pocket_hole"));
    return types;
  }
  if (input == QStringLiteral("width")) {
    return {QStringLiteral("loose_tenon")};
  }
  if (input == QStringLiteral("thickness")) {
    return {QStringLiteral("tongue_and_groove"), QStringLiteral("bridle"),       QStringLiteral("loose_tenon"),
            QStringLiteral("dovetail_sliding"),  QStringLiteral("miter_spline"), QStringLiteral("miter_key"),
            QStringLiteral("biscuit")};
  }
  if (input == QStringLiteral("offset_thickness")) {
    return {QStringLiteral("tongue_and_groove"), QStringLiteral("bridle"),       QStringLiteral("loose_tenon"),
            QStringLiteral("dowel"),             QStringLiteral("dovetail_sliding"), QStringLiteral("biscuit"),
            QStringLiteral("miter_spline"),      QStringLiteral("miter_key"),    QStringLiteral("pocket_hole")};
  }
  if (input == QStringLiteral("offset_width")) {
    return {QStringLiteral("loose_tenon"), QStringLiteral("dowel"), QStringLiteral("biscuit"),
            QStringLiteral("miter_spline"), QStringLiteral("pocket_hole")};
  }
  if (input == QStringLiteral("count") || input == QStringLiteral("start_offset") ||
      input == QStringLiteral("end_offset")) {
    return kSpaced;
  }
  return {};
}

// The depth and thickness a new joint of the chosen type starts with, in
// the design's unit.
void jointTypeDefaults(CommandState& state, const CommandContext& context) {
  const QString type = state.choice(QStringLiteral("type"));
  const QHash<QString, QString> depths = {
      {QStringLiteral("dado"), QStringLiteral("6 mm")},
      {QStringLiteral("rabbet"), QStringLiteral("6 mm")},
      {QStringLiteral("tongue_and_groove"), QStringLiteral("10 mm")},
      {QStringLiteral("loose_tenon"), QStringLiteral("20 mm")},
      {QStringLiteral("dowel"), QStringLiteral("20 mm")},
      {QStringLiteral("dovetail_half_blind"), QStringLiteral("12 mm")},
      {QStringLiteral("dovetail_sliding"), QStringLiteral("10 mm")},
      {QStringLiteral("biscuit"), QStringLiteral("8 mm")},
      {QStringLiteral("miter_spline"), QStringLiteral("10 mm")},
      {QStringLiteral("miter_key"), QStringLiteral("10 mm")},
      {QStringLiteral("pocket_hole"), QStringLiteral("25 mm")},
      {QStringLiteral("scarf"), QStringLiteral("80 mm")}};
  const QHash<QString, QString> thicknesses = {{QStringLiteral("dovetail_sliding"), QStringLiteral("8 mm")},
                                               {QStringLiteral("miter_spline"), QStringLiteral("4 mm")},
                                               {QStringLiteral("miter_key"), QStringLiteral("3 mm")},
                                               {QStringLiteral("biscuit"), QStringLiteral("4 mm")}};
  const auto set = [&](const QString& key, const QString& text) {
    state.setText(key, defaultLengthText(text, context.lengthUnit()));
    state.setValue(key, std::numeric_limits<double>::quiet_NaN());
  };
  if (depths.contains(type)) {
    set(QStringLiteral("depth"), depths.value(type));
  }
  if (thicknesses.contains(type)) {
    set(QStringLiteral("thickness"), thicknesses.value(type));
  }
}

// The wood joint's own inputs, after the parts.
std::vector<InputDef> woodInputs() {
  const QString dovetails[] = {QStringLiteral("dovetail_through"), QStringLiteral("dovetail_half_blind")};
  std::vector<InputDef> inputs;
  inputs.push_back(
      valueInput(QStringLiteral("depth"), QObject::tr("Depth"), ValueKind::Length, QStringLiteral("6 mm"))
          .withStepMinimum(0.0, true)
          .withTooltip(QObject::tr("How far the joint goes into the other part"))
          .withVisible(jointTypeIn(
              {QStringLiteral("dado"), QStringLiteral("rabbet"), QStringLiteral("tongue_and_groove"),
               QStringLiteral("loose_tenon"), QStringLiteral("dowel"), QStringLiteral("dovetail_half_blind"),
               QStringLiteral("dovetail_sliding"), QStringLiteral("biscuit"), QStringLiteral("miter_spline"),
               QStringLiteral("miter_key"), QStringLiteral("pocket_hole"), QStringLiteral("scarf")})));
  inputs.push_back(
      valueInput(QStringLiteral("body_depth"), QObject::tr("Back Depth"), ValueKind::Length, QStringLiteral("0 mm"))
          .withStepMinimum(0.0)
          .withTooltip(QObject::tr("How far the pieces go into the end face's part; 0: as deep as Depth"))
          .withVisible(
              jointTypeIn({QStringLiteral("loose_tenon"), QStringLiteral("dowel"), QStringLiteral("miter_spline")})));
  inputs.push_back(valueInput(QStringLiteral("dowel_diameter"), QObject::tr("Dowel Diameter"), ValueKind::Length,
                              QStringLiteral("8 mm"))
                       .withStepMinimum(0.0, true)
                       .withTooltip(QObject::tr("Each round dowel's diameter, and its holes' in both parts"))
                       .withVisible(jointTypeIn({QStringLiteral("dowel")})));
  inputs.push_back(
      valueInput(QStringLiteral("fingers"), QObject::tr("Fingers"), ValueKind::Unitless, QStringLiteral("0"))
          .withStepMinimum(0)
          .withTooltip(QObject::tr("Both parts' fingers along the end face; 0: an odd count near its length "
                                   "over its thickness"))
          .withVisible(jointTypeIn({QStringLiteral("box_joint")})));
  inputs.push_back(
      valueInput(QStringLiteral("tails"), QObject::tr("Tails"), ValueKind::Unitless, QStringLiteral("0"))
          .withStepMinimum(0)
          .withTooltip(QObject::tr("How many tails along the end face; 0: one for about three times its "
                                   "thickness"))
          .withVisible(jointTypeIn({dovetails[0], dovetails[1]})));
  inputs.push_back(
      valueInput(QStringLiteral("tail_width"), QObject::tr("Tail Width"), ValueKind::Length, QStringLiteral("0 mm"))
          .withStepMinimum(0.0)
          .withTooltip(QObject::tr("Each tail's width at the end face; 0: half the spacing of the tails"))
          .withVisible(jointTypeIn({dovetails[0], dovetails[1]})));
  inputs.push_back(
      valueInput(QStringLiteral("dovetail_angle"), QObject::tr("Dovetail Angle"), ValueKind::Angle,
                 QStringLiteral("0 deg"))
          .withStepMinimum(0.0)
          .withTooltip(QObject::tr("How much the tails or the tongue widen on each side; 0: 1 in 8"))
          .withVisible(jointTypeIn({dovetails[0], dovetails[1], QStringLiteral("dovetail_sliding")})));
  inputs.push_back(
      valueInput(QStringLiteral("lap_thickness"), QObject::tr("Lap Thickness"), ValueKind::Length,
                 QStringLiteral("0 mm"))
          .withStepMinimum(0.0)
          .withTooltip(QObject::tr("How much of the end goes through the other part; 0: half"))
          .withVisible(jointTypeIn({QStringLiteral("half_lap")})));
  inputs.push_back(
      valueInput(QStringLiteral("spline_length"), QObject::tr("Spline Length"), ValueKind::Length,
                 QStringLiteral("0 mm"))
          .withStepMinimum(0.0)
          .withTooltip(QObject::tr("Along the miter face's longest edge; 0: all of it"))
          .withVisible(jointTypeIn({QStringLiteral("miter_spline")})));
  inputs.push_back(valueInput(QStringLiteral("blade_diameter"), QObject::tr("Blade Diameter"), ValueKind::Length,
                              QStringLiteral("100 mm"))
                       .withStepMinimum(0.0, true)
                       .withTooltip(QObject::tr("The joiner's blade, which gives the biscuit's curve"))
                       .withVisible(jointTypeIn({QStringLiteral("biscuit")})));
  inputs.push_back(valueInput(QStringLiteral("bore_diameter"), QObject::tr("Bore Diameter"), ValueKind::Length,
                              QStringLiteral("9.5 mm"))
                       .withStepMinimum(0.0, true)
                       .withTooltip(QObject::tr("The wide bore for the screw's head, out of the part's side"))
                       .withVisible(jointTypeIn({QStringLiteral("pocket_hole")})));
  inputs.push_back(valueInput(QStringLiteral("pilot_diameter"), QObject::tr("Pilot Diameter"), ValueKind::Length,
                              QStringLiteral("3.5 mm"))
                       .withStepMinimum(0.0, true)
                       .withTooltip(QObject::tr("The narrow hole for the screw, from the end face on into the "
                                                "other part"))
                       .withVisible(jointTypeIn({QStringLiteral("pocket_hole")})));
  inputs.push_back(
      valueInput(QStringLiteral("pilot_length"), QObject::tr("Pilot Length"), ValueKind::Length,
                 QStringLiteral("0 mm"))
          .withStepMinimum(0.0)
          .withTooltip(QObject::tr("The pilot from the end face to the bore; 0: 10 mm"))
          .withVisible(jointTypeIn({QStringLiteral("pocket_hole")})));
  inputs.push_back(valueInput(QStringLiteral("pocket_angle"), QObject::tr("Pocket Angle"), ValueKind::Angle,
                              QStringLiteral("15 deg"))
                       .withStepMinimum(0.0, true)
                       .withTooltip(QObject::tr("The hole's angle to the part's side"))
                       .withVisible(jointTypeIn({QStringLiteral("pocket_hole")})));
  inputs.push_back(
      checkInput(QStringLiteral("flip"), QObject::tr("Flip"), false)
          .withTooltip(QObject::tr("The joint the other way round: which part, side or end"))
          .withVisible(jointTypeIn({QStringLiteral("box_joint"), QStringLiteral("half_lap"),
                                    QStringLiteral("cross_lap"), QStringLiteral("miter_key"),
                                    QStringLiteral("pocket_hole"), QStringLiteral("scarf")})));
  return inputs;
}

// The types a joint between BUILD parts of two components takes
// (`build_panel_joint`, mitcad#2604): the panel's size grows into the
// other part's dado, rabbet or groove.
const QStringList kPanelJointTypes = {QStringLiteral("dado"), QStringLiteral("rabbet"),
                                      QStringLiteral("tongue_and_groove")};

// Whether the picks are a panel joint's: one of its types, both parts
// picked, in two occurrences, the end face a BUILD panel's and the other
// part a BUILD part. Members of other roles (timber placed side by side,
// mitcad#2825) are joined by the `wood_joint` feature in the component
// that holds both instead.
bool panelJointPicked(const CommandState& state, const CommandContext& context) {
  if (!kPanelJointTypes.contains(state.choice(QStringLiteral("type")))) {
    return false;
  }
  const Selection& faces = state.items(QStringLiteral("face"));
  const Selection& others = state.items(QStringLiteral("mortise_body"));
  if (faces.isEmpty() || others.isEmpty() || faces.first().occurrence == others.first().occurrence) {
    return false;
  }
  const std::optional<build::BuildPart> panel = build::partOf(faces.first(), context);
  return panel && panel->role == QStringLiteral("panel") && build::partOf(others.first(), context).has_value();
}

// The panel joint between BUILD parts of two components: the model command
// that cuts the other part and grows the panel.
Built panelJointBuild(const QString& type, const CommandState& state, const CommandContext& context) {
  const SelectionItem& face = state.items(QStringLiteral("face")).first();
  const SelectionItem& other = state.items(QStringLiteral("mortise_body")).first();
  const std::optional<build::BuildPart> panel = build::partOf(face, context);
  const std::optional<build::BuildPart> into = build::partOf(other, context);
  if (!panel || !into) {
    return Built::failure(QObject::tr("Pick both parts in the same component, or two parts of the Build tab."),
                          QStringLiteral("mortise_body"));
  }
  QJsonObject command{{QStringLiteral("cmd"), QStringLiteral("build_panel_joint")},
                      {QStringLiteral("panel"), panel->component},
                      {QStringLiteral("into"), into->component},
                      {QStringLiteral("kind"), type},
                      {QStringLiteral("depth"), state.expression(QStringLiteral("depth"))},
                      {QStringLiteral("clearance"), state.expression(QStringLiteral("clearance"))}};
  if (type == QStringLiteral("tongue_and_groove")) {
    command.insert(QStringLiteral("thickness"), state.expression(QStringLiteral("thickness")));
    if (nonZero(state, QStringLiteral("offset_thickness"))) {
      command.insert(QStringLiteral("offset_thickness"), state.expression(QStringLiteral("offset_thickness")));
    }
  }
  return Built::of(QJsonObject{{QStringLiteral("label"), QObject::tr("Wood Joint")},
                               {QStringLiteral("commands"), QJsonArray{command}}});
}

// The definition of a wood joint of `type` from the panel's inputs.
Built woodJointBuild(const QString& type, const CommandState& state, const CommandContext& context) {
  Built result;
  const SelectionItem& face = state.items(QStringLiteral("face")).first();
  const SelectionItem& other = state.items(QStringLiteral("mortise_body")).first();
  if (other.owner == face.owner) {
    return Built::failure(QObject::tr("The joint goes into another part than the end face's."),
                          QStringLiteral("mortise_body"));
  }
  // Both parts where their occurrences place them, in the component that
  // holds both (mitcad#2825): timber members Build placed side by side,
  // each in a component of its own.
  const PartsPlacement placement = partsPlacement(face, other, state, context);
  if (!placement.error.isEmpty()) {
    return Built::failure(placement.error, QStringLiteral("mortise_body"));
  }
  const QJsonObject ref = face.reference().toObject();
  QJsonObject d{{QStringLiteral("type"), QStringLiteral("wood_joint")},
                {QStringLiteral("kind"), type},
                {QStringLiteral("body"), ref.value(QStringLiteral("body"))},
                {QStringLiteral("face"), ref.value(QStringLiteral("face"))},
                {QStringLiteral("other"), other.owner}};
  if (!placement.first.isEmpty()) {
    d.insert(QStringLiteral("body_occurrence"), placement.first);
  }
  if (!placement.second.isEmpty()) {
    d.insert(QStringLiteral("other_occurrence"), placement.second);
  }
  const auto value = [&](const char* key, const char* input) {
    d.insert(QString::fromLatin1(key), state.expression(QString::fromLatin1(input)));
  };
  // A value left at 0 is left out (the model's default).
  const auto given = [&](const char* key, const char* input) {
    if (nonZero(state, QString::fromLatin1(input))) {
      value(key, input);
    }
  };
  const auto is = [&](std::initializer_list<const char*> types) {
    for (const char* t : types) {
      if (type == QLatin1String(t)) {
        return true;
      }
    }
    return false;
  };
  if (!is({"bridle", "box_joint", "dovetail_through", "half_lap", "cross_lap"})) {
    value("depth", "depth");
  }
  if (is({"tongue_and_groove", "bridle", "loose_tenon", "dovetail_sliding", "miter_spline", "miter_key",
          "biscuit"})) {
    value("thickness", "thickness");
  }
  if (is({"loose_tenon"})) {
    value("width", "width");
  }
  if (is({"dowel"})) {
    value("diameter", "dowel_diameter");
  }
  if (is({"loose_tenon", "dowel", "miter_spline"})) {
    given("body_depth", "body_depth");
  }
  if (is({"tongue_and_groove", "bridle", "loose_tenon", "dowel", "dovetail_sliding", "biscuit", "miter_spline",
          "miter_key", "pocket_hole"})) {
    given("offset_thickness", "offset_thickness");
  }
  if (is({"loose_tenon", "dowel", "biscuit", "miter_key", "pocket_hole"})) {
    // A count of 1 is left out with its start and end offsets; with
    // several pieces the offset along the width is not used.
    if (state.expression(QStringLiteral("count")).trimmed() != QStringLiteral("1")) {
      value("count", "count");
      value("start_offset", "start_offset");
      value("end_offset", "end_offset");
    } else if (!is({"miter_key"})) {
      given("offset_width", "offset_width");
    }
  }
  if (is({"miter_spline"})) {
    given("offset_width", "offset_width");
    given("width", "spline_length");
  }
  if (is({"box_joint"})) {
    given("count", "fingers");
  }
  if (is({"dovetail_through", "dovetail_half_blind"})) {
    given("count", "tails");
    given("width", "tail_width");
  }
  if (is({"dovetail_through", "dovetail_half_blind", "dovetail_sliding"})) {
    given("angle", "dovetail_angle");
  }
  if (is({"half_lap"})) {
    given("thickness", "lap_thickness");
  }
  if (is({"biscuit"})) {
    value("diameter", "blade_diameter");
  }
  if (is({"pocket_hole"})) {
    value("diameter", "bore_diameter");
    value("pilot_diameter", "pilot_diameter");
    value("angle", "pocket_angle");
    given("body_depth", "pilot_length");
  }
  if (is({"box_joint", "half_lap", "cross_lap", "miter_key", "pocket_hole", "scarf"}) &&
      state.checked(QStringLiteral("flip"))) {
    d.insert(QStringLiteral("flip"), true);
  }
  if (!is({"pocket_hole"})) {
    value("clearance", "clearance");
  }
  result.def = d;
  return result;
}

} // namespace

CommandDef woodJointCommand(const CommandContext& context) {
  const CommandDef mortise = mortiseTenonCommand(context);
  const CommandDef dogbone = dogboneCommand(context);
  CommandDef def;
  def.id = QStringLiteral("build.joint");
  def.name = QObject::tr("Wood Joint");
  // Its whole name under its button, translated where a language's is long
  // (mitcad#2791).
  def.shortLabel = QCoreApplication::translate("RibbonLabel", "Wood Joint");
  def.icon = QStringLiteral("wood-joint");
  def.tooltip = QObject::tr("A woodworking joint between two parts, both cut to fit");
  def.keywords = {QStringLiteral("joinery"),    QStringLiteral("woodworking"), QStringLiteral("dado"),
                  QStringLiteral("housing"),    QStringLiteral("rabbet"),      QStringLiteral("rebate"),
                  QStringLiteral("tongue"),     QStringLiteral("groove"),      QStringLiteral("bridle"),
                  QStringLiteral("box joint"),  QStringLiteral("loose tenon"), QStringLiteral("dowel"),
                  QStringLiteral("mortise"),    QStringLiteral("tenon"),       QStringLiteral("dogbone"),
                  QStringLiteral("dovetail"),   QStringLiteral("lap"),         QStringLiteral("biscuit"),
                  QStringLiteral("spline"),     QStringLiteral("miter key"),   QStringLiteral("pocket hole"),
                  QStringLiteral("scarf")};
  def.featureType = QStringLiteral("wood_joint");
  const auto mortiseType = jointTypeIn({kMortiseTenon});
  const auto dogboneType = jointTypeIn({kDogbone});

  def.inputs.push_back(choiceInput(QStringLiteral("type"), QObject::tr("Type"), kJointTypes, QStringLiteral("dado"))
                           .withTooltip(QObject::tr("The kind of joint between the two parts; the rows below "
                                                    "change with it"))
                           .withOnChange([](CommandState& state, const CommandContext& model) {
                             jointTypeDefaults(state, model);
                           }));
  for (InputDef input : mortise.inputs) {
    const QStringList types = woodTypesOf(input.id);
    const auto own = input.visible;
    const QString id = input.id;
    // Mortise and Tenon shows its inputs as its own command does; a wood
    // joint type shows those it uses, Count's start and end offsets with
    // several pieces and the offset along the width with one.
    input.visible = [own, mortiseType, types, id](const CommandState& s) {
      if (mortiseType(s)) {
        return !own || own(s);
      }
      const QString type = s.choice(QStringLiteral("type"));
      if (!types.contains(type)) {
        return false;
      }
      if (id == QStringLiteral("start_offset") || id == QStringLiteral("end_offset")) {
        return severalPieces(s);
      }
      if (id == QStringLiteral("offset_width")) {
        return type == QStringLiteral("miter_spline") || !severalPieces(s);
      }
      return true;
    };
    if (id == QStringLiteral("face")) {
      input.labelFor = [](const CommandState& s) {
        const QString type = s.choice(QStringLiteral("type"));
        if (type == QStringLiteral("cross_lap")) {
          return QObject::tr("Side Face");
        }
        if (type == QStringLiteral("miter_spline") || type == QStringLiteral("miter_key")) {
          return QObject::tr("Miter Face");
        }
        return QObject::tr("End Face");
      };
    }
    if (id == QStringLiteral("mortise_body")) {
      input.label = QObject::tr("Other Part");
      input.tooltip = QObject::tr("The part the joint is cut into");
      input.labelFor = [mortiseType](const CommandState& s) {
        return mortiseType(s) ? QObject::tr("Mortise Body") : QObject::tr("Other Part");
      };
    }
    if (id == QStringLiteral("count")) {
      input.tooltip = QObject::tr("How many tenons, dowels, biscuits, keys or holes, spaced evenly");
    }
    def.inputs.push_back(input);
    if (id == QStringLiteral("mortise_body")) {
      for (const InputDef& woodInput : woodInputs()) {
        def.inputs.push_back(woodInput);
      }
    }
  }
  for (InputDef input : dogbone.inputs) {
    const auto own = input.visible;
    input.visible = [own, dogboneType](const CommandState& s) { return dogboneType(s) && (!own || own(s)); };
    if (input.id == QStringLiteral("dogbone_type")) {
      input.label = QObject::tr("Relief");
    }
    def.inputs.push_back(input);
  }
  def.enabled = [&context] { return hasBodies(context); };
  // Into the component that holds both parts (mitcad#2825); a dogbone has
  // no other part.
  def.addOptions =
      intoPartsComponent(context, QStringLiteral("face"), QStringLiteral("mortise_body"),
                         [](const CommandState& s) { return s.choice(QStringLiteral("type")) != kDogbone; });

  const auto mortiseBuild = mortise.build;
  const auto dogboneBuild = dogbone.build;
  def.build = [mortiseBuild, dogboneBuild](const CommandState& state, const CommandContext& model) {
    const QString type = state.choice(QStringLiteral("type"));
    if (type == kMortiseTenon) {
      return mortiseBuild(state, model);
    }
    if (type == kDogbone) {
      return dogboneBuild(state, model);
    }
    if (panelJointPicked(state, model)) {
      return panelJointBuild(type, state, model);
    }
    return woodJointBuild(type, state, model);
  };
  // A dado, rabbet or tongue and groove whose end face is a BUILD panel's,
  // into a BUILD part of another component, runs `build_panel_joint`
  // (mitcad#2604): no preview. Other members placed side by side (timber,
  // mitcad#2825) get a `wood_joint` feature in the component that holds both.
  def.modelCommandWhen = [&context](const CommandState& state) { return panelJointPicked(state, context); };

  def.load = [](const QJsonObject& feature, CommandState& state, const CommandContext& context) {
    const QString kind = feature.value(QStringLiteral("kind")).toString();
    state.setChoice(QStringLiteral("type"), kind);
    state.setItems(QStringLiteral("face"),
                   {itemOf(QJsonObject{{QStringLiteral("body"), feature.value(QStringLiteral("body"))},
                                       {QStringLiteral("face"), feature.value(QStringLiteral("face"))}},
                           context)});
    state.setItems(QStringLiteral("mortise_body"), bodiesOf({feature.value(QStringLiteral("other"))}));
    loadPartsPlacement(feature, state, context, QStringLiteral("face"), "body_occurrence",
                       QStringLiteral("mortise_body"), "other_occurrence");
    const auto load = [&](const char* input, const char* key) {
      loadValue(state, QString::fromLatin1(input), feature.value(QLatin1String(key)), feature, context);
    };
    for (const char* key : {"depth", "thickness", "offset_width", "offset_thickness", "start_offset",
                            "end_offset", "clearance"}) {
      load(key, key);
    }
    const auto in = [&](std::initializer_list<const char*> kinds) {
      for (const char* k : kinds) {
        if (kind == QLatin1String(k)) {
          return true;
        }
      }
      return false;
    };
    // The fields whose input depends on the kind.
    if (in({"pocket_hole"})) {
      load("pilot_length", "body_depth");
      load("bore_diameter", "diameter");
      load("pilot_diameter", "pilot_diameter");
      load("pocket_angle", "angle");
    } else {
      load("body_depth", "body_depth");
    }
    if (in({"dowel"})) {
      load("dowel_diameter", "diameter");
    }
    if (in({"biscuit"})) {
      load("blade_diameter", "diameter");
    }
    if (in({"half_lap"})) {
      load("lap_thickness", "thickness");
    }
    if (in({"miter_spline"})) {
      load("spline_length", "width");
    } else if (in({"dovetail_through", "dovetail_half_blind"})) {
      load("tail_width", "width");
    } else {
      load("width", "width");
    }
    if (in({"dovetail_through", "dovetail_half_blind", "dovetail_sliding"})) {
      load("dovetail_angle", "angle");
    }
    if (in({"box_joint"})) {
      loadCount(state, QStringLiteral("fingers"), feature.value(QStringLiteral("count")), feature, context);
    } else if (in({"dovetail_through", "dovetail_half_blind"})) {
      loadCount(state, QStringLiteral("tails"), feature.value(QStringLiteral("count")), feature, context);
    } else {
      loadCount(state, QStringLiteral("count"), feature.value(QStringLiteral("count")), feature, context);
    }
    state.setChecked(QStringLiteral("flip"), feature.value(QStringLiteral("flip")).toBool());
  };

  // A face the panel cannot show (a body of another component).
  def.canEdit = [&context](const QJsonObject& feature) {
    return isShowable(QJsonObject{{QStringLiteral("body"), feature.value(QStringLiteral("body"))},
                                  {QStringLiteral("face"), feature.value(QStringLiteral("face"))}},
                      context);
  };

  const auto mortiseDescribe = mortise.describe;
  const auto dogboneDescribe = dogbone.describe;
  def.describe = [mortiseDescribe, dogboneDescribe](const CommandState& state, const CommandContext& model) {
    const QString type = state.choice(QStringLiteral("type"));
    if (type == kMortiseTenon) {
      return mortiseDescribe(state, model);
    }
    if (type == kDogbone) {
      return dogboneDescribe(state, model);
    }
    return QStringLiteral("Added wood joint (%1)").arg(label(kJointTypes, type));
  };
  return def;
}

} // namespace mitcad::cmd
