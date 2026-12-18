// SPDX-License-Identifier: MIT
// Envelope (mitcad#1276; reference/solid-features.md, "envelope"): a light outer skin of a
// component, an occurrence or bodies, in the SOLID tab's CREATE menu after
// Mirror. Its source is what Source holds: nothing (the active component's
// bodies with the components placed in it), one component picked in the
// browser (the occurrence that places it) or bodies of one occurrence; its
// detail size automatic (1 % of the source's diagonal, at least 5 mm) or
// given. Shape Box (mitcad#5019) makes the smallest box holding the
// source instead: square to the component's axes or to a picked plane,
// planar face or coordinate system (Orientation), grown by Offset or by
// six per-side offsets, its sizes rounded up to a multiple of Round To.

#include <array>
#include <exception>
#include <optional>

#include "CommandFactories.hpp"
#include "CommandSupport.hpp"

// The labels of this file's fixed choices for the catalogues: the panel
// looks them up in the context Choice (mitcad#2737).
[[maybe_unused]] static const char* const kEnvelopeCommandsChoiceNames[] = {
    QT_TRANSLATE_NOOP("Choice", "Wrap"),
    QT_TRANSLATE_NOOP("Choice", "Box"),
};

namespace mitcad::cmd {
namespace {

const QString kSource = QStringLiteral("source");
const QString kAutomatic = QStringLiteral("automatic");
const QString kDetail = QStringLiteral("detail");
const QString kShape = QStringLiteral("shape");
const QString kWrap = QStringLiteral("wrap");
const QString kBox = QStringLiteral("box");
const QString kOrientation = QStringLiteral("orientation");
const QString kOffset = QStringLiteral("offset");
const QString kPerSide = QStringLiteral("per_side");
const QString kRound = QStringLiteral("round");

// The per-side offsets: the definition's field (also the input's id).
const std::array<QString, 6> kSides = {QStringLiteral("offset_x_min"), QStringLiteral("offset_x_max"),
                                       QStringLiteral("offset_y_min"), QStringLiteral("offset_y_max"),
                                       QStringLiteral("offset_z_min"), QStringLiteral("offset_z_max")};

bool boxShape(const CommandState& state) { return state.choice(kShape) == kBox; }
bool perSide(const CommandState& state) { return boxShape(state) && state.checked(kPerSide); }

QString activeOf(const CommandContext& context) {
  try {
    return componentsOf(context).value(QStringLiteral("active")).toString(QStringLiteral("C0"));
  } catch (const std::exception&) {
    return QStringLiteral("C0");
  }
}

// Where the active component is seen: the first occurrence path to it,
// empty for the root.
QString activePath(const CommandContext& context) {
  const QString active = activeOf(context);
  QString path;
  if (active != QStringLiteral("C0")) {
    eachOccurrence(context, [&active, &path](const QJsonObject& node, const QString& at) {
      if (path.isEmpty() && str(node, "component") == active) {
        path = at;
      }
    });
  }
  return path;
}

// A pick's occurrence path (from the root) from the active component, the
// feature's: the part after the occurrences that lead to it; nullopt when
// the pick is not in the active component.
std::optional<QString> fromActive(const QString& path, const CommandContext& context) {
  const QString active = activeOf(context);
  if (active == QStringLiteral("C0")) {
    return path;
  }
  const QStringList steps = path.split(QLatin1Char('/'), Qt::SkipEmptyParts);
  for (qsizetype i = 1; i <= steps.size(); ++i) {
    if (occurrenceComponent(steps.mid(0, i).join(QLatin1Char('/')), context) == active) {
      return steps.mid(i).join(QLatin1Char('/'));
    }
  }
  return std::nullopt;
}

bool automatic(const CommandState& state) { return state.checked(kAutomatic); }

} // namespace

CommandDef envelopeCommand(const CommandContext& context) {
  CommandDef def;
  def.id = QStringLiteral("solid.envelope");
  def.name = QObject::tr("Envelope");
  def.icon = QStringLiteral("envelope");
  def.tooltip = QObject::tr("Wraps a component, an occurrence or bodies in one light body of flat faces");
  def.keywords = {QStringLiteral("wrap"), QStringLiteral("skin"), QStringLiteral("placeholder"),
                  QStringLiteral("simplify"), QStringLiteral("layout"), QStringLiteral("hull")};
  def.featureType = QStringLiteral("envelope");
  def.inputs = {
      selectionInput(kSource, QObject::tr("Source"), SelectKind::Component | SelectKind::Body, 0, 0)
          .withTooltip(QObject::tr("A component or bodies of one occurrence; none: the active component and "
                                   "the components placed in it")),
      choiceInput(kShape, QObject::tr("Shape"), {{kWrap, QStringLiteral("Wrap")}, {kBox, QStringLiteral("Box")}},
                  kWrap)
          .withTooltip(QObject::tr("A skin of flat faces around the source, or the smallest box holding it")),
      checkInput(kAutomatic, QObject::tr("Automatic Detail Size"), true)
          .withTooltip(QObject::tr("1 % of the source's diagonal, at least 5 mm"))
          .withVisible([](const CommandState& state) { return !boxShape(state); }),
      valueInput(kDetail, QObject::tr("Detail Size"), ValueKind::Length, QStringLiteral("20 mm"))
          .withTooltip(QObject::tr("Gaps and holes narrower than this are closed over; wider openings stay open"))
          .withVisible([](const CommandState& state) { return !boxShape(state) && !automatic(state); }),
      selectionInput(kOrientation, QObject::tr("Orientation"), SelectKind::Plane | SelectKind::Face, 0, 1)
          .withAccepts([](const SelectionItem& item) { return isPlanar(item); })
          .withTooltip(QObject::tr("The plane, flat face or coordinate system the box is square to; none: the "
                                   "component's axes"))
          .withVisible(boxShape),
      valueInput(kOffset, QObject::tr("Offset"), ValueKind::Length, QStringLiteral("0 mm"))
          .withTooltip(QObject::tr("How far the box stands off the source on every side"))
          .withVisible([](const CommandState& state) { return boxShape(state) && !perSide(state); }),
      checkInput(kPerSide, QObject::tr("Offset per Side"), false)
          .withTooltip(QObject::tr("A different offset on each of the box's six sides"))
          .withVisible(boxShape),
      valueInput(kSides[0], QObject::tr("Low X Offset"), ValueKind::Length, QStringLiteral("0 mm"))
          .withTooltip(QObject::tr("How far the box's side at the lowest X of its frame stands off the source"))
          .withVisible(perSide),
      valueInput(kSides[1], QObject::tr("High X Offset"), ValueKind::Length, QStringLiteral("0 mm"))
          .withTooltip(QObject::tr("How far the box's side at the highest X of its frame stands off the source"))
          .withVisible(perSide),
      valueInput(kSides[2], QObject::tr("Low Y Offset"), ValueKind::Length, QStringLiteral("0 mm"))
          .withTooltip(QObject::tr("How far the box's side at the lowest Y of its frame stands off the source"))
          .withVisible(perSide),
      valueInput(kSides[3], QObject::tr("High Y Offset"), ValueKind::Length, QStringLiteral("0 mm"))
          .withTooltip(QObject::tr("How far the box's side at the highest Y of its frame stands off the source"))
          .withVisible(perSide),
      valueInput(kSides[4], QObject::tr("Low Z Offset"), ValueKind::Length, QStringLiteral("0 mm"))
          .withTooltip(QObject::tr("How far the box's side at the lowest Z of its frame stands off the source"))
          .withVisible(perSide),
      valueInput(kSides[5], QObject::tr("High Z Offset"), ValueKind::Length, QStringLiteral("0 mm"))
          .withTooltip(QObject::tr("How far the box's side at the highest Z of its frame stands off the source"))
          .withVisible(perSide),
      valueInput(kRound, QObject::tr("Round To"), ValueKind::Length, QStringLiteral("0 mm"))
          .withTooltip(QObject::tr("Each size rounded up to a multiple of this, evenly on both sides; 0 mm: as it is"))
          .withVisible(boxShape),
  };
  def.enabled = [&context] { return hasBodies(context); };

  def.build = [](const CommandState& state, const CommandContext& context) {
    const Selection& items = state.items(kSource);
    QString path;
    bool component = false;
    QJsonArray bodies;
    for (const SelectionItem& item : items) {
      const bool other = (component || !bodies.isEmpty()) && item.occurrence != path;
      if (item.kind == SelectKind::Component) {
        if (component || !bodies.isEmpty()) {
          return Built::failure(QObject::tr("Pick one component, or bodies of one occurrence."), kSource);
        }
        component = true;
      } else {
        if (component || other) {
          return Built::failure(QObject::tr("Pick one component, or bodies of one occurrence."), kSource);
        }
        bodies.append(item.owner);
      }
      path = item.occurrence;
    }
    const std::optional<QString> relative = fromActive(path, context);
    if (!relative) {
      return Built::failure(QObject::tr("Pick a component or bodies placed in the active component."), kSource);
    }
    QJsonObject feature{{QStringLiteral("type"), QStringLiteral("envelope")}};
    if (!relative->isEmpty()) {
      feature.insert(QStringLiteral("occurrence"), *relative);
    }
    if (!bodies.isEmpty()) {
      feature.insert(QStringLiteral("bodies"), bodies);
    }
    if (boxShape(state)) {
      feature.insert(kShape, kBox);
      const Selection& orientation = state.items(kOrientation);
      if (!orientation.isEmpty()) {
        feature.insert(kOrientation, orientation.first().reference());
      }
      if (perSide(state)) {
        for (const QString& side : kSides) {
          feature.insert(side, state.expression(side));
        }
      } else {
        feature.insert(kOffset, state.expression(kOffset));
      }
      if (nonZero(state, kRound)) {
        feature.insert(kRound, state.expression(kRound));
      }
    } else if (!automatic(state)) {
      feature.insert(kDetail, state.expression(kDetail));
    }
    return Built::of(feature);
  };

  def.load = [](const QJsonObject& feature, CommandState& state, const CommandContext& context) {
    const QString prefix = activePath(context);
    const QString own = str(feature, "occurrence");
    const QString path = prefix.isEmpty() ? own : own.isEmpty() ? prefix : prefix + QLatin1Char('/') + own;
    Selection items;
    for (const QJsonValue& body : feature.value(QStringLiteral("bodies")).toArray()) {
      SelectionItem item{SelectKind::Body, body.toString(), QString(), QString()};
      item.occurrence = path;
      items.append(item);
    }
    if (items.isEmpty() && !own.isEmpty()) {
      SelectionItem item{SelectKind::Component, occurrenceComponent(path, context), QString(), QString()};
      item.occurrence = path;
      items.append(item);
    }
    state.setItems(kSource, items);
    const QJsonValue detail = feature.value(kDetail);
    state.setChecked(kAutomatic, detail.isUndefined() || detail.isNull());
    if (!detail.isUndefined() && !detail.isNull()) {
      loadValue(state, kDetail, detail, feature, context);
    }
    // A box: its orientation, its offsets (per side when it has any: a
    // side without its own takes the uniform offset) and its rounding.
    const bool box = str(feature, "shape") == kBox;
    state.setChoice(kShape, box ? kBox : kWrap);
    if (!box) {
      return;
    }
    const QJsonValue orientation = feature.value(kOrientation);
    state.setItems(kOrientation, orientation.isUndefined() || orientation.isNull()
                                     ? Selection{}
                                     : Selection{itemOf(orientation, context)});
    const QJsonValue offset = feature.value(kOffset);
    loadValue(state, kOffset, offset, feature, context);
    bool sided = false;
    for (const QString& side : kSides) {
      const QJsonValue own = feature.value(side);
      if (!own.isUndefined() && !own.isNull()) {
        sided = true;
        loadValue(state, side, own, feature, context);
      } else if (!offset.isUndefined() && !offset.isNull()) {
        // The uniform offset's value only: the side keeps no parameter of
        // its own until it is given one.
        state.setText(side, context.valueText(offset, str(feature, "uid")));
      }
    }
    state.setChecked(kPerSide, sided);
    loadValue(state, kRound, feature.value(kRound), feature, context);
  };

  def.describe = [](const CommandState& state, const CommandContext&) {
    const Selection& items = state.items(kSource);
    const QString source = items.isEmpty() ? QStringLiteral("the active component")
                                           : QStringLiteral("%1 in %2")
                                                 .arg(summarize(items),
                                                      items.first().occurrence.isEmpty()
                                                          ? QStringLiteral("the active component")
                                                          : items.first().occurrence);
    if (boxShape(state)) {
      const QString orientation = state.items(kOrientation).isEmpty()
                                      ? QStringLiteral("the component's axes")
                                      : summarize(state.items(kOrientation));
      const QString offset = perSide(state) ? QStringLiteral("per side")
                                            : QStringLiteral("%1 mm").arg(number(state.value(kOffset)));
      return QStringLiteral("Added box envelope of %1 square to %2, offset %3, rounded to %4 mm")
          .arg(source, orientation, offset, number(state.value(kRound)));
    }
    return QStringLiteral("Added envelope of %1, detail size %2")
        .arg(source, automatic(state) ? QStringLiteral("automatic")
                                      : QStringLiteral("%1 mm").arg(number(state.value(kDetail))));
  };
  return def;
}

} // namespace mitcad::cmd
