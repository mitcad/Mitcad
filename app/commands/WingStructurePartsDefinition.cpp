// SPDX-License-Identifier: MIT
// The definition of what a Wing Structure has beside its ribs and spars, made
// from the panel and loaded back (WingStructureParts.hpp, mitcad#7785).
#include <functional>
#include <initializer_list>
#include <utility>

#include <QJsonArray>
#include <QObject>

#include "AirfoilInputs.hpp"
#include "WingStructureInputs.hpp"
#include "WingStructureParts.hpp"
#include "WingStructureRows.hpp"

namespace mitcad::cmd {

using namespace wingstructure;

namespace {

const QString kTypeField = QStringLiteral("type");
const QString kZero = QStringLiteral("0 mm");
const QString kDistanceField = QStringLiteral("distance");
const QString kRatioField = QStringLiteral("ratio");

// An entry on its way into the definition: its inputs start with `prefix`.
struct Writer {
  const CommandState& row;
  QString prefix;
  QJsonObject entry;
  QStringList given; // the choices that the stored entry names

  Writer(const CommandState& state, const QString& word)
      : row(state), prefix(word), given(state.text(word + kPartGiven).split(QLatin1Char(' '), Qt::SkipEmptyParts)) {
    entry.insert(QStringLiteral("id"), row.text(prefix + kPartId));
    if (const QString name = row.text(prefix + kPartName); !name.trimmed().isEmpty()) {
      entry.insert(kPartName, name);
    }
  }

  // Values that the definition always has.
  void values(std::initializer_list<const char*> fields) {
    for (const char* field : fields) {
      entry.insert(QLatin1String(field), row.expression(prefix + QLatin1String(field)));
    }
  }
  // A value that says no more than what is meant without it is left out.
  void unless(const char* field, const QString& plain) {
    putUnlessPlain(entry, QLatin1String(field), row, prefix + QLatin1String(field), plain);
  }
  // An empty one is left out; one that is not shown too, unless a parameter
  // has its name.
  void optional(const char* field, bool shown = true) {
    const QString key = prefix + QLatin1String(field);
    if (shown || !row.parameterName(key).isEmpty()) {
      putGiven(entry, QLatin1String(field), row, key);
    }
  }
  // A choice: left out when it is what is meant without it, unless the stored
  // entry names it.
  void choice(const QString& field, const QString& key, const QString& without) {
    const QString value = row.choice(key);
    if (!value.isEmpty() && (value != without || given.contains(field))) {
      entry.insert(field, value);
    }
  }
  void material(const char* field) {
    putMaterial(entry, row, prefix + QLatin1String(field), QLatin1String(field));
  }
  // A place along the span.
  void place(const char* field, const QString& word) {
    const QString at = row.choice(prefix + word + kAt) == kByDistance ? kAtDistance : kAtRatio;
    entry.insert(QLatin1String(field), QJsonObject{{kPanel, row.choice(prefix + word + kPanel)},
                                                   {at, row.expression(prefix + word + at)}});
  }
};

// And back: `state` has the entry's row as the one shown.
struct Reader {
  CommandState& state;
  const CommandContext& context;
  QString prefix;
  QJsonObject entry;
  QString owner;

  Reader(CommandState& into, const CommandContext& model, const QString& word, const QJsonObject& from,
         const QString& feature)
      : state(into), context(model), prefix(word), entry(from), owner(feature) {
    state.setText(prefix + kPartId, str(entry, "id"));
    state.setText(prefix + kPartName, str(entry, "name"));
  }

  // `without`: what is meant when the entry leaves it out.
  void slot(const QString& key, const QJsonValue& value, const QString& without) {
    state.setText(key, without);
    loadSlot(state, key, value, owner, context);
  }
  void value(const char* field, const QString& without) {
    slot(prefix + QLatin1String(field), entry.value(QLatin1String(field)), without);
  }
  // Of an object in the entry (a section's), as they are when they are not
  // there: those of another type.
  void sizes(const QJsonObject& from, std::initializer_list<const char*> fields) {
    for (const char* field : fields) {
      loadSlot(state, prefix + QLatin1String(field), from.value(QLatin1String(field)), owner, context);
    }
  }
  void ratio(const QString& key, const QJsonValue& value, const QString& without) {
    state.setText(key, without);
    if (!value.isUndefined() && !value.isNull()) {
      loadRatio(state, key, value, owner, context);
    }
  }
  void ratio(const char* field, const QString& without) {
    ratio(prefix + QLatin1String(field), entry.value(QLatin1String(field)), without);
  }
  void material(const char* field) {
    const QString id = str(entry, field);
    state.setChoice(prefix + QLatin1String(field), id.isEmpty() ? kNoMaterial : id);
  }
  // A choice, and that the entry names it.
  void choice(const QString& field, const QString& key, const QString& without) {
    state.setChoice(key, entry.value(field).toString(without));
    if (entry.contains(field)) {
      const QString given = prefix + kPartGiven;
      state.setText(given, (state.text(given) + QLatin1Char(' ') + field).trimmed());
    }
  }
  void place(const char* field, const QString& word) {
    const QJsonObject at = entry.value(QLatin1String(field)).toObject();
    const bool distance = at.contains(kAtDistance);
    state.setChoice(prefix + word + kPanel, str(at, "panel"));
    state.setChoice(prefix + word + kAt, distance ? kByDistance : kByRatio);
    if (distance) {
      loadSlot(state, prefix + word + kAtDistance, at.value(kAtDistance), owner, context);
    } else {
      loadRatio(state, prefix + word + kAtRatio, at.value(kAtRatio), owner, context);
    }
  }
  // Where on the chord: by a share or a distance.
  void chord(const QString& at, const QJsonObject& from) {
    const bool distance = from.contains(kChordDistance);
    state.setChoice(at + kChord, distance ? kByDistance : kByRatio);
    if (distance) {
      loadSlot(state, at + kChordDistance, from.value(kChordDistance), owner, context);
    } else {
      loadRatio(state, at + kChordRatio, from.value(kChordRatio), owner, context);
    }
  }
  void profile(const QJsonObject& from) {
    const QJsonObject picked = from.value(kPartProfile).toObject();
    if (!picked.isEmpty()) {
      state.setItems(prefix + kPartProfile,
                     {SelectionItem{SelectKind::Profile, str(picked, "sketch"), str(picked, "region"),
                                    QStringLiteral("plane")}});
    }
  }
};

// The picked profile of a section or a shape; false with the error set.
bool putProfile(QJsonObject& into, const Writer& writer, const QString& list, const WingStructurePaths& paths,
                Built& result) {
  const Selection items = writer.row.items(writer.prefix + kPartProfile);
  if (items.isEmpty()) {
    // The panel asks for the one shown; the others' are asked for here.
    result = Built::failure(
        QObject::tr("Pick the sketch profile of %1.").arg(WingStructureParts::marked(list, writer.row)), list);
    return false;
  }
  if (const QString why = paths.refusesProfile ? paths.refusesProfile(items.first()) : QString(); !why.isEmpty()) {
    result = Built::failure(
        QObject::tr("%1: %2", "a spar, S2 (Main), and what is wrong with it")
            .arg(WingStructureParts::marked(list, writer.row), why),
        list);
    return false;
  }
  into.insert(kPartProfile, items.first().reference());
  return true;
}

} // namespace

bool WingStructureParts::makesBody(const CommandState& state) const {
  for (const QString& list : lists()) {
    if (list != kLightening && state.rows(list) > 0) {
      return true;
    }
  }
  return false;
}

bool WingStructureParts::build(const CommandState& state, const WingStructurePaths& paths, const QSet<QString>& spars,
                               QJsonObject& def, Built& result) const {
  const auto each = [&](const QString& list, const std::function<bool(const CommandState&, QJsonArray&)>& write) {
    const Rows own = rows(list);
    QJsonArray entries;
    for (int i = 0; i < own->count(state); ++i) {
      if (!write(own->at(state, i), entries)) {
        return false;
      }
    }
    if (!entries.isEmpty()) {
      def.insert(list, entries);
    }
    return true;
  };
  const auto fails = [&result](const QString& list, const QString& message, const CommandState& row) {
    result = Built::failure(message.arg(marked(list, row)), list);
    return false;
  };

  const bool edges = each(kEdges, [&](const CommandState& row, QJsonArray& entries) {
    Writer edge(row, kEdgePrefix);
    edge.entry.insert(kSide, row.choice(kEdgePrefix + kSide));
    const QString type = row.choice(kEdgePrefix + kPartType);
    QJsonObject section{{kTypeField, type}};
    const auto size = [&](const char* field) {
      section.insert(QLatin1String(field), row.expression(kEdgePrefix + QLatin1String(field)));
    };
    if (type == QStringLiteral("rectangle")) {
      size("width");
      size("height");
    } else if (type == QStringLiteral("round")) {
      size("diameter");
    } else if (type == QStringLiteral("sketch")) {
      if (!putProfile(section, edge, kEdges, paths, result)) {
        return false;
      }
    } else {
      size("width");
      putGiven(section, QStringLiteral("end_width"), row, kEdgePrefix + QStringLiteral("end_width"));
    }
    edge.entry.insert(QStringLiteral("section"), section);
    edge.place("start", kPartStart);
    edge.place("end", kPartEnd);
    edge.unless("clearance", kZero);
    edge.unless("machining_allowance", kZero);
    edge.material("material");
    edge.choice(kGrain, kEdgePrefix + kGrain, QStringLiteral("span"));
    entries.append(edge.entry);
    return true;
  });
  if (!edges) {
    return false;
  }

  const bool skins = each(kSkins, [&](const CommandState& row, QJsonArray& entries) {
    Writer skin(row, kSkinPrefix);
    skin.choice(kForm, kSkinPrefix + kForm, QStringLiteral("sheet"));
    const QString sidesKey = kSkinPrefix + QStringLiteral("sides");
    skin.choice(QStringLiteral("sides"), sidesKey, QStringLiteral("both"));
    if (row.choice(kSkinPanelsUse) == kChosen) {
      const QJsonArray panels = chosenIn(row, kSkinPanels, kPanel);
      if (panels.isEmpty()) {
        return fails(kSkins, QObject::tr("Choose at least one panel for %1."), row);
      }
      skin.entry.insert(QStringLiteral("panels"), panels);
    }
    for (const auto& [field, word] : {std::pair{QStringLiteral("start"), kPartStart},
                                      std::pair{QStringLiteral("end"), kPartEnd}}) {
      const QString at = kSkinPrefix + word;
      const QString by = row.choice(at + kLimit);
      if (by == kRatioField || by == kDistanceField) {
        skin.entry.insert(field, QJsonObject{{by, row.expression(at + by)}});
      } else if (by == kSpar) {
        const QString spar = row.choice(at + kSpar);
        if (!spars.contains(spar)) {
          return fails(kSkins, QObject::tr("Choose the spar that %1 ends at."), row);
        }
        skin.entry.insert(field, QJsonObject{{kSpar, spar}});
      }
    }
    const bool shell = row.choice(kSkinPrefix + kForm) == QStringLiteral("shell");
    skin.values({"thickness"});
    skin.optional("lower_thickness", row.choice(sidesKey) == QStringLiteral("both"));
    skin.optional("root_wall", shell);
    skin.optional("tip_wall", shell);
    skin.material("material");
    skin.choice(kGrain, kSkinPrefix + kGrain, QStringLiteral("span"));
    entries.append(skin.entry);
    return true;
  });
  if (!skins) {
    return false;
  }

  const bool openings = each(kLightening, [&](const CommandState& row, QJsonArray& entries) {
    Writer light(row, kLightPrefix);
    if (row.choice(kLightRibsUse) == kChosen) {
      const QJsonArray groups = chosenIn(row, kLightRibs, kGroup);
      if (groups.isEmpty()) {
        return fails(kLightening, QObject::tr("Choose at least one rib group for %1."), row);
      }
      light.entry.insert(QStringLiteral("ribs"), groups);
    }
    if (const QJsonArray whole = chosenIn(row, kLightExclude, kRib); !whole.isEmpty()) {
      light.entry.insert(QStringLiteral("exclude"), whole);
    }
    const QString type = row.choice(kLightPrefix + kPartType);
    QJsonObject shape{{kTypeField, type}};
    if (type == QStringLiteral("rounded_rectangle") || type == QStringLiteral("outline")) {
      const QString radius = QStringLiteral("corner_radius");
      shape.insert(radius, row.expression(kLightPrefix + radius));
    } else if (type == QStringLiteral("sketch") && !putProfile(shape, light, kLightening, paths, result)) {
      return false;
    }
    light.entry.insert(QStringLiteral("shape"), shape);
    light.unless("chord_start_ratio", QStringLiteral("0 %"));
    light.unless("chord_end_ratio", QStringLiteral("100 %"));
    QJsonArray kept;
    for (int i = 0; i < row.rows(kLightKept); ++i) {
      const CommandState part = row.row(kLightKept, i);
      kept.append(QJsonObject{{QStringLiteral("id"), part.text(kPlaceId)},
                              {kKeptStart, part.expression(kKeptStart)},
                              {kKeptEnd, part.expression(kKeptEnd)}});
    }
    if (!kept.isEmpty()) {
      light.entry.insert(QStringLiteral("kept"), kept);
    }
    light.values({"edge_width", "web_width"});
    light.optional("maximum_width");
    light.optional("maximum_height");
    light.unless("minimum_size", QStringLiteral("3 mm"));
    entries.append(light.entry);
    return true;
  });
  if (!openings) {
    return false;
  }

  const bool joints = each(kJoints, [&](const CommandState& row, QJsonArray& entries) {
    Writer joint(row, kJointPrefix);
    joint.entry.insert(QStringLiteral("at"), row.choice(kJointAt));
    joint.choice(kForm, kJointPrefix + kForm, QStringLiteral("straight"));
    const QString type = row.choice(kJointPrefix + kPartType);
    QJsonObject section{{kTypeField, type}};
    for (const QString& size : sparSizes(type)) {
      section.insert(size, row.expression(kJointPrefix + size));
    }
    joint.entry.insert(QStringLiteral("section"), section);
    const auto chord = [](QJsonObject& into, const CommandState& from, const QString& at) {
      const QString by = from.choice(at + kChord) == kByDistance ? kChordDistance : kChordRatio;
      into.insert(by, from.expression(at + by));
    };
    chord(joint.entry, row, kJointPrefix);
    QJsonObject vertical;
    putUnlessPlain(vertical, QStringLiteral("offset"), row, kJointPrefix + QStringLiteral("offset"), kZero);
    const QString reference = row.choice(kJointPrefix + QStringLiteral("reference"));
    if (!vertical.isEmpty() || reference != QStringLiteral("middle") ||
        joint.given.contains(QStringLiteral("vertical"))) {
      vertical.insert(QStringLiteral("reference"), reference);
      joint.entry.insert(QStringLiteral("vertical"), vertical);
    }
    joint.values({"inner_depth", "outer_depth"});
    joint.optional("minimum_depth");
    joint.unless("clearance", kZero);
    if (row.checked(kJointSleeve)) {
      joint.values({"sleeve_wall"});
    }
    QJsonArray pins;
    for (int i = 0; i < row.rows(kJointPins); ++i) {
      const CommandState from = row.row(kJointPins, i);
      QJsonObject pin{{QStringLiteral("id"), from.text(kPlaceId)}};
      chord(pin, from, QString());
      for (const QString& size : {QStringLiteral("diameter"), QStringLiteral("depth")}) {
        pin.insert(size, from.expression(size));
      }
      putUnlessPlain(pin, kClearance, from, kClearance, kZero);
      pins.append(pin);
    }
    if (!pins.isEmpty()) {
      joint.entry.insert(QStringLiteral("pins"), pins);
    }
    joint.material("material");
    joint.material("sleeve_material");
    joint.material("pin_material");
    entries.append(joint.entry);
    return true;
  });
  if (!joints) {
    return false;
  }

  return each(kControls, [&](const CommandState& row, QJsonArray& entries) {
    Writer control(row, kControlPrefix);
    control.entry.insert(QStringLiteral("kind"), row.choice(kControlKind));
    control.place("start", kPartStart);
    control.place("end", kPartEnd);
    control.values({"hinge_ratio"});
    control.optional("hinge_end_ratio");
    control.choice(QStringLiteral("height"), kControlPrefix + QStringLiteral("height"), QStringLiteral("middle"));
    control.values({"gap"});
    control.unless("end_clearance", kZero);
    control.unless("bevel_angle", QStringLiteral("30 deg"));
    control.unless("neutral_angle", QStringLiteral("0 deg"));
    control.unless("up_angle", QStringLiteral("20 deg"));
    control.unless("down_angle", QStringLiteral("20 deg"));
    if (row.checked(kControlHinged)) {
      QJsonObject hinges;
      for (const char* field : {"count", "width", "leaf", "thickness", "pin_diameter"}) {
        hinges.insert(QLatin1String(field), row.expression(kHingePrefix + QLatin1String(field)));
      }
      putUnlessPlain(hinges, kClearance, row, kHingePrefix + kClearance, kZero);
      control.entry.insert(QStringLiteral("hinges"), hinges);
    }
    control.material("material");
    putMaterial(control.entry, row, kHingePrefix + kMaterial, QStringLiteral("hinge_material"));
    entries.append(control.entry);
    return true;
  });
}

void WingStructureParts::load(const QJsonObject& feature, CommandState& state, const CommandContext& context) const {
  const QString uid = str(feature, "uid");
  const auto each = [&](const QString& list, const QString& prefix, const std::function<void(Reader&)>& read) {
    const Rows own = rows(list);
    own->clear(state);
    for (const QJsonValue& entry : feature.value(list).toArray()) {
      own->add(state, own->count(state));
      Reader reader(state, context, prefix, entry.toObject(), uid);
      read(reader);
    }
    own->choose(state, 0);
  };

  each(kEdges, kEdgePrefix, [](Reader& edge) {
    edge.state.setChoice(kEdgePrefix + kSide, str(edge.entry, "side"));
    const QJsonObject section = edge.entry.value(QStringLiteral("section")).toObject();
    edge.state.setChoice(kEdgePrefix + kPartType, str(section, "type"));
    edge.sizes(section, {"width", "end_width", "height", "diameter"});
    edge.profile(section);
    edge.place("start", kPartStart);
    edge.place("end", kPartEnd);
    edge.value("clearance", kZero);
    edge.value("machining_allowance", kZero);
    edge.material("material");
    edge.choice(kGrain, kEdgePrefix + kGrain, QStringLiteral("span"));
  });

  each(kSkins, kSkinPrefix, [](Reader& skin) {
    CommandState& into = skin.state;
    skin.choice(kForm, kSkinPrefix + kForm, QStringLiteral("sheet"));
    skin.choice(QStringLiteral("sides"), kSkinPrefix + QStringLiteral("sides"), QStringLiteral("both"));
    const QJsonArray panels = skin.entry.value(QStringLiteral("panels")).toArray();
    into.setChoice(kSkinPanelsUse, panels.isEmpty() ? kAll : kChosen);
    loadChosen(into, kSkinPanels, kPanel, panels);
    for (const auto& [field, word] : {std::pair{QStringLiteral("start"), kPartStart},
                                      std::pair{QStringLiteral("end"), kPartEnd}}) {
      const QString at = kSkinPrefix + word;
      const QJsonObject limit = skin.entry.value(field).toObject();
      if (limit.contains(kRatioField)) {
        into.setChoice(at + kLimit, kRatioField);
        loadRatio(into, at + kRatioField, limit.value(kRatioField), skin.owner, skin.context);
      } else if (limit.contains(kDistanceField)) {
        into.setChoice(at + kLimit, kDistanceField);
        loadSlot(into, at + kDistanceField, limit.value(kDistanceField), skin.owner, skin.context);
      } else if (limit.contains(kSpar)) {
        into.setChoice(at + kLimit, kSpar);
        into.setChoice(at + kSpar, str(limit, "spar"));
      } else {
        into.setChoice(at + kLimit, QStringLiteral("edge"));
      }
    }
    skin.value("thickness", QString());
    skin.value("lower_thickness", QString());
    skin.value("root_wall", QString());
    skin.value("tip_wall", QString());
    skin.material("material");
    skin.choice(kGrain, kSkinPrefix + kGrain, QStringLiteral("span"));
  });

  each(kLightening, kLightPrefix, [](Reader& light) {
    CommandState& into = light.state;
    const QJsonArray groups = light.entry.value(QStringLiteral("ribs")).toArray();
    into.setChoice(kLightRibsUse, groups.isEmpty() ? kAll : kChosen);
    loadChosen(into, kLightRibs, kGroup, groups);
    loadChosen(into, kLightExclude, kRib, light.entry.value(QStringLiteral("exclude")).toArray());
    const QJsonObject shape = light.entry.value(QStringLiteral("shape")).toObject();
    into.setChoice(kLightPrefix + kPartType, str(shape, "type"));
    light.sizes(shape, {"corner_radius"});
    light.profile(shape);
    light.ratio("chord_start_ratio", QStringLiteral("0 %"));
    light.ratio("chord_end_ratio", QStringLiteral("100 %"));
    const QJsonArray kept = light.entry.value(QStringLiteral("kept")).toArray();
    into.setRows(kLightKept, static_cast<int>(kept.size()));
    for (int i = 0; i < kept.size(); ++i) {
      const QJsonObject part = kept.at(i).toObject();
      const auto key = [i](const QString& id) { return CommandState::rowKey(kLightKept, i, id); };
      into.setText(key(kPlaceId), str(part, "id"));
      light.ratio(key(kKeptStart), part.value(kKeptStart), QString());
      light.ratio(key(kKeptEnd), part.value(kKeptEnd), QString());
    }
    light.value("edge_width", QString());
    light.value("web_width", QString());
    light.value("maximum_width", QString());
    light.value("maximum_height", QString());
    light.value("minimum_size", QStringLiteral("3 mm"));
  });

  each(kJoints, kJointPrefix, [](Reader& joint) {
    CommandState& into = joint.state;
    into.setChoice(kJointAt, str(joint.entry, "at"));
    joint.choice(kForm, kJointPrefix + kForm, QStringLiteral("straight"));
    const QJsonObject section = joint.entry.value(QStringLiteral("section")).toObject();
    into.setChoice(kJointPrefix + kPartType, str(section, "type"));
    joint.sizes(section, {"diameter", "width", "height", "wall"});
    joint.chord(kJointPrefix, joint.entry);
    const QJsonObject vertical = joint.entry.value(QStringLiteral("vertical")).toObject();
    into.setChoice(kJointPrefix + QStringLiteral("reference"),
                   vertical.value(QStringLiteral("reference")).toString(QStringLiteral("middle")));
    joint.slot(kJointPrefix + QStringLiteral("offset"), vertical.value(QStringLiteral("offset")), kZero);
    if (joint.entry.contains(QStringLiteral("vertical"))) {
      const QString given = kJointPrefix + kPartGiven;
      into.setText(given, (into.text(given) + QStringLiteral(" vertical")).trimmed());
    }
    joint.value("inner_depth", QString());
    joint.value("outer_depth", QString());
    joint.value("minimum_depth", QString());
    joint.value("clearance", kZero);
    into.setChecked(kJointSleeve, joint.entry.contains(QStringLiteral("sleeve_wall")));
    joint.sizes(joint.entry, {"sleeve_wall"});
    const QJsonArray pins = joint.entry.value(QStringLiteral("pins")).toArray();
    into.setRows(kJointPins, static_cast<int>(pins.size()));
    for (int i = 0; i < pins.size(); ++i) {
      const QJsonObject pin = pins.at(i).toObject();
      const auto key = [i](const QString& id) { return CommandState::rowKey(kJointPins, i, id); };
      into.setText(key(kPlaceId), str(pin, "id"));
      into.setText(key(kChordRatio), QStringLiteral("70 %"));
      into.setText(key(kChordDistance), kZero);
      joint.chord(key(QString()), pin);
      joint.slot(key(QStringLiteral("diameter")), pin.value(QStringLiteral("diameter")), QString());
      joint.slot(key(QStringLiteral("depth")), pin.value(QStringLiteral("depth")), QString());
      joint.slot(key(kClearance), pin.value(kClearance), kZero);
    }
    joint.material("material");
    joint.material("sleeve_material");
    joint.material("pin_material");
  });

  each(kControls, kControlPrefix, [](Reader& control) {
    CommandState& into = control.state;
    into.setChoice(kControlKind, str(control.entry, "kind"));
    control.place("start", kPartStart);
    control.place("end", kPartEnd);
    control.ratio("hinge_ratio", QString());
    control.ratio("hinge_end_ratio", QString());
    control.choice(QStringLiteral("height"), kControlPrefix + QStringLiteral("height"), QStringLiteral("middle"));
    control.value("gap", QString());
    control.value("end_clearance", kZero);
    control.value("bevel_angle", QStringLiteral("30 deg"));
    control.value("neutral_angle", QStringLiteral("0 deg"));
    control.value("up_angle", QStringLiteral("20 deg"));
    control.value("down_angle", QStringLiteral("20 deg"));
    const QJsonObject hinges = control.entry.value(QStringLiteral("hinges")).toObject();
    into.setChecked(kControlHinged, !hinges.isEmpty());
    for (const char* field : {"count", "width", "leaf", "thickness", "pin_diameter", "clearance"}) {
      loadSlot(into, kHingePrefix + QLatin1String(field), hinges.value(QLatin1String(field)), control.owner,
               control.context);
    }
    control.material("material");
    const QString hinge = str(control.entry, "hinge_material");
    into.setChoice(kHingePrefix + kMaterial, hinge.isEmpty() ? kNoMaterial : hinge);
  });
}

bool WingStructureParts::buildOwnOpenings(const CommandState& state, QJsonObject& own, Built& result) const {
  QJsonArray entries;
  QStringList told;
  for (int i = 0; i < state.rows(kOwnOpenings); ++i) {
    const CommandState row = state.row(kOwnOpenings, i);
    const QString openings = row.choice(kOpening);
    if (openings.isEmpty()) {
      result = Built::failure(QObject::tr("Choose the openings that are others in the single rib."), kOverrides);
      return false;
    }
    if (told.contains(openings)) {
      result = Built::failure(
          QObject::tr("The single rib has two entries for the same openings. Remove one of them."), kOverrides);
      return false;
    }
    told << openings;
    QJsonObject entry{{kLightening, openings}};
    for (const char* field : {"edge_width", "web_width", "maximum_width", "maximum_height"}) {
      putGiven(entry, QLatin1String(field), row, QLatin1String(field));
    }
    entries.append(entry);
  }
  if (!entries.isEmpty()) {
    own.insert(kLightening, entries);
  }
  return true;
}

void WingStructureParts::loadOwnOpenings(const QJsonObject& own, CommandState& state, const QString& owner,
                                         const CommandContext& context) {
  const QJsonArray entries = own.value(kLightening).toArray();
  state.setRows(kOwnOpenings, static_cast<int>(entries.size()));
  for (int i = 0; i < entries.size(); ++i) {
    const QJsonObject entry = entries.at(i).toObject();
    state.setChoice(CommandState::rowKey(kOwnOpenings, i, kOpening), str(entry, "lightening"));
    for (const char* field : {"edge_width", "web_width", "maximum_width", "maximum_height"}) {
      const QString key = CommandState::rowKey(kOwnOpenings, i, QLatin1String(field));
      state.setText(key, QString());
      loadSlot(state, key, entry.value(QLatin1String(field)), owner, context);
    }
  }
}

} // namespace mitcad::cmd
