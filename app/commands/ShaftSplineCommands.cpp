// SPDX-License-Identifier: MIT
// Shaft Spline (mitcad#2646; reference/holes-machine-elements.md "Shaft splines", app/COMMANDS.md
// "Shaft Spline"): Solid › Create › Machine Elements. A spline cut into a
// shaft's cylindrical side or a bore's wall by its Standard (ISO 4156 and
// DIN 5480 involute, ISO 14 straight-sided) and size, or in a bore by Mate
// With, which takes the sizes of a shaft's spline (another component's
// through the occurrence it was picked in, mitcad#2708). Picking the face fills
// Teeth (and DIN 5480's Reference Diameter) from its diameter while they
// are still the panel's own; values left at 0 are left out, so that the
// model's defaults apply.
#include <algorithm>
#include <cmath>
#include <exception>

#include <QJsonArray>

#include "CommandFactories.hpp"
#include "CommandSupport.hpp"
#include "PlaceInputs.hpp"

namespace mitcad::cmd {
namespace {

const QString kIso4156 = QStringLiteral("iso_4156");
const QString kDin5480 = QStringLiteral("din_5480");
const QString kIso14 = QStringLiteral("iso_14");

const Choices kStandards = {{kIso4156, QStringLiteral("ISO 4156 Involute")},
                            {kDin5480, QStringLiteral("DIN 5480 Involute")},
                            {kIso14, QStringLiteral("ISO 14 Straight-Sided")}};

const Choices kAngles = {{QStringLiteral("30"), QStringLiteral("30°")},
                         {QStringLiteral("37.5"), QStringLiteral("37.5°")},
                         {QStringLiteral("45"), QStringLiteral("45°")}};

const Choices kRoots = {{QStringLiteral("flat"), QStringLiteral("Flat Root")},
                        {QStringLiteral("fillet"), QStringLiteral("Fillet Root")}};

const Choices kFits = {{QStringLiteral("h"), QStringLiteral("h: No Clearance")},
                       {QStringLiteral("f"), QStringLiteral("f: Close")},
                       {QStringLiteral("e"), QStringLiteral("e: Easy")},
                       {QStringLiteral("d"), QStringLiteral("d: Loose")}};

// ISO 14's light and medium series (core/model-leaves/src/features/shaft_spline/
// profile.rs, ISO_14): keys x minor diameter x major diameter.
Choices iso14Sizes() {
  static const char* const sizes[] = {
      "6x23x26",  "6x26x30",  "6x28x32",  "8x32x36",  "8x36x40",  "8x42x46",   "8x46x50",   "8x52x58",
      "8x56x62",  "8x62x68",  "10x72x78", "10x82x88", "10x92x98", "10x102x108", "10x112x120", "6x11x14",
      "6x13x16",  "6x16x20",  "6x18x22",  "6x21x25",  "6x23x28",  "6x26x32",   "6x28x34",   "8x32x38",
      "8x36x42",  "8x42x48",  "8x46x54",  "8x52x60",  "8x56x65",  "8x62x72",   "10x72x82",  "10x82x92",
      "10x92x102", "10x102x112", "10x112x125"};
  Choices choices;
  for (const char* size : sizes) {
    const QString id = QString::fromLatin1(size);
    QString shown = id;
    shown.replace(QLatin1Char('x'), QStringLiteral(" × "));
    choices.append({id, shown});
  }
  return choices;
}

std::function<bool(const CommandState&)> standardIn(const QStringList& standards) {
  return [standards](const CommandState& state) {
    return state.items(QStringLiteral("mate")).isEmpty() && standards.contains(state.choice(QStringLiteral("standard")));
  };
}

bool unmated(const CommandState& state) { return state.items(QStringLiteral("mate")).isEmpty(); }

// Whether the picked face is a bore's wall (the `seat_frame` query's
// answer when the face was picked).
bool inBore(const CommandState& state) {
  return state.object(QStringLiteral("face_info")).value(QStringLiteral("hole")).toBool();
}

// An edited spline's component, and the mate it was loaded with
// (mitcad#6401): `component`, `mate` and `link`; empty for a new one.
const QString kLoaded = QStringLiteral("loaded_mate");

// The link of a mate picked in another component than the spline's. An
// edited spline stays in its own component, whichever is active, and keeps
// the link it has while its mate is the one it was loaded with.
QJsonObject mateLinkOf(const CommandState& state, const CommandContext& context, const SelectionItem& mate) {
  const QJsonObject loaded = state.object(kLoaded);
  if (loaded.isEmpty()) {
    return occurrenceLinkOf(context, mate);
  }
  const QJsonObject link = loaded.value(QStringLiteral("link")).toObject();
  if (!link.isEmpty() && mate.creatingFeature() == str(loaded, "mate") && mate.occurrence == str(link, "source")) {
    return link;
  }
  return occurrenceLinkOf(context, mate, str(loaded, "component"), str(link, "target"));
}

// The teeth a face of `diameter` mm takes at the panel's module: an ISO
// 4156 shaft's major or a bore's minor diameter is m (z ± 1) at 30
// degrees (± 0.9, ± 0.8 at 37.5 and 45 degrees); DIN 5480's reference
// diameter takes the count whose profile shift is at most 0.45.
int teethFor(const CommandState& state, double diameter, bool hole) {
  const double m = state.value(QStringLiteral("module"));
  if (!(m > 0.0) || !(diameter > 0.0)) {
    return 0;
  }
  double z = 0.0;
  if (state.choice(QStringLiteral("standard")) == kDin5480) {
    const double reference = hole ? diameter + 2.0 * m : diameter;
    z = std::ceil(reference / m - 2.0 - 1e-9);
  } else {
    const QString angle = state.choice(QStringLiteral("pressure_angle"));
    const double addendum = angle == QStringLiteral("45") ? 0.8 : angle == QStringLiteral("37.5") ? 0.9 : 1.0;
    // The major diameter no larger than the shaft's, the minor one no
    // smaller than the bore's.
    z = hole ? std::ceil(diameter / m + addendum - 1e-9) : std::floor(diameter / m - addendum + 1e-9);
  }
  return static_cast<int>(std::clamp(z, 6.0, 100.0));
}

// The face's diameter and whether it is a bore; the values the panel
// filled in itself follow it.
void facePicked(const SelectionItem& item, CommandState& state, const CommandContext& context) {
  QJsonObject info;
  if (item.at) {
    info.insert(QStringLiteral("near"), QJsonArray{(*item.at)[0], (*item.at)[1], (*item.at)[2]});
  }
  QJsonObject frame;
  try {
    frame = context.queryObject({{QStringLiteral("query"), QStringLiteral("seat_frame")},
                                 {QStringLiteral("seat"), QJsonObject{{QStringLiteral("shaft"), item.reference()}}}});
  } catch (const std::exception&) {
    frame = QJsonObject();
  }
  const bool hole = frame.value(QStringLiteral("hole")).toBool();
  const double diameter = frame.value(QStringLiteral("diameter")).toDouble();
  info.insert(QStringLiteral("hole"), hole);
  const QJsonObject filled = state.object(QStringLiteral("face_info")).value(QStringLiteral("filled")).toObject();
  QJsonObject now;
  const int teeth = teethFor(state, diameter, hole);
  if (teeth > 0) {
    const QString text = QString::number(teeth);
    const QString before = filled.value(QStringLiteral("teeth")).toString(QStringLiteral("24"));
    if (state.expression(QStringLiteral("teeth")).trimmed() == before) {
      state.setText(QStringLiteral("teeth"), text);
      state.setValue(QStringLiteral("teeth"), teeth);
    }
    now.insert(QStringLiteral("teeth"), state.expression(QStringLiteral("teeth")).trimmed());
  }
  if (diameter > 0.0 && !hole) {
    const QString text = lengthText(diameter, context);
    const QString before = filled.value(QStringLiteral("reference")).toString(lengthText(25.0, context));
    if (state.expression(QStringLiteral("reference_diameter")).trimmed() == before) {
      state.setText(QStringLiteral("reference_diameter"), text);
      state.setValue(QStringLiteral("reference_diameter"), diameter);
    }
    now.insert(QStringLiteral("reference"), state.expression(QStringLiteral("reference_diameter")).trimmed());
  }
  info.insert(QStringLiteral("filled"), now);
  state.setObject(QStringLiteral("face_info"), info);
}

} // namespace

CommandDef shaftSplineCommand(const CommandContext& context) {
  CommandDef def;
  def.id = QStringLiteral("solid.shaft_spline");
  def.name = QObject::tr("Shaft Spline");
  def.icon = QStringLiteral("gear");
  def.tooltip = QObject::tr("Involute or straight-sided spline teeth on a shaft or in a bore");
  def.keywords = {QStringLiteral("spline"),   QStringLiteral("splined shaft"), QStringLiteral("hub"),
                  QStringLiteral("involute"), QStringLiteral("ISO 4156"),      QStringLiteral("DIN 5480"),
                  QStringLiteral("ISO 14"),   QStringLiteral("serration")};
  def.featureType = QStringLiteral("shaft_spline");
  const auto involute = standardIn({kIso4156, kDin5480});
  const auto iso4156 = standardIn({kIso4156});
  def.inputs = {
      selectionInput(QStringLiteral("face"), QObject::tr("Face"), SelectKind::Face, 1, 1)
          .withTooltip(QObject::tr("A shaft's cylindrical side or a bore's wall"))
          .withAccepts([](const SelectionItem& item) { return item.geometry == QStringLiteral("cylinder"); })
          .withoutMeshes()
          .withPlaces()
          .withOnPick(facePicked, false)
          .withOnPickPreselected(), // a face selected before gives the teeth too (mitcad#3168)
      selectionInput(QStringLiteral("mate"), QObject::tr("Mate With"), SelectKind::Face, 0, 1)
          .withTooltip(QObject::tr("A face of a shaft's spline, in this component or another, whose sizes the bore's spline takes"))
          .withoutMeshes()
          .withActiveAfterPreselection(), // after a face selected before (mitcad#3168)
      choiceInput(QStringLiteral("standard"), QObject::tr("Standard"), kStandards, kIso4156)
          .withTooltip(QObject::tr("Involute teeth of ISO 4156 or DIN 5480, or ISO 14's straight-sided keys"))
          .withVisible(unmated),
      // The sizes are numbers, not words: options the panel shows as they
      // are, without a translation (withChoices).
      choiceInput(QStringLiteral("size"), QObject::tr("Size"), {}, QStringLiteral("6x23x26"))
          .withChoices([](const CommandState&) { return iso14Sizes(); })
          .withTooltip(QObject::tr("The number of keys, the minor and the major diameter, light or medium series"))
          .withVisible(standardIn({kIso14})),
      valueInput(QStringLiteral("reference_diameter"), QObject::tr("Reference Diameter"), ValueKind::Length,
                 QStringLiteral("25 mm"))
          .withStepMinimum(0.0, true)
          .withTooltip(QObject::tr("The first number of the DIN 5480 size; a shaft's face fills it in"))
          .withVisible(standardIn({kDin5480})),
      valueInput(QStringLiteral("module"), QObject::tr("Module"), ValueKind::Length, QStringLiteral("1.25 mm"))
          .withStepMinimum(0.0, true)
          .withTooltip(QObject::tr("The tooth size: the pitch is pi times it"))
          .withVisible(involute),
      valueInput(QStringLiteral("teeth"), QObject::tr("Teeth"), ValueKind::Unitless, QStringLiteral("24"))
          .withStepMinimum(6)
          .withTooltip(QObject::tr("The number of teeth, 6 to 100; picking the face fills it in from its diameter"))
          .withVisible(involute),
      choiceInput(QStringLiteral("pressure_angle"), QObject::tr("Pressure Angle"), kAngles, QStringLiteral("30"))
          .withTooltip(QObject::tr("The flanks' angle; only 30° offers a choice of root"))
          .withVisible(iso4156),
      choiceInput(QStringLiteral("root"), QObject::tr("Root"), kRoots, QStringLiteral("flat"))
          .withTooltip(QObject::tr("The shape of the spaces' bottom: flat or rounded"))
          .withVisible([iso4156](const CommandState& state) {
            return iso4156(state) && state.choice(QStringLiteral("pressure_angle")) == QStringLiteral("30");
          }),
      choiceInput(QStringLiteral("fit"), QObject::tr("Fit"), kFits, QStringLiteral("h"))
          .withTooltip(QObject::tr("The shaft's teeth thinner than the bore's spaces"))
          .withVisible([](const CommandState& state) { return unmated(state) && !inBore(state); }),
      valueInput(QStringLiteral("length"), QObject::tr("Length"), ValueKind::Length, QStringLiteral("0 mm"))
          .withStepMinimum(0.0)
          .withTooltip(QObject::tr("Along the face; 0: the rest of the face")),
      valueInput(QStringLiteral("offset"), QObject::tr("Offset"), ValueKind::Length, QStringLiteral("0 mm"))
          .withStepMinimum(0.0)
          .withTooltip(QObject::tr("From the end of the face nearer the pick")),
      valueInput(QStringLiteral("run_out"), QObject::tr("Run-Out"), ValueKind::Length, QStringLiteral("0 mm"))
          .withStepMinimum(0.0)
          .withTooltip(QObject::tr("Past the length, where the spaces run out")),
      checkInput(QStringLiteral("flip"), QObject::tr("Flip"), false)
          .withTooltip(QObject::tr("Start from the face's other end")),
      valueInput(QStringLiteral("angle"), QObject::tr("Angle"), ValueKind::Angle, QStringLiteral("0 deg"))
          .withTooltip(QObject::tr("Turns the first tooth about the axis"))
          .withVisible(unmated),
  };
  def.enabled = [&context] { return hasBodies(context); };

  def.build = [](const CommandState& state, const CommandContext& context) {
    const SelectionItem& face = state.items(QStringLiteral("face")).first();
    const QJsonObject ref = face.reference().toObject();
    QJsonObject d{{QStringLiteral("type"), QStringLiteral("shaft_spline")},
                  {QStringLiteral("body"), ref.value(QStringLiteral("body"))},
                  {QStringLiteral("face"), ref.value(QStringLiteral("face"))}};
    const QJsonObject info = state.object(QStringLiteral("face_info"));
    if (info.contains(QStringLiteral("near"))) {
      d.insert(QStringLiteral("near"), info.value(QStringLiteral("near")));
    }
    if (state.checked(QStringLiteral("flip"))) {
      d.insert(QStringLiteral("flip"), true);
    }
    const auto value = [&](const char* key) {
      d.insert(QString::fromLatin1(key), state.expression(QString::fromLatin1(key)));
    };
    for (const char* key : {"length", "offset", "run_out"}) {
      if (nonZero(state, QString::fromLatin1(key))) {
        value(key);
      }
    }
    const Selection& mate = state.items(QStringLiteral("mate"));
    if (!mate.isEmpty()) {
      const QString uid = mate.first().creatingFeature();
      if (uid.isEmpty()) {
        return Built::failure(QObject::tr("Pick a face of the shaft's spline."), QStringLiteral("mate"));
      }
      d.insert(QStringLiteral("mate"), uid);
      // Another component's spline, picked in its occurrence (mitcad#2708).
      const QJsonObject link = mateLinkOf(state, context, mate.first());
      if (!link.isEmpty()) {
        d.insert(QStringLiteral("mate_link"), link);
      }
      return Built::of(d);
    }
    const QString standard = state.choice(QStringLiteral("standard"));
    d.insert(QStringLiteral("standard"), standard);
    if (standard == kIso14) {
      d.insert(QStringLiteral("size"), state.choice(QStringLiteral("size")));
    } else {
      if (standard == kDin5480) {
        value("reference_diameter");
      }
      value("module");
      value("teeth");
      if (standard == kIso4156) {
        const QString angle = state.choice(QStringLiteral("pressure_angle"));
        if (angle != QStringLiteral("30")) {
          d.insert(QStringLiteral("pressure_angle"), angle + QStringLiteral(" deg"));
        } else if (state.choice(QStringLiteral("root")) == QStringLiteral("fillet")) {
          d.insert(QStringLiteral("root"), QStringLiteral("fillet"));
        }
      }
    }
    if (!inBore(state) && state.choice(QStringLiteral("fit")) != QStringLiteral("h")) {
      d.insert(QStringLiteral("fit"), state.choice(QStringLiteral("fit")));
    }
    if (nonZero(state, QStringLiteral("angle"))) {
      value("angle");
    }
    return Built::of(d);
  };

  def.load = [](const QJsonObject& feature, CommandState& state, const CommandContext& context) {
    const QJsonObject ref{{QStringLiteral("body"), feature.value(QStringLiteral("body"))},
                          {QStringLiteral("face"), feature.value(QStringLiteral("face"))}};
    state.setItems(QStringLiteral("face"), {itemOf(ref, context)});
    QJsonObject info;
    if (feature.contains(QStringLiteral("near"))) {
      info.insert(QStringLiteral("near"), feature.value(QStringLiteral("near")));
    }
    try {
      const QJsonObject frame =
          context.queryObject({{QStringLiteral("query"), QStringLiteral("seat_frame")},
                               {QStringLiteral("seat"), QJsonObject{{QStringLiteral("shaft"), ref}}}});
      info.insert(QStringLiteral("hole"), frame.value(QStringLiteral("hole")).toBool());
    } catch (const std::exception&) {
      info.insert(QStringLiteral("hole"), feature.contains(QStringLiteral("mate")));
    }
    state.setObject(QStringLiteral("face_info"), info);
    state.setChecked(QStringLiteral("flip"), feature.value(QStringLiteral("flip")).toBool());
    for (const char* key : {"length", "offset", "run_out", "module", "reference_diameter", "angle"}) {
      loadValue(state, QString::fromLatin1(key), feature.value(QLatin1String(key)), feature, context);
    }
    loadCount(state, QStringLiteral("teeth"), feature.value(QStringLiteral("teeth")), feature, context);
    const QString mate = feature.value(QStringLiteral("mate")).toString();
    const QJsonObject link = feature.value(QStringLiteral("mate_link")).toObject();
    QString component = QStringLiteral("C0");
    try {
      component = context.queryObject({{QStringLiteral("query"), QStringLiteral("feature")},
                                       {QStringLiteral("uid"), feature.value(QStringLiteral("uid"))}})
                      .value(QStringLiteral("component"))
                      .toString(component);
    } catch (const std::exception&) {
      // The root then.
    }
    state.setObject(kLoaded, {{QStringLiteral("component"), component},
                              {QStringLiteral("mate"), mate},
                              {QStringLiteral("link"), link}});
    if (!mate.isEmpty()) {
      // Any face of the mate stands for it: its first tooth's tip, on the
      // body the mate's definition names.
      QJsonValue body;
      try {
        body = context.queryObject({{QStringLiteral("query"), QStringLiteral("feature")}, {QStringLiteral("uid"), mate}})
                   .value(QStringLiteral("def"))
                   .toObject()
                   .value(QStringLiteral("body"));
      } catch (const std::exception&) {
        body = QJsonValue();
      }
      SelectionItem item =
          itemOf(QJsonObject{{QStringLiteral("body"), body}, {QStringLiteral("face"), mate + QStringLiteral(":tip(1)")}},
                 context);
      // In the occurrence its link names when it is another component's.
      if (link.contains(QStringLiteral("source"))) {
        item.occurrence = link.value(QStringLiteral("source")).toString();
      }
      if (item.isValid()) {
        state.setItems(QStringLiteral("mate"), {item});
      }
      return;
    }
    state.setChoice(QStringLiteral("standard"), feature.value(QStringLiteral("standard")).toString(kIso4156));
    if (feature.contains(QStringLiteral("size"))) {
      state.setChoice(QStringLiteral("size"), feature.value(QStringLiteral("size")).toString());
    }
    const QJsonValue pressure = feature.value(QStringLiteral("pressure_angle"));
    if (!pressure.isUndefined() && !pressure.isNull()) {
      // The panel's choices: 30, 37.5 or 45 degrees.
      const double degrees = evaluatedSlot(pressure, feature.value(QStringLiteral("uid")).toString(),
                                           QStringLiteral("angle"), context) *
                             180.0 / 3.14159265358979323846;
      state.setChoice(QStringLiteral("pressure_angle"), std::abs(degrees - 45.0) < 1e-6     ? QStringLiteral("45")
                                                        : std::abs(degrees - 37.5) < 1e-6 ? QStringLiteral("37.5")
                                                                                           : QStringLiteral("30"));
    }
    state.setChoice(QStringLiteral("root"), feature.value(QStringLiteral("root")).toString(QStringLiteral("flat")));
    state.setChoice(QStringLiteral("fit"), feature.value(QStringLiteral("fit")).toString(QStringLiteral("h")));
  };

  def.canEdit = [&context](const QJsonObject& feature) {
    return isShowable(QJsonObject{{QStringLiteral("body"), feature.value(QStringLiteral("body"))},
                                  {QStringLiteral("face"), feature.value(QStringLiteral("face"))}},
                      context);
  };

  def.describe = [](const CommandState& state, const CommandContext&) {
    if (!state.items(QStringLiteral("mate")).isEmpty()) {
      return QStringLiteral("Added shaft spline mating its shaft's spline");
    }
    return QStringLiteral("Added shaft spline (%1)").arg(label(kStandards, state.choice(QStringLiteral("standard"))));
  };
  return def;
}

} // namespace mitcad::cmd
