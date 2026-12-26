// SPDX-License-Identifier: MIT
// Wing (mitcad#6185; reference/solid-features.md "Wing", app/COMMANDS.md
// "Wing"): Solid › Create after Pipe. A solid wing panel from a root and a
// tip airfoil, placed by a pick as the primitives are (PlaceInputs.hpp):
// the root's quarter chord lies there, its chord along the placement's x
// axis and the span along its normal. The airfoils are the shared profile
// rows (AirfoilInputs.hpp), once for the root and, for a tip of its own,
// once more; the trailing edge is one for the panel. Every value goes into
// the definition, so that each is a parameter of the wing.
#include <algorithm>
#include <cmath>
#include <optional>

#include <gp_Pnt.hxx>
#include <gp_Vec.hxx>

#include "AirfoilInputs.hpp"
#include "CommandFactories.hpp"
#include "CommandSupport.hpp"
#include "PlaceInputs.hpp"

// The panel shows a choice's labels translated in the context Choice.
[[maybe_unused]] static const char* const kWingChoices[] = {
    QT_TRANSLATE_NOOP("Choice", "Same as Root"),
    QT_TRANSLATE_NOOP("Choice", "Own Profile"),
};

namespace mitcad::cmd {
namespace {

const QString kSpan = QStringLiteral("span");
const QString kRootChord = QStringLiteral("root_chord");
const QString kTipChord = QStringLiteral("tip_chord");
const QString kSweep = QStringLiteral("sweep_angle");
const QString kDihedral = QStringLiteral("dihedral_angle");
const QString kIncidence = QStringLiteral("incidence_angle");
const QString kTwist = QStringLiteral("twist_angle");
const QString kTwistAxis = QStringLiteral("twist_axis_ratio");
const QString kTipShape = QStringLiteral("tip_shape");
const QString kAsRoot = QStringLiteral("as_root");
const QString kOwn = QStringLiteral("own");
const QString kRootPrefix = QStringLiteral("root_");
const QString kTipPrefix = QStringLiteral("tip_");
const QString kProfile = QStringLiteral("profile");
const QString kRootProfile = QStringLiteral("root_profile");
const QString kTipProfile = QStringLiteral("tip_profile");

PlacePanel wingPlace() {
  PlacePanel panel;
  panel.command = QObject::tr("Wing");
  // Which way the chord runs matters.
  panel.turns = [](const CommandState&) { return true; };
  return panel;
}

bool ownTip(const CommandState& state) { return state.choice(kTipShape) == kOwn; }

// A chord's or the span's arrow with its value box: the span from the
// root's quarter chord along the normal, a chord from its quarter chord to
// its trailing edge, three quarters of it.
enum class Size { Span, RootChord, TipChord };

std::function<std::optional<Manipulator>(const CommandState&, const CommandContext&)> handle(const PlacePanel& place,
                                                                                             Size size) {
  return [=](const CommandState& state, const CommandContext& model) -> std::optional<Manipulator> {
    const auto frame = placeFrame(state, model, place);
    if (!frame) {
      return std::nullopt;
    }
    gp_Pnt at = frame->origin;
    if (size == Size::TipChord) {
      const double span = state.value(kSpan);
      const double x = std::abs(span) * std::tan(state.value(kSweep));
      const double y = std::abs(span) * std::tan(state.value(kDihedral));
      if (!std::isfinite(span) || !std::isfinite(x) || !std::isfinite(y)) {
        return std::nullopt;
      }
      at.Translate(gp_Vec(frame->normal) * span + gp_Vec(frame->x) * x + gp_Vec(frame->y) * y);
    }
    Manipulator m = arrow(at, size == Size::Span ? frame->normal : frame->x);
    m.factor = size == Size::Span ? 1.0 : 0.75;
    m.valueBox = true;
    m.boxAtTip = true;
    // Stepped by the shorter chord (mitcad#1431).
    for (const QString& chord : {kRootChord, kTipChord}) {
      const double length = state.value(chord);
      if (std::isfinite(length) && length > 0.0 && (m.scale <= 0.0 || length < m.scale)) {
        m.scale = length;
      }
    }
    return m;
  };
}

// The rows of one airfoil into the definition's `field`.
bool addProfile(QJsonObject& def, const CommandState& state, const QString& prefix, const QString& field,
                Built& result) {
  QJsonObject rows;
  if (!addAirfoilProfile(rows, state, prefix, result)) {
    return false;
  }
  def.insert(field, rows.value(kProfile));
  return true;
}

// Whether the panel has rows for a stored airfoil.
bool showsProfile(const QJsonValue& profile) {
  const QString type = profile.toObject().value(QStringLiteral("type")).toString();
  const std::vector<AirfoilType>& types = airfoilTypes();
  return std::any_of(types.begin(), types.end(), [&type](const AirfoilType& t) { return t.id == type; });
}

} // namespace

CommandDef wingCommand(const CommandContext& context) {
  CommandDef def;
  def.id = QStringLiteral("solid.wing");
  def.name = QObject::tr("Wing");
  def.icon = QStringLiteral("wing");
  def.featureType = QStringLiteral("wing");
  def.tooltip = QObject::tr("A solid wing panel from a root and a tip airfoil");
  def.keywords = {QStringLiteral("airfoil"), QStringLiteral("aerofoil"), QStringLiteral("naca"),
                  QStringLiteral("fin"),     QStringLiteral("blade"),    QStringLiteral("aircraft")};
  const PlacePanel place = wingPlace();
  def.inputs = placeInputs(place);
  def.handlesSeenAt = [](const CommandState& state, const CommandContext& model) { return placeSeenAt(state, model); };
  const QString zero = QStringLiteral("0 deg");
  def.inputs += {
      valueInput(kSpan, QObject::tr("Span"), ValueKind::Length, QStringLiteral("200 mm"))
          .withHeading(QObject::tr("Size"))
          .withTooltip(QObject::tr("From the root to the tip, square to the root; negative: the other way"))
          .withManipulator(handle(place, Size::Span)),
      valueInput(kRootChord, QObject::tr("Root Chord"), ValueKind::Length, QStringLiteral("60 mm"))
          .withStepMinimum(0.0, true)
          .withTooltip(QObject::tr("The root's length; its quarter chord lies where the wing is placed"))
          .withManipulator(handle(place, Size::RootChord)),
      valueInput(kTipChord, QObject::tr("Tip Chord"), ValueKind::Length, QStringLiteral("40 mm"))
          .withStepMinimum(0.0, true)
          .withTooltip(QObject::tr("The tip's length from the leading to the trailing edge; a formula of the root "
                                   "chord keeps the taper"))
          .withManipulator(handle(place, Size::TipChord)),
  };
  def.inputs += airfoilTrailingEdgeInputs(QString());
  def.inputs += {
      valueInput(kSweep, QObject::tr("Sweep Angle"), ValueKind::Angle, zero)
          .withHeading(QObject::tr("Angles"))
          .withTooltip(QObject::tr("Of the line through the quarter chords; positive moves the tip towards the "
                                   "trailing edge")),
      valueInput(kDihedral, QObject::tr("Dihedral Angle"), ValueKind::Angle, zero)
          .withTooltip(QObject::tr("Of the line through the quarter chords; positive raises the tip")),
      valueInput(kIncidence, QObject::tr("Incidence Angle"), ValueKind::Angle, zero)
          .withTooltip(QObject::tr("The root's; positive raises the leading edge")),
      valueInput(kTwist, QObject::tr("Twist Angle"), ValueKind::Angle, zero)
          .withTooltip(QObject::tr("The tip's incidence less the root's; negative, the leading edge down, is "
                                   "washout")),
      valueInput(kTwistAxis, QObject::tr("Twist Axis"), ValueKind::Ratio, QStringLiteral("25 %"))
          .withStepMinimum(0.0)
          .withTooltip(QObject::tr("The point of each chord it turns about: 0\u00a0% the leading edge, 100\u00a0% the "
                                   "trailing edge")),
  };
  def.inputs += airfoilProfileInputs(kRootPrefix, QObject::tr("Root profile"), nullptr, kRootChord);
  def.inputs.append(choiceInput(kTipShape, QObject::tr("Shape"),
                                {{kAsRoot, QStringLiteral("Same as Root")}, {kOwn, QStringLiteral("Own Profile")}},
                                kAsRoot)
                        .withHeading(QObject::tr("Tip profile"))
                        .withTooltip(QObject::tr("Same as Root: the tip follows the root's profile; Own Profile: values of "
                                                 "its own")));
  def.inputs += airfoilProfileInputs(kTipPrefix, QString(), ownTip, kTipChord);
  def.inputs += operationInputs();
  def.init = [place](CommandState& state, const CommandContext& model) { initPlace(state, model, place); };

  def.build = [place](const CommandState& state, const CommandContext& model) {
    Built result;
    result.def = {{QStringLiteral("type"), QStringLiteral("wing")}};
    if (!addPlace(result.def, state, model, place, result)) {
      return result;
    }
    for (const QString& key :
         {kSpan, kRootChord, kTipChord, kSweep, kDihedral, kIncidence, kTwist, kTwistAxis}) {
      result.def.insert(key, state.expression(key));
    }
    QJsonObject made = result.def;
    if (!addProfile(made, state, kRootPrefix, kRootProfile, result) ||
        (ownTip(state) && !addProfile(made, state, kTipPrefix, kTipProfile, result)) ||
        !addAirfoilTrailingEdge(made, state, QString(), result)) {
      return result;
    }
    addOperation(made, state);
    result.def = made;
    return result;
  };

  def.load = [place](const QJsonObject& feature, CommandState& state, const CommandContext& model) {
    const QString uid = feature.value(QStringLiteral("uid")).toString();
    loadPlace(feature, state, model, place);
    for (const QString& key : {kSpan, kRootChord, kTipChord, kSweep, kDihedral, kIncidence, kTwist}) {
      loadValue(state, key, feature.value(key), feature, model);
    }
    // What a definition leaves out, as the model takes it: the root's
    // chord, no angle, the quarter chord.
    if (!feature.contains(kTipChord)) {
      const QJsonValue root = feature.value(kRootChord);
      state.setText(kTipChord, root.isString() ? root.toString() : model.valueText(root, uid));
    }
    for (const QString& key : {kSweep, kDihedral, kIncidence, kTwist}) {
      if (!feature.contains(key)) {
        state.setText(key, QStringLiteral("0 deg"));
      }
    }
    if (feature.contains(kTwistAxis)) {
      loadRatio(state, kTwistAxis, feature.value(kTwistAxis), uid, model);
    } else {
      state.setText(kTwistAxis, QStringLiteral("25 %"));
    }
    loadAirfoilProfile(state, kRootPrefix, {{kProfile, feature.value(kRootProfile)}}, uid, model);
    const bool own = feature.contains(kTipProfile);
    state.setChoice(kTipShape, own ? kOwn : kAsRoot);
    if (own) {
      loadAirfoilProfile(state, kTipPrefix, {{kProfile, feature.value(kTipProfile)}}, uid, model);
    }
    loadAirfoilTrailingEdge(state, QString(), feature, uid, model);
    loadOperation(feature, state);
  };

  // A profile the panel has no rows for keeps the wing out of it, as a
  // placement it cannot show does.
  def.canEdit = [&context](const QJsonObject& feature) {
    return placeShowable(feature, context) && showsProfile(feature.value(kRootProfile)) &&
           (!feature.contains(kTipProfile) || showsProfile(feature.value(kTipProfile)));
  };

  def.describe = [](const CommandState& state, const CommandContext&) {
    return QStringLiteral("Added wing (%1), span %2, root %3, tip %4")
        .arg(label(kOperations, state.choice(QStringLiteral("operation"))), number(state.value(kSpan)),
             airfoilProfileText(state, kRootPrefix),
             ownTip(state) ? airfoilProfileText(state, kTipPrefix) : QStringLiteral("as the root"));
  };
  return def;
}

} // namespace mitcad::cmd
