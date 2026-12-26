// SPDX-License-Identifier: MIT
// Shaft Groove (mitcad#6397; reference/holes-machine-elements.md "Shaft
// grooves", app/COMMANDS.md "Shaft Groove"): Solid › Create › Machine
// Elements. A retaining ring's groove (DIN 471, DIN 472, DIN 6799), a key's
// keyway (DIN 6885-1, ASME B17.1) or a groove of typed sizes, cut into a
// shaft's cylindrical side or a bore's wall. Picking the face asks the
// model for the standards and sizes that apply to its diameter
// (`shaft_groove_sizes`); Size stays By Diameter until one is chosen, and a
// value field left empty follows the table, which it shows as Auto.
#include <algorithm>
#include <cmath>
#include <exception>

#include <QCoreApplication>
#include <QJsonArray>

#include "CommandFactories.hpp"
#include "CommandSupport.hpp"
#include "PlaceInputs.hpp"

namespace mitcad::cmd {
namespace {

const QString kRing = QStringLiteral("retaining_ring");
const QString kKeyway = QStringLiteral("keyway");
const QString kCustomRing = QStringLiteral("custom");

// Size and Length left to the model.
const QString kAuto = QStringLiteral("auto");
// A typed Length.
const QString kTyped = QStringLiteral("typed");

// What the picked face says ({near, diameter, hole, length, standards}: the
// `shaft_groove_sizes` query's answer and where it was picked).
const QString kFace = QStringLiteral("face_info");
// The size an edited groove has ({id, text}): the option it is and how it
// is written, so that a size given by a parameter stays that parameter's.
const QString kLoadedSize = QStringLiteral("loaded_size");
// An edited groove's component and the mate it was loaded with
// ({component, mate, link}); empty for a new one.
const QString kLoaded = QStringLiteral("loaded_groove");

const Choices kKinds = {{kRing, QStringLiteral("Retaining Ring")},
                        {kKeyway, QStringLiteral("Keyway")},
                        {kCustomRing, QStringLiteral("Custom Ring Groove")}};

const Choices kSides = {{QStringLiteral("near_side"), QStringLiteral("Near Side")},
                        {QStringLiteral("far_side"), QStringLiteral("Far Side")}};

const Choices kEnds = {{QStringLiteral("round"), QStringLiteral("Round")},
                       {QStringLiteral("square"), QStringLiteral("Square")}};

const Choices kFits = {{QStringLiteral("normal"), QStringLiteral("Normal (N9 / JS9)")},
                       {QStringLiteral("tight"), QStringLiteral("Tight (P9)")},
                       {QStringLiteral("free"), QStringLiteral("Free (H9 / D10)")}};

QString kindOf(const CommandState& state) { return state.choice(QStringLiteral("kind")); }

bool isKeyway(const CommandState& state) { return kindOf(state) == kKeyway; }

bool isCustom(const CommandState& state) { return kindOf(state) == kCustomRing; }

bool inBore(const CommandState& state) {
  return state.object(kFace).value(QStringLiteral("hole")).toBool();
}

// A hub's keyway with a shaft's one to mate.
bool isMated(const CommandState& state) {
  return isKeyway(state) && inBore(state) && !state.items(QStringLiteral("mate")).isEmpty();
}

// A size or a length as an option's id.
QString idOf(double value) { return QString::number(value, 'g', 10); }

// The standards of the panel's Type for the picked face, as the query
// answers them; none before a pick.
QVector<QJsonObject> standardsOf(const CommandState& state) {
  QVector<QJsonObject> standards;
  for (const QJsonValue& value : state.object(kFace).value(QStringLiteral("standards")).toArray()) {
    const QJsonObject standard = value.toObject();
    if (standard.value(QStringLiteral("kind")).toString() == kindOf(state)) {
      standards.append(standard);
    }
  }
  return standards;
}

// The names of standards, numbers and not words: shown as they are.
Choices standardChoices(const CommandState& state) {
  Choices choices;
  for (const QJsonObject& standard : standardsOf(state)) {
    choices.append({standard.value(QStringLiteral("standard")).toString(), standard.value(QStringLiteral("name")).toString()});
  }
  if (!choices.isEmpty()) {
    return choices;
  }
  // Before a face is picked: those of a shaft.
  if (isKeyway(state)) {
    return {{QStringLiteral("din_6885_1"), QStringLiteral("DIN 6885-1")},
            {QStringLiteral("asme_b17_1"), QStringLiteral("ASME B17.1")}};
  }
  return {{QStringLiteral("din_471"), QStringLiteral("DIN 471")},
          {QStringLiteral("din_6799"), QStringLiteral("DIN 6799")}};
}

QJsonObject standardNow(const CommandState& state) {
  for (const QJsonObject& standard : standardsOf(state)) {
    if (standard.value(QStringLiteral("standard")).toString() == state.choice(QStringLiteral("standard"))) {
      return standard;
    }
  }
  return {};
}

// The table's row of `id`, or of By Diameter; empty when there is none.
QJsonObject rowOf(const QJsonObject& standard, const QString& id) {
  const QJsonValue found = standard.value(QStringLiteral("by_diameter"));
  const QString wanted = id == kAuto ? (found.isDouble() ? idOf(found.toDouble()) : QString()) : id;
  for (const QJsonValue& value : standard.value(QStringLiteral("sizes")).toArray()) {
    const QJsonObject row = value.toObject();
    if (idOf(row.value(QStringLiteral("size")).toDouble()) == wanted) {
      return row;
    }
  }
  return {};
}

QJsonObject rowNow(const CommandState& state) {
  return isCustom(state) ? QJsonObject() : rowOf(standardNow(state), state.choice(QStringLiteral("size")));
}

Choices sizeChoices(const CommandState& state) {
  const QJsonObject standard = standardNow(state);
  const QString found = rowOf(standard, kAuto).value(QStringLiteral("label")).toString();
  Choices choices{{kAuto, found.isEmpty() ? QCoreApplication::translate("Choice", "By Diameter")
                                          : QCoreApplication::translate("Choice", "By Diameter (%1)").arg(found)}};
  for (const QJsonValue& value : standard.value(QStringLiteral("sizes")).toArray()) {
    const QJsonObject row = value.toObject();
    choices.append({idOf(row.value(QStringLiteral("size")).toDouble()), row.value(QStringLiteral("label")).toString()});
  }
  return choices;
}

// The face's length from the keyway's start.
double roomOf(const CommandState& state) {
  const double offset = state.value(QStringLiteral("offset"));
  return state.object(kFace).value(QStringLiteral("length")).toDouble() - (std::isfinite(offset) ? offset : 0.0);
}

// A keyway's Length: in a bore the whole face, on a shaft the longest
// standard key that fits or one of the standard's lengths; or a typed one.
Choices lengthChoices(const CommandState& state) {
  Choices choices;
  if (inBore(state)) {
    choices.append({kAuto, QCoreApplication::translate("Choice", "Whole Face")});
  } else {
    QString longest;
    Choices lengths;
    const double room = roomOf(state);
    for (const QJsonValue& value : rowNow(state).value(QStringLiteral("lengths")).toArray()) {
      const QString id = idOf(value.toDouble());
      if (value.toDouble() <= room + 1e-6) {
        longest = id;
      }
      lengths.append({id, id});
    }
    choices.append({kAuto, longest.isEmpty()
                               ? QCoreApplication::translate("Choice", "Rest of the Face")
                               : QCoreApplication::translate("Choice", "Longest Key That Fits (%1)").arg(longest)});
    choices += lengths;
  }
  choices.append({kTyped, QCoreApplication::translate("Choice", "Custom")});
  return choices;
}

// Keeps an option that is still offered, else takes the first.
void settle(CommandState& state, const QString& id, const Choices& offered) {
  const QString now = state.choice(id);
  const bool listed = std::any_of(offered.cbegin(), offered.cend(), [&now](const auto& option) { return option.first == now; });
  if (!listed && !offered.isEmpty()) {
    state.setChoice(id, offered.first().first);
  }
}

// Standard, Size and Length hold options that the face, the Type and each
// other offer.
void settleChoices(CommandState& state, const CommandContext& /*context*/) {
  if (isCustom(state)) {
    return;
  }
  settle(state, QStringLiteral("standard"), standardChoices(state));
  settle(state, QStringLiteral("size"), sizeChoices(state));
  if (isKeyway(state)) {
    settle(state, QStringLiteral("key_length"), lengthChoices(state));
  }
}

// What the model says of a face: its diameter, whether it is a bore, its
// length and the standards' sizes; empty when it is no round face. The face
// is the edited groove's component's, whichever is active, else the active
// component's.
QJsonObject faceInfo(const QJsonValue& face, const CommandState& state, const CommandContext& context) {
  QJsonObject request{{QStringLiteral("query"), QStringLiteral("shaft_groove_sizes")}, {QStringLiteral("face"), face}};
  const QJsonObject loaded = state.object(kLoaded);
  if (!loaded.isEmpty()) {
    request.insert(QStringLiteral("component"), loaded.value(QStringLiteral("component")));
  }
  try {
    return context.queryObject(request);
  } catch (const std::exception&) {
    return {};
  }
}

// The link of a mate in another component than the groove's. An edited
// groove stays in its own component, whichever is active, and keeps the link
// it has while its mate is the one it was loaded with (as Shaft Spline,
// mitcad#6401).
QJsonObject mateLinkOf(const CommandState& state, const CommandContext& context, const SelectionItem& mate) {
  const QJsonObject loaded = state.object(kLoaded);
  if (loaded.isEmpty()) {
    return occurrenceLinkOf(context, mate);
  }
  const QJsonObject link = loaded.value(QStringLiteral("link")).toObject();
  if (!link.isEmpty() && mate.creatingFeature() == loaded.value(QStringLiteral("mate")).toString() &&
      mate.occurrence == link.value(QStringLiteral("source")).toString()) {
    return link;
  }
  return occurrenceLinkOf(context, mate, loaded.value(QStringLiteral("component")).toString(),
                          link.value(QStringLiteral("target")).toString());
}

void facePicked(const SelectionItem& item, CommandState& state, const CommandContext& context) {
  const QJsonObject ref = item.reference().toObject();
  QJsonObject info = faceInfo(QJsonObject{{QStringLiteral("body"), ref.value(QStringLiteral("body"))},
                                          {QStringLiteral("face"), ref.value(QStringLiteral("face"))}},
                              state, context);
  if (item.at) {
    info.insert(QStringLiteral("near"), QJsonArray{(*item.at)[0], (*item.at)[1], (*item.at)[2]});
  }
  // A custom groove's bottom 2 mm off the face, while the panel's own.
  const double diameter = info.value(QStringLiteral("diameter")).toDouble();
  const QString key = QStringLiteral("custom_diameter");
  const QString before = state.object(kFace).value(QStringLiteral("filled")).toString(lengthText(20.0, context));
  if (diameter > 0.0 && state.expression(key).trimmed() == before) {
    const double bottom = info.value(QStringLiteral("hole")).toBool() ? diameter + 2.0
                          : diameter > 4.0                            ? diameter - 2.0
                                                                      : diameter / 2.0;
    state.setText(key, lengthText(bottom, context));
    state.setExpression(key, lengthText(bottom, context));
    state.setValue(key, bottom);
  }
  info.insert(QStringLiteral("filled"), state.expression(key).trimmed());
  state.setObject(kFace, info);
  settleChoices(state, context);
}

// What an empty field takes from the table.
std::function<QString(const CommandState&, const CommandContext&)> fromTable(const QString& key) {
  return [key](const CommandState& state, const CommandContext& context) {
    const QJsonValue value = rowNow(state).value(key);
    return value.isDouble() ? lengthText(value.toDouble(), context) : QString();
  };
}

// An empty Offset: 0 for a keyway and a custom groove, else the standard's
// smallest margin, to the far side with the groove's width.
QString autoOffset(const CommandState& state, const CommandContext& context) {
  const bool far = state.choice(QStringLiteral("offset_to")) == QStringLiteral("far_side");
  if (isKeyway(state)) {
    return lengthText(0.0, context);
  }
  if (isCustom(state)) {
    const double width = state.value(QStringLiteral("custom_width"));
    return lengthText(far && std::isfinite(width) ? width : 0.0, context);
  }
  const QJsonObject row = rowNow(state);
  if (row.isEmpty()) {
    return QString();
  }
  const bool typed = !state.text(QStringLiteral("width")).trimmed().isEmpty();
  const double width = typed ? state.value(QStringLiteral("width")) : row.value(QStringLiteral("width")).toDouble();
  const double margin = row.value(QStringLiteral("margin")).toDouble();
  return std::isfinite(width) ? lengthText(far ? margin + width : margin, context) : QString();
}

bool isGiven(const CommandState& state, const QString& key) { return !state.text(key).trimmed().isEmpty(); }

} // namespace

CommandDef shaftGrooveCommand(const CommandContext& context) {
  CommandDef def;
  def.id = QStringLiteral("solid.shaft_groove");
  def.name = QObject::tr("Shaft Groove");
  def.icon = QStringLiteral("shaft-groove");
  def.tooltip = QObject::tr("A retaining ring's groove or a keyway, sized for the shaft or bore");
  def.keywords = {QStringLiteral("keyway"),       QStringLiteral("keyseat"),        QStringLiteral("key"),
                  QStringLiteral("circlip"),      QStringLiteral("snap ring"),      QStringLiteral("retaining ring"),
                  QStringLiteral("E-clip"),       QStringLiteral("ring groove"),    QStringLiteral("DIN 471"),
                  QStringLiteral("DIN 472"),      QStringLiteral("DIN 6799"),       QStringLiteral("DIN 6885"),
                  QStringLiteral("ASME B17.1")};
  def.featureType = QStringLiteral("shaft_groove");
  def.cutPreview = true;
  const auto standardShown = [](const CommandState& state) { return !isCustom(state) && !isMated(state); };
  const auto onShaft = [](const CommandState& state) { return isKeyway(state) && !inBore(state); };
  def.inputs = {
      selectionInput(QStringLiteral("face"), QObject::tr("Face"), SelectKind::Face, 1, 1)
          .withTooltip(QObject::tr("A shaft's cylindrical side or a bore's wall"))
          .withAccepts([](const SelectionItem& item) { return item.geometry == QStringLiteral("cylinder"); })
          .withoutMeshes()
          .withPlaces()
          .withOnPick(facePicked, false)
          .withOnPickPreselected(),
      choiceInput(QStringLiteral("kind"), QObject::tr("Type"), kKinds, kRing)
          .withTooltip(QObject::tr("The groove of a retaining ring, the keyway of a parallel key, or a ring groove of typed sizes"))
          .withOnChange(settleChoices),
      choiceInput(QStringLiteral("standard"), QObject::tr("Standard"), {}, QStringLiteral("din_471"))
          .withChoices(standardChoices)
          .withTooltip(QObject::tr("The standard the groove's sizes come from; those for the picked face are offered"))
          .withVisible(standardShown)
          .withOnChange(settleChoices),
      choiceInput(QStringLiteral("size"), QObject::tr("Size"), {}, kAuto)
          .withChoices(sizeChoices)
          .withTooltip(QObject::tr("By Diameter follows the shaft or the bore; a size chosen here stays"))
          .withVisible(standardShown)
          .withOnChange(settleChoices),
      selectionInput(QStringLiteral("mate"), QObject::tr("Mate With"), SelectKind::Face, 0, 1)
          .withTooltip(QObject::tr("A face of a shaft's keyway, in this component or another; none: Standard, Size and Angle below"))
          .withoutMeshes()
          .withVisible([](const CommandState& state) { return isKeyway(state) && inBore(state); }),
      valueInput(QStringLiteral("offset"), QObject::tr("Offset"), ValueKind::Length, QString())
          .withStepMinimum(0.0)
          .withTooltip(QObject::tr("From the end of the face nearer the pick; empty: the standard's smallest margin"))
          .withAuto(autoOffset),
      choiceInput(QStringLiteral("offset_to"), QObject::tr("Offset To"), kSides, QStringLiteral("near_side"))
          .withTooltip(QObject::tr("Far Side is the wall the ring bears on: a bearing's width and the ring's thickness"))
          .withVisible([](const CommandState& state) { return !isKeyway(state); }),
      checkInput(QStringLiteral("flip"), QObject::tr("Flip"), false)
          .withTooltip(QObject::tr("Measure from the face's other end")),
      choiceInput(QStringLiteral("key_length"), QObject::tr("Length"), {}, kAuto)
          .withChoices(lengthChoices)
          .withTooltip(QObject::tr("The keyway's length: a standard key's or a custom one"))
          .withVisible(isKeyway),
      valueInput(QStringLiteral("length"), QObject::tr("Custom Length"), ValueKind::Length, QStringLiteral("20 mm"))
          .withStepMinimum(0.0, true)
          .withTooltip(QObject::tr("The keyway's length along the face, round ends included"))
          .withVisible([](const CommandState& state) {
            return isKeyway(state) && state.choice(QStringLiteral("key_length")) == kTyped;
          }),
      choiceInput(QStringLiteral("ends"), QObject::tr("Ends"), kEnds, QStringLiteral("round"))
          .withTooltip(QObject::tr("Round for a key of form A, square for form B"))
          .withVisible(onShaft),
      valueInput(QStringLiteral("angle"), QObject::tr("Angle"), ValueKind::Angle, QStringLiteral("0 deg"))
          .withTooltip(QObject::tr("Turns the keyway about the axis"))
          .withVisible([](const CommandState& state) { return isKeyway(state) && !isMated(state); }),
      choiceInput(QStringLiteral("fit"), QObject::tr("Fit"), kFits, QStringLiteral("normal"))
          .withTooltip(QObject::tr("The width's tolerance class on the drawing; the model stays nominal"))
          .withVisible([](const CommandState& state) {
            return isKeyway(state) && (isMated(state) || state.choice(QStringLiteral("standard")) != QStringLiteral("asme_b17_1"));
          }),
      valueInput(QStringLiteral("width"), QObject::tr("Width"), ValueKind::Length, QString())
          .withStepMinimum(0.0, true)
          .withTooltip(QObject::tr("The groove's width; empty: the table's"))
          .withAuto(fromTable(QStringLiteral("width")))
          .withVisible([](const CommandState& state) { return !isCustom(state); }),
      valueInput(QStringLiteral("diameter"), QObject::tr("Bottom Diameter"), ValueKind::Length, QString())
          .withStepMinimum(0.0, true)
          .withTooltip(QObject::tr("The diameter at the groove's bottom; empty: the table's"))
          .withAuto(fromTable(QStringLiteral("diameter")))
          .withVisible([](const CommandState& state) { return kindOf(state) == kRing; }),
      valueInput(QStringLiteral("depth"), QObject::tr("Depth"), ValueKind::Length, QString())
          .withStepMinimum(0.0, true)
          .withTooltip(QObject::tr("From the round surface's highest point to the keyway's bottom; empty: the table's"))
          .withAuto(fromTable(QStringLiteral("depth")))
          .withVisible(isKeyway),
      valueInput(QStringLiteral("custom_width"), QObject::tr("Width"), ValueKind::Length, QStringLiteral("2 mm"))
          .withStepMinimum(0.0, true)
          .withTooltip(QObject::tr("The groove's width along the axis"))
          .withVisible(isCustom),
      valueInput(QStringLiteral("custom_diameter"), QObject::tr("Bottom Diameter"), ValueKind::Length,
                 QStringLiteral("20 mm"))
          .withStepMinimum(0.0, true)
          .withTooltip(QObject::tr("The diameter at the groove's bottom; picking the face fills it in"))
          .withVisible(isCustom),
  };
  def.enabled = [&context] { return hasBodies(context); };

  def.build = [](const CommandState& state, const CommandContext& context) {
    const QJsonObject ref = state.items(QStringLiteral("face")).first().reference().toObject();
    const QString kind = kindOf(state);
    QJsonObject d{{QStringLiteral("type"), QStringLiteral("shaft_groove")},
                  {QStringLiteral("body"), ref.value(QStringLiteral("body"))},
                  {QStringLiteral("face"), ref.value(QStringLiteral("face"))},
                  {QStringLiteral("kind"), kind}};
    const QJsonObject info = state.object(kFace);
    if (info.contains(QStringLiteral("near"))) {
      d.insert(QStringLiteral("near"), info.value(QStringLiteral("near")));
    }
    if (state.checked(QStringLiteral("flip"))) {
      d.insert(QStringLiteral("flip"), true);
    }
    // A field left empty is left out: the table's.
    const auto given = [&](const char* key) {
      const QString id = QString::fromLatin1(key);
      if (isGiven(state, id)) {
        d.insert(id, state.expression(id));
      }
    };
    given("offset");
    if (kind != kKeyway && state.choice(QStringLiteral("offset_to")) == QStringLiteral("far_side")) {
      d.insert(QStringLiteral("offset_to"), QStringLiteral("far_side"));
    }
    if (kind == kCustomRing) {
      d.insert(QStringLiteral("width"), state.expression(QStringLiteral("custom_width")));
      d.insert(QStringLiteral("diameter"), state.expression(QStringLiteral("custom_diameter")));
      return Built::of(d);
    }
    given("width");
    if (isMated(state)) {
      const SelectionItem& mate = state.items(QStringLiteral("mate")).first();
      const QString uid = mate.creatingFeature();
      if (uid.isEmpty()) {
        return Built::failure(QObject::tr("Pick a face of a shaft's keyway."), QStringLiteral("mate"));
      }
      d.insert(QStringLiteral("mate"), uid);
      const QJsonObject link = mateLinkOf(state, context, mate);
      if (!link.isEmpty()) {
        d.insert(QStringLiteral("mate_link"), link);
      }
    } else {
      d.insert(QStringLiteral("standard"), state.choice(QStringLiteral("standard")));
      const QString size = state.choice(QStringLiteral("size"));
      if (size != kAuto) {
        const QJsonObject loaded = state.object(kLoadedSize);
        d.insert(QStringLiteral("size"), loaded.value(QStringLiteral("id")).toString() == size
                                             ? loaded.value(QStringLiteral("text")).toString()
                                             : size + QStringLiteral(" mm"));
      }
    }
    if (kind == kRing) {
      given("diameter");
      return Built::of(d);
    }
    given("depth");
    const QString length = state.choice(QStringLiteral("key_length"));
    if (length == kTyped) {
      d.insert(QStringLiteral("length"), state.expression(QStringLiteral("length")));
    } else if (length != kAuto) {
      d.insert(QStringLiteral("length"), length + QStringLiteral(" mm"));
    }
    if (!inBore(state) && state.choice(QStringLiteral("ends")) == QStringLiteral("square")) {
      d.insert(QStringLiteral("ends"), QStringLiteral("square"));
    }
    if (!isMated(state) && nonZero(state, QStringLiteral("angle"))) {
      d.insert(QStringLiteral("angle"), state.expression(QStringLiteral("angle")));
    }
    if (state.choice(QStringLiteral("fit")) != QStringLiteral("normal")) {
      d.insert(QStringLiteral("fit"), state.choice(QStringLiteral("fit")));
    }
    return Built::of(d);
  };

  def.load = [](const QJsonObject& feature, CommandState& state, const CommandContext& context) {
    const QString uid = feature.value(QStringLiteral("uid")).toString();
    const QJsonObject ref{{QStringLiteral("body"), feature.value(QStringLiteral("body"))},
                          {QStringLiteral("face"), feature.value(QStringLiteral("face"))}};
    state.setItems(QStringLiteral("face"), {itemOf(ref, context)});
    const QString mate = feature.value(QStringLiteral("mate")).toString();
    const QJsonObject link = feature.value(QStringLiteral("mate_link")).toObject();
    QString component = QStringLiteral("C0");
    try {
      component = context.queryObject({{QStringLiteral("query"), QStringLiteral("feature")}, {QStringLiteral("uid"), uid}})
                      .value(QStringLiteral("component"))
                      .toString(component);
    } catch (const std::exception&) {
      // The root then.
    }
    state.setObject(kLoaded, {{QStringLiteral("component"), component},
                              {QStringLiteral("mate"), mate},
                              {QStringLiteral("link"), link}});
    QJsonObject info = faceInfo(ref, state, context);
    if (feature.contains(QStringLiteral("near"))) {
      info.insert(QStringLiteral("near"), feature.value(QStringLiteral("near")));
    }
    if (!info.contains(QStringLiteral("hole"))) {
      info.insert(QStringLiteral("hole"), !mate.isEmpty());
    }
    state.setObject(kFace, info);
    const QString kind = feature.value(QStringLiteral("kind")).toString(kRing);
    state.setChoice(QStringLiteral("kind"), kind);
    state.setChecked(QStringLiteral("flip"), feature.value(QStringLiteral("flip")).toBool());
    const auto load = [&](const char* key, const char* input) {
      loadValue(state, QString::fromLatin1(input), feature.value(QLatin1String(key)), feature, context);
    };
    load("offset", "offset");
    state.setChoice(QStringLiteral("offset_to"),
                    feature.value(QStringLiteral("offset_to")).toString(QStringLiteral("near_side")));
    if (kind == kCustomRing) {
      load("width", "custom_width");
      load("diameter", "custom_diameter");
      return;
    }
    for (const char* key : {"width", "diameter", "depth", "length", "angle"}) {
      load(key, key);
    }
    state.setChoice(QStringLiteral("ends"), feature.value(QStringLiteral("ends")).toString(QStringLiteral("round")));
    state.setChoice(QStringLiteral("fit"), feature.value(QStringLiteral("fit")).toString(QStringLiteral("normal")));
    // Left out, the standard is the first for the face.
    const Choices standards = standardChoices(state);
    state.setChoice(QStringLiteral("standard"),
                    feature.value(QStringLiteral("standard")).toString(standards.first().first));
    const QJsonValue size = feature.value(QStringLiteral("size"));
    if (size.isDouble() || size.isString()) {
      const QString id = idOf(std::round(evaluatedSlot(size, uid, QStringLiteral("length"), context) * 1e6) / 1e6);
      state.setChoice(QStringLiteral("size"), id);
      state.setObject(kLoadedSize, {{QStringLiteral("id"), id}, {QStringLiteral("text"), context.valueText(size, uid)}});
    }
    // A plain number that is a standard key's is that option, anything else
    // the typed length it is.
    const QJsonValue length = feature.value(QStringLiteral("length"));
    if (length.isDouble() || length.isString()) {
      state.setChoice(QStringLiteral("key_length"), kTyped);
      const QString id = idOf(evaluatedSlot(length, uid, QStringLiteral("length"), context));
      const QString text = state.text(QStringLiteral("length")).trimmed();
      for (const auto& option : lengthChoices(state)) {
        if (option.first == id && (text == id || text == id + QStringLiteral(" mm"))) {
          state.setChoice(QStringLiteral("key_length"), id);
        }
      }
    }
    if (mate.isEmpty()) {
      return;
    }
    // Any face of the mate stands for it: its bottom, on the body the
    // mate's definition names.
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
        itemOf(QJsonObject{{QStringLiteral("body"), body}, {QStringLiteral("face"), mate + QStringLiteral(":bottom")}}, context);
    // In the occurrence its link names when it is another component's.
    if (link.contains(QStringLiteral("source"))) {
      item.occurrence = link.value(QStringLiteral("source")).toString();
    }
    if (item.isValid()) {
      state.setItems(QStringLiteral("mate"), {item});
    }
  };

  def.canEdit = [&context](const QJsonObject& feature) {
    return isShowable(QJsonObject{{QStringLiteral("body"), feature.value(QStringLiteral("body"))},
                                  {QStringLiteral("face"), feature.value(QStringLiteral("face"))}},
                      context);
  };

  def.describe = [](const CommandState& state, const CommandContext&) {
    if (isCustom(state)) {
      return QStringLiteral("Added shaft groove (custom)");
    }
    if (isMated(state)) {
      return QStringLiteral("Added shaft groove (keyway mating its shaft's)");
    }
    return QStringLiteral("Added shaft groove (%1, size %2)")
        .arg(standardNow(state).value(QStringLiteral("name")).toString(),
             rowNow(state).value(QStringLiteral("label")).toString());
  };
  return def;
}

} // namespace mitcad::cmd
